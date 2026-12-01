//! 独立进程插件流上的帧：ccm 经该程序的标准输入 / 输出收发，每行一帧，每行一个 JSON、以 `kind` 开头。
//! 顺序：ccm 发送 `hello` ⇒ 程序返回 `manifest` ⇒ ccm 发送 `call` 或 `start` ⇒ 程序返回 `reply`。
//! 响应与常驻流上的响应相同（[`Reply`]，字节相同）；失败信封即 [`Failed`]。
//! 线上格式：多出的键、缺少必填字段 · 无法识别的 `kind` 均拒绝，不补默认值。

use super::manifest::Manifest;
use crate::failed::Failed;
use crate::frame::Reply;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// ccm 发送给插件程序的帧。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToPlugin {
    Hello(Hello),
    Call(Call),
    Start(Start),
}

/// 第一帧：ccm 支持的插件接口版本列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    pub interfaces: Vec<u32>,
}

/// 调用插件注册的命令：与常驻流请求信封的这四个字段相同，期限必须携带。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// ccm 分配的不透明字符串，响应中原样回显。
    pub id: String,
    pub cmd: String,
    /// 命令的参数；不接受参数的命令为 `null`。
    pub args: Value,
    /// 该请求愿意等待的时长（毫秒）：超时后 ccm 终止其整个进程组。
    pub within_ms: u64,
}

/// 常驻后端启动时发送的帧（只发给插件清单中声明了 `start` 的插件）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {}

/// 插件程序返回给 ccm 的帧。读取一行用 [`FromPlugin::decode`]（顶层多出的键也拒绝）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FromPlugin {
    /// 响应 `hello` 的插件清单，平铺在 `kind` 之后。
    Manifest(Manifest),
    /// 单个请求的响应：格式与常驻流上的响应相同。
    Reply(Reply),
    /// 程序整体无法响应、且不针对某个请求时返回的失败信封。
    Failed(Failed),
    /// 其注册的某个主题发生了变化。
    Changed(Changed),
}

/// 插件推送的变更通知：主题为插件清单中注册的主题，不带消息体（订阅方重新查询）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changed {
    pub topic: String,
    /// 发生变化的键；省略 ＝ 整个主题。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl ToPlugin {
    /// 编码为一行（含换行符）。
    pub fn line(&self) -> String {
        line_of(self)
    }
}

impl FromPlugin {
    /// 编码为一行（含换行符）。
    pub fn line(&self) -> String {
        line_of(self)
    }

    /// 解码一行。能解码还不够：顶层的键必须都是该帧能识别的（响应 · 失败信封的格式是常驻流共用的，本身不拒绝多出的键，
    /// 在此处拒绝；可选字段写成 `null` 也算多出）。
    pub fn decode(line: &str) -> Result<FromPlugin, String> {
        let raw: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let frame: FromPlugin = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
        let back = serde_json::to_value(&frame).map_err(|e| e.to_string())?;
        if let (Some(raw), Some(back)) = (raw.as_object(), back.as_object()) {
            if let Some(k) = raw.keys().find(|k| !back.contains_key(*k)) {
                return Err(format!("unknown field `{k}`"));
            }
        }
        Ok(frame)
    }
}

fn line_of<T: Serialize>(frame: &T) -> String {
    let mut s = serde_json::to_string(frame).expect("帧都写得成 JSON");
    s.push('\n');
    s
}

#[cfg(test)]
#[path = "../../../../../tests/common/cmd-wire/plugin/frame_tests.rs"]
mod tests;
