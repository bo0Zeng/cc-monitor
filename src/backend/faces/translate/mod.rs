//! translate（可选插件）的帧面：`translate-want` · `translate-set` · `translate-lang-read` · `translate-lang-set` 那几条的薄壳，
//! 读记录时给每一行附译文那一格（`record_cells` 那一格的填法），批引擎的接线。每条带 `machine`：本机 ⇒ 这台的引擎答；
//! 别台 ⇒ 经 `dial::remote_ask` 交那台的后端答（译文住会话所在那台）。

pub mod ask_face; // 批引擎的接线：问一句 · 取记录 · 找号 · 推一帧 · 时刻 · 叫醒；进程里那一个引擎与发它的那条线程
pub mod cells_face; // 读存认格：ready 与 same 只这一判（`record_cells` 那一格 · `translate-want` 都先过它）
pub mod lang_face; // `translate-lang-read` · `translate-lang-set`
pub mod route; // 几条命令共用的：码表 · 挪到阻塞池 · 问别台
pub mod want_face; // `translate-want` · `translate-set`
