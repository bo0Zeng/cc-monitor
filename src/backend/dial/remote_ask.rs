//! **本机后端问远端后端**的那一跳 —— 全后端**只此一处**。
//!
//! 「观测方沿它本来就拥有的那条连接去拉被观测方」（零新通道）。用它的：资产目录同步（`relay_route_core::backend_line` ＋ [`DialRemote`]）·
//! 两台之间的枢纽 · 公钥（[`ask_json`]）· 那台常驻的清单（[`ask_resident`]）· 部署计划（[`capture_full`]）· 端口转发与探测（[`REACH`]）· 远端屏的画面（[`open_picture`]：`picture` 用法的长通道）。
//!
//! 问那台的**常驻**还有一条路：本进程持有那台的常驻流（常驻那一位经 [`Table::hold_streams`] 交进来的 [`Streams`]）⇒ 经那条流问，
//! 不开 exec（[`ask_resident`] · [`hop`]，控制面转给别台那一跳经 [`over_stream`]）；没有那一条才走下面的 exec。
//! 经流那一问的期限 · 三态 · 码只住这里（[`over_stream`] · [`unasked`] · [`not_up`]）。
//!
//! # 形状（乙：池里那条连接上多开一个 capture exec）
//!
//! ```text
//!  调用方 ── ask_json(machine, cmd, args, 那几台, 对面) ──▶ 这一端的机器表按名字组请求 ──▶ DialRemote.run_coded(dial, "<落点> -- '--<cmd>' '--stdin-line'", stdin = args 一行)
//!                                          └─ ssh_dial::uses::capture（池里那条 SSH，多一个 exec 通道，不是新连接）
//! ```
//!
//! # 为什么是 capture 一次性子命令，不起远端流模式
//!
//! 流模式一起来就往 tmux server 装**全局** hook（`control/sessions/terminals/tmux_hook.rs::install_hooks`，载荷里烤着
//! **那个进程**的 pid）—— 一个用完就退的流会把 monitor 那条真流的 hook 盖成一个死 pid。
//! 老后端不认子命令会进流模式、第一行是 hello ⇒ capture 带 `abort_marker`，见到就收工、报「太旧」。
//!
//! # 那几台（[`Table`]）
//!
//! 怎么够到一台只看这一端的机器表（`~/.cc-monitor/machines.json`，读法住拨号层 `dial/machines.rs`，[`super::machines_now`]）：
//! 按名字组请求（[`super::request_named`]），线上没有谁交拨号。拨号请求里只有路径（`key_path`），没有私钥本体（凭据面 `K11`）。
//! 另记一样：对面的资产目录 id（按名字，只在本进程里，后端重启就空；`assets-sync` 拉过那台才有）。

use crate::common::said::Said;
use cmd_wire::machines::dial::{CaptureEnd, OLD_BACKEND_MARKER};
use copy_core::copy_text;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};

/// 命令写出去之后链路断了：那台做没做不知道（结局三态的「不知道」，不说成失败 · 离线）。
pub const UNSURE: &str = "unsure";

/// 那条命令没出本机（通道没开起来 · 那台的常驻流到期限还没接上；名字认不得另是 [`UNKNOWN_MACHINE`]）：码住 `cmd_wire::failed`（部署包同引那一份）。
pub use cmd_wire::failed::UNREACHABLE;

/// 问一台时写的名字认不得（不是 `"<local>"`、这一端的机器列表里也没有）：码住 `cmd_wire::failed`，判在 [`Table::unknown`] 一处。
pub use cmd_wire::failed::UNKNOWN_MACHINE;

/// 拉回来那一份（远端 stdout）的上限：与资产目录文件的读上限同一个数（目录本身就这么大封顶；那份文件的名字与上限只住声明表）；
/// 超了整份不收、回错。
pub(crate) const PULL_MAX_BYTES: cap_core::Cap = cap_core::Cap {
    bytes: 16 * 1024 * 1024,
    over: cap_core::Over::Reject,
};

/// 对面：在那台上跑一条一次性命令，交回它的 stdout。生产 = [`DialRemote`]（经 `dial` 的 capture）；判据用替身。
/// `stdin`= exec 之后写进那个进程 stdin 的字节（缺席 = 不写）；收的一侧用 CLI 面的「只读一行」入口。
pub trait Remote: Send + Sync {
    fn run<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;

    /// 同 [`Self::run`]，失败时**连那台 CLI 信封里的码一起交回**（[`Said`]）——
    /// 枢纽要把被写那台的 `stale` / `refused` / … 原码转给界面，不许压成一个。缺省实现：码缺席（替身不必各写一份）。
    fn run_coded<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        Box::pin(async move { self.run(dial, command, stdin).await.map_err(Said::from) })
    }
}

/// 那几台：怎么够到一台照这一端的机器表（按名字组请求）＋ 对面的资产目录 id（按名字记，只在本进程里，后端重启就空）。
/// 生产只有一张（[`REACH`]，现读机器表）；判据各给一张固定的（`Table::of`，住判据那一份 `remote_ask_peers.rs`）。
pub struct Table {
    /// `None` ⇒ 现读这一端的机器表（[`super::machines_now`]）。
    fixed: Mutex<Option<Vec<super::Host>>>,
    /// 名字 → 对面的资产目录 id（`assets-sync` 拉过那台才有）。
    peers: Mutex<BTreeMap<String, String>>,
    /// 本进程持有的各台常驻流（[`Streams`]；常驻那一位起各台常驻流时交进来，一次性进程里没有）。
    streams: OnceLock<Arc<dyn Streams>>,
}

/// 本进程那一张（现读这一端的机器表）。
pub static REACH: Table = Table {
    fixed: Mutex::new(None),
    peers: Mutex::new(BTreeMap::new()),
    streams: OnceLock::new(),
};

