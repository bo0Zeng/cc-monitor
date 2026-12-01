//! Claude 回退菜单的认屏：照 v2.1.325 实测的样子合成那几屏（字是合成的；暗 · 反显照实测的排法写成属性段）。
//! 真屏原样（带 SGR）经抓屏那一层解析的那几条在 `tests/backend/control/sessions/launch/rewind_tests.rs`（解析住主包）。

use super::*;
use cmd_wire::sessions::session::{ScreenLine, Span};

/// 不带属性的几行。
fn plain(s: &str) -> Vec<ScreenLine> {
    s.lines()
        .map(|l| ScreenLine {
            text: l.to_string(),
            spans: None,
        })
        .collect()
}

/// 一行，`styled` 里每一段 `(起, 止, 暗, 反显)` 按字算。
fn styled(text: &str, styled: &[(usize, usize, bool, bool)]) -> ScreenLine {
    ScreenLine {
        text: text.to_string(),
        spans: Some(
            styled
                .iter()
                .map(|&(from, to, dim, inverse)| Span {
                    from,
                    to,
                    dim,
                    inverse,
                    ..Span::default()
                })
                .collect(),
        ),
    }
}

const RULE: &str = "────────────────────────────────────────────────";
const STATUS: &str = "  ⏵⏵ auto mode on (shift+tab to cycle)";

/// 输入框：上横线 · 那几行 · 下横线 · 状态行。
fn boxed(inside: Vec<ScreenLine>, status: &str) -> Vec<ScreenLine> {
    let mut v = plain("● ok done\n✻ Worked for 0s");
    v.extend(plain(RULE));
    v.extend(inside);
    v.extend(plain(RULE));
    v.extend(plain(status));
    v
}

fn prompt(typed: &str) -> RewindScreen {
    RewindScreen::Prompt {
        typed: typed.into(),
    }
}

/// 空输入行里那一家画的「下一句建议」：光标那一格反显压在头一个字上，其余暗 ⇒ 空着。
#[test]
fn a_suggestion_drawn_dim_behind_the_cursor_is_not_typed() {
    let line = styled(
        "❯ run the tests",
        &[(2, 3, false, true), (3, 15, true, false)],
    );
    assert_eq!(read(&boxed(vec![line], STATUS)), prompt(""));
}

/// 占位提示（`Try "…"`）同样是暗字：不照字眼认，照属性认 ⇒ 空着。
#[test]
fn a_dim_placeholder_is_not_typed_whatever_it_says() {
    let line = styled(
        "❯ Try \"refactor foo.rs\"",
        &[(2, 3, false, true), (3, 23, true, false)],
    );
    assert_eq!(read(&boxed(vec![line], STATUS)), prompt(""));
}

/// 人打的字是默认样子，光标在末尾是一格反显的空格 ⇒ 照字读回。
#[test]
fn typed_words_on_the_prompt_are_read_back() {
    let line = styled("❯ 半句话 ", &[(5, 6, false, true)]);
    assert_eq!(read(&boxed(vec![line], STATUS)), prompt("半句话"));
}

/// 光标停在字中间（反显的是人的字，后面不是暗字）⇒ 那一格照样算人的字。
#[test]
fn the_cursor_over_a_typed_letter_still_counts_it() {
    let line = styled("❯ abc", &[(3, 4, false, true)]);
    assert_eq!(read(&boxed(vec![line], STATUS)), prompt("abc"));
}

/// 折成两行的输入：两条横线之间每一行的人字都算。
#[test]
fn a_prompt_wrapped_over_two_lines_reads_both() {
    let inside = vec![
        styled("❯ 第一截", &[]),
        styled("  第二截 ", &[(6, 7, false, true)]),
    ];
    let RewindScreen::Prompt { typed } = read(&boxed(inside, STATUS)) else {
        panic!("该认成输入行");
    };
    assert_eq!(typed.replace('\n', ""), "第一截第二截");
}

