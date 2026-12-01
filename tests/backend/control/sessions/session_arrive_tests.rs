//! `session-arrive`：报到了回 sid；没见到回那一句（起在终端里的带那一屏末几行；托管终端那几句不提 tmux）＋ 那个终端还在才给句柄；坏入参不等。

use super::*;
use cmd_wire::frame::TerminalHost;
use std::sync::Mutex;

/// 替身：报不报到 · 那一屏什么样，都是夹具给的；记下被问过的那几样。
struct Fake {
    arrives: Option<String>,
    screen: fn() -> Screen,
    asked: Mutex<Vec<String>>,
}

impl Host for Fake {
    fn arrival(
        &self,
        by: &ArriveBy,
        since: u64,
        ms: u64,
    ) -> impl Future<Output = Option<String>> + Send {
        self.asked
            .lock()
            .unwrap()
            .push(format!("arrival {by:?} {since} {ms}"));
        std::future::ready(self.arrives.clone())
    }
    fn screen(&self, session: &str, host: TerminalHost) -> impl Future<Output = Screen> + Send {
        let host = host.as_wire();
        self.asked
            .lock()
            .unwrap()
            .push(format!("screen {session} {host}"));
        std::future::ready((self.screen)())
    }
}

fn fake(arrives: Option<&str>, screen: fn() -> Screen) -> Fake {
    Fake {
        arrives: arrives.map(str::to_string),
        screen,
        asked: Mutex::new(Vec::new()),
    }
}

/// 起在 tmux 会话 `session` 里（`None` ⇒ 开窗起的）。
fn ask(by: ArriveBy, session: Option<&str>) -> ArriveAsk {
    ask_in(by, session.map(|s| (s, TerminalHost::Tmux)))
}

fn ask_in(by: ArriveBy, at: Option<(&str, TerminalHost)>) -> ArriveAsk {
    ArriveAsk {
        by,
        since: 7,
        session: at.map(|(s, _)| s.to_string()),
        host: at.map(|(_, h)| h),
    }
}

fn block<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("起运行时")
        .block_on(f)
}

fn there() -> Screen {
    Screen::There {
        terminal: "t-1".into(),
        text: "a\n\nb\nc\nd\ne\nf\ng\nError: no such flag --x\n   \n".into(),
    }
}

fn said_of(e: &ArriveEnd) -> &str {
    match e {
        ArriveEnd::Missed { said, .. } => said,
        ArriveEnd::Arrived { .. } => panic!("应是没见到：{e:?}"),
    }
}

fn title() -> String {
    copy_core::copy_text("beSessionArrive.missed.title", &[])
}

/// 没见到、也没有终端可接的那一份：接不进去的理由就是那一句；答的这台不盖机器那一枚。
fn no_terminal(said: String) -> ArriveEnd {
    ArriveEnd::Missed {
        title: title(),
        said: said.clone(),
        words: None,
        terminal: None,
        can: ArriveCan {
            attach: Allow::No {
                why: cmd_wire::cells::Words(said),
            },
        },
        machine: None,
    }
}

/// ［接上终端］照回包摆：起在的那个终端还在 ⇒ 能（tmux · 托管一样）；不在 · 读不到 ⇒ 不能、理由是那一句。
#[test]
fn missed_can_attach_only_while_the_terminal_is_there() {
    for host in [TerminalHost::Tmux, TerminalHost::Managed] {
        let at = Some(("w-1", host));
        let by = || ArriveBy::Cwd { cwd: "/w".into() };
        let live = block(run(ask_in(by(), at), 1_000, &fake(None, there))).unwrap();
        let ArriveEnd::Missed { can, machine, .. } = &live else {
            panic!("{live:?}")
        };
        assert_eq!(can.attach, Allow::Yes, "{host:?}");
        assert_eq!(machine, &None, "答的这台不盖机器那一枚");
        for screen in [(|| Screen::Gone) as fn() -> Screen, || {
            Screen::Unread("x".into())
        }] {
            let got = block(run(ask_in(by(), at), 1_000, &fake(None, screen))).unwrap();
            let ArriveEnd::Missed { can, said, .. } = &got else {
                panic!("{got:?}")
            };
            assert_eq!(
                can.attach,
                Allow::No {
                    why: cmd_wire::cells::Words(said.clone())
                },
                "{host:?}"
            );
        }
    }
}

