//! 官方 claude 报用量（`claude -p /usage`）的读法：只采结构的夹具（号名与日期都是假的）→ 窗口；
//! 年份按「离此刻最近的将来」补；时区不是 UTC · 行对不上 · 一行都没有 ⇒ 整份读不懂（不猜）。

use super::*;

/// 夹具：照 10-05 那份真读数的形状（三档用量行 ＋ 本机会话的用量构成那一段），数与日期换成假的。
const FIXTURE: &str = include_str!("../../../__fixtures__/claude-usage.fixture.txt");

/// 2026-03-05 12:00 UTC。
const NOW: u64 = 1_772_712_000;

fn utc(y: i64, m: u32, d: u32, h: u32, min: u32) -> u64 {
    u64::try_from(
        crate::common::time::days_from_civil(y, m, d) * 86_400 + i64::from(h * 3600 + min * 60),
    )
    .expect("1970 之后")
}

/// ★ 三档照原名读成窗口：用量 · 重置时刻（按 UTC）；没写重置时刻的那一档没在计时（`resetsAt` 缺）；构成那一段不读。
#[test]
fn the_three_rows_read_into_windows_by_their_own_names() {
    assert_eq!(utc(2026, 3, 5, 12, 0), NOW);
    let got = read(FIXTURE, NOW).expect("读得懂");
    let names: Vec<&str> = got.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["five_hour", "seven_day", "seven_day_fable"]);
    assert_eq!(got[0].used, Some(0.03));
    assert_eq!(got[0].resets_at, Some(utc(2026, 3, 7, 16, 0)));
    assert_eq!(got[1].used, Some(0.21));
    assert_eq!(got[1].resets_at, Some(utc(2026, 3, 9, 7, 30)));
    assert_eq!(got[2].used, Some(0.0));
    assert_eq!(got[2].resets_at, None, "没有重置时刻 ＝ 没在计时");
    // 窗口键由同一层给：按模型的周额度不并进 7d。
    let keys: Vec<Option<String>> = got
        .iter()
        .map(|w| crate::agents::claudecode::quota::key_of(&w.name))
        .collect();
    assert_eq!(
        keys,
        [
            Some("5h".into()),
            Some("7d".into()),
            Some("7d:fable".into())
        ]
    );
}

/// 「Sonnet only」照 claude 自己的对应读成 `seven_day_sonnet`；12am / 12pm；写了年份照年份。
#[test]
fn sonnet_only_noon_midnight_and_an_explicit_year() {
    let out = "Current session: 0% used · resets Mar 5, 12pm (UTC)\n\
               Current week (Sonnet only): 7% used · resets Jan 2, 2027, 12am (Etc/UTC)\n";
    let got = read(out, NOW).expect("读得懂");
    assert_eq!(got[0].name, "five_hour");
    assert_eq!(got[0].resets_at, Some(utc(2026, 3, 5, 12, 0)));
    assert_eq!(got[1].name, "seven_day_sonnet");
    assert_eq!(got[1].resets_at, Some(utc(2027, 1, 2, 0, 0)));
}

/// 没写年份 ⇒ 离此刻最近的将来：12 月底看到「Jan 1」⇒ 明年；年中看到「Mar 9」⇒ 今年。
#[test]
fn a_missing_year_is_the_nearest_future() {
    let dec30 = utc(2026, 12, 30, 23, 0);
    let got = read("Current session: 1% used · resets Jan 1, 3am (UTC)", dec30).expect("ok");
    assert_eq!(got[0].resets_at, Some(utc(2027, 1, 1, 3, 0)));
    let got = read("Current session: 1% used · resets Mar 9, 3am (UTC)", NOW).expect("ok");
    assert_eq!(got[0].resets_at, Some(utc(2026, 3, 9, 3, 0)));
}

/// ★ 读不懂 ⇒ 照实说哪一处，不猜：时区不是 UTC（起它时没生效）· 一行对不上 · 一行都没有 · 同一档出现两次。
#[test]
fn anything_off_shape_is_unreadable_not_guessed() {
    let cases = [
        (
            "Current session: 0% used · resets Oct 5, 10pm (America/Los_Angeles)",
            "America/Los_Angeles",
        ),
        ("Current session: about half used", "usage line"),
        ("Current session: 3% used · resets soon (UTC)", "reset time"),
        (
            "Current session: 3% used · resets Oct 5, 25pm (UTC)",
            "reset time",
        ),
        ("Current week (): 3% used", "usage line"),
        ("Invalid API key · Please run /login", "no usage line"),
        ("", "no usage line"),
        (
            "Current session: 1% used\nCurrent session: 2% used",
            "twice",
        ),
    ];
    for (out, said) in cases {
        let e = read(out, NOW).expect_err(out);
        assert!(e.contains(said), "{out:?} ⇒ {e}，应提到 {said}");
    }
}

/// 起法照这一家：`claude -p /usage` · 配置目录交 `CLAUDE_CONFIG_DIR` · `TZ=UTC` · 摘掉会盖掉那个号登录的那几格；登记在注册表上。
#[test]
fn the_face_is_registered_for_the_claude_route() {
    let f = crate::agents::route_named("claude-code")
        .and_then(crate::agents::usage_of)
        .expect("登记了");
    assert_eq!((f.program, f.args), ("claude", &["-p", "/usage"][..]));
    assert!(f.env_set.contains(&("TZ", "UTC")));
    assert!(f.env_remove.contains(&"ANTHROPIC_API_KEY"));
}

