//! **出网口**：这台所有出站 TCP 只在这里开（通信层 `src/comms/clippy.toml` 与后端 `src/backend/clippy.toml` 都禁开 TCP 的那几个调用，只本文件那两处放行）。
//!
//! 一份出网描述（[`Egress`]）决定到一个目的地怎么走：直连，或经代理（HTTP `CONNECT` · SOCKS5，代理鉴权照描述带）；
//! 回环目的地恒直连、免代理表命中 ⇒ 直连；代理那一格读不懂 ⇒ 一条都不连、报那一句。代理永远在最外层：中转去上游 · 拨 SSH 都在它里面。
//!
//! 这台的那一份由宿主起来时装一次（[`install`]；常驻后端照它起来那一刻的环境，`Egress::from_env`），各处经 [`here`] 取；
//! 按会话的描述以后由调用方自己递一份进 [`open`]，缺省就是这台的。每台用自己的设置，不跨机器传。
//!
//! 两种开法：
//! - [`open`]（同步，阻塞调用它的那条线程）：给了期限 ⇒ 连接那一步（对端不回 SYN 也算）与代理握手都受它管，连上之后装在 socket 上（读写各一次的上限）。
//! - [`open_async`]（异步）：解析与连接随 future 走，丢掉它就关掉停在 SYN 上的那条 socket；名字（不是 IP 字面量）的解析是系统解析器那一下，
//!   在 tokio 的阻塞线程上跑到解析器自己的超时为止。经代理时只有代理握手那几下进阻塞线程：每一次读写各不超过调用方给的握手期限，
//!   丢掉 future 收不回它们（代理一点点吐字节就占得更久）；`socks5://` 在本机解析目的地那一下也在那条线程上，等到解析器自己的超时。
//!
//! 本 crate 不读环境变量、不碰家目录、不起定时器：期限都由调用方给。

// 测试段可以用会自己醒来的构件（夹具的期限）；生产段零期限字面量（期限都由调用方给）。
#![cfg_attr(
    test,
    allow(
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        clippy::disallowed_methods,
        reason = "测试段放开禁用名单：夹具自己定期限；用不用得到随判据增减，写成 `expect` 会在用不到时报 ⇒ 整包唯一许写 `allow` 的一行"
    )
)]

use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

mod describe;
mod tunnel;

pub use describe::{Egress, Hop, Kind, Proxy, NO_PROXY_NAMES, PROXY_NAMES};

static HERE: OnceLock<Egress> = OnceLock::new();

/// 宿主起来时装一次这台的描述。已经装过 ⇒ 原样退回 `Err`。
pub fn install(e: Egress) -> Result<(), Egress> {
    HERE.set(e)
}

/// 这台的描述（还没装 ⇒ 直连）。
pub fn here() -> &'static Egress {
    static DIRECT: OnceLock<Egress> = OnceLock::new();
    HERE.get()
        .unwrap_or_else(|| DIRECT.get_or_init(Egress::direct))
}

/// 开出去的一条 TCP。
#[derive(Debug)]
pub struct Opened {
    /// 到目的地的字节流（经代理时是握手完了的那条隧道）。读写期限是调用方给的那一个。
    pub tcp: TcpStream,
    /// 经了代理（这条 socket 的对端是代理，不是目的地：往返时间之类按对端量的事实不是到目的地的）。
    pub via_proxy: bool,
}

/// 开出去的一条 TCP，异步那一形（[`open_async`]）。
#[derive(Debug)]
pub struct OpenedAsync {
    /// 到目的地的字节流（经代理时是握手完了的那条隧道）；不带期限（等它的那一方自己定，丢掉就关）。
    pub tcp: tokio::net::TcpStream,
    /// 同 [`Opened::via_proxy`]。
    pub via_proxy: bool,
}

/// 没开成在哪一步。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// 名字解析不出（直连时目的地的 · 经代理时代理的 · `socks5://` 时目的地的）。
    Resolve,
    /// TCP 没连上（目的地或代理），含给了期限、期限内没连上。
    Connect,
    /// 代理那一跳：握手被拒 · 读不懂 · 代理那一格设置读不懂。
    Proxy,
}

/// 没开成：哪一步 ＋ 下层的错。
#[derive(Debug)]
pub struct StageErr {
    pub stage: Stage,
    pub io: io::Error,
}

