//! `remote_ask` 的判据。
//!
//! # 守的要求（住址）
//!
//! - 要求：「**口收成一份**：把 `DialRemote` 从
//!   `asset_sync.rs` 提到中立住址 `src/backend/dial/remote_ask.rs`（逻辑一字不改），`asset_sync` 改调它；判据钉
//!   「**后端生产树里开远端一次性 exec 的只有这一处**」」。
//! - （逐字）：「观测方沿它本来就拥有的那条连接去拉被观测方。」
//!
//! # 判据
//!
//! 1. **一个家**（零命中 ＋ 正控，两向相等）：后端生产树里「开远端一次性 exec」的三个指纹 ——
//!    调 `uses::run(`（经池开一条链路）· 往拨号请求里钉 `abort_marker`（capture 见 hello 就收工）·
//!    `read_request(`（把一份组好的拨号请求读成可拨的形状）—— 在 `dial/` 之外**零处**；
//!    `dial/` 自己那几处是正控（同一识别器在 `dial/forwards.rs` 上命中，扫描没瞎）。
//! 2. **那几台只看机器表**：够到一台 ＝ 机器表里有它（按名字组请求）；「每一台」＝ 表里「连这台」的那几台；对面的资产目录 id 按名字记。
//! 3. **问法**：查不到那台 ⇒ 明说、对面一次都没被调；查得到 ⇒ 交给对面的恰是照表组好的那份拨号请求 ＋ 逐格引号的命令行，参数走 stdin 一行。
//! 4. **引号**：命令行交给真 `sh` 跑，每一格原样回来（异源：真 shell 对我们的引号）。
//!
//! # 买不到
//!
//! - 🔴 真远端：`DialRemote`（capture 那一跳）没对真 sshd 跑过（同 AS2）；判据 3 用替身对面。

use super::*;
use crate::common::time::Tz;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex as StdMutex;

/// 问的那一条的入参（形同 `skill-read`：一个名字 ＋ 一个可缺的项目）。本包够不到上层的命令表 ⇒ 替身自己声明一条。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SkillReadReq {
    name: String,
    project: Option<String>,
}

/// 随便一条 typed 内层命令（线上名 `skill-read`；回包照原样收、码表空）。
struct SkillReadCmd;

impl crate::wire::typed::Command for SkillReadCmd {
    const NAME: &'static str = "skill-read";
    type Req = SkillReadReq;
    type Reply = Value;
    type Err = crate::wire::conn::NoErr;
}

/// 机器表里的一台（线上那一形读成的）。
fn host(v: Value) -> crate::dial::Host {
    <crate::dial::Host as serde::Deserialize>::deserialize(&v).unwrap()
}
/// 生产段（剥测试模块 ＋ 整行注释 ＋ 行尾注释）—— 指纹只认代码，不认说起它的散文。
fn code_of(body: &str) -> String {
    let prod = guard_core::production_code(body);
    guard_core::strip_trailing_comments(&guard_core::strip_comment_lines(&prod))
}

/// 后端生产树里，含 `needle` 的文件（相对 `src/backend/`）。
fn homes_of(needle: &str) -> (std::collections::BTreeSet<String>, usize) {
    let root = guard_core::addr::backend_src_root();
    let mut scanned = 0usize;
    let mut homes = std::collections::BTreeSet::new();
    for (path, body) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        scanned += 1;
        if code_of(&body).contains(needle) {
            homes.insert(guard_core::module_address(&root, &path));
        }
    }
    (homes, scanned)
}

/// ★ 判据 1：开远端一次性 exec 的指纹，在 `dial/` 之外零处（本模块住 `dial/`）；`dial/` 里登记的那几份（含本模块）是正控。
#[test]
fn only_this_module_opens_a_one_shot_exec_on_a_remote() {
    // (指纹, dial/ 里应当命中的那几份 —— 正控)
    let prints: &[(&str, &[&str])] = &[
        ("uses::run", &["dial/forwards.rs"]),
        ("uses::capture(", &["dial/remote_ask.rs"]),
        ("abort_marker", &["ssh-dial/uses.rs", "dial/remote_ask.rs"]),
        ("read_request(", &["dial/mod.rs", "dial/remote_ask.rs"]),
    ];
    for (needle, inside_dial) in prints {
        let (homes, scanned) = homes_of(needle);
        assert!(scanned > 100, "只扫到 {scanned} 份后端源码 —— 遍历坏了");
        let outside: std::collections::BTreeSet<String> = homes
            .iter()
            // 拨号核心那个包（`ssh-dial/`，后端与手机同一份）也是拨号层的家。
            .filter(|p| !(p.starts_with("dial/") || p.starts_with("ssh-dial/")))
            .cloned()
            .collect();
        // 本模块住进了 `dial/`（审计二 B2e）⇒ `dial/` 之外一处都不许有；本模块还经这一跳由下面的正控钉着（它在登记的那几份里）。
        assert!(
            outside.is_empty(),
            "`{needle}` 在 `dial/` 之外有家：{outside:?} —— 又长出一个自己跑远端 exec 的地方（该改调 `remote_ask::ask`）"
        );
        // 正控：同一识别器在 `dial/` 里命中登记的那几份（扫描没瞎、剥法没把代码剥掉）。
        for p in *inside_dial {
            assert!(
                homes.contains(*p),
                "正控失败：`{needle}` 在 `{p}` 里没命中 —— 识别器瞎了，上面那条零命中不可信"
            );
        }
    }
}

