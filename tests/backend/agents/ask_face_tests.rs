//! 答题口那几个注册表上的读法：插件环境变量清单（`plugin_envs_among`）。
//! 一律拿替身家（`fake::ASK` · `fake::ASK_PLUGIN`）拼注册表喂，期望逐字手写。

use super::*;
use crate::agents::fake;

/// 报 `env` 那个插件变量的一家替身。
fn row_with_plugin(kind: &'static str, env: &'static str) -> Adapter {
    Adapter {
        kind,
        asks: Some(AskFace {
            plugin: Some(PluginFace {
                env,
                ..fake::ASK_PLUGIN
            }),
            ..fake::ASK
        }),
        ..fake::bare_row(fake::home)
    }
}

/// ★ 两家各报同一个变量、中间隔着别的一家 ⇒ 清单里只剩一个；按注册表顺序、留第一次出现的位置。
/// 没有插件那一路的家不进清单。
#[test]
fn the_same_plugin_var_from_two_families_apart_is_listed_once_in_registry_order() {
    let reg = [
        row_with_plugin("fake-a", "FAKE_SHARED_PLUGINS"),
        row_with_plugin("fake-b", "FAKE_B_PLUGINS"),
        fake::bare_row(fake::home),
        row_with_plugin("fake-c", "FAKE_SHARED_PLUGINS"),
    ];
    assert_eq!(
        plugin_envs_among(&reg),
        vec!["FAKE_SHARED_PLUGINS", "FAKE_B_PLUGINS"]
    );
}

/// 替身家的选项字面：光标 `>`、底行 `Enter to pick`。
const OPTS: OptionList = OptionList {
    cursor: '>',
    foot: "Enter to pick",
};

fn screen(s: &str) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}

fn items(v: &[(Option<u32>, &str)]) -> Vec<(Option<u32>, String)> {
    v.iter().map(|(n, t)| (*n, t.to_string())).collect()
}

/// ★ 带编号：交回头一项那一行 · 每一项（编号, 字）· 光标在第几项；更靠右的续行（开头恰好是「N. 」也算）并进上一项、不打断编号。
#[test]
fn numbered_options_are_read_and_a_wrapped_line_starting_with_a_number_stays_in_its_option() {
    let s = screen(
        "Run it?\n > 1. Go\n   2. Go and remember\n      3. of them\n   3. Stop and say\n      why\n\n Enter to pick · Esc",
    );
    assert_eq!(
        OPTS.find(&s),
        Some(Listed {
            first: 1,
            items: items(&[
                (Some(1), "Go"),
                (Some(2), "Go and remember 3. of them"),
                (Some(3), "Stop and say why"),
            ]),
            cursor: 0,
        })
    );
}

/// ★ 光标不在头一项：选项那一列照光标那一行定，头一项往光标上面找；光标落在第 2 项。
#[test]
fn numbered_options_are_read_with_the_cursor_on_a_later_option() {
    let s = screen("   1. Go\n > 2. Go and remember\n   3. Stop now\n Enter to pick");
    let got = OPTS.find(&s).expect("认得出");
    assert_eq!((got.first, got.cursor), (0, 1));
    assert_eq!(got.items.len(), 3);
    let wrapped = screen("   1. Go\n   2. Go and\n      remember\n > 3. Stop now\n Enter to pick");
    assert_eq!(
        OPTS.find(&wrapped).map(|l| l.cursor),
        Some(2),
        "第 2 项折了行，光标在第 3 项"
    );
}

/// ★ 不带编号：底行上面（隔一行空行）那一段连着的几行就是那几项，交回每一项的字与光标；屏上两行以底行起头 ⇒ 照最后那一行读。
#[test]
fn plain_options_are_read_with_their_cursor() {
    let s = screen("Proceed?\n\n > No\n   Yes\n\n Enter to pick");
    assert_eq!(
        OPTS.find(&s),
        Some(Listed {
            first: 2,
            items: items(&[(None, "No"), (None, "Yes")]),
            cursor: 0,
        })
    );
    let down = screen("Proceed?\n\n   No\n > Yes\n\n Enter to pick");
    assert_eq!(OPTS.find(&down).map(|l| l.cursor), Some(1));
    let twice = screen(" Enter to pick old\n\n > No\n   Yes\n Enter to pick");
    assert_eq!(OPTS.find(&twice).map(|l| l.first), Some(2));
}

/// ★ 认不出的那几种：没有底行 · 没有光标行 · 两个光标 · 带编号却找不到「1. 」· 编号断了 · 不带编号时有一行不在那一列起头。
#[test]
fn options_off_by_one_detail_are_not_read() {
    assert!(
        OPTS.find(&screen(" > 1. Go\n   2. Stop now\n Enter to pick"))
            .is_some(),
        "对照：认得出"
    );
    for (s, why) in [
        (" > 1. Go\n   2. Stop now", "没有底行"),
        ("   1. Go\n   2. Stop now\n Enter to pick", "没有光标行"),
        (" > No\n > Yes\n Enter to pick", "两个光标"),
        (" > 2. Go\n   3. Stop now\n Enter to pick", "找不到 1."),
        (" > 1. Go\n   3. Stop now\n Enter to pick", "编号断了"),
        (
            " > No\n     Yes\n Enter to pick",
            "不带编号、有一行不在那一列",
        ),
    ] {
        assert_eq!(OPTS.find(&screen(s)), None, "{why}");
    }
}

