//! 帧命令 `quota-probe`：起官方客户端报一个号的用量 → 读成窗口 → 记进同一本额度账（来源 `usage`）。
//! 不起真 claude：`PATH` 上放一个假的（照夹具吐那份输出、把自己被怎么起的写下来）。

use super::*;
use backend_accounts::quota::ledger::{self, Ledger, Source};
use backend_accounts::relay::rotate::Hop;
use backend_accounts::rotation::{self, RotationStore};
use serde_json::{json, Value};
use std::sync::Arc;

const FIXTURE: &str = include_str!("../../../../__fixtures__/claude-usage.fixture.txt");

/// 2026-03-05 12:00 UTC。
const NOW: u64 = 1_772_712_000;

/// 假 claude：记下参数 · `TZ` · 配置目录 · 工作目录；配置目录末段 `c` ⇒ 没登录（退出码 1）；`bad` ⇒ 吐一份对不上的；其余吐夹具。
const FAKE: &str = r#"#!/bin/sh
d=$(dirname "$0")
{ echo "args=$*"; echo "tz=${TZ-unset}"; echo "dir=${CLAUDE_CONFIG_DIR-unset}"; echo "cwd=$(pwd)"; } > "$d/seen.txt"
case "${CLAUDE_CONFIG_DIR-}" in
  */c) echo "Not logged in · Please run /login" >&2; exit 1;;
  */bad) echo "Usage looks different now"; exit 0;;
esac
cat "$d/usage.txt"
"#;

struct Home {
    root: std::path::PathBuf,
    bin: std::path::PathBuf,
}

