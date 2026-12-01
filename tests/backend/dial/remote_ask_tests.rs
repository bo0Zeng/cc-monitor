//! `remote_ask` 那一跳没成时说哪一句（`settle_pulled`）。
//!
//! 结局三态（没发出 · 那台说了 · 不知道）：命令写出去之后链路断了 ⇒ 那台做没做不知道：码 `unsure`、句子是「链路中途中断 · 结果未知」那一句，
//! 不说「连接失败」（那是没发出），也不落「后端报错 · 原因不明」。认得出的断链两种：拨号核心没等到 Close 链路就没了
//! （[`CaptureEnd::Dropped`]）；ssh 自己出错退 255、那台一个字不回。别的非 0 退出、没有一个字 ⇒ 照旧「原因不明」
//! （那台的命令自己失败了，没说为什么）；进程被信号杀 ⇒ 照信号说。

use super::*;

/// 一趟收全的替身结果（拨号核心 `uses::capture` 那一形）：正常退出、带码。
fn captured(stdout: &str, stderr: &str, exit_status: u32) -> crate::dial::Captured {
    ended_as(stdout, stderr, CaptureEnd::Exited { code: exit_status })
}

/// 同上，收尾由判据给。
fn ended_as(stdout: &str, stderr: &str, ended: CaptureEnd) -> crate::dial::Captured {
    crate::dial::Captured {
        stdout: stdout.into(),
        stderr: stderr.into(),
        ended,
    }
}

async fn said_of(got: crate::dial::Captured) -> Said {
    pull_over_coded(async move { Ok(got) }).await.unwrap_err()
}

/// 断链那一句（`settle_pulled` 不知道那台叫什么，说「那台」；知道名字的 `exchange` 换成名字）。
fn dropped() -> String {
    copy_text(
        "beRemoteAsk.run.linkCut",
        &[("machine", &copy_core::peer_machine())],
    )
}

/// ★ 那一跳 ssh 退 255、一个字不回 ⇒ 码 `unsure`、「链路中途中断 · 结果未知」，不是「原因不明」、也不当没发出。
#[tokio::test]
async fn an_ssh_exit_255_with_no_output_is_unsure() {
    let e = said_of(captured("", "", 255)).await;
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some(UNSURE), dropped().as_str())
    );
    // 只有空白也算没回字。
    let e = said_of(captured("", " \n", 255)).await;
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some(UNSURE), dropped().as_str())
    );
}

/// ★ 那一跳写出去了、没送退出码，链路没等到 Close 就断了 ⇒ 码 `unsure`、「链路中途中断 · 结果未知」。
#[tokio::test]
async fn a_link_dropped_before_close_is_unsure() {
    let e = said_of(ended_as("half a line", "", CaptureEnd::Dropped)).await;
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some(UNSURE), dropped().as_str())
    );
    // 断之前那台写了半截 stderr 也一样：断的是链路，不是那台的命令；那半截只进原话。
    let e = said_of(ended_as("", "half", CaptureEnd::Dropped)).await;
    assert_eq!(
        (e.code.as_deref(), e.said.as_str(), e.raw.as_deref()),
        (Some(UNSURE), dropped().as_str(), Some("half"))
    );
}

/// ★ 那台的进程被信号杀掉（送了 exit-signal、没有退出码）⇒ 照信号说，不说链路断了、也不是「原因不明」。
#[tokio::test]
async fn a_process_killed_by_a_signal_says_the_signal() {
    let e = said_of(ended_as(
        "",
        "",
        CaptureEnd::Signaled {
            signal: "KILL".into(),
        },
    ))
    .await;
    assert_eq!(
        e.said,
        copy_text("beRemoteAsk.run.signaled", &[("sig", "KILL")]),
        "{e:?}"
    );
    assert!(e.said.contains("KILL"), "{e:?}");
    // 被杀之前那台写了 stderr（不是信封）⇒ 那一句照信号说，stderr 进原话、不上句子。
    let e = said_of(ended_as(
        "",
        "half a trace",
        CaptureEnd::Signaled {
            signal: "KILL".into(),
        },
    ))
    .await;
    assert_eq!(
        (e.said, e.raw.as_deref()),
        (
            copy_text("beRemoteAsk.run.signaled", &[("sig", "KILL")]),
            Some("half a trace")
        )
    );
}

