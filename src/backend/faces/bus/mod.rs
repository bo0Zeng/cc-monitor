//! bus 的帧面：cc-bus 名单 · 钩子诊断。

pub mod bus_list_face; // 帧面 `bus-list`（typed）：名单问 cc-bus，叫它什么 · 在不在问观测层那一处
pub mod hooks_face; // 帧面 `hooks-diag`（typed）：cc-bus 钩子诊断，本体在 control/bus/hooks.rs
pub mod skill; // 单开的那一份 skill（cc-bus）的内嵌表：登记处登它
