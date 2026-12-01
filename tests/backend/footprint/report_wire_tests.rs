//! 足迹那条大命令（`data-report`）是界面 / 别的台读的线上形：换形之前用旧代码跑出回包字节、钉住；
//! 换形之后逐字节比（经 `serde_json::Value` 那一跳，同帧面：键按字典序）。临时目录换成 `<D>`。
//! 没有重写开关：对不上就是线上形变了。
//!
//! - 钉住的字节都住 `tests/__fixtures__/footprint-wire.pin.txt`（一份一行：`名字<TAB>帧面那一份`；整份太长，不写进源码）。
//! - `data-report`：成品那一层（[`super::data::shape`]）· 「待办」各件（[`super::chores::chores`]，各分支都走一遍）·
//!   自己家里那几样（[`super::data::own_rows`]）分开钉（整份那一问要问这台的 tmux 与登录 shell，判据不碰）。

use super::chores::{chores, Clash, DeadLines, Facts, Hooks, McpLogin, Relay, SelfPaste, StaleCcm};
use super::registry::EnvTier;
use super::rows::{ConfigSurfaceReport, SurfaceRow, SurfaceState};
use serde_json::json;

/// 帧面那一跳的写法（键按字典序）。
fn wire(v: &impl serde::Serialize) -> String {
    serde_json::to_string(&serde_json::to_value(v).unwrap()).unwrap()
}

/// 钉住的那一份：`tests/__fixtures__/footprint-wire.pin.txt` 里 `名字<TAB>字节` 那一行（一份一行）。
fn pinned(name: &str) -> String {
    let path = guard_core::addr::repo_root().join("tests/__fixtures__/footprint-wire.pin.txt");
    let all = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不到 {path:?}：{e}"));
    all.lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix('\t'))
        .unwrap_or_else(|| panic!("{path:?} 里没有 `{name}` 那一行"))
        .to_string()
}

fn check(name: &str, got: String) {
    assert_eq!(got, pinned(name), "`{name}` 的线上形变了");
}

fn row(
    tool_id: &'static str,
    tier: EnvTier,
    path: &'static str,
    state: SurfaceState,
) -> SurfaceRow {
    SurfaceRow {
        tool_id,
        tool_name: format!("{tool_id}-name"),
        tier,
        path_declared: std::borrow::Cow::Borrowed(path),
        state,
    }
}

fn report() -> ConfigSurfaceReport {
    let present = || SurfaceState::Present;
    ConfigSurfaceReport {
        rows: vec![
            row("ccm", EnvTier::AppInstalls, "~/.local/bin/ccm", present()),
            row(
                "ccm-skill",
                EnvTier::AppInstalls,
                "~/.claude/skills/cc-bus",
                present(),
            ),
            row("other", EnvTier::AppInstalls, "~/.other", present()),
            row("own", EnvTier::AppInstalls, "~/.cc-monitor/x", present()),
            row(
                "claude-cli",
                EnvTier::UserInstallsWePrompt,
                "claude",
                SurfaceState::Absent,
            ),
            row(
                "login-shell",
                EnvTier::UserInstallsWePrompt,
                "bash",
                SurfaceState::Absent,
            ),
            row(
                "tmux",
                EnvTier::UserInstallsWePrompt,
                "tmux",
                SurfaceState::Absent,
            ),
            row(
                "odd",
                EnvTier::UserInstallsWePrompt,
                "odd",
                SurfaceState::Undetermined,
            ),
        ],
        home: "/h".into(),
    }
}

fn base() -> Facts {
    Facts {
        windows: false,
        needs_install: vec![],
        stale_ccm: None,
        self_paste: None,
        clashes: vec![],
        dead: vec![],
        relay: vec![],
        hooks: vec![],
        mcp_login: vec![],
        zero_trust: vec![],
        outside_library: vec![],
        sshd: None,
        declined: vec![],
    }
}

fn relay(state: &str, path: &str, text: Option<&str>, url: Option<&str>) -> Relay {
    let face = crate::agents::claudecode::paths::SETTINGS_ENV;
    Relay {
        agent: "claude-code".into(),
        name: "Claude Code".into(),
        slot: face.slot,
        merge: face.merge,
        state: state.into(),
        path: path.into(),
        text: text.map(Into::into),
        url: url.map(Into::into),
        covered: None,
    }
}

