//! **建立连接的线上类型**：由连接核心（`ssh-dial`）写出、由读取方（手机 Kotlin）读取的几种类型，两端共用同一份定义。
//!
//! 一条链路在 ack 之前只有一种行 `{"stage":{…}}`（[`StageRow`]：连接阶段或「完成一步」，同属 [`Stage`]），随后恰好一行 ack（[`DialAck`]），
//! 之后的内容取决于用途（`capture` 模式为一行 [`Captured`]）。纯数据：如何连接、详情如何撰写都在连接核心中实现。

use serde::{Deserialize, Serialize};

/// capture 模式的结束标记：不支持一次性子命令的旧版后端会把它当作未知旗标，直接进入流模式并在第一行发送 hello ——
/// 收集方一旦看到它就提前结束（不让它安装 hook、不会挂起），读取方视为「版本过旧、需要更新」。后端查询远程机器 · 桌面与手机的重连循环共用此定义。
pub const OLD_BACKEND_MARKER: &str = "\"kind\":\"hello\"";

/// 一个连接地址。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
}

/// ack 之前的阶段行（[`StageRow`]）的值：连接又完成一步，或一条连接阶段。阶段取 russh 能够清晰观测的粒度 —— 不含 KEX（触发 `HostKey` 即意味着 TCP ＋ KEX 已完成）。
/// 带地址的几个变体：`endpoint` 是结构化的目标机器，`said` 是连接核心为该变体生成的一句话（地址的称呼 · 原因都在句子里），读取方直接显示。
/// 只能通过 `ssh_dial::stage` 中的构造函数创建（文字在那里生成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Stage {
    /// 连接又完成一步（`tcp` · `banner` · `hostkey` · `auth` · `tunnel` · `channel`，经跳板时每台机器各走一遍）。
    /// 即时写出，不累积；读取方只用它重新计时，不按名字分支，也不显示。
    Step { step: String },
    /// 某地址开始连接（TCP ＋ 握手）。
    Dialing { endpoint: Endpoint, said: String },
    /// 某地址握手进行到 host key 校验（句子里带指纹）。
    HostKey { endpoint: Endpoint, said: String },
    /// 某地址连接失败（句子里带粗略分类 ＋ 原始错误）。
    Failed { endpoint: Endpoint, said: String },
    /// 竞速胜出的地址（其余进行中的连接已丢弃）。
    Won { endpoint: Endpoint, said: String },
    /// 鉴权结果（登录失败时句子里带原因词；原始错误信息随 ack 返回）。
    Auth { ok: bool, said: String },
    /// 连接就绪（握手 ＋ 鉴权全部通过）。
    Established { said: String },
}

/// ack 之前的一行：`{"stage":…}`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(deny_unknown_fields)]
pub struct StageRow {
    pub stage: Stage,
}

/// 连接代理返回的 ack 行。读取方对旧版代理宽容：除 `ok` 之外的字段缺失都按默认值读取。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct DialAck {
    pub ok: bool,
    /// `ok=false` 时的说明（只带原因词，不带底层原始错误信息）。
    #[serde(default)]
    pub said: Option<String>,
    /// `ok=false` 时可复制的详情（时刻 · 机器 · 命令 · 底层原始错误信息；手机连接失败时放进复制详情）。成功 ⇒ 不出现此字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub detail: Option<String>,
    /// 实际观察到的 host key 指纹（用于展示；失败时也尽量带上）。
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// 目标机器握手时提供的 host key 类型。未进行到这一步 ⇒ 不出现此字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub key_type: Option<String>,
    /// 「主机密钥已变更」时，库中同类型密钥的指纹（没有 ⇒ 空串）。并非因密钥被拒 ⇒ 不出现此字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub expected_fingerprint: Option<String>,
    /// 无法到达目标机器（`ssh_dial::unreached`：解析失败 · 无法连接 · 到期限时没有任何进展 · 跳板机器断开）：读取方据此区分「机器不在线」与其他失败，不自行按原因码判断。
    #[serde(default)]
    pub unreached: bool,
    /// 首次见到（原因码 `host_key_unknown`）：库中没有记录、`fingerprint` 也未经人确认 ⇒ 读取方显示确认卡片（带上 `fingerprint` 重新连接），不当作「主机密钥已变更」。
    #[serde(default)]
    pub host_key_unknown: bool,
}