/// 正常 Close、退出码与信号都没给、一个字不回 ⇒ 照旧「原因不明」。
#[tokio::test]
async fn a_bare_close_keeps_the_no_reason_sentence() {
    let e = said_of(ended_as("", "", CaptureEnd::ClosedBare)).await;
    assert_eq!(
        e.said,
        copy_text("beRemoteAsk.run.failedNoReason", &[]),
        "{e:?}"
    );
}

/// 边界另一向：别的退出码、一个字不回 ⇒ 照旧「原因不明」；255 但那台写了 stderr ⇒ 照旧「后端报错」（不吞那台的话）。
#[tokio::test]
async fn other_silent_failures_keep_their_sentences() {
    let e = said_of(captured("", "", 1)).await;
    assert_eq!(
        e.said,
        copy_text("beRemoteAsk.run.failedNoReason", &[]),
        "{e:?}"
    );
    let e = said_of(captured("", "bash: boom", 255)).await;
    assert_eq!(e.said, copy_text("beRemoteAsk.run.failed", &[]), "{e:?}");
}

/// 码表 `name` 在 `body` 里那一段（`enum <name> {` 到第一个 `}`）。
fn enum_body<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let at = body.find(&format!("enum {name} {{"))?;
    let rest = &body[at..];
    Some(&rest[..rest.find('}')?])
}

/// ★ 经跨台那一跳（`hop`，会话输入队那几条经 `route`）问别台的命令，码表都有 `offline`（没发出）与 `unsure`（不知道）两格。
/// 扫后端生产树里调 `hop::<` · `route::<` 的地方，取它交进去的那张码表（`<码表>::ALL`），到同一份文件里找它的定义。
#[test]
fn every_command_hopping_to_another_machine_declares_offline_and_unsure() {
    let root = guard_core::addr::backend_src_root();
    let mut tables = Vec::new();
    for (path, body) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        let file = guard_core::module_address(&root, &path);
        let code = guard_core::production_code(&body);
        for needle in ["remote_ask::hop::<", "route::<"] {
            for (at, _) in code.match_indices(needle) {
                // 那一次调用的实参（到收尾的 `.await` 为止）。
                let call = &code[at..];
                let call = &call[..call.find(".await").unwrap_or(call.len())];
                let Some(all) = call.find("::ALL") else {
                    // 照传 `ours` 的那一层（会话输入队的 `route` 本体）不定码表。
                    assert!(
                        file.ends_with("session_queue_hop.rs"),
                        "{file}：问别台却没交码表"
                    );
                    continue;
                };
                let name = call[..all]
                    .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
                    .unwrap_or_default()
                    .to_string();
                let def = enum_body(&code, &name)
                    .unwrap_or_else(|| panic!("{file}：码表 {name} 不在同一份文件里"));
                for want in ["\"offline\"", "\"unsure\""] {
                    assert!(def.contains(want), "{file}：{name} 缺 {want}");
                }
                tables.push(name);
            }
        }
    }
    // 正控：会话输入队三条 · 回滚选项 · 总线发信，五张都扫到了。
    tables.sort();
    assert_eq!(
        tables,
        [
            "BusSendErr",
            "SessionQueueCancelErr",
            "SessionQueuePutErr",
            "SessionQueueReadErr",
            "SessionRewindOptionsErr"
        ],
        "扫到的码表对不上 —— 识别器瞎了，或多了一处问别台"
    );
}

// ───────────────────────── 经那台的常驻流问一条（`Streams` · `over_stream`） ─────────────────────────

use resident_client::client::CallError;
use std::sync::Arc;

/// 随便一条 typed 内层命令（入参一个名字，回包照原样收、码表空）。
struct Probe;

impl crate::wire::typed::Command for Probe {
    const NAME: &'static str = "skill-read";
    type Req = Value;
    type Reply = Value;
    type Err = crate::wire::conn::NoErr;
}

/// 替身「本进程持有的各台常驻流」：`held` 里的那几台有流，经它问的每一问记下来、照 `answer` 答；别的台没有流。
struct Held {
    held: &'static [&'static str],
    answer: fn() -> Result<cmd_wire::frame::Answer, StreamFail>,
    /// 问过的每一问：(那台, 命令, 入参, 时区, 到截止还剩几毫秒)。
    asked: std::sync::Mutex<Vec<(String, String, Value, String, u64)>>,
}