impl Table {
    /// 交进本进程持有的各台常驻流（常驻那一位起各台常驻流时一次）：之后问那几台的常驻先经它们（[`ask_resident`]）。
    pub fn hold_streams(&self, streams: Arc<dyn Streams>) {
        if self.streams.set(streams).is_err() {
            tracing::warn!("remote ask: streams handed in twice; keeping the first");
        }
    }

    /// 此刻的机器表。
    pub fn hosts(&self) -> Vec<super::Host> {
        match &*self.fixed.lock().unwrap_or_else(|e| e.into_inner()) {
            Some(h) => h.clone(),
            None => super::machines_now(),
        }
    }

    /// 机器表里有没有叫这个名字的那一台。
    pub fn has(&self, machine: &str) -> bool {
        self.hosts().iter().any(|h| h.name() == machine)
    }

    /// 机器表里「连这台」的那几台的名字（照表里的先后）：「每一台都做一趟」（`assets-sync`）· 可达那一列说的就是它们。
    pub fn connected(&self) -> Vec<String> {
        self.hosts()
            .iter()
            .filter(|h| h.connect)
            .map(|h| h.name().to_string())
            .collect()
    }

    /// 跨台那几条（`chores-merge` · `sessions-needs-merge` · `history-search-merge` · `groups-read` · 退出前的 `machine-interrupts`）问哪几台：
    /// 本机 ＋ [`Table::connected`]（照表里的先后）。问的一方不交名单。
    pub fn asked(&self) -> Vec<cmd_wire::Machine> {
        std::iter::once(cmd_wire::Machine::local())
            .chain(self.connected().into_iter().map(cmd_wire::Machine::named))
            .collect()
    }

    /// 这个名字认不认得：`"<local>"` · 机器列表里有的 ⇒ `None`；别的 ⇒ 码 [`UNKNOWN_MACHINE`]、那一句点出写的那个名字、
    /// 列出可选的名字（`"<local>"` 打头，再照机器列表的先后）。入参点名（[`Self::dial`]）与信封点名（`control::feeds::forward`）都先过它。
    pub fn unknown(&self, machine: &str) -> Option<Said> {
        let hosts = self.hosts();
        if machine == cmd_wire::LOCAL || hosts.iter().any(|h| h.name() == machine) {
            return None;
        }
        Some(unknown_machine(machine, &hosts))
    }

    /// 那台够不够得到：表里有 ⇒ 一份组好的拨号请求（用法 `capture`，[`DialRemote`] 拿去改成那一趟要的）；
    /// 名字认不得 ⇒ [`Self::unknown`] 那一份；`"<local>"`（本机不经拨号，调用方就地答）⇒ 码 `unreachable`；
    /// 表里那几格组不成请求（跳板成环 · 找不到 · 缺地址）⇒ 那一码那一句。
    pub fn dial(&self, machine: &str) -> Result<Value, Said> {
        if let Some(s) = self.unknown(machine) {
            return Err(s);
        }
        let hosts = self.hosts();
        if machine == cmd_wire::LOCAL && !hosts.iter().any(|h| h.name() == machine) {
            return Err(Said::new(UNREACHABLE, unreachable_message(machine)));
        }
        super::request_named(&hosts, machine, "capture", json!({}))
    }

    /// 对面的资产目录 id（没拉过 ⇒ `None`）。
    pub fn peer(&self, machine: &str) -> Option<String> {
        self.peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(machine)
            .cloned()
    }

    /// 记下对面的资产目录 id。
    pub fn set_peer(&self, machine: &str, id: &str) {
        self.peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(machine.to_string(), id.to_string());
    }
}

/// 「连这台」的那几台此刻：`[{origin, machine}]`（线上那一行住 cmd-wire，`assets-sync` 的回包带它）。
pub fn reach_rows(table: &Table) -> Vec<cmd_wire::assets::ReachRow> {
    table
        .connected()
        .into_iter()
        .map(|o| cmd_wire::assets::ReachRow {
            machine: table.peer(&o),
            origin: cmd_wire::Machine::named(o),
        })
        .collect()
}

/// 名字认不得那一份（[`Table::unknown`] 那一处：可选的名字 `"<local>"` 打头，再照机器列表的先后）。
fn unknown_machine(machine: &str, hosts: &[super::Host]) -> Said {
    let names: Vec<&str> = std::iter::once(cmd_wire::LOCAL)
        .chain(hosts.iter().map(|h| h.name()))
        .collect();
    unknown_machine_said(machine, &names)
}

/// 认不得那一份的唯一写法：码 [`UNKNOWN_MACHINE`]，那一句点出写的那个名字、列出可选的名字（照给的先后，分隔照 `plan.page.listSep`）。
/// 可选的是哪几台由问的那一条给：问远端那一跳交 `"<local>"` ＋ 机器列表；机器起停（`control::feeds`）交那一刻的各台（本机不在可选之列）。
pub fn unknown_machine_said(machine: &str, names: &[&str]) -> Said {
    let sep = copy_text("plan.page.listSep", &[]);
    Said::new(
        UNKNOWN_MACHINE,
        copy_text(
            "beRemoteAsk.unknownMachine.say",
            &[("machine", machine), ("names", &names.join(&sep))],
        ),
    )
}

/// 够不到那台时给的那句话（不猜、不回落）。
pub fn unreachable_message(machine: &str) -> String {
    copy_text(
        "beRemoteAsk.unreachableMessage.say",
        &[("machine", machine)],
    )
}

// ───────────────────────── 经那台的常驻流问一条 ─────────────────────────

/// 经常驻流交给那台的一问：命令 · 入参 · 跟在那一行后面的原样体 · 出口声明 · 看的人的时区（IANA 名）。
pub struct StreamAsk<'a> {
    pub cmd: &'a str,
    pub args: Value,
    pub body: Option<Vec<u8>>,
    pub view: Option<&'a Value>,
    pub tz: &'a str,
}

