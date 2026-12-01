//! [`AgentKind`]：线上的 agent 类型名（kind，如 `claude` · `codex`）—— 请求与响应中的 `agent` 都是它，线上是一个字符串。
//! 该 agent 类型在后端内部的路由名（中继路由键 · 用量记录 · 轮换记录按它记录）是另一个概念、不上线：两者只在后端 `agents` 一处转换。

use serde::{Deserialize, Serialize};

/// 线上的 agent 类型名（kind）。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/"), type = "string")
)]
pub struct AgentKind(String);

impl AgentKind {
    /// 原样接收一个 kind（供后端识别 kind 的位置与测试使用；线上传入的经反序列化）。
    pub fn new(kind: impl Into<String>) -> Self {
        AgentKind(kind.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 按 kind 查询的位置（接收 `&str`）可直接使用；按路由名查询的接收 `RouteId`（后端 `agents`），无法传入 kind。
impl std::ops::Deref for AgentKind {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for AgentKind {
    fn from(kind: &str) -> Self {
        AgentKind(kind.to_string())
    }
}

impl From<String> for AgentKind {
    fn from(kind: String) -> Self {
        AgentKind(kind)
    }
}

impl PartialEq<str> for AgentKind {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for AgentKind {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

#[cfg(test)]
#[path = "../../../../tests/common/cmd-wire/agent_tests.rs"]
mod tests;
