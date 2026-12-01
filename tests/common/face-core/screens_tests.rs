//! `face_core::screens`：`--screen-attach` 往 stderr 写的那一行与读它的那一处是同一份。

use super::{attach_argv, failed_line, refusal, FAILED_PREFIX};
use copy_core::said::Said;

#[test]
fn what_the_far_side_writes_reads_back_as_the_same_code_said_and_raw() {
    let s = Said::new("held_elsewhere", "屏 s1 已有人接手").and_raw(Some("lock\theld\nby 42"));
    let line = failed_line(&s);
    assert!(line.starts_with(FAILED_PREFIX), "{line}");
    assert!(!line.contains('\n'), "写的那一行里不许带换行：{line:?}");
    let stderr = format!("别的几行\n{line}\n");
    let r = refusal("devbox", "s1", stderr.as_bytes());
    assert_eq!(r.code.as_deref(), Some("held_elsewhere"));
    assert_eq!(r.said, "屏 s1 已有人接手");
    assert_eq!(r.raw.as_deref(), Some("lock held by 42"));
}

#[test]
fn an_uncoded_line_keeps_no_code() {
    let line = failed_line(&Said::from("屏 s1 的连接已结束".to_string()));
    let r = refusal("devbox", "s1", line.as_bytes());
    assert_eq!(r.code, None);
    assert_eq!(r.said, "屏 s1 的连接已结束");
}

#[test]
fn an_unreadable_tail_says_the_link_ended_and_keeps_the_far_words_as_detail() {
    let r = refusal("devbox", "s1", b"bash: ccm: command not found\n");
    assert_eq!(
        r.said,
        copy_core::copy_text("beScreens.attach.ended", &[("id", "s1")])
    );
    let detail = r.copy_detail().unwrap_or_default();
    assert!(
        detail.contains("devbox") && detail.contains("command not found"),
        "{detail}"
    );
}

#[test]
fn an_empty_tail_still_says_the_link_ended() {
    let r = refusal("devbox", "s1", b"");
    assert_eq!(
        r.said,
        copy_core::copy_text("beScreens.attach.ended", &[("id", "s1")])
    );
}

#[test]
fn the_attach_argv_carries_hold_only_when_asked() {
    assert_eq!(attach_argv("s1", false), vec!["--screen-attach", "s1"]);
    assert_eq!(
        attach_argv("s1", true),
        vec!["--screen-attach", "s1", "--hold"]
    );
}

#[test]
fn a_coded_line_without_raw_words_still_reads_back() {
    // 原话空着 ⇒ 那一行以制表结尾；读的那一头剥掉末尾空白之后也认得。
    let line = failed_line(&Said::new("no_screen", "屏 s1 不存在"));
    let r = refusal("devbox", "s1", format!("{line}\n").as_bytes());
    assert_eq!(r.code.as_deref(), Some("no_screen"));
    assert_eq!(r.said, "屏 s1 不存在");
}
