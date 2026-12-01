//! 托管进程入口照登记处分岔：分岔那一下接一份功能表 —— 生产交 `FEATURES`，这里另交假功能。
//! `-- --host-run …` 落到 sessions 那一形、交给它的是 `--host-run` 之后那一串；没有功能认的走后端那一形；
//! 两个功能认同一串 ⇒ 一形都不跑，说出是哪两个。

use crate::wire::spec::{form_of, Feature, Form, HostedForm};

fn argv(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn host_run_goes_to_the_sessions_form_with_what_follows_the_flag() {
    let a = argv(&["--", "--host-run", "h1", "name=h1", "--", "claude"]);
    match form_of(crate::stream::inbound::registry::FEATURES, &a) {
        Form::Hosted { feature, rest, .. } => {
            assert_eq!(feature, "sessions");
            assert_eq!(rest, &a[2..]);
        }
        _ => panic!("`-- --host-run …` 没落到托管进程那一形"),
    }
}

#[test]
fn what_no_feature_claims_goes_to_the_backend_form() {
    for a in [
        argv(&[]),
        argv(&["--", "--stream"]),
        argv(&["--host-run", "h1"]),
        argv(&["hello", "--", "--host-run"]),
    ] {
        assert!(
            matches!(
                form_of(crate::stream::inbound::registry::FEATURES, &a),
                Form::Backend
            ),
            "{a:?} 该走后端那一形"
        );
    }
}

fn claims_x(a: &[String]) -> Option<&[String]> {
    (a.first().map(String::as_str) == Some("--x")).then(|| &a[1..])
}

fn run_nothing(_: &[String], _: &crate::platform::Own) -> i32 {
    0
}

const fn fake(name: &'static str) -> Feature {
    Feature {
        name,
        commands: &[],
        topics: &[],
        products: &[],
        oneshots: &[],
        summary: "",
        skills: &[],
        audience: &[],
        cardless: &[],
        hosted: Some(HostedForm {
            args: claims_x,
            run: run_nothing,
            gap: None,
        }),
        flows: &[],
        tier: crate::wire::spec::Tier::Core,
        needs: &[],
        start: &[],
        touches: &[],
        record_cells: None,
        need_items: None,
        relay_tap: None,
        title: None,
    }
}

#[test]
fn two_features_claiming_the_same_args_are_refused_by_name() {
    let features = [fake("a"), fake("b")];
    match form_of(&features, &argv(&["--x", "y"])) {
        Form::Clash(one, two) => assert_eq!((one, two), ("a", "b")),
        _ => panic!("两个功能认同一串参数却没被拒"),
    }
    // 只一个认 ⇒ 照常落到它。
    match form_of(&features[..1], &argv(&["--x", "y"])) {
        Form::Hosted { feature, rest, .. } => {
            assert_eq!(feature, "a");
            assert_eq!(rest, &argv(&["y"])[..]);
        }
        _ => panic!("只一个功能认却没落到它"),
    }
}
