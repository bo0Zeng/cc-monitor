//! 退避的数（两端同一份）：首次名义数在下界（真睡另带抖动） · 翻倍封顶 · 活过 30 s 才清零（只握上手不算）。
//! 挂在 `feed` 底下：退避是那个模块私有的，子模块看得见。
use super::*;

#[test]
fn the_backoff_climbs_from_the_floor_and_saturates_at_the_cap() {
    let mut b = RECONNECT_MIN;
    let mut seen = vec![b];
    for _ in 0..6 {
        b = next_backoff(b);
        seen.push(b);
    }
    let secs: Vec<u64> = seen.iter().map(Duration::as_secs).collect();
    assert_eq!(secs, vec![2, 4, 8, 16, 30, 30, 30]);
}

#[test]
fn only_a_link_that_lived_long_enough_resets_the_backoff() {
    assert_eq!(MIN_HEALTHY_UPTIME, Duration::from_secs(30));
    assert!(!should_reset_backoff(true, Duration::from_millis(900)));
    assert!(!should_reset_backoff(false, Duration::from_secs(300)));
    assert!(should_reset_backoff(true, MIN_HEALTHY_UPTIME));
}

/// 对端发完 hello 就死（每一轮都握上手、都活不过 30 s）：退避照样翻倍，不停在下界（握上手就把退避复位，会自激成不停的快速重连）。
/// 站住过的那一轮之后从下界来；［重新连接］也从下界来。
#[test]
fn a_backend_that_dies_after_hello_every_round_still_backs_off() {
    let mut b = Backoff::new();
    let mut waits = Vec::new();
    for _ in 0..5 {
        let healthy = should_reset_backoff(true, Duration::from_millis(500));
        waits.push(b.before_wait(healthy).as_secs());
        b.after_wait(false, healthy, true);
    }
    assert_eq!(waits, vec![2, 4, 8, 16, 30]);
    let healthy = should_reset_backoff(true, MIN_HEALTHY_UPTIME);
    assert_eq!(b.before_wait(healthy), RECONNECT_MIN);
    b.after_wait(false, healthy, true);
    assert_eq!(
        b.before_wait(false),
        RECONNECT_MIN,
        "站住过的那一轮之后，下一次断先等下界"
    );
    b.after_wait(false, false, true);
    assert_eq!(b.before_wait(false).as_secs(), 4);
    b.after_wait(true, false, true);
    assert_eq!(b.before_wait(false), RECONNECT_MIN, "叫醒过 ⇒ 从下界来");
}

/// 拨到期限都没回话（没够到那台）的那几轮：一直从下界来，不涨；够到了但没站住的那一轮之后照旧翻倍。
#[test]
fn rounds_that_never_reached_the_far_side_stay_at_the_floor() {
    assert_eq!(DIAL_WITHIN, Duration::from_secs(10));
    let mut b = Backoff::new();
    let mut waits = Vec::new();
    for _ in 0..5 {
        waits.push(b.before_wait(false).as_secs());
        b.after_wait(false, false, false);
    }
    assert_eq!(waits, vec![2, 2, 2, 2, 2]);
    b.after_wait(false, false, true);
    assert_eq!(
        b.before_wait(false).as_secs(),
        4,
        "够到了却没站住 ⇒ 照旧翻倍"
    );
}

/// 真睡多久 ＝ 名义数 × [0.5, 1)、不低于下界：取数定死（`spread` 的第二个参数），最小 ⇒ 下端，最大 ⇒ 刚不到名义数；
/// 名义数在下界以上、一半落在下界以下 ⇒ 抬回下界。
#[test]
fn the_sleep_spreads_the_nominal_wait_into_its_upper_half_but_not_below_the_floor() {
    assert_eq!(spread(RECONNECT_MAX, 0), RECONNECT_MAX / 2);
    let top = spread(RECONNECT_MAX, u64::MAX);
    assert!(
        top < RECONNECT_MAX && top > RECONNECT_MAX - Duration::from_millis(1),
        "取数最大 ⇒ 刚不到名义数：{top:?}"
    );
    let mid = spread(Duration::from_secs(16), 1 << 63);
    assert_eq!(mid, Duration::from_secs(12), "取数一半 ⇒ 名义数的四分之三");
    assert_eq!(
        spread(Duration::from_secs(3), 0),
        RECONNECT_MIN,
        "一半落在下界以下 ⇒ 抬回下界"
    );
}

