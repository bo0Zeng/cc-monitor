//! **拨号核心**：到一台远端的 SSH 的全部活 —— 后端（本机常驻那一个）与手机（`src/mobile/core-rs`）同一份。
//!
//! 多地址竞速 · 跳板（可多跳）· host key 校验（按一份库，[`known_hosts`]）· 鉴权（钥匙 · ssh-agent · 外部签名器 · 密码）·
//! keepalive · 按拨号身份复用（[`pool`]）· 开 channel 之后的几种用法（[`Use`]，含 PTY）· SFTP 客户端（[`sftp`]，写的规矩是参数）。
//!
//! 平台的事从 [`env`] 的几个口进：钥匙从哪来（[`env::KeySource`]）· 主机钥匙那份库（[`env::HostKeys`]）·
//! ssh-agent（[`env::Agent`]，只桌面有）· 复制详情那几行事实（[`env::Facts`]）。本 crate 不碰家目录、不读环境变量。
//!
//! # 一条链路上的字节（[`uses::run`]）
//!
//! ```text
//! 上行  stream / shell 时是原样写进 SSH channel 的字节；capture · forward 时不读（读到 EOF ＝ 对面走了）
//! 下行  ack 之前只有一种行 {"stage":{…}}（[`StageRow`]，契约 `cmd_wire::machines::dial`；阶段只经 [`stage`] 那几个构造函数造）：stages=true 时攒下的拨号阶段在 ack 之前一次写出；
//!       progress=true 时每过一步当场一行 {"stage":{"kind":"step","step":"tcp|banner|hostkey|auth|tunnel|channel"}}（[`step`]；不攒）
//!       然后恰好一行 ack（DialAck，`\n` 结尾）
//!       其后按用法：stream / shell 原样字节 · capture 一行 Captured 后结束 ·
//!       forward 每接进一条连接一行 {"accepted":n}
//! ```
//!
//! ack 把「断开」与「连上了但远端还没说话」分开；只带读的那一侧要的那几格（契约 `cmd_wire::machines::dial::DialAck`）。
//!
//! # 边界
//!
//! - 竞速不错开起拨（RFC 8305 那 250 ms 的阶梯做不了，本 crate 不许有「睡到点自己醒」的构件，后端那条 `no_timer_guard` 管到这里）：
//!   所有地址同时起拨，首个握手成功者胜、其余立即丢弃；给的顺序（last-good 排首）只决定同时完成时谁先被看到。
//! - 拨 SSH 那一跳的 TCP 经出网口的异步那一口（`egress::open_async`）开：拨号期限到了丢掉那一拨，停在 SYN 上的 socket 随之关掉。
//! - 平台 cfg：android 不算 linux。平台分叉各臂穷举、不写「其余平台」那一臂，android 那一臂明写：漏了就编不过
//!   （门禁 `androidbuild` · `mobile` 两格编手机两个 target）。

// 测试段可以用会自己醒来的构件（夹具的期限）；生产段的放行逐处写在调用点（`../clippy.toml`）。
// 测试段收尾时丢结果不写理由；生产段丢一个 `Result` 写 `.discard(Why::…)`。
#![cfg_attr(
    test,
    allow(
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        clippy::disallowed_methods,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok,
        reason = "测试段放开禁用名单与吞结果那两条：夹具自己定期限、读写盘、起进程、收尾时丢结果；用不用得到随判据增减，写成 `expect` 会在用不到时报 ⇒ 整包唯一许写 `allow` 的一行"
    )
)]
use std::sync::{Arc, Mutex};

use copy_core::Discard;
use serde::Serialize;
use tokio::io::AsyncWriteExt;

pub use copy_core::said::Said;

pub mod connect;
pub mod env;
pub mod known_hosts;
pub mod machine;
pub mod meter;
pub mod pool;
pub mod sftp;
pub mod tcp_rtt;
pub mod uses;

/// 拨了必被拒、又不会被别人捡走的本机口（测试用）：本 crate 的判据与后端的测试档（经 `test-support`）共用出网口那一份。
#[cfg(any(test, feature = "test-support"))]
pub use egress::refusing_port;

#[cfg(test)]
#[path = "../../../tests/backend/ssh_dial_support.rs"]
mod guard_support;

#[cfg(test)]
#[path = "../../../tests/backend/ssh_dial_features_tests.rs"]
mod features_tests;

#[cfg(test)]
#[path = "../../../tests/backend/ssh_dial_stage_tests.rs"]
mod stage_tests;