/// 一个记账的替身对面：记下每次被交的 (拨号请求, 命令)，答一个固定串。
#[derive(Default)]
struct Recorder {
    calls: StdMutex<Vec<(Value, String, Option<String>)>>,
    n: AtomicUsize,
}

impl Remote for Recorder {
    fn run<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        self.n.fetch_add(1, Ordering::SeqCst);
        self.calls
            .lock()
            .unwrap()
            .push((dial.clone(), command, stdin));
        Box::pin(async { Ok("答".to_string()) })
    }
}

/// 问的那一条：随便一条 typed 内层命令（入参带个引号，看它原样进 stdin）。
fn probe() -> SkillReadReq {
    SkillReadReq {
        name: "it's".to_string(),
        project: None,
    }
}

/// ★ 判据 3（反向）：查不到那台 ⇒ 说认不得这个名字（码 `unknown_machine`，不说离线）、列出可选的名字，对面一次都没被调（不猜、不回落）。
#[tokio::test]
async fn an_unregistered_origin_is_said_and_never_dialed() {
    let table = crate::dial::remote_ask::test_peers::named(&["box1", "box2"]);
    let far = Recorder::default();
    for wrong in ["本机", "local", "nowhere"] {
        let e = ask_json::<SkillReadCmd>(wrong, &probe(), &Tz::default(), &table, &far)
            .await
            .expect_err("机器表里没有的那台不许问出东西来");
        assert_eq!(e.code.as_deref(), Some(UNKNOWN_MACHINE), "{wrong}：{e:?}");
        let sep = copy_text("plan.page.listSep", &[]);
        let names = ["<local>", "box1", "box2"].join(&sep);
        assert_eq!(
            e.said,
            copy_text(
                "beRemoteAsk.unknownMachine.say",
                &[("machine", wrong), ("names", &names)]
            ),
            "那一句点名写的那个、列出可选的名字（本机打头、再照表里的先后）"
        );
        assert_ne!(e.said, unreachable_message(wrong), "认不得的不说离线");
    }
    assert_eq!(far.n.load(Ordering::SeqCst), 0, "表里没有也去拨了");
}

/// ★ 认得的名字：`"<local>"` 与机器列表里有的不算认不得；空表也照样列出 `"<local>"`。
#[test]
fn local_and_listed_names_are_known() {
    let table = crate::dial::remote_ask::test_peers::named(&["box1"]);
    assert!(table.unknown("box1").is_none());
    assert!(table.unknown(cmd_wire::LOCAL).is_none());
    let empty = crate::dial::remote_ask::test_peers::empty();
    let e = empty.unknown("box1").expect("空表里没有 box1");
    assert_eq!(e.code.as_deref(), Some(UNKNOWN_MACHINE));
    assert_eq!(
        e.said,
        copy_text(
            "beRemoteAsk.unknownMachine.say",
            &[("machine", "box1"), ("names", cmd_wire::LOCAL)]
        )
    );
}