/// 名义数在下界那一档只往上抖：睡 [下界, 下界 × 1.5)，取数最小 ⇒ 正好下界，一半 ⇒ 下界 × 1.25，最大 ⇒ 刚不到下界 × 1.5
/// （几端同时掉线，头一轮也不撞在同一刻；首次重连不比下界快）。
#[test]
fn the_floor_tier_jitters_upward_only() {
    let cap = RECONNECT_MIN * 3 / 2;
    assert_eq!(
        spread(RECONNECT_MIN, 0),
        RECONNECT_MIN,
        "取数最小 ⇒ 正好下界"
    );
    assert_eq!(
        spread(RECONNECT_MIN, 1 << 63),
        RECONNECT_MIN * 5 / 4,
        "取数一半 ⇒ 下界 × 1.25"
    );
    let top = spread(RECONNECT_MIN, u64::MAX);
    assert!(
        top < cap && top > cap - Duration::from_millis(1),
        "取数最大 ⇒ 刚不到下界 × 1.5：{top:?}"
    );
    let waits: Vec<Duration> = (0..64).map(|_| jitter(RECONNECT_MIN)).collect();
    assert!(
        waits.iter().all(|w| *w >= RECONNECT_MIN && *w < cap),
        "下界那一档有一轮落在 [下界, 下界 × 1.5) 外：{waits:?}"
    );
    assert!(
        waits.iter().any(|w| *w != waits[0]),
        "下界那一档六十四轮全一样：没在抖"
    );
}

/// 生产取数（标准库的散列种子）：名义数封顶时跑六十四轮，每轮都在 [名义数 × 0.5, 名义数) 里、不全相同
/// （几端一起掉线不照同一串数撞在同一刻重连）。重连循环睡的是带抖动的那一份。
#[test]
fn the_production_jitter_varies_and_stays_in_range() {
    let waits: Vec<Duration> = (0..64).map(|_| jitter(RECONNECT_MAX)).collect();
    assert!(
        waits
            .iter()
            .all(|w| *w >= RECONNECT_MAX / 2 && *w < RECONNECT_MAX),
        "有一轮落在区间外：{waits:?}"
    );
    assert!(
        waits.iter().any(|w| *w != waits[0]),
        "六十四轮全一样：没在抖"
    );
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let feed = std::fs::read_to_string(repo.join("src/comms/resident-client/feed.rs"))
        .unwrap_or_else(|e| panic!("读不了 feed.rs：{e}"));
    let code = guard_core::production_code(&feed);
    assert!(
        code.contains("let wait = jitter(backoff.before_wait(healthy));"),
        "重连循环睡的不是带抖动的那一份"
    );
}