impl Held {
    fn new(
        held: &'static [&'static str],
        answer: fn() -> Result<cmd_wire::frame::Answer, StreamFail>,
    ) -> Arc<Held> {
        Arc::new(Held {
            held,
            answer,
            asked: std::sync::Mutex::new(Vec::new()),
        })
    }

    fn asked(&self) -> Vec<(String, String, Value, String, u64)> {
        self.asked.lock().unwrap().clone()
    }
}

impl Streams for Held {
    fn ask<'a>(
        &'a self,
        machine: &'a str,
        ask: StreamAsk<'a>,
        deadline: tokio::time::Instant,
    ) -> Option<StreamGot<'a>> {
        if !self.held.contains(&machine) {
            return None;
        }
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        self.asked.lock().unwrap().push((
            machine.to_string(),
            ask.cmd.to_string(),
            ask.args,
            ask.tz.to_string(),
            u64::try_from(left.as_millis()).unwrap(),
        ));
        let got = (self.answer)();
        Some(Box::pin(async move { got }))
    }
}

/// 机器表里有 box1 · box2、本进程持有 `held` 那几台的流。
fn table_with(held: &Arc<Held>) -> Table {
    let t = crate::dial::remote_ask::test_peers::named(&["box1", "box2"]);
    t.hold_streams(Arc::clone(held) as Arc<dyn Streams>);
    t
}

fn answered() -> Result<cmd_wire::frame::Answer, StreamFail> {
    Ok(Some(serde_json::json!({"ok": "从流上来"})).into())
}

/// exec 那一条：答一行固定的（问到它就记一笔）。
fn exec_answers() -> crate::dial::remote_ask::test_peers::Peers {
    crate::dial::remote_ask::test_peers::Peers::new(&[
        ("box1", r#"{"ok":"从 exec 来"}"#.to_string()),
        ("box2", r#"{"ok":"从 exec 来"}"#.to_string()),
    ])
}

/// 看的人的时区（判据给一个具名的，看它原样到那台）。
fn shanghai() -> crate::common::time::Tz {
    crate::common::time::Tz::named("Asia/Shanghai").expect("判据那一个时区")
}

/// ★ 本进程持有那台的常驻流 ⇒ `ask_resident` 经它问、不开 exec：命令名 · 入参 · 看的人的时区 · 期限原样交它，回包照类型收。
#[tokio::test]
async fn a_resident_ask_goes_through_the_held_stream_not_an_exec() {
    let held = Held::new(&["box1"], answered);
    let table = table_with(&held);
    let exec = exec_answers();
    let got = ask_resident::<Probe>(
        "box1",
        &serde_json::json!({"name": "x"}),
        &shanghai(),
        crate::platform::child::Deadline::millis(5_000),
        &table,
        &exec,
    )
    .await
    .expect("经流问到了");
    assert_eq!(got, serde_json::json!({"ok": "从流上来"}));
    assert!(
        exec.asked().is_empty(),
        "有流还开了 exec：{:?}",
        exec.asked()
    );
    let asked = held.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let (machine, cmd, args, tz, left) = &asked[0];
    assert_eq!(
        (machine.as_str(), cmd.as_str(), args, tz.as_str()),
        (
            "box1",
            "skill-read",
            &serde_json::json!({"name": "x"}),
            "Asia/Shanghai"
        )
    );
    // 剩下的期限只判上界：照的是发起方那 5 秒（兜底的是 60 秒）；忙机只会让它剩得更少，下界不判。
    assert!(*left <= 5_000, "期限不是发起方那一份：剩 {left} ms");
}

/// ★ 本进程没有那台的流（一次性进程 · 没连那台）⇒ 回落 `--resident-call` exec。
#[tokio::test]
async fn without_a_held_stream_the_resident_ask_falls_back_to_exec() {
    let held = Held::new(&["box1"], answered);
    let table = table_with(&held);
    let exec = exec_answers();
    let got = ask_resident::<Probe>(
        "box2",
        &serde_json::json!({"name": "x"}),
        &shanghai(),
        crate::platform::child::Deadline::millis(5_000),
        &table,
        &exec,
    )
    .await
    .expect("经 exec 问到了");
    assert_eq!(got, serde_json::json!({"ok": "从 exec 来"}));
    assert_eq!(exec.asked().len(), 1);
    assert!(held.asked().is_empty());
}

/// 经流问 box1 的跨台那一跳，那一份没问成换成什么。
async fn hop_over(answer: fn() -> Result<cmd_wire::frame::Answer, StreamFail>) -> Said {
    let held = Held::new(&["box1"], answer);
    let table = table_with(&held);
    let exec = exec_answers();
    let e = hop::<Probe>(
        &cmd_wire::Machine::named("box1"),
        &serde_json::json!({}),
        &["stale"],
        &shanghai(),
        crate::dial::remote_ask::test_peers::until(5_000),
        &table,
        &exec,
    )
    .await
    .expect_err("没问成却成了");
    assert!(exec.asked().is_empty(), "有流还开了 exec");
    e
}

/// ★ 经流那一问没问成 ⇒ 结局三态：到期限没接上 · 在等的满了（能证明没发出）⇒ `offline`；
/// 写出去之后断 ⇒ `unsure` ＋ 链路中途中断那一句（点名字）；那台答了这条命令自己的码 ⇒ 整份照交。
#[tokio::test]
async fn a_hop_over_the_held_stream_lands_in_one_of_three_states() {
    let e = hop_over(|| Err(StreamFail::Call(CallError::TooManyPending))).await;
    assert_eq!(e.code.as_deref(), Some("offline"), "{e:?}");
    let e = hop_over(|| Err(StreamFail::Call(CallError::Disconnected))).await;
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (
            Some(UNSURE),
            copy_text("beRemoteAsk.run.linkCut", &[("machine", "box1")]).as_str()
        )
    );
    let e = hop_over(|| {
        Err(StreamFail::Call(CallError::Remote(
            cmd_wire::failed::Failed {
                code: "stale".into(),
                said: "那台说：旧了".into(),
                ..Default::default()
            },
        )))
    })
    .await;
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some("stale"), "那台说：旧了")
    );
}

