//! `Machine` —— **表示「本次请求的目标机器」的唯一类型**。
//!
//! # 为什么需要它
//!
//! 「目标机器（origin）」这一概念曾在代码中有多种表示：
//!
//! | 端 | 表示 |
//! |---|---|
//! | Rust | `origin: &str` · `origin: String` · `origin: Option<String>` |
//! | TS | `origin: string` · `origin: string \| null` |
//!
//! 「本机」的哨兵值也曾是 Rust 与 TS 各自手写的两份字面量，只靠跨语言一致性测试保证相等。
//! 本类型让该概念只有一个类型、哨兵值只有一个定义。
//!
//! # 🔴 线上只有两种值，不接受 `null`
//!
//! | 线上值 | 含义 |
//! |---|---|
//! | `"<local>"` | 本机。**它是一个具名的 origin**，不是「缺省」 |
//! | `"devbox"`（任意机器名）| 远程机器（机器表中该机器的名称） |
//! | ~~`null`~~ | **拒绝** —— 见下一节 |
//!
//! ⚠ `INVARIANTS §40`「「本地」= 不走 ssh 的远端」：本机即不经 ssh 的远程机器 ⇒ 本机同样有名称。
//! 省略 origin 与指定本机在形式上无法区分，这正是本类型要解决的问题。
//!
//! # 🔴 「未指定」不能被当作本机
//!
//! 本类型没有表示「调用方未指定」的变体：若保留这样的变体，`call(origin: Origin, …)` 在类型上仍可容纳「未指定」，
//! 「不得将其视为本机」就要在每个新调用方重新保证；若用 `serde(skip)` 把它排除出线上格式，它又永远无法构造，只是无用代码；
//! 若不排除，`Machine.ts` 仍是 `null | string`，无法由 `tsc` 检查。本仓库不为旧格式保留兼容，`null` 属于旧格式。
//!
//! 「未指定不得被当作本机」由两道检查保证：
//!
//! | 检查 | 拦截 | 位置 |
//! |---|---|---|
//! | ① **反序列化边界** | 线上 `null`（以及数字 / 数组 / 对象 / 布尔值）| 本文件手写的 `Deserialize`：**无法构造**出「未指定」的 `Machine` ⇒ 命令代码在**结构上**不会遇到这种情况 |
//! | ② [`Machine::route`] | **空白名称**（`""` / 全空白）—— 线上唯一还能表达「未指定」的值 | 拒绝为 [`Blank`]（携带命令名）；显示文案由连接层 `comms_inward::chan::said::blank_origin` 生成，指明命令并给出本机应发送的值 |
//!
//! 🔴 ② 是必要的：空串曾在代码中被当作本机处理。只禁止 `null` 而不处理空串，相当于把同一个漏洞从一个值转移到另一个值。
//!
//! ⚠ ① 的错误信息是否清楚取决于 `expecting()`：serde 默认的报错是「invalid type: null, expected a string」，
//! 不会告诉调用方「本机应发送 `"<local>"`」。该期望字符串是本文件自定义的技术字面量，由 `origin_tests.rs` 的 `A` 组测试固定。
//!
//! # ⚠ 适用范围
//!
//! · 它保证「**该概念只有一个类型**」，**不保证**「所有调用点都已使用它」——
//!   签名替换分批进行，进度由
//!   `tests/comms/inward/origin_tests.rs::ORIGIN_MIGRATION_CEILING`
//!   这一**只减不增的上限**记录（统计仍使用裸 `&str`/`String` 的位置数，只允许减少）。
//! · 它**不判断**某个 origin 当前能否连接，那由 `inbound_client` 负责。
//! · 🔴 它**只管入方向**（前端 → 命令）。**出方向仍有 `null`** ——
//!   `ui_contract::JsonlLinePayload.origin` 一类仍是 `Option<String>`（`None` = 本机），
//!   不能理解为「已经没有 `null`」。
//!
//! # 线上格式：**本机与远程机器两种值保持字节一致**
//!
//! `serde(transparent)` ⇒ `"<local>"` / `"devbox"` 两种线上值**逐字节不变**；
//! 只有 `null` 的处理改变（从「解码为一个变体」变为「**报错**」）。
//! 两端都有金样测试固定（`the_two_surviving_wire_values_are_byte_identical`
//! ＋ `an_unknown_shape_is_refused_not_guessed`）。

