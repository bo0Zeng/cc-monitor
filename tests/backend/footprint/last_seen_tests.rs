//! 离线那台的上次值：本机后端替界面记下每台最近一次读成的那几份，跨重启还在。

use super::*;
use crate::common::last_seen_store::MAX_ORIGINS;
use serde_json::json;

/// 判据仍用 JSON 写入参：经 `typed::take` 解成入参类型（同帧面那一跳），回包序列化回 JSON 比。
fn read_at(
    p: &std::path::Path,
    a: &serde_json::Value,
) -> Result<serde_json::Value, crate::common::said::Said> {
    let req = crate::wire::typed::take(a)?;
    super::read_at(p, &req, &utc()).map(|x| serde_json::to_value(x).unwrap())
}

/// 判据那把钟：此刻 1970-01-01 00:10 UTC（判据记的时刻都在 00:00 那一分钟里，时刻字只写钟面）。
fn utc() -> crate::common::time::TextClock {
    crate::common::time::TextClock::new(600, &crate::common::time::Tz::named("UTC").unwrap())
}

/// 记得的那一样：上次读数那一格（时刻 ＋ 写好的那一句）＋ 原样。
fn kept(at_ms: u64, v: &serde_json::Value) -> serde_json::Value {
    json!({"state": "kept", "seen": seen(at_ms, "00:00"), "value": v})
}

/// 上次读数那一格：时刻 ＋ 那一把键按钟面写出来的那一句。
fn seen(at_ms: u64, time: &str) -> serde_json::Value {
    json!({"atMs": at_ms, "said": copy_core::copy_text("beLastSeen.said.sampled", &[("time", time)])})
}

/// 上次读数那一格由后端写好：「采样于 HH:MM」按看的那一台的时区写，记得的 · 读不懂的都带它。
#[test]
fn 上次读数那一格_按看的那一台的时区写好() {
    let d = Dir::new("said");
    // 2026-01-01 02:03 UTC；看的那一台在上海 ⇒ 10:03。
    let at_ms = 1_767_232_980_000_u64;
    write_at(
        &d.own(),
        &json!({"origin": "devbox", "kind": "data", "value": report()}),
        at_ms,
    )
    .unwrap();
    let req = crate::wire::typed::take(&json!({"origin": "devbox"})).unwrap();
    let at = |tz: &str| {
        let clock = crate::common::time::TextClock::new(
            at_ms / 1000 + 60,
            &crate::common::time::Tz::named(tz).unwrap(),
        );
        serde_json::to_value(super::read_at(&d.file(), &req, &clock).unwrap()).unwrap()["data"]
            ["seen"]
            .clone()
    };
    assert_eq!(at("UTC"), seen(at_ms, "02:03"));
    assert_eq!(at("Asia/Shanghai"), seen(at_ms, "10:03"));
    // 读不懂的那一样（旧版存的没带形状指纹）也说是什么时候的。
    std::fs::write(
        d.file(),
        json!({"version": 2, "origins": {"devbox": {"data": {"atMs": at_ms, "value": report()}}}})
            .to_string(),
    )
    .unwrap();
    assert_eq!(at("UTC"), seen(at_ms, "02:03"));
}

fn write_at(
    own: &crate::platform::fs::Own,
    a: &serde_json::Value,
    now: u64,
) -> Result<serde_json::Value, crate::common::said::Said> {
    let req = crate::wire::typed::take(a)?;
    super::write_at(own, &req, now).map(|x| serde_json::to_value(x).unwrap())
}

/// 一份合法的 `data-report` 应答（后端真类型序列化出来的）。
fn report() -> serde_json::Value {
    use crate::footprint::chores::{Chore, ChoreAction, ChoreKind};
    let mut c = Chore::new("ccm", ChoreKind::Must, ChoreAction::CopyCommand);
    c.go = Some(crate::footprint::data::UndoAt::page("ext"));
    serde_json::to_value(crate::footprint::data::DataReport {
        changed_files: vec![],
        counts: crate::footprint::chores::counts(std::slice::from_ref(&c)),
        todo: vec![c],
        tmux: Some(true),
        rank: 0,
        own: vec![],
    })
    .unwrap()
}