/// `use: capture` 的结果行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct Captured {
    pub stdout: String,
    pub stderr: String,
    /// 本次通道如何结束（连接核心按收到的通道消息记录）。退出码只在 [`CaptureEnd::Exited`] 中，用 [`Captured::exit_code`] 获取。
    pub ended: CaptureEnd,
}

impl Captured {
    /// 远程进程的退出码：只有正常退出且发送了 exit-status 才有；被信号终止 · 未发送 · 链路断开 ⇒ `None`。**不得把 `None` 当作 0**。
    pub fn exit_code(&self) -> Option<u32> {
        match self.ended {
            CaptureEnd::Exited { code } => Some(code),
            _ => None,
        }
    }
}

/// 一次 capture 的通道如何结束。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CaptureEnd {
    /// 发送了 exit-status。
    Exited { code: u32 },
    /// 发送了 exit-signal：进程被信号终止（`signal` 是不带 `SIG` 前缀的信号名，如 `KILL`）。
    Signaled { signal: String },
    /// 通道正常 Close，退出码与信号都未发送（服务端不符合规范，或 `abort_marker` 提前结束）。
    ClosedBare,
    /// 未等到 Close 链路就断开了（该跳中途断开）。
    Dropped,
}

// ───── 连接请求（界面 · 手机 Kotlin 传给连接核心的请求） ─────

/// 跳板机器。它自身还需经过其他跳板 ⇒ 在 `jump` 中再嵌套一层（多跳，同 `ssh -J 外,内`；桌面的机器表目前只提供一跳，手机提供多跳）。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct JumpHop {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub key_path: Option<String>,
    /// 报错与阶段行中称呼它所用的名字（界面一侧的配置标签）。
    #[serde(default)]
    pub label: String,
    /// 这台机器自身经由哪台跳板到达（更外层的一台；`None` = 本机直连）。
    #[serde(default)]
    pub jump: Option<Box<JumpHop>>,
}

/// 建立 channel 之后的用途。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "DialUse", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Use {
    /// exec `command`，stdin/stdout 与 channel 双向原样转发（后端长连接 · 一次性查询）。
    #[default]
    Stream,
    /// exec `command`，收集完整的 stdout / stderr / 退出码，输出一行 [`Captured`] 后退出。
    Capture,
    /// 本进程绑定本机回环端口，每接入一条连接就建立一条 direct-tcpip（端口转发）。
    Forward,
    /// 申请一个 PTY（[`PtyOpts`]）启动交互 shell，之后同 `stream` 双向原样转发；调整窗口大小经由 `uses::Control`。
    Shell,
    /// 只保持这条连接（不建立通道）：ack 之后链路不结束，同一身份的其他链路都复用它；对端退出（上行 EOF）
    /// 或连接断开（russh 报告断开）⇒ 结束。手机的用法：「连接一台机器」就是建立一条这样的连接。
    Hold,
    /// 画面（远程屏幕的 RFB 字节，`--screen-attach`）：通道上同 `stream`，另外收集该机器的 stderr 末尾；
    /// 所用连接是同一连接族中为画面单独建立的一条（窗口小，大量画面数据会挤占后端长连接）。
    Picture,
}

/// `use: shell` 的 PTY。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct PtyOpts {
    #[serde(default = "PtyOpts::default_term")]
    pub term: String,
    pub cols: u32,
    pub rows: u32,
}

impl PtyOpts {
    fn default_term() -> String {
        "xterm-256color".to_string()
    }
}

impl Default for PtyOpts {
    fn default() -> Self {
        PtyOpts {
            term: Self::default_term(),
            cols: 80,
            rows: 24,
        }
    }
}

