//! `features-matrix` 的成品：一列就是那台自己报的那几格，每格那一句照它那一键；没报的那台一列、没有格、带那一句；本机在前，别台按名字。
use super::*;

fn st(name: &str, tier: Tier, needs: &[&str], state: FeatureOn) -> FeatureState {
    FeatureState {
        name: name.into(),
        tier,
        needs: needs.iter().map(|s| s.to_string()).collect(),
        state,
        next: None,
        title: None,
    }
}

fn gap() -> FeatureOn {
    FeatureOn::Gap {
        code: "no_tmux".into(),
    }
}

/// 本机：内核 `core` · 内核且缺东西 `shell` · 关着的 `toy` · 有人用的 `leaf`（`top` needs 它）· 缺东西的 `top` · 没人用的 `lone`。
fn local_states() -> Vec<FeatureState> {
    vec![
        st("core", Tier::Core, &[], FeatureOn::On),
        st("shell", Tier::Core, &[], gap()),
        st("toy", Tier::Optional, &["core"], FeatureOn::Off),
        st("leaf", Tier::Optional, &["toy"], FeatureOn::On),
        st("top", Tier::Optional, &["leaf"], gap()),
        st("lone", Tier::Optional, &["toy"], FeatureOn::On),
    ]
}

fn here() -> String {
    copy_core::local_machine()
}

#[test]
fn local_column_writes_one_sentence_per_kind_of_cell() {
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(local_states()),
            said: None,
        },
        vec![],
    );
    let col = &m.columns[0];
    assert_eq!(col.said, None);
    let said: Vec<(&str, &str)> = col
        .cells
        .iter()
        .map(|c| (c.name.as_str(), c.said.as_str()))
        .collect();
    let unavailable = copy_core::unavailable("no_tmux", &here());
    let users_leaf = copy_text("beFeatures.cell.users", &[("users", "top")]);
    let core = copy_text("beFeatures.cell.core", &[]);
    let off = copy_text("beFeatures.cell.off", &[]);
    let on = copy_text("beFeatures.cell.on", &[]);
    assert_eq!(
        said,
        [
            ("core", core.as_str()),
            ("shell", unavailable.as_str()),
            ("toy", off.as_str()),
            ("leaf", users_leaf.as_str()),
            ("top", unavailable.as_str()),
            ("lone", on.as_str()),
        ]
    );
}

/// 几个在用的照那一列的先后、用分隔符拼进那一句。
#[test]
fn several_users_are_joined_in_column_order() {
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(vec![
                st("base", Tier::Optional, &[], FeatureOn::On),
                st("b", Tier::Optional, &["base"], FeatureOn::On),
                st("a", Tier::Optional, &["base"], gap()),
            ]),
            said: None,
        },
        vec![],
    );
    let users = ["b", "a"].join(&copy_text("kit.text.sep", &[]));
    assert_eq!(
        m.columns[0].cells[0].said,
        copy_text("beFeatures.cell.users", &[("users", users.as_str())])
    );
}

#[test]
fn local_column_says_when_the_file_was_unreadable() {
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(local_states()),
            said: Some(copy_text("beFeatures.file.unreadable", &[])),
        },
        vec![],
    );
    assert_eq!(
        m.columns[0].said.as_deref(),
        Some(copy_text("beFeatures.file.unreadable", &[]).as_str())
    );
}

#[test]
fn other_machines_are_their_own_report_sorted_after_this_one() {
    // 别台编进来的与本机不同：少了 `toy`，多一个本机认不得的 `odd`（needs `extra`，`extra` 由它报）。
    let b = vec![
        st("core", Tier::Core, &[], FeatureOn::On),
        st("extra", Tier::Optional, &[], FeatureOn::On),
        st("odd", Tier::Optional, &["extra"], FeatureOn::On),
    ];
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(local_states()),
            said: None,
        },
        vec![
            Reported {
                machine: "zeta".into(),
                states: None,
                said: None,
            },
            Reported {
                machine: "alpha".into(),
                states: Some(b),
                said: None,
            },
        ],
    );
    let names: Vec<&str> = m.columns.iter().map(|c| c.machine.as_str()).collect();
    assert_eq!(names, [here().as_str(), "alpha", "zeta"]);
    let alpha = &m.columns[1];
    let cells: Vec<&str> = alpha.cells.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        cells,
        ["core", "extra", "odd"],
        "别台那一列照它报的，不补不删"
    );
    assert_eq!(
        alpha.cells[1].said,
        copy_text("beFeatures.cell.users", &[("users", "odd")]),
        "别台那一列有人用的格照那一列的 needs 算"
    );
    let zeta = &m.columns[2];
    assert!(zeta.cells.is_empty());
    assert_eq!(
        zeta.said.as_deref(),
        Some(copy_text("beFeatures.column.silent", &[]).as_str())
    );
}