impl Home {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ccm-probe-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).expect("mkdir");
        let fake = bin.join("claude");
        // 马上被起 ⇒ 经 `write_exe` 写（本进程写的写端会漏进别的判据线程 fork 出来的子进程 ⇒ ETXTBSY）。
        #[cfg(unix)]
        test_home::write_exe(&fake, FAKE);
        // 假 ccm：查用量那一发经 ccm 走（照 `--account` 交那个号的配置目录、`--base` 摘掉，再起 `--` 左边那几个参数的假 claude）。
        #[cfg(unix)]
        test_home::write_exe(
            &bin.join("ccm"),
            &format!(
                "#!/bin/sh\nd=$(dirname \"$0\")\nleft=\"\"; acct=\"\"; prev=\"\"; past=\"\"\nfor a in \"$@\"; do\n  if [ -z \"$past\" ]; then [ \"$a\" = \"--\" ] && past=1 || left=\"$left $a\"; fi\n  [ \"$prev\" = \"--account\" ] && acct=\"$a\"\n  prev=\"$a\"\ndone\nif [ -n \"$acct\" ]; then CLAUDE_CONFIG_DIR=\"{}/$acct\"; export CLAUDE_CONFIG_DIR; else unset CLAUDE_CONFIG_DIR; fi\nexec \"$d/claude\" $left\n",
                root.join("accts").display()
            ),
        );
        #[cfg(not(unix))]
        std::fs::write(&fake, FAKE).expect("fake");
        std::fs::write(bin.join("usage.txt"), FIXTURE).expect("fixture");
        for id in ["b", "c", "bad"] {
            std::fs::create_dir_all(root.join("accts").join(id)).expect("mkdir");
        }
        Self { root, bin }
    }

    /// 账号库：0（默认配置目录）· b · c（没登录）· bad（输出对不上）· api（按量号）。
    fn ctx(&self) -> Ctx {
        let accts = self.root.join("accts");
        let library: backend_accounts::relay::rotate::BookAt = Arc::new(move |_| {
            Some(acct_core::AccountBook {
                accounts: std::iter::once(backend_accounts::relay::rotate::test_support::book_row(
                    "0", None, false,
                ))
                .chain(["b", "c", "bad", "api"].iter().map(|id| {
                    backend_accounts::relay::rotate::test_support::book_row(
                        id,
                        Some(accts.join(id)),
                        *id == "api",
                    )
                }))
                .collect(),
            })
        });
        Ctx {
            setup: Arc::new(backend_accounts::rotation::setup::uses::Setup::of(
                Arc::new(RotationStore::at(Some(self.root.join(rotation::FILE_NAME)))),
            )),
            hop: Hop::new(
                Arc::new(RotationStore::at(Some(self.root.join(rotation::FILE_NAME)))),
                Arc::new(Ledger::at(Some(self.root.join(ledger::FILE_NAME)))),
                Some(self.root.clone()),
                library,
                backend_accounts::relay::rotate::HistoryPorts {
                    live: Arc::new(std::collections::BTreeSet::new),
                    once: std::sync::Arc::new(|_: &str| false),
                    ring: Arc::new(|| {}),
                },
                None,
            ),
            rows: Box::new(|_, a| {
                (a == "api")
                    .then_some(crate::faces::accounts::rotation::rotation_face::KeyRow::REACH)
            }),
        }
    }

    /// 照线上那一份喂（JSON 入参经 typed 那一处收成类型，同生产），回包回成 `Value` 好按键看。
    fn probe(&self, ctx: &Ctx, args: Value) -> Result<Value, crate::common::said::Said> {
        let path = format!("{}:/usr/bin:/bin", self.bin.display());
        let req: QuotaProbeReq = crate::wire::typed::take(&args)?;
        answer_probe_with(
            ctx,
            &crate::platform::fs::Own::issue_data_at(&self.root),
            &req,
            NOW,
            Some(path.as_str()),
        )
        .map(|p| serde_json::to_value(p).unwrap())
    }

    fn seen(&self) -> String {
        std::fs::read_to_string(self.bin.join("seen.txt")).unwrap_or_default()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// ★ 起法照适配层（`claude -p /usage` · `TZ=UTC` · 那个号的配置目录 · 家里不出会话的工作目录），读成三档窗口、记进额度账、标来源 `usage`。
#[cfg(unix)]
#[test]
fn a_probe_starts_the_official_client_reads_three_windows_and_books_them() {
    let home = Home::new("read");
    let ctx = home.ctx();
    let v = home
        .probe(&ctx, json!({"agent": "claude", "account": "b"}))
        .expect("ok");
    assert_eq!(v["state"], "read");
    assert_eq!(v["from"], "usage");
    let names: Vec<&str> = v["windows"]
        .as_array()
        .expect("arr")
        .iter()
        .map(|w| w["name"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(names, ["five_hour", "seven_day", "seven_day_fable"]);
    let seen = home.seen();
    assert!(seen.contains("args=-p /usage"), "{seen}");
    assert!(seen.contains("tz=UTC"), "{seen}");
    assert!(
        seen.contains(&format!(
            "dir={}",
            home.root.join("accts").join("b").display()
        )),
        "{seen}"
    );
    assert!(
        seen.contains(&format!("cwd={}", home.root.join("autostart").display())),
        "{seen}"
    );
    let o = ctx.hop.quota.entry("claude-code", "b").expect("记进账了");
    assert_eq!(o.seen_at, NOW);
    assert_eq!(o.window_seen("seven_day_fable").from, Source::Usage);
    let on_disk = ledger::answer_of(ctx.hop.quota.path(), NOW);
    assert_eq!(on_disk.accounts[0].account, "b");
    // `quota-read` 的显示态照原名出窗口（只增；`slots` 那两格照留）。
    let q = serde_json::to_value(
        crate::faces::accounts::rotation::rotation_face::quota_read_with(
            &ctx,
            NOW,
            &crate::common::time::Tz::default(),
        ),
    )
    .expect("json");
    let row = &q["accounts"][0];
    assert_eq!(row["windows"][2]["key"], "7d:fable");
    assert_eq!(row["windows"][2]["from"], "usage");
    assert!(row["windows"][2].get("resetsAt").is_none(), "没在计时");
    assert_eq!(row["slots"][0]["slot"], "5h");
}

/// 账号 0（默认配置目录）⇒ 不给配置目录那一格。
#[cfg(unix)]
#[test]
fn account_zero_runs_without_a_config_dir() {
    let home = Home::new("zero");
    let ctx = home.ctx();
    home.probe(&ctx, json!({"agent": "claude", "account": "0"}))
        .expect("ok");
    assert!(home.seen().contains("dir=unset"), "{}", home.seen());
}

/// ★ 读不懂 ⇒ 照实回 `unreadable` ＋ 哪一处，不写账；没登录（退出码非零）⇒ `failed`，它自己那句话进原话。
#[cfg(unix)]
#[test]
fn unreadable_output_is_said_and_not_booked_and_a_failed_run_is_failed() {
    let home = Home::new("bad");
    let ctx = home.ctx();
    let v = home
        .probe(&ctx, json!({"agent": "claude", "account": "bad"}))
        .expect("ok");
    assert_eq!(v["state"], "unreadable");
    assert!(
        v["reason"]
            .as_str()
            .is_some_and(|r| r.contains("no usage line")),
        "{v}"
    );
    assert!(
        ctx.hop.quota.entry("claude-code", "bad").is_none(),
        "不写账"
    );
    let f = home
        .probe(&ctx, json!({"agent": "claude", "account": "c"}))
        .expect_err("没登录");
    assert_eq!(f.code.as_deref(), Some("failed"));
    let (msg, raw) = (f.said, f.raw);
    // 它自己那句话 ＋ 退出码是原话：进复制详情，不上句子。
    assert!(!msg.contains("Please run /login"), "{msg}");
    assert!(
        raw.as_deref()
            .is_some_and(|r| r.contains("Please run /login") && r.contains("exit 1")),
        "{raw:?}"
    );
    assert!(ctx.hop.quota.entry("claude-code", "c").is_none());
}

/// 入参：坏的 ⇒ `bad_args`；这一家没有这一形 ⇒ `unsupported`；按量号 ⇒ `unsupported`；不在账号库 ⇒ `not_found`。都不起进程。
#[test]
fn bad_args_unknown_accounts_and_api_keys_never_start_anything() {
    let home = Home::new("args");
    let ctx = home.ctx();
    let code = |args: Value| {
        home.probe(&ctx, args)
            .expect_err("应拒")
            .code
            .expect("带码")
    };
    assert_eq!(code(json!({"account": "b"})), "bad_args");
    assert_eq!(code(json!({"agent": "claude", "account": "_"})), "bad_args");
    assert_eq!(
        code(json!({"agent": "claude", "account": "b", "x": 1})),
        "bad_args"
    );
    assert_eq!(
        code(json!({"agent": "claude", "account": "api"})),
        "unsupported"
    );
    assert_eq!(
        code(json!({"agent": "claude", "account": "nobody"})),
        "not_found"
    );
    assert_eq!(home.seen(), "", "一次都没起");
}

/// 换成 typed 之前钉的线上字节（回包过一遍 `Value` ＝ 帧里那一份写法，夹具根换成 `<root>`）：读得懂的一份 · 读不懂的一份，
/// 外加同一本账上 `quota-read` 照生产那条路（`quota_read_with`）写出来的那一份。
#[cfg(unix)]
#[test]
fn the_probe_and_quota_read_replies_keep_their_wire_bytes() {
    let home = Home::new("bytes");
    let ctx = home.ctx();
    let bytes = |v: &dyn erased_serde_free::Ser| v.bytes(&home.root);
    let absent = crate::faces::accounts::rotation::rotation_face::quota_read_with(
        &ctx,
        NOW,
        &crate::common::time::Tz::default(),
    );
    let read = home
        .probe(&ctx, json!({"agent": "claude", "account": "b"}))
        .expect("ok");
    let bad = home
        .probe(&ctx, json!({"agent": "claude", "account": "bad"}))
        .expect("ok");
    let q = crate::faces::accounts::rotation::rotation_face::quota_read_with(
        &ctx,
        NOW,
        &crate::common::time::Tz::default(),
    );
    std::fs::write(ctx.hop.quota.path().unwrap(), "{not json").unwrap();
    // 复制详情里带此刻的钟与这台的版本号 ⇒ 那一格只比它在不在。
    let mut unreadable = serde_json::to_value(
        crate::faces::accounts::rotation::rotation_face::quota_read_with(
            &ctx,
            NOW,
            &crate::common::time::Tz::default(),
        ),
    )
    .unwrap();
    assert!(unreadable["detail"]
        .as_str()
        .is_some_and(|d| d.contains("码：unreadable")));
    unreadable["detail"] = json!("<detail>");
    let got = [
        bytes(&read),
        bytes(&bad),
        bytes(&q),
        bytes(&absent),
        bytes(&unreadable),
    ];
    let want: [&str; 5] = [
        r##"{"account":"b","agent":"claude","from":"usage","now":1772712000,"path":"<root>/quota.json","reason":null,"state":"read","windows":[{"name":"five_hour","resetsAt":1772899200,"used":0.03},{"name":"seven_day","resetsAt":1773041400,"used":0.21},{"name":"seven_day_fable","used":0.0}]}"##,
        r##"{"account":"bad","agent":"claude","from":"usage","now":1772712000,"path":"<root>/quota.json","reason":"no usage line","state":"unreadable","windows":[]}"##,
        r##"{"accounts":[{"account":"b","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"b","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}],[{"text":"5h","tone":"plain"},{"text":"3%","tone":"plain"},{"text":"↻03-07 16:00","tone":"plain"},{"text":"+2d","tone":"plain"}],[{"text":"7d","tone":"plain"},{"text":"21%","tone":"plain"},{"text":"↻03-09 07:30","tone":"plain"},{"text":"+3d","tone":"plain"}],[{"text":"7d fable","tone":"plain"},{"text":"0%","tone":"plain"}]],"sampled":"采样于 12:00","slots":[{"slot":"5h","text":"需登录","tone":"warn"},{"slot":"7d","text":"需登录","tone":"warn"}],"stale":false,"state":"ok","usage":{"slot":"7d","text":"7d 需登录","tone":"plain","value":"需登录","window":"7d"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"},"windows":[{"from":"usage","key":"5h","name":"five_hour","pct":3,"resetsAt":1772899200,"row":1,"tone":"plain"},{"from":"usage","key":"7d","name":"seven_day","pct":21,"resetsAt":1773041400,"row":2,"tone":"plain"},{"from":"usage","key":"7d:fable","name":"seven_day_fable","pct":0,"row":3,"tone":"plain"}]}],"candidates":[{"account":"b","agent":"claude","kind":"sub"},{"account":"0","agent":"claude","kind":"sub"},{"account":"c","agent":"claude","kind":"sub"},{"account":"bad","agent":"claude","kind":"sub"},{"account":"api","agent":"claude","kind":"api"}],"detail":null,"names":{"slots":{"5h":"5h","7d":"7d"}},"now":1772712000,"path":"<root>/quota.json","reason":null,"state":"present","text":null,"unseen":[{"account":"0","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"~/.claude","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"}},{"account":"c","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"c","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"}},{"account":"bad","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"bad","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"}},{"account":"api","agent":"claude","kind":"api","login":"ok","rows":[[{"text":"api","tone":"plain"},{"text":"按量计费","tone":"plain"},{"text":"无采样","tone":"plain"}]],"usage":{"text":"按量计费","tone":"plain","value":"按量计费"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"无限额"}}],"verdict":{"sub":"api","text":"可用账号 1","tone":"plain"}}"##,
        r##"{"accounts":[],"candidates":[{"account":"0","agent":"claude","kind":"sub"},{"account":"b","agent":"claude","kind":"sub"},{"account":"c","agent":"claude","kind":"sub"},{"account":"bad","agent":"claude","kind":"sub"},{"account":"api","agent":"claude","kind":"api"}],"detail":null,"names":{"slots":{"5h":"5h","7d":"7d"}},"now":1772712000,"path":"<root>/quota.json","reason":null,"state":"absent","text":null,"unseen":[{"account":"0","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"~/.claude","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"}},{"account":"b","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"b","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"}},{"account":"c","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"c","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"}},{"account":"bad","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"bad","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"需登录"}},{"account":"api","agent":"claude","kind":"api","login":"ok","rows":[[{"text":"api","tone":"plain"},{"text":"按量计费","tone":"plain"},{"text":"无采样","tone":"plain"}]],"usage":{"text":"按量计费","tone":"plain","value":"按量计费"},"warm":{"act":"wait","at":1772715600,"atText":"13:00","text":"无限额"}}],"verdict":null}"##,
        r##"{"accounts":[],"candidates":[{"account":"0","agent":"claude","kind":"sub"},{"account":"b","agent":"claude","kind":"sub"},{"account":"c","agent":"claude","kind":"sub"},{"account":"bad","agent":"claude","kind":"sub"},{"account":"api","agent":"claude","kind":"api"}],"detail":"<detail>","names":{"slots":{"5h":"5h","7d":"7d"}},"now":1772712000,"path":"<root>/quota.json","reason":"读取 <root>/quota.json 失败 · 内容无法解析","state":"unreadable","text":"读取 <root>/quota.json 失败 · 内容无法解析","unseen":[{"account":"0","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"~/.claude","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772712900,"atText":"12:15","text":"读取 <root>/quota.json 失败 · 内容无法解析 · 不发送"}},{"account":"b","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"b","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772712900,"atText":"12:15","text":"读取 <root>/quota.json 失败 · 内容无法解析 · 不发送"}},{"account":"c","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"c","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772712900,"atText":"12:15","text":"读取 <root>/quota.json 失败 · 内容无法解析 · 不发送"}},{"account":"bad","agent":"claude","kind":"sub","login":"needsLogin","rows":[[{"text":"bad","tone":"plain"},{"text":"订阅","tone":"plain"},{"text":"需登录","tone":"warn"}]],"usage":{"slot":"5h","text":"5h —","tone":"plain","value":"—","window":"5h"},"warm":{"act":"wait","at":1772712900,"atText":"12:15","text":"读取 <root>/quota.json 失败 · 内容无法解析 · 不发送"}},{"account":"api","agent":"claude","kind":"api","login":"ok","rows":[[{"text":"api","tone":"plain"},{"text":"按量计费","tone":"plain"},{"text":"无采样","tone":"plain"}]],"usage":{"text":"按量计费","tone":"plain","value":"按量计费"},"warm":{"act":"wait","at":1772712900,"atText":"12:15","text":"读取 <root>/quota.json 失败 · 内容无法解析 · 不发送"}}],"verdict":null}"##,
    ];
    for (g, w) in got.iter().zip(want) {
        assert_eq!(g, w, "线上字节变了。现打：\n{}", got.join("\n----\n"));
    }
}

/// 回包 → 帧里那一份字节（先成 `Value`：键按名排，同分派那一层 `spec::wire`）。
mod erased_serde_free {
    pub(super) trait Ser {
        fn bytes(&self, root: &std::path::Path) -> String;
    }
    impl<T: serde::Serialize> Ser for T {
        fn bytes(&self, root: &std::path::Path) -> String {
            serde_json::to_string(&serde_json::to_value(self).unwrap())
                .unwrap()
                .replace(&root.display().to_string(), "<root>")
        }
    }
}

/// ★ 5 小时用到 100%、还没被拒的订阅号：轮换判它发不出去，`quota-read` 的「可发」也不算它，几点回来照它那一窗的重置。
#[test]
fn a_window_used_up_but_not_yet_refused_is_not_counted_as_sendable() {
    let home = Home::new("full");
    let ctx = home.ctx();
    let own = crate::platform::fs::Own::issue_data_at(&home.root);
    let back = NOW + 3600;
    let win = |name: &str, used: f64, at: u64| crate::agents::QuotaWindow {
        name: name.into(),
        used: Some(used),
        resets_at: Some(at),
        warned_at: None,
    };
    // 起会话时没说是哪个号的那一条：登录照起它的会话（恒接得上），只剩用量这一样挡着。
    ledger::record_seen(
        &ctx.hop.quota,
        &own,
        None,
        "claude-code",
        relay_route_core::UNDECLARED_ACCOUNT_SEGMENT,
        crate::agents::QuotaReading {
            status: Some(crate::agents::QuotaStatus::Allowed),
            refused: false,
            limiting: Some("five_hour".into()),
            resets_at: Some(back),
            windows: vec![
                win("five_hour", 1.0, back),
                win("seven_day", 0.2, NOW + 5 * 86_400),
            ],
            overage: None,
        },
        NOW,
    );
    let q = serde_json::to_value(
        crate::faces::accounts::rotation::rotation_face::quota_read_with(
            &ctx,
            NOW,
            &crate::common::time::Tz::default(),
        ),
    )
    .expect("json");
    // 「可发」只剩 api 那一个：结论那一行说可发一个，下面那一行只点它的名。
    let can = copy_core::copy_text("acct.verdict.can", &[("n", "1")]);
    assert_eq!(q["verdict"]["text"], json!(can), "{}", q["verdict"]);
    assert_eq!(q["verdict"]["sub"], json!("api"), "{}", q["verdict"]);
}

/// ★ 号按（家, 号名）认：两家替身各有一个可发的 `b` ⇒「可发」下面那一行两个 `b` 各带是哪一家；只一家有的 `c` 只写号名。
#[test]
fn same_named_accounts_of_two_families_each_say_their_family() {
    use crate::agents::fake::{family_row, said_of};
    use crate::faces::accounts::quota::quota_read::{family_tag, reply_of_among, Base};
    use backend_accounts::quota::ledger::ReadState;
    let (mine, other) = ("stand-in", "other");
    let reg = [
        family_row(mine, "CCM_A_DIR", "a", true, || None),
        family_row(other, "CCM_B_DIR", "b", false, || None),
    ];
    let usable: Vec<(String, String)> = [(mine, "b"), (other, "b"), (mine, "c")]
        .iter()
        .map(|(a, x)| (a.to_string(), x.to_string()))
        .collect();
    let tags: Vec<Option<String>> = usable
        .iter()
        .map(|(a, x)| family_tag(&reg, a, x, &usable))
        .collect();
    assert_eq!(
        tags,
        [
            Some(said_of(mine).to_string()),
            Some(said_of(other).to_string()),
            None
        ],
        "同名的各带它自己那一家的叫法（传进来的注册表上的）"
    );
    let clock = crate::common::time::TextClock::new(NOW, &crate::common::time::Tz::default());
    let base = Base {
        state: ReadState::Present,
        reason: None,
        detail: None,
        path: None,
        now: NOW,
        usable,
        earliest: None,
    };
    let unseen = crate::faces::accounts::quota::quota_read::Unseen {
        head: crate::faces::accounts::quota::quota_read::UnseenHead {
            agent: crate::agents::AgentKind::new(mine),
            account: "b".into(),
            kind: backend_accounts::quota::facts::Kind::Sub,
            login: backend_accounts::quota::show::LoginState::Ok,
            usage: crate::faces::accounts::quota::quota_rows::unseen_usage(
                backend_accounts::quota::facts::Kind::Sub,
            ),
        },
        warm: backend_accounts::rotation::rules::decide::WarmVerdict::Send(
            backend_accounts::rotation::rules::decide::WarmWhy::NoWindow,
        ),
    };
    let v = reply_of_among(&reg, base, Vec::new(), vec![unseen], &clock)
        .verdict
        .expect("有号");
    let sep = copy_core::copy_text("kit.text.sep", &[]);
    let of = |agent: &str| {
        copy_core::copy_text(
            "acct.verdict.ofAgent",
            &[("account", "b"), ("agent", agent)],
        )
    };
    assert_eq!(
        v.sub.map(|w| w.0),
        Some([of(said_of(mine)), of(said_of(other)), "c".to_string()].join(&sep))
    );
}
