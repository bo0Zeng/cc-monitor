//! 远程屏幕命令（`screen-*`）的请求参数与响应。每条都携带 `machine`：不是本机时由本机后端转发给该机器的后端响应。
//! 响应只包含路径与数值，不包含图像。

use crate::machine::Machine;
use serde::{Deserialize, Serialize};

/// `screen-open` 的请求参数：在 `machine` 指定的机器上打开一块屏幕。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenOpenReq {
    pub machine: Machine,
    /// 屏幕名（省略 ⇒ 后端按时刻生成）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub name: Option<String>,
    /// `宽x高`（省略 ⇒ 1280x800）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub size: Option<String>,
    /// 打开屏幕的会话（记录到元数据；省略 ⇒ 空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub owner: Option<String>,
    /// 该屏幕为安卓：屏幕上的模拟器所用的 adb 与序列号（打开屏幕时记录到元数据；该机器 `/dev/kvm` 不可写 ⇒ `no_kvm`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub android: Option<ScreenAndroid>,
    /// 与屏幕一起启动的操作者会话（工作目录在屏幕的数据目录中，分派任务经 `screen-task`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub operator: Option<ScreenOperator>,
}

/// 打开屏幕时记录的安卓信息：adb 的绝对路径 · 模拟器的序列号（`emulator-<端口>`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenAndroid {
    pub adb: String,
    pub serial: String,
}

/// `android-tap` 的请求参数：在设备像素坐标 (x, y) 处点击一次。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AndroidTapReq {
    pub machine: Machine,
    pub screen: String,
    pub x: u32,
    pub y: u32,
}

/// `android-type` 的请求参数：输入一段文本（只接受可打印 ASCII）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AndroidTypeReq {
    pub machine: Machine,
    pub screen: String,
    pub text: String,
}

/// `android-shot` 的响应：设备截图（PNG，位于屏幕所在机器的数据目录中）的路径与宽高（设备像素）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct AndroidShot {
    pub path: String,
    pub width: u32,
    pub height: u32,
}

/// 控件树的一个节点（只保留有文本 · 资源 id · 描述或可点击的节点）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct AndroidNode {
    pub text: String,
    pub id: String,
    pub desc: String,
    pub class: String,
    /// 左 · 上 · 右 · 下（设备像素）。
    pub bounds: [i32; 4],
    pub clickable: bool,
}

/// `android-tree` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct AndroidTree {
    pub nodes: Vec<AndroidNode>,
}

/// 只指定一块屏幕的命令（`screen-close` · `screen-look`）的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenReq {
    pub machine: Machine,
    pub screen: String,
}

/// `screen-list` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenListReq {
    pub machine: Machine,
}

/// 一块屏幕（列表中的一行 · 打开 · 关闭的响应）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenRow {
    pub screen: String,
    /// X 显示编号。
    pub display: u32,
    pub width: u16,
    pub height: u16,
    /// 尺寸文本（由该机器生成，界面原样显示）。
    pub size: String,
    /// 打开屏幕的会话（空 ＝ 未提供）。
    pub owner: String,
    /// 当前是否有用户持有输入控制。
    pub held: bool,
    /// 打开时间（unix 毫秒）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub opened_ms: i64,
    /// 该屏幕的操作者会话（未启动 ⇒ 缺失）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub operator: Option<String>,
}

/// `screen-list` 的响应：该机器当前存在的屏幕，按打开顺序排列。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenList {
    pub screens: Vec<ScreenRow>,
}

/// `screen-close` 的响应：被关闭的屏幕。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenClosed {
    pub screen: String,
}

/// `screen-launch` 的请求参数：在屏幕上启动一个程序（经由一个托管终端）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenLaunchReq {
    pub machine: Machine,
    pub screen: String,
    pub argv: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub cwd: Option<String>,
}

/// `screen-launch` 的响应：启动该程序的托管终端。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenLaunched {
    pub terminal: String,
}