/// 一份合法的 `accounts-list` 应答（金样里那一份，后端成品现产过）。
fn accounts_list() -> serde_json::Value {
    let g: serde_json::Value =
        serde_json::from_str(include_str!("../../__fixtures__/accounts.golden.json")).unwrap();
    g["accounts-list"].clone()
}

struct Dir(std::path::PathBuf);
impl Dir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("ccm-last-seen-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
    /// 写句柄：家目录指到这个临时目录，开着写回器（每次新造一份 ⇒ 每一记都是那一份的头一回、当场落盘，下面按盘上读回的照常成立）。
    fn own(&self) -> crate::platform::fs::Own {
        let own = crate::platform::fs::Own::issue_at(&self.0);
        own.arm_write_back();
        own
    }
    fn file(&self) -> std::path::PathBuf {
        self.0
            .join(".cc-monitor")
            .join("cache")
            .join("last-seen.json")
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn 记下再读回_带记下的时刻_没记过的那一样是空() {
    let d = Dir::new("rw");
    let v = accounts_list();
    write_at(
        &d.own(),
        &json!({"origin": "devbox", "kind": "accounts", "value": v}),
        1000,
    )
    .unwrap();
    let got = read_at(&d.file(), &json!({"origin": "devbox"})).unwrap();
    assert_eq!(got, json!({"accounts": kept(1000, &v), "data": null}));
    let other = read_at(&d.file(), &json!({"origin": "gpu-01"})).unwrap();
    assert_eq!(other, json!({"accounts": null, "data": null}));
}

/// 账号清单读回的是缓存 ⇒ 每号紧凑那一格与额度几行每行末一格写成「… · 上次所知」（那台写，界面照摆）；没有格的号照旧没有。
#[test]
fn 读回的账号清单_额度格标上次所知() {
    let d = Dir::new("stale");
    let mut v = accounts_list();
    v["accounts"][0]["slots"] = json!([{"slot": "5h", "text": "5h 62% ↻18:30", "tone": "plain"}]);
    v["accounts"][0]["quota"] = json!([[{"text": "5h", "tone": "plain"}, {"text": "62%", "tone": "plain"}, {"text": "↻18:30", "tone": "plain"}], [{"text": "7d", "tone": "plain"}, {"text": "41%", "tone": "plain"}]]);
    v["accounts"][1]["slots"] = json!([]);
    write_at(
        &d.own(),
        &json!({"origin": "devbox", "kind": "accounts", "value": v}),
        1000,
    )
    .unwrap();
    let got = read_at(&d.file(), &json!({"origin": "devbox"})).unwrap();
    let rows = &got["accounts"]["value"]["accounts"];
    assert_eq!(
        rows[0]["slots"][0]["text"],
        json!(copy_core::copy_text(
            "beQuota.cell.stale",
            &[("cell", "5h 62% ↻18:30")]
        ))
    );
    assert_eq!(rows[1]["slots"], json!([]));
    // 额度几行：每行末一格跟上「上次所知」，别的格照旧。
    let stale = |c: &str| json!(copy_core::copy_text("beQuota.cell.stale", &[("cell", c)]));
    assert_eq!(rows[0]["quota"][0][2]["text"], stale("↻18:30"));
    assert_eq!(rows[0]["quota"][0][1]["text"], json!("62%"));
    assert_eq!(rows[0]["quota"][1][1]["text"], stale("41%"));
    assert!(rows[1].get("quota").is_none(), "没有行的号照旧没有");
}

#[test]
fn 文件不在或读不懂_照没记过算_写的时候整份重来() {
    let d = Dir::new("bad");
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap(),
        json!({"accounts": null, "data": null})
    );
    std::fs::create_dir_all(d.file().parent().unwrap()).unwrap();
    std::fs::write(d.file(), b"{not json").unwrap();
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap(),
        json!({"accounts": null, "data": null})
    );
    write_at(
        &d.own(),
        &json!({"origin": "devbox", "kind": "accounts", "value": accounts_list()}),
        5,
    )
    .unwrap();
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap()["accounts"],
        json!(kept(5, &accounts_list()))
    );
}