/// 在出字只认输入框下面的状态行；输入行里、正文里有那几个字不算。
#[test]
fn busy_is_only_the_status_line_under_the_box() {
    let line = styled("❯  ", &[(2, 3, false, true)]);
    assert_eq!(
        read(&boxed(
            vec![line.clone()],
            &format!("{STATUS} · esc to interrupt")
        )),
        busy("")
    );
    assert_eq!(
        read(&boxed(
            vec![styled("❯ 人的草稿 ", &[(6, 7, false, true)])],
            &format!("{STATUS} · esc to interrupt")
        )),
        busy("人的草稿"),
        "在跑时框里人写着的字照读"
    );
    let mut said = plain("❯ press esc to interrupt it\n● ok");
    said.extend(boxed(vec![line], STATUS));
    assert_eq!(read(&said), prompt(""), "正文里那几个字不算在干活");
    assert_eq!(
        read(&boxed(
            vec![styled("❯ esc to interrupt ", &[(20, 21, false, true)])],
            STATUS
        )),
        prompt("esc to interrupt"),
        "人打的那几个字也不算"
    );
}

fn busy(typed: &str) -> RewindScreen {
    RewindScreen::Busy {
        typed: typed.into(),
    }
}

/// 窄窗格：状态行被截，「esc to interrupt」只露出头 ⇒ 照头认在干活；连头都截掉（以「…」收）⇒ 说不准、一个键不按；
/// 输入框上方的转圈行（转圈字 ＋ 以「…」收）⇒ 在干活。
#[test]
fn a_narrow_pane_with_a_cut_status_line_is_busy_or_unsure() {
    let line = styled("❯  ", &[(2, 3, false, true)]);
    assert_eq!(
        read(&boxed(
            vec![line.clone()],
            "  ⏵⏵ auto mode on · esc to inter…"
        )),
        busy("")
    );
    assert_eq!(
        read(&boxed(
            vec![line.clone()],
            "  ⏵⏵ auto mode on (shift+tab to cy…"
        )),
        RewindScreen::Unknown
    );
    let mut spin = plain("● ok done\n✢ Dilly-dallying… ");
    spin.extend(plain(RULE));
    spin.push(line);
    spin.extend(plain(RULE));
    spin.extend(plain("  ⏵⏵ auto mode on"));
    assert_eq!(read(&spin), busy(""));
}

/// 菜单开着（最后一条横线以下有标题）、认不出是哪一页 ⇒ `Menu`（通用层照「退一层」退回）。
#[test]
fn a_menu_page_that_is_neither_list_nor_confirm_is_a_menu() {
    assert_eq!(
        read(&plain(
            "● ok done\n▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔\n   Rewind\n   something new here\n   Enter to continue"
        )),
        RewindScreen::Menu
    );
}

/// 只有后台命令在跑、主 agent 空着 ⇒ 输入行。
#[test]
fn a_background_shell_alone_is_not_busy() {
    let line = styled("❯  ", &[(2, 3, false, true)]);
    assert_eq!(
        read(&boxed(vec![line], &format!("{STATUS} · 1 shell"))),
        prompt("")
    );
}

/// 列表那一屏（输入框没了）：选中标 `❯`，一句之后那一行是它的改动说明（与句同缩进、整行着色），「↑/↓ N more」也着色 ⇒ 都不算一句。
fn list(rows: &[(&str, bool)], above: Option<&str>, below: Option<&str>) -> Vec<ScreenLine> {
    let gray = |t: String| ScreenLine {
        spans: Some(vec![Span {
            from: 0,
            to: t.chars().count(),
            fg: Some("#949494".into()),
            ..Span::default()
        }]),
        text: t,
    };
    let mut v = plain("● ok done\n▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔\n   Rewind\n   Restore the code and/or conversation to the point before…");
    if let Some(a) = above {
        v.push(gray(format!("     {a}")));
    }
    for (text, sel) in rows {
        v.extend(plain(&if *sel {
            format!("   ❯ {text}")
        } else {
            format!("     {text}")
        }));
        if *text != "(current)" {
            v.push(gray("     No code changes".into()));
        }
    }
    if let Some(b) = below {
        v.push(gray(format!("     {b}")));
    }
    v.extend(plain("   Enter to continue · Esc to cancel"));
    v
}

fn rows_of(s: RewindScreen) -> Vec<(String, bool, bool)> {
    let RewindScreen::List { rows } = s else {
        panic!("该认成列表：{s:?}");
    };
    rows.into_iter()
        .map(|r| (r.text, r.selected, r.current))
        .collect()
}

