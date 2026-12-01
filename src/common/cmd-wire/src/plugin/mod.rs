//! 插件接口的线上格式：插件只有一种，进程内与独立进程两种绑定方式提供同一种插件清单。
//! 此处只定义格式；注册表的构造与调用在后端 `stream::inbound::registry`。

pub mod frame;
pub mod list;
pub mod manifest;
