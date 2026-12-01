//! 节点程序归调度（不归项目的环境声明）：连那台用 `<根>/state/devsched-node-<协议指纹>`；本机没记过推过这一构建（`<协议指纹>-<程序摘要>`，`devsched_wire::build`）⇒
//! 先把本机的节点程序（调度程序旁边的 `devsched-node`）经 rsync 送过去。协议指纹不同的各是各的文件；构建不同的锁与套接字各是各的（节点那头），
//! 一台上并存；旧的没人再连就自己退。hello 等不到 ⇒ 这一构建推过的记录作废（`Connector::forget`），下一趟重推。

use std::path::{Path, PathBuf};

use crate::config::{Host, Way};
use crate::dispatch::SyncError;
use crate::queue::State;
use crate::sync::Runner;

/// 那台上这一版节点程序的路径。
pub fn remote_node(base: &str) -> String {
    format!("{base}/state/devsched-node-{}", devsched_wire::proto())
}

/// 本机的节点程序：调度程序旁边的 `devsched-node`（`DEVSCHED_NODE` 指了就用它）。
pub fn local_node(vars: &crate::plan::Vars) -> PathBuf {
    if let Some(p) = vars.get("DEVSCHED_NODE").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("devsched-node")))
        .unwrap_or_else(|| PathBuf::from("devsched-node"))
}

/// 起本机那一份 `--version`，读它的协议指纹（`devsched-node <版本> proto <指纹>`）。
pub fn proto_of(node: &Path) -> Result<String, String> {
    let o = std::process::Command::new(node)
        .arg("--version")
        .output()
        .map_err(|e| format!("无法启动 {}：{e}", node.display()))?;
    let s = String::from_utf8_lossy(&o.stdout);
    let mut w = s.split_whitespace();
    w.find(|x| *x == "proto")
        .and(w.next())
        .map(str::to_string)
        .ok_or_else(|| format!("{} 未报告协议指纹：{}", node.display(), s.trim()))
}

/// 本机那一份节点程序的构建：`<协议指纹>-<程序文件整份摘要前 8 位>`（节点起来时照同一个算法摘自己）。读不了 ⇒ 说为什么。
pub fn build_of(node: &Path) -> Result<String, String> {
    let b = std::fs::read(node).map_err(|e| format!("无法读取 {}：{e}", node.display()))?;
    Ok(devsched_wire::build(&b))
}

