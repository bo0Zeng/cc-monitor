//! 清理器（`own_sweep`）的判据：临时家里照保留格删；此刻由判据给（按文件的修改时刻往后推，不拿墙钟比）。

use super::*;
use relay_route_core::{DAY_MS, SESSION_FILES_KEPT_MS};
use std::path::Path;

/// 一份文件最后一次写在哪一刻（毫秒）。
fn written_at(p: &Path) -> u64 {
    let t = std::fs::metadata(p).unwrap().modified().unwrap();
    u64::try_from(t.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()).unwrap()
}

fn put(p: &Path) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b"{}").unwrap();
}

/// ★ 按会话的那几样：活着的不删；没过保留期的不删；过了的删；同一层里另有声明的（`on.json`）· 拆不出 sid 的名字不碰。
#[test]
fn per_session_files_go_only_when_the_session_is_gone_and_the_keep_has_passed() {
    let base = test_home::scratch("sweep-sessions");
    let own = Own::issue_at(&base);
    let home = base.join(".cc-monitor");
    let queue = home.join("session-queue");
    let (live_q, dead_q) = (queue.join("live1.json"), queue.join("dead1.json"));
    let tr = home.join("translate");
    let (dead_tr, on) = (tr.join("dead2.json"), tr.join("on.json"));
    let bus = home.join("cc-bus");
    let (dead_bus, state, side) = (
        bus.join("dead3.jsonl"),
        bus.join("state.json"),
        bus.join("x.jsonl.tmp"),
    );
    for p in [&live_q, &dead_q, &dead_tr, &on, &dead_bus, &state, &side] {
        put(p);
    }
    let t0 = written_at(&dead_q);
    let live: BTreeSet<String> = ["live1".to_string()].into_iter().collect();
    // 没过保留期：一份都不删。
    assert!(sweep(&own, &live, t0 + SESSION_FILES_KEPT_MS - DAY_MS).is_empty());
    // 过了：结束了的那几份删，别的留。
    let mut gone = sweep(&own, &live, t0 + SESSION_FILES_KEPT_MS + DAY_MS);
    gone.sort();
    let mut want = vec![dead_q.clone(), dead_tr.clone()];
    want.sort();
    assert_eq!(gone, want);
    // cc-bus 收件箱不按会话清（名字不全是会话 id、读到哪记在 state.json 里，归它自己的清法）。
    for p in [&live_q, &on, &state, &side, &dead_bus] {
        assert!(p.exists(), "{} 不该删", p.display());
    }
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 盖旧版前留的原文：低于下限的删；留够 `KEPT_OLDER_MS` 的删；别的 · 不是这一行的名字留着。
#[test]
fn kept_older_copies_go_below_the_floor_or_after_the_keep() {
    let base = test_home::scratch("sweep-older");
    let own = Own::issue_at(&base);
    let home = base.join(".cc-monitor");
    // 血缘：版本 2、下限 1 ⇒ v1 留到期满；轮换：下限 4 ⇒ v3 低于下限、当场删。
    let (lineage_v1, rotation_v3, rotation_v5, stray) = (
        home.join("lineage.json.v1"),
        home.join("rotation.json.v3"),
        home.join("rotation.json.v5"),
        home.join("nobody.json.v1"),
    );
    for p in [&lineage_v1, &rotation_v3, &rotation_v5, &stray] {
        put(p);
    }
    // 此刻从最晚写下的那一份算起（几份写下的时刻差几毫秒）。
    let t0 = [&lineage_v1, &rotation_v5]
        .map(|p| written_at(p))
        .into_iter()
        .max()
        .unwrap();
    let none = BTreeSet::new();
    assert_eq!(sweep(&own, &none, t0), vec![rotation_v3.clone()]);
    assert!(lineage_v1.exists() && rotation_v5.exists());
    let mut gone = sweep(&own, &none, t0 + KEPT_OLDER_MS);
    gone.sort();
    let mut want = vec![lineage_v1.clone(), rotation_v5.clone()];
    want.sort();
    assert_eq!(gone, want);
    assert!(stray.exists(), "不是声明里那一行的不碰");
    std::fs::remove_dir_all(&base).ok();
}
