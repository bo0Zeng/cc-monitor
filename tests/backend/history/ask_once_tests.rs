//! 「问一句」：拿假 ccm 跑通用层（不起真 claude / codex）。假 ccm 是一段 POSIX sh：把交给它的每个参数记成 `argv.txt` 一行、
//! stdin 原样存进 `stdin.txt`、起它时的工作目录记进 `cwd.txt`、那一形设的环境记进 `env.txt`，再照每条判据自己那一段收尾。
//! 假 ccm 是 sh、经 unix 那一口写成可执行 ⇒ 整份只在 unix 上编（Windows 交叉编译 winchk-backend 不收它）。
#![cfg(unix)]

use super::*;

/// 判据用的那一形：`args` · `cheap` 各一截认得出的，`read` 认 `answer: ` 起头的那一行。
const FACE: crate::agents::OnceFace = crate::agents::OnceFace {
    args: &["--once", "-"],
    cheap: &["--model", "smallest"],
    env_set: &[("FAKEAGENT_QUIET", "1")],
    read,
};

/// 回话：`answer: ` 起头的那一行去掉那一截；没有 ⇒ 读不懂（说哪一处）。
fn read(out: &str) -> Result<String, String> {
    out.lines()
        .find_map(|l| l.strip_prefix("answer: "))
        .map(str::to_string)
        .ok_or_else(|| "no `answer:` line".to_string())
}

/// 假 ccm：记下 argv · stdin · 工作目录 · 那一个环境变量，再跑 `tail` 那一段收尾。
fn fake_ccm(tail: &str) -> String {
    format!(
        "#!/bin/sh\nd=$(dirname \"$0\")\n: > \"$d/argv.txt\"\nfor a in \"$@\"; do printf '%s\\n' \"$a\" >> \"$d/argv.txt\"; done\ncat > \"$d/stdin.txt\"\npwd > \"$d/cwd.txt\"\nprintf '%s' \"$FAKEAGENT_QUIET\" > \"$d/env.txt\"\n{tail}\n"
    )
}

/// 期限：够假 ccm 说完。
const SOON: Deadline = Deadline::secs(20);

struct Home {
    root: std::path::PathBuf,
    bin: std::path::PathBuf,
}

impl Home {
    fn new(tag: &str, tail: &str) -> Self {
        let root = test_home::scratch(&format!("ask-once-{tag}"));
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).expect("mkdir");
        // 马上被起 ⇒ 经 `write_exe` 写（本进程写的写端会漏进别的判据线程 fork 出来的子进程 ⇒ ETXTBSY）。
        test_home::write_exe(&bin.join(CCM), &fake_ccm(tail));
        Self { root, bin }
    }

    fn own(&self) -> Own {
        Own::issue_data_at(&self.root)
    }

    fn ask_as(
        &self,
        account: Option<&str>,
        prompt: &str,
        within: Deadline,
    ) -> Result<String, Said> {
        let reg = [crate::agents::fake::full_row(|| None)];
        let path = self.bin.display().to_string();
        ask_once_by(
            &reg,
            &self.own(),
            &FACE,
            &AskOnce {
                route: "fake",
                account,
                tier: Tier::Cheap,
                prompt,
                deadline: within,
            },
            Some(path.as_str()),
        )
    }

    fn ask(&self, prompt: &str, within: Deadline) -> Result<String, Said> {
        self.ask_as(Some("b"), prompt, within)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.bin.join(name)).unwrap_or_default()
    }

    fn argv(&self) -> Vec<String> {
        self.read("argv.txt").lines().map(str::to_string).collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// 交给 ccm 的那一行照这几截拼：`<args> <cheap> -- --ccm-agent <kind> <号那一截> --cwd <目录> --no-rotation`。
fn want_line(account: &[&str], cwd: &std::path::Path) -> Vec<String> {
    let kind =
        crate::agents::kind_of_route_among(&[crate::agents::fake::full_row(|| None)], "fake");
    [
        "--once",
        "-",
        "--model",
        "smallest",
        "--",
        "--ccm-agent",
        kind,
    ]
    .iter()
    .chain(account)
    .map(|s| s.to_string())
    .chain([
        "--cwd".to_string(),
        cwd.display().to_string(),
        "--no-rotation".to_string(),
    ])
    .collect()
}

/// ★ 钉号 · 点名那一家 · 不轮换 · 在家里不出会话的目录起；那一句只从 stdin 进；那一形的环境设上；回话照那一形读。
#[test]
fn the_line_pins_the_account_names_the_family_and_runs_in_the_hidden_dir() {
    let h = Home::new("line", "echo 'answer: ok'");
    assert_eq!(h.ask("translate these", SOON).expect("答了"), "ok");
    let hidden = hidden_work_dir(&h.own()).expect("目录");
    assert_eq!(h.argv(), want_line(&["--account", "b"], hidden.as_path()));
    assert_eq!(h.read("stdin.txt"), "translate these");
    assert!(
        !h.read("argv.txt").contains("translate these"),
        "那一句不进 argv"
    );
    assert_eq!(
        std::fs::canonicalize(h.read("cwd.txt").trim()).expect("cwd"),
        std::fs::canonicalize(hidden.as_path()).expect("hidden")
    );
    assert_eq!(h.read("env.txt"), "1");
}

/// ★ 账号 0（这台本来那一份登录）⇒ `--base`，不带 `--account`。
#[test]
fn the_bare_login_is_base_not_an_account() {
    let h = Home::new("base", "echo 'answer: ok'");
    assert_eq!(h.ask_as(None, "x", SOON).expect("答了"), "ok");
    let hidden = hidden_work_dir(&h.own()).expect("目录");
    assert_eq!(h.argv(), want_line(&["--base"], hidden.as_path()));
}

#[test]
fn an_unreadable_reply_says_where() {
    let h = Home::new("unreadable", "echo 'nothing here'");
    let e = h.ask("x", SOON).expect_err("读不懂");
    assert_eq!(e.code.as_deref(), Some("unreadable"));
    assert_eq!(e.raw.as_deref(), Some("no `answer:` line"));
}

#[test]
fn a_nonzero_exit_is_failed_with_its_first_line_as_raw() {
    let h = Home::new("exit", "echo 'not logged in' >&2; exit 3");
    let e = h.ask("x", SOON).expect_err("没成");
    assert_eq!(e.code.as_deref(), Some("failed"));
    assert_eq!(e.raw.as_deref(), Some("exit 3: not logged in"));
}

/// 这个进程还在不在（僵尸算不在：已经死了，只等收尸）。
#[cfg(target_os = "linux")]
fn alive(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| {
        s.rsplit_once(") ")
            .is_some_and(|(_, rest)| !rest.starts_with('Z'))
    })
}

