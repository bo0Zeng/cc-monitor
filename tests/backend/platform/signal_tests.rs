use super::*;

/// 停进程那几步没做成：句子只带原因词，系统原话另带（不上句子）。
#[test]
fn a_failed_stop_step_says_a_reason_word_and_keeps_the_os_words_aside() {
    let s = said_with(
        std::io::ErrorKind::PermissionDenied,
        "Operation not permitted (os error 1)",
        |why| copy_core::copy_text("beStop.signal.failed", &[("sig", "9"), ("why", why)]),
    );
    assert_eq!(
        s.said,
        copy_core::copy_text(
            "beStop.signal.failed",
            &[
                ("sig", "9"),
                (
                    "why",
                    &copy_core::io_reason(std::io::ErrorKind::PermissionDenied)
                )
            ]
        )
    );
    assert!(!s.said.contains("os error"), "{}", s.said);
    assert_eq!(
        s.raw.as_deref(),
        Some("Operation not permitted (os error 1)")
    );
}

/// 没有 pidfd 的内核（早于 5.3）：`pidfd_open` 回 `ENOSYS`。
#[cfg(target_os = "linux")]
fn no_pidfd(_pid: u32) -> std::io::Result<std::os::fd::OwnedFd> {
    Err(std::io::Error::from_raw_os_error(libc::ENOSYS))
}

/// 起一个脱离出去的真进程（同常驻：起它的那一层先退，退了由 init 收尸），回它的 pid。
#[cfg(target_os = "linux")]
fn detached_sleeper() -> u32 {
    let script = "sleep 30 >/dev/null 2>&1 </dev/null & echo $!";
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .output()
        .expect("起 sh");
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("sh 回的 pid")
}

/// 判据收场：没停掉的别留在机器上。
#[cfg(target_os = "linux")]
fn reap(pid: u32) {
    // SAFETY：kill(2)，pid 是本判据刚起的那一个。
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGKILL);
    }
}

/// 没有 pidfd（`pidfd_open` 回 `ENOSYS`）⇒ 接到收场核心的按 pid 停：拿得到把手、请它收尾、期限内报退了。
/// 按 pid 那一形自己的几条（强杀 · pid 换了人不打 · 不在没有把手 · 僵尸算退了）住 life-core 的 `stop` 判据。
#[cfg(target_os = "linux")]
#[test]
fn without_pidfd_falls_back_to_the_by_pid_stop() {
    let pid = detached_sleeper();
    let t = stoppable_by(pid, no_pidfd)
        .expect("没有 pidfd 也拿得到把手")
        .expect("进程在");
    t.ask_to_finish().expect("SIGTERM 发得出去");
    let gone = t.exited_within(5_000).expect("等得了");
    reap(pid);
    assert!(gone, "请它收尾之后 5 秒内该看到它退了");
}
