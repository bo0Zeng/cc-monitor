//! 占号规矩两处一致：测试设施 `tests/scripts/xvfb-free.sh` 与产品的 `platform::x_display` · 屏挑号的起点。
//! 它 flock 的那份文件 == 占号锁路径；它挑号的号段上界 + 1 == 屏挑号的起点，下界在屏的号段之外。

const SCRIPT: &str = include_str!("../../scripts/xvfb-free.sh");

/// 脚本里 `exec 9> <锁>` 那一行的锁路径。
fn script_lock() -> &'static str {
    SCRIPT
        .lines()
        .find_map(|l| l.trim().strip_prefix("exec 9> "))
        .expect("脚本里有 `exec 9> <锁>` 那一行")
        .trim()
}

/// 脚本里 `seq <下> <上>` 那一段号段。
fn script_range() -> (u32, u32) {
    let at = SCRIPT.find("$(seq ").expect("脚本里有 `$(seq 下 上)`") + "$(seq ".len();
    let rest = &SCRIPT[at..];
    let mut it = rest
        .split(|c: char| c == ' ' || c == ')')
        .filter(|s| !s.is_empty());
    let lo = it.next().unwrap().parse().unwrap();
    let hi = it.next().unwrap().parse().unwrap();
    (lo, hi)
}

#[test]
fn the_test_rig_and_the_screen_take_the_same_claim_lock() {
    assert_eq!(script_lock(), crate::platform::x_display::CLAIM_LOCK);
}

#[test]
fn the_screen_numbers_start_right_after_the_test_rig_range() {
    let (lo, hi) = script_range();
    assert_eq!(
        hi + 1,
        crate::run::FIRST_DISPLAY,
        "测试的号段上界之后就是屏的起点"
    );
    assert!(
        lo < crate::run::FIRST_DISPLAY,
        "测试的号段整个在屏的号段之外"
    );
}