#[test]
fn a_hello_is_read_only_for_its_features() {
    // 别的格写了什么不连累 `features`；没带 ⇒ 没报；`features` 解不开 ⇒ 读不懂那一句、不说成没报。
    let ok = reported_from_hello(
        "a".into(),
        r#"{"kind":"hello","build_id":7,"features":[{"name":"core","tier":"core","needs":[],"state":"on"}]}"#,
    );
    assert_eq!(ok.states.map(|s| s.len()), Some(1));
    assert_eq!(ok.said, None);
    let none = reported_from_hello("b".into(), r#"{"kind":"hello","build_id":"x"}"#);
    assert!(none.states.is_none() && none.said.is_none());
    let bad = reported_from_hello(
        "c".into(),
        r#"{"kind":"hello","features":[{"name":"x","tier":"future","needs":[],"state":"on"}]}"#,
    );
    assert_eq!(
        bad.said.as_deref(),
        Some(copy_text("beFeatures.column.garbled", &[]).as_str())
    );
    assert_eq!(bad.states.map(|s| s.len()), Some(0));
}

#[test]
fn unhooked_matrix_is_refused_with_its_sentence() {
    // 判据进程里没人接 `on_features` ⇒ 本机那一列拿不到。
    let e = local().err().expect("没接上却拿到了");
    assert_eq!(e.code.as_deref(), Some("refused"));
    assert_eq!(e.said, copy_text("beFeatures.hook.missing", &[]));
}

/// ★ 格照抄那台报的 `next`：报了 ⇒ 照抄；没报 ⇒ 跟跑着的一样（不是 `off` 就算开着）。
#[test]
fn cells_carry_the_file_state_as_reported() {
    let mut a = st("a", Tier::Optional, &[], FeatureOn::On);
    a.next = Some(false);
    let mut b = st("b", Tier::Optional, &[], FeatureOn::Off);
    b.next = Some(true);
    let c = st("c", Tier::Optional, &[], FeatureOn::Off);
    let d = st("d", Tier::Optional, &[], gap());
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(vec![a, b, c, d]),
            said: None,
        },
        vec![],
    );
    let got: Vec<(&str, bool)> = m.columns[0]
        .cells
        .iter()
        .map(|c| (c.name.as_str(), c.next))
        .collect();
    assert_eq!(got, [("a", false), ("b", true), ("c", false), ("d", true)]);
}

/// ★ 旧后端的 hello 不带 `next` ⇒ 解得开，`next` 跟跑着的一样。
#[test]
fn a_hello_without_next_still_reads() {
    let r = reported_from_hello(
        "a".into(),
        r#"{"kind":"hello","features":[{"name":"toy","tier":"optional","needs":[],"state":"off"}]}"#,
    );
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(vec![]),
            said: None,
        },
        vec![r],
    );
    let cell = &m.columns[1].cells[0];
    assert!(!cell.next);
}

/// ★ 每个失败出口都带写好的那一句（不空）：没接上 · 那台没报 · 那台报的读不懂 · 本机那份读不懂。
#[test]
fn every_failure_exit_says_something() {
    let said = |s: &str| assert!(!s.trim().is_empty(), "失败出口那一句是空的");
    said(&local().err().expect("没接上").said);
    let silent = reported_from_hello("b".into(), r#"{"kind":"hello"}"#);
    let garbled = reported_from_hello("c".into(), r#"{"kind":"hello","features":[1]}"#);
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(vec![]),
            said: Some(copy_text("beFeatures.file.unreadable", &[])),
        },
        vec![silent, garbled],
    );
    for col in &m.columns {
        said(col.said.as_deref().expect("这几列都该带那一句"));
    }
}

/// 格名：报的那一格带 `title` 照抄，不带 ⇒ 登记名（两端只摆这一格，不按名字查表）。
#[test]
fn cell_title_is_the_reported_one_or_else_the_registered_name() {
    let titled = FeatureState {
        title: Some("files-title".into()),
        ..st("files", Tier::Optional, &[], FeatureOn::On)
    };
    let m = matrix(
        Reported {
            machine: here(),
            states: Some(vec![titled, st("toy", Tier::Optional, &[], FeatureOn::On)]),
            said: None,
        },
        vec![],
    );
    let titles: Vec<&str> = m.columns[0]
        .cells
        .iter()
        .map(|c| c.title.as_str())
        .collect();
    assert_eq!(titles, ["files-title", "toy"]);
}
