//! **号目录里的长期令牌（`oauth-token`）经 `ccm` 起会话时交给那个进程**（端到端，正反几向）。
//!
//! 隔离的家目录里一份账号库清单、`PATH` 上只有一个假 `claude`（把收到的账号目录与 `CLAUDE_CODE_OAUTH_TOKEN` 写进一个文件就退）。
//! 子进程走生产那一条：判号（这台的账号库）→ 本机直路那一行 `ccm …`（`launch_render::argv_of`）→ `ccm` 自己（exec 掉子进程）→ 假启动器。
//! 令牌全是现编的假值。买不到：真 claude 拿它发请求（请求头那一形另有假上游抓包为证）· tmux / 托管那两形（pane 里最终跑的就是直路这一趟）。

use std::path::{Path, PathBuf};

const CHILD_MARK: &str = "LTE_CHILD";
const CHILD_TEST_NAME: &str = "cross_control::long_token_e2e::long_token_child_entry_point";
const SID: &str = "0000a11c-0000-4000-8000-000000000007";
const TOKEN_ENV: &str = "CLAUDE_CODE_OAUTH_TOKEN";

/// 号 `z`：只有长期令牌（没有凭据文件）· `y`：只有凭据文件 · `w`：凭据文件 ＋ 读不出的长期令牌（空的）；账号 0 的共享根里也放一把。
fn sandbox(tag: &str) -> PathBuf {
    let root = test_home::scratch(tag);
    let home = root.join("home");
    let accts = home.join(".cc-monitor/accounts");
    for n in ["z", "y", "w"] {
        std::fs::create_dir_all(accts.join(n)).unwrap();
    }
    std::fs::write(accts.join("z/oauth-token"), "  tok-long-of-z\n").unwrap();
    std::fs::write(accts.join("y/.credentials.json"), "{}").unwrap();
    std::fs::write(accts.join("w/.credentials.json"), "{}").unwrap();
    std::fs::write(accts.join("w/oauth-token"), "\n").unwrap();
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::write(home.join(".claude/oauth-token"), "tok-long-of-base").unwrap();
    let row = |n: &str| {
        format!(
            "{{\"name\":\"{n}\",\"configDir\":\"{}\",\"isDefault\":false}}",
            accts.join(n).display()
        )
    };
    std::fs::write(
        accts.join("accounts.json"),
        format!(
            "{{\"version\":1,\"accounts\":[{},{},{}]}}",
            row("z"),
            row("y"),
            row("w")
        ),
    )
    .unwrap();
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // 马上被起 ⇒ 经 `write_exe` 写（本进程写的写端会漏进别的判据线程 fork 出来的子进程 ⇒ ETXTBSY）。
    test_home::write_exe(
        &bin.join("claude"),
        &format!(
            "#!/bin/sh\necho \"${{{TOKEN_ENV}-<unset>}} key=${{ANTHROPIC_API_KEY-<unset>}} mark=${{CCM_SHORT_LOGIN-<unset>}}\" > \"$LTE_OUT\"\n"
        ),
    );
    root
}

/// 子进程里起一次（`account` 是 `session-open` 那一格的 JSON；`outer` ＝ 外层环境里另设的几个变量，模拟在别的号起的会话里再起 · 查用量那一形）。
/// 假启动器被叫到 ⇒ `Ok(它收到的令牌)`；没被叫到 ⇒ `Err(子进程的 stderr)`。另回子进程的整段输出（查令牌有没有漏进去）。
fn launch_in_child(
    root: &Path,
    account: &str,
    outer: &[(&str, &str)],
) -> (Result<String, String>, String) {
    let out = root.join("out");
    let _ = std::fs::remove_file(&out);
    let mut cmd = test_home::rerun(CHILD_TEST_NAME);
    cmd.env(CHILD_MARK, account)
        .env("HOME", root.join("home"))
        .env("PATH", root.join("bin"))
        .env("LTE_OUT", &out)
        // 当成已在托管终端里那一跳（托管进程给它设 `CCM_HOST`）：直路 exec。
        .env(crate::host::managed::run::HOST_ENV, "lte")
        .current_dir(root);
    for (k, v) in outer {
        cmd.env(k, v);
    }
    let run = cmd.output().expect("起子进程");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let got = std::fs::read_to_string(&out)
        .map(|s| s.trim().to_string())
        .map_err(|_| said.clone());
    (got, said)
}