#[test]
fn arrived_answers_the_sid_and_does_not_read_the_screen() {
    let h = fake(Some("s-new"), there);
    let got = block(run(
        ask(ArriveBy::Cwd { cwd: "/w".into() }, Some("w-1")),
        45_000,
        &h,
    ))
    .unwrap();
    assert_eq!(
        got,
        ArriveEnd::Arrived {
            sid: "s-new".into()
        }
    );
    let asked = h.asked.lock().unwrap().clone();
    assert_eq!(
        asked,
        vec![r#"arrival Cwd { cwd: "/w" } 7 45000"#.to_string()]
    );
}

#[test]
fn missed_in_tmux_says_the_last_words_and_hands_the_terminal() {
    let h = fake(None, there);
    let got = block(run(
        ask(
            ArriveBy::Sid {
                sid: "0b1c2d3e-0000-4000-8000-000000000001".parse().unwrap(),
            },
            Some("w-1"),
        ),
        45_000,
        &h,
    ))
    .unwrap();
    let ArriveEnd::Missed { terminal, .. } = &got else {
        panic!("{got:?}")
    };
    assert_eq!(terminal.as_deref(), Some("t-1"));
    // 三格各自成立、互不包含：标题 · 那个终端怎样的那一句（一行）· 画面末几行。
    let ArriveEnd::Missed {
        title: t,
        said,
        words,
        ..
    } = &got
    else {
        unreachable!()
    };
    assert_eq!(*t, title());
    assert_eq!(
        *said,
        copy_core::copy_text(
            "beSessionArrive.missed.words",
            &[("dur", &copy_core::short_duration(45_000)), ("name", "w-1")]
        )
    );
    assert!(!said.contains('\n') && !said.contains(t.as_str()), "{said}");
    assert_eq!(
        words.as_deref(),
        Some("c\nd\ne\nf\ng\nError: no such flag --x"),
        "末 6 行非空行"
    );
    let w = words.as_deref().unwrap_or_default();
    assert!(!w.contains(said.as_str()) && !w.contains(t.as_str()), "{w}");
    assert!(h
        .asked
        .lock()
        .unwrap()
        .iter()
        .any(|a| a == "screen w-1 tmux"));
}

#[test]
fn missed_says_which_way_the_screen_was_not_there() {
    let gone = block(run(
        ask(ArriveBy::Cwd { cwd: "/w".into() }, Some("w-1")),
        1_000,
        &fake(None, || Screen::Gone),
    ))
    .unwrap();
    assert_eq!(
        gone,
        no_terminal(copy_core::copy_text(
            "beSessionArrive.missed.gone",
            &[("dur", &copy_core::short_duration(1_000)), ("name", "w-1")]
        ))
    );
    let empty = block(run(
        ask(ArriveBy::Cwd { cwd: "/w".into() }, Some("w-1")),
        1_000,
        &fake(None, || Screen::There {
            terminal: "t".into(),
            text: " \n\n".into(),
        }),
    ))
    .unwrap();
    assert_eq!(
        said_of(&empty),
        copy_core::copy_text(
            "beSessionArrive.missed.emptyScreen",
            &[("dur", &copy_core::short_duration(1_000)), ("name", "w-1")]
        )
    );
    assert!(matches!(empty, ArriveEnd::Missed { words: None, .. }));
    let unread = block(run(
        ask(ArriveBy::Cwd { cwd: "/w".into() }, Some("w-1")),
        1_000,
        &fake(None, || Screen::Unread("tmux 坏了".into())),
    ))
    .unwrap();
    assert!(said_of(&unread).contains("tmux 坏了"));
}

/// 托管终端没报到：每一种样子都照托管终端说，一句都不提 tmux（11-04 Win11 上托管终端说成了「tmux 会话已不在」）。
#[test]
fn missed_in_a_managed_terminal_never_says_tmux() {
    let at = Some(("h-7", TerminalHost::Managed));
    let by = || ArriveBy::Cwd { cwd: "/w".into() };
    let dur = copy_core::short_duration(1_000);
    let gone = block(run(ask_in(by(), at), 1_000, &fake(None, || Screen::Gone))).unwrap();
    let unread = block(run(
        ask_in(by(), at),
        1_000,
        &fake(None, || Screen::Unread("读不动".into())),
    ))
    .unwrap();
    let empty = block(run(
        ask_in(by(), at),
        1_000,
        &fake(None, || Screen::There {
            terminal: "h-7".into(),
            text: " \n".into(),
        }),
    ))
    .unwrap();
    let words = block(run(ask_in(by(), at), 1_000, &fake(None, there))).unwrap();
    let last = last_words(&match there() {
        Screen::There { text, .. } => text,
        _ => unreachable!(),
    });
    for (got, key, extra, screen) in [
        (&gone, "beSessionArrive.managedMissed.gone", None, None),
        (
            &unread,
            "beSessionArrive.managedMissed.noScreen",
            Some(("why", "读不动")),
            None,
        ),
        (
            &empty,
            "beSessionArrive.managedMissed.emptyScreen",
            None,
            None,
        ),
        (
            &words,
            "beSessionArrive.managedMissed.words",
            None,
            Some(last.as_str()),
        ),
    ] {
        let said = said_of(got);
        assert!(!said.contains("tmux"), "{key}：{said}");
        let mut args = vec![("dur", dur.as_str()), ("name", "h-7")];
        args.extend(extra);
        assert_eq!(said, copy_core::copy_text(key, &args), "{key}");
        let ArriveEnd::Missed { words: w, .. } = got else {
            unreachable!()
        };
        assert_eq!(w.as_deref(), screen, "{key}");
    }
}

#[test]
fn missed_in_a_window_points_at_the_window_and_reads_nothing() {
    let h = fake(None, there);
    let got = block(run(
        ask(ArriveBy::Cwd { cwd: "/w".into() }, None),
        2_000,
        &h,
    ))
    .unwrap();
    assert_eq!(
        got,
        no_terminal(copy_core::copy_text(
            "beSessionArrive.missed.inWindow",
            &[("dur", &copy_core::short_duration(2_000))]
        ))
    );
    assert!(!h
        .asked
        .lock()
        .unwrap()
        .iter()
        .any(|a| a.starts_with("screen")));
}

#[test]
fn a_bad_ask_is_refused_before_waiting() {
    let h = fake(Some("x"), there);
    // sid 形状不对：解入参那一下就解不开（`cmd_wire::Sid`），到不了等。
    assert!(serde_json::from_value::<ArriveBy>(
        serde_json::json!({"kind": "sid", "sid": "not a sid"})
    )
    .is_err());
    assert!(block(run(
        ask(ArriveBy::Cwd { cwd: String::new() }, None),
        1_000,
        &h
    ))
    .is_err());
    // 终端名与宿主成对：只给一样 ⇒ 不等、不猜是哪种。
    for (session, host) in [
        (Some("w-1".to_string()), None),
        (None, Some(TerminalHost::Tmux)),
    ] {
        let lone = ArriveAsk {
            session,
            host,
            ..ask(ArriveBy::Cwd { cwd: "/w".into() }, None)
        };
        assert!(block(run(lone, 1_000, &h)).is_err());
    }
    assert!(
        block(run(
            ask(ArriveBy::Cwd { cwd: "/w".into() }, None),
            MAX_WAIT_MS + 1,
            &h
        ))
        .is_ok(),
        "期限过长只封顶，不拒"
    );
    assert!(h
        .asked
        .lock()
        .unwrap()
        .iter()
        .all(|a| !a.contains("not a sid")));
    assert!(
        h.asked
            .lock()
            .unwrap()
            .iter()
            .any(|a| a.ends_with(&MAX_WAIT_MS.to_string())),
        "封到上界"
    );
}

#[test]
fn last_words_keeps_the_last_six_non_blank_lines() {
    assert_eq!(
        last_words("1\n2\n\n3\n4\n5\n6\n7  \n \n"),
        "2\n3\n4\n5\n6\n7"
    );
    assert_eq!(last_words(" \n"), "");
}