impl From<StageErr> for io::Error {
    fn from(f: StageErr) -> io::Error {
        f.io
    }
}

fn at(stage: Stage) -> impl FnOnce(io::Error) -> StageErr {
    move |io| StageErr { stage, io }
}

/// 代理那一格读不懂：一条都不连。
fn refused(from: &str, why: &str) -> StageErr {
    StageErr {
        stage: Stage::Proxy,
        io: io::Error::new(io::ErrorKind::InvalidInput, format!("{from}: {why}")),
    }
}

/// 代理握手没成：`socks5` 那一路目的地的名字解析不出 ⇒ 解析那一步，其余 ⇒ 代理那一步。
fn proxy_failed(io: io::Error) -> StageErr {
    StageErr {
        stage: if io.kind() == io::ErrorKind::NotFound {
            Stage::Resolve
        } else {
            Stage::Proxy
        },
        io,
    }
}

/// 照描述 `e` 开一条到 `host:port` 的 TCP（阻塞调用它的那条线程）。`deadline` 管连接那一步（几个地址合计）与代理握手，
/// 连上之后装在 socket 上（读写各一次的上限）；`None` ⇒ 都不设（同 `TcpStream` 的缺省，连接那一步等到内核放弃）。
pub fn open(
    e: &Egress,
    host: &str,
    port: u16,
    deadline: Option<Duration>,
) -> Result<Opened, StageErr> {
    match e.hop_for(host) {
        Hop::Direct => Ok(Opened {
            tcp: tcp_to(host, port, deadline)?,
            via_proxy: false,
        }),
        Hop::Refuse { from, why } => Err(refused(from, why)),
        Hop::Via(p) => {
            let mut tcp = tcp_to(&p.host, p.port, deadline)?;
            tunnel::handshake(&mut tcp, p, host, port).map_err(proxy_failed)?;
            Ok(Opened {
                tcp,
                via_proxy: true,
            })
        }
    }
}

/// 照描述 `e` 开一条到 `host:port` 的 TCP，异步那一形：解析与连接不占阻塞线程（名字解析除外，见模块头），丢掉 future 就收；
/// 连接那一步不另设期限，期限是等它的那一方的。经代理 ⇒ 代理握手那几下在阻塞线程上，`handshake` 是那几次读写每一次的上限
/// （不是握手合计的上限），握手完了清掉、转回异步那一形交回。
pub async fn open_async(
    e: &Egress,
    host: &str,
    port: u16,
    handshake: Duration,
) -> Result<OpenedAsync, StageErr> {
    match e.hop_for(host) {
        Hop::Direct => Ok(OpenedAsync {
            tcp: tcp_to_async(host, port).await?,
            via_proxy: false,
        }),
        Hop::Refuse { from, why } => Err(refused(from, why)),
        Hop::Via(p) => {
            let tcp = tcp_to_async(&p.host, p.port)
                .await?
                .into_std()
                .map_err(at(Stage::Connect))?;
            let (p, host) = (p.clone(), host.to_string());
            let tcp = tokio::task::spawn_blocking(move || {
                let mut tcp = tcp;
                // 握手那几下是阻塞读写、带上限；握手完了清掉，交回非阻塞那一形。
                let blocking = |s: &TcpStream, on: bool| -> io::Result<()> {
                    s.set_nonblocking(!on)?;
                    let d = on.then_some(handshake);
                    s.set_read_timeout(d)?;
                    s.set_write_timeout(d)
                };
                blocking(&tcp, true).map_err(at(Stage::Connect))?;
                tunnel::handshake(&mut tcp, &p, &host, port).map_err(proxy_failed)?;
                blocking(&tcp, false).map_err(at(Stage::Connect))?;
                Ok::<_, StageErr>(tcp)
            })
            .await
            .map_err(|e| StageErr {
                stage: Stage::Proxy,
                io: io::Error::other(e),
            })??;
            Ok(OpenedAsync {
                tcp: tokio::net::TcpStream::from_std(tcp).map_err(at(Stage::Connect))?,
                via_proxy: true,
            })
        }
    }
}

