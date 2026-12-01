//! sessions 的 record 子块的帧面：读面 · Markdown 块树 · 代码高亮 · 会话输入队。

pub mod md_doc_face; // 帧面 `md-doc`（typed）：一段 Markdown 原文 ⇒ 块树（思考展开 · 工具结果切到 Markdown · 计划格正文）
pub mod prose_hl_face; // 帧面 `prose-hl`（typed）：拉一段正文的代码高亮，本体在 md-core（进程里常驻一份高亮器、按内容缓存）
pub mod read_face;
pub mod record_cells; // 扩展点 `record_cells` 的那一口：读记录出成品前问开着的插件给每一行附一格（装的是登记处汇好的那一个） // 只读查询的帧面宿主（8 条：history-* / accounts-*）—— 薄壳，本体在 observe/，住顶层的理由同 files/
pub mod session_queue_deliver; // 会话输入队的投递：主人这台一条线程，到「能送」才送一条（送字本体在 session_send.rs）
pub mod session_queue_face; // 会话输入队那三条（typed）：session-queue-put（往会话说一句的唯一入口）· -cancel · -read，本体在 history/session_queue.rs
pub(crate) mod session_queue_hop; // 会话输入队那三条的跨台那一跳：会话不在这台 ⇒ 交给那台的常驻，够不到 ⇒ offline