/// ★ 判据 3（正向）：交给对面的恰是照机器表组好的那份拨号请求 ＋ 逐格引号的命令行（看的人那一台的时区经 `--tz` 转过去），参数走 stdin 一行。
#[tokio::test]
async fn a_machine_in_the_table_is_asked_with_its_composed_dial_and_a_quoted_command() {
    let table = Table::of(vec![host(
        json!({"label": "dev", "host": "192.0.2.2", "user": "u", "keyPath": "/k"}),
    )]);
    let far = Recorder::default();
    let tz = Tz::iana("Asia/Shanghai").unwrap();
    let _ = ask_json::<SkillReadCmd>("dev", &probe(), &tz, &table, &far)
        .await
        .expect_err("替身答的不是 JSON");
    let calls = far.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    // 组好的那一形（蛇形键，`DialRequest` 的形状）：地址 · 用户 · 钥匙照表，线上没交来的什么都不在里头。
    let d = &calls[0].0;
    assert_eq!(
        (&d["host"], &d["port"], &d["user"], &d["key_path"]),
        (&json!("192.0.2.2"), &json!(22), &json!("u"), &json!("/k"))
    );
    assert_eq!(d["endpoints"], json!([{"host": "192.0.2.2", "port": 22}]));
    assert!(
        d.get("machine").is_none() && d.get("prefer").is_none(),
        "交给对面的还是线上那一形：{d}"
    );
    // 期望值手写成字面量（不拿 `relay_route_core::backend_line` 去比它自己 —— 那样两侧同源，拿掉引号也恒绿）。
    // 那台后端恒在固定落点：`"$HOME"` 在那台上展开（fish 的双引号里同样展开），其后是安全字节。
    assert_eq!(
        calls[0].1,
        r#""$HOME"/.cc-monitor/bin/ccm -- '--skill-read' '--stdin-line' '--tz' 'Asia/Shanghai'"#
    );
    assert_eq!(
        calls[0].2.as_deref(),
        Some("{\"name\":\"it's\",\"project\":null}\n"),
        "入参类型序列化的那一份一行写进 stdin"
    );
}

/// 看的人就在这一台（终端里敲的那一趟）：转给那台的命令行里恒带 `--tz <这台的名>`；不带 ⇒ 那台按它自己的钟写。
#[tokio::test]
async fn a_viewer_on_this_machine_hands_its_zone_name_to_the_far_one() {
    let table = crate::dial::remote_ask::test_peers::named(&["dev"]);
    let far = Recorder::default();
    let here = Tz::named(crate::common::time::TZ_HERE).unwrap();
    let _ = ask_json::<SkillReadCmd>("dev", &probe(), &here, &table, &far)
        .await
        .expect_err("替身答的不是 JSON");
    let calls = far.calls.lock().unwrap().clone();
    let zone = crate::common::time::Tz::here().iana_name();
    assert!(
        calls[0].1.ends_with(&format!(" '--tz' '{zone}'")),
        "{}",
        calls[0].1
    );
}

/// ★ 判据 2：「每一台」＝ 机器表里「连这台」的那几台（照表里的先后）；对面的资产目录 id 按名字记、跟着出现在那一列里。
#[test]
fn every_machine_means_the_ones_the_table_connects_to() {
    let t = Table::of(vec![
        host(json!({"label": "a", "host": "a", "user": "u"})),
        host(json!({"label": "off", "host": "o", "user": "u", "connect": false})),
        host(json!({"label": "b", "host": "b", "user": "u"})),
    ]);
    assert_eq!(t.connected(), vec!["a", "b"]);
    assert!(t.has("off"), "不连的那台也在表里（点名问它照样问得到）");
    t.set_peer("b", "p");
    let rows: Vec<(String, Option<String>)> = reach_rows(&t)
        .into_iter()
        .map(|r| (r.origin.to_string(), r.machine))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("a".to_string(), None),
            ("b".to_string(), Some("p".to_string()))
        ]
    );
}

/// 机器表里那几格组不成请求 ⇒ 那一码照原样交出去（跳板成环不回落直连）；名字认不得 ⇒ `unknown_machine`；`"<local>"`（不经拨号）⇒ `unreachable`。
#[test]
fn a_dial_the_table_cannot_compose_says_why() {
    let t = Table::of(vec![
        host(json!({"label": "A", "host": "a", "user": "u", "jump": "B"})),
        host(json!({"label": "B", "host": "b", "user": "u", "jump": "A"})),
    ]);
    assert_eq!(t.dial("A").unwrap_err().code.as_deref(), Some("bad_jump"));
    assert_eq!(
        t.dial("C").unwrap_err().code.as_deref(),
        Some(UNKNOWN_MACHINE)
    );
    assert_eq!(
        t.dial(cmd_wire::LOCAL).unwrap_err().code.as_deref(),
        Some("unreachable")
    );
}