/// 契约错交整份 [`Said`]（`detail`：英文诊断）：拨号核心自己与手机核心用。记一行日志；拼那一份只经 [`copy_core::said::malformed_said`]
/// （那一句只有「请求格式不对」，诊断进原话）；码由调用处定。后端那一层有自己记日志的那一口（`common/contract.rs`）。
pub fn malformed_said(detail: &str) -> Said {
    tracing::warn!("contract: malformed request: {detail}");
    copy_core::said::malformed_said(detail)
}

/// 线上那几样（地址 · 阶段 · ack · 收全的结果）住契约（`cmd_wire::machines::dial`），读它的那一侧同一份。
/// 拨号请求那几样（[`DialRequest`] · [`JumpHop`] · [`Use`] · [`PtyOpts`] · [`CaptureOpts`] · [`ForwardSpec`]）也住那里：界面 · 手机交的就是那一份。
pub use cmd_wire::machines::dial::{
    CaptureOpts, Captured, DialAck, DialRequest, Endpoint, ForwardSpec, JumpHop, PtyOpts, Stage,
    StageRow, Use,
};

/// 没开成：线上就是一行 `ok:false` 的 ack（[`failed_ack`]），进程内的调用方直接拿这一份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialFail {
    /// 那一句（只带原因词，不带下层原话）。
    pub said: String,
    /// 复制详情（时刻 · 机器 · 命令 · 下层原话）。
    pub detail: Option<String>,
    /// 握手时看到的 host key 指纹（失败时也尽量带上）。
    pub fingerprint: Option<String>,
    /// 原因码；说不清 ⇒ `None`。
    pub reason: Option<Why>,
    /// 目标那一台握手时给的 host key 类型（没握到那一步 ⇒ `None`）。
    pub key_type: Option<String>,
    /// 「钥匙变了」时库里同类型那一把的指纹（没有 ⇒ 空串；没因钥匙被拒 ⇒ `None`）。
    pub expected_fingerprint: Option<String>,
    /// 发出去没有：`true` ⇒ exec 请求已交出去、那台没明说拒（没答复就断 · stdin 写到一半断），那台可能已在跑（结局三态的「不知道」）；
    /// `false` ⇒ 能证明那条命令没到那台跑。只 [`crate::uses`] 定它。
    pub maybe_sent: bool,
}

/// 没够着那一台的那几个原因码（解析 · 拨不通 · 到期限一步都没动 · 跳板那一台断了）。
pub fn unreached(why: Option<Why>) -> bool {
    matches!(
        why,
        Some(Why::Resolve | Why::Unreachable | Why::Timeout | Why::Jump)
    )
}

/// 开成了那一行 ack：看到的指纹。
pub fn opened_ack(fingerprint: Option<String>) -> DialAck {
    DialAck {
        ok: true,
        said: None,
        detail: None,
        fingerprint,
        key_type: None,
        expected_fingerprint: None,
        unreached: false,
        host_key_unknown: false,
    }
}

/// 没开成的那一份写成线上那一行。
pub fn failed_ack(f: DialFail) -> DialAck {
    DialAck {
        ok: false,
        said: Some(f.said),
        detail: f.detail,
        fingerprint: f.fingerprint,
        key_type: f.key_type,
        expected_fingerprint: f.expected_fingerprint,
        unreached: unreached(f.reason),
        host_key_unknown: f.reason == Some(Why::HostKeyUnknown),
    }
}

/// 竞速顺序：请求给了地址就用给的，没给就只有 `host:port`。
pub fn race_order(req: &DialRequest) -> Vec<Endpoint> {
    if req.endpoints.is_empty() {
        vec![Endpoint {
            host: req.host.clone(),
            port: req.port,
        }]
    } else {
        req.endpoints.clone()
    }
}

/// 没开成：那一句 ＋ 下层原话（进 `detail`，按宿主的 [`env::Facts`] 写成复制详情）＋ 看到的指纹。
pub fn fail(why: Said, fingerprint: Option<String>) -> DialFail {
    DialFail {
        detail: Some(env::get().facts.detail("dial", None, why.raw.as_deref())),
        said: why.said,
        fingerprint,
        reason: None,
        key_type: None,
        expected_fingerprint: None,
        maybe_sent: false,
    }
}

