//! 两种绑定进同一个登记处：名单空 ⇒ 全集就是编进来的；名单里的插件投成一行、排在编进来的后面，跟编进来的在同几处出现、
//! 关了一样不出；五种坏法各一个 `gap` 码；撞名的后来者整个 `gap`；命令照名字调、回包原样回；写了 `start` 的起来时收到一帧。
//! 假插件是 `stream_fixture` 写出来的一份 sh 小程序。
#![cfg(unix)]

use super::super::stream_fixture::{fake, manifest_line, manifest_with, Fake};
use super::super::{commands_in, states_in, states_with, FEATURES};
use super::*;
use crate::wire::spec::enabled_from;

const MS: u64 = 5_000;

fn row(name: &str, f: &Fake) -> PluginRow {
    PluginRow {
        name: name.into(),
        path: f.bin.display().to_string(),
    }
}

fn asking(within: u64) -> impl Fn(&Path) -> Result<Manifest, Broke> {
    move |p| link::ask(p, None, within).map(|a| a.manifest)
}

fn names(list: &[Feature]) -> Vec<&'static str> {
    list.iter().map(|f| f.name).collect()
}

/// 照 `off` 算开着的，交 `hello.features` / 矩阵本机那一列那一份（生产的 `states()` 同经 `states_with`）。
fn states(b: &Bound, off: &[&str]) -> Vec<FeatureState> {
    let off: Vec<String> = off.iter().map(|s| s.to_string()).collect();
    states_with(b, &enabled_from(b.all(), &off), None)
}

fn state_of(s: &[FeatureState], name: &str) -> FeatureOn {
    s.iter()
        .find(|x| x.name == name)
        .unwrap_or_else(|| panic!("`{name}` 不在那一列里"))
        .state
        .clone()
}

fn gap(code: &str) -> FeatureOn {
    FeatureOn::Gap { code: code.into() }
}

/// 照 `off` 开着的命令名（`hello` 的命令集 · `--commands` · 分派都从它来）。
fn live(b: &Bound, off: &[&str]) -> Vec<&'static str> {
    let off: Vec<String> = off.iter().map(|s| s.to_string()).collect();
    commands_in(&enabled_from(b.all(), &off))
        .map(|c| c.name)
        .collect()
}

fn req(id: &str, cmd: &str, within_ms: u64) -> crate::wire::Request {
    serde_json::from_value(serde_json::json!({
        "id": id, "cmd": cmd, "args": {"x": 1}, "within_ms": within_ms
    }))
    .expect("请求信封")
}

#[test]
fn an_empty_list_leaves_exactly_the_built_ins() {
    let b = bind(FEATURES, &[], &|_| panic!("名单空不该起任何程序"));
    assert_eq!(names(b.all()), names(FEATURES));
    let mut plain = states_in(FEATURES, &enabled_from(FEATURES, &[]), None);
    let before = format!("{plain:?}");
    b.mark(&mut plain);
    assert_eq!(format!("{plain:?}"), before, "名单空 ⇒ 那一列一格不改");
}

#[test]
fn a_listed_plugin_shows_up_after_the_built_ins_and_goes_away_when_off() {
    let f = fake(
        "bind-one",
        &[manifest_with("demo", 1, &["demo-read", "demo-in"], false)],
        0,
        false,
    );
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    let mut want = names(FEATURES);
    want.push("demo");
    assert_eq!(names(b.all()), want);
    let demo = b.all().last().expect("demo");
    assert_eq!(demo.tier, Tier::Optional);
    let cmds: Vec<(&str, bool)> = demo
        .commands
        .iter()
        .map(|c| (c.name, c.takes_input))
        .collect();
    assert_eq!(cmds, [("demo-read", false), ("demo-in", true)]);

    assert!(live(&b, &[]).ends_with(&["demo-read", "demo-in"]));
    assert_eq!(state_of(&states(&b, &[]), "demo"), FeatureOn::On);

    let off = live(&b, &["demo"]);
    assert!(!off.contains(&"demo-read") && !off.contains(&"demo-in"));
    assert_eq!(state_of(&states(&b, &["demo"]), "demo"), FeatureOn::Off);
    // 别的插件照常：关了它，编进来的命令一条不少。
    let built: Vec<&str> = commands_in(FEATURES).map(|c| c.name).collect();
    assert_eq!(off, built);
}