/// 两端同一份阈值：退避的数只在本文件定义一次；用它的循环全仓只一条（`feed.rs`，退避是那个模块私有的），
/// 手机（嵌的 Rust 核心 `src/mobile/core-rs`）与桌面（本机后端 `control/feeds.rs`，各台的常驻流归它）都经本 crate 的 `Feed` 跑；Kotlin 那一侧一个退避的数都没有。
#[test]
fn both_ends_take_the_backoff_from_here() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let read = |rel: &str| {
        std::fs::read_to_string(repo.join(rel)).unwrap_or_else(|e| panic!("读不了 {rel}：{e}"))
    };
    let here = guard_core::production_code(&read("src/comms/resident-client/backoff.rs"));
    for name in [
        "RECONNECT_MIN",
        "RECONNECT_MAX",
        "MIN_HEALTHY_UPTIME",
        "DIAL_WITHIN",
        "HEARTBEAT_IDLE",
        "PING_WITHIN",
        "PING_CEIL",
    ] {
        assert_eq!(
            here.matches(&format!("pub const {name}: Duration")).count(),
            1,
            "{name} 在本 crate 里不是恰好定义一次"
        );
    }
    for (who, rel, step) in [
        // 本机后端把进展原样交给拨号核心（它每过一步调一次）。
        (
            "桌面",
            "src/backend/control/feeds.rs",
            ".open(req, tx, progress)",
        ),
        (
            "手机核心",
            "src/mobile/core-rs/rust/resident.rs",
            "progress.step()",
        ),
    ] {
        let src = guard_core::production_code(&read(rel));
        assert!(
            src.contains("resident_client::feed::") && src.contains("Feed::start("),
            "{who}不再经本 crate 的 `Feed` 跑重连循环（{rel}）"
        );
        // 拨号期限按拨号核心报的进展算：宿主只把进展行原样转给循环（要它 · 转它），不自己数哪一步。
        assert!(
            src.contains(step),
            "{who}没把拨号核心报的进展交给循环（{rel}）"
        );
        // 判死（心跳问活）· 拨号期限只在循环里：宿主那一侧不许自己问活、自己给拨号掐表。
        for own in [
            "\"ping\"",
            "HEARTBEAT",
            "PING_WITHIN",
            "DIAL_WITHIN",
            "time::timeout(",
        ] {
            assert!(
                !src.contains(own),
                "{who}又自己判死 / 掐拨号（`{own}`，{rel}）"
            );
        }
    }
    // 两端都在开长 exec 那一处要拨号核心的进展：桌面在本机后端里（上面那条 `.open(req, tx, progress)`）；
    // 手机在进程里，走有类型的口（`uses::open` 的进展回调直接接到循环的 `Progress::step`）。
    let phone = guard_core::production_code(&read("src/mobile/core-rs/rust/resident.rs"));
    assert!(
        phone.contains("ssh_dial::uses::open(&req, &stages, |_| progress.step())"),
        "手机核心开长 exec 时没把拨号核心的进展接到循环（src/mobile/core-rs/rust/resident.rs）"
    );
    // Kotlin 那一侧：退避只在核心里一份，自写退避的那几个名字（`BackendFeed.Backoff` · `HEALTHY_MS`）一个都不许出现（只看落地那一份）。
    let kt = read("src/mobile/core-claude/src/main/kotlin/com/ccmonitor/mobile/core/claude/link/ResidentFeed.kt");
    for name in [
        "class Backoff",
        "HEALTHY_MS",
        "MIN_HEALTHY",
        "\"ping\"",
        "HEARTBEAT",
    ] {
        assert!(
            !kt.contains(name),
            "Kotlin 落地那一份里又有了一份退避（`{name}`）"
        );
    }
}

/// 一问的期限：没量过 ⇒ 下限；量到的往返短 ⇒ 仍是下限；那台答得慢（8 秒）⇒ 平滑往返 ＋ 4 倍抖动放宽（8 ＋ 4×4 ＝ 24 秒）；
/// 再慢也封顶；之后一串快的样本让它慢慢收回下限。
#[test]
fn the_ping_window_follows_the_measured_round_trip_between_floor_and_ceiling() {
    use crate::backoff::{PingWindow, PING_CEIL, PING_WITHIN};
    assert_eq!(
        (PING_WITHIN, PING_CEIL),
        (Duration::from_secs(5), Duration::from_secs(30))
    );
    let mut w = PingWindow::default();
    assert_eq!(w.window(), PING_WITHIN);
    w.sample(Duration::from_millis(40));
    assert_eq!(w.window(), PING_WITHIN, "好链路的往返远小于下限");

    let mut busy = PingWindow::default();
    busy.sample(Duration::from_secs(8));
    assert_eq!(busy.window(), Duration::from_secs(24));
    let mut worse = busy;
    worse.sample(Duration::from_secs(60));
    assert_eq!(worse.window(), PING_CEIL);

    for _ in 0..40 {
        busy.sample(Duration::from_millis(40));
    }
    assert_eq!(busy.window(), PING_WITHIN, "负载退了，期限收回下限");
}