/// ★ 那台的流交回没接上（生产里是断在要人动手的那一步：马上交）、期限还没到 ⇒ 回落 exec 问那台常驻、只等剩下的：
/// 常驻在 ⇒ 照答；常驻不在 ⇒ 照实 `resident_absent`（不说成离线），`hop` 换成 `offline`。
#[tokio::test]
async fn a_stream_that_is_not_up_falls_back_to_exec_while_time_is_left() {
    let held = Held::new(&["box1"], || Err(StreamFail::NotUp));
    let table = table_with(&held);
    let exec = exec_answers();
    let got = ask_resident::<Probe>(
        "box1",
        &serde_json::json!({}),
        &shanghai(),
        crate::platform::child::Deadline::millis(5_000),
        &table,
        &exec,
    )
    .await
    .expect("回落 exec 问到了");
    assert_eq!(got, serde_json::json!({"ok": "从 exec 来"}));
    let asked = exec.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let ms = crate::dial::remote_ask::test_peers::Peers::within_ms(&asked[0].0);
    assert!(
        ms > 4_000 && ms <= 5_000,
        "回落那一问的期限不是剩下的：{ms}"
    );
    // 那台常驻也不在（exec 那一头没有它）。
    let absent = crate::dial::remote_ask::test_peers::Peers::new(&[]);
    let e = ask_resident::<Probe>(
        "box1",
        &serde_json::json!({}),
        &shanghai(),
        crate::platform::child::Deadline::millis(5_000),
        &table,
        &absent,
    )
    .await
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some(crate::wire::listen::CALL_ABSENT));
    let e = hop::<Probe>(
        &cmd_wire::Machine::named("box1"),
        &serde_json::json!({}),
        &["stale"],
        &shanghai(),
        crate::dial::remote_ask::test_peers::until(5_000),
        &table,
        &absent,
    )
    .await
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("offline"), "{e:?}");
}

/// ★ 那台的流到期限还没接上（期限已用完）⇒ 一问都没发：码 `unreachable`、那一句说那台离线（同 `forward` 那一份），不再开 exec；
/// `hop` 换成 `offline`。
#[tokio::test]
async fn a_stream_not_up_by_the_deadline_is_unreachable() {
    let held = Held::new(&["box1"], || Err(StreamFail::NotUp));
    let table = table_with(&held);
    let exec = exec_answers();
    let e = ask_resident::<Probe>(
        "box1",
        &serde_json::json!({}),
        &shanghai(),
        crate::platform::child::Deadline::millis(0),
        &table,
        &exec,
    )
    .await
    .unwrap_err();
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some(UNREACHABLE), copy_core::offline("box1").as_str())
    );
    let e = hop::<Probe>(
        &cmd_wire::Machine::named("box1"),
        &serde_json::json!({}),
        &["stale"],
        &shanghai(),
        crate::dial::remote_ask::test_peers::until(0),
        &table,
        &exec,
    )
    .await
    .unwrap_err();
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some("offline"), copy_core::offline("box1").as_str())
    );
    assert!(
        exec.asked().is_empty(),
        "期限用完了还开 exec：{:?}",
        exec.asked()
    );
}