/// ★ 「问一句」那一形：一发就退 · 不给工具 · 不落会话记录 · 只读项目级设置 · 不起 MCP · json 回话 · 换系统提示；
/// 那一句不进 argv（`args` 里没有位置参数）；cheap 那一档是 haiku；关思考 · 不发非必要的请求；登记在注册表上。
#[test]
fn the_ask_once_face_is_haiku_with_the_prompt_on_stdin() {
    let f = crate::agents::route_named("claude-code")
        .and_then(crate::agents::once_of)
        .expect("登记了");
    assert_eq!(
        f.args,
        &[
            "-p",
            "--tools",
            "",
            "--no-session-persistence",
            "--setting-sources",
            "project",
            "--strict-mcp-config",
            "--output-format",
            "json",
            "--system-prompt",
            "Do exactly what the message asks. Reply with the result only.",
        ][..]
    );
    assert_eq!(f.cheap, &["--model", "haiku"][..]);
    let mut env = f.env_set.to_vec();
    env.sort_unstable();
    assert_eq!(
        env,
        [
            ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
            ("MAX_THINKING_TOKENS", "0"),
        ]
    );
}

/// ★ 回话取 json 那一行的 `result`；`is_error` 为真 · 不是 json · 没有 `result` ⇒ 读不懂。
#[test]
fn the_ask_once_reply_is_the_result_field() {
    let read = ONCE.read;
    assert_eq!(
        read(r#"{"type":"result","is_error":false,"result":"你好\n世界"}"#).as_deref(),
        Ok("你好\n世界")
    );
    assert!(
        read(r#"{"type":"result","is_error":true,"result":"Credit balance is too low"}"#).is_err()
    );
    assert!(read("Error: not logged in").is_err());
    assert!(read(r#"{"type":"result","is_error":false}"#).is_err());
    assert!(read("").is_err());
}

/// 夹具：Claude Code 2.1.358 的 `/usage` 原样输出（12-28 真机，`TZ=UTC`）。用量行中间多了一段「已用多久 of 窗口长」，
/// 后面跟着一大段本机用量分析（只是本机会话，不是按号的，不读）。
const FIXTURE_2_1_358: &str =
    include_str!("../../../__fixtures__/claude-usage-2.1.358.fixture.txt");

/// 2026-12-28 23:00 UTC（那份读数前后）。
const NOW_1228: u64 = 1_798_498_800;

/// ★ 2.1.358 的形：`Current session: 99% used · 4h 30m of 5h · resets Dec 29, 3:40am (UTC)` 照样读出用量与重置时刻；
/// 中间那一段（已用多久 of 窗口长）不读、不当成读不懂；后面那段分析不带歪。
#[test]
fn the_2_1_358_shape_with_elapsed_time_and_analysis_still_reads() {
    assert_eq!(utc(2026, 12, 28, 23, 0), NOW_1228);
    let got = read(FIXTURE_2_1_358, NOW_1228).expect("2.1.358 的输出该读得懂");
    let names: Vec<&str> = got.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["five_hour"], "那段分析里没有用量行，不该多读出窗口");
    assert_eq!(got[0].used, Some(0.99));
    assert_eq!(got[0].resets_at, Some(utc(2026, 12, 29, 3, 40)));
}

/// 登录快到期时 2.1.358 在最前面多一行警告（照真机那一句的形造的）：跳过，不影响读数。
#[test]
fn a_sign_in_warning_line_in_front_is_skipped() {
    let out = format!(
        "Warning: this sign-in ends between Dec 29, 1:00am and Dec 29, 2:00am (UTC). \
         Run claude auth login before then, or use claude setup-token for unattended jobs.\n{FIXTURE_2_1_358}"
    );
    let got = read(&out, NOW_1228).expect("前面多一行警告也该读得懂");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].used, Some(0.99));
    assert_eq!(got[0].resets_at, Some(utc(2026, 12, 29, 3, 40)));
}

/// 中间那几段只认「<N>% used」打头、「resets …」那一段给时刻；多出来的段不读。打头那一段不是用量 ⇒ 仍是读不懂（不猜）。
#[test]
fn extra_middle_segments_are_ignored_but_the_lead_must_still_be_a_percentage() {
    let ok = "Current week (all models): 12% used · 2d 3h of 7d · resets Jan 2, 3pm (UTC)\n";
    let got = read(ok, NOW_1228).expect("多一段也该读得懂");
    assert_eq!(got[0].name, "seven_day");
    assert_eq!(got[0].used, Some(0.12));
    assert_eq!(got[0].resets_at, Some(utc(2027, 1, 2, 15, 0)));
    let no_reset = "Current session: 5% used · 10m of 5h\n";
    let got = read(no_reset, NOW_1228).expect("没有重置那一段也读得懂");
    assert_eq!(got[0].resets_at, None);
    assert!(read("Current session: 4h 30m of 5h · 99% used\n", NOW_1228).is_err());
}