/// 经常驻流那一问没问成：到期限那一条还没接上（断在要人动手的那一步也算）· 连那台的客户端交的那一份。
#[derive(Debug)]
pub enum StreamFail {
    NotUp,
    Call(resident_client::client::CallError),
}

/// 经常驻流那一问的结局（[`Streams::ask`]）。
pub type StreamGot<'a> =
    Pin<Box<dyn Future<Output = Result<cmd_wire::frame::Answer, StreamFail>> + Send + 'a>>;

/// **本进程持有的各台常驻流**（生产 ＝ 控制面那张表，常驻那一位起各台常驻流时经 [`Table::hold_streams`] 交进来；判据用替身）。
/// 只管找到那一条、等它接上、经它发出去；码 · 三态 · 那一句都在 [`over_stream`]。
pub trait Streams: Send + Sync {
    /// 本进程有那台的常驻流 ⇒ 等它接上（至多到 `deadline`）、经它发这一问；没有那一条 ⇒ `None`。
    fn ask<'a>(
        &'a self,
        machine: &'a str,
        ask: StreamAsk<'a>,
        deadline: tokio::time::Instant,
    ) -> Option<StreamGot<'a>>;
}

/// 经常驻流问的那一问，发起方愿意等多久换成的截止时刻。
#[expect(
    clippy::disallowed_methods,
    reason = "不是本后端的定时器：发起方那一份期限原样换成连那台的客户端要的那一刻，交它去等"
)]
fn stream_deadline(total: crate::platform::child::Deadline) -> tokio::time::Instant {
    tokio::time::Instant::now() + std::time::Duration::from_millis(total.as_ms())
}

/// 发起方没带期限时，经常驻流转过去那一问等多久（帧面的调用方都带 `within_ms`；这只是兜底）。
const STREAM_WITHOUT_DEADLINE: crate::platform::child::Deadline =
    crate::platform::child::Deadline::secs(60);

/// 发起方那一份截止时刻（`within_ms` 换成的 [`crate::platform::child::Until`]）换成经常驻流那一问的截止时刻：
/// 转给别台那一跳（`feeds::forward`）经它，不自己算；没带 ⇒ 兜底 60 s。
pub fn stream_deadline_of(until: Option<crate::platform::child::Until>) -> tokio::time::Instant {
    stream_deadline(until.map_or(STREAM_WITHOUT_DEADLINE, |u| {
        crate::platform::child::Deadline::millis(u.left_ms())
    }))
}

/// 那一问没出这一端（那台没有接上的一条 · 到期限还没接上）那一份：码 [`UNREACHABLE`]、那一句说那台离线。
pub fn not_up(machine: &str) -> Said {
    Said::new(UNREACHABLE, copy_core::offline(machine))
}

/// **经那台的常驻流问一条**（`forward` 与 [`ask_resident`] 同走这一条）：本进程没有那台的流 ⇒ `None`（调用方自己定怎么办）；
/// 有 ⇒ 那台的应答，或没问成照结局三态换好的那一份（到期限没接上 ⇒ [`not_up`]；客户端那一份 ⇒ [`unasked`]）。
pub async fn over_stream(
    streams: &dyn Streams,
    machine: &str,
    ask: StreamAsk<'_>,
    deadline: tokio::time::Instant,
) -> Option<Result<cmd_wire::frame::Answer, Said>> {
    let got = streams.ask(machine, ask, deadline)?.await;
    Some(got.map_err(|f| match f {
        StreamFail::NotUp => not_up(machine),
        StreamFail::Call(e) => unasked(e, machine),
    }))
}

/// 经常驻流那一问没问成 ⇒ 结局三态（没发出 · 那台说了 · 不知道）。能不能证明没发出只问连常驻那一层那一份（`backend_route::layer_call_error` ＋ `provably_not_sent`），这里不另判：
/// - 那台拒了 ⇒ 码 · 那一句 · 那台写好的复制详情 · `data` 原样；
/// - 那台事前就说了（握手时说做不到 · 形状对不上 · 不认）· 本侧撤的 · 能证明没发出的 ⇒ 连那台的客户端那一码与那一句（`CallError::code` · `Display`）；
/// - 路上那一层拿不准发没发出（写出去之后断开 · 等回话超时）⇒ 码 [`UNSURE`]，不说成离线 · 失败。
pub fn unasked(e: resident_client::client::CallError, machine: &str) -> Said {
    use comms_inward::backend_route::{layer_call_error, provably_not_sent};
    use comms_inward::chan::wire::{self as w, Withdraw};
    use resident_client::client::CallError;
    match e {
        CallError::Remote(r) => {
            // 那台写好的复制详情原样带回（原样透传：不当原话、不再按这台写一份）。
            let f = Said::new(&r.code, r.said).with_written(r.detail);
            match r.data {
                Some(d) => f.with_data(d),
                None => f,
            }
        }
        // 那台不认这条命令（握手时就没报它，一个字节没发）：那一句点那台的名字（同 exec 那一支，客户端那一层只说「那台」）。
        CallError::Unsupported { .. } => {
            Said::new(cmd_wire::UNKNOWN_COMMAND, copy_core::backend_old(machine))
        }
        e => {
            let layered = layer_call_error(&e, 0).error;
            match &layered {
                // 只有路上那一层、又证明不了没发出的，才是「不知道」；那台说了的（握手时就说做不到 · 形状对不上 · 不认）· 本侧撤的 ·
                // 能证明没发出的，照客户端那一码与那一句。
                w::CallError::Hop { why, .. } if !provably_not_sent(&layered) => {
                    let said = match (why, &e) {
                        (w::HopFault::Dropped, _) => link_cut(machine),
                        // 那台不认撤单的那一句已经说了「结果未知」，不再套一层。
                        (
                            _,
                            CallError::Timeout {
                                withdraw: Withdraw::NotOffered,
                                ..
                            },
                        ) => e.to_string(),
                        _ => copy_text("beRemoteAsk.run.overrun", &[("why", &e.to_string())]),
                    };
                    Said::new(UNSURE, said)
                }
                _ => Said::new(e.code(), e.to_string()),
            }
        }
    }
}