/// ★ 判据 4：命令行交给真 `sh`，每一格原样回来（带单引号 / 双引号 / `$HOME` / 反引号 / 空格 / 中文）。
#[cfg(unix)]
#[test]
fn a_real_posix_shell_reads_every_argument_back_verbatim() {
    let tricky = ["it's", "say \"hi\"", "$HOME", "`id`", "a b", "中文-项目"];
    let mut argv = vec!["%s\\n"];
    argv.extend(tricky.iter());
    // 落点是固定常量 ⇒ 把打头那一格换成 `printf` 再交给真 `sh`（量的是 argv 那几格的引号）。
    let line = relay_route_core::backend_line(&argv).replacen(
        relay_route_core::BACKEND_LANDING_SHELL,
        "printf",
        1,
    );
    assert!(line.starts_with("printf "), "命令行不以落点打头：{line}");
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(&line)
        .output()
        .expect("起 sh");
    assert!(out.status.success(), "sh 没跑通：{line}");
    let got: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        got,
        tricky.iter().map(|s| s.to_string()).collect::<Vec<_>>()
    );
    // 落点那一格在真 `sh` 里展开成「那台的家目录 ＋ `/.cc-monitor/bin/ccm`」（家目录带空格也不拆词）。
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!(
            "printf '%s' {}",
            relay_route_core::BACKEND_LANDING_SHELL
        ))
        .env("HOME", "/h o/me")
        .output()
        .expect("起 sh");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("/h o/me/{}", relay_route_core::BACKEND_LANDING_REL)
    );
}

// ═══ 外层被丢 ⇒ 内层服务任务一起收 ═══════════════════════════════════════════════════
//
// 守的要求（住址，纪律 19）：红线（逐字）「复用后它占掉共享连接一个槽永不释放，局部卡死升级成全局卡死」·
// 「在飞槽位一定回收」。
//（`spawn` 出去的任务，句柄被丢 = 脱钩；`task.abort()` 只写在正常返回那一支）。

/// 一个会在被丢时报信的哨兵（代表内层任务手里攥着的那一格）。
struct Sentinel(Option<tokio::sync::oneshot::Sender<()>>);
impl Drop for Sentinel {
    fn drop(&mut self) {
        if let Some(t) = self.0.take() {
            let _ = t.send(());
        }
    }
}
/// 一趟收全的替身结果（拨号核心 `uses::capture` 那一形）。
fn captured(stdout: &str, stderr: &str, exit_status: u32) -> crate::dial::Captured {
    crate::dial::Captured {
        stdout: stdout.into(),
        stderr: stderr.into(),
        ended: cmd_wire::machines::dial::CaptureEnd::Exited { code: exit_status },
    }
}

/// A4 ★ 远端永不答：外层 future 被丢（= 后端收到 `cancel` 打断了外层）⇒ 那一趟收全一起被丢、那一格放掉。
/// 另一向：正常答完 ⇒ 结果照常、那一格同样放掉。异源：真 tokio 期限 ＋ 哨兵（不看源码）。
#[tokio::test]
async fn an_abandoned_ask_takes_its_inner_task_down_with_it() {
    // ① 永不答：那一趟攥着哨兵、永远不回（远端不答的那一形）。
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let outer = pull_over_coded(async move {
        let _slot = Sentinel(Some(tx));
        std::future::pending::<Result<crate::dial::Captured, ssh_dial::DialFail>>().await
    });
    // 外层等一会儿还没答 ⇒ 调用方期限到点 ⇒ 外层被丢（`timeout` 到点即丢它）。
    let gave_up = tokio::time::timeout(std::time::Duration::from_millis(200), outer).await;
    assert!(gave_up.is_err(), "永不答的那一趟竟然答了");
    tokio::time::timeout(guard_core::wall::CEILING, rx)
        .await
        .expect("外层被丢 10 秒了，那一趟还攥着那一格 —— 它脱钩了（格永远占着）")
        .expect("哨兵没报信就没了");

    // ② 另一向：正常答完 ⇒ 结果照常，那一格同样放掉。
    let (tx2, rx2) = tokio::sync::oneshot::channel::<()>();
    let got = pull_over_coded(async move {
        let _slot = Sentinel(Some(tx2));
        Ok(captured("答", "", 0))
    })
    .await
    .map_err(|s| s.said);
    assert_eq!(got, Ok("答".to_string()));
    tokio::time::timeout(guard_core::wall::CEILING, rx2)
        .await
        .expect("答完 10 秒了，那一趟还在")
        .expect("哨兵没报信就没了");
}

/// 没开成（拨号核心的 `DialFail`）⇒ 那一句是「那台够不着」、带拨号核心写好的那一句。
#[tokio::test]
async fn a_capture_that_never_opened_says_unreachable_with_the_dial_words() {
    let e = pull_over_coded(async {
        Err(ssh_dial::DialFail {
            said: "拨号那一句".into(),
            detail: None,
            fingerprint: None,
            reason: None,
            key_type: None,
            expected_fingerprint: None,
            maybe_sent: false,
        })
    })
    .await
    .unwrap_err();
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (
            Some("unreachable"),
            copy_text("beRemoteAsk.run.unreachable", &[("why", "拨号那一句")]).as_str()
        ),
        "通道没开起来 ⇒ 码 `unreachable`（能证明没发出）"
    );
}

