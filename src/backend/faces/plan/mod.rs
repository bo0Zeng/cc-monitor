//! plan 的帧面：计划读面 · 问图 · 退回 · 认可。

pub mod plan_ask_face; // 帧面 `plan-ask`：问图开框前那一问（拼开口那句 · 记这台问图用的别名）
pub mod plan_face; // 帧面 `plan-list` · `plan-read` · `plan-cell-view`：计划读面要的这台事实（pb 装在哪 · 会话在哪些目录 · id 是哪个会话）
pub mod plan_return_face; // 帧面 `plan-return`：计划退回（拼那一行 · 判能不能送 · 走 `terminal-input` 的本体 · 记已退回）
pub mod plan_review_face; // 帧面 `plan-ack` · `plan-unack`：计划认可（记在后端自己的 `plan-review.json`）
pub mod skill; // 单开的那一份 skill（ccm-plan）的内嵌表：登记处登它