/// 问可达表里那一台跑一条**帧命令的 CLI 面**（`--<cmd> --stdin-line`），
/// 入参类型序列化的那一份一行写进它的 stdin，它 stdout 那一行按回包类型解。两台之间那几件的枢纽（`assets/hub.rs`）· 公钥推送 · 偏好迁移用它；
/// 命令行里只有落点与两个旗标（同 `assets-sync` 推那一趟），载荷走 stdin（远端登录 shell 是什么都同读）。
/// `tz` ＝ 看的人那一台的时区（引起这一趟的请求信封里那一格）：经 [`crate::wire::cli_words::TZ_FLAG`] 转给那台，它回的「几点」照它写。
pub async fn ask_json<C: crate::wire::typed::Command>(
    machine: &str,
    req: &C::Req,
    tz: &crate::common::time::Tz,
    table: &Table,
    remote: &dyn Remote,
) -> Result<C::Reply, Said>
where
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let dial = table.dial(machine)?;
    ask_via(&dial, machine, C::NAME, req, tz, remote).await
}

/// 那台的回包按回包类型解；解不出 ⇒ 码 `backend_differs`、说那台后端版本不同，解码器那一句进原话。
pub fn reply_of<R: serde::de::DeserializeOwned>(
    machine: &str,
    cmd: &str,
    v: Value,
) -> Result<R, Said> {
    serde_json::from_value(v).map_err(|e| {
        let raw = format!("{cmd}: {e}");
        // 只取那一句的调用方（没有详情位）也不丢解码器那一句：记一行日志。
        tracing::warn!("remote ask: {machine}: reply does not parse: {raw}");
        Said::new("backend_differs", copy_core::backend_differs(machine)).and_raw(Some(&raw))
    })
}

async fn ask_via<Req: serde::Serialize, Reply: serde::de::DeserializeOwned>(
    dial: &Value,
    machine: &str,
    cmd: &str,
    req: &Req,
    tz: &crate::common::time::Tz,
    remote: &dyn Remote,
) -> Result<Reply, Said> {
    let args = serde_json::to_value(req).map_err(|e| Said::from(e.to_string()))?;
    let flag = crate::wire::cli_words::cli_flag(cmd);
    let zone = tz.iana_name();
    let argv = [
        flag.as_str(),
        crate::wire::cli_words::STDIN_LINE_FLAG,
        crate::wire::cli_words::TZ_FLAG,
        zone.as_str(),
    ];
    let v = exchange(
        dial,
        machine,
        &relay_route_core::backend_line(&argv),
        format!("{args}\n"),
        remote,
    )
    .await?;
    reply_of(machine, cmd, v)
}

/// 问那一台的**常驻**跑一条帧命令：问到的是那台热着的那一个（它的缓存 · 备忘都在），不在那台起一个冷进程。
/// 本进程持有那台的常驻流（[`Table::hold_streams`]）⇒ 经它问（[`Streams::ask`]，没问成照 [`not_up`] · [`unasked`]，等回话到期同 exec 交 `timed_out`）；
/// 没有 ⇒ 开一个 exec 跑 `--resident-call --stdin-line`
/// （命令名与入参一行进 stdin），那台常驻没在跑 ⇒ `resident_absent`（那一句说那台的名字）。
/// `total` ＝ 发起方这一问愿意等多久（[`crate::platform::child::Deadline::within`] 算好的），经期限口交给那台、本机也只等这么久。
pub async fn ask_resident<C: crate::wire::typed::Command>(
    machine: &str,
    req: &C::Req,
    tz: &crate::common::time::Tz,
    total: crate::platform::child::Deadline,
    table: &Table,
    remote: &dyn Remote,
) -> Result<C::Reply, Said>
where
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let left = match streamed::<C>(machine, req, tz, total, table).await {
        Ok(got) => return got,
        Err(left) => left,
    };
    let dial = table.dial(machine)?;
    resident_on::<C>(&dial, machine, req, tz, left, remote).await
}

/// [`ask_resident`] 经那台常驻流的那一支。`Err(还剩多久)` ⇒ 调用方回落 exec、只等这么久：本进程没有那台的流（整份 `total`），
/// 或那一条交回没接上而期限还没到（剩下的；exec 照样问得到那台常驻，常驻不在也照实说 `resident_absent`）。生产那一份（控制面的常驻流）
/// 只在断在要人动手的那一步时马上交没接上；在退避 · 在重接时等它接上、至多到期限（到了就是下面那一句）。
/// 没接上又到了期限 ⇒ 一问都没发：[`not_up`]。
async fn streamed<C: crate::wire::typed::Command>(
    machine: &str,
    req: &C::Req,
    tz: &crate::common::time::Tz,
    total: crate::platform::child::Deadline,
    table: &Table,
) -> Result<Result<C::Reply, Said>, crate::platform::child::Deadline>
where
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let Some(streams) = table.streams.get() else {
        return Err(total);
    };
    let args = match serde_json::to_value(req) {
        Ok(a) => a,
        Err(e) => return Ok(Err(Said::from(e.to_string()))),
    };
    let zone = tz.iana_name();
    let ask = StreamAsk {
        cmd: C::NAME,
        args,
        body: None,
        view: None,
        tz: &zone,
    };
    let deadline = stream_deadline(total);
    let Some(asking) = streams.ask(machine, ask, deadline) else {
        return Err(total);
    };
    let got = match asking.await {
        Ok(a) => Ok(a),
        Err(StreamFail::NotUp) => {
            let left = left_until(deadline);
            if left.as_ms() > 0 {
                return Err(left);
            }
            Err(not_up(machine))
        }
        // 等回话到期：与 exec 那一支同一个码同一句（只读的扇出照 `timed_out` 分，`hop` 经 [`three_state`] 换成「不知道」）。
        Err(StreamFail::Call(resident_client::client::CallError::Timeout { .. })) => {
            Err(Said::new(
                crate::wire::listen::CALL_TIMED_OUT,
                crate::wire::listen::call_timed_out(machine, total),
            ))
        }
        Err(StreamFail::Call(e)) => Err(unasked(e, machine)),
    };
    Ok(got.and_then(|a| reply_of(machine, C::NAME, a.data.unwrap_or(Value::Null))))
}