/// 屏幕上的一块区域（像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenRegion {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// `screen-shot` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenShotReq {
    pub machine: Machine,
    pub screen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub region: Option<ScreenRegion>,
    /// 截图后发送给该屏幕的所属会话（一条带路径的消息）；没有所属会话 ⇒ `no_owner`，截图仍保留。默认不发送。
    #[serde(default)]
    pub give: bool,
}

/// 一张截图（PNG，位于屏幕所在机器的数据目录中）：路径与宽高。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenShot {
    pub path: String,
    pub width: u16,
    pub height: u16,
    /// 已发送给所属会话（`screen-shot {give}` 时）。
    #[serde(default)]
    pub given: bool,
}

/// `screen-look` 的响应：该屏幕的当前状态（整屏截图 · 是否有用户持有输入控制）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenLook {
    pub shot: ScreenShot,
    pub held: bool,
    /// 控件列表的来源适配器（`atspi` · `canvas` · `canvas+ocr`）。
    pub adapter: String,
    /// 控件列表：每行一个，`#编号 角色 「名称」 [x,y,w,h] 标记…`（编号用于 `screen-act` 的 `target`）。
    pub widgets: Vec<String>,
}

/// 指针按键。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "snake_case")]
pub enum ScreenButton {
    #[default]
    Left,
    Middle,
    Right,
}

/// 一个动作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScreenAction {
    Click {
        /// 提供了 `target`（`#编号`）⇒ 可省略，使用该控件框的中心。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        x: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        y: Option<u16>,
        #[serde(default)]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<ScreenButton>"))]
        button: ScreenButton,
        #[serde(default)]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
        double: bool,
    },
    Drag {
        x: u16,
        y: u16,
        to_x: u16,
        to_y: u16,
    },
    Scroll {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        x: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        y: Option<u16>,
        down: bool,
        #[serde(default)]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<u16>"))]
        steps: u16,
    },
    /// 按键名组合（`ctrl+a` · `enter`）。
    Keys {
        keys: String,
    },
    Type {
        text: String,
    },
}

/// `screen-act` 的请求参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenActReq {
    pub machine: Machine,
    pub screen: String,
    pub action: ScreenAction,
    /// 上一次 `screen-look` 列表中的编号（`#3`）：提供 ⇒ 点击该控件框的中心（覆盖动作中的坐标；拖动时为起点）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub target: Option<String>,
}

/// `screen-act` 的响应：动作完成且画面稳定后的效果（只包含区域与文本，不包含图像）。三个字段始终输出（空 ＝ `null`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenActed {
    /// 画面变化区域的外框（比较动作前与动作后稳定时的两帧；无变化 ⇒ `null`）。
    pub changed: Option<ScreenRegion>,
    /// 画面是否已稳定（假 ＝ 达到上限时仍在变化，`changed` 为该时刻的比较结果）。
    pub settled: bool,
    /// 获得焦点的控件：控件列表中的对应行（`#编号 角色 「名称」 [x,y,w,h] …`，编号用于 `target`）；
    /// 没有结构化控件树（画布）· 没有焦点 ⇒ `null`。
    pub focus: Option<String>,
}

/// `screen-hands` 的请求参数：该屏幕上用户录制的操作记录（提供 `n` 时只列出该份）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenHandsReq {
    pub machine: Machine,
    pub screen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub n: Option<u32>,
}

/// 用户录制的一份操作记录（只返回路径与数值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenHandsRow {
    pub n: u32,
    /// 步数。
    pub steps: u32,
    /// 参数名（用户输入的文本 · 选择的条目）。
    pub params: Vec<String>,
    pub steps_path: String,
    pub sop_path: String,
    /// 已完成（用户已交还控制）。
    pub closed: bool,
    /// 已发送给哪个会话（`nobody` ＝ 没有可发送的会话；空 ＝ 尚未发送）。
    pub delivered: String,
}

/// `screen-hands` 的响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenHands {
    pub hands: Vec<ScreenHandsRow>,
}

