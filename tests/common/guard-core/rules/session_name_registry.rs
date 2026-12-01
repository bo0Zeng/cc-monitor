//! **会话名产出点清账 + 递减棘轮**（账本 S12 的落地形态）。
//!
//! # 现在的样子
//!
//! 产会话名的本体只有一处：后端 `control/sessions/launch/ccm/plan.rs`（`derive_tmux_name` · `fork_tmux_base`，
//! 起会话那台自己铸，前端零产名点）；另登一处只判名字形状、不产名的消费点（`gate_rules.rs`）。
//! 逐处登记住 `session_name_registry_tests.rs` 的 `REGISTERED`，每处写明类别与归谁：
//! **多一处 ⇒ 红**（防回潮）；**少一处 ⇒ 也红**（登记跟着删）。
//!
//! # 它查什么、查不了什么
//!
//! 查的是「`-cc` / `_cc` 紧跟收尾引号」这个**构造形态**（生产段，注释与测试段剥掉）。
//! ⚠ 裸查 `-cc` 会撞上 CSS 类名（`settings-cc-profile-status`）与命令 id（`open-cc-bus`）——
//! 普查时实测过，收紧到「紧跟引号」才干净。
//! ⚠ **查不了「不带 `cc` 后缀的会话名生成」**（真要另起一套命名它就看不见）。
//! **比没有强，别读成证明。**

#[cfg(test)]
#[path = "session_name_registry_tests.rs"]
mod tests;
