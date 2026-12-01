//! 功能 `screens` 登的 typed 命令的形状指纹（拼成全表的那一步在 `mod.rs`）。
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这份并红）：别手改。

/// `(命令, 形状指纹)`，按命令名排。
pub const SHAPES: &[(&str, &str)] = &[
    ("android-shot", "2d8d64e8"),
    ("android-tap", "93d467d0"),
    ("android-tree", "3eb056f4"),
    ("android-type", "4b0e5f30"),
    ("screen-act", "c2e9b3bf"),
    ("screen-close", "f76e3ca9"),
    ("screen-hands", "7ab64602"),
    ("screen-launch", "d1321518"),
    ("screen-list", "e3701d63"),
    ("screen-look", "dcb7d2c7"),
    ("screen-open", "77ae15d3"),
    ("screen-replay", "fd785c48"),
    ("screen-shot", "a9504585"),
    ("screen-task", "17f963a8"),
    ("screen-task-done", "db4f530c"),
    ("screen-wait", "0596dca1"),
];

/// 开跑之后撤不动的那几条（阻塞档），按命令名排。
pub const UNCANCELLABLE: &[&str] = &[
    "android-shot",
    "android-tap",
    "android-tree",
    "android-type",
    "screen-act",
    "screen-close",
    "screen-hands",
    "screen-launch",
    "screen-list",
    "screen-look",
    "screen-open",
    "screen-replay",
    "screen-shot",
    "screen-task",
    "screen-task-done",
    "screen-wait",
];