use serde::de::{Error as DeError, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::cells::Tone;

/// 表示本机的哨兵值。
///
/// 该字面量的唯一定义处。界面经生成文件 `src/frontend/ui/generated/judgment-rules.ts` 的 `LOCAL` 获取它
/// （生成器 `payload_judgment_rules.rs`，由 `ipc/origin.ts` 重新导出）；生成文件中的值与本常量逐字节相同，
/// 由 `origin_tests.rs` 的 `the_sentinel_agrees_with_the_generated_ts` 测试保证。
pub const LOCAL: &str = "<local>";

/// 机器键中不能作为名称显示的值（哨兵）。其他键即为该机器在机器表中的名称。
/// 读取方：界面 `chan-caller.ts::machineName`——该机器的视图数据尚未到达时，键在此列表中 ⇒ 显示机器未知，否则 ⇒ 显示键本身
/// （经 `npm run gen:types` 生成到 `src/frontend/ui/generated/judgment-rules.ts`，生成器 `payload_judgment_rules.rs`）。
pub const KEYS_NOT_NAMES: &[&str] = &[LOCAL];

/// 本次请求的目标机器。线上是**一个字符串**（本机固定为 `"<local>"`）。
///
/// ⚠ 本机与远程机器使用**同一种线上格式**（都是字符串）⇒ `serde` 无法区分它们，
/// 只能在**解码之后**用 [`Machine::is_local`] 区分。这是有意的设计：
/// 这两种值的线上格式必须保持逐字节不变，不能为了类型设计而修改协议。
///
/// 字段私有、不借出 `&str`：按机器记录的表以 `Machine` 作为键（`Hash` · `Ord`），区分本机与远程机器用
/// [`Machine::is_local`] · [`Machine::host_name`]，获取远程机器名称只能经 `host_name`；
/// 日志与拼接路径 · URL 需要线上字符串时经 `Display`。构造经 [`Machine::named`]（不校验名称，
/// 「名称不能为空白」由 [`Machine::route`] 这一唯一入口执行 —— 若放在构造器中会形成两处检查、导致不一致）。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
// TS 那一侧照本名导出（`Machine.ts`）。
//   别的 crate 的测试档里有生成类型嵌着它 ⇒ 那边经 `ts` feature 拿到同一个派生，也会把它当依赖导出一份；
//   落点因此写成本包根起算的绝对路径（相对的会跟着那边的目录走，曾经落到仓根 `frontend/`；判据 `ts_export_guard`）。
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/")
    )
)]
#[serde(transparent)]
pub struct Machine(String);

/// 手写而非 `derive` —— 目的是自定义 `expecting()` 的错误信息。
///
/// 🔴 线上 `null` 在这里**导致反序列化失败**，且错误信息必须给出正确做法：
/// 「本机应发送 `"<local>"`」。`derive` 生成的版本只会报
/// 「invalid type: null, expected a string」——内容正确，但没有告诉调用方如何修正。
/// 期望字符串是 serde 的技术字面量（同 `files.rs` 的 `WirePath`），写入 `bad_args` 的详情，不是显示文案。
///
/// ⚠ 它**不校验**名称是否合法（空白名称由 [`Machine::route`] 检查）：
/// 两道检查各只有一处实现，若合并，「构造时拒绝」与「路由时拒绝」的报错会不一致。
impl<'de> Deserialize<'de> for Machine {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct MachineVisitor;
        impl Visitor<'_> for MachineVisitor {
            type Value = Machine;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(f, "a machine name; this machine is \"{LOCAL}\"")
            }

            fn visit_str<E: DeError>(self, s: &str) -> Result<Machine, E> {
                Ok(Machine(s.to_string()))
            }
        }
        d.deserialize_str(MachineVisitor)
    }
}