/// ★ 有长期令牌的号 ⇒ 那个进程拿到它（首尾空白去掉），外层的 `ANTHROPIC_API_KEY` 摘掉（不然令牌被忽略），而且只经环境：子进程打出来的任何一行里都没有它。
/// 没有的号、外层带着别的号的令牌 ⇒ 摘掉（不悄悄用了别的号）。查用量那一形（`CCM_SHORT_LOGIN`）⇒ 不交、记号不往下传。
/// 读不出 ⇒ 不起，照实说是哪一份。账号 0 ⇒ 照共享根里那一份。
#[test]
fn launching_with_a_long_lived_token_hands_it_to_the_agent_only_through_its_environment() {
    let root = sandbox("lte");
    let z = "{\"kind\":\"named\",\"name\":\"z\"}";

    let (got, said) = launch_in_child(&root, z, &[("ANTHROPIC_API_KEY", "sk-fake-outer")]);
    assert_eq!(
        got.as_deref(),
        Ok("tok-long-of-z key=<unset> mark=<unset>"),
        "z 的长期令牌没交给 claude（或外层的 key 没摘）"
    );
    assert!(
        !said.contains("tok-long-of-z"),
        "令牌漏进了 ccm 打出来的话：{said}"
    );

    let (got, _) = launch_in_child(
        &root,
        "{\"kind\":\"named\",\"name\":\"y\"}",
        &[(TOKEN_ENV, "tok-long-of-another")],
    );
    assert_eq!(
        got.as_deref(),
        Ok("<unset> key=<unset> mark=<unset>"),
        "y 没有长期令牌，外层那一把该摘掉"
    );

    let (got, _) = launch_in_child(&root, z, &[("CCM_SHORT_LOGIN", "1")]);
    assert_eq!(
        got.as_deref(),
        Ok("<unset> key=<unset> mark=<unset>"),
        "查用量那一形不该交长期令牌"
    );

    let (got, said) = launch_in_child(&root, "{\"kind\":\"named\",\"name\":\"w\"}", &[]);
    assert!(got.is_err(), "w 的长期令牌读不出，却起了（收到 {got:?}）");
    assert!(said.contains("oauth-token"), "读不出却没说是哪一份：{said}");

    let (got, _) = launch_in_child(&root, "{\"kind\":\"base\"}", &[]);
    assert_eq!(
        got.as_deref(),
        Ok("tok-long-of-base key=<unset> mark=<unset>"),
        "账号 0 没照共享根里那一份交"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
#[ignore = "子进程入口：只在被父判据用 LTE_CHILD 拉起时才跑"]
fn long_token_child_entry_point() {
    let Ok(account) = std::env::var(CHILD_MARK) else {
        return;
    };
    use crate::control::sessions::launch::launch_render::{self as lr, Act, Here, Launch};
    let ask: crate::control::sessions::launch::launch_account::AccountAsk =
        serde_json::from_str(&account).expect("入参照线上形状收得下");
    let account = crate::faces::accounts::launch_account_face::with_facts("claude", |f| {
        crate::control::sessions::launch::launch_account::settle(
            &ask,
            Some(SID),
            &Default::default(),
            f,
        )
    })
    .expect("号判得出来");
    let (launcher, default_launcher) = Launch::launchers("claude", &Default::default());
    let l = Launch {
        agent: "claude".into(),
        act: Act::Resume(SID.into()),
        tmux: None,
        cwd: None,
        model: None,
        launcher,
        default_launcher,
        preset_args: Vec::new(),
        alias: None,
    };
    let caps = crate::control::sessions::launch::ccm::ccm_launcher_with(
        crate::platform::tmux::TMUX_PLATFORM,
    )
    .into_iter()
    .map(str::to_string)
    .collect();
    let argv = lr::argv_of(
        &l,
        &account,
        Here::Local { windows: false },
        false,
        &caps,
        "ccm",
    )
    .expect("渲得出那一行");
    let code = crate::control::sessions::launch::ccm::run(
        &argv[1..],
        &argv[..1],
        &crate::platform::fs::Own::issue(),
        crate::faces::accounts::launch_account_face::list_at,
    );
    panic!("ccm 没有 exec 掉自己（退出码 {code}）");
}
