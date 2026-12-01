use super::*;
use crate::host::tmux::{parse_clients, parse_rows};
use serde_json::{json, Value};
use std::process::Command;

// 判据照线上那一份说话：入参是帧里的 JSON（解入参同 typed 分派那一步：形状不对 ⇒ `bad_args`），回包是写上线的那一份 JSON。
fn req<R: serde::de::DeserializeOwned>(args: &Value) -> Result<R, Said> {
    serde_json::from_value(args.clone()).map_err(|e| {
        crate::common::said::Said::new(
            "bad_args",
            crate::common::contract::malformed_said(&e.to_string()),
        )
    })
}

fn val<T: serde::Serialize>(t: T) -> Value {
    serde_json::to_value(t).unwrap()
}

fn list_on(on: On<'_>, args: &Value) -> Result<Value, Said> {
    super::list_on(on, &req(args)?).map(val)
}

fn preview_on(on: On<'_>, args: &Value, tz: &crate::common::time::Tz) -> Result<Value, Said> {
    super::preview_on(on, &req(args)?, tz).map(val)
}

fn input_on(on: On<'_>, args: &Value) -> Result<Value, Said> {
    super::input_on(on, &req(args)?).map(val)
}

fn input_of(args: &Value) -> Result<Input, Said> {
    super::input_of(&req(args)?, &[])
}

fn terminal_json(r: &TermRow, clients: &[(String, u64, u64)], who: Option<&str>) -> Value {
    val(super::terminal_json(r, clients, who))
}

fn list_reply(
    rows: &[TermRow],
    clients: &[(String, u64, u64)],
    complete: bool,
    who: Option<&str>,
) -> Value {
    val(super::list_reply(rows, clients, complete, who))
}

fn preview_reply(view: &View, color: bool, capped: bool, text: &str) -> Value {
    val(super::preview_reply(view, color, capped, text))
}

fn refused_of(why: &str) -> Refused {
    serde_json::from_value(json!(why)).unwrap_or_else(|_| panic!("不是原因码：{why}"))
}

fn input_reply(result: &str, why: Option<&str>, screen: Option<&str>) -> Value {
    val(super::input_reply(
        serde_json::from_value(json!(result)).unwrap(),
        why.map(refused_of),
        screen,
    ))
}

fn no_said(why: &str) -> String {
    super::no_said(refused_of(why))
}

fn row(id: &str, name: &str, sid: &str, client: &str, program: &str) -> TermRow {
    TermRow {
        host: crate::wire::TerminalHost::Tmux,
        id: id.into(),
        pane: None,
        shared: false,
        name: name.into(),
        windows: 1,
        activity: 100,
        sid: sid.into(),
        agent: if sid.is_empty() {
            String::new()
        } else {
            "claude".into()
        },
        client: client.into(),
        program: program.into(),
        cwd: "/p".into(),
        title: "t".into(),
        input: crate::host::Input::Shared,
    }
}

fn golden() -> Value {
    serde_json::from_str(include_str!(
        "../../../../__fixtures__/terminals.golden.json"
    ))
    .expect("金样读不懂")
}

/// 名单原文 ⇒ 行：读得懂的按名字排好；读不懂的不猜、记成「没报全」。
#[test]
fn the_list_reads_only_well_formed_rows_and_says_when_it_is_partial() {
    let (rows, odd) = parse_rows("$2\t%2\t1\t1\tb-cc\t1\t5\t\t\t\tbash\t/b\tt\n$1\t%1\t1\t1\ta-cc\t2\t6\ts\tclaude\tccm\tclaude\t/a\twith\ttab\n");
    assert!(!odd);
    assert_eq!(
        rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["a-cc", "b-cc"]
    );
    assert_eq!(
        rows[0].title, "with\ttab",
        "标题是最后一格自由文本，里面的 TAB 不许把它切断"
    );
    assert_eq!(rows[0].windows, 2);
    for bad in [
        "x\t%0\t1\t1\tno-dollar\t1\t1\t\t\t\tsh\t/\tt\n",
        "$1\tno-pct\t1\t1\tn\t1\t1\t\t\t\tsh\t/\tt\n",
        "$1\t%1\t1\t1\tshort\t1\n",
        "$1\t%1\t1\t1\tn\tW\t1\t\t\t\tsh\t/\tt\n",
    ] {
        let (rows, odd) = parse_rows(bad);
        assert!(rows.is_empty() && odd, "{bad:?}");
    }
}

/// 一个 tmux 会话里几个窗格各跑一个 claude：每个挂着 sid 的窗格各是一个终端（句柄带窗格、对它下手），活动窗格是个 shell 也不影响；
/// 同一个 sid 挂在几个窗格上（会话那一级的旧标签往下透）只算一个；一个都没挂的会话还是一个终端（看它当前的窗格）。
#[test]
fn each_pane_that_carries_a_sid_is_its_own_terminal() {
    let text = "$1\t%1\t0\t1\ttwo-cc\t1\t9\tsid-a\tclaude\tccm\tclaude\t/p\ta\n\
                $1\t%2\t0\t1\ttwo-cc\t1\t9\tsid-b\tclaude\tccm\tclaude\t/p\tb\n\
                $1\t%3\t1\t1\ttwo-cc\t1\t9\t\tclaude\tccm\tbash\t/p\tsh\n\
                $2\t%4\t0\t1\told-cc\t1\t9\tsid-l\t\t\tbash\t/q\tx\n\
                $2\t%5\t1\t1\told-cc\t1\t9\tsid-l\t\t\tclaude\t/q\ty\n\
                $3\t%6\t0\t1\tplain\t1\t9\t\t\t\tvim\t/r\tv\n\
                $3\t%7\t1\t1\tplain\t1\t9\t\t\t\tbash\t/r\tw\n";
    let (rows, odd) = parse_rows(text);
    assert!(!odd);
    let got: Vec<(String, &str, &str, bool)> = rows
        .iter()
        .map(|r| (r.handle(), r.target(), r.sid.as_str(), r.shared))
        .collect();
    assert_eq!(
        got,
        vec![
            ("tmux-2-5".to_string(), "%5", "sid-l", false),
            ("tmux-3".to_string(), "$3", "", false),
            ("tmux-1-1".to_string(), "%1", "sid-a", true),
            ("tmux-1-2".to_string(), "%2", "sid-b", true),
        ]
    );
    assert_eq!(rows[1].program, "bash", "没挂 sid 的会话看它当前的窗格");
    let t = |h: Option<&str>, s: Option<&str>| target(h, s).expect("形状对");
    assert_eq!(find(&rows, &t(None, Some("sid-b"))), Found::One(&rows[3]));
    // 结束得了：同会话里还有别的 claude ⇒ 只关这一个窗格（不看窗口数）。
    let mut wide = rows[2].clone();
    wide.windows = 3;
    assert_eq!(terminal_json(&wide, &[], None)["can"]["end"], true);
}

/// 目标恰好给一个；句柄与 sid 只在名单里对，对不上就是「不在名单」，同一个 sid 落在两个终端上不猜。
#[test]
fn a_target_is_one_handle_or_one_sid_from_the_list_and_nothing_else() {
    let long = "x".repeat(300);
    for (h, s) in [
        (None, None),
        (Some("tmux-1"), Some("s")),
        (Some(""), None),
        (None, Some(long.as_str())),
    ] {
        assert_eq!(
            target(h, s).map_err(|e| e.code),
            Err(Some("bad_target".to_string())),
            "{h:?} {s:?}"
        );
    }
    let rows = vec![
        row("$1", "a-cc", "s1", "", "claude"),
        row("$2", "b-cc", "s2", "", "claude"),
        row("$3", "c-cc", "s2", "", "claude"),
    ];
    let t = |h: Option<&str>, s: Option<&str>| target(h, s).expect("形状对");
    assert_eq!(find(&rows, &t(Some("tmux-1"), None)), Found::One(&rows[0]));
    assert_eq!(find(&rows, &t(None, Some("s1"))), Found::One(&rows[0]));
    assert_eq!(find(&rows, &t(None, Some("s2"))), Found::Ambiguous);
    // 任意 tmux 目标串不是句柄：一律「不在名单」，到不了 tmux。
    for raw in ["$1", "=a-cc:", "a-cc", "%0", "tmux-1 ", "tmux-9"] {
        assert_eq!(find(&rows, &t(Some(raw), None)), Found::NotKnown, "{raw}");
    }
}

/// 送字与送键分开、恰好一个；键只认那张有限键表；字面字不许夹控制字符（换行、制表除外）。
#[test]
fn text_and_keys_are_separate_and_keys_come_from_a_closed_table() {
    assert_eq!(
        input_of(&json!({ "text": "/usage" })),
        Ok(Input::Text {
            text: "/usage".into(),
            enter: true
        })
    );
    assert_eq!(
        input_of(&json!({ "text": "2", "enter": false })),
        Ok(Input::Text {
            text: "2".into(),
            enter: false
        })
    );
    for (wire, tmux) in KEYS {
        assert_eq!(input_of(&json!({ "key": wire })), Ok(Input::Key(tmux)));
    }
    let wires: Vec<&str> = KEYS.iter().map(|(w, _)| *w).collect();
    assert_eq!(
        wires,
        [
            "esc",
            "ctrl-c",
            "ctrl-d",
            "up",
            "down",
            "left",
            "right",
            "tab",
            "shift-tab",
            "enter",
            "backspace",
            "page-up",
            "page-down"
        ]
    );
    for bad in [
        json!({}),
        json!({ "text": "a", "key": "esc" }),
        json!({ "key": "C-c" }),
        json!({ "key": "\u{1b}[A" }),
        json!({ "key": "esc", "enter": true }),
        json!({ "text": "" }),
        json!({ "text": "a\u{1b}b" }),
        json!({ "text": "a", "enter": "yes" }),
    ] {
        assert_eq!(
            input_of(&bad).map_err(|e| e.code),
            Err(Some("bad_args".to_string())),
            "{bad}"
        );
    }
}

