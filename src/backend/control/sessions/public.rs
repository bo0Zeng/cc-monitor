//! sessions 在控制面里给别的功能用的那几样（只有转出行；别的功能点 sessions 的控制面件只经这一份）。

// 起一个托管终端跑给的那一串（名 · 工作目录 · 起它的前端 · argv）。
pub(crate) use super::launch::ccm::open_hosted;

// 问一句：用某一家的某个号起一次性会话问一句、回它答的字。本体住 `history` 包（依赖次序上排在 accounts 底下，accounts 直接引）；control 之上的功能经这一行用。
pub use crate::history::ask_once::{ask_once, AskOnce, Tier};

// 停几条会话那一条（`sessions-stop`）的入参。
pub use super::launch::session_batch::SidsReq;

// 起法别名 · 配置文件 · 别名块：账号那一侧建号删号重写别名、计划问图拼起法、足迹读启动文件候选与别名块都经这一行。
pub use super::launch::aliases;