impl Machine {
    /// 名为 `name` 的机器（`"<local>"` 即本机）。不校验名称（空白名称由 [`Machine::route`] 拒绝）。
    pub fn named(name: impl Into<String>) -> Self {
        Machine(name.into())
    }

    /// 本机。
    pub fn local() -> Self {
        Machine(LOCAL.to_string())
    }

    /// 目标是否为本机。
    pub fn is_local(&self) -> bool {
        self.0 == LOCAL
    }

    /// 目标是否为远程机器。**空白名称 ⇒ `false`**（「未指定名称」既不是远程机器，也不是本机）。
    pub fn is_remote(&self) -> bool {
        !self.0.trim().is_empty() && self.0 != LOCAL
    }

    /// 远程机器的名称。本机与空白名称都返回 `None`。
    ///
    /// ⚠ 方法名是 `host_name` 而非 `name`：本机也有名称（`"<local>"`），
    /// 而该方法**只返回远程机器的名称**。命名为 `name` 会让调用方误以为本机也能取到。
    pub fn host_name(&self) -> Option<&str> {
        self.is_remote().then_some(self.0.as_str())
    }

    /// **合并后命令的唯一入口分派**。
    ///
    /// # 为什么是一个方法，而不是每条命令各写一个 `if origin.is_local()`
    ///
    /// 合并 N 对命令就会有 N 处「先区分本机」。其中只要有一处把「未指定名称」
    /// 顺带归为本机，`INVARIANTS §40`（「「本地」= 不走 ssh 的远端」）在该命令上
    /// 就被悄然破坏 —— 而且**这种破坏不会报错**：调用方发送一个空串，命令却修改了本机的文件。
    /// ⇒ 两种情况在这里一次区分完，调用方得到的值**只有两种可能**，
    /// 「未指定名称」的情况在类型上无法到达调用方。
    ///
    /// # ⚠ 这道检查拦截的是**空白名称**（`null` 已在反序列化时拒绝）
    ///
    /// ⚠ 它**不判断**该远程机器当前能否连接（那由 `inbound_client` 负责），
    /// 也**不判断**本机分支是否应执行该操作（那由各命令自己检查）。
    /// ⚠ 它**不做 trim**：非空白的名称**原样**传出（`" devbox "` 仍然是 `" devbox "`）——
    /// trim 会让当前找不到配置的 label 变得可以找到，属于行为变更，不在本方法职责内。
    pub fn route(&self, command: &str) -> Result<Route<'_>, Blank> {
        if self.0.trim().is_empty() {
            return Err(Blank {
                command: command.to_string(),
            });
        }
        if self.0 == LOCAL {
            Ok(Route::Local)
        } else {
            Ok(Route::Remote(&self.0))
        }
    }
}

/// 线上字符串（本机为 `"<local>"`）：用于日志与拼接路径 · URL。按机器区分逻辑时不使用它（用 `is_local` · `host_name`）。
impl std::fmt::Display for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// [`Machine::route`] 的结果：**区分本机之后只有两种可能**。
///
/// 🔴 有意不设第三个变体。「未指定名称」在 [`Machine::route`] 中已变为 `Err`，
/// 线上的 `null` 则根本无法构造出 `Machine`，
/// 所以拿到 `Route` 的代码**无法**把「未指定」误当作本机或某台远程机器。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route<'a> {
    /// 本机分支（不经 ssh）。
    Local,
    /// 某台远程机器，携带其名称（机器表中该机器的名称）。
    Remote(&'a str),
}

/// [`Machine::route`] 拒绝的情况：名称为空白（「未指定名称」）。只携带命令名；显示文案由连接层生成
/// （`comms_inward::chan::said::blank_origin`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blank {
    pub command: String,
}

// 判据 `tests/comms/inward/origin_tests.rs` 挂在 monitor 的 `lib.rs`（它的棘轮扫的是 monitor 的命令面）；那边经 `comms_inward::origin` 的再导出用它。

