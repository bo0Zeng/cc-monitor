//! sessions 在 faces 里给别的功能用的那几样（只有转出行；别的功能点 sessions 的帧面件只经这一份）。

// 往一条会话的输入队放一句（这台的本体 · 那条会话在哪个目录）。
pub(crate) use super::record::session_queue_face::{cwd_here, put_here};

// 放一句没放成的那几种（`put_here` 的错）：计划退回照它分。
pub(crate) use super::record::session_queue_face::SessionQueuePutErr;

// 按记录 id 取这台家里那条会话的通用记录（凑齐就停；找不到 ⇒ 空）：翻译取原文用它。
pub use super::history::record_pick::records_of;

// 起一条会话 · 停几条会话：`session-open` · `sessions-stop` 两条命令的本体（屏起停它的操作者会话经这两个）。
pub(crate) use super::launch::session_batch_face::SessionsStop;
pub(crate) use super::launch::session_open_face::SessionOpen;

// 一份成品整份的上限（不截断）：别的功能的只读查询也照它量。
pub(crate) use super::record::read_face::LINES_CAP_BYTES;
