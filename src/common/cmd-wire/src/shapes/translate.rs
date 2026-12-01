//! 功能 `translate` 登的 typed 命令的形状指纹（拼成全表的那一步在 `mod.rs`）。
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这份并红）：别手改。

/// `(命令, 形状指纹)`，按命令名排。
pub const SHAPES: &[(&str, &str)] = &[
    ("translate-lang-read", "8ed952a8"),
    ("translate-lang-set", "6284630d"),
    ("translate-set", "b4ff9ebc"),
    ("translate-want", "14ceda05"),
];

/// 开跑之后撤不动的那几条（阻塞档），按命令名排。
pub const UNCANCELLABLE: &[&str] = &[
    "translate-lang-read",
    "translate-lang-set",
    "translate-set",
    "translate-want",
];