/// 那台的链路写出去之后断了（生产那一个对面收全那一趟：[`CaptureEnd::Dropped`]）。
struct Cut;

impl Remote for Cut {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        unreachable!("问那台走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        Box::pin(pull_over_coded(async {
            Ok(crate::dial::Captured {
                stdout: String::new(),
                stderr: "half".into(),
                ended: CaptureEnd::Dropped,
            })
        }))
    }
}

/// ★ 问一台、写出去之后断了 ⇒ 码 `unsure`（不是 `offline` · `unreachable`），那一句「与 <那台> 的链路中途中断 · 结果未知」点那台的名字。
#[tokio::test]
async fn a_link_cut_after_the_ask_went_out_is_unsure_and_names_the_machine() {
    let table = crate::dial::remote_ask::test_peers::named(&["box1"]);
    let e = ask_json::<SkillReadCmd>("box1", &probe(), &Tz::default(), &table, &Cut)
        .await
        .unwrap_err();
    assert_eq!(
        (e.code.as_deref(), e.said.as_str(), e.raw.as_deref()),
        (
            Some(UNSURE),
            copy_text("beRemoteAsk.run.linkCut", &[("machine", "box1")]).as_str(),
            Some("half")
        )
    );
}

/// 交给 capture 的 stdin 真进了拨号请求的 `capture.stdin`（缺席 = 一个字节不写），
/// 命令原样、用法是 capture —— 生产那一个对面（`DialRemote`）就是拿这份请求去跑 `ssh_dial::uses::capture` 的。
/// ⚠ 买不到：「写进远端进程 stdin」那一跳要真 sshd（不进门禁）。
#[test]
fn a_capture_dial_carries_the_stdin_line_verbatim_and_only_when_given() {
    let dial = Table::of(vec![
        <crate::dial::Host as serde::Deserialize>::deserialize(
            &json!({"label": "h", "host": "h", "port": 22, "user": "u", "keyPath": "/k"}),
        )
        .unwrap(),
    ])
    .dial("h")
    .unwrap();
    let with = crate::dial::remote_ask::for_capture(
        &dial,
        "'/b' '--x'".into(),
        Some("{\"a\":1}\n".into()),
    )
    .expect("拼得出请求");
    assert_eq!(with.command, "'/b' '--x'");
    assert_eq!(with.use_, crate::dial::Use::Capture);
    assert!(!with.stages && !with.probe, "一次性 capture 走池、不要阶段");
    let cap = with.capture.expect("capture 参数在");
    assert_eq!(
        cap.stdin.as_deref(),
        Some("{\"a\":1}\n"),
        "载荷没进 capture.stdin"
    );
    assert_eq!(
        cap.abort_marker.as_deref(),
        Some(cmd_wire::machines::dial::OLD_BACKEND_MARKER)
    );
    let without =
        crate::dial::remote_ask::for_capture(&dial, "'/b'".into(), None).expect("拼得出请求");
    assert_eq!(
        without.capture.expect("capture 参数在").stdin,
        None,
        "没给 stdin 却写了"
    );
}

/// ★ 远端那一跳没成时**那台的信封整份交回**：那台 CLI 面的失败信封（`cmd_wire::failed::Failed`）里的那一句 · 码 ·
/// 写好的详情 · data 原样进 [`Said`]（详情进 `written`，投出去照抄）；信封读不出来（不是 JSON）⇒ 码缺席、那一句只说后端报错。
#[tokio::test]
async fn a_failed_remote_command_hands_back_its_whole_envelope() {
    let run = |stderr: String| pull_over_coded(async move { Ok(captured("", &stderr, 2)) });
    let envelope = cmd_wire::failed::Failed {
        code: "stale".to_string(),
        said: "envelope-said".to_string(),
        detail: "envelope-detail-written-there".to_string(),
        data: Some(json!({"k": 1})),
    };
    let e = run(serde_json::to_string(&envelope).unwrap())
        .await
        .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("stale"));
    assert_eq!(e.said, "envelope-said", "{e:?}");
    assert_eq!(
        e.written.as_deref(),
        Some("envelope-detail-written-there"),
        "那台写好的详情丢了：{e:?}"
    );
    assert_eq!(e.data, Some(json!({"k": 1})));
    // 那台没写详情（空串）⇒ 不带 `written`（投出去按这台写一份）。
    let bare = cmd_wire::failed::Failed {
        detail: String::new(),
        data: None,
        ..envelope
    };
    let e = run(serde_json::to_string(&bare).unwrap())
        .await
        .unwrap_err();
    assert_eq!(
        (e.said.as_str(), e.written.as_deref()),
        ("envelope-said", None)
    );
    let run = |stderr: &'static str| pull_over_coded(async move { Ok(captured("", stderr, 2)) });
    // 不是信封的原样 stderr：句子只说「后端报错」，那台的原话只进原话、不上句子。
    let e = run("bash: boom").await.unwrap_err();
    assert_eq!(e.code, None);
    assert_eq!(e.said, copy_text("beRemoteAsk.run.failed", &[]), "{e:?}");
    assert_eq!(e.raw.as_deref(), Some("bash: boom"), "{e:?}");
}

