//! 「退出行为」这个值（存储在后端所在的机器上）的两条命令：`exit-policy-read`（monitor 退出分支在决定时实时查询）· `exit-policy-set`（设置页经通道写入）。
//! 两条命令的响应结构相同。

use serde::{Deserialize, Serialize};

/// `exit-policy-read` 的请求参数：不接受参数（缺省 · `null` · `{}` 均可，多出任何键 ⇒ `bad_args`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields)]
pub struct ExitPolicyReadReq {}

/// `exit-policy-set` 的请求参数：要写入的值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExitPolicySetReq {
    pub kill_on_exit: bool,
}

/// 一次读取结果的线上结构（`exit-policy-read` 与 `exit-policy-set` 共用）。`said` 是渲染好的文字，界面原样显示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/"))
)]
#[serde(rename_all = "camelCase")]
pub struct ExitPolicy {
    /// 未设置 · 已选择 · 无法读取（同样正常响应，不算失败）：同一个文件的三种状态（[`crate::FileState`]）。
    pub state: crate::FileState,
    /// 生效值：monitor 退出时结束本机后端守护进程。
    pub kill_on_exit: bool,
    /// `unreadable` 时的原因（不含原始错误信息）。
    pub reason: Option<String>,
    /// `unreadable` 时可复制的详情（时刻 · 机器 · 命令 · 错误码 · 原始错误信息；排列方式同失败响应）。
    pub detail: Option<String>,
    /// 该文件的路径（位于 `~/.cc-monitor/` 下；无法确定家目录时为 `null`）。
    pub path: Option<String>,
    /// 这个值含义的一句说明。
    pub said: String,
}
