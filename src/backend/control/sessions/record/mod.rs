//! sessions 的控制面 · record 子块：输入框那一族里要本机后端编排的。

// 桌面聊天附件草稿那一圈（attach-draft-* 五条）：问收不收 · 送块 · 提交 · 断了重排，照 `chunk_core::attach`，推 `changed/attach`。
pub mod attach_upload;
// 桌面那一端的待发（outbox-* 六条）：本机后端替界面交 · 撤 · 落盘 · 那台接上照原编号重交，照 `face_core::outbox` 判，推 `changed/outbox`。
pub mod outbox_desk;