/// 测试档不许出网：真开 TCP 的那个目的地（代理或目标）不是本机回环 ⇒ 当场 panic，不连、不解析名字。
#[cfg(any(test, feature = "test-support"))]
fn not_out_in_tests(host: &str) {
    assert!(
        upstream_url_core::upstream_is_loopback(host),
        "测试档不许出网：{host}"
    );
}

#[cfg(not(any(test, feature = "test-support")))]
fn not_out_in_tests(_host: &str) {}

/// 主机名去掉 IPv6 的方括号（`[::1]` ⇒ `::1`），解析与拼地址都照这一形。
pub(crate) fn bare(host: &str) -> &str {
    host.trim_start_matches('[').trim_end_matches(']')
}

/// 解析的结果（同步 · 异步两口共用）：解析不出 ⇒ 解析那一步；解析出来一个地址都没有 ⇒ 同样算解析那一步（`NotFound`）。
fn addresses(
    h: &str,
    got: io::Result<impl Iterator<Item = SocketAddr>>,
) -> Result<Vec<SocketAddr>, StageErr> {
    let addrs: Vec<SocketAddr> = got.map_err(at(Stage::Resolve))?.collect();
    if addrs.is_empty() {
        return Err(StageErr {
            stage: Stage::Resolve,
            io: io::Error::new(io::ErrorKind::NotFound, format!("{h}: no address")),
        });
    }
    Ok(addrs)
}

/// 真开 TCP 的那一处（同步）：先解析、再按解析出来的地址逐个连；有期限 ⇒ 几个地址合计不超过它。
fn tcp_to(host: &str, port: u16, deadline: Option<Duration>) -> Result<TcpStream, StageErr> {
    not_out_in_tests(host);
    let h = bare(host);
    let addrs = addresses(h, (h, port).to_socket_addrs())?;
    let tcp = connect_within(&addrs, deadline).map_err(at(Stage::Connect))?;
    let set = |tcp: &TcpStream| -> io::Result<()> {
        tcp.set_read_timeout(deadline)?;
        tcp.set_write_timeout(deadline)
    };
    set(&tcp).map_err(at(Stage::Connect))?;
    Ok(tcp)
}

/// 按先后逐个地址连，头一个连上的交回；都没连上 ⇒ 最后那一个的错。`deadline` 是几个地址合计的上限，用完了还没连上 ⇒ 超时。
#[expect(
    clippy::disallowed_methods,
    reason = "出网口：这台出站 TCP 只在这里与 `connect_async` 开，中转 · 探活都经 `open` 到这里"
)]
fn connect_within(addrs: &[SocketAddr], deadline: Option<Duration>) -> io::Result<TcpStream> {
    let Some(d) = deadline else {
        return TcpStream::connect(addrs);
    };
    let end = Instant::now() + d;
    let passed = || io::Error::new(io::ErrorKind::TimedOut, "connect: deadline passed");
    let mut last = passed();
    for a in addrs {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(passed());
        }
        match TcpStream::connect_timeout(a, left) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// 真开 TCP 的那一处（异步）：解析、再按解析出来的地址逐个连，都随 future 走。
async fn tcp_to_async(host: &str, port: u16) -> Result<tokio::net::TcpStream, StageErr> {
    not_out_in_tests(host);
    let h = bare(host);
    let addrs = addresses(h, tokio::net::lookup_host((h, port)).await)?;
    connect_async(&addrs).await.map_err(at(Stage::Connect))
}

#[expect(
    clippy::disallowed_methods,
    reason = "出网口：这台出站 TCP 只在这里与 `connect_within` 开，拨 SSH 那一跳经 `open_async` 到这里"
)]
async fn connect_async(addrs: &[SocketAddr]) -> io::Result<tokio::net::TcpStream> {
    tokio::net::TcpStream::connect(addrs).await
}

#[cfg(test)]
#[path = "../../../tests/backend/egress/lib_tests.rs"]
mod tests;

/// 拨它有确定结局的本机口（测试用）：只挂在这一处（出网口是最底下那一层）；拨号核心经 `pub use` 转出，后端的测试档经它用。
#[cfg(any(test, feature = "test-support"))]
#[expect(
    clippy::disallowed_methods,
    reason = "测试档的夹具：只在本机回环上绑一个口占着、不连出去"
)]
#[path = "../../../tests/backend/refusing_port.rs"]
pub mod refusing_port;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本 crate 的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
