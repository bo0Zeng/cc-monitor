//! 帧与命令两端必须一致的契约类型（只定义形状，不含判定逻辑）。
//!
//! - [`files::bookmarks`]：书签两条命令（`bookmarks-read` · `-edit`）的请求参数与响应，以及目录归一化的唯一实现；
//! - [`call`]：命令的身份（[`Call`]：命令名与响应类型挂在请求参数类型上）与 `calls!` 表 —— 命令身份的唯一声明
//!   （测试与手机端生成的类都以它为准：表中每条命令的名字，以及按响应类型解码再编码的步骤）；
//! - [`sessions::launch::exit_policy`]：「退出行为」设置的取值（`exit-policy-read` · `-set` 的响应）；
//! - [`assets`]：资产目录同步命令（`assets-sync`）的请求参数与响应；
//! - [`sessions::terminals::terminal`]：为指定机器打开终端的命令（`terminal-ssh`）的请求参数与响应；
//! - [`machines::deploy`]：安装 · 卸载远程后端的两条命令（`deploy-install` · `deploy-uninstall`）的请求参数与响应；
//! - [`files`]：文件管理命令族（`files-*`）的请求参数与响应，路径以原始字节传输（[`files::WirePath`]）；
//! - [`front`]：↗ 切换到终端的线上类型（浮层数据 · 按钮 · 桌面端前置窗口时传给出口的数据 · 窗口跳转的结果码及其数据；文案生成在 `face_core::front`）；
//! - [`frame`]：后端发给客户端的帧（每种帧一个具名结构，记录字段是类型参数）与逐行解码的 [`frame::decode`]；
//! - [`live`]：实时卡片（`live_card` 帧）的线上格式与归一化流中块的种类（[`live::BlockKind`]）；
//! - [`machine`]：表示「本次请求的目标机器」的唯一类型 [`Machine`]（线上是一个字符串，本机固定为 `"<local>"`）；
//! - [`machines::dial`]：连接核心写出、读取方解析的几种行（阶段 · ack · 完整结果）；
//! - [`agent`]：线上的 agent 类型名 [`AgentKind`]（kind；后端内部的路由名不上线）；
//! - [`attach`]：连接常驻流时握手的两行（attach 行 · 响应）与新旧版本三态 [`attach::Relation`]；
//! - [`sessions::record::attachment`]：聊天消息随附的附件（`session-attachment-*` 三条命令的请求参数与响应 · 记录中识别出的附件项）；
//! - [`sessions::record::watch`]：「该流订阅了哪些会话」（`stream-watch` 的请求参数与响应；attach 行携带的是同一份参数）；
//! - [`accounts`]：账号库命令（`accounts-*`）的请求参数与视图数据；
//! - [`accounts::quota`]：`quota-read` 的响应（用量记录的显示状态 · 已生成的文本行 · 是否启动计时窗口的判定）；
//! - [`accounts::rotation`]：轮换命令（`rotation-*`）的响应与失败时携带的 `data`；
//! - [`cells`]：视图字段的两种标记类型（已生成的文本 [`cells::Words`] · 语气 [`cells::Tone`]）；
//! - [`sessions::session`] · [`sessions::asks::needs`] · [`sessions::history::listing`] · [`sessions::record`]：手机端调用的命令的请求参数与响应（会话族 · 需手动处理 · 历史列表 · 读取记录及通用记录；
//!   记录字段的识别逻辑与无法识别时的文案在 `face_core::record`）；
//! - [`sessions::record::md`]：助手正文的块树（[`sessions::record::md::Doc`]：后端 `md-core` 只解析一次，两端按它排版）与单段高亮的响应（[`sessions::record::md::SegHl`]）；
//! - [`open`]：启动会话的两条命令（`session-open` · `session-open-facts`）的请求参数；
//! - [`phone`]：手机内嵌的 Rust 核心与 Kotlin 之间的接口层（JNI 上报的事件 · 各接口的返回值；Kotlin 使用由此生成的类）；
//! - [`plan`]：计划读取命令族（`plan-*`）的响应与计划反查 `plan-files` 的响应（界面 · 文件窗口 · 手机核心都按它解码）；
//! - [`files::transfer`]：`transfer-copy` 的请求参数（把一组文件从一台机器复制到另一台；两端都可以是本机）与手机内嵌核心分块传输的两种返回值；
//! - [`shapes`]：每条 typed 命令（请求参数 · 响应 · 错误码都由 Rust 类型生成的命令）的形状指纹。
//!   后端在 hello 中发送自己的那份，客户端与自己编译进来的那份比较：一致则直接按类型使用，不一致则提示「该机器的后端版本不同」。
//!   表由后端的测试从类型计算生成，每个功能一份写入 `src/shapes/<功能>.rs`，由 `src/shapes/mod.rs` 合成全表（过期即失败），此处只存放这些表。
//! - [`sessions::groups`]：分组命令族的线上格式（单台机器的部分 · 多台合并后的结果）；多台合并在 `face_core::groups::merge`（本机后端与手机核心调用同一实现）；
//! - [`sessions::history::search`]：全文搜索命令族的线上格式（单台机器的响应 · 多台合并后的结果）；多台合并在 `face_core::search::merge`（本机后端与手机核心调用同一实现）；
//! - [`resync`]：手动重新同步（`resync`）的请求参数与响应（响应携带该机器当前的能力信息，桌面端读取后替换握手时的那份）；
//! - [`sessions::launch::rewind`]：编辑已发送的消息（发送时选择回退方式）随消息携带的数据 · 发送时的选项（`session-rewind-options`）；
//! - [`sessions::record::queue`]：会话输入队列的三条命令（`session-queue-*`）的请求参数与回执 · 单个会话的队列列表（也是 `changed {session_queue}` 的消息体）；
//! - [`sessions::record::tasks`]：`tasks-list` 的响应（单个会话的任务列表，也是 `changed {tasks}` 的消息体）；
//! - [`sync`]：带键集合的同步格式（版本标记 · 单次响应 · 客户端按响应更新本地副本的步骤）；
//! - [`failed`]：对外传递的失败格式（错误码 · 说明文本 · 复制详情 · 按错误码定义结构的 `data`），全仓库唯一定义；
//! - [`fnv`]：FNV-1a（只求稳定，不防篡改）的唯一实现：形状指纹 · 记录摘要 · 骨架文件名 · 目录锁名等都调用它；
//! - [`keys`]：xterm 键码（按键 ⇒ 发送给终端的字节，以及反向映射）的唯一一张表：后端托管终端发送按键 · 手机键条与旧按钮迁移（经 JNI）都使用它；
//! - [`b64`]：base64（RFC 4648 标准字母表、带填充）的唯一实现：后端 CLI 参数 · 出网代理鉴权 · 桌面端的 PowerShell 编码命令都调用它；
//! - [`screens`]：远程屏幕命令（`screen-*`）的请求参数与响应；
//! - [`translate`]：翻译插件命令（`translate-*`）的请求参数与响应 · 记录行上的译文字段。
//! - [`plugin`]：插件接口的线上格式（插件清单 · 独立进程绑定的帧）。

