//! 本机那一支：在原树原目录、一个进程组里起，命令照原样，替作业设的只有 `DEVSCHED_JOB` 与申请的核数 `DEVSCHED_CPUS`（与项目配置 `set`）。
//! 跑着每 2 秒量本机可用内存 · 内存压力 · 盘剩余 · io 压力，喂主机表本机那一行合好的收场触发（判定同节点，收场核心的 `Watch`）：
//! 判到 `shed` ⇒ 整组停掉、回队里（本机那一行只许 `shed`，见 `Host::check`）。

use crate::config::Host;
use crate::dispatch::{trip_limit, LocalOutcome, LocalRun};
use crate::gate::local_facts;
use crate::plan::Plan;
use devsched_wire::Facts;
use life_core::{Level, Sample, Watch};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

/// 本机的资源事实折成收场触发的样本（帧的单位：MiB · 百分数）。
fn sample(f: &Facts) -> Sample {
    Sample {
        mem_mib: f.mem,
        psi: f.psi,
        disk_mib: f.disk,
        io: f.io,
        ..Default::default()
    }
}

/// 正在跑的那一组（收到 INT · TERM · HUP 时转给它）。
static GROUP: AtomicI32 = AtomicI32::new(0);

extern "C" fn forward(sig: libc::c_int) {
    let g = GROUP.load(Ordering::SeqCst);
    if g > 0 {
        // SAFETY: kill 是异步信号安全的
        unsafe {
            libc::kill(-g, sig);
        }
    }
}

/// 调度进程接的几个信号：INT · TERM · HUP（本机那一支转给作业那一组，远端那一支记下发 cancel）。
const HELD: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

/// 接住 INT · TERM · HUP 换成 `handler`，返回原来的处理（跑完照原样装回，[`release_signals`]）。
/// 原来是忽略的（`nohup` · 后台起的）照旧忽略、不装：先只读旧的处理再定，中间没有空窗。
pub(crate) fn hold_signals(handler: libc::sighandler_t) -> [libc::sighandler_t; 3] {
    HELD.map(|s| {
        // SAFETY: sigaction 只读（新的给空指针）；signal 装的处理函数只调异步信号安全的
        unsafe {
            let mut cur: libc::sigaction = std::mem::zeroed();
            libc::sigaction(s, std::ptr::null(), &mut cur);
            if cur.sa_sigaction == libc::SIG_IGN {
                libc::SIG_IGN
            } else {
                libc::signal(s, handler)
            }
        }
    })
}

/// 照原样装回 [`hold_signals`] 换下的处理。
pub(crate) fn release_signals(old: [libc::sighandler_t; 3]) {
    for (s, h) in HELD.iter().zip(old) {
        // SAFETY: 装回原来的处理
        unsafe {
            libc::signal(*s, h);
        }
    }
}

/// 装上转发，返回原来的处理（跑完照原样装回去）。
fn install_forwarding() -> [libc::sighandler_t; 3] {
    hold_signals(forward as *const () as libc::sighandler_t)
}

fn restore(old: [libc::sighandler_t; 3]) {
    release_signals(old)
}

/// 起不来：没有这个命令 · 不能执行是命令自己的错，照 shell 的写法退 127 · 126（说一句途中说明）；别的是本机准备不成。
fn spawn_error(prog: &str, e: std::io::Error) -> LocalOutcome {
    match e.kind() {
        std::io::ErrorKind::NotFound => {
            eprintln!("{} 没有这个命令：{prog}", crate::dispatch::NOTE);
            LocalOutcome::Exit(127)
        }
        std::io::ErrorKind::PermissionDenied => {
            eprintln!("{} 不能执行：{prog}", crate::dispatch::NOTE);
            LocalOutcome::Exit(126)
        }
        _ => LocalOutcome::CannotStart(format!("无法启动 {prog}：{e}")),
    }
}

/// 真的本机那一支。
pub struct RealLocal {
    pub check_every: Duration,
}

impl Default for RealLocal {
    fn default() -> Self {
        RealLocal {
            check_every: Duration::from_secs(2),
        }
    }
}