/// 这一构建没推过那台 ⇒ 推过去（核过本机那一份跟调度是同一协议指纹）、记下；推过 ⇒ 什么都不做。
/// 没成分两边：本机这边（没写 `base=` · 本机节点程序读不了 · 起不了 · 协议指纹不同）· 那台那边（rsync 的码照送源码那一份分）。
/// 成了返回这一趟认的构建（本机那一行 ⇒ None），连接器拿它作废 · 照记，不再另摘。
pub fn ensure(
    host: &Host,
    state: &State,
    runner: &dyn Runner,
    node: &Path,
) -> Result<Option<String>, SyncError> {
    let proto = devsched_wire::proto();
    let Way::Ssh(dest) = &host.way else {
        return Ok(None);
    };
    let build = build_of(node).map_err(SyncError::Local)?;
    if state.pushed(&host.name, &build) {
        return Ok(Some(build));
    }
    let base = host.base().map_err(SyncError::Local)?;
    let local = proto_of(node).map_err(SyncError::Local)?;
    if local != proto {
        return Err(SyncError::Local(format!(
            "本机的节点程序 {} 是另一个版本（协议 {local}，调度端是 {proto}）：不推送",
            node.display()
        )));
    }
    let argv: Vec<String> = vec![
        "rsync".into(),
        "-c".into(),
        "-p".into(),
        // 先在那台查根（以 0700 建好 `<根>/state`；别人抢建的根不推），过了才 exec rsync
        format!(
            "--rsync-path={}",
            devsched_wire::guard::wrap(true, host.own(), base, "rsync")
        ),
        format!("--timeout={}", crate::sync::RSYNC_IO_TIMEOUT),
        "-e".into(),
        runner.ssh(),
        node.display().to_string(),
        format!("{dest}:{}", remote_node(base)),
    ];
    match runner.run_within(&argv, crate::sync::RSYNC_WALL) {
        // 推的是本机一份文件：24（推的时候它没了）不算成，算本机这边
        Ok(0) => {
            state.set_pushed(&host.name, &build);
            Ok(Some(build))
        }
        Ok(24) => Err(SyncError::Local(
            "rsync 退 24（推送时本机的节点程序已不存在）".into(),
        )),
        r => crate::sync::rsync_outcome(r).map(|_| None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HostTable;
    use std::sync::Mutex;

    struct Rec(Mutex<Vec<Vec<String>>>, i32);
    impl Runner for Rec {
        fn run(&self, argv: &[String]) -> std::io::Result<i32> {
            self.0.lock().unwrap().push(argv.to_vec());
            Ok(self.1)
        }
        fn ssh(&self) -> String {
            "ssh -x".into()
        }
    }

    fn fake_node(dir: &Path, proto: &str) -> PathBuf {
        let p = dir.join("devsched-node");
        crate::testkit::write_exe(
            &p,
            &format!("#!/bin/sh\necho devsched-node 9 proto {proto}\n"),
        );
        p
    }

    #[test]
    fn pushes_once_per_version_and_again_after_forget() {
        let t = crate::testkit::TempDir::new("push");
        let st = State::new(t.path().join("st"));
        let hosts = HostTable::parse("a 1 ssh:a-dest base=/srv/ds\n");
        let h = &hosts.hosts[0];
        let node = fake_node(t.path(), devsched_wire::proto());
        let r = Rec(Mutex::new(vec![]), 0);
        ensure(h, &st, &r, &node).unwrap();
        ensure(h, &st, &r, &node).unwrap();
        let runs = r.0.lock().unwrap().clone();
        assert_eq!(runs.len(), 1, "推过就不再推：{runs:?}");
        let a = &runs[0];
        assert_eq!(a[0], "rsync");
        assert!(
            a.contains(&format!(
                "--rsync-path={}",
                devsched_wire::guard::wrap(true, false, "/srv/ds", "rsync")
            )),
            "{a:?}"
        );
        assert_eq!(
            a.last().unwrap(),
            &format!(
                "a-dest:/srv/ds/state/devsched-node-{}",
                devsched_wire::proto()
            )
        );
        st.forget_pushed("a", &build_of(&node).unwrap());
        ensure(h, &st, &r, &node).unwrap();
        assert_eq!(r.0.lock().unwrap().len(), 2, "hello 不到之后重推");
        // `trust=own` 的台：查根带 `o`
        let own = HostTable::parse("o 1 ssh:o-dest base=/srv/ds trust=own\n");
        ensure(&own.hosts[0], &st, &r, &node).unwrap();
        let runs = r.0.lock().unwrap().clone();
        assert!(
            runs[2].contains(&format!(
                "--rsync-path={}",
                devsched_wire::guard::wrap(true, true, "/srv/ds", "rsync")
            )),
            "{:?}",
            runs[2]
        );
    }

    /// 同一台、同协议指纹：本机节点程序内容变了（只改节点的修复）⇒ 再推一回；没变 ⇒ 不推。
    #[test]
    fn pushes_again_when_the_node_program_changes() {
        let t = crate::testkit::TempDir::new("push4");
        let st = State::new(t.path().join("st"));
        let hosts = HostTable::parse("a 1 ssh:a-dest base=/srv/ds\n");
        let h = &hosts.hosts[0];
        let node = fake_node(t.path(), devsched_wire::proto());
        let r = Rec(Mutex::new(vec![]), 0);
        ensure(h, &st, &r, &node).unwrap();
        ensure(h, &st, &r, &node).unwrap();
        assert_eq!(r.0.lock().unwrap().len(), 1);
        let body = std::fs::read_to_string(&node).unwrap();
        crate::testkit::write_exe(&node, &format!("{body}# 改了节点\n"));
        ensure(h, &st, &r, &node).unwrap();
        assert_eq!(r.0.lock().unwrap().len(), 2, "程序变了要再推");
        ensure(h, &st, &r, &node).unwrap();
        assert_eq!(r.0.lock().unwrap().len(), 2);
    }

    #[test]
    fn other_version_or_failed_rsync_is_not_recorded() {
        let t = crate::testkit::TempDir::new("push2");
        let st = State::new(t.path().join("st"));
        let hosts = HostTable::parse("a 1 ssh:a base=/srv/ds\n");
        let h = &hosts.hosts[0];
        let r = Rec(Mutex::new(vec![]), 0);
        let e = ensure(h, &st, &r, &fake_node(t.path(), "0000000000000000")).unwrap_err();
        assert!(
            matches!(&e, crate::dispatch::SyncError::Local(s) if s.contains("另一个版本")),
            "{e:?}"
        );
        assert!(r.0.lock().unwrap().is_empty(), "不一样的不推");
        let bad = Rec(Mutex::new(vec![]), 12);
        let node = fake_node(t.path(), devsched_wire::proto());
        assert!(ensure(h, &st, &bad, &node).is_err());
        assert!(!st.pushed("a", &build_of(&node).unwrap()), "没推成不记");
    }

    /// 推之前先查根：rsync-path 在本机 sh 里跑（`rsync` 换成留记号的假程序）——根是别人建的（`state/` 是链接）⇒ 不推；
    /// 根还不在 ⇒ 以 0700 建好、照推。
    #[test]
    fn pushes_only_into_a_root_that_is_ours_alone() {
        use std::os::unix::fs::PermissionsExt;
        let t = crate::testkit::TempDir::new("pushguard");
        let bin = t.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let mark = t.path().join("ran");
        crate::testkit::write_exe(
            &bin.join("rsync"),
            &format!("#!/bin/sh\ntouch '{}'\n", mark.display()),
        );
        let node = fake_node(t.path(), devsched_wire::proto());
        let run = |base: &Path| {
            let st = State::new(t.path().join("st"));
            let hosts = HostTable::parse(&format!("a 1 ssh:a base={}\n", base.display()));
            let r = Rec(Mutex::new(vec![]), 0);
            ensure(&hosts.hosts[0], &st, &r, &node).unwrap();
            let argv = r.0.lock().unwrap()[0].clone();
            let rp = argv
                .iter()
                .find_map(|a| a.strip_prefix("--rsync-path="))
                .unwrap()
                .to_string();
            st.forget_pushed("a", &build_of(&node).unwrap());
            std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("{rp} --server"))
                .env(
                    "PATH",
                    format!(
                        "{}:{}",
                        bin.display(),
                        std::env::var("PATH").unwrap_or_default()
                    ),
                )
                .status()
                .unwrap()
                .code()
        };
        let bad = t.path().join("bad");
        std::fs::create_dir_all(t.path().join("elsewhere")).unwrap();
        std::fs::create_dir_all(&bad).unwrap();
        std::os::unix::fs::symlink(t.path().join("elsewhere"), bad.join("state")).unwrap();
        assert_ne!(run(&bad), Some(0));
        assert!(!mark.exists(), "别人的根不推");
        let fresh = t.path().join("fresh");
        assert_eq!(run(&fresh), Some(0));
        assert!(mark.exists(), "自己的根照推");
        let mode = std::fs::metadata(fresh.join("state"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700, "建出来的只给自己");
    }

    /// 推那一下 rsync 的结果照送源码那一份分：退 255（ssh 不通）· 超时 ⇒ 远端连接不成；退 1 · 本机节点程序不对 ⇒ 本机准备没成。
    #[test]
    fn failed_rsync_is_the_hosts_side() {
        use crate::dispatch::SyncError;
        let t = crate::testkit::TempDir::new("push3");
        let st = State::new(t.path().join("st"));
        let hosts = HostTable::parse("a 1 ssh:a base=/srv/ds\n");
        let h = &hosts.hosts[0];
        let node = fake_node(t.path(), devsched_wire::proto());
        let down = Rec(Mutex::new(vec![]), 255);
        assert!(
            matches!(ensure(h, &st, &down, &node), Err(SyncError::Remote(_))),
            "rsync 退 255 ⇒ 那台的"
        );
        let args = Rec(Mutex::new(vec![]), 1);
        assert!(
            matches!(ensure(h, &st, &args, &node), Err(SyncError::Local(_))),
            "rsync 退 1 ⇒ 本机这边"
        );
        std::fs::create_dir_all(t.path().join("x")).unwrap();
        let other = fake_node(&t.path().join("x"), "0000000000000000");
        assert!(
            matches!(ensure(h, &st, &down, &other), Err(SyncError::Local(_))),
            "本机节点程序不对 ⇒ 本机这边"
        );
    }
}
