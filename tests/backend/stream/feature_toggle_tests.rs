//! 插件按台开关的两组判据（挂在登记处底下：够得着 `Enabled` 与各汇总）。
//!
//! - 判定组：`wire::spec` 的 `enabled_from`（算到不动点）· `refuse_off`（照 `off` 先后）· `users`（只算 on · gap）。
//! - 汇总组：对每个可选插件 f，关掉 f 连同经 `needs` 一路依赖它的可选插件，各个汇总（命令 · skill · 流 · 一次性子命令 · `start` ·
//!   声明认得的成品 · hello 的 `features`）少的恰好是这几个登的、一样不多一样不少；内核登的命令都还在。托管分岔照全集认，不在这里比。
//!   料是编进来的 `FEATURES`（没有可选的 ⇒ 那一半空过）＋ 一张合成表（内核 `core` ＋ 可选 `toy`，`toy` 各样各登一个）。
//!   正控：一份 `start` 不看开着的汇总 · 一个内核 `needs` 了 `toy` 的合成表，各红一次。

use super::*;
use crate::stream::inbound::views::products_in;
use crate::wire::spec::{
    enabled_from, refuse_off, users, Feature, FeatureOn, FeatureState, FlowSpec, OneshotRow,
    Product, Refusal, Skill, StartSpec, Tier,
};
use std::collections::BTreeSet;

// ───────────────────────── 判定组 ─────────────────────────

const fn mk(name: &'static str, tier: Tier, needs: &'static [&'static str]) -> Feature {
    Feature {
        name,
        summary: "",
        commands: &[],
        topics: &[],
        products: &[],
        oneshots: &[],
        skills: &[],
        audience: &[],
        cardless: &[],
        hosted: None,
        flows: &[],
        tier,
        needs,
        start: &[],
        touches: &[],
        record_cells: None,
        need_items: None,
        relay_tap: None,
        title: None,
    }
}

/// 内核 `core` ＋ 可选 `toy` · `leaf` · `top`：`leaf` needs `toy`、`top` needs `leaf`。
const CHAIN: &[Feature] = &[
    mk("core", Tier::Core, &[]),
    mk("toy", Tier::Optional, &["core"]),
    mk("leaf", Tier::Optional, &["toy"]),
    mk("top", Tier::Optional, &["leaf"]),
];

fn off(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn on_names(off_: &[&str]) -> Vec<&'static str> {
    enabled_from(CHAIN, &off(off_))
        .iter()
        .map(|f| f.name)
        .collect()
}

#[test]
fn enabled_from_keeps_core_and_everything_still_needed_to_a_fixpoint() {
    assert_eq!(on_names(&[]), ["core", "toy", "leaf", "top"]);
    assert_eq!(
        on_names(&["core"]),
        ["core", "toy", "leaf", "top"],
        "内核关不掉"
    );
    assert_eq!(
        on_names(&["toy"]),
        ["core", "toy", "leaf", "top"],
        "leaf 要它"
    );
    assert_eq!(
        on_names(&["leaf", "toy"]),
        ["core", "toy", "leaf", "top"],
        "top 开着要 leaf、leaf 又要 toy：一路留下（不动点）"
    );
    assert_eq!(on_names(&["top", "leaf", "toy"]), ["core"]);
    assert_eq!(
        on_names(&["nope", "top"]),
        ["core", "toy", "leaf"],
        "认不得的不算"
    );
}

#[test]
fn refuse_off_names_the_first_one_that_cannot_go_in_off_order() {
    let r = |names: &[&str]| refuse_off(CHAIN, &off(names));
    assert_eq!(
        r(&["core"]),
        Some(Refusal::Core {
            name: "core".into()
        })
    );
    assert_eq!(
        r(&["toy"]),
        Some(Refusal::Needed {
            name: "toy".into(),
            by: vec!["leaf"]
        })
    );
    assert_eq!(
        r(&["leaf"]),
        Some(Refusal::Needed {
            name: "leaf".into(),
            by: vec!["top"]
        })
    );
    assert_eq!(
        r(&["nope"]),
        Some(Refusal::Unknown {
            name: "nope".into()
        })
    );
    assert_eq!(
        r(&["toy", "core"]),
        Some(Refusal::Needed {
            name: "toy".into(),
            by: vec!["leaf"]
        }),
        "照 off 的先后"
    );
    assert_eq!(r(&["top"]), None);
    assert_eq!(r(&["top", "leaf", "toy"]), None);
}

#[test]
fn users_counts_only_what_is_on_or_gapped() {
    let st = |name: &str, needs: &[&str], state: FeatureOn| FeatureState {
        name: name.into(),
        tier: Tier::Optional,
        needs: needs.iter().map(|s| s.to_string()).collect(),
        state,
        next: None,
        title: None,
    };
    let column = [
        st("a", &["x"], FeatureOn::On),
        st("b", &["x"], FeatureOn::Off),
        st(
            "c",
            &["x"],
            FeatureOn::Gap {
                code: "no_tmux".into(),
            },
        ),
        st("d", &["y"], FeatureOn::On),
    ];
    assert_eq!(users(&column, "x"), ["a", "c"]);
}

// ───────────────────────── 汇总组 ─────────────────────────

fn start_nothing(_: &crate::platform::Own) {}

/// 合成表：内核 `core` 登一条命令；可选 `toy` 命令 · skill · 流 · 一次性子命令 · `start` · 成品 · 托管各登一样。`core_needs` 是内核的 `needs`。
fn toy_table(core_needs: &'static [&'static str]) -> &'static [Feature] {
    let real = FEATURES;
    let some_cmd = |k: usize| {
        real.iter()
            .flat_map(|f| f.commands)
            .nth(k)
            .copied()
            .unwrap()
    };
    let a_oneshot: OneshotRow = *real.iter().flat_map(|f| f.oneshots).next().unwrap();
    let a_flow: FlowSpec = *real.iter().flat_map(|f| f.flows).next().unwrap();
    let a_product: &Product = real.iter().flat_map(|f| f.products).next().unwrap();
    let core = Feature {
        commands: Box::leak(vec![some_cmd(0)].into_boxed_slice()),
        ..mk("core", Tier::Core, core_needs)
    };
    let toy = Feature {
        commands: Box::leak(vec![some_cmd(1)].into_boxed_slice()),
        skills: Box::leak(
            vec![Skill {
                name: "ccm-toy",
                dir: "toy",
                files: &[],
            }]
            .into_boxed_slice(),
        ),
        flows: Box::leak(
            vec![FlowSpec {
                name: "toy-view",
                ..a_flow
            }]
            .into_boxed_slice(),
        ),
        oneshots: Box::leak(vec![("--toy-once", "", "", a_oneshot.3)].into_boxed_slice()),
        start: Box::leak(
            vec![StartSpec {
                name: "toy-start",
                run: start_nothing,
            }]
            .into_boxed_slice(),
        ),
        products: Box::leak(
            vec![Product {
                name: "toy_row",
                tags: &[],
                specimens: a_product.specimens,
            }]
            .into_boxed_slice(),
        ),
        record_cells: Some(toy_cell),
        need_items: Some(toy_needs),
        relay_tap: Some(toy_tap),
        ..mk("toy", Tier::Optional, &["core"])
    };
    Box::leak(vec![core, toy].into_boxed_slice())
}

