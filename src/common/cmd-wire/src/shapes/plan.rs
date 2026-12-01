//! 功能 `plan` 登的 typed 命令的形状指纹（拼成全表的那一步在 `mod.rs`）。
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这份并红）：别手改。

/// `(命令, 形状指纹)`，按命令名排。
pub const SHAPES: &[(&str, &str)] = &[
    ("plan-ack", "340e521d"),
    ("plan-ask", "bdbe7640"),
    ("plan-cell-view", "9facdcc9"),
    ("plan-command", "91677bc9"),
    ("plan-files", "2a3f8f05"),
    ("plan-list", "08f3c63e"),
    ("plan-new", "f7820c0f"),
    ("plan-pb-check", "8bfadffd"),
    ("plan-read", "4d7facf2"),
    ("plan-refs", "7c9e2877"),
    ("plan-return", "f71afc46"),
    ("plan-unack", "501ae7c8"),
];

/// 开跑之后撤不动的那几条（阻塞档），按命令名排。
pub const UNCANCELLABLE: &[&str] = &[
    "plan-ack",
    "plan-ask",
    "plan-cell-view",
    "plan-command",
    "plan-files",
    "plan-list",
    "plan-new",
    "plan-pb-check",
    "plan-read",
    "plan-refs",
    "plan-return",
    "plan-unack",
];