/// ★ 回包解不出（那台后端版本不同）⇒ 那一句只说版本不同，解码器那一句只进原话、不进那一句。
#[test]
fn a_reply_that_does_not_parse_keeps_the_decoder_words_in_the_raw() {
    let e = reply_of::<SkillReadReq>("devbox", "skill-read", json!({"name": 3}))
        .expect_err("半截回包也解出来了");
    assert_eq!(e.code.as_deref(), Some("backend_differs"));
    assert_eq!(e.said, copy_core::backend_differs("devbox"), "{e:?}");
    let raw = e.raw.expect("解码器那一句没进原话");
    assert!(raw.starts_with("skill-read: "), "{raw}");
    assert!(!e.said.contains(&raw), "原话进了那一句");
}

/// 那台常驻答的是一份带码 · 原话 · 写好的详情 · data 的失败（判据给定的那一份）。
struct Refusing(Said);

impl Remote for Refusing {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        let s = self.0.clone();
        Box::pin(async move { Err(s) })
    }
}

/// ★ 跨台那一跳（`hop`）整份交回：那台答了这条命令自己的码 ⇒ 那一句 · 原话 · 写好的详情 · data 照交；
/// 别的码 ⇒ 码换成 `offline`，那一句 · 原话 · 写好的详情照带，data 不带（形状归原来那个码）。
#[tokio::test]
async fn a_hop_hands_back_the_whole_failure_and_only_swaps_the_code() {
    use crate::dial::remote_ask::test_peers::{named, until};
    let lower = |code: &str| {
        Said::new(code, "lower-said".to_string())
            .and_raw(Some("lower-raw"))
            .with_written("lower-written".to_string())
            .with_data(json!({"k": 1}))
    };
    let table = named(&["box1"]);
    let ask = |code: &'static str| {
        let far = Refusing(lower(code));
        let table = &table;
        async move {
            hop::<SkillReadCmd>(
                &cmd_wire::Machine::named("box1"),
                &probe(),
                &["stale"],
                &Tz::default(),
                until(5_000),
                table,
                &far,
            )
            .await
            .expect_err("那台拒了却成了")
        }
    };
    let e = ask("stale").await;
    assert_eq!(e, lower("stale"), "这条命令自己的码 ⇒ 整份照交");
    // 能证明那条命令没到那台跑 ⇒ `offline`；不能证明的（那台答了码表外的码 · 写出去之后断 · 回包解不出）⇒ `unsure`。
    for (code, want) in [
        ("unreachable", "offline"),
        ("resident_absent", "offline"),
        ("unknown_command", "offline"),
        (UNKNOWN_MACHINE, "offline"),
        ("io_failed", UNSURE),
        (UNSURE, UNSURE),
        ("backend_differs", UNSURE),
        ("feature_off", UNSURE),
    ] {
        let e = ask(code).await;
        assert_eq!(e.code.as_deref(), Some(want), "{code}");
        assert_eq!(e.raw.as_deref(), Some("lower-raw"), "{code}：原话丢了");
        assert_eq!(
            e.written.as_deref(),
            Some("lower-written"),
            "{code}：写好的详情丢了"
        );
        assert_eq!(e.data, None, "{code}：换了码还带着原来那个码的 data");
    }
    // 机器表里没有那一台：一问都不发 ⇒ `offline`。
    let far = Refusing(lower("stale"));
    let e = hop::<SkillReadCmd>(
        &cmd_wire::Machine::named("nowhere"),
        &probe(),
        &["stale"],
        &Tz::default(),
        until(5_000),
        &table,
        &far,
    )
    .await
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("offline"));
    assert_eq!(
        Some(e.said),
        table.unknown("nowhere").map(|s| s.said),
        "换了码，那一句照旧说认不得这个名字"
    );
}