/// ★ 两家走同一处认法：两家答题口的生产代码里没有自己的编号解析（编号后面那个点的字面一个都不出现），
/// 都交 `OptionList` 的字面、经核心的 `find` 读。
#[test]
fn both_families_read_options_only_through_the_core() {
    for (name, src) in [
        (
            "claudecode/asks.rs",
            include_str!("../../../src/backend/agents/claudecode/asks.rs"),
        ),
        (
            "codex/asks.rs",
            include_str!("../../../src/backend/agents/codex/asks.rs"),
        ),
    ] {
        for dot in [r#"". ""#, r#"".""#, "'.'"] {
            assert!(!src.contains(dot), "{name} 自己解析了编号选项（{dot}）");
        }
        assert!(src.contains("OptionList {"), "{name} 没交选项的字面");
        assert!(src.contains("OPTIONS.find("), "{name} 没经核心读选项");
    }
}

// ── 走法（`ChoiceBox::step`）：照选项框算下一键，跟哪一家无关 ──────────────────

const KEYS: BoxKeys = BoxKeys {
    confirm: Keystroke::Key("enter"),
    cancel: Keystroke::Key("esc"),
    up: Keystroke::Key("up"),
    down: Keystroke::Key("down"),
};

fn plain(meanings: &[Meaning], cursor: Option<usize>) -> ChoiceBox {
    ChoiceBox {
        options: meanings
            .iter()
            .map(|&meaning| BoxOption {
                meaning,
                number: None,
                shortcut: None,
            })
            .collect(),
        cursor,
    }
}

/// ★ 允许那一项带快捷键 ⇒ 按快捷键；带编号 ⇒ 按数字；都不带 ⇒ 照光标：在它上面 ⇒ 下、在它下面 ⇒ 上、正在它上 ⇒ 确认；
/// 拒绝一律取消键；没有允许那一项 · 要挪而没有光标 ⇒ 不给。
#[test]
fn the_next_key_is_worked_out_from_the_box_alone() {
    use Meaning::{Allow, Deny, Other};
    let gone = |key| {
        Some(Step {
            key,
            expect: Expect::Gone,
        })
    };
    let mut keyed = plain(&[Allow, Deny], Some(1));
    keyed.options[0].shortcut = Some(Keystroke::Char("y"));
    keyed.options[0].number = Some(1);
    assert_eq!(
        keyed.step(&KEYS, Allow),
        gone(Keystroke::Char("y")),
        "快捷键先于编号"
    );
    let mut numbered = plain(&[Other, Allow, Deny], Some(0));
    numbered.options[1].number = Some(2);
    assert_eq!(numbered.step(&KEYS, Allow), gone(Keystroke::Char("2")));
    assert_eq!(numbered.step(&KEYS, Other), None, "要选 Other ⇒ 不给");
    numbered.options[1].number = Some(10);
    assert_eq!(numbered.step(&KEYS, Allow), None, "编号大于 9 ⇒ 不给");
    assert_eq!(
        plain(&[Deny, Allow], Some(0)).step(&KEYS, Allow),
        Some(Step {
            key: KEYS.down,
            expect: Expect::Cursor(1)
        })
    );
    assert_eq!(
        plain(&[Allow, Deny], Some(1)).step(&KEYS, Allow),
        Some(Step {
            key: KEYS.up,
            expect: Expect::Cursor(0)
        })
    );
    assert_eq!(
        plain(&[Deny, Allow], Some(1)).step(&KEYS, Allow),
        gone(KEYS.confirm)
    );
    assert_eq!(
        plain(&[Deny, Allow], Some(1)).step(&KEYS, Deny),
        gone(KEYS.cancel)
    );
    assert_eq!(
        plain(&[Deny, Other], Some(0)).step(&KEYS, Allow),
        None,
        "没有允许那一项"
    );
    assert_eq!(
        plain(&[Deny, Allow], None).step(&KEYS, Allow),
        None,
        "没光标"
    );
}

/// ★ 光标往某一项挪一格（去程 · 回程共用这一处）：在它上面 ⇒ 下、光标该到下一项；在它下面 ⇒ 上；正在它上 · 没光标 ⇒ 不给。
#[test]
fn a_cursor_move_toward_an_option_is_worked_out_from_the_box_alone() {
    use Meaning::{Allow, Deny, Other};
    let three = |c| plain(&[Deny, Other, Allow], c);
    assert_eq!(
        three(Some(0)).toward(&KEYS, 2),
        Some(Step {
            key: KEYS.down,
            expect: Expect::Cursor(1)
        })
    );
    assert_eq!(
        three(Some(2)).toward(&KEYS, 0),
        Some(Step {
            key: KEYS.up,
            expect: Expect::Cursor(1)
        })
    );
    assert_eq!(three(Some(1)).toward(&KEYS, 1), None, "正在它上");
    assert_eq!(three(None).toward(&KEYS, 0), None, "没光标");
}
