//! 清理器：照声明表那一格保留（`relay_route_core::Retain`）删自家家里该删的那几份。不开定时器：常驻起来之后活会话表头一回发布跑一次，
//! 之后每次有会话离开活的再跑（`stream/entry.rs` 接 `history::live_table::on_left`）。
//!
//! - 一条会话一份的那几样（保留 `SessionEnded`，落点带 `<sid>`）：列它那一层，名字照落点那一形拆得出 sid、sid 不在活会话里、
//!   最后一次写早于保留期 ⇒ 删。拆不出 sid 的名字不碰（旁名 · 别的东西）。
//! - 状态的 JSON 行盖旧版前留的原文 `<名>.v<N>`（`own_state::Doc` 写的）：N 低于这一行的下限，或留下超过 `KEPT_OLDER_MS` ⇒ 删。
//! 删在那一层的锁里（写它的那几处也在这把锁里写）。家目录与数据目录两个根都看（同一处只看一次）；落点中间带 `<…>` 的那几层不列。

use crate::platform::fs::{Own, OwnPath, Ro};
use relay_route_core::{Format, Kind, Retain, Row, KEPT_OLDER_MS};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// 常驻进程装上的家（[`arm`]）：没装 ⇒ [`left`] 什么都不做。
static HOME: std::sync::OnceLock<Own> = std::sync::OnceLock::new();

/// 常驻起来那一下装上家（占着常驻的那一个进程；一次性 · stdio 不装）。先装的算。
pub fn arm(own: &Own) {
    if HOME.set(own.clone()).is_err() {
        tracing::debug!("own sweep already armed; keeping the first one");
    }
}

/// 活会话表那一声（头一回发布 · 有会话离开活的）：照装上的家删一趟，此刻取 `common::time`。
pub fn left(live: &BTreeSet<String>) {
    if let Some(own) = HOME.get() {
        let gone = sweep(own, live, crate::common::time::now_ms());
        if !gone.is_empty() {
            tracing::info!("清掉了 {} 份过了保留期的自家文件", gone.len());
        }
    }
}

/// 照保留格删一趟：`live` 是此刻活着的会话，`now_ms` 是此刻（毫秒）。回删了哪几份。
pub fn sweep(own: &Own, live: &BTreeSet<String>, now_ms: u64) -> Vec<PathBuf> {
    let mut gone = Vec::new();
    for row in relay_route_core::own_files() {
        let keep_session = match row.retain {
            Retain::SessionEnded { ms } => Some(ms),
            _ => None,
        };
        let floor = match (row.kind(), row.format) {
            (Kind::State, Format::Json { floor, .. }) => Some(floor),
            _ => None,
        };
        if keep_session.is_none() && floor.is_none() {
            continue;
        }
        for dir in dirs_of(own, row) {
            let names = names_in(&dir);
            let mut doomed: Vec<&String> = Vec::new();
            if let Some(ms) = keep_session {
                doomed.extend(names.iter().filter(|n| {
                    sid_of(file_pattern(row), n).is_some_and(|s| !live.contains(s))
                        && !declared_beside(row, n)
                        && older_than(&dir, n, now_ms, ms)
                }));
            }
            if let Some(floor) = floor {
                doomed.extend(names.iter().filter(|n| {
                    kept_older(row, n).is_some_and(|found| {
                        found < floor || older_than(&dir, n, now_ms, KEPT_OLDER_MS)
                    })
                }));
            }
            doomed.sort();
            doomed.dedup();
            drop_all(own, &dir, &doomed, &mut gone);
        }
    }
    gone
}

/// 落点最后一段（一类多份的那几样是 `<sid>.json` 这一形）。
fn file_pattern(row: &Row) -> &'static str {
    relay_route_core::file_name_of(row.rel)
}