/// 各分支都走一遍的那一份事实（同一份文件里两件那一形另一份）。
fn every_branch() -> Facts {
    let mut f = base();
    f.needs_install = super::data::needs_install(&report(), crate::agents::REGISTRY);
    f.stale_ccm = Some(StaleCcm {
        path: "/usr/local/bin/ccm".into(),
        needs_root: true,
        ours: true,
    });
    f.self_paste = Some(SelfPaste {
        rc: "/h/.bashrc".into(),
        lines: vec!["# BEGIN".into(), "alias x=y".into()],
        after_line: 12,
        present: false,
    });
    f.clashes = ["yours", "list", "unclear"]
        .iter()
        .enumerate()
        .map(|(i, w)| Clash {
            name: format!("c{i}"),
            path: "/h/.bashrc".into(),
            line: 3 + i,
            wins: (*w).into(),
        })
        .collect();
    f.dead = vec![DeadLines {
        path: "/h/.zshrc".into(),
        lines: vec![(4, "old 1".into()), (9, "old 2".into())],
    }];
    f.relay = vec![
        relay("installed", "/h/a.json", Some("{}\n"), Some("http://u")),
        relay("absent", "/h/b.json", None, None),
        relay(
            "stale",
            "/h/c.json",
            Some("{\n  \"env\": {\n    \"ANTHROPIC_BASE_URL\": \"old\"\n  }\n}\n"),
            Some("http://u"),
        ),
        relay(
            "absent",
            "/h/d.json",
            Some("{\n  \"model\": \"opus\"\n}\n"),
            Some("http://u"),
        ),
    ];
    f.hooks = vec![Hooks {
        kind: "claude".into(),
        ccbus: false,
        installed: false,
        path: "/h/.claude/settings.json".into(),
        text: None,
        items: vec![],
        trust: None,
    }];
    f.mcp_login = vec![McpLogin {
        name: "m".into(),
        who: vec!["a".into(), "b".into()],
        kind: "claude",
        command: "/mcp".into(),
    }];
    f.declined = vec!["dead:/h/.zshrc".into()];
    f
}

fn same_file() -> Facts {
    let mut f = base();
    let text = "{\n  \"model\": \"opus\"\n}\n".to_string();
    f.relay = vec![relay("absent", "/h/s.json", Some(&text), Some("http://u"))];
    f.hooks = vec![Hooks {
        kind: "claude".into(),
        ccbus: true,
        installed: false,
        path: "/h/s.json".into(),
        text: Some(text),
        items: vec![(vec!["hooks".into(), "Stop".into()], json!({"hooks": []}))],
        trust: None,
    }];
    f
}

#[test]
fn data_report_chores_keep_their_wire_bytes() {
    check(
        "data-report.todo.every-branch",
        wire(&chores(&every_branch())),
    );
    check("data-report.todo.same-file", wire(&chores(&same_file())));
    let mut installed = same_file();
    installed.hooks[0].installed = true;
    installed.relay.clear();
    check(
        "data-report.todo.hooks-installed",
        wire(&chores(&installed)),
    );
}

#[test]
fn data_report_shape_keeps_its_wire_bytes() {
    let todo = chores(&every_branch());
    let own = vec![];
    for (tmux, name) in [
        (Some(true), "data-report.shape.tmux"),
        (None, "data-report.shape.tmux-unknown"),
    ] {
        check(
            name,
            wire(&super::data::shape(
                &report(),
                todo.clone(),
                tmux,
                own.clone(),
            )),
        );
    }
}

#[test]
fn data_report_own_rows_keep_their_wire_bytes() {
    let d = std::env::temp_dir().join(format!("fp-own-pin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join(".cc-monitor/bin")).unwrap();
    std::fs::create_dir_all(d.join(".cc-monitor/cache")).unwrap();
    std::fs::write(d.join(".cc-monitor/chores.json"), "{}").unwrap();
    std::fs::write(d.join(".cc-monitor/cache/last-seen.json"), "[1,2]").unwrap();
    // `abs` 带夹具那台的家（临时目录，每趟不同）⇒ 钉之前换成占位，与 hooks-diag 金样同一做法。
    let home = serde_json::to_string(&d.display().to_string()).unwrap();
    let got = wire(&super::data::own_rows(&d)).replace(home.trim_matches('"'), "/HOME");
    let _ = std::fs::remove_dir_all(&d);
    check("data-report.own", got);
}
