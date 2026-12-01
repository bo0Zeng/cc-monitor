//! **手机内嵌的 Rust 核心与 Kotlin 之间接口层**的线上格式（JNI：核心上报的事件 · 各接口的返回值）—— 两端共用同一份：
//! 核心按这里的类型写入，Kotlin 读取由此生成的类（`tests/scripts/gen-kotlin-wire.mjs`）。缺少字段即两端契约不一致，Kotlin 不补默认值。
//! 纯数据：判定与文本拼接都在核心中，此处只定义格式。

use serde::{Deserialize, Serialize};

use crate::files::batch::{ClashChoice, Decide};
use crate::machine::MachineState;
use crate::sessions::record::attachment::{AttachCardPhase, AttachFaceNote, AttachLocal};

/// `state` 事件：流是否连通（`connecting` · `up` 带流序号 · `down`）＋ 该机器的状态视图数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinkLine {
    /// 正在连接（尚无可用的流）。
    Connecting { machine: MachineState },
    /// 已连通：流序号（序号变化 ⇒ 本地副本需重新查询）。
    Up {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        epoch: u64,
        machine: MachineState,
    },
    /// 已断开。
    Down { machine: MachineState },
}

/// 目标机器返回「本机没有常驻后端在监听」时的错误码（`--resident-call` 如实返回失败，不启动临时进程代替；说明文本已包含机器名）。
pub const CALL_ABSENT: &str = "resident_absent";

/// `reply` 事件：一次请求的结果（`call` ＝ 发起请求时分配的编号）。成功时 `data` 是目标机器的原始响应（Kotlin 按该命令的响应类型解码一次；
/// 记录字段由核心预先判断能否识别，见手机核心 `record::mend_records`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "end", rename_all = "snake_case")]
pub enum CallEnd {
    /// 成功。
    Ok {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        call: i64,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
        data: serde_json::Value,
    },
    /// 目标机器返回失败（或预先拒绝：不支持 · 格式不同 · 该机器无法执行 · 等待中的请求过多），包含错误码 · 说明文本 · 复制详情 · 携带的 `data`。
    Failed {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        call: i64,
        code: String,
        said: String,
        detail: String,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
        data: Option<serde_json::Value>,
    },
    /// 到期限仍未响应：说明文本与复制详情由核心按通道的实现生成（与桌面端相同）。
    Timeout {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        call: i64,
        said: String,
        detail: String,
    },
    /// 本端已取消：说明文本 · 复制详情同上。
    Cancelled {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        call: i64,
        said: String,
        detail: String,
    },
    /// 流不存在 · 未发送：目标机器未收到该请求。
    Down {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        call: i64,
    },
    /// 发送后连接断开：无法确定目标机器是否已执行（结果未知）。说明文本与复制详情由核心按通道的实现生成（与桌面端相同）。
    Unsure {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        call: i64,
        said: String,
        detail: String,
    },
    /// 文件传输的响应无法按类型解码（两端版本不一致）：serde 错误信息。
    Unreadable {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        call: i64,
        detail: String,
    },
}

/// `moved` 事件：文件传输的进度（`total` 未知 ⇒ `null`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct Moved {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub call: i64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub done: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub total: Option<u64>,
}

/// `deploy` 事件：安装 / 替换后端的结果（说明文本由部署模块生成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "end", rename_all = "snake_case")]
pub enum DeployEnd {
    /// 已完成：说明文本描述执行了哪种操作（已是当前版本 · 已安装 · 保留该机器上的版本）。
    Done { text: String },
    /// 失败：对外传递的失败格式（错误码 · 说明文本 · 复制详情）。
    Failed(crate::failed::Failed),
}

/// 同名冲突询问中的一行（抽屉原样显示）：键 · 名称 · 该行说明（由核心生成）· 该项可选的处理方式（带文案）· 冲突文件的名称（仅本机同名时有）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct ClashRow {
    pub key: String,
    pub name: String,
    pub meta: String,
    /// 该项可选的处理方式，顺序由核心排好（`batch_core::choices`）。
    pub choices: Vec<ClashChoice>,
    pub there: Option<String>,
}