/// ★ 跨台那一跳写出去之后链路断了 ⇒ `unsure`（不是 `offline`），那一句点那台的名字、说结果未知。
#[tokio::test]
async fn a_hop_cut_after_the_ask_went_out_is_unsure() {
    let table = crate::dial::remote_ask::test_peers::named(&["box1"]);
    let e = hop::<SkillReadCmd>(
        &cmd_wire::Machine::named("box1"),
        &probe(),
        &["stale"],
        &Tz::default(),
        crate::dial::remote_ask::test_peers::until(5_000),
        &table,
        &Cut,
    )
    .await
    .unwrap_err();
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (
            Some(UNSURE),
            copy_text("beRemoteAsk.run.linkCut", &[("machine", "box1")]).as_str()
        )
    );
}

/// 拨号核心说 exec 交出去之后没开成、那台可能已在跑（`DialFail.maybe_sent`：没答复就断 · stdin 写到一半断）。
struct HalfSent;

impl Remote for HalfSent {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        Box::pin(pull_over_coded(async {
            Err(ssh_dial::DialFail {
                said: "stdin 写到一半断了".into(),
                detail: Some("拨号核心写好的详情".into()),
                fingerprint: None,
                reason: None,
                key_type: None,
                expected_fingerprint: None,
                maybe_sent: true,
            })
        }))
    }
}

/// ★ 结局三态：拨号核心说可能已发出（读了一半 stdin 就断）⇒ 跨台那一跳是 `unsure`、不是 `offline`；那一句点那台的名字，
/// 拨号核心那一句进原话、它写好的详情照带。
#[tokio::test]
async fn a_hop_whose_dial_may_have_sent_is_unsure_not_offline() {
    let table = crate::dial::remote_ask::test_peers::named(&["box1"]);
    let e = hop::<SkillReadCmd>(
        &cmd_wire::Machine::named("box1"),
        &probe(),
        &["stale"],
        &Tz::default(),
        crate::dial::remote_ask::test_peers::until(5_000),
        &table,
        &HalfSent,
    )
    .await
    .unwrap_err();
    assert_eq!(
        (
            e.code.as_deref(),
            e.said.as_str(),
            e.raw.as_deref(),
            e.written.as_deref()
        ),
        (
            Some(UNSURE),
            copy_text("beRemoteAsk.run.linkCut", &[("machine", "box1")]).as_str(),
            Some("stdin 写到一半断了"),
            Some("拨号核心写好的详情")
        )
    );
}

/// 那台一直不回话（写出去了、回话没来）。
struct Silent;

impl Remote for Silent {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        Box::pin(std::future::pending())
    }
}

/// ★ 跨台那一跳等回话超时 ⇒ `unsure`，那一句是「<那台> 回复超时 · <时长>」后面接「结果未知」。
#[tokio::test]
async fn a_hop_that_times_out_waiting_is_unsure() {
    let table = crate::dial::remote_ask::test_peers::named(&["box1"]);
    let e = hop::<SkillReadCmd>(
        &cmd_wire::Machine::named("box1"),
        &probe(),
        &["stale"],
        &Tz::default(),
        crate::dial::remote_ask::test_peers::until(50),
        &table,
        &Silent,
    )
    .await
    .unwrap_err();
    let waited =
        crate::wire::listen::call_timed_out("box1", crate::platform::child::Deadline::millis(50));
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (
            Some(UNSURE),
            copy_text("beRemoteAsk.run.overrun", &[("why", &waited)]).as_str()
        )
    );
}

/// 扇出写命令问一台（`ask_apiece`）没问成的那一格，照 `three_state` 换成结局三态：只问 box1 一台，`far` 照它答。
async fn apiece_cell(far: &dyn Remote, wait_ms: u64) -> Said {
    let table = crate::dial::remote_ask::test_peers::named(&["box1"]);
    let asks = vec![(
        cmd_wire::Machine::named("box1"),
        SkillReadReq {
            name: "x".to_string(),
            project: None,
        },
    )];
    let mut got = ask_apiece::<SkillReadCmd, _, _, _>(
        asks,
        |_: SkillReadReq| async { Err(Said::from("here")) },
        &Tz::default(),
        crate::dial::remote_ask::test_peers::until(wait_ms),
        &table,
        far,
    )
    .await
    .expect("问得出去");
    let (_, cell) = got.pop().expect("一台一格");
    three_state(cell.expect_err("那台没答却成了"), &["stale"])
}