#[test]
fn the_list_has_one_row_per_said_line_and_skips_the_notes() {
    assert_eq!(
        rows_of(read(&list(
            &[("第一句", false), ("第二句", false), ("(current)", true)],
            Some("↑ 2 more"),
            None
        ))),
        [
            ("第一句".into(), false, false),
            ("第二句".into(), false, false),
            ("(current)".into(), true, true)
        ]
    );
}

/// 往上翻过了「此刻」那一行（它滚出了屏）⇒ 仍是列表。
#[test]
fn a_list_scrolled_past_the_current_row_is_still_the_list() {
    assert_eq!(
        rows_of(read(&list(
            &[("第一句", false), ("第二句", true)],
            Some("↑ 2 more"),
            Some("↓ 2 more")
        ))),
        [
            ("第一句".into(), false, false),
            ("第二句".into(), true, false)
        ]
    );
}

/// 露出的句子里带「❯」· 以「1. 」「2. 」起（人的字）⇒ 仍认成列表，选中的照行首那个选中标认。
#[test]
fn said_lines_that_look_like_marks_or_numbers_stay_list_rows() {
    assert_eq!(
        rows_of(read(&list(
            &[("use ❯ prompt", false), ("1. foo", false), ("2. bar", true)],
            Some("↑ 2 more"),
            None
        ))),
        [
            ("use ❯ prompt".into(), false, false),
            ("1. foo".into(), false, false),
            ("2. bar".into(), true, false)
        ]
    );
}

const CONFIRM: &str = "
▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔
   Rewind
   Confirm you want to restore to the point before you sent this message:
   │ 第二句
   │ (27s ago)
   The conversation goes back to before this message.
   The code will be unchanged.
   ❯ 1. Restore conversation
     2. Summarize from here
     3. Summarize up to here
     4. Never mind
";

/// 确认页照结构认（标题 ＋ 连号几项 ＋ 恰一项选中），不认说明那句字。
#[test]
fn the_confirm_page_lists_four_items_with_the_first_selected() {
    let RewindScreen::Confirm { items, quote } = read(&plain(CONFIRM)) else {
        panic!("该认成确认页");
    };
    assert_eq!(
        quote.as_deref(),
        Some("第二句"),
        "引着的那一句，不带「(27s ago)」"
    );
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            RESTORE_CONVERSATION,
            "Summarize from here",
            "Summarize up to here",
            "Never mind"
        ]
    );
    assert!(items[0].selected && items.iter().filter(|i| i.selected).count() == 1);
    assert!(
        FACE.choices.iter().any(|c| c.label == items[0].label),
        "缺省那一项在确认页上认得出"
    );
    assert!(
        matches!(
            read(&plain(
                &CONFIRM.replace("The conversation goes back", "It all goes back")
            )),
            RewindScreen::Confirm { .. }
        ),
        "说明换了字照样认得出"
    );
}

/// 标题换了 · 少了选中标 · 输入框还在下面（正文里的「Rewind」）⇒ 认不出（一个键不按）。
#[test]
fn screens_that_look_different_are_unknown() {
    let l = list(&[("第一句", false), ("(current)", true)], None, None);
    let swap = |v: &[ScreenLine], from: &str, to: &str| -> Vec<ScreenLine> {
        v.iter()
            .map(|x| ScreenLine {
                text: x.text.replace(from, to),
                spans: x.spans.clone(),
            })
            .collect()
    };
    assert_eq!(read(&swap(&l, "Rewind", "Restore")), RewindScreen::Unknown);
    assert_eq!(
        read(&swap(&l, "❯", " ")),
        RewindScreen::Menu,
        "标题在、页认不出 ⇒ 是菜单"
    );
    assert_eq!(read(&plain(&CONFIRM.replace('❯', " "))), RewindScreen::Menu);
    let mut stale = plain("   Rewind\n   ❯ 第一句");
    stale.extend(boxed(vec![styled("❯  ", &[(2, 3, false, true)])], STATUS));
    assert_eq!(
        read(&stale),
        prompt(""),
        "输入框在下面 ⇒ 上面那个「Rewind」是正文"
    );
    assert_eq!(read(&plain("随便一屏\n没有输入行")), RewindScreen::Unknown);
}