/// 名单那一行的 `mine` / `can` 与身份门同一个判断：别的前端起的只读；自己起的能动；用户终端起的照名字规则。
#[test]
fn each_row_says_whether_this_caller_may_act_on_it() {
    let shared = row("$1", "demo-cc", "s", "ccm", "claude");
    let theirs = row("$2", "pipe-x", "s2", "mobile", "claude");
    let plain = row("$3", "work", "", "", "bash");
    let mut wide = row("$4", "w-cc", "", "", "vim");
    wide.windows = 2;
    let see = |r: &TermRow, who: Option<&str>| terminal_json(r, &[], who);
    assert_eq!(
        see(&shared, Some("mobile"))["started_by"],
        json!({ "client": "ccm", "mine": true })
    );
    assert_eq!(
        see(&theirs, None)["started_by"],
        json!({ "client": "mobile", "mine": false })
    );
    assert_eq!(
        see(&theirs, None)["can"]["input"],
        json!({ "no": "not_yours", "said": no_said("not_yours") })
    );
    assert_eq!(see(&theirs, Some("mobile"))["can"]["input"], json!(true));
    assert_eq!(
        see(&plain, None)["can"]["end"],
        json!({ "no": "not_managed", "said": no_said("not_managed") })
    );
    assert_eq!(see(&plain, None)["started_by"]["client"], Value::Null);
    assert_eq!(
        see(&wide, None)["can"]["end"],
        json!({ "no": "other_windows", "said": no_said("other_windows") })
    );
    assert_eq!(see(&wide, None)["can"]["input"], json!(true));
    assert_eq!(see(&plain, None)["state"], "idle");
    assert_eq!(
        see(&row("$5", "x-cc", "s", "", "zsh"), None)["state"],
        "program_exited"
    );
    assert_eq!(see(&shared, None)["state"], "running");
    assert_eq!(see(&shared, None)["title"], "t");
    assert_eq!(
        see(&plain, None)["title"],
        "bash",
        "没会话 ⇒ 标题是前台程序"
    );
    assert!(see(&plain, None).get("session").is_none());
    assert_eq!(
        see(&shared, None)["session"],
        json!({ "sid": "s", "agent": "claude" })
    );
    for r in [&shared, &theirs, &plain] {
        let t = see(r, None);
        assert!(
            !t.to_string().contains(&r.id),
            "回话里漏出了 tmux 目标串：{t}"
        );
    }
}

/// 窗格前台判法只有一种（agent 的进程名表 `agents::is_agent_process`）：名单那一格的状态与 `sessions-where` 认窗格时的 `agent`
/// 说法一致 —— 前台是 `vim` 的、挂着 sid 的窗格两边都说 agent 不在前台（程序已退出），不是一边「在跑」一边「只剩 shell」。
#[test]
fn the_list_and_sessions_where_judge_the_foreground_the_same_way() {
    for program in ["vim", "bash", "htop", "claude", "node", "codex"] {
        let agent = crate::agents::is_agent_process(program);
        let state =
            terminal_json(&row("$1", "a-cc", "s", "ccm", program), &[], None)["state"].clone();
        assert_eq!(
            state,
            if agent { "running" } else { "program_exited" },
            "前台 {program}：名单说 {state}，sessions-where 说 agent={agent}"
        );
        let plain = terminal_json(&row("$2", "work", "", "", program), &[], None)["state"].clone();
        assert_eq!(
            plain, "idle",
            "没挂 sid 的窗格没会话，前台 {program} 也一样"
        );
    }
    assert!(
        !crate::agents::is_agent_process("vim"),
        "夹具：vim 不在任何一家的进程名表里"
    );
    assert!(
        crate::agents::is_agent_process("codex"),
        "codex 登记了进程名"
    );
}

/// 带颜色那一屏 ⇒ 纯文字 ＋ 属性段；指纹不看颜色（带不带颜色抓的同一屏指纹相同）。
#[test]
fn colours_become_spans_and_the_fingerprint_ignores_them() {
    let mut st = Style::default();
    let (text, spans) = parse_line(
        "\u{1b}[1;31mab\u{1b}[0mcd\u{1b}[38;5;196me\u{1b}[48;2;1;2;3mf\u{1b}]8;;http://x\u{7}g",
        &mut st,
    );
    assert_eq!(text, "abcdefg");
    assert_eq!(
        val(spans),
        json!([
            { "from": 0, "to": 2, "fg": "red", "bold": true },
            { "from": 4, "to": 5, "fg": "#ff0000" },
            { "from": 5, "to": 7, "fg": "#ff0000", "bg": "#010203" },
        ])
    );
    let plain = |t: &str| -> Vec<String> {
        let mut s = Style::default();
        split_lines(t)
            .into_iter()
            .map(|l| parse_line(l, &mut s).0)
            .collect()
    };
    assert_eq!(
        fingerprint(&plain("\u{1b}[32mok\u{1b}[0m  \nnext\n"), 2),
        fingerprint(&plain("ok\nnext\n"), 2)
    );
    assert_ne!(
        fingerprint(&plain("ok\nnext\n"), 2),
        fingerprint(&plain("ok\nnexT\n"), 2)
    );
    assert_eq!(
        fingerprint(&plain("old\nok\nnext\n"), 2),
        fingerprint(&plain("ok\nnext\n"), 2),
        "只看可见那几行"
    );
}

/// 金样：请求过解析、原料喂纯构造器 == 成品（码集合 == 注册表那一条要命令表，住 `on_upper_tests.rs`）。
#[test]
fn the_products_match_the_golden() {
    let g = golden();
    let l = &g["terminals-list"];
    let (rows, odd) = parse_rows(l["panes"].as_str().unwrap());
    let clients = parse_clients(l["clients"].as_str().unwrap());
    let asked: TerminalsListReq = req(&l["request"]).expect("金样的请求样例解得出");
    let who =
        crate::control::sessions::terminals::gate::requester(asked.client.as_deref()).unwrap();
    let got = list_reply(&rows, &clients, !odd, who.as_deref());
    assert_eq!(
        got,
        l["reply"],
        "terminals-list 成品：{}",
        serde_json::to_string_pretty(&got).unwrap()
    );

    let p = &g["terminal-preview"];
    let req = &p["request"];
    assert!(target(req["terminal"].as_str(), req["sid"].as_str()).is_ok());
    let geo = &p["geometry"];
    let view = View {
        text: p["capture"].as_str().unwrap().into(),
        cols: geo["cols"].as_u64().unwrap() as u32,
        rows: geo["rows"].as_u64().unwrap() as u32,
        cursor_x: geo["x"].as_u64().unwrap() as u32,
        cursor_y: geo["y"].as_u64().unwrap() as u32,
        cursor_visible: geo["visible"].as_bool().unwrap(),
    };
    let got = preview_reply(&view, true, false, p["captured_at_text"].as_str().unwrap());
    assert_eq!(
        got,
        p["reply"],
        "terminal-preview 成品：{}",
        serde_json::to_string_pretty(&got).unwrap()
    );

    let i = &g["terminal-input"];
    for r in i["requests"].as_array().unwrap() {
        assert!(
            target(r["terminal"].as_str(), r["sid"].as_str()).is_ok() && input_of(r).is_ok(),
            "{r}"
        );
    }
    let built = [
        input_reply("delivered", None, None),
        input_reply("refused", Some("screen_changed"), Some("0000000000000000")),
        input_reply("unsure", None, None),
    ];
    assert_eq!(serde_json::to_value(built).unwrap(), i["replies"]);
}

// ═══ 真 tmux（隔离 socket，显式 `-S`；不碰任何默认 socket；收尾按 server 的 pid 收）═══

struct Iso {
    sock: std::path::PathBuf,
}