/// ★ 经流那一台的后端不认这条命令 ⇒ `unknown_command`，那一句点那台的名字（同 exec 那一支，不说「那台」）。
#[tokio::test]
async fn a_stream_peer_that_does_not_know_the_command_is_named() {
    let held = Held::new(&["box1"], || {
        Err(StreamFail::Call(CallError::Unsupported {
            cmd: "skill-read".into(),
            offered: Vec::new(),
        }))
    });
    let table = table_with(&held);
    let e = ask_resident::<Probe>(
        "box1",
        &serde_json::json!({}),
        &shanghai(),
        crate::platform::child::Deadline::millis(5_000),
        &table,
        &exec_answers(),
    )
    .await
    .unwrap_err();
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (
            Some(cmd_wire::UNKNOWN_COMMAND),
            copy_core::backend_old("box1").as_str()
        )
    );
}

/// ★ 问远端常驻没问成的三态只住一处：后端生产树里分层判「能不能证明没发出」（`provably_not_sent(`）只在 `dial/remote_ask.rs`；
/// `unreachable` 那个码定义在线上那一层（`cmd_wire::failed`，恰好一处），后端生产树里不另定义（`const UNREACHABLE` 零处），
/// 后端里转引它的那一句（`pub use cmd_wire::failed::UNREACHABLE;`）只在 `dial/remote_ask.rs`（别处直接写全名的照引同一个定义，
/// 名字只有一个见 [`the_unreachable_code_is_taken_by_its_one_name`]）。正控：本模块里那两样都命中。
#[test]
fn the_three_states_of_asking_a_remote_resident_live_in_one_place() {
    let root = guard_core::addr::backend_src_root();
    let homes_of = |needle: &str| {
        let mut homes = std::collections::BTreeSet::new();
        for (path, body) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
            let code = guard_core::strip_trailing_comments(&guard_core::strip_comment_lines(
                &guard_core::production_code(&body),
            ));
            if code.contains(needle) {
                homes.insert(guard_core::module_address(&root, &path));
            }
        }
        homes.into_iter().collect::<Vec<_>>()
    };
    for needle in [
        "provably_not_sent(",
        "pub use cmd_wire::failed::UNREACHABLE;",
    ] {
        assert_eq!(
            homes_of(needle),
            ["dial/remote_ask.rs"],
            "`{needle}` 不只住问远端那一跳"
        );
    }
    assert_eq!(
        homes_of("const UNREACHABLE"),
        Vec::<String>::new(),
        "后端生产树里另定义了 `unreachable` 那个码"
    );
    let wire =
        guard_core::production_code(include_str!("../../../src/common/cmd-wire/src/failed.rs"));
    guard_core::find_pinned(&wire, "pub const UNREACHABLE: &str = \"unreachable\";")
        .expect("`unreachable` 那个码不是恰好一处定义在 `cmd_wire::failed`");
}

/// 还在用字面 `"unreachable"` 当码的那几份（模块地址）：只许减，不许新添；改掉了的当场从名单里删（名单里的每一份都还在用）。
/// `forwards` · `transfer_copy` 是按码分流的匹配臂（`Some(c @ (… | "unreachable"))`），没改。
const UNREACHABLE_LITERAL_LEFT: &[&str] = &["control/files/transfer_copy.rs", "dial/forwards.rs"];