#[test]
fn 入参闭集_种类只认两样_值要是对象_太大的不收() {
    let d = Dir::new("args");
    let code = |a: serde_json::Value| {
        cmd_wire::failed::Failed::code_or_fallback(write_at(&d.own(), &a, 1).unwrap_err().code)
    };
    assert_eq!(
        code(json!({"origin": "devbox", "kind": "ext", "value": {}})),
        "bad_args"
    );
    assert_eq!(
        code(json!({"origin": "", "kind": "data", "value": {}})),
        "bad_args"
    );
    assert_eq!(
        code(json!({"origin": "devbox", "kind": "data", "value": [1]})),
        "bad_args"
    );
    let big = "x".repeat(MAX_VALUE_BYTES.as_len() + 1);
    assert_eq!(
        code(json!({"origin": "devbox", "kind": "data", "value": {"s": big}})),
        "too_large"
    );
    assert_eq!(
        read_at(&d.file(), &json!({})).unwrap_err().code.as_deref(),
        Some("bad_args")
    );
    assert!(!d.file().exists(), "拒掉的不许落一个字节");
}

#[test]
fn 台数封顶_超了先丢最久没更新的那台() {
    let d = Dir::new("cap");
    for i in 0..=MAX_ORIGINS {
        write_at(
            &d.own(),
            &json!({"origin": format!("m{i}"), "kind": "data", "value": report()}),
            i as u64 + 1,
        )
        .unwrap();
    }
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "m0"})).unwrap()["data"],
        serde_json::Value::Null
    );
    assert!(
        !read_at(&d.file(), &json!({"origin": format!("m{MAX_ORIGINS}")})).unwrap()["data"]
            .is_null()
    );
}

#[test]
fn 删机器时清掉那台_两样都读不到_别的台不动_没记过的那台照样回成() {
    let d = Dir::new("forget");
    for (o, k) in [
        ("devbox", "accounts"),
        ("devbox", "data"),
        ("gpu-01", "data"),
    ] {
        write_at(
            &d.own(),
            &json!({"origin": o, "kind": k, "value": if k == "data" { report() } else { accounts_list() }}),
            10,
        )
        .unwrap();
    }
    write_at(&d.own(), &json!({"origin": "devbox", "forget": true}), 20).unwrap();
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap(),
        json!({"accounts": null, "data": null})
    );
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "gpu-01"})).unwrap(),
        json!({"accounts": null, "data": kept(10, &report())})
    );
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(d.file()).unwrap()).unwrap();
    assert!(
        raw["origins"].get("devbox").is_none(),
        "盘上还留着那台：{raw}"
    );
    assert!(raw["origins"].get("gpu-01").is_some(), "别的台没了：{raw}");
    write_at(&d.own(), &json!({"origin": "never", "forget": true}), 30).unwrap();
    // 清就只清：带着 kind / value 的 forget 不收（两件事别混在一次里）。
    let mixed = write_at(
        &d.own(),
        &json!({"origin": "gpu-01", "forget": true, "kind": "data", "value": report()}),
        40,
    );
    assert_eq!(mixed.unwrap_err().code.as_deref(), Some("bad_args"));
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "gpu-01"})).unwrap()["data"]["seen"]["atMs"],
        10
    );
}

