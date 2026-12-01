//! sessions 的 terminals 子块的帧面：终端视图 · 结束所选 · 托管终端状态行。

pub mod status_line_face; // 托管终端状态行那几格的值（瘦客户端的耳朵）与偏好页的预览 `status-line-preview`；模板 · 字段表住 host/managed/status.rs
pub mod terminals_board_face; // 「终端」视图那两条（typed）：terminals-board-here（这台那几行）· terminals-board（问到各台、合成一份）
pub mod terminals_end_face; // 帧面 `terminals-end`（typed）：终端名单「结束所选」那一批跨几台，本机同进程结束、别的台经常驻问它自己那一组，合好那一句