/// 到 `deadline` 还剩多久（已过 ⇒ 零）：经流没接上、回落 exec 时只等剩下的。
#[expect(
    clippy::disallowed_methods,
    reason = "不是本后端的定时器：只读一次钟，算发起方那一份期限还剩多少交给回落的那一问"
)]
fn left_until(deadline: tokio::time::Instant) -> crate::platform::child::Deadline {
    let left = deadline.saturating_duration_since(tokio::time::Instant::now());
    crate::platform::child::Deadline::millis(u64::try_from(left.as_millis()).unwrap_or(u64::MAX))
}

/// [`ask_resident`] exec 那一支拨号组好之后那一段（[`hop`] 先自己组拨号：组不出就是没发出）。
async fn resident_on<C: crate::wire::typed::Command>(
    dial: &Value,
    machine: &str,
    req: &C::Req,
    tz: &crate::common::time::Tz,
    total: crate::platform::child::Deadline,
    remote: &dyn Remote,
) -> Result<C::Reply, Said>
where
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let call = crate::wire::listen::ResidentCall {
        cmd: C::NAME.to_string(),
        args: serde_json::to_value(req).map_err(|e| Said::from(e.to_string()))?,
    };
    let line = serde_json::to_string(&call).map_err(|e| Said::from(e.to_string()))?;
    let ms = total.as_ms().to_string();
    let zone = tz.iana_name();
    let argv = [
        crate::wire::cli_words::RESIDENT_CALL_FLAG,
        crate::wire::cli_words::STDIN_LINE_FLAG,
        crate::wire::cli_words::WITHIN_MS_FLAG,
        ms.as_str(),
        crate::wire::cli_words::TZ_FLAG,
        zone.as_str(),
    ];
    let command = relay_route_core::backend_line(&argv);
    let asked = exchange(dial, machine, &command, format!("{line}\n"), remote);
    let v = match crate::platform::child::bounded(total, asked).await {
        Ok(got) => got,
        Err(after) => Err(Said::new(
            crate::wire::listen::CALL_TIMED_OUT,
            crate::wire::listen::call_timed_out(machine, after),
        )),
    }
    .map_err(|s| match s.code.as_deref() {
        Some(crate::wire::listen::CALL_ABSENT) => {
            s.wrap(|_| crate::wire::listen::call_absent(machine))
        }
        _ => s,
    })?;
    reply_of(machine, C::NAME, v)
}

/// [`hop`] 交给那台最多等多久（发起方给得更短 ⇒ 照发起方）。
const HOP_CAP: crate::platform::child::Deadline = crate::platform::child::Deadline::secs(10);

/// 这几个码说的是那条命令没到那台跑：通道没开起来 · 那台常驻没在跑 · 那台后端不认这条命令（分派之前就拒了）·
/// 经常驻流时本侧在等的满了（没入队）· 名字认不得（组不出拨号）。
const NOT_RUN: [&str; 5] = [
    UNREACHABLE,
    UNKNOWN_MACHINE,
    crate::wire::listen::CALL_ABSENT,
    cmd_wire::UNKNOWN_COMMAND,
    cmd_wire::TOO_MANY_PENDING,
];

/// **跨台那一跳**：写只住会话所在那台的东西（会话输入队 · 收件箱），会话在别台 ⇒ 经 [`ask_resident`] 把同一条交给那台的常驻。
/// `here` ＝ 同一份入参、`machine` 已换成那台眼里的本机。本机一个字节不写、不攒着回头再发：组不出拨号（一问都没发）⇒ `offline`，
/// 问了之后没问成的照 [`three_state`] 换成结局三态。`machine` 没有名字（本机）⇒ `bad_args`：本机的调用方就地做，不走这里。
pub async fn hop<C: crate::wire::typed::Command>(
    machine: &cmd_wire::Machine,
    here: &C::Req,
    ours: &[&str],
    tz: &crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &Table,
    remote: &dyn Remote,
) -> Result<C::Reply, Said>
where
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let Some(host) = machine.host_name() else {
        return Err(crate::common::said::Said::new(
            "bad_args",
            crate::common::contract::malformed_said("`machine` must name a machine"),
        ));
    };
    let total = crate::platform::child::Deadline::within(HOP_CAP, until);
    let left = match streamed::<C>(host, here, tz, total, table).await {
        Ok(got) => return got.map_err(|s| three_state(s, ours)),
        Err(left) => left,
    };
    let dial = table.dial(host).map_err(|s| s.recoded("offline"))?;
    resident_on::<C>(&dial, host, here, tz, left, remote)
        .await
        .map_err(|s| three_state(s, ours))
}