/// 每一样按它那条命令的回包类型收：多一格 · 缺一格 · 类型不对 ⇒ `bad_args`、不落盘；收下的连同那条命令此刻的形状指纹一起存。
#[test]
fn 每一样按回包类型收_形状不对的不收() {
    let d = Dir::new("shape-in");
    let code = |kind: &str, v: serde_json::Value| {
        let e = write_at(
            &d.own(),
            &json!({"origin": "devbox", "kind": kind, "value": v}),
            1,
        )
        .unwrap_err();
        cmd_wire::failed::Failed::code_or_fallback(e.code)
    };
    let mut extra = report();
    extra["extra"] = json!(1);
    let mut missing = report();
    missing.as_object_mut().unwrap().remove("own");
    let mut wrong = report();
    wrong["todo"][0]["kind"] = json!("maybe");
    for v in [json!({"tmux": true}), extra, missing, wrong] {
        assert_eq!(code("data", v), "bad_args");
    }
    let mut extra = accounts_list();
    extra["meta"]["extra"] = json!(1);
    let mut missing = accounts_list();
    missing["accounts"][0]
        .as_object_mut()
        .unwrap()
        .remove("name");
    let mut wrong = accounts_list();
    wrong["accounts"][0]["color"] = json!("3");
    for v in [
        json!({"meta": {"enabled": true}, "accounts": []}),
        extra,
        missing,
        wrong,
    ] {
        assert_eq!(code("accounts", v), "bad_args");
    }
    assert!(!d.file().exists(), "拒掉的不许落一个字节");
    write_at(
        &d.own(),
        &json!({"origin": "devbox", "kind": "data", "value": report()}),
        7,
    )
    .unwrap();
    write_at(
        &d.own(),
        &json!({"origin": "devbox", "kind": "accounts", "value": accounts_list()}),
        8,
    )
    .unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(d.file()).unwrap()).unwrap();
    for (kind, cmd) in [("data", "data-report"), ("accounts", "accounts-list")] {
        assert_eq!(
            raw["origins"]["devbox"][kind]["shape"],
            json!(cmd_wire::shapes::shape_of(cmd).unwrap()),
            "{kind}：存档要记下是哪一版的回包"
        );
    }
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap()["data"],
        json!(kept(7, &report()))
    );
}

/// 存档不是此刻这一版（指纹不同 · 旧版存的没带指纹 · 解不回回包类型）⇒ 照实说读不懂，原样不交出去。
#[test]
fn 存档不是这一版_照实说读不懂_不交原样() {
    let d = Dir::new("shape-out");
    std::fs::create_dir_all(d.file().parent().unwrap()).unwrap();
    let mut wrong = report();
    wrong["tmux"] = json!("no");
    let now = cmd_wire::shapes::shape_of("data-report").unwrap();
    let mut bent = accounts_list();
    bent["notice"] = json!(1);
    let now_accounts = cmd_wire::shapes::shape_of("accounts-list").unwrap();
    for (o, kind, entry) in [
        (
            "old",
            "data",
            json!({"atMs": 3, "shape": "00000000", "value": report()}),
        ),
        ("bare", "data", json!({"atMs": 4, "value": report()})),
        (
            "bent",
            "data",
            json!({"atMs": 5, "shape": now, "value": wrong}),
        ),
        // 旧版记的账号清单没带指纹（那时原样存）⇒ 照样读不懂。
        (
            "bare-accounts",
            "accounts",
            json!({"atMs": 6, "value": accounts_list()}),
        ),
        (
            "bent-accounts",
            "accounts",
            json!({"atMs": 7, "shape": now_accounts, "value": bent}),
        ),
    ] {
        std::fs::write(
            d.file(),
            json!({"version": 2, "origins": { o: {kind: entry} }}).to_string(),
        )
        .unwrap();
        let got = read_at(&d.file(), &json!({"origin": o})).unwrap();
        assert_eq!(got[kind]["state"], json!("unreadable"), "{o}: {got}");
        assert!(
            got[kind].get("value").is_none(),
            "{o}：读不懂的原样不交出去"
        );
    }
}