/// 连接某台机器失败的原因（闭集）：由连接核心判断，写入连接响应的 `reason`；连接该机器的宿主进程在断开说明中携带它，后端据此确定状态与修复方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "DialWhy", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// 地址无法解析（DNS）。
    Resolve,
    /// 端口无法连接（被拒绝 / 主机或网络不可达）。
    Unreachable,
    /// 连接 / 握手超时。
    Timeout,
    /// 主机指纹与已记录的不一致。
    HostKey,
    /// 首次连接：已知主机库中没有该机器的记录，其出示的密钥也未经确认（不视为「密钥已变更」，库中没有可比较的密钥）。
    HostKeyUnknown,
    /// 密钥被拒绝（公钥 · agent 认证均未通过）。
    Auth,
    /// 该机器只接受密码（服务端剩余的认证方法中没有公钥）。
    Password,
    /// 无法读取私钥文件。
    KeyUnreadable,
    /// 跳板机断开（连接 · 认证 · 经其建立隧道中的任一步）。
    Jump,
    /// 已登录，但打开会话被该机器拒绝（exec · shell · 子系统返回 CHANNEL_FAILURE：共享登录节点的进程数达到上限的情况）。
    SessionDenied,
    /// 其他（见说明文本）。
    Other,
}

/// 该机器的当前状态（闭集）：`up` 已连接 · `connecting` 正在连接（`stage` 表示当前步骤）· `installing` 正在安装 cc-monitor ·
/// `updating` 正在更新到当前版本 · `down` 最近一次连接失败（`reason` 说明原因）· `host_key_changed` 主机指纹与已记录的不一致 ·
/// `needs_update` 已连接但该机器版本较旧（或帧格式不一致）· `newer` 已连接但该机器版本比当前版本新 · `disabled` 「连接此机器」已关闭 ·
/// `unsupported` 该机器不受支持 · `unknown` 尚无任何一轮的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum MachineStateKind {
    Up,
    Connecting,
    Installing,
    Updating,
    Down,
    HostKeyChanged,
    NeedsUpdate,
    Newer,
    Disabled,
    Unsupported,
    Unknown,
}

/// 该机器状态点的类别（闭集，判定只在 `copy_core::machine::dot`；两端据此选择样式）：`up` 已连接 · `pending` 正在连接 / 安装 / 更新 / 未知 ·
/// `warn` 已连接但版本较旧 · `failed` 连接失败 / 指纹不一致 / 不受支持 · `off` 「连接此机器」已关闭。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum MachineDot {
    Up,
    Pending,
    Warn,
    Failed,
    Off,
}

/// 正在连接时的当前步骤：部署预检（核对版本）· 连接该机器的常驻后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "MachineStage", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Deploy,
    Attach,
}

/// 状态行上提供的修复方式（闭集）。`install` 只提供给自身不安装后端的宿主（手机）。
/// `use_key`：已连接、且该连接使用密码登录 ⇒ 改用本端的密钥（与 `push_key` 流程相同：请求该机器将公钥加入 `authorized_keys`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum MachineFix {
    Retry,
    ConnSettings,
    PushKey,
    CompareFingerprint,
    Update,
    Connect,
    Install,
    UseKey,
}

/// 一个修复按钮：操作 ＋ 按钮文案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "MachineFixButton", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct FixButton {
    pub fix: MachineFix,
    pub label: String,
}

/// 机器状态栏中该机器一行的显示方式（进入状态栏时才有）：语气 · 是否显示进度条。文案取视图数据的 `said` · `fixes`。
/// 语气使用共享的 [`Tone`]：正在连接 · 安装 · 更新 ⇒ `Busy`；未连接 ⇒ `Offline`；版本较旧 ⇒ `Warn`；指纹不一致 · 不受支持 · 缺少后端 ⇒ `Fail`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct MachineStripLine {
    pub tone: Tone,
    pub progress: bool,
}