/// 跨台写命令问一台没问成的那一份 ⇒ 结局三态（没发出 · 那台说了 · 不知道），只此一份：[`hop`] 用它；扇出的写命令（sessions-batch · terminals-end）拿 [`ask_apiece`] 那一格也过它。
/// - `ours`（这一条码表里的码）里的一个 ⇒ 那台说了，原样交回；
/// - 能证明那条命令没到那台跑（[`NOT_RUN`]）⇒ `offline`；
/// - 别的（写出去之后断 · 等回话超时 · 回包解不出 · 那台答了码表外的码 …）⇒ [`UNSURE`]；超时那一句套进 `beRemoteAsk.run.overrun`。
///
/// 换码时那一句 · 原话 · 写好的详情照带、data 不带。只读的扇出不过这一道：它们照原来的码分（如 `timed_out`）。
pub fn three_state(s: Said, ours: &[&str]) -> Said {
    match s.code.as_deref() {
        Some(c) if ours.contains(&c) => s,
        Some(c) if NOT_RUN.contains(&c) => s.recoded("offline"),
        Some(crate::wire::listen::CALL_TIMED_OUT) => s
            .recoded(UNSURE)
            .wrap(|said| copy_text("beRemoteAsk.run.overrun", &[("why", said)])),
        _ => s.recoded(UNSURE),
    }
}

/// 一台的结局：答回来的那一份 · 那台的码与那一句。
pub(crate) type Asked<R> = (cmd_wire::Machine, Result<R, Said>);

/// **一问问几台**（跨台合并那几条：本机后端自己扇出、并好再答，界面不当信差）：几台问同一份入参，经 [`ask_apiece`]。
pub async fn ask_each<'a, C, F>(
    machines: &[cmd_wire::Machine],
    req: &'a C::Req,
    local: F,
    tz: &'a crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &'a Table,
    remote: &'a dyn Remote,
) -> Result<Vec<Asked<C::Reply>>, Said>
where
    C: crate::wire::typed::Command,
    C::Req: serde::Serialize + Sync,
    C::Reply: serde::de::DeserializeOwned + Send + 'a,
    F: Future<Output = Result<C::Reply, Said>> + Send + 'a,
{
    let asks = machines.iter().map(|m| (m.clone(), req)).collect();
    ask_apiece::<C, _, _, _>(asks, |_| local, tz, until, table, remote).await
}

/// **一问问几台、每台各一份入参**：本机那一台的那一份交给 `local` 答（同进程，不经 SSH），
/// 别的每台经 [`ask_resident`] 拿它那一份问它的常驻（几台同时问）。结局照 `asks` 的先后、一台一格（重名的只问头一份）：
/// 那台够不着 · 常驻不在 · 答了失败 ⇒ 那一格是那台的码与那一句，别台照常。
/// 等多久只归发起方：`until` ＝ 发起方给的截止时刻，每台都只等到那一刻；问到别的台而它缺 ⇒ `Err`（`bad_args` 那一句），这里不自己定一个。
pub async fn ask_apiece<'a, C, Q, L, F>(
    asks: Vec<(cmd_wire::Machine, Q)>,
    local: L,
    tz: &'a crate::common::time::Tz,
    until: Option<crate::platform::child::Until>,
    table: &'a Table,
    remote: &'a dyn Remote,
) -> Result<Vec<Asked<C::Reply>>, Said>
where
    C: crate::wire::typed::Command,
    C::Req: serde::Serialize + Sync,
    Q: std::borrow::Borrow<C::Req> + Send + 'a,
    C::Reply: serde::de::DeserializeOwned + Send + 'a,
    L: FnOnce(Q) -> F,
    F: Future<Output = Result<C::Reply, Said>> + Send + 'a,
{
    let mut seen: Vec<(cmd_wire::Machine, Q)> = Vec::new();
    for (m, q) in asks {
        if !seen.iter().any(|(s, _)| *s == m) {
            seen.push((m, q));
        }
    }
    let remote_named = seen.iter().any(|(m, _)| !m.is_local());
    let total = match until {
        Some(u) => crate::platform::child::Deadline::millis(u.left_ms()),
        None if remote_named => {
            return Err(crate::common::contract::malformed_said(
                "`within_ms` is required when asking another machine: how long to wait belongs to the asker",
            )
            .coded("bad_args"))
        }
        None => crate::platform::child::Deadline::millis(0),
    };
    let mut local = Some(local);
    let mut machines = Vec::with_capacity(seen.len());
    let mut asks: Vec<Asking<'a, C::Reply>> = Vec::new();
    for (m, q) in seen {
        if m.is_local() {
            match local.take() {
                Some(f) => asks.push(Box::pin(f(q))),
                None => unreachable!("本机那一台只列一次（上面去过重）"),
            }
        } else {
            let name = m.host_name().unwrap_or_default().to_string();
            asks.push(Box::pin(async move {
                let req = <Q as std::borrow::Borrow<C::Req>>::borrow(&q);
                ask_resident::<C>(&name, req, tz, total, table, remote).await
            }));
        }
        machines.push(m);
    }
    let got = all(asks).await;
    Ok(machines.into_iter().zip(got).collect())
}

/// 问一台的那一趟（本机那一问 · 别台的常驻那一问同一形，交给 [`all`] 同时等）。
type Asking<'a, R> = Pin<Box<dyn Future<Output = Result<R, Said>> + Send + 'a>>;

/// 几个问法同时等、都回来才交（照交进来的先后）。
async fn all<'a, T>(mut asks: Vec<Pin<Box<dyn Future<Output = T> + Send + 'a>>>) -> Vec<T> {
    let mut out: Vec<Option<T>> = asks.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut waiting = false;
        for (f, slot) in asks.iter_mut().zip(out.iter_mut()) {
            if slot.is_none() {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => *slot = Some(v),
                    std::task::Poll::Pending => waiting = true,
                }
            }
        }
        if waiting {
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })
    .await;
    out.into_iter().flatten().collect()
}