/// ★ 「那一问没出这一端」那个码只有一个名字：后端生产树里拿它当码的一律引 [`UNREACHABLE`]（定义在 `cmd_wire::failed`），
/// 不再写字面 `"unreachable"`（码表枚举那一行 `Unreachable = "unreachable"` 除外；还没改的只许是 [`UNREACHABLE_LITERAL_LEFT`] 里的），
/// 也不在别处另起一个转引的别名（`pub use …::remote_ask::UNREACHABLE`）。
#[test]
fn the_unreachable_code_is_taken_by_its_one_name() {
    let root = guard_core::addr::backend_src_root();
    let mut literal = std::collections::BTreeSet::new();
    let mut aliases = std::collections::BTreeSet::new();
    for (path, body) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        let code = guard_core::strip_trailing_comments(&guard_core::strip_comment_lines(
            &guard_core::production_code(&body),
        ));
        let at = guard_core::module_address(&root, &path);
        let hits = code
            .lines()
            .filter(|l| l.contains("\"unreachable\""))
            .filter(|l| !l.trim_start().starts_with("Unreachable = \"unreachable\""))
            .count();
        if hits > 0 {
            literal.insert(at.clone());
        }
        if code.contains("pub use crate::dial::remote_ask::UNREACHABLE") {
            aliases.insert(at);
        }
    }
    let extra: Vec<&String> = literal
        .iter()
        .filter(|a| !UNREACHABLE_LITERAL_LEFT.contains(&a.as_str()))
        .collect();
    assert!(
        extra.is_empty(),
        "这几份拿字面 \"unreachable\" 当码（改引 `cmd_wire::failed::UNREACHABLE`）：{extra:#?}"
    );
    let stale: Vec<&&str> = UNREACHABLE_LITERAL_LEFT
        .iter()
        .filter(|a| !literal.contains(**a))
        .collect();
    assert!(
        stale.is_empty(),
        "这几份已不拿字面当码，从名单里删掉：{stale:#?}"
    );
    assert!(
        aliases.is_empty(),
        "这几份另起了 `UNREACHABLE` 的别名（调用方改引原名）：{aliases:#?}"
    );
}

/// ★ 转给别台那一跳的截止时刻在这一处算：发起方带了期限 ⇒ 只等那么久；没带 ⇒ 兜底 60 s（只判下限与先后，不判墙钟上限）。
#[test]
fn a_stream_deadline_is_the_askers_or_sixty_seconds() {
    let before = tokio::time::Instant::now();
    let bare = stream_deadline_of(None);
    assert!(
        bare >= before + std::time::Duration::from_secs(60),
        "没带期限该兜底 60 s"
    );
    let five =
        crate::platform::child::Until::after(crate::platform::child::Deadline::millis(5_000));
    assert!(five.is_some(), "5 s 的期限该换得出截止时刻");
    let given = stream_deadline_of(five);
    assert!(given < bare, "带了 5 s 期限却比兜底等得还久");
    assert!(
        given <= tokio::time::Instant::now() + std::time::Duration::from_millis(5_000),
        "带了期限却没照它"
    );
}

/// 流上等回话到期（客户端交 `Timeout`）。
fn timed_out_on_stream() -> Result<cmd_wire::frame::Answer, StreamFail> {
    Err(StreamFail::Call(CallError::Timeout {
        after: std::time::Duration::from_millis(5_000),
        withdraw: comms_inward::chan::wire::Withdraw::Asked,
    }))
}

/// ★ 经流等回话到期 ⇒ 与 exec 那一支同一个码同一句（`timed_out`，带名字与时长：只读的扇出照它分）；
/// `hop` 再换成「不知道」：`unsure`、那一句套 `beRemoteAsk.run.overrun`。
#[tokio::test]
async fn a_stream_ask_that_times_out_says_what_the_exec_one_says() {
    let held = Held::new(&["box1"], timed_out_on_stream);
    let table = table_with(&held);
    let total = crate::platform::child::Deadline::millis(5_000);
    let e = ask_resident::<Probe>(
        "box1",
        &serde_json::json!({}),
        &shanghai(),
        total,
        &table,
        &exec_answers(),
    )
    .await
    .unwrap_err();
    let waited = crate::wire::listen::call_timed_out("box1", total);
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some(crate::wire::listen::CALL_TIMED_OUT), waited.as_str())
    );
    let e = hop_over(timed_out_on_stream).await;
    assert_eq!(e.code.as_deref(), Some(UNSURE), "{e:?}");
    let waited = crate::wire::listen::call_timed_out(
        "box1",
        crate::platform::child::Deadline::within(
            HOP_CAP,
            crate::dial::remote_ask::test_peers::until(5_000),
        ),
    );
    assert_eq!(
        e.said,
        copy_text("beRemoteAsk.run.overrun", &[("why", &waited)]),
        "{e:?}"
    );
}
