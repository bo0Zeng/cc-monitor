//! translate（可选插件）在控制面的那一半：译文住会话所在那台（`~/.cc-monitor/translate/`），一段一份、按原文摘要认；
//! 屏上正在看的段排进批，一发「问一句」翻一批，回填好写存、推 `translate` 主题。核心不认识它（帧面 `faces/translate` 接线）。

pub mod engine; // 批引擎 `Engine` 与调用方交进来的六样 `Hands`
pub mod extract; // 抽字与回填：代码块 · 行内代码 · 路径不送，回填照占位拼回
pub mod failed; // 没译成的账（只在内存）
pub mod lang; // 目标语言（lang.json）
pub mod on; // 「译」开没开（on.json）
pub mod prompt; // 拼问话与解回话
pub mod queue; // 批与在飞账（Engine 的 enqueue · is_pending · tick · next_due · done）
pub mod shot; // 一发：问 · 解 · 回填 · 写存 · 推
pub mod skip; // 不送：已是目标语言 · 没有可译的字
pub mod store; // 译文账（<会话>.json）
pub mod unit; // 段的身份与原文摘要