/// 一份清单拼出来的各样，按名字。
#[derive(Debug, PartialEq, Default)]
struct Assembly {
    commands: BTreeSet<String>,
    skills: BTreeSet<String>,
    flows: BTreeSet<String>,
    oneshots: BTreeSet<String>,
    starts: BTreeSet<String>,
    cells: BTreeSet<String>,
    products: BTreeSet<String>,
    taps: BTreeSet<String>,
    off_states: BTreeSet<String>,
}

/// 合成表里 `toy` 登的那一格：一行总附一格（插件名照线上那一格的 `plugin`）。
fn toy_cell(
    _: &crate::platform::Own,
    _: &crate::wire::spec::CellAsk<'_>,
) -> Option<cmd_wire::sessions::record::cells::RecordCell> {
    Some(cmd_wire::sessions::record::cells::RecordCell::Translate(
        Vec::new(),
    ))
}

/// 合成表里 `toy` 填的 `need_items`：一条，工作区名就是插件名。
fn toy_needs(_: &crate::common::time::Tz) -> Vec<crate::wire::needs::NeedAt> {
    vec![crate::wire::needs::NeedAt {
        workspace: "toy".to_string(),
        slice: "片".to_string(),
        cell: None,
    }]
}

/// 读记录那一口问一行（沙箱家、空记录）：附出来的格，按线上那一格的 `plugin`。
fn cells_named(cells: Vec<cmd_wire::sessions::record::cells::RecordCell>) -> BTreeSet<String> {
    cells
        .iter()
        .map(|c| {
            serde_json::to_value(c).unwrap()["plugin"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

fn ask_once<T>(f: impl FnOnce(&crate::platform::Own, &crate::wire::spec::CellAsk<'_>) -> T) -> T {
    let own = crate::platform::Own::issue_at(&test_home::scratch("toggle-cells"));
    let record = serde_json::json!({});
    f(
        &own,
        &crate::wire::spec::CellAsk {
            sid: "s",
            record: &record,
        },
    )
}

type Starts<'a> = &'a dyn Fn(&[Feature]) -> BTreeSet<String>;

fn production_starts(list: &[Feature]) -> BTreeSet<String> {
    starts_in(list).map(|s| s.name.to_string()).collect()
}

fn assemble(all: &[Feature], list: &[Feature], starts: Starts) -> Assembly {
    let flow_names: Vec<&str> = all.iter().flat_map(|f| f.flows).map(|s| s.name).collect();
    Assembly {
        commands: commands_in(list).map(|c| c.name.to_string()).collect(),
        skills: skills_in(list).map(|s| s.name.to_string()).collect(),
        flows: flow_names
            .iter()
            .filter(|n| flow_in(list, n).is_some())
            .map(|n| n.to_string())
            .collect(),
        oneshots: oneshots_in(list).map(|o| o.0.to_string()).collect(),
        starts: starts(list),
        cells: ask_once(|own, ask| cells_named(record_cells_in(list, own, ask))),
        products: products_in(list).map(|p| p.name.to_string()).collect(),
        taps: relay_taps_in(list).map(|(n, _)| n.to_string()).collect(),
        off_states: states_in(all, list, None)
            .into_iter()
            .filter(|s| s.state == FeatureOn::Off)
            .map(|s| s.name)
            .collect(),
    }
}

/// 这几个插件自己登的那几样（按名字）。
fn registered(list: &[&Feature]) -> Assembly {
    Assembly {
        commands: list
            .iter()
            .flat_map(|f| f.commands)
            .map(|c| c.name.to_string())
            .collect(),
        skills: list
            .iter()
            .flat_map(|f| f.skills)
            .map(|s| s.name.to_string())
            .collect(),
        flows: list
            .iter()
            .flat_map(|f| f.flows)
            .map(|s| s.name.to_string())
            .collect(),
        oneshots: list
            .iter()
            .flat_map(|f| f.oneshots)
            .map(|o| o.0.to_string())
            .collect(),
        starts: list
            .iter()
            .flat_map(|f| f.start)
            .map(|s| s.name.to_string())
            .collect(),
        // 各自登的那一格单独问一遍（交 `None` 的不算）。
        cells: ask_once(|own, ask| {
            cells_named(
                list.iter()
                    .filter_map(|f| f.record_cells.and_then(|c| c(own, ask)))
                    .collect(),
            )
        }),
        products: list
            .iter()
            .flat_map(|f| f.products)
            .map(|p| p.name.to_string())
            .collect(),
        taps: list
            .iter()
            .filter(|f| f.relay_tap.is_some())
            .map(|f| f.name.to_string())
            .collect(),
        off_states: list.iter().map(|f| f.name.to_string()).collect(),
    }
}

fn minus(a: &BTreeSet<String>, b: &BTreeSet<String>) -> BTreeSet<String> {
    a.difference(b).cloned().collect()
}

/// f 连同经 `needs` 一路依赖它的可选插件。
fn with_dependents(all: &'static [Feature], f: &str) -> Vec<&'static Feature> {
    let mut out: Vec<&Feature> = all.iter().filter(|g| g.name == f).collect();
    loop {
        let more: Vec<&Feature> = all
            .iter()
            .filter(|g| g.tier == Tier::Optional && !out.iter().any(|o| o.name == g.name))
            .filter(|g| g.needs.iter().any(|n| out.iter().any(|o| o.name == *n)))
            .collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

/// 对每个可选插件：关掉它（连同依赖它的）之后少的恰好是它们登的、内核命令都在。头一处不对的交回。
fn check(all: &'static [Feature], starts: Starts) -> Result<(), String> {
    let full = assemble(all, all, starts);
    for f in all.iter().filter(|f| f.tier == Tier::Optional) {
        let gone = with_dependents(all, f.name);
        let off: Vec<String> = gone.iter().map(|g| g.name.to_string()).collect();
        let on = enabled_from(all, &off);
        let cut = assemble(all, &on, starts);
        let want = registered(&gone);
        let pairs = [
            ("commands", &full.commands, &cut.commands, &want.commands),
            ("skills", &full.skills, &cut.skills, &want.skills),
            ("flows", &full.flows, &cut.flows, &want.flows),
            ("oneshots", &full.oneshots, &cut.oneshots, &want.oneshots),
            ("start", &full.starts, &cut.starts, &want.starts),
            ("products", &full.products, &cut.products, &want.products),
            ("record_cells", &full.cells, &cut.cells, &want.cells),
            ("relay_tap", &full.taps, &cut.taps, &want.taps),
        ];
        for (what, full_, cut_, want_) in pairs {
            if minus(full_, cut_) != *want_ || !cut_.is_subset(full_) {
                return Err(format!(
                    "关 {off:?}：{what} 少了 {:?}，该少 {:?}",
                    minus(full_, cut_),
                    want_
                ));
            }
        }
        if cut.off_states != want.off_states {
            return Err(format!(
                "关 {off:?}：hello 的 features 里 off 的是 {:?}，该是 {:?}",
                cut.off_states, want.off_states
            ));
        }
        let core_cmds: BTreeSet<String> = all
            .iter()
            .filter(|g| g.tier == Tier::Core)
            .flat_map(|g| g.commands)
            .map(|c| c.name.to_string())
            .collect();
        if !core_cmds.is_subset(&cut.commands) {
            return Err(format!("关 {off:?}：内核的命令少了"));
        }
    }
    Ok(())
}

#[test]
fn turning_off_each_optional_plugin_removes_exactly_what_it_registered() {
    check(FEATURES, &production_starts).unwrap();
    check(toy_table(&[]), &production_starts).unwrap();
}

#[test]
fn a_start_assembly_that_ignores_what_is_on_is_caught() {
    let all = toy_table(&[]);
    let leaky = move |_: &[Feature]| production_starts(all);
    let e = check(all, &leaky).expect_err("start 不看开着的却没认出来");
    assert!(e.contains("start"), "{e}");
}

#[test]
fn a_core_plugin_needing_an_optional_one_is_caught() {
    let e =
        check(toy_table(&["toy"]), &production_starts).expect_err("内核 needs 了可选的却没认出来");
    assert!(e.contains("少了"), "{e}");
}

/// 扩展点 `need_items`：照开着的那一份拼，关掉一个插件少的恰是它填的。
/// 只在合成表上真调（真的 plan 那一格要起 pb、读活会话，不在判据进程里跑）；编进来的清单只判谁填了这一格。
#[test]
fn need_items_follow_what_is_on_and_only_plan_fills_them() {
    let all = toy_table(&[]);
    let names = |list: &[Feature]| -> Vec<String> {
        need_items_in(list, &crate::common::time::Tz::default())
            .into_iter()
            .map(|n| n.workspace)
            .collect()
    };
    assert_eq!(names(all), ["toy"]);
    assert!(names(&enabled_from(all, &off(&["toy"]))).is_empty());
    let fillers: Vec<&str> = FEATURES
        .iter()
        .filter(|f| f.need_items.is_some())
        .map(|f| f.name)
        .collect();
    assert_eq!(fillers, ["plan"]);
}

/// 合成表里 `toy` 登的那只流上挂钩（看一眼就走）。
fn toy_tap(_: &crate::platform::Own, _: &cmd_wire::frame::Relayed) {}

/// ★ hello 那一格的 `next` 照 `features.json` 里那一份：文件里关着 ⇒ 假（跑着的照旧开着）；没读到那份 ⇒ 不带。
#[test]
fn next_follows_the_file_not_what_is_running() {
    let toy = toy_table(&[]);
    let off = vec!["toy".to_string()];
    let mut s = states_in(toy, toy, None);
    mark_next(&mut s, Some(&off));
    let got: Vec<(&str, &FeatureOn, Option<bool>)> = s
        .iter()
        .map(|s| (s.name.as_str(), &s.state, s.next))
        .collect();
    assert_eq!(
        got,
        [
            ("core", &FeatureOn::On, Some(true)),
            ("toy", &FeatureOn::On, Some(false))
        ]
    );
    mark_next(&mut s, None);
    assert!(s.iter().all(|s| s.next.is_none()));
}

// ───────────────────────── 显示名 ─────────────────────────

/// 编进来的每一个都有 `title`：取出来不空、不等于登记名；hello 那一格照抄登记行，登记行没有的那一格不带（序列化里没有这一键）。
#[test]
fn every_built_in_feature_has_a_title_and_hello_copies_it() {
    assert!(
        !FEATURES.is_empty(),
        "FEATURES 读不到一个 —— 下面在空集上绿"
    );
    for f in FEATURES {
        let Some(t) = f.title else {
            panic!("{} 没有 title", f.name)
        };
        let t = t();
        assert!(!t.trim().is_empty(), "{} 的 title 是空的", f.name);
        assert_ne!(t, f.name, "{} 的 title 就是登记名", f.name);
    }
    let states = states_in(FEATURES, FEATURES, None);
    for (f, s) in FEATURES.iter().zip(&states) {
        assert_eq!(
            s.title,
            f.title.map(|t| t()),
            "{} 那一格没照抄 title",
            f.name
        );
    }
    let bare = states_in(CHAIN, CHAIN, None);
    assert_eq!(bare[0].title, None);
    let v = serde_json::to_value(&bare[0]).unwrap();
    assert!(
        v.get("title").is_none(),
        "没有 title 的那一格带了这一键：{v}"
    );
}
