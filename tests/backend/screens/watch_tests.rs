//! 屏没了，操作者跟着停（不要真 X、不起真会话）。替身屏进程是这个测试二进制自己起的子进程（[`screen_holder`]）：
//! 占家、写事实、记一个操作者，攥着家的锁直到标准输入关上；关上 ⇒ 自己收场（`Home::clear`），被 SIGKILL ⇒ 没收场就没了。
//! 锁只由子进程攥：本进程开的锁描述会被同进程别的判据 fork 带走。停会话换成记账的替身，停到的 sid 送进通道。

use super::*;
use backend_screens::home::{Facts, Home};
use std::io::{BufRead as _, Read as _};
use std::sync::mpsc;

const SID: &str = "11111111-2222-3333-4444-555555555555";
const OTHER: &str = "99999999-2222-3333-4444-555555555555";
const SKILL: &[(&str, &[u8])] = &[("SKILL.md", b"---\nname: ccm-screens\n---\nbody\n")];
/// 等常驻那条线程停到的兜底（拿锁是内核叫醒，正常远到不了）。
const WITHIN: std::time::Duration = guard_core::wall::CEILING;
/// 子进程那一半认的标记：`<数据目录>\n<屏名>`。
const HOLDER: &str = "CCM_SCREEN_HOLDER";
/// 子进程占好家、记好操作者之后印的那一句。
const HELD: &str = "ccm-screen-holder: held";

fn own_at(data: &str) -> Own {
    let d = data.to_string();
    Own::issue_with(&move |k| (k == "CCM_DATA_DIR").then(|| d.clone()))
}