/// `batch` 事件：批量操作的进度（删除 · 修改权限 · 复制 · 下载到本机使用同一格式）。文案全部由核心生成；`kept` ＝ 已持久化、进程退出后重新打开时恢复的批量操作。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum BatchLine {
    /// 进行中：当前处理的项 · 完成比例。
    Running {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        title: String,
        kept: bool,
        current: Option<String>,
        /// 完成比例（尚未统计任何项 ⇒ `null`）。
        frac: Option<f32>,
    },
    /// 同名冲突询问：各行 · 逐项选择完成后的按钮文案（对应的操作）。
    Asking {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        title: String,
        kept: bool,
        conflicts: Vec<ClashRow>,
        /// 整组操作的按钮（合并各行的可选处理方式，顺序由核心排好：`batch_core::whole`）。
        whole: Vec<ClashChoice>,
        go: String,
    },
    /// 已断开：说明行（重新连接后核心用同一个幂等键继续执行）。
    Cut {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        title: String,
        kept: bool,
        line: String,
    },
    /// 已结束：结果文本 · 失败的各行（查看它们的页面标题）· 复制详情 · 是否提供［重试］［撤销］。
    Ended {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        title: String,
        kept: bool,
        said: String,
        failed_title: String,
        failed: Vec<String>,
        /// 复制详情（无内容 ⇒ `null`）。
        details: Option<String>,
        retry: bool,
        undo: bool,
    },
    /// 整组失败：说明文本 · 复制详情。
    Failed {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        title: String,
        kept: bool,
        said: String,
        details: Option<String>,
    },
    /// 取消了。
    Dropped {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        title: String,
        kept: bool,
    },
}

/// `batch_keep` 事件：该批量操作的持久化字符串（原样保存，重新打开时原样传回对应接口）；已结束 ⇒ `plan: null`（删除）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct BatchKeep {
    pub ticket: String,
    pub plan: Option<String>,
}

/// `batch_local` 事件：下载到本机时需要 Kotlin 在本机侧执行的操作（`id` ＝ 该批量操作的编号，`key` ＝ 该项的键）。
/// `folder` 是创建该批量操作时 Kotlin 传入的目标目录（原样字符串，核心不解析其中的字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum LocalAsk {
    /// 打开一个文件用于写入：`over` ＝ 覆盖目标目录中该名称的文件（同名冲突时选择了覆盖）；`null` ⇒ 新建（同名时由系统另行命名）。
    /// 结果经 `batchAnswer` 传回（[`LocalOpened`]）。
    Open {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        key: String,
        folder: String,
        name: String,
        over: Option<String>,
    },
    /// 该项下载未完成（失败 · 已取消 · 已断开）：删除为它打开的文件。
    Drop {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        id: i64,
        key: String,
    },
}

/// [`LocalAsk::Open`] 的结果：已打开的描述符（所有权转交核心）· 无法打开（系统原始错误信息；说明文本由核心生成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "opened", rename_all = "snake_case")]
pub enum LocalOpened {
    Fd {
        key: String,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        fd: i64,
    },
    Refused {
        key: String,
        detail: String,
    },
}

/// 新生成的密钥：私钥 PEM（openssh-key-v1，无口令）· 对应的公钥。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct KeyPair {
    pub pem: String,
    pub public: SshPublicKey,
}

/// SSH 公钥：OpenSSH 格式的一行（`<算法> <base64> [注释]`，可直接粘贴到 authorized_keys）· 算法名（`ssh-ed25519` · `ecdsa-sha2-nistp256` …）·
/// SHA256 指纹（`SHA256:<base64 无填充>`，由连接核心生成，与桌面端校验主机密钥使用同一算法）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct SshPublicKey {
    pub line: String,
    pub kind: String,
    pub fingerprint: String,
}

/// 手机导入的 `~/.ssh/config` 中的一个具体主机（通配块已过滤；解析逻辑在连接核心）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct ConfigHost {
    /// `Host` 别名（用作标签）。
    pub alias: String,
    /// `HostName`（缺失 ⇒ 使用别名）。
    pub host_name: String,
    /// `Port`（缺失 · 无法识别 ⇒ 空：默认值只定义在连接核心）。
    pub port: Option<u16>,
    pub user: Option<String>,
    /// `IdentityFile` 原始值（手机无法读取该文件，只按文件名匹配已导入的密钥）。
    pub identity_file: Option<String>,
}

/// 手机文件页选中若干项时返回的操作：顶栏一组 · ⋯ 菜单一组 · 单选时点击该行的动作（`open` · `preview` · `download`；无动作 ⇒ `null`）。
/// 判定逻辑在 `pick-core`（与桌面文件窗口使用同一张表）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct PhoneMenu {
    pub bar: Vec<MenuEntry>,
    pub more: Vec<MenuEntry>,
    pub tap: Option<&'static str>,
}

/// 手机端的一个操作项：返回的标识 · 文案 · 是否可点击 · 禁用原因（手机没有悬停，点击后在底部显示该说明）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MenuEntry {
    pub id: &'static str,
    pub text: String,
    pub enabled: bool,
    pub why: Option<String>,
}

/// 同名冲突询问的结果（由 Kotlin 传入；`null` ＝ 取消）：整组统一处理 · 逐项处理（键 ⇒ 处理方式，未选择的项按跳过处理，由 `batch_core::answer_of` 决定）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum BatchAnswer {
    All(Decide),
    Each(std::collections::BTreeMap<String, Decide>),
}