/// ★ 结局三态：扇出写命令问一台、等回话超时 ⇒ 换成三态是 `unsure`（不是 `offline` · `timed_out`），那一句套「结果未知」。
#[tokio::test]
async fn a_fanned_out_ask_that_times_out_is_unsure() {
    let e = apiece_cell(&Silent, 50).await;
    let waited =
        crate::wire::listen::call_timed_out("box1", crate::platform::child::Deadline::millis(50));
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (
            Some(UNSURE),
            copy_text("beRemoteAsk.run.overrun", &[("why", &waited)]).as_str()
        )
    );
}

/// 那台答了，回包却不是一行 JSON。
struct Garbled;

impl Remote for Garbled {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        unreachable!("问常驻走 run_coded")
    }

    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        Box::pin(async { Ok("not json\n".to_string()) })
    }
}

/// ★ 结局三态：扇出写命令问一台、回包解不出 ⇒ 换成三态是 `unsure`（那台已经跑过、结果读不懂），那一句照原来那句。
#[tokio::test]
async fn a_fanned_out_ask_whose_reply_does_not_parse_is_unsure() {
    let e = apiece_cell(&Garbled, 5_000).await;
    assert_eq!(
        (e.code.as_deref(), e.said.as_str()),
        (Some(UNSURE), copy_core::reply_unreadable("box1").as_str())
    );
}

/// 问别台缺期限 · capture 那一份读不回来（契约错）都交整份：那一句只有「请求格式不对」，诊断进原话。
#[tokio::test]
async fn contract_refusals_keep_their_diagnostic_as_raw() {
    use crate::dial::remote_ask::test_peers::Peers;
    let say = copy_core::copy_text("beContract.malformed.say", &[]);
    let peers = Peers::new(&[]);
    let table = Peers::table(&["box1"]);
    let asks = vec![(
        cmd_wire::Machine::named("box1"),
        SkillReadReq {
            name: "x".to_string(),
            project: None,
        },
    )];
    let e = ask_apiece::<SkillReadCmd, _, _, _>(
        asks,
        |_: SkillReadReq| async { Err(Said::from("here")) },
        &Tz::default(),
        None,
        &table,
        &peers,
    )
    .await
    .map(|_| ())
    .unwrap_err();
    assert_eq!(e.said, say);
    assert!(
        e.raw.as_deref().unwrap_or_default().contains("within_ms"),
        "诊断没进原话：{e:?}"
    );
    let e = crate::dial::remote_ask::for_capture(&json!({"use": 7}), "'/b'".into(), None)
        .map(|_| ())
        .unwrap_err();
    assert_eq!(e.said, say);
    assert!(
        e.raw
            .as_deref()
            .unwrap_or_default()
            .contains("dial request unreadable"),
        "capture 那一份丢了原话：{e:?}"
    );
}

/// ★ 每台各一份入参：本机那一份交给本机那一问，别的台各自 stdin 里是给它的那一份（照先后、一台一格）。
#[tokio::test]
async fn each_machine_gets_its_own_args() {
    use crate::dial::remote_ask::test_peers::{until, Peers};
    let ask = |name: &str| SkillReadReq {
        name: name.to_string(),
        project: None,
    };
    let peers = Peers::new(&[]);
    let table = Peers::table(&["box1", "box2"]);
    let seen = StdMutex::new(None::<String>);
    let asks = vec![
        (cmd_wire::Machine::named("box2"), ask("for-box2")),
        (cmd_wire::Machine::local(), ask("for-here")),
        (cmd_wire::Machine::named("box1"), ask("for-box1")),
    ];
    let got = ask_apiece::<SkillReadCmd, _, _, _>(
        asks,
        |r: SkillReadReq| {
            *seen.lock().unwrap() = Some(r.name.clone());
            async { Err(Said::from("here")) }
        },
        &Tz::default(),
        until(5_000),
        &table,
        &peers,
    )
    .await
    .expect("问得出去");
    let order: Vec<String> = got.iter().map(|(m, _)| m.to_string()).collect();
    assert_eq!(
        order,
        vec![
            "box2".to_string(),
            cmd_wire::LOCAL.to_string(),
            "box1".to_string()
        ]
    );
    assert_eq!(seen.lock().unwrap().as_deref(), Some("for-here"));
    let mut names: Vec<String> = peers
        .asked()
        .iter()
        .map(|(_, line)| {
            line["args"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    names.sort();
    assert_eq!(names, vec!["for-box1".to_string(), "for-box2".to_string()]);
}