/// `use: capture` 的参数。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct CaptureOpts {
    /// stdout / stderr 各自的收集上限（字节）。
    pub max_bytes: usize,
    /// stdout 一旦出现该子串就结束（不支持该参数的旧版后端会进入流模式、永不 EOF）。
    #[serde(default)]
    pub abort_marker: Option<String>,
    /// exec 之后原样写入远程进程 stdin 的字节（缺失 = 不写入任何字节）。**不关闭 stdin** ——
    /// 接收方是后端 CLI 接口的「只读一行」入口（`wire/cli_words.rs::STDIN_LINE_FLAG`），读到换行即开始执行。
    /// 有了它，载荷无需拼进命令行（那要求远程登录 shell 支持 POSIX 引号与管道）。
    #[serde(default)]
    pub stdin: Option<String>,
}

/// `use: forward` 的参数：每接入一条连接，建立一条通往何处的隧道。本机端口不在这里 —— 由宿主绑定后传给连接核心（`uses::run_forward`）。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct ForwardSpec {
    pub remote_host: String,
    pub remote_port: u16,
}

/// 界面传给代理的 JSON。使用蛇形键（不是界面配置那套 camelCase）：这条通道两端都由本项目实现，不与面向前端的契约绑定。
/// v2 的字段全部可选（旧版界面发来的请求仍可读取）。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/"))
)]
pub struct DialRequest {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// 密钥字段（不是私钥本身）：桌面为 OpenSSH 格式私钥的**路径**，手机为该机器的密钥编号；
    /// 由宿主的 `env::KeySource` 转换为可用于鉴权的凭据（密钥 · 外部签名器 · 密码）。缺失 = 使用 ssh-agent。
    pub key_path: Option<String>,
    /// 要执行的命令行（`stream` / `capture`；界面已经过 `shell_quote`；`forward` 不使用）。
    #[serde(default)]
    pub command: String,
    /// 竞速的地址顺序（由构造请求的一方按 `prefer` 排好）。空 = 只有 `host:port`。
    #[serde(default)]
    pub endpoints: Vec<Endpoint>,
    /// 经由该跳板（fail-closed：跳板断开即报错，不回退为直连）。
    #[serde(default)]
    pub jump: Option<JumpHop>,
    #[serde(default, rename = "use")]
    pub use_: Use,
    #[serde(default)]
    pub capture: Option<CaptureOpts>,
    #[serde(default)]
    pub forward: Option<ForwardSpec>,
    /// `use: shell` 的 PTY（缺失 ⇒ [`PtyOpts::default`]）。
    #[serde(default)]
    pub pty: Option<PtyOpts>,
    /// ack 之前逐行报告阶段（测试连接的六个步骤）。
    #[serde(default)]
    pub stages: bool,
    /// 短时探活（按 inactivity 断开链路）而不是长连接（keepalive 保活）。
    #[serde(default)]
    pub probe: bool,
    /// ssh-agent 套接字的路径（Unix；界面进程当前的 `SSH_AUTH_SOCK`）。需要由界面传入：后端守护进程的生命周期比任何一个界面进程都长，
    /// 它自身环境中的值来自第一个启动它的界面，用户重新登录后 agent 的路径会变化。缺失 = 使用本进程自身的值。
    /// 它是一条路径、不是凭据本身；不计入连接池的身份（更换 agent 不应更换连接）。
    #[serde(default)]
    pub agent_sock: Option<String>,
    /// ack 之前每完成一步就即时写一行「完成一步」类型的阶段行（`{"stage":{"kind":"step",…}}`，`step`）。重连循环据此判断「本次连接仍有进展」（`resident-client` 的 `DIAL_WITHIN`）。
    #[serde(default)]
    pub progress: bool,
    /// 经人确认的主机指纹（`SHA256:…`）。库中未记录的机器（目标 · 链上任一跳板）出示的正是该指纹 ⇒ 接受，鉴权通过后记入库；
    /// 缺失 ⇒ 未经确认：首次见到一律拒绝（原因码 `host_key_unknown`），不记录。只有用户在场的连接（测试连接 · 打开会话）才带此字段。
    #[serde(default)]
    pub confirmed_host_key: Option<String>,
}