/// 单台机器的状态视图数据（判定在后端 `deploy::machine`，本机与远程机器共用）。界面原样显示：文案取 `word` · `said` · `fixes[].label`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MachineState {
    /// 该机器的显示名称（问题行文案中引用的就是它）。
    pub name: String,
    pub state: MachineStateKind,
    /// 状态点的类别（两端都只按该字段选择状态点，不按 `state` 另行判断）。
    pub dot: MachineDot,
    /// 该机器是否已连接（已连接 · 版本较旧 · 版本较新 ⇒ 是）：新建对话框能否选择它 · 设置中该行是否算作已连接 · 「机器已上线」均以该字段为准。
    pub linked: bool,
    /// 是否算作离线（页头「N 台离线」统计的就是该字段）：未连接 · 指纹不一致 · 不受支持 ⇒ 是；已登录、只是拒绝打开会话 ⇒ 否。
    pub offline: bool,
    /// 设置中该行是否查询该机器的账号摘要（已停用 · 尚无任何结果 ⇒ 不查询；其他状态都查询：已连接则查询该机器，未连接则查询一次获取上次的结果）。
    /// 界面只按该字段决定是否查询，不按 `state` 另行判断。
    pub ask_summary: bool,
    /// 连接失败的原因码（仅 `down` · `host_key_changed` 时有）。
    pub reason: Option<Why>,
    /// 正在连接时的当前步骤。
    pub stage: Option<Stage>,
    /// 该机器上 cc-monitor 的产品版本号：与当前版本二进制相同时即为当前版本号；其他无法获取 ⇒ 空。
    pub version: Option<String>,
    /// 该机器的操作系统（部署时查询过才有）。
    pub os: Option<String>,
    /// 名称旁的状态词（已连接时为空）。
    pub word: String,
    /// 问题行文案（空 ⇒ 不显示问题行）。
    pub said: String,
    /// 机器离线文案（始终存在，由连接层生成；所有状态都携带）。出口需要显示机器离线时原样使用它，不各自取文案。
    pub offline_said: String,
    /// 待发送消息已提交、未收到回执、本次请求已结束时显示的一行（始终存在，由连接方生成：「{name} 离线 · 连上后补交」；机器状态未知 ⇒ 状态未知文案）。
    /// 两端输入框上方的提示栏原样显示，不拼接。
    pub held_said: String,
    /// 待发送队列中的消息正在撤回、且该机器当前断开时显示的一行（始终存在，由连接方生成：「撤回中 · {name} 离线 · 连上后接着问」）：该消息不再提交，不借用 `held_said` 显示补交。
    /// 两端输入框上方的提示栏原样显示，不拼接。
    pub withdraw_held: String,
    /// 编辑已发送的消息、其上一版本仍在撤回时，回退方式抽屉中显示的文案（始终存在，由连接方生成：「上一版正在撤回 · 等 {name} 答复」）：［回退并发送］禁用时原样显示。
    pub rewind_held: String,
    pub fixes: Vec<FixButton>,
    /// 指纹不一致时该机器本次出示的主机指纹（仅 `host_key_changed` 时有）。
    pub seen_host_key: Option<String>,
    /// 指纹不一致时已知主机库中记录的指纹（仅 `host_key_changed` 时有；库中没有同类型的 ⇒ 空串）。由连接核心提供，不在此计算。
    pub expected_host_key: Option<String>,
    /// 复制详情：最近一次连接失败 / 不受支持时的详情（界面原样附在问题行文案之后）；已连接时末尾附加各连接的信息（在卡片标题的 ⋯ 菜单中复制）。
    pub detail: Option<String>,
    /// 连接到该机器的路径说明（「经跳板 devbox · 经代理」；多跳时由外到内「经跳板 a → b」）：跳板取自配置，是否经代理在连接成功后才能确定。
    /// 直连且不经代理 ⇒ 省略。界面存在时显示一行，不拼接文案；各连接的指标不显示在卡片标题上，而在 `detail` 末尾的「连接：」部分。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub route: Option<String>,
    /// 机器状态栏中的一行（缺失 ⇒ 不进入状态栏：已连接的 · 版本较新的 · 已停用的 · 状态未知的）。桌面与手机的状态栏都只按该字段显示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub strip: Option<MachineStripLine>,
}