/// `Core.dialPlan` 的结果：按手机的机器表、按名称构造连接计划（跳板依次从表中查找，支持多跳；构造逻辑在连接核心）。
/// 成功 ⇒ 构造好的请求（每一跳的 `key_path` 是该行传入的原始值：手机写入该机器的编号，Kotlin 据此解析认证信息、替换为密钥编号）；
/// 被拒绝（成环 · 找不到跳板 · 该机器配置无效 · 机器表无法解析）⇒ 说明文本 ＋ 复制详情（下层原始错误信息写入详情，同桌面端连接失败）。不回退到直连。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DialPlan {
    Ready {
        request: crate::machines::dial::DialRequest,
    },
    Refused {
        said: String,
        /// 复制详情（无内容 ⇒ `null`）。
        detail: Option<String>,
    },
}

/// `Core.chmodAsk` 的返回值：修改权限对话框的标题 · 下方说明行 · 预填值（无 ⇒ 不预填）。文案由核心生成（`batch_core::chmod_title` ·
/// `batch_core::mode_line`，与桌面端对话框相同），Kotlin 原样显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct ChmodAsk {
    pub title: String,
    pub line: String,
    pub prefill: Option<String>,
}

/// `Core.machineCheck` 的返回值：手机编辑页上的机器表（包括正在编辑的机器）的校验结果 ＋ 该机器展开后的连接地址（预览）。
/// 问题的判定与文案与桌面端 `machines-try` 共用同一实现（`ssh_dial::machine::table_fault`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct MachineCheck {
    pub fault: Option<crate::machine::MachineFault>,
    pub endpoints: Vec<crate::machines::dial::Endpoint>,
    /// 每个地址的显示文本（与 `endpoints` 一一对应；由连接核心生成，IPv6 带方括号）。
    pub shown: Vec<String>,
}

// ───── 手机核心与 Kotlin 之间那一口（`mobcore` 的 `attach`）：Kotlin 交要做的那一下，核心每变一次交整排 ─────

/// 一个本机文件副本：键（在附件栏中唯一）· 名称 · 字节数 · 核心分配过的编号（恢复显示时带上）· 新打开并传出的描述符（传出后归核心所有；已上传完成的可省略）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(deny_unknown_fields)]
pub struct AttachKept {
    pub key: String,
    pub name: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub fd: Option<i32>,
}

/// Kotlin 传给核心的操作（`tray` ＝ `open` 返回的附件栏编号）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum AttachDo {
    /// 打开某个会话的附件栏，按本机记录恢复显示（已上传完成的不重新上传）。
    Open {
        sid: crate::Sid,
        cards: Vec<AttachKept>,
    },
    /// 添加一个文件（排队）。
    Add {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        tray: i64,
        card: AttachKept,
    },
    /// ✕ 移除一个文件。
    Remove {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        tray: i64,
        key: String,
    },
    /// ［重试］：失败的 · 本机副本无法打开的重新排队；未上传完成的文件与新打开的描述符一起传入（无法打开的仍标记为「本机副本无法打开」）。
    Retry {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        tray: i64,
        cards: Vec<AttachKept>,
    },
    /// 已连接（流已连通 · 已切换到新的流）。
    Up {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        tray: i64,
    },
    /// 手机端的错误（`null` ⇒ 清除）。
    Local {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        tray: i64,
        why: Option<AttachLocal>,
    },
    /// 发送时：全部上传完成 ⇒ 返回编号并清空附件栏。
    Take {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        tray: i64,
    },
    /// 不再显示该附件栏（屏幕已关闭）：取消传输中的文件，关闭本机副本的描述符。
    Close {
        #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
        tray: i64,
    },
}

/// 核心的返回值：`open` ⇒ 附件栏编号（该机器不存在 ⇒ 0）；`take` ⇒ 编号（仍有未上传完成的 ⇒ `null`）；其他 ⇒ 原样返回附件栏编号、编号为 `null`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct AttachDone {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub tray: i64,
    pub ids: Option<Vec<String>>,
}

/// 核心传给 Kotlin 的附件栏（`attach` 事件）：每张卡片 ＋ 卡片下方的说明行 ＋ 是否断开 ＋ 是否全部上传完成（完成后 ➤ 才可用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct AttachShown {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub tray: i64,
    pub cards: Vec<AttachShownCard>,
    pub note: Option<AttachFaceNote>,
    /// 已断开、有排队文件等待连接（排队中的卡片显示为虚线）。
    pub offline: bool,
    pub ready: bool,
}

/// 一张卡片：键 · 进度 · 已发送字节数 · 上传完成后的编号 ＋ 已生成的文案（第二行 · ✕ 按钮的屏幕阅读器名称）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct AttachShownCard {
    pub key: String,
    pub phase: AttachCardPhase,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub done: u64,
    pub id: Option<String>,
    pub line: Option<String>,
    pub remove: String,
}
