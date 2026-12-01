//! 每种帧（`hello` 除外）的形状指纹：那种帧结构的 TS 声明连同它引到的每个类型，FNV-1a 32 位，8 位十六进制（[`crate::fingerprint`]）。
//! 🔴 由判据 `frame::tests::the_frames_table_is_what_the_types_say` 从类型现算写出（不一致就重写这份并红）：别手改。

/// `(kind, 形状指纹)`，按 kind 排。
pub const FRAMES: &[(&str, &str)] = &[
    ("cancelled", "8f2cfc88"),
    ("changed", "4f9e1f9f"),
    ("files_batch", "dec0b125"),
    ("line", "50dd306d"),
    ("live_card", "f8a68876"),
    ("live_now", "8ac0ef8a"),
    ("overflow", "67fadc2c"),
    ("probe", "15a6e41e"),
    ("relayed", "2ea22468"),
    ("reply", "e736b463"),
    ("session_added", "daabbfb1"),
    ("session_branch", "f41d597d"),
    ("session_file_gone", "f849e70c"),
    ("session_file_reread", "65a7bff5"),
    ("session_left", "b967bd8b"),
    ("session_primed", "ed3d2717"),
    ("session_runs", "7de4a308"),
    ("session_seats", "d9eaca1a"),
    ("session_status", "57591065"),
    ("session_unread", "7cc02cce"),
    ("sessions_replayed", "039f74b7"),
    ("terminal_follow_end", "a8252e96"),
    ("terminal_screen", "88f35d1d"),
];
