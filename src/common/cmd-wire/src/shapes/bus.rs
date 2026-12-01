//! 功能 `bus` 登的 typed 命令的形状指纹（拼成全表的那一步在 `mod.rs`）。
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这份并红）：别手改。

/// `(命令, 形状指纹)`，按命令名排。
pub const SHAPES: &[(&str, &str)] = &[
    ("bus-commit", "072a4304"),
    ("bus-inbox", "89d60a5a"),
    ("bus-list", "8c27d03e"),
    ("bus-peek", "7cf9e794"),
    ("bus-send", "60d732e0"),
    ("bus-unread", "9069dcf3"),
    ("hooks-diag", "21a42a6a"),
];

/// 开跑之后撤不动的那几条（阻塞档），按命令名排。
pub const UNCANCELLABLE: &[&str] = &[
    "bus-commit",
    "bus-inbox",
    "bus-list",
    "bus-peek",
    "bus-unread",
    "hooks-diag",
];
