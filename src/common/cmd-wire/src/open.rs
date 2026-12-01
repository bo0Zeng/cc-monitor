//! 启动会话的两条帧命令的**请求参数**（`session-open` · `session-open-facts`）—— 两端共用同一份：后端按这里的类型接收，
//! 有 Rust 客户端的各端按这里的类型发送；响应定义在 [`crate::sessions::session`]（[`crate::sessions::session::Opened`] · [`crate::sessions::session::OpenFacts`]），
//! 命令名与响应类型挂在 [`crate::Call`] 上。判定逻辑（使用哪个账号 · 运行位置 · 是否启动）全部在后端 `control/sessions/launch/session_open`。

use crate::sessions::session::Launch;
use serde::{Deserialize, Serialize};

/// `session-open` 的请求参数（`deny_unknown_fields`：多出字段 ⇒ 拒绝）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct SessionOpenReq {
    /// 新建 · 恢复指定会话 · 附加到会话 · 打开 shell。
    pub what: OpenWhat,
    /// 缺失 ＝ 跟随：恢复 ⇒ 该会话上次使用的账号；新建 ⇒ 该机器的默认账号；分叉 ⇒ 源会话的账号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub account: Option<AccountAsk>,
    /// 运行位置；缺失 ＝ 由该机器决定（`control/sessions/launch/session_open::default_run`：新建 ⇒ 支持托管则托管、否则用 tmux，分叉沿用源会话的方式；
    /// 恢复 ⇒ 按该机器「恢复时的运行位置」偏好）。附加时不接受此字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub run: Option<Launch>,
    /// 打开窗口的机器即为目标机器（本机 Windows 生成 PowerShell 命令；本机直连时不带工作目录）。
    pub local: bool,
    /// 本次请求的幂等键（每次点击一个；超时后带同一个键重试 ⇒ 识别为同一请求，不会启动第二个）。缺失 ⇒ 不做幂等识别。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ticket: Option<String>,
    /// 请求方自报的前端（就地输入时经过身份校验，同 `kill`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub client: Option<String>,
}

/// 意图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum OpenWhat {
    /// 新建会话（可分叉、可附带第一条消息）。
    New(NewOpen),
    /// 恢复指定会话：agent 类型 · 目录 · 模型 · 权限模式由该机器从记录中读取。
    Resume { sid: crate::Sid },
    /// 附加 / 预览，不启动 agent：按会话（查找运行它的终端：tmux 会话 · 托管终端）或按终端名，两个字段二选一。
    Look {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        sid: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        session: Option<String>,
    },
    /// 打开 shell，不启动 agent：提供 `session` ⇒ 该机器上同名的终端（tmux 与托管终端都识别；不存在则在 `cwd` 中新建一个空终端，位置按该机器默认：支持托管则托管）；
    /// 只提供 `cwd` ⇒ 在该机器的 shell 中进入该目录。`cwd` 只在新建时生效（不会向已存在的会话输入 `cd`）。
    Shell {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        session: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        cwd: Option<String>,
    },
}

/// 新建会话的字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NewOpen {
    /// agent 类型（线上的 kind）。必填。
    pub agent: crate::AgentKind,
    /// 工作目录（开头的 `~` 按该机器的用户主目录解析）。
    pub cwd: String,
    /// 用户重命名后的终端名（仅用于 tmux）；缺失 ⇒ 由该机器生成（分叉不接受此字段：名称由源会话的终端名生成）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub tmux_name: Option<String>,
    /// 本次手动填写的启动命令（空 / 缺失 ⇒ 使用该机器偏好中该 agent 类型的启动命令）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub command: Option<String>,
    /// 分叉的源会话（只在此步骤写入分支记录）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub fork: Option<ForkFrom>,
    /// 第一条消息：启动时传给 agent；仅用于 tmux。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub prompt: Option<String>,
    /// 本次使用的模型（优先于偏好表）；缺失 ＝ 跟随。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub model: Option<String>,
    /// 本次使用的推理强度（`model` 对应模型在 `AgentPick.efforts` 中列出的某一项的原始值）；仅与 `model` 一起使用；缺失 ＝ 使用该 agent 自身的默认值。
    /// 传给 agent 的参数按其 `model_args` 生成。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub effort: Option<String>,
    /// 启动时的权限模式（该 agent 声明的模式之一）；缺失 ＝ 该机器偏好中为该 agent 设置的模式，未设置 ⇒ 该 agent 自身的默认值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub permission_mode: Option<String>,
    /// 轮换：缺失 · `false` ＝ 新会话加入账号池（按该机器加载的策略判定）；`true` ＝ 该会话不加入账号池（同 `ccm --no-rotation`）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub no_rotation: bool,
    /// 通过哪个别名启动（一个类别 ＝ 一个别名：即 `ccm @别名`，别名展开的字段在 ccm 侧合并，本次请求提供的字段优先）；缺失 ⇒ 不使用别名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub alias: Option<String>,
}

/// 分叉来源：源会话 ＋ 分叉点消息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct ForkFrom {
    /// 源会话 id。
    pub sid: String,
    /// 分叉点所在的消息。
    pub uuid: String,
}

/// 线上的 `account` 字段（三条启动会话请求共用）：跟随 · 账号 0 · 用户指定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub enum AccountAsk {
    /// 该会话上次使用的账号 → 该机器的默认账号 → 不指定（新建会话没有上次使用的账号）。
    Follow,
    Base,
    /// 用户指定的账号（按名称判断；分叉沿用的源会话账号也是名称，由该机器从源会话推断）。
    Named {
        name: String,
    },
}

/// `session-open-facts` 的请求参数。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OpenFactsReq {
    /// 可选：分叉源会话的 sid。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub fork_of: Option<String>,
    /// 可选（与 `forkOf` 一起）：分叉点所在的消息（输入框顶部显示第几轮、时间）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub at: Option<String>,
}
