//! sessions 功能的线上格式：会话本身（[`session`] · 会话组 [`groups`]）与五个子模块
//! （读取记录 [`record`] · 启动会话 [`launch`] · 列表与搜索 [`history`] · 处理批准与需手动 [`asks`] · 终端 [`terminals`]）。

pub mod asks;
pub mod groups;
pub mod history;
pub mod launch;
pub mod record;
pub mod session;
pub mod terminals;