/// 带上这一趟记下的原因码与握手时看到的 host key 类型 ·（钥匙被拒时）库里那一把的指纹（[`StageSink`]）。
pub fn noted(f: DialFail, stages: &StageSink) -> DialFail {
    DialFail {
        reason: stages.why(),
        key_type: stages.key_type(),
        expected_fingerprint: stages.expected(),
        ..f
    }
}

/// 没拨成的原因码（ack 的 `reason`；线上形状见协议文档 `link-open` 一节）。
pub use cmd_wire::machine::Why;

/// 竞速那一格的阶段标签（[`connect::stage_of_io`] 那几个，外加 `resolve`）→ 原因码。
pub fn why_of_stage(stage: &str) -> Why {
    match stage {
        "resolve" => Why::Resolve,
        "tcp" => Why::Unreachable,
        "timeout" => Why::Timeout,
        "hostkey" => Why::HostKey,
        "host_key_unknown" => Why::HostKeyUnknown,
        _ => Why::Other,
    }
}

/// 拨号阶段（[`Stage`]）只在这里造：带地址的那几支收结构化的那一台 ＋ 句子里怎么称呼它（直连 `host:port` · 跳板那一台的名字），
/// 那一句照阶段写一次（桌面测试连接 · 手机连接日志同一句）。
pub mod stage {
    use copy_core::copy_text;

    use crate::{Endpoint, Stage};

    /// 某地址开始拨号。
    pub fn dialing(endpoint: Endpoint, label: &str) -> Stage {
        Stage::Dialing {
            said: copy_text("beProbe.stage.dial", &[("endpoint", label)]),
            endpoint,
        }
    }

    /// 某地址握手到 host key 校验：看到的那一把的指纹。
    pub fn host_key(endpoint: Endpoint, label: &str, fingerprint: &str) -> Stage {
        Stage::HostKey {
            said: copy_text(
                "beProbe.stage.fingerprint",
                &[("endpoint", label), ("fingerprint", fingerprint)],
            ),
            endpoint,
        }
    }

    /// 某地址没连上（`reason` ＝ 粗分类 ＋ 原始错误）。
    pub fn failed(endpoint: Endpoint, label: &str, reason: &str) -> Stage {
        Stage::Failed {
            said: copy_text(
                "beProbe.stage.failed",
                &[("endpoint", label), ("reason", reason)],
            ),
            endpoint,
        }
    }

    /// 竞速胜出的那一台。
    pub fn won(endpoint: Endpoint, label: &str) -> Stage {
        Stage::Won {
            said: copy_text("beProbe.stage.won", &[("endpoint", label)]),
            endpoint,
        }
    }

    /// 登上了。
    pub fn auth_ok() -> Stage {
        Stage::Auth {
            ok: true,
            said: copy_text("accounts.badge.signedIn", &[]),
        }
    }

    /// 没登上：`said` ＝ 鉴权那一层的那一句（已带原因词）。
    pub fn auth_failed(said: &str) -> Stage {
        Stage::Auth {
            ok: false,
            said: copy_text("beProbe.stage.authFailed", &[("said", said)]),
        }
    }

    /// 连接就绪。
    pub fn established() -> Stage {
        Stage::Established {
            said: copy_text("beProbe.stage.ready", &[]),
        }
    }

    /// 又过了一步（[`crate::step`] 那几个）。
    pub fn step(step: &str) -> Stage {
        Stage::Step {
            step: step.to_string(),
        }
    }
}

/// 拨号过了哪一步（[`Stage::Step`] 的 `step`）：每过一步报一次，经跳板时跳板那几台与目标那一台各走一遍。
/// 只报「过了」：没过的那一步由 ack 说。读它的那一侧只拿它重新计时，不按名字分支。
pub mod step {
    /// 那个口的 TCP 连上了。
    pub const TCP: &str = "tcp";
    /// 对面的第一批字节到了（SSH 头）。
    pub const BANNER: &str = "banner";
    /// 密钥交换做完、host key 校验过了。
    pub const HOSTKEY: &str = "hostkey";
    /// 认证过了。
    pub const AUTH: &str = "auth";
    /// 经跳板开出了到下一台的隧道。
    pub const TUNNEL: &str = "tunnel";
    /// 通道开了（exec · sftp · shell 那一条；之后就是 ack）。
    pub const CHANNEL: &str = "channel";
}

