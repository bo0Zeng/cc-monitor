//! 插件流问一次：喂进去的是什么 · 读回什么 · 五种坏法各交哪一种。假插件是 `stream_fixture` 写出来的一份 sh 小程序。
#![cfg(unix)]

use super::super::stream_fixture::{fake, manifest_line};
use super::*;
use cmd_wire::plugin::frame::Call;

const MS: u64 = 5_000;

fn call() -> ToPlugin {
    ToPlugin::Call(Call {
        id: "c1".into(),
        cmd: "demo-read".into(),
        args: serde_json::Value::Null,
        within_ms: MS,
    })
}

#[test]
fn asking_only_for_the_manifest_feeds_hello_and_gets_it() {
    let f = fake("only", &[manifest_line("demo", 1)], 0, false);
    let a = ask(&f.bin, None, MS).expect("该问成");
    assert_eq!(a.manifest.name, "demo");
    assert!(a.frames.is_empty());
    assert_eq!(f.fed(), "{\"kind\":\"hello\",\"interfaces\":[1]}\n");
}

#[test]
fn a_call_is_fed_after_hello_and_its_reply_comes_back_after_the_manifest() {
    let reply = r#"{"kind":"reply","id":"c1","ok":true,"data":{"n":1}}"#.to_string();
    let f = fake("call", &[manifest_line("demo", 1), reply], 0, false);
    let a = ask(&f.bin, Some(&call()), MS).expect("该问成");
    assert_eq!(f.fed(), fed(Some(&call())));
    assert_eq!(
        f.fed(),
        format!(
            "{{\"kind\":\"hello\",\"interfaces\":[1]}}\n{}",
            call().line()
        )
    );
    match a.frames.as_slice() {
        [FromPlugin::Reply(r)] => assert_eq!(r.id, "c1"),
        other => panic!("该是一帧回包：{other:?}"),
    }
}

#[test]
fn each_way_of_breaking_is_its_own_kind() {
    let ok = || manifest_line("demo", 1);
    let cases: Vec<(&str, Vec<String>, i32, bool, fn(&Broke) -> bool)> = vec![
        ("exit", vec![ok()], 3, false, |b| {
            *b == Broke::Exited(Some(3))
        }),
        ("nap", vec![ok()], 0, true, |b| *b == Broke::TimedOut),
        (
            "first",
            vec![r#"{"kind":"changed","topic":"demo"}"#.into()],
            0,
            false,
            |b| matches!(b, Broke::Contract(_)),
        ),
        (
            "extra",
            vec![
                ok(),
                r#"{"kind":"changed","topic":"demo","extra":1}"#.into(),
            ],
            0,
            false,
            |b| matches!(b, Broke::Contract(_)),
        ),
        ("empty", vec![], 0, false, |b| {
            matches!(b, Broke::Contract(_))
        }),
        ("iface", vec![manifest_line("demo", 99)], 0, false, |b| {
            *b == Broke::Interface(99)
        }),
    ];
    for (tag, lines, code, nap, want) in cases {
        let f = fake(tag, &lines, code, nap);
        let within = if nap { 1_000 } else { MS };
        match ask(&f.bin, None, within) {
            Err(b) => assert!(want(&b), "{tag}：交成了 {b:?}"),
            Ok(_) => panic!("{tag}：该坏"),
        }
    }
    let gone = std::env::temp_dir().join(format!("psf-none-{}", std::process::id()));
    assert_eq!(
        ask(&gone.join("plug"), None, MS).unwrap_err(),
        Broke::NotFound
    );
}

#[test]
fn the_manifest_hook_says_why_it_failed() {
    let f = fake("said", &[manifest_line("demo", 99)], 0, false);
    let why = manifest_of(&f.bin).unwrap_err();
    assert_eq!(
        why.said,
        copy_text(
            "bePlugins.link.interface",
            &[("path", &f.bin.display().to_string()), ("version", "99")]
        )
    );
    let f = fake("said-ok", &[manifest_line("demo", 1)], 0, false);
    assert_eq!(manifest_of(&f.bin).unwrap().name, "demo");
}

#[test]
fn a_program_that_is_there_but_will_not_start_says_why_with_the_raw() {
    use std::os::unix::fs::PermissionsExt;
    let f = fake("noexec", &[manifest_line("demo", 1)], 0, false);
    std::fs::set_permissions(&f.bin, std::fs::Permissions::from_mode(0o644)).unwrap();
    let b = ask(&f.bin, None, MS).expect_err("去掉执行位该起不来");
    let Broke::NotRun(s) = &b else {
        panic!("该是在却起不来，不是路径不在：{b:?}");
    };
    let why = copy_core::spawn_reason(std::io::ErrorKind::PermissionDenied);
    assert!(
        s.said.contains(&why),
        "那一句该带原因词「{why}」：{}",
        s.said
    );
    assert!(s.raw.is_some(), "系统原话该在：{s:?}");
    assert_eq!(
        b.said(&f.bin),
        s.said,
        "plugins-add 拒的那一句就是外部程序口写好的那一句"
    );
    assert_eq!(b.said_of(&f.bin).raw, s.raw, "交给 gap 的那一份丢了原话");
    let refused = manifest_of(&f.bin).expect_err("问清单也起不来");
    assert_eq!(
        (refused.said, refused.raw),
        (s.said.clone(), s.raw.clone()),
        "plugins-add 拒时丢了原话"
    );
}