fn sandbox(tag: &str) -> (Own, std::path::PathBuf) {
    let data = test_home::scratch(&format!("w{tag}"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    (own_at(&data.to_string_lossy()), data)
}

/// 记一个操作者（sid ＝ `sid`），起会话那一下换成直接回它。
fn record_operator(own: &Own, id: &str, sid: &str) {
    task::start_operator(
        own,
        id,
        None,
        5,
        ("ccm-screens", SKILL),
        |_| Ok(sid.to_string()),
        |_| panic!("记得下，不停"),
        |_| panic!("起成了，不收屏"),
    )
    .unwrap();
}

/// 替身屏进程那一半：只由 [`Screen::open`] 在子进程里起（带着标记）。
#[test]
#[ignore = "替身屏进程：只由本份判据在子进程里起"]
fn screen_holder() {
    let Ok(v) = std::env::var(HOLDER) else {
        return;
    };
    let (data, id) = v.split_once('\n').expect("标记");
    let own = own_at(data);
    let home = Home::claim(&own, id).expect("占家");
    home.write_facts(&Facts {
        id: id.into(),
        display: 997,
        width: 100,
        height: 100,
        pid: std::process::id(),
        opened_ms: 1,
        ..Facts::default()
    })
    .expect("写事实");
    record_operator(&own, id, SID);
    // libtest 带 `--nocapture` 时先印「test <名> ... 」不换行，这一句接在它后面 ⇒ 那一头按「含」认。
    println!("{HELD}");
    std::io::Read::read_to_end(&mut std::io::stdin(), &mut Vec::new()).expect("读 stdin");
    home.clear();
}

/// 替身屏进程。
struct Screen {
    child: std::process::Child,
    out: std::io::BufReader<std::process::ChildStdout>,
}

impl Screen {
    /// 起替身、等它说占好了才回。
    fn open(data: &std::path::Path, id: &str) -> Screen {
        let mut child = std::process::Command::new(std::env::current_exe().expect("测试二进制"))
            .args([
                "screens::watch::tests::screen_holder",
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(HOLDER, format!("{}\n{id}", data.display()))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("起替身屏进程");
        let mut out = std::io::BufReader::new(child.stdout.take().expect("子进程 stdout"));
        let held = out
            .by_ref()
            .lines()
            .any(|l| l.is_ok_and(|l| l.contains(HELD)));
        assert!(held, "替身屏进程没说占好就退了");
        Screen { child, out }
    }

    /// 自己收场：关 stdin、等它删家退出。
    fn close_itself(mut self) {
        drop(self.child.stdin.take());
        std::io::Read::read_to_end(&mut self.out, &mut Vec::new()).expect("读完子进程输出");
        assert!(self.child.wait().expect("等替身").success());
    }

    /// 没收场就没了：SIGKILL，家里的东西都留着。
    fn die(mut self) {
        self.child.kill().expect("杀替身");
        self.child.wait().expect("等替身");
    }
}

/// 停会话的替身：停到的 sid 送进通道（`fail` ⇒ 回失败）。
fn stops(fail: bool) -> (Stop, mpsc::Receiver<String>) {
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let stop: Stop = std::sync::Arc::new(move |sid: &str| {
        tx.lock().unwrap().send(sid.to_string()).unwrap();
        if fail {
            Err(Said::new("failed", "nope".to_string()))
        } else {
            Ok(())
        }
    });
    (stop, rx)
}

fn record(data: &std::path::Path, id: &str) -> std::path::PathBuf {
    data.join("screens").join(id).join("tasks/operator.json")
}

#[test]
fn a_screen_that_closes_itself_stops_its_operator_once() {
    let (own, data) = sandbox("self");
    let screen = Screen::open(&data, "w1");
    let (stop, rx) = stops(false);
    sweep(&own, &stop);
    assert!(rx.try_recv().is_err(), "屏还在 ⇒ 不停");
    screen.close_itself();
    assert_eq!(rx.recv_timeout(WITHIN).unwrap(), SID);
    // 再走一次「屏没了」：缓存那一条已摘 ⇒ 不再停。
    gone(&own, "w1", &stop);
    assert!(rx.try_recv().is_err(), "只停一次");
}

#[test]
fn a_screen_that_dies_without_closing_stops_its_operator_and_drops_the_record() {
    let (own, data) = sandbox("die");
    let screen = Screen::open(&data, "w2");
    let (stop, rx) = stops(false);
    sweep(&own, &stop);
    screen.die();
    assert_eq!(rx.recv_timeout(WITHIN).unwrap(), SID);
    // 停到之后才删（同一条线程接着做）：等那一份没了。
    for _ in guard_core::wall::rounds() {
        if !record(&data, "w2").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!record(&data, "w2").exists(), "停成了 ⇒ operator.json 删了");
}

#[test]
fn a_stale_home_with_an_operator_is_stopped_on_the_sweep() {
    let (own, data) = sandbox("stale");
    Screen::open(&data, "w3").die();
    let (stop, rx) = stops(false);
    sweep(&own, &stop);
    assert_eq!(rx.try_recv().unwrap(), SID, "扫那一下当场停");
    assert!(!record(&data, "w3").exists());
}

#[test]
fn after_screen_close_the_screen_going_does_not_stop_again() {
    let (own, data) = sandbox("close");
    let screen = Screen::open(&data, "w4");
    let (stop, rx) = stops(false);
    sweep(&own, &stop);
    task::stop_operator(&own, "w4", |sid| stop(sid));
    assert_eq!(rx.try_recv().unwrap(), SID);
    gone(&own, "w4", &stop);
    assert!(
        rx.try_recv().is_err(),
        "screen-close 收过了 ⇒ 屏没了那一下不再停"
    );
    screen.close_itself();
}

#[test]
fn a_stale_operator_that_cannot_be_stopped_is_tried_once_and_dropped() {
    let (own, data) = sandbox("fail");
    Screen::open(&data, "w5").die();
    let (stop, rx) = stops(true);
    sweep(&own, &stop);
    assert_eq!(rx.try_recv().unwrap(), SID);
    assert!(
        !record(&data, "w5").exists(),
        "屏已没了 ⇒ 停不成也删 operator.json（留着只会每扫一遍再停一次）"
    );
    sweep(&own, &stop);
    assert!(rx.try_recv().is_err(), "下一遍扫不再停");
}

#[test]
fn the_screen_going_stops_the_cached_operator_and_keeps_a_newer_record() {
    let (own, data) = sandbox("other");
    let screen = Screen::open(&data, "w6");
    let (stop, rx) = stops(false);
    sweep(&own, &stop);
    record_operator(&own, "w6", OTHER);
    gone(&own, "w6", &stop);
    assert_eq!(rx.try_recv().unwrap(), SID, "照常驻缓存停这块屏的那一个");
    assert!(
        record(&data, "w6").exists(),
        "operator.json 记的是别的 sid ⇒ 不删"
    );
    screen.close_itself();
}

#[test]
fn a_screen_opened_after_start_is_watched_too() {
    let (own, data) = sandbox("late");
    let (stop, rx) = stops(false);
    start(&own, stop);
    let screen = Screen::open(&data, "w7");
    // 等盯屏把它记进常驻缓存（照那一份的变化，不判用时）。
    // 看一眼就放回去：屏还开着，盯它的那条线程还在等锁，不会来摘。
    let remembered = || {
        let _turn = task::turn();
        let got = task::forget(&own, "w7");
        if let Some(op) = got.clone() {
            task::remember(&own, "w7", op);
        }
        got.is_some()
    };
    for _ in guard_core::wall::rounds() {
        if remembered() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(remembered(), "起来以后才开的屏没记进常驻缓存");
    screen.close_itself();
    assert_eq!(rx.recv_timeout(WITHIN).unwrap(), SID);
}

/// 常驻起来时那一下跑在运行时线程上：扫到陈旧的家要停会话（真的那一下经运行时句柄 `block_on`）也不能在这条线程上停。
#[tokio::test]
async fn starting_on_a_runtime_thread_stops_a_stale_operator_off_that_thread() {
    let (own, data) = sandbox("rt");
    Screen::open(&data, "w8").die();
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let rt = tokio::runtime::Handle::current();
    // 同真的那一下：进运行时上下文、阻塞等一个异步的结果（在运行时线程上调会 panic）。
    let stop: Stop = std::sync::Arc::new(move |sid: &str| {
        let _in = rt.enter();
        tokio::runtime::Handle::current().block_on(async {});
        tx.lock().unwrap().send(sid.to_string()).unwrap();
        Ok(())
    });
    start(&own, stop);
    assert_eq!(rx.recv_timeout(WITHIN).unwrap(), SID);
}