/// `screen-replay` 的请求参数：按第 `hands` 份记录回放（`params` 覆盖录制时的值；`from` · `until` 是步骤编号，从 1 开始）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenReplayReq {
    pub machine: Machine,
    pub screen: String,
    pub hands: u32,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<std::collections::BTreeMap<String, String>>")
    )]
    pub params: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub from: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub until: Option<u32>,
}

/// `screen-replay` 的结果：完成 · 在第几步受阻（附截图 · 控件列表 · 最接近的候选）· 用户接管后一直未交还控制。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum ScreenReplayed {
    Done {
        steps: u32,
    },
    Stuck {
        step: u32,
        /// `not_found` · `ambiguous`。
        why: String,
        shot: String,
        widgets: Vec<String>,
        candidates: Vec<String>,
    },
    Paused {
        step: u32,
    },
}

/// 等待条件。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(tag = "until", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScreenUntil {
    /// 连续 `quiet_ms` 毫秒没有更新（默认 500）。
    Stable {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
        quiet_ms: Option<u64>,
    },
    /// 与该图像相似（屏幕所在机器上的一份 PNG，同尺寸整屏；平均差 ≤ `tolerance`，默认 2.0）。
    Like {
        image: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(any(test, feature = "ts"), ts(optional))]
        tolerance: Option<f64>,
    },
}

/// `screen-wait` 的请求参数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenWaitReq {
    pub machine: Machine,
    pub screen: String,
    pub until: ScreenUntil,
    /// 期限（默认 10000，上限 60000）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub within_ms: Option<u64>,
}

/// 无内容的响应（等待条件已满足 · 安卓点击完成 · 输入完成）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
pub struct ScreenDone {}

/// 打开屏幕时一起启动的操作者会话（提供该字段时启动）：`alias` 是启动别名（缺失 ⇒ 不使用别名、模型使用 Sonnet）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenOperator {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub alias: Option<String>,
}

/// `screen-task` 的请求参数：向该屏幕的操作者分派一项任务。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenTaskReq {
    pub machine: Machine,
    pub screen: String,
    /// 任务目标（写明验收标准）。
    pub goal: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[cfg_attr(
        any(test, feature = "ts"),
        ts(optional, as = "Option<std::collections::BTreeMap<String, String>>")
    )]
    pub params: std::collections::BTreeMap<String, String>,
    /// 期望在几分钟内回复（只写入消息文本与任务记录，后端不计时）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub within_min: Option<u32>,
    /// 结论发回的会话（屏幕所在机器上的；缺失 ⇒ 屏幕的所属会话）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub from: Option<String>,
}

/// `screen-task` 的响应：回执编号 · 已发送给哪个操作者会话。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenTasked {
    pub task: u32,
    pub operator: String,
}

/// 操作者的结论：成功 · 失败 · 不确定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "snake_case")]
pub enum ScreenVerdict {
    Done,
    Failed,
    Unsure,
}

/// `screen-task-done` 的请求参数：操作者报告第 `task` 项任务的结果（路径均位于屏幕所在的机器上）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenTaskDoneReq {
    pub machine: Machine,
    pub screen: String,
    pub task: u32,
    pub verdict: ScreenVerdict,
    /// 一句话结论（依据 · 受阻之处 · 需要询问的问题）。
    pub summary: String,
    /// 执行的步骤，每步一句。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub steps: Vec<String>,
    /// 截图（复制到 `tasks/<编号>/shots/`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<Vec<String>>"))]
    pub shots: Vec<String>,
    /// 一份 `steps.json`（复制为 `tasks/<编号>/steps.json`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub steps_json: Option<String>,
    /// 一份 `sop.md`（复制为 `tasks/<编号>/sop.md`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sop: Option<String>,
}

/// `screen-task-done` 的响应：该任务的目录 · `report.md` · 已发回的会话（缺失 ＝ 发送失败 · 没有发起会话）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/screens/")))]
#[serde(rename_all = "camelCase")]
pub struct ScreenTaskDone {
    pub dir: String,
    pub report: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub told: Option<String>,
}