/// 同一份再交 ⇒ 内容不变、时刻换成这一次（离线时「上次的」说的是最后一次看到它）；回包也是这一次。内容变了照常记。
#[test]
fn 同一份再交_内容不变_时刻是新的() {
    let d = Dir::new("same");
    let put = |v: &serde_json::Value, kind: &str, now: u64| {
        write_at(
            &d.own(),
            &json!({"origin": "devbox", "kind": kind, "value": v}),
            now,
        )
        .unwrap()
    };
    let acc = accounts_list();
    put(&acc, "accounts", 10);
    put(&report(), "data", 11);
    assert_eq!(put(&acc, "accounts", 20), json!({"atMs": 20}));
    assert_eq!(put(&report(), "data", 21), json!({"atMs": 21}));
    let got = read_at(&d.file(), &json!({"origin": "devbox"})).unwrap();
    assert_eq!(got["accounts"], json!(kept(20, &acc)));
    assert_eq!(got["data"], json!(kept(21, &report())));
    let mut changed = accounts_list();
    changed["accounts"][0]["label"] = json!("renamed");
    assert_eq!(put(&changed, "accounts", 30), json!({"atMs": 30}));
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap()["accounts"],
        json!(kept(30, &changed))
    );
}

/// ★ 同一个进程（同一份写回器）去抖窗口里记 N 次 ⇒ 盘上只落头一回；读回的是最新（内存为主）；冲刷之后盘上是最新。
#[test]
fn 去抖窗口里记几次_盘上只落一次_读回最新_冲刷后盘上最新() {
    let d = Dir::new("window");
    let own = d.own();
    let mut node = None;
    for at in 1..=5u64 {
        write_at(
            &own,
            &json!({"origin": "devbox", "kind": "accounts", "value": accounts_list()}),
            at,
        )
        .unwrap();
        let ino = std::fs::metadata(d.file()).unwrap().modified().unwrap();
        assert!(node.is_none_or(|n| n == ino), "窗口里第 {at} 记又落了盘");
        node = Some(ino);
    }
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap()["accounts"],
        json!(kept(5, &accounts_list())),
        "读回的不是最新那一记"
    );
    let disk: serde_json::Value =
        serde_json::from_slice(&std::fs::read(d.file()).unwrap()).unwrap();
    assert_eq!(disk["origins"]["devbox"]["accounts"]["atMs"], json!(1));
    own.flush_write_back();
    let disk: serde_json::Value =
        serde_json::from_slice(&std::fs::read(d.file()).unwrap()).unwrap();
    assert_eq!(disk["origins"]["devbox"]["accounts"]["atMs"], json!(5));
}

/// 盘上那一份带版本，各台住 `origins` 底下：名叫 `version` 的那台不和版本那一格撞；第 1 版（各台在顶层）的旧份当没有。
#[test]
fn 带版本_各台住origins底下_旧的那一版当没有() {
    let d = Dir::new("ver");
    write_at(
        &d.own(),
        &json!({"origin": "version", "kind": "data", "value": report()}),
        9,
    )
    .unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(d.file()).unwrap()).unwrap();
    assert_eq!(raw["version"], json!(2), "{raw}");
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "version"})).unwrap()["data"],
        json!(kept(9, &report())),
        "名叫 version 的那台读不回"
    );
    let shape = cmd_wire::shapes::shape_of("data-report").unwrap();
    std::fs::write(
        d.file(),
        json!({"devbox": {"data": {"atMs": 3, "shape": shape, "value": report()}}}).to_string(),
    )
    .unwrap();
    assert_eq!(
        read_at(&d.file(), &json!({"origin": "devbox"})).unwrap(),
        json!({"accounts": null, "data": null}),
        "第 1 版的旧份没当没有"
    );
}