impl Iso {
    fn new(tag: &str) -> Iso {
        let dir = std::env::temp_dir().join(format!("ccm-term-{}-{tag}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        Iso {
            sock: dir.join("s"),
        }
    }
    fn on(&self) -> On<'_> {
        On {
            socket: self.sock.to_str(),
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
    /// 起一个会话：前台一个 `cat`（回显打进去的字），可选声明 `@ccm_client` / 设 `@ccm_sid`。
    fn session(&self, name: &str, client: &str, sid: &str) {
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
        if !client.is_empty() {
            self.tmux(&[
                "set-option",
                "-t",
                &format!("={name}:"),
                "@ccm_client",
                client,
            ]);
        }
        if !sid.is_empty() {
            self.tmux(&["set-option", "-t", &format!("={name}:"), "@ccm_sid", sid]);
        }
    }
    fn handle_of(&self, name: &str) -> String {
        let l = list_on(self.on(), &json!({})).expect("名单");
        l["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("名单里没有 {name}：{l}"))["terminal"]
            .as_str()
            .unwrap()
            .to_string()
    }
    /// 有界等待（夹具侧）：那一屏里出现了 `needle`。
    fn shows(&self, handle: &str, needle: &str) -> bool {
        self.shows_times(handle, needle, 1)
    }
    /// 有界等待（夹具侧）：那一屏里 `needle` 至少出现了 `times` 次。
    fn shows_times(&self, handle: &str, needle: &str, times: usize) -> bool {
        guard_core::wall::rounds().any(|_| {
            let p = preview_on(
                self.on(),
                &json!({ "terminal": handle, "color": false }),
                &Default::default(),
            );
            let hit = p.is_ok_and(|v| v["lines"].to_string().matches(needle).count() >= times);
            if !hit {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            hit
        })
    }
}

impl Drop for Iso {
    fn drop(&mut self) {
        let o = self.tmux(&["display-message", "-p", "#{pid}"]);
        let pid = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if pid.chars().all(|c| c.is_ascii_digit()) && !pid.is_empty() {
            let _ = Command::new("kill").arg(&pid).status();
        }
        let _ = std::fs::remove_dir_all(self.sock.parent().unwrap());
    }
}

/// 真 tmux 上走一遍：名单有它 · 抓一屏 · 送字真进去 · 送键 · 画面变了不送 · 别的前端的不送 · 句柄之外的串到不了 tmux。
#[test]
fn on_a_real_tmux_the_three_commands_do_what_they_say() {
    let iso = Iso::new("live");
    iso.session("mif-cc", "", "");
    iso.session("pipe-x", "mobile", "sid-p");
    let h = iso.handle_of("mif-cc");
    let theirs = iso.handle_of("pipe-x");

    let l = list_on(iso.on(), &json!({})).unwrap();
    assert_eq!(l["complete"], true);
    assert_eq!(l["terminals"].as_array().unwrap().len(), 2);

    // 送字：原样进去（`--` 打头的也不被当成 tmux 的旗），回 delivered。
    let r = input_on(iso.on(), &json!({ "terminal": h, "text": "--zq7-marker" })).unwrap();
    assert_eq!(r, input_reply("delivered", None, None));
    assert!(iso.shows(&h, "--zq7-marker"), "送进去的字没出现在那一屏里");
    // 多行按粘贴送。
    let r = input_on(
        iso.on(),
        &json!({ "terminal": h, "text": "l1-zq\nl2-zq", "enter": true }),
    )
    .unwrap();
    assert_eq!(r["result"], "delivered");
    // 等到 `cat` 把最后一行吐回来（回显一次 ＋ `cat` 自己印一次 = 两次）：只等回显那一次，`cat` 那一行可能还在路上，
    //   下面两次抓屏之间画面会变（负载 40–130 时并发跑红过：带色 / 不带色指纹不同 · 带着旧指纹送被拒成 screen_changed）。
    assert!(
        iso.shows_times(&h, "l2-zq", 2),
        "cat 没把多行粘贴的最后一行印回来"
    );

    // 抓一屏：带色与不带色同一屏指纹相同；尺寸是那个窗格的。
    let a = preview_on(
        iso.on(),
        &json!({ "terminal": h, "color": true }),
        &Default::default(),
    )
    .unwrap();
    let b = preview_on(
        iso.on(),
        &json!({ "terminal": h, "color": false }),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(a["screen"], b["screen"]);
    assert_eq!(
        (a["cols"].as_u64(), a["rows"].as_u64()),
        (Some(80), Some(10))
    );
    assert!(b["lines"][0].get("spans").is_none());
    let big = preview_on(
        iso.on(),
        &json!({ "terminal": h, "scrollback": 999_999 }),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(big["capped"], true);

    // 看见的那一屏没变 ⇒ 送；变了 ⇒ 不送、交回新指纹。
    let seen = b["screen"].as_str().unwrap();
    let r = input_on(
        iso.on(),
        &json!({ "terminal": h, "text": "keep-zq", "enter": false, "seen_screen": seen }),
    )
    .unwrap();
    assert_eq!(r["result"], "delivered");
    assert!(iso.shows(&h, "keep-zq"));
    let r = input_on(
        iso.on(),
        &json!({ "terminal": h, "text": "never-zq", "seen_screen": seen }),
    )
    .unwrap();
    assert_eq!(r["result"], "refused");
    assert_eq!(r["why"], "screen_changed");
    assert_eq!(r["said"], no_said("screen_changed"));
    assert_ne!(r["screen"], json!(seen));

    // 送键：ctrl-c 把前台的 cat 停掉 ⇒ 那个会话随之结束、从名单里消失。
    let r = input_on(iso.on(), &json!({ "terminal": h, "key": "ctrl-c" })).unwrap();
    assert_eq!(r["result"], "delivered");
    let gone = guard_core::wall::rounds().any(|_| {
        let l = list_on(iso.on(), &json!({})).unwrap();
        let still = l["terminals"].to_string().contains("mif-cc");
        if still {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        !still
    });
    assert!(gone, "ctrl-c 没送到（cat 还在）");

    // 别的前端起的：不报自己 / 报错了都不送；报对了才送。
    for who in [json!(null), json!("desktop")] {
        let mut args = json!({ "terminal": theirs, "text": "nope-zq" });
        if !who.is_null() {
            args["client"] = who;
        }
        assert_eq!(
            input_on(iso.on(), &args).unwrap(),
            input_reply("refused", Some("not_yours"), None)
        );
    }
    let r = input_on(
        iso.on(),
        &json!({ "sid": "sid-p", "text": "mine-zq", "client": "mobile" }),
    )
    .unwrap();
    assert_eq!(r["result"], "delivered");
    assert!(iso.shows(&theirs, "mine-zq"));
    let p = preview_on(
        iso.on(),
        &json!({ "terminal": theirs, "color": false }),
        &Default::default(),
    )
    .unwrap();
    assert!(
        !p["lines"].to_string().contains("nope-zq"),
        "被拒的那两次还是打进去了"
    );

    // 句柄之外的串：不在名单 ⇒ 不送、不抓。
    for raw in ["=pipe-x:", "$1", "%0", "pipe-x"] {
        assert_eq!(
            input_on(iso.on(), &json!({ "terminal": raw, "text": "x" })).unwrap(),
            input_reply("refused", Some("not_known"), None)
        );
        assert_eq!(
            preview_on(iso.on(), &json!({ "terminal": raw }), &Default::default())
                .map_err(|e| e.code),
            Err(Some("not_known".to_string()))
        );
    }
}

/// 真 tmux：一个 tmux 会话里两个窗格各跑一个「claude」（`cat`，窗格级标签各挂一个 sid），活动窗格是另一个 ⇒
/// 名单里两个终端；按 sid 抓屏 / 送字都落在挂着它的那个窗格，另一个窗格一个字都没收到；
/// 名字不像我们铸的会话，sid 只挂在非活动窗格上（活动窗格是个没标签的）⇒ 身份按挂着 sid 的那个窗格判，照样送得进。
#[test]
fn on_a_real_tmux_a_sid_reaches_its_own_pane_not_the_active_one() {
    let iso = Iso::new("panes");
    let pane_of = |args: &[&str]| -> String {
        let o = iso.tmux(args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let new = |name: &str| {
        pane_of(&[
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
            "-P",
            "-F",
            "#{pane_id}",
            "cat",
        ])
    };
    let a = new("dual-cc");
    let b = pane_of(&[
        "split-window",
        "-t",
        "=dual-cc:",
        "-P",
        "-F",
        "#{pane_id}",
        "cat",
    ]);
    iso.tmux(&["set-option", "-p", "-t", &a, "@ccm_sid", "sid-a"]);
    iso.tmux(&["set-option", "-p", "-t", &b, "@ccm_sid", "sid-b"]);
    iso.tmux(&["select-pane", "-t", &b]);
    let c = new("box");
    let d = pane_of(&[
        "split-window",
        "-t",
        "=box:",
        "-P",
        "-F",
        "#{pane_id}",
        "cat",
    ]);
    iso.tmux(&["set-option", "-p", "-t", &c, "@ccm_sid", "sid-c"]);
    iso.tmux(&["select-pane", "-t", &d]);

    let l = list_on(iso.on(), &json!({})).unwrap();
    let sids: Vec<String> = l["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| format!("{}:{}", t["name"], t["session"]["sid"]))
        .collect();
    assert_eq!(
        sids,
        [
            "\"box\":\"sid-c\"",
            "\"dual-cc\":\"sid-a\"",
            "\"dual-cc\":\"sid-b\""
        ],
        "{l}"
    );
    let handle = |sid: &str| -> String {
        l["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["session"]["sid"] == sid)
            .unwrap()["terminal"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (ha, hb, hc) = (handle("sid-a"), handle("sid-b"), handle("sid-c"));

    // 按 sid 送字：落在 A 的窗格（活动的是 B）。
    let r = input_on(iso.on(), &json!({ "sid": "sid-a", "text": "to-a-zq" })).unwrap();
    assert_eq!(r, input_reply("delivered", None, None));
    assert!(iso.shows(&ha, "to-a-zq"), "送进去的字没出现在 A 那一屏");
    let shot_a = preview_on(
        iso.on(),
        &json!({ "sid": "sid-a", "color": false }),
        &Default::default(),
    )
    .unwrap();
    assert!(
        shot_a["lines"].to_string().contains("to-a-zq"),
        "按 sid 抓的不是 A 那一屏"
    );
    let shot_b = preview_on(
        iso.on(),
        &json!({ "terminal": hb, "color": false }),
        &Default::default(),
    )
    .unwrap();
    assert!(
        !shot_b["lines"].to_string().contains("to-a-zq"),
        "给 A 的字落进了活动窗格 B"
    );

    // 名字不像我们铸的、活动窗格没标签：按挂着 sid 的那个窗格判身份 ⇒ 送得进，且落在它上面。
    let r = input_on(iso.on(), &json!({ "sid": "sid-c", "text": "to-c-zq" })).unwrap();
    assert_eq!(r, input_reply("delivered", None, None));
    assert!(iso.shows(&hc, "to-c-zq"));
    let p = pane_of(&["capture-pane", "-p", "-t", &d]);
    assert!(!p.contains("to-c-zq"), "给 C 的字落进了活动窗格");
}

/// ★ 往会话说一句（`session-say` 那一条送字，[`super::say_on`]）：挂着这个 sid 的窗格前台是 shell（agent 已退）⇒ 一个字都不送，
/// 回「已经没了」（`ended`，`session-say` 照它恢复再送）；前台是 `claude` ⇒ 照送；前台是没登记进程名的那一家（`codex`）⇒ 也照送
/// （判不了的不当成没了）。前台叫什么照 tmux 的 `#{pane_current_command}`。
#[test]
fn on_a_real_tmux_a_line_for_a_session_goes_only_to_its_agent_not_to_the_shell_left_behind() {
    let iso = Iso::new("say");
    let new = |name: &str, cmd: &str, sid: &str| {
        let o = iso.tmux(&[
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
            cmd,
        ]);
        assert!(
            o.status.success(),
            "建会话失败：{}",
            String::from_utf8_lossy(&o.stderr)
        );
        iso.tmux(&["set-option", "-t", &format!("={name}:"), "@ccm_sid", sid]);
    };
    // 前台是 shell：agent 退了、只剩 shell 的样子。
    new("left-cc", "sh", "sid-left");
    // 前台进程名是 `claude` / `codex`（`exec -a` 改的是 argv[0]，tmux 照它报前台名；`cat` 留在同一个进程组里回显打进去的字）。
    new(
        "live-cc",
        "bash -c \"exec -a claude bash -c 'cat; :'\"",
        "sid-live",
    );
    new(
        "live-cx",
        "bash -c \"exec -a codex bash -c 'cat; :'\"",
        "sid-cx",
    );
    let program = |name: &str, want: &str| -> bool {
        guard_core::wall::rounds().any(|_| {
            let l = list_on(iso.on(), &json!({})).unwrap();
            let hit = l["terminals"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["name"] == name && t["program"] == want);
            if !hit {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            hit
        })
    };
    assert!(
        program("left-cc", "sh") && program("live-cc", "claude") && program("live-cx", "codex"),
        "夹具：三个窗格的前台名没对上"
    );
    let say = |sid: &str, text: &str| -> Value {
        val(super::say_on(
            iso.on(),
            &req::<TerminalInputReq>(&json!({ "sid": sid, "text": text, "enter": true })).unwrap(),
            &[],
        )
        .unwrap())
    };

    let r = say("sid-left", "echo say-zq-left");
    assert_eq!(r["result"], "refused", "{r}");
    assert_eq!(r["why"], "ended", "{r}");
    // 不睡等：之后自己往那个窗格打一句当界桩，界桩回显了还没有那一句 ⇒ 没送过（真送了会落在界桩前面）。
    let h = iso.handle_of("left-cc");
    iso.tmux(&["send-keys", "-t", "=left-cc:", "-l", "echo fence-zq"]);
    iso.tmux(&["send-keys", "-t", "=left-cc:", "Enter"]);
    assert!(iso.shows_times(&h, "fence-zq", 2), "夹具：界桩没回显");
    let shot = preview_on(
        iso.on(),
        &json!({ "terminal": h, "color": false }),
        &Default::default(),
    )
    .unwrap();
    assert!(
        !shot["lines"].to_string().contains("say-zq-left"),
        "那一句送进了 agent 退了以后留下的 shell：{}",
        shot["lines"]
    );

    let r = say("sid-live", "say-zq-live");
    assert_eq!(r, input_reply("delivered", None, None));
    assert!(
        iso.shows(&iso.handle_of("live-cc"), "say-zq-live"),
        "该送进 agent 的那一句没到"
    );
    let r = say("sid-cx", "say-zq-cx");
    assert_eq!(
        r,
        input_reply("delivered", None, None),
        "前台名判不了的被当成没了"
    );
    assert!(iso.shows(&iso.handle_of("live-cx"), "say-zq-cx"));
}

/// 夹具里那一家（注册表里 Claude 那一行的 `kind`）。
const CLAUDE: &str = crate::agents::claudecode::AGENT_KIND;

/// 夹具：一份活会话表，照生产那一判扫出来 —— 系统临时目录里一个 Claude 的家，`held` 里每一项（sid, pid）写一份 pidfile
/// （不记启动时刻：活不活落到那一家的 cmdline 判法 `cmdline_may_be_agent`）。`held` 空 ⇒ 一个不存在的家，表是空的。
fn live_of(held: &[(&str, u32)]) -> std::sync::Arc<crate::history::live_table::LiveTable> {
    let tag: Vec<&str> = held.iter().map(|(sid, _)| *sid).collect();
    let home = crate::agents::AgentHome {
        kind: CLAUDE,
        home: std::env::temp_dir().join(format!(
            "ccm-term-live-{}-{}",
            std::process::id(),
            tag.join("-")
        )),
    };
    let _ = std::fs::remove_dir_all(&home.home);
    if !held.is_empty() {
        let dir = home.pidfile_dir().expect("夹具：Claude 有 pidfile 目录");
        std::fs::create_dir_all(&dir).expect("夹具：建 pidfile 目录");
        for (sid, pid) in held {
            std::fs::write(
                dir.join(format!("{pid}.json")),
                format!(r#"{{"sessionId":"{sid}","cwd":"/w"}}"#),
            )
            .expect("夹具：写 pidfile");
        }
    }
    std::sync::Arc::new(crate::history::live_table::LiveTable::scan(&home))
}

/// ★ 一趟名单只取一次活会话表：两行都要补 ⇒ 取一次；没有要补的行（前台名已是 agent · 没挂 sid · 托管那一形）⇒ 一次都不取。
#[test]
fn one_listing_takes_the_live_table_at_most_once() {
    let taken = std::cell::Cell::new(0);
    let live = || {
        taken.set(taken.get() + 1);
        live_of(&[])
    };
    let pane = |r: TermRow| TermRow {
        pane: Some(format!("%{}", r.id)),
        ..r
    };
    let wanting = vec![
        pane(row("1", "a", "sid-a", "", "bash")),
        pane(row("2", "b", "sid-b", "", "bash")),
    ];
    let _ = super::with_front_agent(wanting, &live);
    assert_eq!(taken.get(), 1, "两行要补，活会话表该只取一次");
    taken.set(0);
    let none = vec![
        pane(row("3", "c", "sid-c", "", "claude")),
        pane(row("4", "d", "", "", "bash")),
        TermRow {
            host: crate::wire::TerminalHost::Managed,
            ..pane(row("5", "e", "sid-e", "", "bash"))
        },
    ];
    let _ = super::with_front_agent(none, &live);
    assert_eq!(taken.get(), 0, "没有要补的行，不该取活会话表");
}

/// 夹具：起一个 tmux 会话 `name`，窗格是 `bash -c "bash <脚本>; sleep 30"`（外层不 exec，tmux 报的前台名是 `bash`），
/// 脚本记下自己的 pid 再 `exec -a <argv0> cat`；挂上 `@ccm_sid` ＝ `sid`。等它 exec 成了才回它的 pid。
fn wrapped_agent(iso: &Iso, name: &str, sid: &str, argv0: &str) -> u32 {
    let dir = iso.sock.parent().unwrap().to_path_buf();
    let pidf = dir.join(format!("{name}.pid"));
    let script = dir.join(format!("{name}.sh"));
    std::fs::write(
        &script,
        format!("echo $$ > '{}'; exec -a '{argv0}' cat\n", pidf.display()),
    )
    .expect("夹具：写脚本");
    let cmd = format!("bash -c \"bash '{}'; sleep 30\"", script.display());
    let o = iso.tmux(&[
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
        &cmd,
    ]);
    assert!(
        o.status.success(),
        "建会话失败：{}",
        String::from_utf8_lossy(&o.stderr)
    );
    iso.tmux(&["set-option", "-t", &format!("={name}:"), "@ccm_sid", sid]);
    let mut pid = None;
    let _ = guard_core::wall::rounds().any(|_| {
        pid = std::fs::read_to_string(&pidf)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|&p| {
                crate::platform::proc::proc_cmdline(p).is_some_and(|c| c.starts_with(argv0))
            });
        if pid.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        pid.is_some()
    });
    pid.expect("夹具：假 agent 没 exec 成")
}

/// ★ 前台 agent 认不认只照活会话表那一行（哪一家 · 是不是写它的那一条活进程由判活那一下定），终端这边不另读 argv0：
/// argv0 是带空格的路径（`/…/x y/claude`）或解释器 `node` ⇒ 照样在跑，`program` 报那一家登记的头一个进程名，投递送到。
#[test]
fn on_a_real_tmux_a_front_agent_is_known_by_its_live_row_not_by_its_argv0() {
    let iso = Iso::new("argv0");
    let agent = wrapped_agent(&iso, "spaced", "sid-spaced", "/opt/x y/claude");
    let by_node = wrapped_agent(&iso, "noded", "sid-noded", "node");
    let live = move || live_of(&[("sid-spaced", agent), ("sid-noded", by_node)]);
    let l = val(super::listed_with(
        iso.on(),
        &req::<TerminalsListReq>(&json!({})).unwrap(),
        &live,
    )
    .unwrap()
    .wire());
    let row_of = |name: &str| {
        l["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("名单里没有 {name}：{l}"))
            .clone()
    };
    for name in ["spaced", "noded"] {
        let r = row_of(name);
        assert_eq!(r["state"], "running", "{r}");
        assert_eq!(r["program"], "claude", "{r}");
    }
    let s = val(super::say_with(
        iso.on(),
        &req::<TerminalInputReq>(
            &json!({ "sid": "sid-spaced", "text": "say-zq-spaced", "enter": true }),
        )
        .unwrap(),
        &[],
        &live,
    )
    .unwrap());
    assert_eq!(s, input_reply("delivered", None, None));
    assert!(iso.shows(&iso.handle_of("spaced"), "say-zq-spaced"));
}

/// ★ agent 包在 shell 下面（窗格起成 `bash -c "<agent>; sleep 30"`：bash 后面还有命令、不 exec）：tmux 照前台进程组的首领报前台名，
/// 不是 agent；活会话表里持着这条会话的进程（判据注进照自己起的那一个写的 pidfile 扫出来的那一份，生产取这台的活会话表）正是这个窗格前台的那一个 ⇒ 名单 `running`、
/// `program` 报它的名字，投递那一句送到；注进的是别的窗格里的进程 ⇒ 不算；它退了、只剩 `sleep` ⇒ `program_exited`，投递回 `ended`。
#[test]
fn on_a_real_tmux_an_agent_under_a_shell_that_did_not_exec_is_still_in_front() {
    let iso = Iso::new("wrapped");
    // 假 agent：`exec -a claude cat`（argv0 叫 claude，回显打进去的字）；外面那层 bash 后面还有 `sleep`，不 exec 它。
    let agent = wrapped_agent(&iso, "wrapped", "sid-wrapped", "claude");
    let other = wrapped_agent(&iso, "other", "sid-other", "claude");

    let row = |pid: Option<u32>| -> Value {
        let live = move || match pid {
            Some(p) => live_of(&[("sid-wrapped", p)]),
            None => live_of(&[]),
        };
        let l = val(super::listed_with(
            iso.on(),
            &req::<TerminalsListReq>(&json!({})).unwrap(),
            &live,
        )
        .unwrap()
        .wire());
        l["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "wrapped")
            .unwrap_or_else(|| panic!("名单里没有 wrapped：{l}"))
            .clone()
    };
    // 认会话那份名单（`sessions-where` · 打开 · 恢复 · 分叉读它）：同一处判法。
    let batch_agent = |pid: Option<u32>| -> bool {
        let live = move || match pid {
            Some(p) => live_of(&[("sid-wrapped", p)]),
            None => live_of(&[]),
        };
        crate::sessions::launch::session_batch::listed_among(iso.on(), None, &live)
            .unwrap()
            .rows
            .iter()
            .find(|e| e.sid.as_deref() == Some("sid-wrapped"))
            .expect("认会话那份名单里没有 sid-wrapped")
            .agent
    };
    let say = |pid: u32, text: &str| -> Value {
        let live = move || live_of(&[("sid-wrapped", pid)]);
        val(super::say_with(
            iso.on(),
            &req::<TerminalInputReq>(&json!({ "sid": "sid-wrapped", "text": text, "enter": true }))
                .unwrap(),
            &[],
            &live,
        )
        .unwrap())
    };

    // ① 夹具：前台名是进程组首领（外面那层 shell），不是 claude。
    let bare = row(None);
    assert_ne!(
        bare["program"], "claude",
        "夹具：外面那层 shell exec 了：{bare}"
    );
    assert_eq!(bare["state"], "program_exited", "{bare}");

    // ② 持着会话的进程正是这个窗格前台的那一个 ⇒ 在跑、送得进。
    let r = row(Some(agent));
    assert_eq!(r["state"], "running", "{r}");
    assert_eq!(r["program"], "claude", "{r}");
    assert!(
        batch_agent(Some(agent)),
        "终端名单说在跑，认会话那份名单却说前台不是 agent"
    );
    let s = say(agent, "say-zq-wrapped");
    assert_eq!(s, input_reply("delivered", None, None));
    let h = iso.handle_of("wrapped");
    assert!(iso.shows(&h, "say-zq-wrapped"), "该送进 agent 的那一句没到");

    // ③ 注进的是别的窗格里的进程（名字也叫 claude）⇒ 不算。
    let r = row(Some(other));
    assert_eq!(r["state"], "program_exited", "{r}");
    assert!(!batch_agent(Some(other)), "别的窗格里的进程被算成了前台");

    // ④ agent 退了、只剩 `sleep` ⇒ 程序已退出，一个字都不送。
    let _ = Command::new("kill").arg(agent.to_string()).status();
    assert!(
        guard_core::wall::rounds().any(|_| {
            let gone =
                crate::platform::proc::proc_cmdline(agent).is_none_or(|c| !c.starts_with("claude"));
            if !gone {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            gone
        }),
        "夹具：假 agent 没退"
    );
    let r = row(Some(agent));
    assert_eq!(r["state"], "program_exited", "{r}");
    assert!(
        !batch_agent(Some(agent)),
        "agent 退了，认会话那份名单还说在前台"
    );
    let s = say(agent, "say-zq-after");
    assert_eq!(s["result"], "refused", "{s}");
    assert_eq!(s["why"], "ended", "{s}");
    let shot = preview_on(
        iso.on(),
        &json!({ "terminal": h, "color": false }),
        &Default::default(),
    )
    .unwrap();
    assert!(
        !shot["lines"].to_string().contains("say-zq-after"),
        "那一句送进了 agent 退了以后留下的 shell：{}",
        shot["lines"]
    );
}

/// 容器那一格的句柄 == 名单里同一会话的句柄（同一台、同一窗格）。走打标那一条生产路（`identity_tag::tag`），
/// tmux 换成指向隔离 socket 的那一个；被打标的是非活动窗口里的窗格（句柄必须落在它上面，不是活动的那个）。
#[cfg(target_os = "linux")]
#[test]
fn the_container_handle_is_the_list_handle_of_the_same_pane() {
    use crate::wire::SessionContainer;
    let iso = Iso::new("container");
    iso.session("box-cc", "", "");
    let o = iso.tmux(&["new-window", "-t", "=box-cc:", "cat"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let pid_out = iso.tmux(&["display-message", "-p", "-t", "=box-cc:0.0", "#{pane_pid}"]);
    let pid: u32 = String::from_utf8_lossy(&pid_out.stdout)
        .trim()
        .parse()
        .expect("pane_pid");
    // 有界等待（夹具侧）：那个窗格的进程 exec 成 `cat` **而且做完了**（之前读到的环境是 tmux 自己的）。
    //   只看 `comm` 不够：内核在 exec 里先换上新的地址空间、再改名，环境那几页要再往后才摆好 ⇒ 这中间
    //   `comm` 已是 `cat`、`/proc/<pid>/environ` 却读回 0 字节，打标那一下读环境落在这里就判 `PaneUnknown`
    //   （负载 100 时并发跑四百多趟红过一次）。改成名字对上、环境也读得出来才算起好。
    let ready = guard_core::wall::rounds().any(|_| {
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        let env = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
        let hit = comm.trim() == "cat" && !env.is_empty();
        if !hit {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        hit
    });
    assert!(ready, "窗格进程没起成 cat");
    let script = iso.sock.parent().unwrap().join("tmux");
    std::fs::write(
        &script,
        format!("#!/bin/sh\nexec tmux -S '{}' \"$@\"\n", iso.sock.display()),
    )
    .expect("写 tmux 转接");
    let _door = crate::control::sessions::terminals::identity_tag::door::isolate_with(&script);

    let tagged = crate::control::sessions::terminals::identity_tag::tag(pid, "sid-box");
    let again = crate::control::sessions::terminals::identity_tag::tag(pid, "sid-box");
    let l = list_on(iso.on(), &json!({})).unwrap();
    let listed = l["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["session"]["sid"] == "sid-box")
        .unwrap_or_else(|| {
            panic!("名单里没有挂着 sid-box 的终端（打标两次：{tagged:?} · {again:?}）：{l}")
        })["terminal"]
        .as_str()
        .unwrap()
        .to_string();
    let want = Some(SessionContainer::Tmux {
        terminal: Some(listed.clone()),
    });
    assert!(
        matches!(
            tagged,
            crate::control::sessions::terminals::identity_tag::Outcome::Tagged(_)
        ),
        "{tagged:?}"
    );
    assert_eq!(tagged.container(), want, "打标那一刻报的句柄与名单对不上");
    assert!(
        matches!(
            again,
            crate::control::sessions::terminals::identity_tag::Outcome::AlreadyCurrent(_)
        ),
        "{again:?}"
    );
    assert_eq!(
        again.container(),
        want,
        "已经打过的那一形报的句柄与名单对不上"
    );
    // 正控：活动的是另一个窗口，句柄不许指向它。
    let active = iso.tmux(&["display-message", "-p", "-t", "=box-cc:", "#{pane_id}"]);
    let active = String::from_utf8_lossy(&active.stdout)
        .trim()
        .trim_start_matches('%')
        .to_string();
    assert!(
        !listed.ends_with(&format!("-{active}")),
        "句柄落在了活动窗格上：{listed}"
    );
}

/// 原因码（线上那一形，下划线）各有一句（彼此不同的那几种不同句；`not_known` 与 `ended` 都是「终端已不在」）。原因是封闭的枚举，没有「认不出」那一档。
#[test]
fn every_refusal_reason_has_its_sentence() {
    let codes = [
        "not_yours",
        "not_managed",
        "other_windows",
        "not_known",
        "ambiguous",
        "screen_changed",
    ];
    let said: Vec<String> = codes.iter().map(|c| no_said(c)).collect();
    let mut uniq = said.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), codes.len(), "两种原因同一句：{said:?}");
    assert_eq!(no_said("ended"), no_said("not_known"));
    let r = input_reply("refused", Some("not_yours"), None);
    assert_eq!(r["said"], no_said("not_yours"));
}

/// 接管 · 交还被拒：投出去的那一句照码说（终端没了就说没了），不落契约错那一句、不空着；下层那句进原话。
#[test]
fn a_refused_take_or_release_says_why_by_its_code() {
    use crate::wire::typed::Codes;
    let told = |code: &str| {
        crate::control::sessions::terminals::terminals_wire::hold_refused(
            crate::common::said::Said::new(code, crate::common::contract::malformed_said("lower")),
        )
        .into_said()
    };
    for (code, why) in [
        ("not_known", "not_known"),
        ("no_such_session", "ended"),
        ("not_yours", "not_yours"),
        ("ambiguous", "ambiguous"),
    ] {
        let f = told(code);
        assert_eq!(f.code.as_deref(), Some(code));
        assert_eq!(f.said, no_said(why), "{code} 那一句");
        assert!(
            f.raw.as_deref().unwrap_or("").contains("lower"),
            "{code} 下层那句进原话：{:?}",
            f.raw
        );
    }
}

/// 结局那一句由这一处写好（`note`，出口照摆、不拼）：送到了 · 被拒（带原因那一句）· 送达未知（不带机器名：说话的就是那台）；
/// `said` 照旧只是被拒的原因。
#[test]
fn the_outcome_sentence_is_written_here() {
    let d = input_reply("delivered", None, None);
    assert_eq!(d["note"], copy_text("terminal.input.delivered", &[]));
    let r = input_reply("refused", Some("not_yours"), None);
    assert_eq!(r["said"], no_said("not_yours"));
    assert_eq!(
        r["note"],
        copy_text("terminal.input.failed", &[("why", &no_said("not_yours"))])
    );
    let u = input_reply("unsure", None, None);
    assert_eq!(u["note"], copy_text("terminal.input.unknown", &[]));
    assert!(u.get("said").is_none(), "送达未知没有原因：{u}");
}

/// 送完之后的下一步由这一处判（出口照 `acts` 摆，不按 `why` 自己挑）：改得了的拒因给［再发一次］，终端可能换了 ⇒ 重读名单，
/// 画面可能变了 ⇒ 重抓一屏；已经没了 · 不归这里管的 ⇒ 不给重发。
#[test]
fn the_next_steps_after_a_send_are_judged_here() {
    // 没有下一步 ⇒ 不带这一格（同 `resumed`）。
    let acts = |result: &str, why: Option<&str>| match input_reply(result, why, None).get("acts") {
        None => json!([]),
        Some(Value::Array(a)) if a.is_empty() => panic!("空的 `acts` 写上了线"),
        Some(a) => a.clone(),
    };
    assert_eq!(acts("delivered", None), json!([]));
    assert_eq!(acts("unsure", None), json!(["recapture"]));
    assert_eq!(
        acts("refused", Some("screen_changed")),
        json!(["retry", "recapture"])
    );
    assert_eq!(
        acts("refused", Some("not_known")),
        json!(["retry", "relist"])
    );
    assert_eq!(acts("refused", Some("ambiguous")), json!(["retry"]));
    assert_eq!(acts("refused", Some("ended")), json!(["relist"]));
    for no_retry in ["not_yours", "not_managed", "other_windows", "waiting"] {
        assert_eq!(acts("refused", Some(no_retry)), json!([]), "{no_retry}");
    }
}

/// 终端这一族线上的原因码与状态（名单 `can.*.no` · `terminal-input` 的 `why` · 名单行的 `state`）和同族命令级码一个写法：
/// 小写 ＋ 下划线，不带短横。从金样里真出的成品逐格取，不另列一份码表（命令级码那一半要命令表，住 `on_upper_tests.rs`）。
#[test]
fn terminal_reason_codes_use_underscores_like_command_codes() {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    if matches!(k.as_str(), "no" | "why" | "state") {
                        if let Some(s) = x.as_str() {
                            out.push(s.to_string());
                        }
                    }
                    walk(x, out);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut codes = Vec::new();
    walk(&golden(), &mut codes);
    assert!(
        codes.len() >= 4,
        "金样里取到的码太少（{codes:?}）—— 本条在空转"
    );
    for c in &codes {
        assert!(
            !c.is_empty() && c.chars().all(|ch| ch.is_ascii_lowercase() || ch == '_'),
            "终端码 `{c}` 不是小写下划线写法"
        );
    }
}

/// ★ 抓屏不过身份门、恒可用 ⇒ 不在「这个调用方能做什么」（`can`）里占一格：放在那里读起来像会变的能力，实际恒真。
#[test]
fn can_holds_only_what_can_vary() {
    for r in [
        row("$1", "a-cc", "", "", "bash"),
        row("$2", "b-cc", "sid-b", "mobile", "claude"),
    ]
    .iter()
    {
        let can = &terminal_json(r, &[], None)["can"];
        let keys: Vec<&str> = can
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["end", "input"], "`can` 里多了 / 少了格：{can}");
    }
}

/// ★ 每行只带会变的格：`purpose` 原先恒为 `normal`（只有这一种），读起来像会变、实际不变 ⇒ 删。
/// `host` 留着（同样恒为 `tmux`，但它是宿主的名字，换宿主时就是这一格在变）。字段表里也不许再登记它。
#[test]
fn a_row_carries_no_constant_purpose() {
    for r in [
        row("$1", "a-cc", "", "", "bash"),
        row("$2", "b-cc", "sid-b", "mobile", "claude"),
    ]
    .iter()
    {
        let t = terminal_json(r, &[], None);
        assert!(t.get("purpose").is_none(), "行里还有 `purpose`：{t}");
        assert_eq!(t["host"], "tmux", "`host` 该留着");
    }
}

/// 一屏的指纹钉一个另行独立算出的数：只看末 `rows` 行、每行去行尾空白、行间一个换行。
#[test]
fn screen_fingerprint_value_is_pinned() {
    let lines: Vec<String> = ["a ", "b", "c  "].map(String::from).to_vec();
    assert_eq!(fingerprint(&lines, 2), "fff1451912fbad5a");
}

/// 托管那一形送进伪终端的字节：一行字 ＋ 回车 ⇒ 原样 ＋ `\r`；多行 ⇒ 包括号粘贴；粘的那几段各包一次；键照 xterm 那一套。
#[test]
fn hosted_input_turns_into_the_bytes_a_terminal_would_send() {
    let text = |t: &str, enter: bool| Input::Text {
        text: t.into(),
        enter,
    };
    assert_eq!(managed_bytes(&text("hi", true), &[]), b"hi\r".to_vec());
    assert_eq!(managed_bytes(&text("hi", false), &[]), b"hi".to_vec());
    assert_eq!(
        managed_bytes(&text("a\nb", true), &[]),
        b"\x1b[200~a\nb\x1b[201~\r".to_vec()
    );
    assert_eq!(
        managed_bytes(&text("", true), &["/p.png".into()]),
        b"\x1b[200~/p.png\x1b[201~\r".to_vec()
    );
    for (wire, bytes) in [
        ("esc", &b"\x1b"[..]),
        ("ctrl-c", b"\x03"),
        ("up", b"\x1b[A"),
        ("shift-tab", b"\x1b[Z"),
        ("enter", b"\r"),
        ("backspace", b"\x7f"),
        ("page-down", b"\x1b[6~"),
    ] {
        let k = KEYS.iter().find(|(w, _)| *w == wire).expect("键表里有").1;
        assert_eq!(managed_bytes(&Input::Key(k), &[]), bytes.to_vec(), "{wire}");
    }
    // 键表里每一颗都有字节（漏一颗 ⇒ 托管那一形按了没反应）。
    for (wire, k) in KEYS {
        assert!(!managed_bytes(&Input::Key(k), &[]).is_empty(), "{wire}");
    }
}

/// ★ 投递那一句进托管终端（真起托管进程，假子进程 `sh`，沙箱数据目录）：输入在一个真终端手里、后端一下没持有 ⇒
/// 照送到、子进程读到那一句，持有者还是那个真终端；那个真终端敲了半句没回车 ⇒ 照送到（托管进程不看输入行），
/// 子进程读到的是那半句接上这一句。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_line_reaches_a_hosted_terminal_held_elsewhere_even_with_a_half_typed_line() {
    use crate::host::managed::run::test_support::{
        hello, read_until_out, sandbox_own, spec, start,
    };
    use crate::host::managed::wire::{write_frame, Frame, Want, WhoKind};
    let (own, _data) = sandbox_own("term-say");
    let script = "printf 'ready\\r\\n'; read x; printf 'got:%s\\r\\n' \"$x\"; read y; printf 'got2:%s:\\r\\n' \"$y\"; read z";
    let (sock, task) = start(&own, spec("t-say", script)).await;
    let mut t = hello(&sock, Want::Input).await;
    read_until_out(&mut t, "ready").await;
    let say = |words: &str| {
        let s = sock.clone();
        let input = Input::Text {
            text: words.into(),
            enter: true,
        };
        tokio::task::spawn_blocking(move || say_managed_at(&s, &input, &[]))
    };
    let sent = say("hi").await.expect("没崩");
    assert_eq!(sent.result, SentResult::Delivered, "{sent:?}");
    read_until_out(&mut t, "got:hi").await;
    let s = sock.clone();
    let rows = tokio::task::spawn_blocking(move || crate::host::managed::client::clients(&s))
        .await
        .expect("没崩")
        .expect("答了");
    assert!(
        rows.iter().any(|r| r.holder && r.kind == WhoKind::Terminal),
        "持有者还是那个真终端：{rows:?}"
    );
    write_frame(&mut t, &Frame::In(b"ab".to_vec()))
        .await
        .expect("送字");
    read_until_out(&mut t, "ab").await;
    let sent = say("zz").await.expect("没崩");
    assert_eq!(sent.result, SentResult::Delivered, "半句在也照送：{sent:?}");
    read_until_out(&mut t, "got2:abzz:").await;
    write_frame(&mut t, &Frame::In(b"\r".to_vec()))
        .await
        .expect("收尾");
    drop(t);
    task.await.expect("任务没崩").expect("跑完");
}

/// 一个假的旧托管进程（`say` 之前那一版：`welcome` 报 proto 1、认不出 `say`、不答）：收一条连接，回 `welcome`，
/// 之后照读到断，记下有没有收到 `say`。
async fn old_host(sock: std::path::PathBuf) -> tokio::task::JoinHandle<bool> {
    use crate::host::managed::wire::{read_frame, write_frame, Ctl, Frame, Size};
    let l = own_chan::bind(&sock).expect("绑得上");
    tokio::spawn(async move {
        let own_chan::Accepted::Ours(mut s) = l.accept().await.expect("收得到") else {
            panic!("对端是本人");
        };
        let size = Size { rows: 24, cols: 80 };
        let mut said = false;
        while let Ok(Some(f)) = read_frame(&mut s).await {
            match f {
                Frame::Ctl(Ctl::Hello { .. }) => {
                    let welcome = Ctl::Welcome {
                        proto: 1,
                        id: "t-old".into(),
                        size,
                        you: 1,
                        holder: None,
                        screen: String::new(),
                    };
                    write_frame(&mut s, &Frame::Ctl(welcome))
                        .await
                        .expect("回 welcome");
                }
                Frame::Ctl(Ctl::Say { .. }) => said = true,
                Frame::Ctl(Ctl::Bye) => break,
                _ => {}
            }
        }
        said
    })
}

/// ★ 机器上还在跑的旧托管进程不认 `say`：后端从 `welcome` 的 proto 就认出它是旧版，不说那一句、当场报「不认」，
/// 不再等到读期限、当「不知道送没送到」吞掉。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn saying_to_an_old_hosted_terminal_is_turned_down_from_its_welcome_without_waiting() {
    let dir = test_home::sandbox_root().join("old-host");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建沙箱目录");
    let sock = dir.join("sock");
    let host = old_host(sock.clone()).await;
    let s = sock.clone();
    let r = tokio::task::spawn_blocking(move || crate::host::managed::client::say(&s, b"hi\r"))
        .await
        .expect("没崩");
    assert_eq!(
        r.as_ref().map_err(std::io::Error::kind).err(),
        Some(std::io::ErrorKind::Unsupported),
        "旧版 ⇒ 当场报不认：{r:?}"
    );
    assert!(!host.await.expect("假托管没崩"), "那一句没说给它");
}

/// ★ 投递那一句进旧托管进程：照实回一个码（`host_outdated`，那个托管终端要重开），不当「不知道送没送到」吞掉。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_line_to_an_old_hosted_terminal_is_refused_as_outdated() {
    let dir = test_home::sandbox_root().join("old-host-queued");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建沙箱目录");
    let sock = dir.join("sock");
    let host = old_host(sock.clone()).await;
    let s = sock.clone();
    let input = Input::Text {
        text: "hi".into(),
        enter: true,
    };
    let sent = tokio::task::spawn_blocking(move || say_managed_at(&s, &input, &[]))
        .await
        .expect("没崩");
    assert_eq!(
        (sent.result, sent.why, sent.said.as_deref()),
        (
            SentResult::Refused,
            Some(Refused::HostOutdated),
            Some(copy_text("beTerminal.no.hostOutdated", &[]).as_str())
        ),
        "{sent:?}"
    );
    assert!(sent.acts.is_empty(), "再发一次也一样：不给［再发一次］");
    assert!(!host.await.expect("假托管没崩"), "那一句没说给它");
}

/// ★ 「这一端持有」与接管那一下同一个读法：桌面不自报 `client`（名单 · 接管 · 实时流都不带），后端替它持有时记的是 `desktop` ⇒
/// 名单那一格 `mine` 真、那一句是「输入在此处」；手机持有 ⇒ 桌面那一问看来不是它。
#[test]
fn the_desktop_that_did_not_name_itself_sees_its_own_hold_as_mine() {
    use crate::host::{HeldBy, Input as HostInput};
    let held = |who: &str, requester: Option<&str>| match input_of_row(
        &HostInput::Held(Some(HeldBy::Front(who.into()))),
        requester,
    ) {
        TermInput::Held { holder } => (holder.mine, holder.said),
        TermInput::Shared => panic!("托管那一行是 held"),
    };
    let here = copy_text("beTerminal.holder.here", &[]);
    assert_eq!(held("desktop", None), (true, here.clone()));
    assert_eq!(held("mobile", Some("mobile")), (true, here));
    assert_eq!(
        held("mobile", None),
        (false, copy_text("beTerminal.holder.mobile", &[]))
    );
}

/// ★ 中断不靠持有输入（A3-3-32-10）：托管终端的输入在一个真终端手里、那个真终端还敲了半句 ⇒ 中断照样把一个 ESC 写进伪终端
/// （子进程读到 `0x1b`），持有者不变；回「送到了」。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_interrupt_reaches_a_hosted_terminal_held_elsewhere_with_a_half_typed_line() {
    use crate::host::managed::run::test_support::{
        hello, read_until_out, sandbox_own, spec, start,
    };
    use crate::host::managed::wire::{write_frame, Frame, Want, WhoKind};
    let (own, _data) = sandbox_own("term-int");
    // 子进程逐字节读、按十六进制印出来（原始模式：不等回车）。
    let script = "stty raw -echo; printf 'ready\\r\\n'; while :; do c=$(dd bs=1 count=1 2>/dev/null | od -An -tx1 | tr -d ' '); printf 'k:%s\\r\\n' \"$c\"; done";
    let (sock, task) = start(&own, spec("t-int", script)).await;
    let mut t = hello(&sock, Want::Input).await;
    read_until_out(&mut t, "ready").await;
    write_frame(&mut t, &Frame::In(b"a".to_vec()))
        .await
        .expect("半句");
    read_until_out(&mut t, "k:61").await;
    let s = sock.clone();
    let sent = tokio::task::spawn_blocking(move || interrupt_managed_at(&s))
        .await
        .expect("没崩");
    assert_eq!(sent.result, SentResult::Delivered, "{sent:?}");
    tokio::time::timeout(guard_core::wall::CEILING, read_until_out(&mut t, "k:1b"))
        .await
        .expect("子进程到兜底的期限也没读到 ESC");
    let s = sock.clone();
    let rows = tokio::task::spawn_blocking(move || crate::host::managed::client::clients(&s))
        .await
        .expect("没崩")
        .expect("答了");
    assert!(
        rows.iter().any(|r| r.holder && r.kind == WhoKind::Terminal),
        "持有者还是那个真终端：{rows:?}"
    );
    drop(t);
    let s = sock.clone();
    tokio::task::spawn_blocking(move || crate::host::managed::client::end(&s))
        .await
        .expect("没崩")
        .expect("结束");
    task.await.expect("任务没崩").expect("跑完");
}

/// ★ 中断旧托管进程（`welcome` 报 proto 1）：当场 `host_outdated`、那一句照「旧版 · 结束后恢复即进新版」，不说给它。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_interrupt_to_an_old_hosted_terminal_is_refused_as_outdated() {
    let dir = test_home::sandbox_root().join("old-host-int");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建沙箱目录");
    let sock = dir.join("sock");
    let host = old_host(sock.clone()).await;
    let s = sock.clone();
    let sent = tokio::task::spawn_blocking(move || interrupt_managed_at(&s))
        .await
        .expect("没崩");
    assert_eq!(
        (sent.result, sent.why, sent.said.as_deref()),
        (
            SentResult::Refused,
            Some(Refused::HostOutdated),
            Some(copy_text("beTerminal.no.hostOutdated", &[]).as_str())
        ),
        "{sent:?}"
    );
    host.await.expect("假托管没崩");
}

// ═══ 升级后端：今天的 tmux 会话不迁，升级前起的托管终端照旧是托管 ═══

/// 升级前那一版起的托管进程（假的）：攥着自己的家，事实照那一版的样子写在盘上（顶层 `version: 1`）；托管口只答
/// 那一版认的动词（`welcome` 报 proto 1：`clients` · `capture` · `end`），之后加的动词一律不答。
/// 记下收到的每一个控制帧（`hello` 连带对方报的 proto）；收到 `end` ⇒ 回 `ended`、收家、交回记下的。
fn old_hosted_terminal(
    rt: &tokio::runtime::Runtime,
    own: &crate::platform::fs::Own,
    id: &str,
    sid: &str,
) -> (std::path::PathBuf, tokio::task::JoinHandle<Vec<String>>) {
    use crate::host::managed::wire::{read_frame, write_frame, Ctl, Frame, Size};
    let home = crate::host::managed::home::Home::claim(own, id).expect("占家");
    let dir = crate::host::managed::home::dir_of(own, id).expect("家的路径");
    let facts = json!({
        "version": 1,
        "id": id,
        "name": "old-one",
        "host_pid": std::process::id(),
        "started_ms": 1_000,
        "cwd": "/",
        "agent": "claude",
        "client": "ccm",
        "sid": sid,
    });
    std::fs::write(dir.as_path().join("facts.json"), facts.to_string()).expect("写事实");
    let sock = home.sock().to_path_buf();
    let l = {
        let _in = rt.enter();
        own_chan::bind(&sock).expect("绑得上")
    };
    let id = id.to_string();
    let task = rt.spawn(async move {
        let size = Size { rows: 24, cols: 80 };
        let mut heard = Vec::new();
        'conns: loop {
            let own_chan::Accepted::Ours(mut s) = l.accept().await.expect("收得到") else {
                panic!("对端是本人");
            };
            while let Ok(Some(f)) = read_frame(&mut s).await {
                let Frame::Ctl(c) = f else { continue };
                let reply = match c {
                    Ctl::Hello { proto, .. } => {
                        heard.push(format!("hello {proto}"));
                        Ctl::Welcome {
                            proto: 1,
                            id: id.clone(),
                            size,
                            you: 1,
                            holder: None,
                            screen: String::new(),
                        }
                    }
                    Ctl::Clients => {
                        heard.push("clients".into());
                        Ctl::ClientsAre { clients: vec![] }
                    }
                    Ctl::Capture { .. } => {
                        heard.push("capture".into());
                        Ctl::Captured {
                            lines: vec!["old-screen".into()],
                            capped: false,
                            size,
                            cursor: [0, 0],
                        }
                    }
                    Ctl::End => {
                        heard.push("end".into());
                        write_frame(&mut s, &Frame::Ctl(Ctl::Ended { code: Some(0) }))
                            .await
                            .expect("回 ended");
                        break 'conns;
                    }
                    Ctl::Bye => break,
                    other => {
                        heard.push(format!("{other:?}"));
                        continue;
                    }
                };
                write_frame(&mut s, &Frame::Ctl(reply)).await.expect("回话");
            }
        }
        home.clear();
        heard
    });
    (sock, task)
}

/// ★ 有一个 tmux 会话、一个托管终端时升级后端：新后端头一回列名单只凭 tmux 与盘 ⇒ 两行都在、各自的宿主不变；
/// 预览各走各的宿主；结束托管那一行不碰 tmux 那一行。升级前起的托管进程是旧版（proto 1）：新后端只拿它认得的动词跟它说话，
/// 投递那一句 · 中断这类之后加的动词当场照实回「旧版」，一个都不说给它。私有 tmux socket、沙箱数据目录，不起真 claude。
#[test]
fn after_an_upgrade_a_tmux_session_stays_tmux_and_an_old_hosted_terminal_stays_managed() {
    use crate::host::managed::run::test_support::sandbox_own;
    use crate::wire::TerminalHost;
    let rt = tokio::runtime::Runtime::new().expect("运行时");
    let iso = Iso::new("upgrade");
    let tmux_sid = "7d0c1a2b-1111-4222-8333-944455556666";
    iso.session("old-cc", "ccm", tmux_sid);
    let (own, _data) = sandbox_own("upgrade");
    let hosted_sid = "7d0c1a2b-2222-4222-8333-944455556666";
    let (sock, host) = old_hosted_terminal(&rt, &own, "t-old", hosted_sid);

    let listed = || {
        let (rows, _, _) =
            crate::host::list_with(iso.on(), &|| crate::host::managed::listed_at(&own))
                .expect("名单");
        rows.iter()
            .map(|r| (r.name.clone(), r.host, r.sid.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed(),
        vec![
            (
                "old-cc".to_string(),
                TerminalHost::Tmux,
                tmux_sid.to_string()
            ),
            (
                "old-one".to_string(),
                TerminalHost::Managed,
                hosted_sid.to_string()
            ),
        ],
        "两行都在、各自的宿主与会话照旧"
    );

    // 预览：tmux 那一行照 tmux 抓，托管那一行经托管口抓。
    let handle = iso.handle_of("old-cc");
    assert!(
        handle.starts_with("tmux-"),
        "tmux 那一行的句柄照旧：{handle}"
    );
    iso.tmux(&["send-keys", "-t", "=old-cc:", "-l", "tmux-side"]);
    assert!(
        iso.shows(&handle, "tmux-side"),
        "tmux 那一行的预览照 tmux 抓"
    );
    let p = val(hosted_screen_at(&sock, &Default::default()).expect("托管那一行抓得到"));
    assert!(
        p["lines"].to_string().contains("old-screen"),
        "托管那一行的预览经托管口：{p}"
    );

    // 之后加的动词遇到旧托管：当场照实回旧版，不说给它。
    let line = Input::Text {
        text: "hi".into(),
        enter: true,
    };
    for sent in [
        say_managed_at(&sock, &line, &[]),
        interrupt_managed_at(&sock),
    ] {
        assert_eq!(
            (sent.result, sent.why, sent.said.as_deref()),
            (
                SentResult::Refused,
                Some(Refused::HostOutdated),
                Some(copy_text("beTerminal.no.hostOutdated", &[]).as_str())
            ),
            "{sent:?}"
        );
    }

    // 结束托管那一行：经托管口 `end`；tmux 那一行照旧在、照旧是 tmux。
    let ended = crate::control::sessions::terminals::kill::end_terminal(
        iso.on(),
        Some(&own),
        &crate::control::sessions::terminals::kill::TerminalEndReq {
            terminal: Some("t-old".into()),
            ..Default::default()
        },
    );
    assert_eq!(
        ended.map(|e| e.terminal).map_err(|f| f.code),
        Ok("t-old".into())
    );
    let heard = rt.block_on(host).expect("假托管没崩");
    assert_eq!(
        listed(),
        vec![(
            "old-cc".to_string(),
            TerminalHost::Tmux,
            tmux_sid.to_string()
        )],
        "托管那一行结束了，tmux 那一行不动"
    );
    let unknown: Vec<&String> = heard
        .iter()
        .filter(|h| {
            !matches!(h.as_str(), "clients" | "capture" | "end")
                && **h != format!("hello {}", crate::host::managed::wire::PROTO)
        })
        .collect();
    assert!(
        unknown.is_empty(),
        "新后端跟旧托管只说它认得的动词（hello 报自己的 proto）：多说了 {unknown:?}，全部 {heard:?}"
    );
    assert!(heard.iter().any(|h| h == "end"), "结束经托管口：{heard:?}");
}

/// ★ 起在托管终端里、没报到：那个终端在、画面有字 ⇒ 那一句带它末几行、回它的句柄（经托管口抓屏，不问 tmux）；
/// 名单里没有那个名字 ⇒ 已不在。真起托管进程（假子进程 `sh`），沙箱数据目录，不起真 claude。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hosted_terminal_that_never_arrived_is_read_off_its_screen() {
    use crate::control::sessions::session_arrive::{missed, Screen};
    use crate::host::managed::run::test_support::{
        hello, read_until_out, sandbox_own, spec, start,
    };
    use crate::host::managed::wire::{write_frame, Frame, Want};
    use crate::wire::TerminalHost;
    use cmd_wire::sessions::session::ArriveEnd;
    let (own, _data) = sandbox_own("term-scr");
    let script = "printf 'boot\\r\\nError: unknown flag --zz\\r\\n'; read x";
    let (sock, task) = start(&own, spec("t-scr", script)).await;
    let mut t = hello(&sock, Want::Input).await;
    read_until_out(&mut t, "--zz").await;

    let o = own.clone();
    let screen = tokio::task::spawn_blocking(move || hosted_screen_in(&o, "name-t-scr"))
        .await
        .expect("没崩");
    let ArriveEnd::Missed {
        said,
        words,
        terminal,
        ..
    } = missed(1_000, Some(("name-t-scr", TerminalHost::Managed, screen)))
    else {
        panic!("应是没见到");
    };
    let words = words.unwrap_or_default();
    assert!(
        words.contains("Error: unknown flag --zz") && words.contains("boot"),
        "末几行那一格：{words}"
    );
    assert!(!said.contains("tmux"), "托管那几句不提 tmux：{said}");
    assert_eq!(terminal.as_deref(), Some("t-scr"), "回托管终端的句柄");

    let o = own.clone();
    let gone = tokio::task::spawn_blocking(move || hosted_screen_in(&o, "name-nobody"))
        .await
        .expect("没崩");
    assert!(matches!(gone, Screen::Gone), "名单里没有 ⇒ 已不在");

    write_frame(&mut t, &Frame::In(b"\r".to_vec()))
        .await
        .expect("收尾");
    drop(t);
    task.await.expect("任务没崩").expect("跑完");
}

/// 一台卡住的 tmux：私有 socket 绑着、在听，从不应答（tmux 客户端连上之后等满单发期限）。
#[cfg(unix)]
fn stuck_tmux(tag: &str) -> (std::path::PathBuf, std::os::unix::net::UnixListener) {
    let dir = std::env::temp_dir().join(format!("ccm-list-stuck-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建目录");
    let sock = dir.join("s");
    let l = std::os::unix::net::UnixListener::bind(&sock).expect("绑 socket");
    (sock, l)
}

/// ★ 一臂列不出只少那一臂：tmux 卡住时 `terminals-list` 照回名单，托管那一行在、`complete` 为否（画「部分」），不整份报错。
#[cfg(unix)]
#[test]
fn a_stuck_tmux_leaves_the_hosted_rows_listed_and_marks_the_list_partial() {
    let (sock, _l) = stuck_tmux("terminals");
    let s = sock.to_string_lossy().into_owned();
    let hosted = TermRow {
        host: crate::wire::TerminalHost::Managed,
        id: "m-stuck".into(),
        input: crate::host::Input::Held(None),
        ..row("m-stuck", "proj", "", "", "sh")
    };
    let managed = move || (vec![hosted.clone()], vec![]);
    let got = super::listed_among(
        On { socket: Some(&s) },
        &managed,
        &req::<TerminalsListReq>(&json!({})).unwrap(),
        &|| live_of(&[]),
    )
    .map(|l| val(l.wire()));
    let l = got.unwrap_or_else(|f| panic!("tmux 卡住不该让整份名单报错：{:?}", f.code));
    let names: Vec<(&str, &str)> = l["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["host"].as_str().unwrap(), t["name"].as_str().unwrap()))
        .collect();
    assert_eq!(names, vec![("managed", "proj")], "托管那一行照列：{l}");
    assert_eq!(
        l["complete"], false,
        "少了 tmux 那一臂 ⇒ 名单画「部分」：{l}"
    );
    if let Some(d) = sock.parent() {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// 对照：这条命令的期限装着、还有剩，只是 tmux 那一臂卡住到单发期限 ⇒ 照部分名单，不当整条到点
/// （期限剩时为 0 才整条回 `child_timed_out`，那一半在 CLI 面的期限判据里）。
#[cfg(unix)]
#[test]
fn a_stuck_tmux_with_the_deadline_left_still_lists_partially() {
    let (sock, _l) = stuck_tmux("deadline-left");
    let s = sock.to_string_lossy().into_owned();
    let _budget = crate::platform::child::Budget::capped(super::TERMINALS_LIST_CAP, None);
    let got = super::listed_among(
        On { socket: Some(&s) },
        &|| (vec![], vec![]),
        &req::<TerminalsListReq>(&json!({})).unwrap(),
        &|| live_of(&[]),
    )
    .map(|l| val(l.wire()));
    if let Some(d) = sock.parent() {
        let _ = std::fs::remove_dir_all(d);
    }
    let l = got.unwrap_or_else(|f| panic!("期限有剩不该整条报错：{:?}", f.code));
    assert_eq!(
        l["complete"], false,
        "少了 tmux 那一臂 ⇒ 名单画「部分」：{l}"
    );
}

/// 认会话那份名单同一台卡住的 tmux ⇒ 整份 `child_timed_out`（逐条没有「列不出」这个词，说「不在任何终端里」是假话）。
#[cfg(unix)]
#[test]
fn a_stuck_tmux_fails_the_whole_session_listing_with_timed_out() {
    let (sock, _l) = stuck_tmux("batch");
    let s = sock.to_string_lossy().into_owned();
    let got = crate::sessions::launch::session_batch::listed_among(
        On { socket: Some(&s) },
        None,
        &|| live_of(&[]),
    );
    assert_eq!(
        got.map(|l| l.rows.len()).map_err(|f| f.code),
        Err(Some(crate::platform::child::TIMED_OUT.to_string()))
    );
    if let Some(d) = sock.parent() {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// ★ 送字没确认（tmux 回了非零 · 断在半路）之后再探：会话在 ⇒ 不知道送没送到；不在 ⇒ 已经没了；
/// 探不成（tmux 此刻起不来）⇒ 键可能已经落了，也是不知道送没送到，不交命令级错（投递照命令级错会整句重送）。
#[test]
fn an_unconfirmed_send_whose_probe_fails_is_unsure_not_a_command_error() {
    assert_eq!(unconfirmed_sent(Ok(true)).result, SentResult::Unsure);
    let gone = unconfirmed_sent(Ok(false));
    assert_eq!(gone.result, SentResult::Refused);
    assert_eq!(gone.why, Some(Refused::Ended));
    let down = crate::common::said::Said::new(
        "no_tmux",
        crate::common::contract::malformed_said("tmux down"),
    );
    assert_eq!(unconfirmed_sent(Err(down)).result, SentResult::Unsure);
}