/// **汇总所有机器后生成的文案**：连接方根据各机器的视图数据与是否上报完成统一生成（`deploy::machine::fleet`），随机器状态一起推送；
/// 桌面主窗口与手机会话列表的空状态显示首屏文案，设置中机器列表的页头显示计数文案，都不自行统计机器数。所有机器都上报完成后才显示「无会话」。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FleetLines {
    /// 首屏大字文案（「无会话」· 「本机无会话」· 尚无机器上报完成时的文案）。
    pub line: String,
    /// 首屏下方的说明行（如何创建会话 · 哪些机器仍在连接 · 哪些机器未计入）。
    pub hint: String,
    /// 机器列表页头文案（机器 N · 离线 a · 要更新 b；没有离线或需要更新的机器时不显示对应部分）。
    pub count: String,
    /// 所有机器都已上报运行中会话列表（「连接此机器」关闭的不计入；未连接 · 已连接但未上报完成 ⇒ 假）。主窗口判断「所有机器都已上报」以它为准。
    pub all_listed: bool,
}

/// 连接常驻后端的一轮结果（宿主进程将通信层给出的状态原样转发给后端，只包含事实）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "MachineRound", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum Round {
    Connecting,
    /// 已连接：该机器相对客户端当前版本的新旧关系 · 握手时比较出格式不一致的帧种类。
    Up {
        relation: crate::attach::Relation,
        differs: Vec<String>,
    },
    /// 已断开：说明文本 ＋ 详情 ＋ 原因码与该机器出示的指纹；`blocker` ⇒ 断开原因在该机器本身（而非网络路径），并指明种类。
    Down {
        problem: RoundProblem,
        blocker: Option<Blocker>,
    },
}

/// 最近一次断开时该机器本身的问题（闭集）：不是 Unix（无法修复）· 没有 cc-monitor 后端（未安装 · 无法启动常驻后端 · 不是 cc-monitor 的后端）· 后端版本过旧（不支持当前版本的子命令）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "MachineBlocker", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    NotUnix,
    NoBackend,
    OldBackend,
}

/// [`Round::Down`] 的说明文本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "MachineRoundProblem", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct RoundProblem {
    pub said: String,
    /// 本端看到的下层原始错误信息（空 ⇒ 无）：读取方将其写入自己的复制详情。
    pub raw: String,
    /// 该机器或连接核心已生成的复制详情（空 ⇒ 无）：原样使用。
    pub detail: String,
    pub why: Option<Why>,
    pub seen_key: Option<String>,
    /// 因主机指纹被拒绝时已知主机库中记录的指纹（库中没有同类型的 ⇒ 空串；其他原因 ⇒ `None`）。
    pub expected_key: Option<String>,
}

// ───────────────────────────── 机器表那一道 ─────────────────────────────

// 机器表那一道没过的是哪一种（码与界面那一侧同一份；生成的 TS 不带说明）。判法在拨号核心（`ssh_dial::machine`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum MachineFaultCode {
    NoHost,
    NoUser,
    Port,
    NameTaken,
    LeadingDash,
}

/// 机器表校验未通过的项（闭集错误码 ＋ 机器名称 ＋ 该字段下方的说明文本）；界面按 `code` 确定显示在哪个字段、原样显示 `said`。
/// 只定义字段：文案由连接核心生成（`ssh_dial::machine::fault` · `refused_said`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase")]
pub struct MachineFault {
    /// `no_host` 地址为空 · `no_user` 用户为空 · `port` 端口不在 1–65535 · `name_taken` 与另一台机器同名 ·
    /// `leading_dash` 地址 / 用户以 `-` 开头（打开终端时会被 ssh 当作选项）。
    pub code: MachineFaultCode,
    /// 出问题的机器名称（`label` 非空时取它，否则取 `host`）。
    pub name: String,
    /// 该字段下方的说明文本（添加机器对话框与机器卡片共同读取）。
    pub said: String,
}

/// `machine-read` 的请求参数：不接受参数（缺失 · `null` · `{}` 都接受，多出键 ⇒ `bad_args`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct MachineReadReq {}

