//! 功能 `assets` 登的 typed 命令的形状指纹（拼成全表的那一步在 `mod.rs`）。
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这份并红）：别手改。

/// `(命令, 形状指纹)`，按命令名排。
pub const SHAPES: &[(&str, &str)] = &[
    ("assets-catalog", "bda885e8"),
    ("assets-catalog-merge", "226909e7"),
    ("assets-sync", "6f061fd9"),
    ("ext-hub-apply", "ed7d7f44"),
    ("ext-hub-preview", "b88bff7d"),
    ("ext-list", "0881fa65"),
    ("ext-list-here", "51e3080b"),
    ("ext-note-set", "4ef640d2"),
    ("ext-uninstall-apply", "9c65d15a"),
    ("ext-uninstall-preview", "424f0d16"),
    ("mcp-project-forget", "4bebb8bb"),
    ("mcp-project-revert", "c144fe1f"),
    ("mcp-read", "0b5734da"),
    ("mcp-sync-apply", "7640cbd8"),
    ("mcp-sync-preview", "61dd001d"),
    ("mcp-sync-source", "698b9677"),
    ("plugin-install", "9c3562a7"),
    ("skill-install-apply", "9d552ceb"),
    ("skill-install-plan", "02cbeda6"),
    ("skill-read", "f1377e14"),
];

/// 开跑之后撤不动的那几条（阻塞档），按命令名排。
pub const UNCANCELLABLE: &[&str] = &[
    "assets-catalog",
    "assets-catalog-merge",
    "ext-list-here",
    "ext-note-set",
    "ext-uninstall-apply",
    "ext-uninstall-preview",
    "mcp-project-forget",
    "mcp-project-revert",
    "mcp-read",
    "mcp-sync-apply",
    "mcp-sync-preview",
    "mcp-sync-source",
    "plugin-install",
    "skill-install-apply",
    "skill-install-plan",
    "skill-read",
];
