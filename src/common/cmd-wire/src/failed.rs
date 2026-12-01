//! **对外传递的失败格式**：全仓库唯一定义。帧协议的失败响应 · CLI 接口的失败信封 · 通道上的拒绝消息体 · 桌面端命令的失败 ·
//! 一组文件操作的失败 · 手机核心传给 Kotlin 的结果行都使用它（界面与手机端的类型由此生成）。
//! 进程内的失败是 `copy_core::said::Said`（错误码可缺 · 原始错误信息单独存放）；对外传递时才转换为该格式（补齐错误码 · 原始错误信息写入复制详情）。

use serde::{Deserialize, Serialize};

/// 缺少错误码的失败在转换为响应时补上的错误码（协议文档中的兜底码）：该字段的线上取值，全仓库只定义于此。
pub const FALLBACK_CODE: &str = "failed";

/// 请求未离开本机、未到达目标机器（通道未建立 · 目标机器的常驻流到期限仍未连接 · 部署时连接失败）的错误码：
/// 连接方（`backend-dial`）与部署包（`deploy`）都引用此处。机器名无法识别时另用 [`UNKNOWN_MACHINE`]。
pub const UNREACHABLE: &str = "unreachable";

/// 请求中的机器名无法识别（不是 `"<local>"`、本端机器表中也没有该机器 ⇒ unknown_machine）：该命令未离开本机，
/// 也不会因该机器上线而恢复。是否识别只在连接方一处判断（`Table::unknown`），各处原样传递该错误码，不转换为其他错误码。
pub const UNKNOWN_MACHINE: &str = "unknown_machine";

/// 错误码供程序识别；`said` 是显示文案（不含错误码与下层原始错误信息）；`detail` 是复制详情的文本行（时刻 · 机器 · 命令 · 错误码 · 原始错误信息，
/// 由写入方排版、读取方原样复制；本端自行产生、没有详情 ⇒ 空串）；`data` 只用于按错误码定义了结构的错误码。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"))
)]
pub struct Failed {
    pub code: String,
    pub said: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "unknown"))]
    pub data: Option<serde_json::Value>,
}

impl Failed {
    /// 只有说明文本（本端产生：没有对端提供的错误码 ⇒ 兜底码；没有详情）。
    pub fn local(said: String) -> Failed {
        Failed {
            code: FALLBACK_CODE.to_string(),
            said,
            detail: String::new(),
            data: None,
        }
    }

    /// 对端未提供错误码（未到达命令层）⇒ 兜底码。
    pub fn code_or_fallback(code: Option<String>) -> String {
        code.filter(|c| !c.is_empty())
            .unwrap_or_else(|| FALLBACK_CODE.to_string())
    }
}

/// 本端自行产生的说明文本（[`Failed::local`]）。
impl From<String> for Failed {
    fn from(said: String) -> Failed {
        Failed::local(said)
    }
}

impl From<&str> for Failed {
    fn from(said: &str) -> Failed {
        Failed::local(said.to_string())
    }
}

/// 格式化输出即为显示文案（详情另行获取）。
impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.said)
    }
}

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/failed_tests.rs"]
mod tests;
