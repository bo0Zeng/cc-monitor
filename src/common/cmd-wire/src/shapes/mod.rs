//! 每条 typed 命令的形状指纹：入参 · 回包的 TS 声明（连同它们引到的每个类型）＋ 错误码，合起来的 FNV-1a 32 位，8 位十六进制。
//! 一个功能一份（`<功能>.rs`），这里照登记处的先后在编译期拼成两张平表。
//! 🔴 由后端判据 `the_shapes_table_is_what_the_types_say`（`tests/backend/wire/typed_tests.rs`）从类型现算写出（不一致就重写这几份并红）：别手改。

mod accounts;
mod assets;
mod bus;
mod files;
mod machines;
mod plan;
mod screens;
mod sessions;
mod translate;

const SHAPE_PARTS: &[&[(&str, &str)]] = &[
    sessions::SHAPES,
    accounts::SHAPES,
    files::SHAPES,
    machines::SHAPES,
    bus::SHAPES,
    screens::SHAPES,
    plan::SHAPES,
    assets::SHAPES,
    translate::SHAPES,
];

const STUCK_PARTS: &[&[&str]] = &[
    sessions::UNCANCELLABLE,
    accounts::UNCANCELLABLE,
    files::UNCANCELLABLE,
    machines::UNCANCELLABLE,
    bus::UNCANCELLABLE,
    screens::UNCANCELLABLE,
    plan::UNCANCELLABLE,
    assets::UNCANCELLABLE,
    translate::UNCANCELLABLE,
];

/// `(命令, 形状指纹)`：按功能（登记处的先后）、功能里按命令名排。指纹里算进了撤不撤得动（见 [`UNCANCELLABLE`]）。
pub const SHAPES: &[(&str, &str)] = &join_pairs::<{ count(SHAPE_PARTS) }>(SHAPE_PARTS);

/// typed 命令里开跑之后撤不动的那几条（阻塞档），排法同 [`SHAPES`]。客户端撤单时读本侧这一份：指纹对得上才会发，对上了两边必然一致。
pub const UNCANCELLABLE: &[&str] = &join_names::<{ count(STUCK_PARTS) }>(STUCK_PARTS);

/// 这条命令在本份编进来的形状指纹；不是 typed 命令 ⇒ `None`。
pub fn shape_of(cmd: &str) -> Option<&'static str> {
    SHAPES.iter().find(|(c, _)| *c == cmd).map(|(_, h)| *h)
}

const fn count<T>(parts: &[&[T]]) -> usize {
    let (mut n, mut i) = (0, 0);
    while i < parts.len() {
        n += parts[i].len();
        i += 1;
    }
    n
}

const fn join_pairs<const N: usize>(
    parts: &[&[(&'static str, &'static str)]],
) -> [(&'static str, &'static str); N] {
    let mut out = [("", ""); N];
    let (mut i, mut k) = (0, 0);
    while i < parts.len() {
        let mut j = 0;
        while j < parts[i].len() {
            out[k] = parts[i][j];
            k += 1;
            j += 1;
        }
        i += 1;
    }
    out
}

const fn join_names<const N: usize>(parts: &[&[&'static str]]) -> [&'static str; N] {
    let mut out = [""; N];
    let (mut i, mut k) = (0, 0);
    while i < parts.len() {
        let mut j = 0;
        while j < parts[i].len() {
            out[k] = parts[i][j];
            k += 1;
            j += 1;
        }
        i += 1;
    }
    out
}
