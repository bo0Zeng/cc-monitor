//! 一条会话住在哪（[`housed`] · [`Housing`]）：照这台的名单（tmux · 托管）认；名单里不挂它 · 列不出 ⇒ 不知道。

use super::*;
use crate::wire::{SessionContainer, TerminalHost};

fn row(host: TerminalHost, id: &str, pane: Option<&str>, sid: &str) -> TermRow {
    TermRow {
        host,
        id: id.into(),
        pane: pane.map(Into::into),
        shared: false,
        name: format!("n-{id}"),
        windows: 1,
        activity: 0,
        sid: sid.into(),
        agent: "claude".into(),
        client: String::new(),
        program: "claude".into(),
        cwd: "/".into(),
        title: String::new(),
        input: Input::Shared,
    }
}

#[test]
fn a_session_lives_where_the_lists_carry_it() {
    let rows = vec![
        row(TerminalHost::Tmux, "$3", Some("%7"), "s-tmux"),
        row(TerminalHost::Tmux, "$4", None, ""),
        row(TerminalHost::Managed, "h1", None, "s-managed"),
    ];
    assert_eq!(
        housed(&rows, "s-tmux"),
        Some(SessionContainer::Tmux {
            terminal: Some(rows[0].handle())
        })
    );
    assert_eq!(
        housed(&rows, "s-managed"),
        Some(SessionContainer::Managed {
            terminal: Some("h1".into())
        })
    );
    assert_eq!(
        housed(&rows, "s-elsewhere"),
        None,
        "不挂在哪一行上 ⇒ 不知道"
    );
    assert_eq!(housed(&rows, ""), None, "空 sid 不认那几行没挂 sid 的");
}

/// 每趟至多列一次；一条都没问 ⇒ 一次都不列；列不出（没有行）⇒ 不知道。
#[test]
fn the_lists_are_read_at_most_once_and_only_when_asked() {
    let calls = std::cell::Cell::new(0u32);
    let list = || {
        calls.set(calls.get() + 1);
        vec![row(TerminalHost::Managed, "h1", None, "s1")]
    };
    let h = Housing::with(&list);
    assert_eq!(calls.get(), 0, "没问 ⇒ 不列");
    for life in [
        crate::wire::WireLife::Reconnectable,
        crate::wire::WireLife::Ended { by: None },
        crate::wire::WireLife::Gone,
        crate::wire::WireLife::Unclear,
    ] {
        assert_eq!(h.live("s1", &life), None, "{life:?}");
    }
    assert_eq!(calls.get(), 0, "一条活会话都没有 ⇒ 不列");
    assert_eq!(
        h.live("s1", &crate::wire::WireLife::Live { activity: None }),
        Some(SessionContainer::Managed {
            terminal: Some("h1".into())
        })
    );
    drop(h);
    calls.set(0);
    let h = Housing::with(&list);
    assert!(h.of("s1").is_some());
    assert_eq!(h.of("s2"), None);
    assert!(h.of("s1").is_some());
    assert_eq!(calls.get(), 1, "一趟只列一次");

    let none = Vec::new;
    let h = Housing::with(&none);
    assert_eq!(h.of("s1"), None, "列不出 ⇒ 不知道");
}

/// 一台卡住的 tmux：私有 socket 绑着、在听，从不应答（tmux 客户端连上之后等满单发期限）。
#[cfg(unix)]
fn stuck_tmux(tag: &str) -> (std::path::PathBuf, std::os::unix::net::UnixListener) {
    let dir = std::env::temp_dir().join(format!("ccm-arms-stuck-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建目录");
    let sock = dir.join("s");
    let l = std::os::unix::net::UnixListener::bind(&sock).expect("绑 socket");
    (sock, l)
}

/// ★ 两臂各交各的：tmux 卡住 ⇒ tmux 那一臂是错（过了期限），托管那几行照列；三样看法各照自己的说法。
#[cfg(unix)]
#[test]
fn a_stuck_tmux_arm_costs_only_its_own_rows() {
    let (sock, _l) = stuck_tmux("arms");
    let s = sock.to_string_lossy().into_owned();
    let on = || tmux::On { socket: Some(&s) };
    let hosted = || {
        (
            vec![row(TerminalHost::Managed, "h1", None, "s-managed")],
            vec![("h1".to_string(), 10, 20)],
        )
    };
    let timed_out = Some(crate::platform::child::TIMED_OUT.to_string());

    let a = arms(on(), &hosted);
    assert_eq!(
        a.tmux.as_ref().map(|_| ()).map_err(|f| f.code.clone()),
        Err(timed_out.clone()),
        "tmux 那一臂交它自己的错"
    );
    assert_eq!(a.managed.0.len(), 1, "托管那一臂照列");

    let rows = arms(on(), &hosted).rows();
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        vec!["h1"],
        "rows：只剩托管那几行"
    );
    assert_eq!(
        Housing::with(&|| arms(on(), &hosted).rows()).of("s-managed"),
        Some(SessionContainer::Managed {
            terminal: Some("h1".into())
        }),
        "住哪：托管那一条照认"
    );

    let (rows, clients, complete) = arms(on(), &hosted).listed();
    assert_eq!(rows.len(), 1, "listed：托管那一行在");
    assert_eq!(
        clients,
        vec![("h1".to_string(), 10, 20)],
        "listed：托管的客户端在"
    );
    assert!(!complete, "listed：少了 tmux 那一臂 ⇒ 不算报全");

    assert_eq!(
        arms(on(), &hosted).whole().map(|_| ()).map_err(|f| f.code),
        Err(timed_out),
        "whole：整份错、码同那一臂"
    );
    if let Some(d) = sock.parent() {
        let _ = std::fs::remove_dir_all(d);
    }
}