/// 这一行落在哪几层（家目录底下 · 数据目录底下，同一处只一份）。落点不在后端家那一层底下 · 中间几层带 `<…>` ⇒ 没有。
fn dirs_of(own: &Own, row: &Row) -> Vec<OwnPath> {
    let Some((dir, _)) = row.rel.rsplit_once('/') else {
        return vec![];
    };
    let Some(under) = dir.strip_prefix(Own::HOME_DIR_NAME) else {
        return vec![];
    };
    if dir.contains('<') || !(under.is_empty() || under.starts_with('/')) {
        return vec![];
    }
    let under = under.trim_start_matches('/');
    let data = if under.is_empty() {
        own.root()
    } else {
        own.path(under).ok()
    };
    let mut out: Vec<OwnPath> = Vec::new();
    for d in [own.at_home(dir).ok(), data].into_iter().flatten() {
        if !out.iter().any(|o| o.as_path() == d.as_path()) {
            out.push(d);
        }
    }
    out
}

/// 同一层里另有一行声明正好是这个名字（`translate/` 底下的 `on.json` · `lang.json` 也拆得出「sid」）⇒ 它不是按会话的那一份。
fn declared_beside(row: &Row, name: &str) -> bool {
    let Some((dir, _)) = row.rel.rsplit_once('/') else {
        return false;
    };
    relay_route_core::own_files().iter().any(|r| {
        r.rel
            .strip_prefix(dir)
            .and_then(|rest| rest.strip_prefix('/'))
            == Some(name)
    })
}

/// 名字照落点那一形（带 `<sid>`）拆出 sid；拆不出 · 拆出来带分隔符或点 ⇒ `None`。
fn sid_of<'a>(pattern: &str, name: &'a str) -> Option<&'a str> {
    let (head, tail) = pattern.split_once("<sid>")?;
    let sid = name.strip_prefix(head)?.strip_suffix(tail)?;
    (!sid.is_empty() && !sid.contains(['/', '\\', '.'])).then_some(sid)
}

/// `name` 是不是这一行盖旧版前留的原文（`<落点名>.v<N>`，一类多份的照那一形）：是 ⇒ 盘上那一版 N。
fn kept_older(row: &Row, name: &str) -> Option<u32> {
    let (stem, v) = name.rsplit_once(".v")?;
    let found = v.parse::<u32>().ok()?;
    let pattern = file_pattern(row);
    let ours = if pattern.contains("<sid>") {
        sid_of(pattern, stem).is_some()
    } else {
        stem == pattern
    };
    ours.then_some(found)
}

/// 那一层里的这一份最后一次写离此刻有没有 `ms` 那么久；问不到（不在 · 不是常规文件 · 没有修改时刻）⇒ 否（不删）。
fn older_than(dir: &OwnPath, name: &str, now_ms: u64, ms: u64) -> bool {
    let Ok(at) = dir.join(name) else {
        return false;
    };
    let Some(m) = Ro::metadata(at.as_path()).ok().filter(|m| m.is_file()) else {
        return false;
    };
    let Some(t) = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
    else {
        return false;
    };
    now_ms.saturating_sub(u64::try_from(t.as_millis()).unwrap_or(u64::MAX)) >= ms
}

/// 那一层里的名字（列不出 ⇒ 空）。
fn names_in(dir: &OwnPath) -> Vec<String> {
    let Ok(rd) = Ro::read_dir(dir.as_path()) else {
        return vec![];
    };
    rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect()
}

/// 在那一层的锁里删这几份（拿不到锁 · 删不掉只记一行日志）。
fn drop_all(own: &Own, dir: &OwnPath, names: &[&String], gone: &mut Vec<PathBuf>) {
    if names.is_empty() {
        return;
    }
    let _held = match own.lock(dir) {
        Ok(h) => h,
        Err(e) => {
            tracing::debug!("{} not swept: {}", dir.as_path().display(), e.logged());
            return;
        }
    };
    for n in names {
        let Ok(p) = dir.join(n) else { continue };
        match own.delete_file(&p) {
            Ok(()) => gone.push(p.as_path().to_path_buf()),
            Err(e) => tracing::debug!("{} not swept: {e}", p.as_path().display()),
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/common/own_sweep_tests.rs"]
mod tests;
