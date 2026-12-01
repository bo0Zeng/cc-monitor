//! 连接常驻流时握手的两行（hello 之后、流开始之前）：客户端发送的 attach 行 · 常驻后端（或其前置的小中继）返回的响应行。
//! 后端 · 桌面 · 手机共用同一份定义；新旧版本由目标机器收到 attach 行时判断（[`Relation`]），客户端不另行查询。

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// attach 行：请求流 ＋ 查看端的时区 ＋ 客户端当前版本的标识 ＋ 是否接受 deflate ＋ 订阅列表。含无法识别的字段 ⇒ 目标机器返回 `refused`（无法识别该格式的就是早于该格式的版本）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachLine {
    pub attach: Yes,
    /// 查看端的时区（IANA 名；缺失或无法识别 ⇒ UTC）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// 客户端当前版本的标识（`BUILD_ID`）；客户端未附带后端二进制 ⇒ 省略，目标机器也不返回新旧关系。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine: Option<String>,
    /// 接受 deflate：目标机器在响应中确认（[`AttachReply::Ok`] 的 `deflate`）⇒ 响应行之后发来的全部字节是一个 raw deflate 流（每帧 sync flush）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deflate: bool,
    /// 订阅列表，只含会话 id（`stream-watch` 参数的 `sids`）：目标机器从该流的第一帧起按它发送。省略 ＝ 从未上报 ＝ 全部发送（用于不上报订阅列表的客户端）。
    /// 主线外列表（`branch`）与客户端保留的（`kept`）不在此行：列表再长也只增加 id，连接后客户端经 `stream-watch` 上报完整的一份。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<Vec<String>>,
    /// 请求目标机器已归并好的视图数据（桌面端）：会话帧之后紧跟当前的完整列表（`session_seats`），实时卡片改发归并后的结果（`live_now`，取代 `live_card`）。
    /// 省略（手机 · 各机器之间的常驻流）⇒ 按原始帧发送，由客户端自行归并。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
    /// 只查询新旧版本、不订阅流（桌面端探测本机套接字上的另一个构建）：目标机器返回响应（按 `mine` 带上新旧关系）后即关闭连接，不作为流客户端。
    /// 无法识别该字段的机器早于该格式 ⇒ 拒绝为 [`REFUSE_MALFORMED`]。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub probe: bool,
    /// 该连接经小中继（`--resident-attach`）接入，来自其他机器：由小中继如实设置（与客户端自己是否填写、填写何值无关），
    /// 本机数据目录中直连套接字的进程不带此字段。目标机器据此拒绝只接受本机发起的命令（写入本机独有状态的 ④）。
    /// 无法识别该字段的机器早于该格式 ⇒ 拒绝为 [`REFUSE_MALFORMED`]。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub via_attach: bool,
}

impl AttachLine {
    /// 完整的一行（含换行符）。
    pub fn line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }
}

/// 线上恒为 `true` 的字段（其他值 ⇒ 解码失败）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Yes;

impl Serialize for Yes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(true)
    }
}

impl<'de> Deserialize<'de> for Yes {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Yes, D::Error> {
        match bool::deserialize(d)? {
            true => Ok(Yes),
            false => Err(serde::de::Error::custom("`attach` must be true")),
        }
    }
}

/// attach 响应（小中继断开时也作为第一行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "attach", rename_all = "snake_case")]
pub enum AttachReply {
    /// 已连接；`relation` ＝ 目标机器相对 attach 行中 `mine` 的新旧关系（未带 `mine` ⇒ 缺失）。
    Ok {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        relation: Option<Relation>,
        /// 确认了 attach 行中的 `deflate`：此行之后全部压缩（客户端未请求 ⇒ 不返回、不压缩）。
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        deflate: bool,
    },
    /// 已拒绝：原因是闭集常量（[`REFUSE_MALFORMED`] · [`REFUSE_ABSENT`] · [`REFUSE_UNREACHABLE`]）。
    Refused { reason: String },
}

/// 拒绝原因（闭集，后端写入 · 两端读取同一份）：常驻后端无法识别 attach 行（早于该格式 ⇒ 客户端视为旧版本）。
pub const REFUSE_MALFORMED: &str = "malformed-attach";
/// 小中继（`--resident-attach`）断开：无进程监听（刚启动尚未绑定 / 启动后立即退出）⇒ 客户端执行 `--resident-ensure`。
pub const REFUSE_ABSENT: &str = "absent";
/// 小中继断开：其他原因（不属于当前用户 · 路径无效）。重新连接结果相同。
pub const REFUSE_UNREACHABLE: &str = "unreachable";

impl AttachReply {
    /// 完整的一行（含换行符）。
    pub fn line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }

    /// 解析一行为响应；格式不符 ⇒ `None`。
    pub fn of(line: &str) -> Option<AttachReply> {
        serde_json::from_str(line.trim()).ok()
    }
}

/// 流请求行（常驻套接字上的第三类请求，与 attach 行在同一处分流）：该连接要打开一条「流」—— 目标机器 · 操作 · 参数。
/// 目标机器返回一行 [`FlowReply`]：`opened` 之后该连接传输的就是流的原始字节，任一端关闭 ＝ 整条流关闭。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowLine {
    pub flow: Yes,
    /// 目标机器（同帧协议命令的 `machine`；本机 ＝ `<local>`）。
    pub origin: crate::Machine,
    /// 操作名（后端注册表 `FLOWS` 支持的操作）。
    pub op: String,
    /// 参数（格式由该操作定义）。
    #[serde(default)]
    pub args: serde_json::Value,
}

impl FlowLine {
    /// 完整的一行（含换行符）。
    pub fn line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }
}

/// 流请求行的响应：打开成功 ⇒ 之后是原始字节；被拒绝 ⇒ 返回失败信息（错误码 · 说明文本 · 复制详情），随后关闭。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowReply {
    Opened,
    Refused(crate::failed::Failed),
}

impl FlowReply {
    /// 完整的一行（含换行符）。
    pub fn line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }

    /// 解析一行为响应；格式不符 ⇒ `None`。
    pub fn of(line: &str) -> Option<FlowReply> {
        serde_json::from_str(line.trim()).ok()
    }
}

/// 对方构建相对客户端当前版本的新旧关系（比较函数是 `deploy_contract::build_relation`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, rename = "VersionRelation", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Same,
    Older,
    Newer,
    /// 任一方无法解析排序键 · 排序相同但名称不同 · 客户端未附带后端二进制。
    Incomparable,
}

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/attach_tests.rs"]
mod tests;