impl LocalRun for RealLocal {
    fn run(&self, host: &Host, plan: &Plan, _slot: u32) -> LocalOutcome {
        let Some((prog, args)) = plan.argv.split_first() else {
            return LocalOutcome::CannotStart("命令是空的".into());
        };
        if !plan.cwd.is_dir() {
            return LocalOutcome::CannotStart(format!(
                "启动命令的目录已不存在：{}",
                plan.cwd.display()
            ));
        }
        // 先装转发再起（起之后、装上之前来的信号，devsched 会按默认死掉、把子进程留成孤儿）
        let old = install_forwarding();
        let forced = plan
            .project
            .as_ref()
            .map(crate::env::forced)
            .unwrap_or_default();
        let mut cmd = Command::new(prog);
        // 本机那一行写了 `nice` ⇒ 作业照它降优先级（同远端作业帧的 nice），在子进程 exec 之前设
        if let Some(n) = host.num("nice") {
            let n = n.clamp(-20, 19) as libc::c_int;
            // SAFETY: fork 之后 exec 之前只调 setpriority（异步信号安全）
            unsafe {
                cmd.pre_exec(move || {
                    libc::setpriority(libc::PRIO_PROCESS, 0, n);
                    Ok(())
                });
            }
        }
        let mut child = match cmd
            .args(args)
            .env(
                devsched_wire::JOB_VAR,
                format!("local:{}", std::process::id()),
            )
            .envs(&forced)
            .envs(crate::env::granted(plan))
            .current_dir(&plan.cwd)
            .process_group(0)
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                restore(old);
                return spawn_error(prog, e);
            }
        };
        let pg = child.id() as i32;
        GROUP.store(pg, Ordering::SeqCst);
        let mut watch = Watch::new(host.on());
        let mut last = Instant::now();
        let started = Instant::now();
        let limit = trip_limit(host, plan);
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Ok(s),
                Ok(None) => {}
                Err(e) => break Err(e),
            }
            if started.elapsed() >= limit {
                // 整趟时限到：整组停掉（同远端）
                // SAFETY: 停掉我们起的那一组
                unsafe {
                    libc::kill(-pg, libc::SIGKILL);
                }
                let _ = child.wait();
                GROUP.store(0, Ordering::SeqCst);
                restore(old);
                return LocalOutcome::Timeout(limit.as_secs());
            }
            if last.elapsed() >= self.check_every {
                last = Instant::now();
                let f = local_facts(&plan.root);
                if let Some(b) = watch
                    .observe(&sample(&f))
                    .filter(|b| b.level >= Level::Shed)
                {
                    // SAFETY: 停掉我们起的那一组
                    unsafe {
                        libc::kill(-pg, libc::SIGKILL);
                    }
                    let _ = child.wait();
                    GROUP.store(0, Ordering::SeqCst);
                    restore(old);
                    return LocalOutcome::Breach(devsched_wire::fired_words(&b));
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        GROUP.store(0, Ordering::SeqCst);
        restore(old);
        match status {
            Ok(s) => LocalOutcome::Exit(s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(0))),
            Err(e) => LocalOutcome::CannotStart(format!("无法等待作业：{e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::HostTable;
    use crate::testkit::{plan_in, TempDir};

    #[test]
    fn local_nice_from_the_host_line() {
        let t = TempDir::new("local-nice");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let host = HostTable::parse("l 1 local nice=19\n").hosts.remove(0);
        // /proc/self/stat 第 19 格是 nice；命令数组就是原命令
        let p = plan_in(
            t.path(),
            &["sh", "-c", "cut -d' ' -f19 /proc/$$/stat > nice"],
        );
        assert_eq!(
            RealLocal::default().run(&host, &p, 1),
            LocalOutcome::Exit(0)
        );
        let n = std::fs::read_to_string(t.path().join("nice")).unwrap();
        assert_eq!(n.trim(), "19");
    }

    #[test]
    fn runs_in_tree_with_callers_env_and_own_code() {
        let t = TempDir::new("local2");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let host = HostTable::parse("l 1 local\n").hosts.remove(0);
        // 作业看到的环境就是本进程的，另加调度设的那两个（这是一趟作业 · 申请的核数）
        let mut p = plan_in(
            t.path(),
            &["sh", "-c", "pwd > out; env | sort > env; exit 7"],
        );
        p.cpus = 3;
        assert_eq!(
            RealLocal::default().run(&host, &p, 1),
            LocalOutcome::Exit(7)
        );
        let pwd = std::fs::read_to_string(t.path().join("out")).unwrap();
        assert_eq!(
            std::fs::canonicalize(pwd.trim()).unwrap(),
            std::fs::canonicalize(t.path()).unwrap()
        );
        let env = std::fs::read_to_string(t.path().join("env")).unwrap();
        for (k, _) in std::env::vars() {
            assert!(env.contains(&format!("{k}=")), "{k} 没传下去");
        }
        // 调度只加「这是一趟作业」与「申请了几核」两个变量；别的 `DEVSCHED_` 起头的只有本进程本来就带着的
        let job = format!("{}=local:{}", devsched_wire::JOB_VAR, std::process::id());
        assert!(env.lines().any(|l| l == job), "作业的环境里没有 {job}");
        assert!(
            env.lines().any(|l| l == "DEVSCHED_CPUS=3"),
            "作业的环境里没有申请的核数"
        );
        for line in env.lines().filter(|l| {
            l.starts_with("DEVSCHED_")
                && !l.starts_with(devsched_wire::JOB_VAR)
                && !l.starts_with("DEVSCHED_CPUS=")
        }) {
            let (k, v) = line.split_once('=').unwrap();
            assert_eq!(
                std::env::var(k).ok().as_deref(),
                Some(v),
                "调度加了自己的变量 {k}"
            );
        }
    }

    #[test]
    fn project_set_forces_vars_locally_even_empty_ones() {
        let t = TempDir::new("local-set");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let host = HostTable::parse("l 1 local\n").hosts.remove(0);
        let mut p = plan_in(
            t.path(),
            &["sh", "-c", "printf '[%s]' \"${QW_WRAP-unset}\" > out"],
        );
        p.vars.insert("QW_WRAP".into(), "w".into());
        p.project
            .as_mut()
            .unwrap()
            .keys
            .insert("set".into(), "QW_WRAP=".into());
        assert_eq!(
            RealLocal::default().run(&host, &p, 1),
            LocalOutcome::Exit(0)
        );
        assert_eq!(
            std::fs::read_to_string(t.path().join("out")).unwrap(),
            "[]",
            "设成空、盖过调用方的，不是没设"
        );
    }

    #[test]
    fn missing_command_is_the_commands_own_127() {
        let t = TempDir::new("local3");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let host = HostTable::parse("l 1 local\n").hosts.remove(0);
        let p = plan_in(t.path(), &["/nonexistent/devsched-xyz"]);
        assert_eq!(
            RealLocal::default().run(&host, &p, 1),
            LocalOutcome::Exit(127)
        );
    }

    #[test]
    fn vanished_cwd_is_not_a_missing_command() {
        let t = TempDir::new("local6");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let host = HostTable::parse("l 1 local\n").hosts.remove(0);
        let p = plan_in(&t.path().join("gone"), &["true"]);
        assert!(matches!(
            RealLocal::default().run(&host, &p, 1),
            LocalOutcome::CannotStart(_)
        ));
    }

    #[test]
    fn signal_handlers_are_put_back_after_a_run() {
        let t = TempDir::new("local5");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let host = HostTable::parse("l 1 local\n").hosts.remove(0);
        let p = plan_in(t.path(), &["true"]);
        // SAFETY: 先定成忽略，跑完读回来看是不是还是忽略，再装回默认
        unsafe { libc::signal(libc::SIGHUP, libc::SIG_IGN) };
        assert_eq!(
            RealLocal::default().run(&host, &p, 1),
            LocalOutcome::Exit(0)
        );
        let after = unsafe { libc::signal(libc::SIGHUP, libc::SIG_DFL) };
        assert_eq!(after, libc::SIG_IGN, "跑完照原样装回去");
    }

    #[test]
    fn past_the_trip_limit_the_group_is_stopped() {
        let t = TempDir::new("local5");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let host = HostTable::parse("l 1 local timeout_s=1\n").hosts.remove(0);
        let p = plan_in(t.path(), &["sh", "-c", "sleep 30"]);
        let r = RealLocal {
            check_every: Duration::from_millis(50),
        }
        .run(&host, &p, 1);
        assert_eq!(r, LocalOutcome::Timeout(1));
    }

    #[test]
    fn breach_twice_stops_the_group() {
        let t = TempDir::new("local4");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // 停线定成不可能不撞（psi ≥ 0）
        let host = HostTable::parse("l 1 local on=psi>=0:shed\n")
            .hosts
            .remove(0);
        if local_facts(t.path()).psi.is_none() {
            return; // 这台量不到内存压力：判不了
        }
        let p = plan_in(t.path(), &["sh", "-c", "sleep 30"]);
        let r = RealLocal {
            check_every: Duration::from_millis(50),
        }
        .run(&host, &p, 1);
        assert!(matches!(r, LocalOutcome::Breach(_)), "{r:?}");
    }

    /// 本机那一行合好的触发：缺省的内存 · 盘线照留，写了的种类盖过；两次连着撞才算。
    #[test]
    fn local_triggers_merge_defaults_and_need_two_hits() {
        let host = HostTable::parse("l 1 local on=psi>=60:shed\n")
            .hosts
            .remove(0);
        let mut w = Watch::new(host.on());
        let ok = Facts {
            mem: Some(4096),
            psi: Some(10.0),
            disk: Some(100 * 1024),
            ..Default::default()
        };
        assert!(w.observe(&sample(&ok)).is_none());
        for low in [
            Facts {
                mem: Some(500),
                ..ok.clone()
            },
            Facts {
                psi: Some(60.0),
                ..ok.clone()
            },
            Facts {
                disk: Some(500),
                ..ok.clone()
            },
        ] {
            let mut w = Watch::new(host.on());
            assert!(w.observe(&sample(&low)).is_none(), "一次不算");
            assert!(w.observe(&sample(&low)).is_some(), "{low:?}");
        }
    }

    /// 本机那一支也量 io 压力、照 `on=io>=…:shed` 停：阈值定成不可能不撞（≥ 0）。
    #[test]
    fn io_breach_stops_the_local_group_too() {
        let t = TempDir::new("local-io");
        let _g = crate::testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if std::fs::read_to_string("/proc/pressure/io").is_err() {
            return; // 这台内核没开 PSI：判不了
        }
        assert!(local_facts(t.path()).io.is_some(), "本机量得到 io 压力");
        let host = HostTable::parse("l 1 local on=io>=0:shed\n")
            .hosts
            .remove(0);
        let p = plan_in(t.path(), &["sh", "-c", "sleep 30"]);
        let r = RealLocal {
            check_every: Duration::from_millis(50),
        }
        .run(&host, &p, 1);
        match r {
            LocalOutcome::Breach(why) => assert!(why.starts_with("io "), "{why}"),
            other => panic!("{other:?}"),
        }
    }
}