pub mod accounts;
pub mod agent;
pub mod assets;
pub mod attach;
pub mod b64;
pub mod board;
pub mod bus;
pub mod call;
pub mod cells;
pub mod diagnostics;
pub mod dot_look;
pub mod failed;
pub mod files;
#[cfg(any(test, feature = "ts"))]
pub mod fingerprint;
pub mod fnv;
pub mod frame;
pub mod frame_shapes;
pub mod front;
pub mod keys;
pub mod live;
pub mod machine;
pub mod machines;
pub mod open;
pub mod phone;
pub mod plan;
pub mod plugin;
pub mod resync;
pub mod screens;
pub mod sessions;
pub mod shapes;
pub mod sid;
pub mod sync;
pub mod translate;

pub use agent::AgentKind;
pub use call::Call;
pub use machine::{Machine, Route, LOCAL};
pub use sid::Sid;

/// 两端形状指纹不一致的命令被视为「该机器不支持」时使用的错误码（客户端预先拒绝，不发送任何字节；显示文案为 `peerVersion.said.differs`）。
pub const SHAPE_DIFFERS: &str = "backend_differs";

/// 目标机器的后端不支持该命令（客户端按 `hello.commands` 预先拒绝，或目标机器收到后返回不支持）。显示文案为 `copy_core::backend_old`。
pub const UNKNOWN_COMMAND: &str = "unknown_command";

/// 向某台机器发出的请求失败、且失败并非由该机器返回时使用的错误码（`comms_inward::backend_route::CallError::code`，桌面 · 手机 · 常驻转发共同读取）：
/// 同一连接上等待中的请求已达上限，未发送。
pub const TOO_MANY_PENDING: &str = "too_many_pending";
/// 见 [`TOO_MANY_PENDING`]：连接已断开。
pub const DISCONNECTED: &str = "disconnected";
/// 见 [`TOO_MANY_PENDING`]：到期限时目标机器仍未响应。
pub const TIMEOUT: &str = "timeout";
/// 见 [`TOO_MANY_PENDING`]：已取消（目标机器确认了取消）。
pub const CANCELLED: &str = "cancelled";
/// 目标机器已响应，但响应后附带的消息体超过读取方的上限（`resident_client::line::BODY_CAP`），读取后被丢弃：该请求立即失败。
/// 显示文案为 `link.reply.bodyOver`。
pub const BODY_TOO_LARGE: &str = "body_too_large";

/// 后端自身设置文件的当前状态（偏好 · 机器表使用同一格式）：未设置 · 可解析 · 无法解析（无法解析时仍按默认值响应，不算失败）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "lowercase")]
pub enum FileState {
    Absent,
    Ok,
    Unreadable,
}

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本 crate 的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
