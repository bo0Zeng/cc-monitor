//! sessions 的 history 子块的帧面：读一份会话记录 · 全文搜索。

pub mod history_face; // 读一份会话记录的那几条（typed）：history-read · -page · -lines · -run · -tail · -branch · -record · sessions-needs
pub mod need_items; // 扩展点 `need_items` 的那一口：拼需手动清单时问开着的插件这台计划里要人看的条目（装的是登记处汇好的那一个）
pub mod record_pick; // 按记录 id 取通用记录（公开面 `records_of`）：从文件尾往前读，凑齐就停
pub mod search_face; // 全文搜索那两条（typed）：`history-search` · `history-search-merge`；本体在 observe/search_query.rs
