//! 单人池对单会话判法：夹具 `rotation-own-pool.json` 的 14 份事实 × 两份设置，一条会话选了自己一份（新建模板 ＋ 那份设置），
//! 经调度 `pick` 的单人池那一路判，取的号与夹具里 `single`（单会话判法那一判取的号）一致，停发的都停发。
//! 假的宿主口、只在内存与临时目录里的账本。

use super::{Ask, Ground, Pools};
use crate::accounts::rotation::nodes::Nodes;
use crate::accounts::rotation::rules::book::{Join, OwnPool, Session};
use crate::accounts::rotation::rules::decide::{Me, Pick};
use crate::accounts::rotation::rules::{Acct, Past, Win, WinState};
use crate::accounts::rotation::setup::{copy_of_file, editor, script};
use crate::accounts::rotation::{self, RotationStore};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const AG: &str = "claude-code";
const FIXTURE: &str = include_str!("../../../../__fixtures__/rotation-own-pool.json");

/// 一份事实照的那一刻：落在夹具那一份 `clock`（UTC 当天第几分钟）上。
fn now_of(fx: &Value) -> u64 {
    let day = 1_800_000_000 - 1_800_000_000 % 86_400;
    day + fx["clock"].as_u64().expect("clock") * 60
}

/// 夹具的一个号 ⇒ 事实：5 小时 · 7 天两窗都在计时；用满的那一窗被拒到它重置；`refusedMin` ⇒ 被拒到那一刻。
fn acct(id: &str, a: &Value, now: u64) -> Acct {
    let win = |key: &str, used: f64, resets: u64| Win {
        used,
        resets: Some(resets),
        state: WinState::Open,
        ..Win::empty(key)
    };
    let (u5, u7) = (a["u5"].as_f64().expect("u5"), a["u7"].as_f64().expect("u7"));
    let r5 = now + a["r5"].as_u64().expect("r5") * 60;
    let r7 = now + a["r7h"].as_u64().expect("r7h") * 3_600;
    let refused_until = a["refusedMin"]
        .as_u64()
        .map(|m| now + m * 60)
        .or_else(|| (u5 >= 100.0).then_some(r5))
        .or_else(|| (u7 >= 100.0).then_some(r7));
    Acct {
        agent: AG.into(),
        id: id.into(),
        api: false,
        windows: BTreeMap::from([
            ("5h".into(), win("5h", u5, r5)),
            ("7d".into(), win("7d", u7, r7)),
        ]),
        refused_until,
        barred: None,
        read_at: Some(now - 60),
        past: Past::default(),
    }
}

struct Fake {
    accts: Vec<Acct>,
}

impl Ground for Fake {
    fn accounts(&self, _: &str, _: &[String], _: &Value, _: u64) -> Vec<Acct> {
        self.accts.clone()
    }
    fn me(&self, _: &str, _: u64) -> Me {
        Me::default()
    }
    fn live(&self) -> BTreeSet<String> {
        BTreeSet::from(["s".to_string()])
    }
    fn once(&self, _: &str) -> bool {
        false
    }
    fn resumes_within(&self, _: &str) -> Option<u64> {
        None
    }
    fn warm(&self, _: &str, _: &[String], _: u64) {}
}

/// ★ 单人池对 14 份事实 × 两份设置，与单会话判法取号一致（停发 ⇔ `null`）。
#[test]
fn a_one_member_pool_picks_as_the_single_session_judge_did() {
    let fx: Value = serde_json::from_str(FIXTURE).expect("夹具是 JSON");
    let now = now_of(&fx);
    let file = script::parse(editor::SOURCE).expect("新建模板读得懂");
    let mut misses = Vec::new();
    let mut count = 0;
    for (name, v) in fx["variants"].as_object().expect("variants") {
        let mut copy = copy_of_file("editor", "e1", &file);
        copy.settings = v["settings"].clone();
        copy.tz = Some("UTC".into());
        for (f, want) in fx["facts"]
            .as_array()
            .expect("facts")
            .iter()
            .zip(v["single"].as_array().expect("single"))
        {
            let n = f["n"].as_u64().expect("n");
            assert_eq!(want["n"].as_u64(), Some(n), "夹具先后对齐");
            let current = f["current"].as_str().expect("current");
            let accts: Vec<Acct> = f["accounts"]
                .as_object()
                .expect("accounts")
                .iter()
                .map(|(id, a)| acct(id, a, now))
                .collect();
            let mut sorted = accts.clone();
            sorted.sort_by_key(|a| a.id[1..].parse::<u32>().expect("代号"));
            let home = test_home::scratch(&format!("own-pool-{name}-{n}"));
            let own = crate::platform::fs::Own::issue_data_at(&home);
            let tx: Nodes = tokio::sync::broadcast::channel(16).0;
            let store = Arc::new(RotationStore::with_nodes(None, tx.clone()));
            rotation::relay_change(&store, &own, |b| {
                b.sessions.insert(
                    "s".into(),
                    Session {
                        pool: Some(Join::Own(OwnPool {
                            copy: copy.clone(),
                            note: Default::default(),
                        })),
                        ..Session::fresh(AG, current, now - 600)
                    },
                );
            })
            .expect("账本");
            let pools = Pools::new(store, &tx);
            let got = pools.pick(
                &Fake { accts: sorted },
                &own,
                &Ask {
                    sid: "s",
                    agent: AG,
                    start: current,
                    rotate: true,
                    tried: &[],
                    now,
                },
            );
            let got = match got {
                Pick::Use(a) => Some(a),
                Pick::Hold { .. } => None,
            };
            let want = want["pick"].as_str().map(str::to_string);
            if got != want {
                misses.push(format!(
                    "{name} F{n}（在 {current}）：单人池 {got:?} · 单会话判法 {want:?}"
                ));
            }
            count += 1;
            let _ = std::fs::remove_dir_all(&home);
        }
    }
    assert_eq!(count, 28, "两份设置 × 14 份事实");
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}