/// 阶段行的出口。`stages=false` 时一个字节都不写。
///
/// 阶段是从握手的好几个并发任务里产生的，而 stdout 只有一个 ⇒ 先进一个共享的缓冲，
/// ack 之前按到达顺序一次写出去（阶段只在 ack 之前有意义）。
#[derive(Clone, Default)]
pub struct StageSink {
    on: bool,
    buf: Arc<Mutex<Vec<Stage>>>,
    /// 这一趟没拨成的原因码（不论要不要阶段行都记）。
    why: Arc<Mutex<Option<Why>>>,
    /// 这一趟最后一次握手时服务端给的 host key 类型。
    key_type: Arc<Mutex<Option<String>>>,
    /// 钥匙被拒时库里那一把的指纹（[`DialAck::expected_fingerprint`]）。
    expected: Arc<Mutex<Option<String>>>,
    /// 进展往哪报（请求带 `progress` 时 [`uses::run_with`] 接上；没有 ⇒ 不报）。
    steps: Option<tokio::sync::mpsc::UnboundedSender<&'static str>>,
}

impl StageSink {
    pub fn new(on: bool) -> Self {
        StageSink {
            on,
            buf: Arc::default(),
            why: Arc::default(),
            key_type: Arc::default(),
            expected: Arc::default(),
            steps: None,
        }
    }

    /// 同一份，另把进展报到回的那一头（[`step`] 那几个）。
    pub fn reporting(
        &self,
    ) -> (
        StageSink,
        tokio::sync::mpsc::UnboundedReceiver<&'static str>,
    ) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (
            StageSink {
                steps: Some(tx),
                ..self.clone()
            },
            rx,
        )
    }

    /// 不记阶段 · 原因码 · host key 类型的一份，进展照报到同一头（赛跑里另拨的那一条：它多半被丢掉，但这一趟在等它）。
    pub fn quiet(&self) -> StageSink {
        StageSink {
            steps: self.steps.clone(),
            ..StageSink::new(false)
        }
    }

    /// 过了一步（[`step`]）。
    pub fn step(&self, s: &'static str) {
        if let Some(tx) = &self.steps {
            // 写进展行的那一头在 ack 写出去之后就收了，后到的那一步没人要
            tx.send(s).discard(copy_core::Why::PeerGone);
        }
    }

    /// 记下没拨成的原因码（后记的盖前记的：跳板那一层比它里面那次竞速更说明问题）。
    pub fn note_why(&self, w: Why) {
        *self.why.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
    }

    /// 记下握手时服务端给的 host key 类型。
    pub fn note_key_type(&self, t: &str) {
        *self.key_type.lock().unwrap_or_else(|e| e.into_inner()) = Some(t.to_string());
    }

    /// 记下钥匙被拒时库里那一把的指纹（空串 = 库里没有同类型的）。
    pub fn note_expected(&self, fp: &str) {
        *self.expected.lock().unwrap_or_else(|e| e.into_inner()) = Some(fp.to_string());
    }

    pub fn expected(&self) -> Option<String> {
        self.expected
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn key_type(&self) -> Option<String> {
        self.key_type
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn why(&self) -> Option<Why> {
        *self.why.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn emit(&self, s: Stage) {
        if self.on {
            self.buf.lock().unwrap_or_else(|e| e.into_inner()).push(s);
        }
    }

    /// 攒下的阶段照到达顺序取走（写阶段行那一处 · 进程内要阶段的调用方：测试连接）。
    pub fn drain(&self) -> Vec<Stage> {
        std::mem::take(&mut *self.buf.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// 写一行 JSON 并 flush。**必须 flush** —— 界面在有界读行上等着它。
pub async fn write_line<W: tokio::io::AsyncWrite + Unpin, T: Serialize>(
    w: &mut W,
    v: &T,
) -> std::io::Result<()> {
    let mut line = serde_json::to_string(v).map_err(std::io::Error::other)?;
    line.push('\n');
    w.write_all(line.as_bytes()).await?;
    w.flush().await
}

/// 把一行 ack 写出去并 flush。
pub async fn write_ack<W: tokio::io::AsyncWrite + Unpin>(
    w: &mut W,
    ack: &DialAck,
) -> std::io::Result<()> {
    write_line(w, ack).await
}

/// 先写攒下的阶段行，再写 ack。
pub async fn write_stages_then_ack<W: tokio::io::AsyncWrite + Unpin>(
    w: &mut W,
    stages: &StageSink,
    ack: &DialAck,
) -> std::io::Result<()> {
    for stage in stages.drain() {
        write_line(w, &StageRow { stage }).await?;
    }
    write_ack(w, ack).await
}

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本 crate 的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