#[test]
fn each_way_of_breaking_is_its_own_gap_code() {
    let ok = || manifest_line("demo", 1);
    let cases: Vec<(&str, Vec<String>, i32, bool, &str)> = vec![
        ("bind-exit", vec![ok()], 3, false, "exited"),
        ("bind-nap", vec![ok()], 0, true, "timed_out"),
        (
            "bind-first",
            vec![r#"{"kind":"changed","topic":"demo"}"#.into()],
            0,
            false,
            "contract",
        ),
        (
            "bind-iface",
            vec![manifest_line("demo", 99)],
            0,
            false,
            "interface_version",
        ),
        (
            "bind-renamed",
            vec![manifest_line("other", 1)],
            0,
            false,
            "contract",
        ),
    ];
    for (tag, lines, code, nap, want) in cases {
        let f = fake(tag, &lines, code, nap);
        let b = bind(
            FEATURES,
            &[row("demo", &f)],
            &asking(if nap { 1_000 } else { MS }),
        );
        let s = states(&b, &[]);
        assert_eq!(state_of(&s, "demo"), gap(want), "{tag}");
        assert!(
            b.all().last().is_some_and(|d| d.commands.is_empty()),
            "{tag}：绑不上的不登命令"
        );
        // 别的插件照常。
        for f in FEATURES {
            assert!(
                !matches!(state_of(&s, f.name), FeatureOn::Gap { code } if code == want),
                "{tag}"
            );
        }
        // 关了它 ⇒ 照旧 `off`。
        assert_eq!(
            state_of(&states(&b, &["demo"]), "demo"),
            FeatureOn::Off,
            "{tag}"
        );
    }
    let gone = std::env::temp_dir().join(format!("psf-bind-none-{}", std::process::id()));
    let b = bind(
        FEATURES,
        &[PluginRow {
            name: "demo".into(),
            path: gone.join("plug").display().to_string(),
        }],
        &asking(MS),
    );
    assert_eq!(state_of(&states(&b, &[]), "demo"), gap("not_found"));
}

#[test]
fn a_later_plugin_whose_command_name_is_taken_is_a_gap_as_a_whole() {
    let first = fake(
        "bind-first-in",
        &[manifest_with("one", 1, &["dup-read"], false)],
        0,
        false,
    );
    let second = fake(
        "bind-second-in",
        &[manifest_with("two", 1, &["two-own", "dup-read"], false)],
        0,
        false,
    );
    let built = commands_in(FEATURES)
        .next()
        .expect("编进来的至少一条命令")
        .name;
    let third = fake(
        "bind-third-in",
        &[manifest_with("three", 1, &[built], false)],
        0,
        false,
    );
    let b = bind(
        FEATURES,
        &[
            row("one", &first),
            row("two", &second),
            row("three", &third),
        ],
        &asking(MS),
    );
    let s = states(&b, &[]);
    assert_eq!(state_of(&s, "one"), FeatureOn::On);
    assert_eq!(state_of(&s, "two"), gap(NAME_TAKEN));
    assert_eq!(state_of(&s, "three"), gap(NAME_TAKEN));
    let cmds = live(&b, &[]);
    assert_eq!(cmds.iter().filter(|c| **c == "dup-read").count(), 1);
    assert!(!cmds.contains(&"two-own"));
    assert_eq!(cmds.iter().filter(|c| **c == built).count(), 1);
}

#[test]
fn a_plugin_named_like_one_already_in_is_left_out() {
    let taken = FEATURES[0].name;
    let f = fake("bind-taken", &[manifest_line(taken, 1)], 0, false);
    let b = bind(FEATURES, &[row(taken, &f)], &asking(MS));
    assert_eq!(names(b.all()), names(FEATURES), "撞名那一行不进全集");
    assert_eq!(f.fed(), "", "撞名那一行不起它");
    assert_ne!(state_of(&states(&b, &[]), taken), gap(NAME_TAKEN));
}

#[test]
fn a_command_is_called_by_name_and_its_reply_comes_back_as_is() {
    let manifest = manifest_with("demo", 1, &["demo-read"], false);
    let ok = r#"{"kind":"reply","id":"r1","ok":true,"data":{"n":1}}"#.to_string();
    let f = fake("bind-call", &[manifest.clone(), ok], 0, false);
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    // 拼名单时问过一回清单；只看调用这一回喂进去的。
    let _ = std::fs::remove_file(f.root.join("stdin"));
    let got = call_in(&b, req("r1", "demo-read", 4_000)).expect("该答成");
    assert_eq!(got.data, Some(serde_json::json!({"n": 1})));
    assert_eq!(
        f.fed(),
        format!(
            "{{\"kind\":\"hello\",\"interfaces\":[1]}}\n{}",
            ToPlugin::Call(Call {
                id: "r1".into(),
                cmd: "demo-read".into(),
                args: serde_json::json!({"x": 1}),
                within_ms: 4_000,
            })
            .line()
        ),
        "照名字找回那个程序、发的就是这一帧调用"
    );

    let no = r#"{"kind":"reply","id":"r2","ok":false,"code":"busy","said":"忙着呢","detail":"d1"}"#;
    let f = fake("bind-call-no", &[manifest.clone(), no.into()], 0, false);
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    let e = call_in(&b, req("r2", "demo-read", MS)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("busy"));
    assert_eq!(e.said, "忙着呢");
    assert_eq!(e.written.as_deref(), Some("d1"));

    let failed = r#"{"kind":"failed","code":"down","said":"坏了","detail":"d2"}"#;
    let f = fake(
        "bind-call-failed",
        &[manifest.clone(), failed.into()],
        0,
        false,
    );
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    let e = call_in(&b, req("r3", "demo-read", MS)).unwrap_err();
    assert_eq!((e.code.as_deref(), e.said.as_str()), (Some("down"), "坏了"));

    let f = fake("bind-call-none", &[manifest.clone()], 0, false);
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    assert_eq!(
        call_in(&b, req("r4", "demo-read", MS))
            .unwrap_err()
            .code
            .as_deref(),
        Some("contract"),
        "插件没回这一问 ⇒ 契约对不上"
    );
}

#[test]
fn a_call_that_breaks_answers_with_that_way_of_breaking() {
    let manifest = manifest_with("demo", 1, &["demo-read"], false);
    let f = fake("bind-call-exit", &[manifest.clone()], 0, false);
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    // 名单拼好以后程序改成退非零：调用那一问照那一种坏法交码，只起一次。
    let broken = fake("bind-call-exit", &[manifest], 7, false);
    let e = call_in(&b, req("r5", "demo-read", MS)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("exited"));
    assert_eq!(
        broken.fed().matches("\"kind\":\"hello\"").count(),
        1,
        "失败不重试：只起了一次"
    );
}

#[test]
fn a_plugin_asking_for_start_gets_one_start_frame_when_on() {
    let f = fake(
        "bind-start",
        &[manifest_with("demo", 1, &["demo-read"], true)],
        0,
        false,
    );
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    let _ = std::fs::remove_file(f.root.join("stdin"));
    b.start(&enabled_from(b.all(), &[]));
    assert_eq!(
        f.fed(),
        format!(
            "{{\"kind\":\"hello\",\"interfaces\":[1]}}\n{}",
            ToPlugin::Start(Start {}).line()
        )
    );

    let f = fake(
        "bind-start-off",
        &[manifest_with("demo", 1, &["demo-read"], true)],
        0,
        false,
    );
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    let _ = std::fs::remove_file(f.root.join("stdin"));
    b.start(&enabled_from(b.all(), &["demo".to_string()]));
    assert_eq!(f.fed(), "", "关着的不起");

    let f = fake("bind-start-no", &[manifest_line("demo", 1)], 0, false);
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    let _ = std::fs::remove_file(f.root.join("stdin"));
    b.start(&enabled_from(b.all(), &[]));
    assert_eq!(f.fed(), "", "没写 `start` 的不起");
}

#[test]
fn turning_off_a_listed_plugin_is_judged_against_the_runtime_set() {
    use crate::wire::spec::{refuse_off, Refusal};
    let f = fake("bind-off", &[manifest_line("demo", 1)], 0, false);
    let b = bind(FEATURES, &[row("demo", &f)], &asking(MS));
    let off = vec!["demo".to_string()];
    assert_eq!(refuse_off(b.all(), &off), None, "名单里的插件关得掉");
    assert_eq!(
        refuse_off(FEATURES, &off),
        Some(Refusal::Unknown {
            name: "demo".into()
        }),
        "反控：只照编进来的认 ⇒ 认不得"
    );
}