/// 跑那一条命令、读它 stdout 那一行 JSON（那台不认这条子命令 ⇒ 说那台太旧；写出去之后断了 ⇒ 那一句点那台的名字）。
async fn exchange(
    dial: &Value,
    machine: &str,
    line: &str,
    stdin: String,
    remote: &dyn Remote,
) -> Result<Value, Said> {
    let out = remote
        .run_coded(dial, line.to_string(), Some(stdin))
        .await
        .map_err(|s| match s.code.as_deref() {
            Some(cmd_wire::UNKNOWN_COMMAND) => s.wrap(|_| copy_core::backend_old(machine)),
            Some(UNSURE) => s.wrap(|_| link_cut(machine)),
            _ => s,
        })?;
    serde_json::from_str(out.trim()).map_err(|e| {
        tracing::warn!("reply from {machine} is not JSON: {e}");
        Said::from(copy_core::reply_unreadable(machine))
    })
}

// ───────────────────────── 生产那一个对面：经 dial 的 capture ─────────────────────────

/// 经本机常驻后端池里那条 SSH 连接跑 capture（`ssh_dial::uses::capture`，与 monitor 开的链路同一个池，零新连接）。
pub struct DialRemote;

/// 一份组好的拨号请求（[`Table::dial`] · [`crate::dial::request_named`] 那一形）⇒「capture 这一条命令」的拨号请求
/// （照类型组；纯，抽出来是为了判据 —— 载荷真进了 `capture.stdin`，不靠真 sshd 也验得动）。
pub(crate) fn for_capture(
    dial: &Value,
    command: String,
    stdin: Option<String>,
) -> Result<crate::dial::DialRequest, Said> {
    let mut req = crate::dial::read_request(dial)?;
    req.use_ = crate::dial::Use::Capture;
    req.command = command;
    req.capture = Some(crate::dial::CaptureOpts {
        max_bytes: PULL_MAX_BYTES.as_len(),
        abort_marker: Some(OLD_BACKEND_MARKER.to_string()),
        stdin,
    });
    req.stages = false;
    req.probe = false;
    Ok(req)
}

impl Remote for DialRemote {
    fn run<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        Box::pin(async move {
            self.run_coded(dial, command, stdin)
                .await
                .map_err(crate::common::said::IntoNote::into_note)
        })
    }

    fn run_coded<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        Box::pin(async move {
            let req = for_capture(dial, command, stdin)?;
            pull_over_coded(async move { ssh_dial::uses::capture(&req).await }).await
        })
    }
}

