//! 起控制模式客户端那一下（attach）带期限（`control/sessions/terminals/terminal_follow.rs` 的 `open_client`）的判据：
//! 真 tmux、隔离 socket（显式 `-S`，清掉 `$TMUX` · `$TMUX_PANE`），不碰默认 server。
//!
//! | 性质 | 判据 |
//! |---|---|
//! | server 停住 ⇒ 起控制模式客户端（版本闸之后那一截）不早于 `TMUX_WITHIN` 回 `child_timed_out`（不挂死）；第一个超时的还没收完时再起一个也按期回 | `a_stopped_server_times_the_attach_out_and_the_next_one_too` |
//! | server 放开 ⇒ 超时的那几个客户端自己退（不杀）；之后照常接上 | 同上 |
use super::*;
use std::process::Command;
use std::time::{Duration, Instant};

struct Iso {
    sock: std::path::PathBuf,
}

impl Iso {
    fn new(tag: &str) -> Iso {
        let dir = std::env::temp_dir().join(format!("ccm-attach-{}-{tag}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        Iso {
            sock: dir.join("s"),
        }
    }
    fn tmux(&self, args: &[&str]) -> std::process::Output {
        Command::new("tmux")
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .arg("-S")
            .arg(&self.sock)
            .args(args)
            .output()
            .expect("tmux 不可执行 —— 本测试要求环境有 tmux")
    }
    fn session(&self, name: &str) {
        let o = self.tmux(&[
            "-f",
            "/dev/null",
            "new-session",
            "-d",
            "-x",
            "80",
            "-y",
            "10",
            "-s",
            name,
            "cat",
        ]);
        assert!(
            o.status.success(),
            "建会话失败：{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    fn pid(&self) -> String {
        let o = self.tmux(&["display-message", "-p", "#{pid}"]);
        let pid = String::from_utf8_lossy(&o.stdout).trim().to_string();
        assert!(
            !pid.is_empty() && pid.chars().all(|c| c.is_ascii_digit()),
            "取不到 server 的 pid：{pid:?}"
        );
        pid
    }
    fn signal(pid: &str, sig: &str) {
        let ok = Command::new("kill")
            .args([sig, pid])
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "kill {sig} {pid} 没成");
    }
    /// 此刻连在这台 tmux 上的客户端里有几个是控制模式的。
    fn control_clients(&self) -> usize {
        let o = self.tmux(&["list-clients", "-F", "#{client_control_mode}"]);
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| l.trim() == "1")
            .count()
    }
}

/// 收那台隔离 server：判据半路红了时它可能还停着（停着的 server 问不了 pid），pid 由判据起头取好交进来；先放开再停。
struct Reap<'a>(&'a Iso, String);

impl Drop for Reap<'_> {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-CONT", &self.1]).status();
        let _ = Command::new("kill").arg(&self.1).status();
        let _ = std::fs::remove_dir_all(self.0.sock.parent().unwrap());
    }
}

/// 有界等待（夹具侧）：条件成立，至多等全仓那个兜底。
fn eventually(mut f: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + guard_core::wall::CEILING;
    while Instant::now() < until {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f()
}

/// 在另一条线程上起一个控制模式客户端（过了版本闸之后那一截 `attach_client`：版本那一问照 server 答，停住的 server 在那一问就超时了，
/// 卡在 attach 上的是「问版本时还活着、attach 时卡住」那一种）；起好的照收掉跟随那样收（[`detach`]）。
/// 回它的结局（码）与用了多久；到了兜底还没回 ⇒ 红。
fn open_elsewhere(iso: &Iso, session: &str) -> (Result<(), Option<String>>, Duration) {
    let sock = iso.sock.to_str().map(str::to_string);
    let session = session.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    let at = Instant::now();
    std::thread::spawn(move || {
        let r = attach_client(sock.as_deref(), &session)
            .map(|(proc, out)| {
                let (etx, erx) = std::sync::mpsc::channel();
                spawn_reader(
                    out,
                    None,
                    etx,
                    Arc::new(AtomicBool::new(false)),
                    landed::Landed::new(),
                );
                detach(proc, &erx);
            })
            .map_err(|e| e.code);
        let _ = tx.send(r);
    });
    let r = rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("attach 没带期限：server 停着，起看屏客户端那一下一直不回");
    (r, at.elapsed())
}

#[test]
fn a_stopped_server_times_the_attach_out_and_the_next_one_too() {
    let iso = Iso::new("stopped");
    iso.session("a-cc");
    let pid = iso.pid();
    let _reap = Reap(&iso, pid.clone());
    let within = Duration::from_millis(crate::host::tmux::TMUX_WITHIN.as_ms());
    Iso::signal(&pid, "-STOP");
    let (first, took) = open_elsewhere(&iso, "a-cc");
    let (second, took2) = open_elsewhere(&iso, "a-cc");
    Iso::signal(&pid, "-CONT");
    let timed_out = Err(Some(crate::platform::child::TIMED_OUT.to_string()));
    assert_eq!(first, timed_out, "server 停着 ⇒ 回超时");
    assert!(took >= within, "不早于 TMUX_WITHIN 放弃：{took:?}");
    assert_eq!(
        second, timed_out,
        "第一个还没收完时再起一个 ⇒ 等起落票也按期回超时"
    );
    assert!(took2 >= within, "{took2:?}");
    assert!(
        eventually(|| iso.control_clients() == 0),
        "server 放开之后，超时的那几个客户端没自己退"
    );
    let (again, _) = open_elsewhere(&iso, "a-cc");
    assert_eq!(again, Ok(()), "server 放开之后照常接上");
    assert!(
        eventually(|| iso.control_clients() == 0),
        "放手之后控制模式客户端还连着"
    );
}
