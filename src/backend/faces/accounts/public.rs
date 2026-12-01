//! accounts 在帧面里给别的功能用的那几样（别的功能点 accounts 的帧面件只经这一份；只有转出行）。

pub use super::session_account_face::ask_account;

// MCP 列表那一条里需登录的解法（每个号怎么登）：assets 的 `mcp-read` 写字时用。
pub(crate) use super::login_face::mcp_fix;
pub use super::login_face::McpLoginFix;