/// `machine-read` 的响应：机器表中每台机器 → 视图数据；以及当前汇总所有机器后生成的文案（主题 `machine` 的重新查询）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MachineRead {
    pub machines: std::collections::BTreeMap<String, MachineState>,
    pub empty: FleetLines,
}

/// `machine-wake` 的请求参数：机器名称（空白名称由后端拒绝）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct MachineWakeReq {
    pub machine: String,
}

/// `machine-stop` 的请求参数：机器名称（空白名称由后端拒绝）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct MachineStopReq {
    pub machine: String,
}

/// `machine-stop` 的响应：该机器常驻后端的停止方式（`--resident-stop` 输出行中的原词：`graceful` · `killed` · `not_running`）· 被停止的 pid · 该机器生成的说明文本（机器页原样显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MachineStopped {
    pub stopped: String,
    pub pid: Option<u32>,
    /// 「停止」的结果文本（`--resident-stop` 输出行中该机器生成的文本，原样保留）。
    pub said: String,
}

/// `machine-interrupts` 的请求参数：停止 / 重启 / 更新 / 卸载某台机器的 cc-monitor（或退出 cc-monitor 本身）之前会中断哪些内容。
/// 请求方：界面（`settings/interrupts.ts`）· 桌面端关闭主窗口时（`shell/src/main_close.rs`）；响应方：本机后端（`faces/sessions/record/read_face.rs`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MachineInterruptsReq {
    /// 要停止的机器：其他机器 ⇒ 本机后端经该机器的常驻流查询其自身数据（会话的三个字段），再统计本机记录中通往它的转发；缺失 · 本机 ⇒ 只返回本机的数据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub machine: Option<String>,
    /// `true` ⇒ 查询的是「重启 / 退出 cc-monitor」：本机后端设置为随其退出一起停止时才统计会话与记录中的全部转发，否则全部为零。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub app_exit: Option<bool>,
    /// 带 `appExit` 时 `true` ⇒ 按本机的机器表一并查询各机器（各机器按自己的退出行为响应，将响应结果累加；无法查询的不计入）。
    /// 向这些机器查询时不携带此字段（不继续向下扩散）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub fleet: Option<bool>,
    /// 停止时长：停止 · 卸载会持续到再次启动，重启 · 更新只停止几秒（决定「中断」行的标题与实时项）；缺失 ⇒ 停止。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub act: Option<InterruptAct>,
    /// 请求方各文件窗口的两项计数（桌面端实时读取其表）；带 `appExit` 却缺失 ⇒ 文件窗口一项显示无法统计。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub files: Option<FilewinBusy>,
}

/// 本次操作的停止时长（[`MachineInterruptsReq::act`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum InterruptAct {
    #[default]
    Stop,
    Restart,
    Update,
    Uninstall,
}

/// 各文件窗口中的计数：未保存的修改数 · 「进度」表中仍在运行的任务数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilewinBusy {
    pub unsaved: u32,
    pub running: u32,
}

/// 确认对话框中的一行：标题（中断 · 保留）＋ 各项，文案均由响应方后端生成。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct InterruptRow {
    pub label: String,
    pub items: Vec<String>,
}

/// `machine-interrupts` 的响应：会话的三个字段 ＋ 转发；
/// 查询其他机器且无法访问该机器 ⇒ `relayedSessions` 为 `null`（未知，不视为 0），另两个字段为 0，转发数取本机记录。
/// `rows`：根据这些字段与请求参数的 `act` · `files` 排好的「中断 · 保留」两行（文案由响应方后端生成）；不会中断任何内容 ⇒ 空。
/// `confirm`：根据 `rows` 拼接好的完整确认正文（桌面端关闭主窗口时只显示它）；不会中断任何内容 ⇒ 不上线。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "camelCase")]
pub struct MachineInterruptsReply {
    pub relayed_sessions: Option<u32>,
    pub relayed_maybe: u32,
    pub live_streams: u32,
    pub forwards: u32,
    #[serde(default)]
    pub rows: Vec<InterruptRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub confirm: Option<crate::cells::Words>,
}