/// 一个 `spawn` 出去的任务，**句柄被丢 ⇒ 任务被收**。
///
/// tokio 的 `JoinHandle` 被丢是**脱钩**（任务照跑），不是收。攥着池里那条 SSH 连接一格通道的内层任务（端口转发 · 测试连接那条链路）
/// 包在它里面：调用方帧期限到点 ⇒ monitor 补发 `cancel` ⇒ 后端打断的是**外层** future —— 句柄若只是被丢，内层那一格就**永远占着**。
pub(crate) struct AbortOnDrop(pub(crate) tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// 跑一趟收全（生产 = `ssh_dial::uses::capture`），把结果判成 stdout 或一句错。收全那一趟就是这个 future 的一部分：
/// 外层被丢（`cancel` 打断）⇒ 它一起被丢、那一格放掉。**抽出来是为了判据**（替身交一个永不答 / 答好了的结果，不需要真 SSH）。
/// 失败时那台的 CLI 失败信封（`cmd_wire::failed::Failed`）读得出来 ⇒ 那一句 · 码 · 写好的详情 · data 整份带上；
/// 只要话的调用方取 `.said`（原话已在造它那一处记了一行日志）。
pub(crate) async fn pull_over_coded<F>(capture: F) -> Result<String, Said>
where
    F: Future<Output = Result<crate::dial::Captured, ssh_dial::DialFail>>,
{
    let got = capture.await.map_err(|f| {
        if f.maybe_sent {
            // exec 交出去之后断了（没答复 · stdin 写到一半）：那台可能已在跑 ⇒ 同写出去之后断，码 `unsure`；
            // 拨号核心那一句进原话、它写好的复制详情照带。
            let s = hop_dropped().and_raw(Some(&f.said));
            match f.detail {
                Some(d) => s.with_written(d),
                None => s,
            }
        } else {
            // 通道没开起来：那条命令没出本机 ⇒ 码 `unreachable`（能证明没发出）。
            Said::new(UNREACHABLE, unreachable(&f))
        }
    })?;
    settle_pulled(&got)
}

/// 没开成 ⇒「那台够不着」那一句，带拨号核心写好的那一句。
fn unreachable(f: &ssh_dial::DialFail) -> String {
    copy_text("beRemoteAsk.run.unreachable", &[("why", &f.said)])
}

/// **原样收全**一条一次性命令（退出码 · stdout · stderr 三样都交回，不替调用方判退出码）：部署计划那两问
/// （`uname` · 扫身份戳）要的正是这三样 —— `grep` 退出 1 是「一个都没有」，不是失败。拨号请求同 [`for_capture`]。
pub async fn capture_full(dial: &Value, command: String) -> Result<crate::dial::Captured, String> {
    // 组不成（契约错）只成那一句交给装机那一层（`deploy::Exec` 只收一句）：原话记一行日志。
    let req = for_capture(dial, command, None).map_err(crate::common::said::IntoNote::into_note)?;
    ssh_dial::uses::capture(&req)
        .await
        .map_err(|f| unreachable(&f))
}

/// 画面那一形搬起来的那一下：拿上行读的那一头 · 下行写的那一头，搬到任一头走了，交回那台 stderr 的末尾。
pub type Carry = Box<
    dyn FnOnce(
            tokio::io::DuplexStream,
            tokio::io::DuplexStream,
        ) -> crate::wire::spec::FlowFuture<Vec<u8>>
        + Send,
>;

/// **画面那一形**（用法 `picture`：族里为画面单拨的小窗口那一条）：照这一端的机器表，在池里那台的连接上开一条通道跑
/// `<落点> -- <argv…>`（远端屏 `--screen-attach`）。开成 ⇒ 交回「搬起来」那一下（[`Carry`]，`ssh_dial::uses::Opened::carry`）；
/// 够不着那台 ⇒ 码 `unreachable`，拨号核心写好的那一句进句子、它写好的复制详情照抄。
pub async fn open_picture(machine: &str, argv: &[&str]) -> Result<Carry, Said> {
    let dial = REACH.dial(machine)?;
    let mut req = super::read_request(&dial)?;
    req.use_ = super::Use::Picture;
    req.command = relay_route_core::backend_line(argv);
    req.stages = false;
    req.probe = false;
    let opened = ssh_dial::uses::open(&req, &super::StageSink::new(false), |_| {})
        .await
        .map_err(|f| {
            // 拨号核心写好的那一份复制详情照抄（不当原话再包一层）。
            let s = Said::new(UNREACHABLE, unreachable(&f));
            match f.detail {
                Some(d) => s.with_written(d),
                None => s,
            }
        })?;
    Ok(Box::new(
        move |up, down| -> crate::wire::spec::FlowFuture<Vec<u8>> {
            Box::pin(opened.carry(up, down))
        },
    ))
}

/// ssh 自己出错（没连上 · 认证没过 · 中途断开）的退出码（`man ssh`：「exits with 255 if an error occurred」）。
const SSH_OWN_FAILURE: u32 = 255;

/// 「与 <那台> 的链路中途中断 · 结果未知」那一句（`machine` ＝ 给人看的称呼）。
fn link_cut(machine: &str) -> String {
    copy_text("beRemoteAsk.run.linkCut", &[("machine", machine)])
}

/// 命令写出去之后链路断了 ⇒ 码 [`UNSURE`]；这里不知道那台叫什么，说「那台」，[`exchange`] 换成名字。
fn hop_dropped() -> Said {
    Said::new(UNSURE, link_cut(&copy_core::peer_machine()))
}

/// 一次性子命令的结果那一行 → 它的 stdout（老后端 · 非 0 退出 · 超上限各是一句错）。
/// 非 0 退出时把那台 CLI 信封里的码一起交回（[`Said`]）。
fn settle_pulled(got: &crate::dial::Captured) -> Result<String, Said> {
    let stdout = got.stdout.as_str();
    if stdout.contains(OLD_BACKEND_MARKER) {
        // 那台的后端不认这条子命令（掉进了流模式）：码同「不认这条命令」，话按码取；知道那台名字的调用方换成名字（[`ask`]）。
        return Err(Said::new(
            cmd_wire::UNKNOWN_COMMAND,
            copy_core::backend_old(&copy_core::peer_machine()),
        ));
    }
    if got.exit_code() != Some(0) {
        let stderr = got.stderr.as_str();
        // 照通道怎么收尾先说的那一句（信封之后、原样 stderr 之前）。
        let by_end = match &got.ended {
            // 这一跳的连接断了，不是那台的命令失败：拨号核心没等到 Close 链路就没了；
            // 或 ssh 自己出错退 255、那台一个字不回。命令已经写出去了，那台做没做不知道。
            CaptureEnd::Dropped => Some(hop_dropped()),
            CaptureEnd::Exited {
                code: SSH_OWN_FAILURE,
            } if stderr.trim().is_empty() => Some(hop_dropped()),
            // 那台的进程被信号杀掉 ⇒ 照信号说。
            CaptureEnd::Signaled { signal } => Some(Said::from(copy_text(
                "beRemoteAsk.run.signaled",
                &[("sig", signal)],
            ))),
            CaptureEnd::Exited { .. } | CaptureEnd::ClosedBare => None,
        };
        // 那台 CLI 面的失败信封（`cmd_wire::failed::Failed`，`wire::detail::emit_to` 那一份）：读得出来、带着那一句 ⇒
        // 整份交回 —— 那一句 · 码 · 那台写好的详情（`written`，投出去照抄）· data。
        if let Some(f) = serde_json::from_str::<cmd_wire::failed::Failed>(stderr.trim())
            .ok()
            .filter(|f| !f.said.trim().is_empty())
        {
            let said = Said::new(&f.code, f.said);
            let said = match f.data {
                Some(d) => said.with_data(d),
                None => said,
            };
            return Err(if f.detail.trim().is_empty() {
                said
            } else {
                said.with_written(f.detail)
            });
        }
        // 不是信封的原样 stderr 进原话（投出去进复制详情）；只取那一句的调用方（没有详情位）也不丢它：这里记一行日志。
        if !stderr.trim().is_empty() {
            tracing::warn!("remote ask: stderr: {}", stderr.trim());
        }
        return Err(match by_end {
            Some(said) => said.and_raw(Some(stderr)),
            None if stderr.trim().is_empty() => {
                Said::from(copy_text("beRemoteAsk.run.failedNoReason", &[]))
            }
            // 那一句只说「后端报错」。
            None => Said::with_raw(copy_text("beRemoteAsk.run.failed", &[]), stderr.trim()),
        });
    }
    if stdout.len() >= PULL_MAX_BYTES.as_len() {
        return Err(Said::from(copy_text(
            "beRemoteAsk.run.tooLarge",
            &[("max", &PULL_MAX_BYTES.bytes.to_string())],
        )));
    }
    Ok(stdout.to_string())
}

#[cfg(test)]
#[path = "../../../tests/backend/stream/remote_ask_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/dial/remote_ask_tests.rs"]
mod hop_tests;

// 判据用的「那几台」（替身）：跨台合并那几条的判据共用（上层的判据经 `test-support` 够到）。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../tests/backend/stream/remote_ask_peers.rs"]
pub mod test_peers;