/// ★ 过了期限 ⇒ `child_timed_out`，整组杀掉：假 ccm 起的子进程也不在了（杀是发信号，死要它被调度到 ⇒ 照事件等它死，上限是兜底那个数）。
#[cfg(target_os = "linux")]
#[test]
fn past_the_deadline_the_whole_group_is_killed() {
    let h = Home::new("slow", "sleep 30 & echo $! > \"$d/kid.txt\"; wait");
    let e = h.ask("x", Deadline::secs(1)).expect_err("超时");
    assert_eq!(e.code.as_deref(), Some(crate::platform::child::TIMED_OUT));
    let kid = h.read("kid.txt");
    let kid = kid.trim();
    assert!(!kid.is_empty(), "假 ccm 起了子进程");
    for _ in guard_core::wall::rounds() {
        if !alive(kid) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!alive(kid), "子进程 {kid} 还活着");
}

/// ★ 家里不出会话的目录建不了（数据目录那一层不在：只建一层）⇒ `io_failed`，一发都没起。
#[test]
fn an_unmakeable_hidden_dir_is_io_failed_and_nothing_runs() {
    let h = Home::new("io", "echo 'answer: ok'");
    let reg = [crate::agents::fake::full_row(|| None)];
    let path = h.bin.display().to_string();
    let e = ask_once_by(
        &reg,
        &Own::issue_data_at(&h.root.join("no-such-data-root")),
        &FACE,
        &AskOnce {
            route: "fake",
            account: Some("b"),
            tier: Tier::Cheap,
            prompt: "x",
            deadline: SOON,
        },
        Some(path.as_str()),
    )
    .expect_err("建不了");
    assert_eq!(e.code.as_deref(), Some("io_failed"));
    assert_eq!(h.read("argv.txt"), "", "一发都没起");
}

/// ★ 没有这一形的家 ⇒ `unsupported`：句子照注册表说那一家的叫法（路由名先认回那一家；认不出 ⇒ 照实那一句），不露路由名。
#[test]
fn a_family_without_the_form_is_unsupported_and_says_its_name_not_its_route() {
    use crate::agents::fake;
    // 第二家的路由名与 kind 不同：照路由名直接当 kind 说的就说不出它的叫法。
    let mut b = fake::family_row("stand-b", "CCM_STAND_B", "sb", false, || None);
    b.launch = b.launch.map(|l| crate::agents::LaunchFace {
        adapter_id: "route-b",
        ..l
    });
    let reg = [
        fake::family_row("stand-a", "CCM_STAND_A", "sa", true, || None),
        b,
    ];
    let said = |agent: &str| copy_text("beAskOnce.agent.unsupported", &[("agent", agent)]);
    for (route, want) in [
        ("route-b", said(fake::said_of("stand-b"))),
        ("stand-a", said(fake::said_of("stand-a"))),
        ("no-route", said(&copy_text("rsAgents.family.unsaid", &[]))),
    ] {
        let got = unsupported_among(&reg, route);
        assert_eq!(got.code.as_deref(), Some("unsupported"), "{route}");
        assert_eq!(got.said, want, "{route}");
    }
}

/// ★ 生产那一口：注册表里没有这条路由 ⇒ `unsupported`，句子不带路由名（找那一形先于起进程，判据因此不起真会话）。
#[test]
fn the_production_entry_refuses_an_unknown_route_without_naming_it() {
    let h = Home::new("prod", "echo 'answer: ok'");
    let e = ask_once(
        &h.own(),
        &AskOnce {
            route: "no-such-route",
            account: Some("b"),
            tier: Tier::Cheap,
            prompt: "x",
            deadline: SOON,
        },
    )
    .expect_err("没有这一形");
    assert_eq!(e.code.as_deref(), Some("unsupported"));
    assert!(!e.said.contains("no-such-route"), "{}", e.said);
}
