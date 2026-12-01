//! # 要求住址：`INVARIANTS §33a`（`ccm --print` 是平价预言机：说的就是真跑做的，而且是纯的）
//!
//! 核原文：`INVARIANTS §33a` 铁律 1 逐字「凡是真 exec 路会设置的、**ccm 自己决定的环境变量**，`--print` **必须**说出来，且**顺序对齐**」，
//! 铁律 2 逐字「**`--print` 仍然必须是纯的**」—— 段序 · 机器级 env 在前 · print 与真跑读同一个计划 · 在不在 tmux 不进 print 那一侧，判的正是这两条。
//! 次住址（逐字核过）：会话名那几条对「给会话起一个**你认得出来**的名字」；attach 目标对 `INVARIANTS §31a` 的精确形态；
//! 默认 cwd 是恒等对；登记不成要出声对 `D4`；账号库解析不动不说成没有对 `D7`；
//! 容器收尾先自检对「确认放在 ccm 收尾最前面」。账号四条路 / quote / `set -f` / BOM 那几条是普通单测，没有逐字原文。〔JA1 点址 2026-09-24〕

use crate::accounts::manage::library::AccountRow;
use crate::ccm_line::argv::{flag, Die, Parsed};
use crate::ccm_line::{tmux_steps_aside, TmuxNaming};
use crate::common::session_snapshot::TakenNames;
use crate::control::sessions::launch::ccm::plan::test_support::no_library;
use crate::control::sessions::launch::ccm::plan::SELF_CHECK_IN_PANE;
use crate::control::sessions::launch::ccm::plan::*;
use crate::wire::TerminalHost;
use cmd_wire::accounts::AccountsList;
use shell_quote_core::posix_quote as sq;

/// 本文件的夹具把 ccm 选项写在前 ⇒ 喂解析器之前换成 `--` 切分的排列（意图逐词不变）。
fn parse(a: &[String]) -> Result<Parsed, crate::ccm_line::argv::Die> {
    crate::ccm_line::argv::test_support::parse(
        &crate::ccm_line::argv::test_support::mixed_to_split(a),
    )
}

/// Claude 找上游读的那个变量（夹具照它那一家填 `Env::base_url_env`）。
const BASE_URL_ENV: &str = crate::agents::claudecode::paths::BASE_URL_ENV;

fn env() -> Env {
    Env {
        home: "/home/pi".into(),
        pwd: "/p".into(),
        accts_manifest: "/nonexistent/accounts.json".into(),
        account_env: "CLAUDE_CONFIG_DIR".into(),
        base_url_env: BASE_URL_ENV.into(),
        self_argv: vec!["/usr/local/bin/ccm".into()],
        ..Default::default()
    }
}

/// 一家起之前清掉的那几个：它的嵌套标记（照注册表那一格取）∪ 各家「我是哪个会话」的变量（`nested_of`）。
/// 别家的名字只经注册表到这里，期望值里不抄（名字本身由 `agent-profile-golden.tsv` 钉）。
fn cleared_of(kind: &str) -> Vec<String> {
    let face = crate::agents::launch_face_among(crate::agents::REGISTRY, kind)
        .expect("注册表里有这一家的起会话事实");
    nested_of(face.nested_env)
}

/// Claude 那一家起之前清掉的：它自己那四个照字面写（顺序决定字节），后面跟着别家的会话号变量。
fn claude_cleared() -> Vec<String> {
    nested_of(&[
        "CLAUDECODE",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_CODE_CHILD_SESSION",
    ])
}

/// `env -u A -u B `（摘掉这几个、只给这一条命令）；空 ⇒ 空串。
fn env_u(vars: &[&str]) -> String {
    if vars.is_empty() {
        return String::new();
    }
    let us: Vec<String> = vars.iter().map(|k| format!("-u {k}")).collect();
    format!("env {} ", us.join(" "))
}

fn plan_of(args: &[&str], env: &Env, t: &dyn Fn() -> AccountsList) -> Plan {
    plan_of_with(args, env, t, None)
}

/// 造一份**固定快照**的 `TakenNames`。
///
/// 🔴 只能这么造 —— `TakenNames` 的字段是 `common::session_snapshot` 私有的，
/// 本模块（含测试段）**写不出第二种构造法**。这正是要的形状：
/// 「铸名另起一份名字集合」在这里是**编译不过**，不是靠注释劝阻。
fn snapshot_of(names: &[&str]) -> TakenNames {
    let rows: Vec<crate::common::session_snapshot::SessionRow> = names
        .iter()
        .map(|n| crate::common::session_snapshot::SessionRow {
            name: (*n).to_string(),
            ccm_sid: String::new(),
        })
        .collect();
    crate::common::session_snapshot::SessionSnapshot::with_prober(move || Ok(rows.clone()))
        .taken_names()
        .expect("固定夹具问得到")
}

fn plan_of_with(
    args: &[&str],
    env: &Env,
    t: &dyn Fn() -> AccountsList,
    taken: Option<&TakenNames>,
) -> Plan {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match parse(&a).expect("该解析得动") {
        Parsed::Opts(o) => build(&o, env, t, taken).expect("该算得出计划"),
        other => panic!("{other:?}"),
    }
}

fn printed(args: &[&str]) -> String {
    render(&plan_of(args, &env(), &no_library))
}

/// 〔搬自 `ccm-cli`「零修饰」「resume <sid>」「--launcher 覆盖」「--base」「--model」
/// 「--agent codex」「-- 透传」与 `ccm-contract-parity` B 组的顺序那几条〕
///
/// 这一条钉的是**一条起会话命令长什么样**：段的顺序就是契约
/// （CCM_ENV → 账号目录 → 清嵌套 → cd → exec）。
/// `--resume` / `--model` 不再是 ccm 的：原样接在启动器后面（resume 不由 ccm 拼、`--model` 不变成 export `ANTHROPIC_MODEL`）。
#[test]
fn the_shape_of_one_launch_command_line() {
    let nested = format!("unset {}", claude_cleared().join(" "));
    assert_eq!(
        printed(&["--cwd", "/p"]),
        format!("{nested}; cd '/p' && exec claude")
    );
    assert_eq!(
        printed(&["--resume", "abc-123", "--cwd", "/p", "--launcher", "claude"]),
        format!("{nested}; cd '/p' && exec claude --resume abc-123")
    );
    assert_eq!(
        printed(&["--cwd", "/p", "--base"]),
        format!("unset CLAUDE_CONFIG_DIR; {nested}; cd '/p' && exec claude")
    );
    assert_eq!(
        printed(&["--cwd", "/p", "--model", "opus"]),
        format!("{nested}; cd '/p' && exec claude --model opus")
    );
    // codex：换启动器 + **不清** claude 的嵌套标记（清它自己的嵌套标记 ∪ 各家的会话号变量，同起子进程原语）
    assert_eq!(
        printed(&["--cwd", "/p", "--ccm-agent", "codex"]),
        format!(
            "unset {}; cd '/p' && exec codex --no-daemon",
            cleared_of("codex").join(" ")
        )
    );
    // 透传参数含特殊字符 ⇒ 正确 quote
    assert_eq!(
        printed(&["--cwd", "/p", "--", "-p", "hi there"]),
        format!("{nested}; cd '/p' && exec claude -p 'hi there'")
    );
    // 不写 `--` 也一样交出去。
    assert_eq!(
        printed(&["-p", "hi there", "--cwd", "/p"]),
        format!("{nested}; cd '/p' && exec claude -p 'hi there'")
    );
}

/// 起会话不替 cc-bus 交身份：cc-bus 问 cc-monitor 的 `session-self`（按进程认），哪一家都一样。
#[test]
fn no_agent_gets_a_bus_identity_at_launch() {
    for agent in ["claude", "codex"] {
        let line = printed(&["--cwd", "/p", "--ccm-agent", agent]);
        assert!(
            !line.contains("CC_BUS_ID") && !line.contains("display-message"),
            "{agent}: {line}"
        );
    }
}

/// 〔搬自 `ccm-cli` 账号那一族：显式 / 继承 / 默认号 / --base 四条路〕
///
/// ✅ 最后那条（裸终端落默认号）**是要的行为**，
/// 不是病灶；③ 那条（不许覆盖继承）是同一裁的另一半。见 [`account_for`] 头注。
#[test]
fn the_four_ways_an_account_gets_picked() {
    let dz = tempdir();
    let db = tempdir();
    let t = table(&[
        ("z", Some(dz.as_str()), true),
        ("b", Some(db.as_str()), false),
    ]);
    let mut e = env();
    // ① 显式 --account 赢
    assert!(render(&plan_of(&["--cwd", "/p", "--account", "b"], &e, &t))
        .contains(&format!("export CLAUDE_CONFIG_DIR='{db}'")));
    // ② 裸终端（无继承）⇒ 落 manifest 默认号 z
    assert!(render(&plan_of(&["--cwd", "/p"], &e, &t))
        .contains(&format!("export CLAUDE_CONFIG_DIR='{dz}'")));
    // ③ 外层已继承 ⇒ **保留继承的**，不被默认号静默覆盖（真机复现过的静默换号）
    e.inherited_config_dir = Some(db.clone());
    let line = render(&plan_of(&["--cwd", "/p"], &e, &t));
    assert!(
        !line.contains("export CLAUDE_CONFIG_DIR"),
        "不许覆盖继承：{line}"
    );
    // ④ --base 显式清空，不受继承影响
    assert!(
        render(&plan_of(&["--cwd", "/p", "--base"], &e, &t)).contains("unset CLAUDE_CONFIG_DIR")
    );
    // ⑤ 显式 --account 压过继承
    assert!(render(&plan_of(&["--cwd", "/p", "--account", "z"], &e, &t))
        .contains(&format!("export CLAUDE_CONFIG_DIR='{dz}'")));
}

/// 〔搬自 `ccm-cli`「账号不存在 → 中止」「可用列表」「无账号库 → 退化为基座」〕
#[test]
fn picking_an_account_never_falls_back_to_a_different_one() {
    let dz = tempdir();
    let t = table(&[("z", Some(dz.as_str()), true), ("f", None, false)]);
    let a: Vec<String> = ["--cwd", "/p", "--account", "nope"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let o = match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => o,
        other => panic!("{other:?}"),
    };
    let Die(msg) = build(&o, &env(), &t, None).expect_err("不存在的账号必须中止");
    assert!(
        copy_core::copy_matches_with(
            "bePlan.resolveAccount.unavailable",
            &[("account", "nope"), ("names", "z f")],
            &msg
        ),
        "{msg}"
    );
    // 无账号库 ⇒ 一个字都不说，退化为基座（没有 CLAUDE_CONFIG_DIR 注入）
    let empty = no_library;
    assert!(!render(&plan_of(&["--cwd", "/p"], &env(), &empty)).contains("CLAUDE_CONFIG_DIR="));
}

/// 家目录说不出 ⇒ 点名的号照实拒：中止那一句就是 `platform::paths::under_home` 拒的那一句（判法只在那里），
/// 不报成「不在 /.cc-monitor/… 里」，也不拿空的清单路径去问盘。
#[test]
fn a_named_account_is_refused_plainly_when_the_home_is_unsaid() {
    let why = crate::platform::paths::under_home(
        Some(std::path::Path::new("")),
        relay_route_core::ACCOUNTS_DIR_REL,
    )
    .expect_err("空家 ⇒ 拒");
    // 清单成品不带那一句：中止句由计划自己问 `under_home` 得来，不靠成品里的字。
    let refused = no_library;
    let mut e = env();
    e.home = std::path::PathBuf::new();
    e.accts_manifest = accts_manifest_under(&e.home);
    let a: Vec<String> = ["--cwd", "/p", "--account", "work"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Parsed::Opts(o) = parse(&a).expect("解析得动") else {
        panic!("该是起会话那一形")
    };
    let Die(msg) = build(&o, &e, &refused, None).expect_err("家说不出还照起了");
    assert_eq!(msg, why);
}

/// 〔搬自 `ccm-cli`「deriveTmuxName 对拍」那 5 条（跨语言双写点的**本侧**）〕
///
/// ⚠ **如实边界**：bash 那版是拿 `npx tsx` 真跑前端那个函数来对拍的（跨语言）。
/// 这里只钉**本侧**的规则，**跨语言那一半没了** —— 登记在件文件 `§8`，不许读成等价。
#[test]
fn the_session_name_derivation_rule() {
    assert_eq!(derive_tmux_name("/home/pi/proj"), "proj-cc");
    assert_eq!(derive_tmux_name("/home/pi/a  b"), "a-b-cc");
    assert_eq!(derive_tmux_name("/home/pi/proj///"), "proj-cc");
    assert_eq!(derive_tmux_name("/"), "session-cc");
    assert_eq!(derive_tmux_name("/home/pi/.hidden.dir"), "hidden-dir-cc");
    // 截 32 之后再剥首尾 `-`（顺序承重：先剥后截会留下一个尾 `-`）
    assert_eq!(
        derive_tmux_name(&format!("/x/{}", "a".repeat(40))),
        format!("{}-cc", "a".repeat(32))
    );
}

/// 要求：「tmux 名派生 ＋ 撞名避让只留后端」—— 分叉那条的基名随派生一起搬来（原 `fork-launch.vitest.ts::forkTmuxName` 那一族）。
/// 基名必须与源名不同（同名 ⇒ `ccm` 把新会话接进原窗口）；拿 cwd 当源也必须是一个**建得出来**的新会话名（真正的消费者 [`validate_tmux_name`] 收得下）。
#[test]
fn the_fork_base_differs_from_its_source_and_is_always_a_legal_new_name() {
    assert_eq!(fork_tmux_base("myproj-cc"), "myproj-fork-cc");
    assert_eq!(fork_tmux_base("bare"), "bare-fork-cc");
    assert_eq!(fork_tmux_base("/home/pi/proj"), "proj-fork-cc");
    assert_eq!(fork_tmux_base("/"), "session-fork-cc");
    assert_eq!(fork_tmux_base(""), "session-fork-cc");
    let taken = snapshot_of(&["myproj-fork-cc", "myproj-fork-cc-2"]);
    assert_eq!(
        mint_tmux_name(&fork_tmux_base("myproj-cc"), &taken),
        "myproj-fork-cc-3"
    );
    for src in [
        "/home/pi/proj",
        "/tmp/e2e-remote",
        "/p/my proj",
        "/",
        "",
        "中文目录",
        "myproj-cc",
    ] {
        let n = fork_tmux_base(src);
        assert_ne!(n, src);
        assert!(
            validate_tmux_name(&n).is_ok(),
            "源 {src:?} 产出了建不出来的名字 {n:?}"
        );
        assert!(n.ends_with("-cc"), "{n} 丢了 -cc 形状");
    }
}

/// 〔搬自 `ccm-cli` 与当年那份派生 e2e 的取名那一族〕**三条取名路的退让态度不一样。**
///
/// 🔴 这一条是**自查逮到的**（铁律 15 那次）：头一版原生实现**整个没有退让**，
/// 于是 `--tmux-base=<基名>`（`C15` 那条路，它的全部意义就是「撞了就退让」）
/// **静默退化成了 `--tmux=<名>`** —— 写了个修饰、看起来生效了、实际被吃掉。
#[test]
fn only_two_of_the_three_naming_paths_step_aside_on_a_collision() {
    let e = env();
    let t = no_library;
    // 🔴 量的是**最终名**，不是那个「要不要退让」的布尔。
    //    量布尔的话「布尔为 true 而退让根本没被执行」照样绿 ——
    //    那就是「退让被静默吃掉」那个病换个位置。
    let taken = snapshot_of(&["n1", "proj-cc"]);
    let path = |args: &[&str]| match plan_of_with(args, &e, &t, Some(&taken)) {
        Plan::Container(c) => c.name,
        other => panic!("该是容器路：{other:?}"),
    };
    // 显式名：**不退让** —— 调用方说的就是要这个名，撞了走 C14 响亮失败
    assert_eq!(path(&["--ccm-tmux=n1", "--cwd", "/p"]), "n1");
    // 基名：退让（调用方随后要读回真名字）
    assert_eq!(path(&["--tmux-base", "n1", "--cwd", "/p"]), "n1-2");
    // 不给名、从 cwd 派生：退让
    assert_eq!(path(&["--ccm-tmux", "--cwd", "/x/proj"]), "proj-cc-2");
    // 真取到的名字与 `tmux_steps_aside` 那一处说的一致（别名页那句说明照的就是它）。
    for (naming, args, base) in [
        (
            TmuxNaming::Fixed,
            &["--ccm-tmux=n1", "--cwd", "/p"][..],
            "n1",
        ),
        (
            TmuxNaming::Base,
            &["--tmux-base", "n1", "--cwd", "/p"][..],
            "n1",
        ),
        (
            TmuxNaming::Auto,
            &["--ccm-tmux", "--cwd", "/x/proj"][..],
            "proj-cc",
        ),
    ] {
        assert_eq!(path(args) != base, tmux_steps_aside(naming), "{naming:?}");
    }
    // 问不到快照（`None`）⇒ 诚实降级成「不退让」，不是「假装没占」之外的第三种行为
    assert_eq!(
        match plan_of_with(&["--ccm-tmux", "--cwd", "/x/proj"], &e, &t, None) {
            Plan::Container(c) => c.name,
            other => panic!("该是容器路：{other:?}"),
        },
        "proj-cc"
    );
    // 退让规则本身
    assert_eq!(next_free_name("n1", &[]), "n1");
    assert_eq!(next_free_name("n1", &["other".into()]), "n1");
    assert_eq!(next_free_name("n1", &["n1".into()]), "n1-2");
    assert_eq!(next_free_name("n1", &["n1".into(), "n1-2".into()]), "n1-3");
    // 只撞中间那个不影响：2 空着就取 2
    assert_eq!(next_free_name("n1", &["n1".into(), "n1-3".into()]), "n1-2");
}

/// ★★ **死值验：`--print` 相对于快照是**纯**的。**
///
/// 口径由 `§0c` 定死：**同一份快照 ＋ 同一份输入 ⇒ 同一份输出**（不是「不查实时状态」）。
/// 判据喂的就是一个**固定夹具快照**。
#[test]
fn printing_twice_against_the_same_snapshot_gives_the_same_line() {
    let e = env();
    let t = no_library;
    let taken = snapshot_of(&["proj-cc", "proj-cc-2"]);
    let once = render(&plan_of_with(
        &["--ccm-tmux", "--cwd", "/x/proj"],
        &e,
        &t,
        Some(&taken),
    ));
    let twice = render(&plan_of_with(
        &["--ccm-tmux", "--cwd", "/x/proj"],
        &e,
        &t,
        Some(&taken),
    ));
    assert_eq!(once, twice, "同一份快照喂两次，`--print` 吐了两样东西");
    assert!(
        once.contains("proj-cc-3"),
        "喂进去的快照里 `proj-cc` 与 `proj-cc-2` 都占着，名字该让到 `proj-cc-3`。\n             实得：{once}"
    );
}

/// ★★ **死值验：快照变了，名字必须跟着变。**
///
/// 这一条是上一条的**反面**，缺了它「纯」就退化成「恒定」——
/// 一个把名字写死的实现能同时通过「喂两次一样」和「不查实时状态」。
#[test]
fn a_different_snapshot_moves_the_name() {
    let e = env();
    let t = no_library;
    let name = |taken: &TakenNames| match plan_of_with(
        &["--ccm-tmux", "--cwd", "/x/proj"],
        &e,
        &t,
        Some(taken),
    ) {
        Plan::Container(c) => c.name,
        other => panic!("该是容器路：{other:?}"),
    };
    assert_eq!(name(&snapshot_of(&[])), "proj-cc");
    assert_eq!(name(&snapshot_of(&["proj-cc"])), "proj-cc-2");
    assert_eq!(name(&snapshot_of(&["proj-cc", "proj-cc-2"])), "proj-cc-3");
}

/// ★★ **名字是 `<项目名>-cc`，sid 一个片段都不许进去；而 sid 必须还在载荷里。**
///
/// 下半段：sid **必须还在**，只是**不在名字里** —— 它随 `--resume` 进窗格；`@ccm_sid` 由后端认过会话文件才打。
#[test]
fn the_session_name_reads_like_a_project_and_the_sid_rides_the_payload() {
    let e = env();
    let t = no_library;
    const SID: &str = "cb3230f3-dead-beef-0000-111122223333";
    let plan = plan_of_with(
        &["--resume", SID, "--ccm-tmux", "--cwd", "/home/pi/my-proj"],
        &e,
        &t,
        Some(&snapshot_of(&[])),
    );
    let Plan::Container(c) = plan else {
        panic!("该是容器路")
    };
    assert_eq!(c.name, "my-proj-cc", "名字该读得出是哪个项目");
    // ① 名字里出现 sid 片段 ⇒ 红。逐字扫**每一个** ≥4 字符的前缀，不是只看 8 位那一种。
    let mut checked = 0usize;
    for k in 4..=SID.len() {
        let frag = &SID[..k];
        checked += 1;
        assert!(
            !c.name.contains(frag),
            "会话名 {:?} 里带着 sid 片段 {frag:?} —— 用户定，逐字：\n                 「**要是可读的名字 / 不要id**」",
            c.name
        );
    }
    assert!(
        checked > 30,
        "只扫了 {checked} 个片段 —— 扫描器坏了，本条在空转"
    );
    // ④ 而 sid 本身**必须还在**：它随 `--resume` 进窗格（`P3` 逐字：名字不是 sid 的载体）。
    assert!(
        c.payload.contains(&format!("'--resume' '{SID}'")),
        "sid 从载荷里消失了 —— 「不进名字」不等于「不要了」：{}",
        c.payload
    );
}

/// 〔搬自 `ccm-cli` 名字校验那一族〕—— 会话名会被拼进 tmux 目标语法，是一条注入面。
///
/// 要求住址：`INVARIANTS §47`（外部值拼进 shell / 交给对端之前本侧先过放行判定）；①形。
///
/// 规则今天住 `control/sessions/terminals/gate_rules.rs`（全仓唯一一份）；本函数只剩「说哪一句」。多出来两格（欺骗字符 · 超过 128）各一条，
/// 正控加两个真实会走的名字（带空格 · 中文），免得三句话焊成恒拒。
#[test]
fn a_session_name_that_would_confuse_tmux_is_refused() {
    for ok in ["ok-name", "my session", "项目", &"a".repeat(128)] {
        assert!(validate_tmux_name(ok).is_ok(), "{ok:?} 该建得出来");
    }
    for bad in ["", "-lead", "a*b", "a?b", "a.b", "a:b", "a=b", "a\u{1}b"] {
        assert!(validate_tmux_name(bad).is_err(), "'{bad}' 不该被放行");
    }
    let deceptive = validate_tmux_name("a\u{202e}b").expect_err("欺骗字符该拒");
    assert!(
        copy_core::copy_matches("bePlan.validateTmuxName.deceptive", &deceptive.0),
        "{}",
        deceptive.0
    );
    let long = validate_tmux_name(&"a".repeat(129)).expect_err("超过 128 该拒");
    assert!(long.0.contains("128"), "{}", long.0);
}

/// 容器路：外层 tmux 编排必须带上会话名 / cwd / 内层载荷、不写身份，
/// 而**内层载荷必须显式带上账号**（不能靠继承穿 tmux 边界 —— 否则就是静默换号）。
#[test]
fn the_container_path_carries_every_intent_inward() {
    let db = tempdir();
    let t = table(&[
        ("z", Some(db.as_str()), true),
        ("b", Some(db.as_str()), false),
    ]);
    let mut e = env();
    e.inherited_config_dir = Some(db.clone());
    let p = plan_of(
        &[
            "--resume",
            "p1",
            "--ccm-tmux=cc-p1",
            "--cwd",
            "/tmp",
            "--base",
        ],
        &e,
        &t,
    );
    let out = render(&p);
    let Plan::Container(c) = &p else {
        panic!("该是容器路：{p:?}")
    };
    assert!(out.contains("-s cc-p1"), "会话名没进 new-session：{out}");
    // 建会话必须 detached：不带 `-d` 就在当前终端 attach，「先建 → send-keys 打字 → 最后 attach」的顺序整个落空。
    assert!(
        out.contains("new-session -d -s cc-p1"),
        "new-session 没带 -d：{out}"
    );
    assert!(out.contains("-c /tmp"), "cwd 没进 -c：{out}");
    assert!(
        !out.contains("@ccm_sid_expect"),
        "意图键没有读者，建会话那一串不写它：{out}"
    );
    assert!(
        !out.contains("@ccm_sid ") && !out.contains("@ccm_sid'"),
        "不许写**事实**标记 @ccm_sid（那是通道 B 的，破坏性动作只认它）：{out}"
    );
    // 内层载荷：按 argv 元素逐个 quote 过一层，所以判的是 payload 本身
    // `--resume` 是透传，内层放在 `--` 后面原样交出去。
    assert!(
        // 内层 `self <交给 claude 的…> -- <ccm 的…>`：`--resume` 在 `--` 左边。
        c.payload.contains("/ccm' '--resume' 'p1' '--' '--cwd'"),
        "resume 没进内层：{}",
        c.payload
    );
    assert!(
        c.payload.contains("'--base'"),
        "--base 没进内层（账号维度恒显式表态）：{}",
        c.payload
    );
    assert!(!c.payload.contains("--ccm-sid"), "{}", c.payload);
    // 〔搬自 `ccm-print-parity` 场景 newTmuxCustomLauncher / resumeTmuxWithModel〕
    let p4 = plan_of(
        &[
            "--ccm-tmux=n4",
            "--cwd",
            "/p",
            "--launcher",
            "CCMPROBE",
            "--model",
            "opus",
        ],
        &env(),
        &no_library,
    );
    let Plan::Container(c4) = &p4 else {
        panic!("该是容器路")
    };
    assert!(
        c4.payload.contains("'--launcher' 'CCMPROBE'"),
        "{}",
        c4.payload
    );
    assert!(
        c4.payload.contains("/ccm' '--model' 'opus' '--' '--cwd'"), // `--model` 在 `--` 左边
        "{}",
        c4.payload
    );
    // 继承账号那条路：内层必须显式 export 继承来的那个目录
    let p2 = plan_of(&["--ccm-tmux=n1", "--cwd", "/p"], &e, &t);
    let Plan::Container(c2) = &p2 else {
        panic!("该是容器路")
    };
    assert!(
        c2.payload
            .starts_with(&format!("export CLAUDE_CONFIG_DIR={}; ", sq(&db))),
        "内层没把继承来的账号显式化（tmux 边界会吃掉它）：{}",
        c2.payload
    );
    // 而且绝不能落到默认号 z 上
    assert!(
        !c2.payload.contains("'--account'"),
        "不许悄悄换成默认号：{}",
        c2.payload
    );
    // 裸终端（无继承）⇒ 内层仍落默认号 z（粘滞体验）
    let mut e2 = env();
    e2.inherited_config_dir = None;
    let p3 = plan_of(&["--ccm-tmux=n1", "--cwd", "/p"], &e2, &t);
    let Plan::Container(c3) = &p3 else {
        panic!("该是容器路")
    };
    assert!(
        c3.payload.contains("'--account' 'z'"),
        "裸终端该落默认号：{}",
        c3.payload
    );
}

/// 🔴 **继承来的两个变量必须被显式化到载荷内侧** —— tmux 的进程边界会吃掉外层那句 `export`。
///
/// ⚠ **[`the_container_path_carries_every_intent_inward`] 顶不了这一格**：
/// 它只钉了 `CLAUDE_CONFIG_DIR`（账号那条），中转地址**一个字都没提**。
///
/// # 为什么两条一起钉、且要**非空对照**
///
/// 「没设那个变量 ⇒ 不加前缀」与「设了 ⇒ 加前缀」必须成对：只钉后者的话，
/// 「无条件加一个空 export」也能全绿，而那会把内层的值**清空**（比不转发更坏）。
#[test]
fn the_container_path_forwards_every_inherited_variable_inward() {
    let db = tempdir();
    let base = |e: &Env| -> String {
        let p = plan_of(&["--ccm-tmux=n1", "--cwd", "/p"], e, &no_library);
        let Plan::Container(c) = p else {
            panic!("该是容器路")
        };
        c.payload
    };
    // 非空对照：两个都没有 ⇒ 载荷就是裸 argv（证明这把尺子不是恒带前缀）。
    let clean = base(&env());
    assert!(
        !clean.contains("export "),
        "两个变量都没设，载荷却带了 export —— 那会把内层的值清空：{clean}"
    );
    // ① 继承来的账号目录（真机复现过的静默换号）。
    let mut e1 = env();
    e1.inherited_config_dir = Some(db.clone());
    assert!(
        base(&e1).starts_with(&format!("export CLAUDE_CONFIG_DIR={}; ", sq(&db))),
        "继承来的账号没被显式化：{}",
        base(&e1)
    );
    // ② 中转地址。
    let mut e2 = env();
    e2.inherited_base_url = Some("https://relay.example/v1".into());
    assert!(
        base(&e2).starts_with("export ANTHROPIC_BASE_URL='https://relay.example/v1'; "),
        "中转地址没被显式化 ⇒ 走 tmux 的会话静默不走中转：{}",
        base(&e2)
    );
    // ③ 值必须经 `sq`（带引号 / 空格的值不许把载荷拆断）。
    let mut e4 = env();
    e4.inherited_base_url = Some("https://relay.example/it's here".into());
    assert!(
        base(&e4).starts_with(&format!(
            "export ANTHROPIC_BASE_URL={}; ",
            sq("https://relay.example/it's here")
        )),
        "转发的值没经 quote：{}",
        base(&e4)
    );
}

/// 〔搬自 `ccm-print-parity`「含空格 cwd 正确带引号」与 `ccm-cli` 的 quote 那族〕
#[test]
fn every_value_that_reaches_a_shell_is_quoted() {
    let out = render(&plan_of(
        &["--ccm-tmux", "--cwd", "/home/pi/my proj"],
        &env(),
        &no_library,
    ));
    assert!(out.contains("-c '/home/pi/my proj'"), "{out}");
    assert!(out.contains("-s my-proj-cc "), "{out}");
}

/// 〔搬自 `ccm-print-parity`「attach 到 cc-p1」〕—— `=名:` 是 tmux 的**精确匹配**形。
#[test]
fn attach_uses_the_exact_match_target() {
    // `attach <名>` 写作 `--attach <名>`
    assert_eq!(
        printed(&["--attach", "cc-p1"]),
        "case x${TMUX:-} in x) tmux -u attach -t '=cc-p1:';; *) tmux -u switch-client -t '=cc-p1:';; esac"
    );
}

/// 已经在 tmux 里敲给了名字的那几形（`--attach <名>` · `--ccm-tmux=<名>` · `--tmux-base <基名>`）：接进去用 `switch-client`
/// （在 tmux 里 `attach` 是拒的 ⇒ 会话建了、claude 起了，ccm 却 rc 1、人还留在原窗格）；不在 tmux 里照旧 `attach`。
/// 两条都是 UTF-8 客户端（`-u` 排在子命令之前，`common::tmux_utf8`）：没有 UTF-8 locale 的终端里，非 UTF-8 客户端把 tab 与中文画成 `_`。
/// 拿渲好的那一段真跑（假 tmux 记下前两个词：旗 ＋ 子命令）。
#[cfg(unix)]
#[test]
fn naming_a_session_from_inside_tmux_switches_the_client() {
    let dir = test_home::scratch("w5-join");
    let log = dir.join("said");
    let fake = dir.join("tmux");
    // 马上被起 ⇒ 经 `write_exe` 写（本进程写的写端会漏进别的判据线程 fork 出来的子进程 ⇒ ETXTBSY）。
    test_home::write_exe(
        &fake,
        &format!("#!/bin/sh\necho \"$1 $2\" >> '{}'\n", log.display()),
    );
    let tail_of = |args: &[&str]| -> String {
        let Plan::Container(c) = plan_of(args, &env(), &no_library) else {
            panic!("该是容器路：{args:?}")
        };
        render_container_tail(&c)
    };
    let joins = [
        ("--attach", printed(&["--attach", "cc-p1"])),
        (
            "--ccm-tmux=<名>",
            tail_of(&["--ccm-tmux=n1", "--cwd", "/p"]),
        ),
        (
            "--tmux-base",
            tail_of(&["--tmux-base", "tb", "--cwd", "/p"]),
        ),
    ];
    let mut got = Vec::new();
    for (what, rendered) in &joins {
        let Some(at) = rendered.find("case x${TMUX:-} in") else {
            got.push(format!("{what}: 没有按在不在 tmux 里分开"));
            continue;
        };
        let join = &rendered[at..];
        for inside in [Some("/tmp/x,1,0"), None] {
            let _ = std::fs::remove_file(&log);
            let mut sh = std::process::Command::new("/bin/sh");
            sh.arg("-c")
                .arg(join)
                .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
                .env_remove("TMUX");
            if let Some(t) = inside {
                sh.env("TMUX", t);
            }
            sh.status().expect("起不来 sh");
            let said = std::fs::read_to_string(&log).unwrap_or_default();
            got.push(format!(
                "{what} {}: {}",
                if inside.is_some() { "在里" } else { "在外" },
                said.trim()
            ));
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        got,
        vec![
            "--attach 在里: -u switch-client",
            "--attach 在外: -u attach",
            "--ccm-tmux=<名> 在里: -u switch-client",
            "--ccm-tmux=<名> 在外: -u attach",
            "--tmux-base 在里: -u switch-client",
            "--tmux-base 在外: -u attach",
        ]
    );
}

/// 🔴 不给 `--cwd` 的默认是**恒等**：就是调用方自己的 cwd，一层都不跳。
///
/// 〔用户定，逐字〕「`cc` 默认就起会话就行，**跳目录是我自己的设置，不要搞进 app**。」
/// **诚实的默认 = 恒等 / 不作为 / 沿用调用者已有状态**；
/// 从一张表里替他挑一个具体值（工作区 / 仓的父目录）**不诚实**。
///
/// 几种布局（$HOME · 仓根 · 仓的子目录 …）逐一走，每一种都「证明不跳」。
#[test]
fn the_default_cwd_is_the_identity_in_every_layout() {
    let mut e = env();
    let d = tempdir();
    // 布局1：站在 $HOME —— 就是 $HOME，不跳 `$CCM_WORKSPACE`。
    e.pwd = e.home.to_string_lossy().into_owned();
    assert_eq!(cwd_of(&[], &e), e.pwd, "在 $HOME 裸敲不许再跳工作区");
    // 布局2/3：git 仓根 / 仓的子目录 —— 就是站着的那个目录，不跳**仓的父目录**。
    std::fs::create_dir_all(format!("{d}/repo/sub")).expect("造夹具");
    std::fs::write(format!("{d}/repo/.git"), "gitdir: /elsewhere").expect("造夹具");
    for p in [format!("{d}/repo"), format!("{d}/repo/sub")] {
        e.pwd = p.clone();
        assert_eq!(cwd_of(&[], &e), p, "在 git 仓里敲不许再跳到仓外");
    }
    // 布局4：非 git 目录 —— 一直是它自己（这一档本来就诚实，留着当对照）。
    e.pwd = d.clone();
    assert_eq!(cwd_of(&[], &e), d);
    // resume / attach 那一支**一个字都没动**：它本来就不走 auto，
    // 再解析一次会让 claude 按 `projects/<enc(cwd)>/<sid>.jsonl` 找不到会话（实测踩过）。
    e.pwd = format!("{d}/repo");
    assert_eq!(cwd_of(&["--resume", "s"], &e), format!("{d}/repo"));
    assert_eq!(cwd_of(&["--attach", "n"], &e), format!("{d}/repo"));
    // 显式 `--cwd` 仍然赢 —— 拿掉的是「替用户挑」，不是「用户自己挑」。
    assert_eq!(cwd_of(&["--cwd", "/x/y"], &e), "/x/y");
}

fn cwd_of(args: &[&str], e: &Env) -> String {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => resolve_cwd(&o, e).expect("家写得成字"),
        other => panic!("{other:?}"),
    }
}

/// 〔搬自 `ccm-contract-parity` B 组「CCM_ENV 被 eval / --print 里也在 / 早于会话级 env」〕
///
/// `CCM_ENV` 是**机器级** env（代理等，旧 `CC_ENV` 的搬家）：它必须排在会话级 env
/// **之前**，否则 `--account` 想覆盖它时反而被它盖回去。差分对顺序失明 ⇒ 单钉。
#[test]
fn the_machine_level_env_comes_first_and_the_session_level_one_wins() {
    let dz = tempdir();
    let t = table(&[("z", Some(dz.as_str()), true)]);
    let mut e = env();
    e.ccm_env = "export CCM_ENV_PROBE=from-ccm-env".into();
    let line = render(&plan_of(&["--cwd", "/p", "--account", "z"], &e, &t));
    assert!(
        line.starts_with("export CCM_ENV_PROBE=from-ccm-env; "),
        "{line}"
    );
    let i_env = line.find("CCM_ENV_PROBE").expect("该有机器级 env");
    let i_acct = line.find("CLAUDE_CONFIG_DIR").expect("该有账号目录");
    assert!(i_env < i_acct, "机器级 env 必须排在会话级之前：{line}");
}

/// 〔搬自 `ccm-contract-parity` A / A′ 两组「print↔exec 一致」〕
///
/// 两条路读的是**同一个 [`Plan`]**（不用真跑一趟再与 `--print` 差分）⇒ 这条判据钉的是那个结构事实：
/// 渲染函数的全部输入只有 `Plan`，没有第二个来源（删了进程内 `resolve` 那一问）。
#[test]
fn print_and_exec_cannot_drift_because_they_read_the_same_plan() {
    let p = plan_of(&["--cwd", "/p", "--model", "opus"], &env(), &no_library);
    assert_eq!(render(&p), render(&p), "渲染必须是纯函数");
    let Plan::Direct(d) = &p else {
        panic!("该是 Direct")
    };
    // 真跑那一侧读的就是这几个字段（`run::exec_direct`），逐个在这里点名。
    assert_eq!(d.cwd, "/p");
    assert_eq!(d.argv, vec!["claude", "--model", "opus"]);
}

/// 点了号的那一发是接着的会话（不带值的 `--resume` · `-r`、后面紧跟旗标的、`--continue` · `-c`）⇒ 不钉、不铸会话ID
/// （Claude Code 拒 `--session-id` 配接着的会话）；同一个号起新会话照钉。判法只问 `Opts.resuming`（`ccm_line::argv::resuming`）。
#[test]
fn a_named_account_never_pins_a_session_it_resumes() {
    let dir = tempdir();
    let lib = table(&[("z", Some(dir.as_str()), false)]);
    let direct = |left: &[&str]| {
        let mut a: Vec<String> = left.iter().map(|s| s.to_string()).collect();
        a.extend(["--".to_string(), "--account".to_string(), "z".to_string()]);
        let o = match crate::ccm_line::argv::test_support::parse(&a).expect("该解析得动") {
            Parsed::Opts(o) => o,
            other => panic!("{other:?}"),
        };
        match build(&o, &env(), &lib, None).expect("该算得出计划") {
            Plan::Direct(d) => d,
            other => panic!("该是直路：{other:?}"),
        }
    };
    assert_eq!(direct(&["-p"]).pinned_on(), Some("z"), "起新会话该钉");
    for left in [
        &["--resume"][..],
        &["-r"][..],
        &["--resume", "--model", "opus"][..],
        &["--continue"][..],
        &["-c"][..],
        &["-c", "-p", "hi"][..],
    ] {
        assert_eq!(
            direct(left).pinned_on(),
            None,
            "{left:?} 是接着的会话，不该钉"
        );
    }
}

// ── 夹具 ────────────────────────────────────────────────────────────
fn tempdir() -> String {
    test_home::scratch("plan").to_string_lossy().to_string()
}

/// 一个号在成品里的样子（夹具一律当已登录的订阅号）：号目录在盘上 ⇒ 选得了；没写号目录 ＝ 账号 0（`bare`，恒不经选号）。
pub(crate) fn product_row(name: &str, dir: Option<&str>, default: bool) -> AccountRow {
    crate::accounts::manage::library::test_support::row_with(name, |a| {
        let there = dir.is_some_and(|d| std::path::Path::new(d).is_dir());
        a.agent = Some(crate::agents::default_kind().into());
        a.config_dir = dir.map(str::to_string);
        a.is_default = default;
        a.mode = if dir.is_none() { "bare" } else { "isolated" }.to_string();
        a.exists = there || dir.is_none();
        a.selectable = there;
    })
}

/// 现成的一摞号 ⇒ 一份账号清单成品（默认号照成品的规则补，`test_support::list`）；生产侧由入口交（`AccountsScan`）。
pub(crate) fn library_of(rows: Vec<AccountRow>) -> impl Fn() -> AccountsList {
    let l = crate::accounts::manage::library::test_support::list(rows);
    move || l.clone()
}

fn table(rows: &[(&str, Option<&str>, bool)]) -> impl Fn() -> AccountsList {
    library_of(
        rows.iter()
            .map(|(n, c, d)| product_row(n, *c, *d))
            .collect(),
    )
}

/// 照盘上 `<accts>/accounts.json` 现扫一份成品（与生产同一个扫描：`accounts::manage::library::list_product_among`）。
fn product_at(accts: &str) -> impl Fn() -> AccountsList + '_ {
    move || {
        crate::accounts::manage::library::list_product_among(
            crate::agents::REGISTRY,
            std::path::Path::new(accts),
            None,
            &[],
            &|_| None,
            Some("claude-code"),
            false,
        )
    }
}

/// 夹具：临时账号库目录（`<d>/accts`）里写一份清单正文 `body`（`{dir}` 换成号目录 `<d>/accts/work`，那个目录建好），
/// `logged_in` ⇒ 号目录里放一份**造的**凭据文件（内容是假的，只 stat 它在不在）。回 `(账号库目录, 清单路径, 号目录)`。
fn library_on_disk(body: &str, logged_in: bool) -> (String, String, String) {
    let accts = format!("{}/accts", tempdir());
    let dir = format!("{accts}/work");
    std::fs::create_dir_all(&dir).expect("造夹具");
    if logged_in {
        std::fs::write(
            format!("{dir}/{}", crate::agents::claudecode::LOGIN.creds_file),
            "{\"fake\":1}",
        )
        .expect("造夹具");
    }
    let manifest = format!("{accts}/accounts.json");
    std::fs::write(&manifest, body.replace("{dir}", &dir)).expect("造夹具");
    (accts, manifest, dir)
}

/// `ccm … --account <名>` 走真 argv 解析、照盘上那份清单现扫的成品判号（与生产同一个扫描）。
fn named_on(accts: &str, manifest: &str, name: &str) -> Result<(String, String), Die> {
    let mut e = env();
    e.accts_manifest = manifest.into();
    let a: Vec<String> = ["--cwd", "/p", "--account", name]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let o = match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => o,
        other => panic!("{other:?}"),
    };
    account_for(&o, &e, &product_at(accts))
}

const ONE: &str =
    r#"{"version":1,"accounts":[{"name":"work","configDir":"{dir}","isDefault":true}]}"#;

/// 账号那一格的**判只有一处**：`launch_account::pick`，读的是账号清单成品（清单经 `accounts/manage` 那一个读口）。〔承接 `ccm-cli` KCY1 那一族的语义半〕
#[test]
fn the_account_is_judged_from_the_listing_product() {
    let (accts, m, dir) = library_on_disk(ONE, true);
    assert_eq!(
        named_on(&accts, &m, "work").expect("登录了的号该选得了"),
        (dir.clone(), "work".to_string())
    );
    // 裸 `ccm`（没给号、没继承）⇒ 跟随这台的默认号。
    let a: Vec<String> = ["--cwd", "/p"].iter().map(|s| s.to_string()).collect();
    let Parsed::Opts(o) = parse(&a).expect("解析得动") else {
        panic!("该是起会话那一形")
    };
    let mut e = env();
    e.accts_manifest = m.clone().into();
    assert_eq!(
        account_for(&o, &e, &product_at(&accts)).expect("默认号"),
        (dir.clone(), "work".to_string())
    );
    // 号目录不在 ⇒ 选不了（「清单里写着」与「盘上真有」是两件事）。
    std::fs::remove_dir_all(&dir).expect("删号目录");
    named_on(&accts, &m, "work").expect_err("号目录不在的号照起了");
    // 默认号用不了 ⇒ 不指定号（同界面「跟随」），不中止。
    assert_eq!(
        account_for(&o, &e, &product_at(&accts)).expect("跟随不中止"),
        (String::new(), String::new())
    );
}

// ════════════════════════════════════════════════════════════════════════
// 🔴〔2026-09-21 真机现打〕那份 manifest 带 UTF-8 BOM ⇒ **整张账号库被静默吃掉**
// ════════════════════════════════════════════════════════════════════════
//
// 在本机那台 Win11 虚拟机上跑 `ccm.exe --account …`：报「账号不可用」，而那份文件里明明写着那个号。根因是它带
// **UTF-8 BOM**（`EF BB BF` —— PowerShell 5.1 `-Encoding UTF8` 的默认值），用 `unwrap_or_default()` 读会把失手吞成空表。
// 判据这一侧**不需要真 Windows** —— BOM 是三个字节，造得出来。

/// 🔴 带 BOM 的清单照样读得出来，号照样选得了；不许被报成「读不懂」。
#[test]
fn a_manifest_with_a_utf8_bom_is_read_not_silently_eaten() {
    let (accts, m, dir) = library_on_disk(&format!("\u{FEFF}{ONE}"), true);
    let raw = std::fs::read(&m).expect("读夹具");
    assert_eq!(
        &raw[..3],
        &[0xEF, 0xBB, 0xBF],
        "夹具没写出 BOM —— 这条判据此刻在量别的东西"
    );
    assert_eq!(
        named_on(&accts, &m, "work").expect("带 BOM 的账号库被吃掉了"),
        (dir, "work".to_string())
    );
    let said = names(&product_at(&accts)(), m.as_ref());
    assert!(
        !said.contains(copy_core::copy_static!("bePlan.names.unreadable")),
        "一份合法的（只是带 BOM 的）账号库被报成了坏文件：{said}"
    );
}

/// 🔴 读不懂的那一份（坏 JSON · 空文件 · 未来版本）⇒ 点名的号选不了，**用户看到的那句话说「读不懂」、不谎称「没有账号库」**；
/// 阴性对照：真的没有账号库时那句话仍是「无账号库」。
///
/// 起会话不自己解析那份文件：不看 `version` 的话，写成未来版本的清单照样交出号目录，而账号页那边说它读不懂。
#[test]
fn a_manifest_we_cannot_read_says_so_and_the_named_account_is_refused() {
    let unreadable = copy_core::copy_static!("bePlan.names.unreadable");
    let none = copy_core::copy_static!("bePlan.names.none");
    for (what, body) in [
        ("坏 JSON", r#"{"accounts":[{"name":"work",]}"#.to_string()),
        ("只有空白", "   \n".to_string()),
        ("未来版本", ONE.replace(r#""version":1"#, r#""version":99"#)),
    ] {
        let (accts, m, _) = library_on_disk(&body, true);
        let Die(msg) = named_on(&accts, &m, "work").expect_err(what);
        assert!(
            msg.contains(unreadable),
            "{what}：用户看到的那句话里没有原因：{msg}"
        );
        assert!(
            !msg.contains(none),
            "{what}：坏掉的账号库被谎称成「没有账号库」：{msg}"
        );
    }
    let (accts, m, _) = library_on_disk(ONE, true);
    std::fs::remove_file(&m).expect("删清单");
    let said = names(&product_at(&accts)(), m.as_ref());
    assert!(
        said.contains(none) && !said.contains(unreadable),
        "实得 {said}"
    );
}

/// 🔴 `ccm --account <没登录的号>` ⇒ **拒**，与界面起会话同一条判（`launch_account::pick`）：号目录在、却没登录 ⇒ 选不了。
///
/// 命令行这一路不只看号目录在不在：界面那一侧说「需登录」的号，这里也不起。
#[test]
fn a_named_account_that_is_not_logged_in_is_refused_like_the_ui_refuses_it() {
    let (accts, m, dir) = library_on_disk(ONE, false);
    assert!(
        !std::path::Path::new(&dir)
            .join(crate::agents::claudecode::LOGIN.creds_file)
            .exists(),
        "夹具：号目录里不该有凭据文件"
    );
    named_on(&accts, &m, "work").expect_err("没登录的号照起了");
}

/// ★ 自检那一趟与 pane 里那一趟**是同一条命令**：同一段 `export` 前缀、同一个入口、
/// 同一串参数，只在 `--` 之前多一个 `--print`（放到 `--` 后面就成了透传给 agent 的参数，
/// 那一趟会**真起一个会话**而不是自检 —— 实测时就这么踩过一次）。
///
#[test]
fn the_self_check_is_the_payload_itself_plus_print() {
    let mut e = env();
    e.self_argv = vec!["/opt/cc-monitor-backend".into()];
    e.inherited_base_url = Some("https://relay.example/v1".into());
    for (args, has_passthru) in [
        (
            &["--ccm-tmux=n1", "--cwd", "/p", "--", "task", "--x"][..],
            true,
        ),
        (&["--ccm-tmux=n1", "--cwd", "/p"][..], false),
    ] {
        // 旗标排在最前（排到 `--` 后面就成了透传参数）。
        let mut a = vec!["--detach"];
        a.extend_from_slice(args);
        let p = plan_of(&a, &e, &no_library);
        let Plan::Container(c) = &p else {
            panic!("该是容器路：{p:?}")
        };
        // ccm 那一半在 `--` 右边、恒在末尾 ⇒ 自检那一趟就是载荷末尾多一个 `--ccm-print`（有没有透传都一样），
        //   入口前多一格「在 tmux 里」（照窗格里那一跳的环境算计划）。
        let _ = has_passthru;
        let want = format!("{} '--ccm-print'", c.payload);
        assert_eq!(
            c.self_check.replacen(SELF_CHECK_IN_PANE, "", 1),
            want,
            "自检与载荷不是同一条命令"
        );
        assert!(
            c.self_check.starts_with(&format!(
                "export ANTHROPIC_BASE_URL='https://relay.example/v1'; {}{SELF_CHECK_IN_PANE}'/opt/cc-monitor-backend' ",
                env_u(&crate::agents::self_sid_envs())
            )),
            "自检没带同一段 export 前缀 / 同一个入口：{}",
            c.self_check
        );
        let tail = render_container_tail(c);
        assert!(tail.contains(&c.self_check), "收尾里没有自检：{tail}");
        assert!(
            tail.contains("exit 4"),
            "自检不过没有 exit 4（起不来）：{tail}"
        );
    }
}

// ── Windows 本机那一格：家目录 · 路径分隔符 ──────────────

#[test]
fn the_home_is_home_then_userprofile_and_paths_under_it_are_joined_per_segment() {
    let env_of = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    };
    assert_eq!(
        home_of(env_of(&[
            ("HOME", "/home/pi"),
            ("USERPROFILE", "C:\\Users\\user")
        ])),
        std::path::PathBuf::from("/home/pi")
    );
    assert_eq!(
        home_of(env_of(&[("USERPROFILE", "C:\\Users\\user")])),
        std::path::PathBuf::from("C:\\Users\\user"),
        "Windows 默认没有 HOME"
    );
    assert_eq!(
        home_of(env_of(&[("HOME", ""), ("USERPROFILE", "C:\\Users\\user")])),
        std::path::PathBuf::from("C:\\Users\\user"),
        "空 HOME 当缺席"
    );
    assert_eq!(
        home_of(env_of(&[])),
        std::path::PathBuf::new(),
        "两个都没有 ⇒ 空"
    );

    // 本机（Linux）上逐段 join 与 `format!("{home}/{rel}")` 逐字相等 —— 这一格不许变。
    for rel in [
        ".cc-monitor/accounts/accounts.json",
        ".cc-monitor/backend.json",
    ] {
        assert_eq!(
            crate::platform::paths::under_home(Some(std::path::Path::new("/home/pi")), rel),
            Ok(std::path::PathBuf::from(format!("/home/pi/{rel}")))
        );
    }
    // 家目录说不出 ⇒ 清单路径是空的（不拿根目录兜底成 `/.cc-monitor/…`）；拒的那一句由账号清单成品带（同问 `under_home`）。
    assert_eq!(
        accts_manifest_under(""),
        std::path::PathBuf::new(),
        "空家目录落到了根上"
    );

    // 生产那一处真的走这两个函数，不再手拼 `{home}/…`。
    let me = guard_core::production_code(include_str!(
        "../../../../../../src/backend/control/sessions/launch/ccm/plan.rs"
    ));
    let from_process = me
        .split("pub(crate) fn from_process(process_argv: &[String]) -> Self {")
        .nth(1)
        .and_then(|b| b.split("\n    }\n}\n").next())
        .expect("找不到 `Env::from_process` —— 抽取器坏了");
    assert_eq!(
        from_process.matches("home_of(").count(),
        1,
        "家目录要经 `home_of` 取"
    );
    assert_eq!(
        from_process.matches("accts_manifest_under(&home)").count(),
        1,
        "账号库清单经 `accts_manifest_under`（它走 `under_home`）"
    );
    assert_eq!(
        accts_manifest_under("/home/pi"),
        std::path::PathBuf::from("/home/pi/.cc-monitor/accounts/accounts.json")
    );
    assert_eq!(
        from_process.matches("format!(\"{home}/").count(),
        0,
        "又手拼 `{{home}}/…` 了 —— Windows 上就是 `\\` 与 `/` 混拼"
    );
    assert_eq!(
        from_process.matches("std::env::var(\"HOME\")").count(),
        0,
        "又只认 `HOME` 了 —— Windows 上默认没有它"
    );
}

/// 家名里有非 UTF-8 的字节（替身家）⇒ 账号库清单的路径原样留着那几个字节（不经字符串转一道、指到另一个文件）。
#[cfg(unix)]
#[test]
fn the_manifest_path_keeps_a_non_utf8_home_as_it_is() {
    use std::os::unix::ffi::OsStrExt;
    let home = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/h\xffome"));
    let m = accts_manifest_under(home);
    assert!(
        std::path::Path::new(&m).starts_with(home),
        "非 UTF-8 的家读偏了：{m:?}"
    );
}

/// 继承来的中转地址是我们那一形（带钥匙段的 · 没带钥匙段的）⇒ 一个字都不进载荷与自检（钥匙更不进
/// `tmux send-keys` 的 argv）：它属于外层的号，pane 里那一趟按目标账号自己问。认不出的（用户自己的端点 ·
/// 形状不对的）原样转。守的要求：`INVARIANTS §48.1a`（中转钥匙不进 argv）。
#[test]
fn an_inherited_relay_address_of_ours_never_goes_into_the_pane() {
    let key = "0123456789abcdef".repeat(4);
    let container_of = |v: &str| -> Container {
        let mut e = env();
        e.inherited_base_url = Some(v.to_string());
        let Plan::Container(c) = plan_of(&["--ccm-tmux=n1", "--cwd", "/p"], &e, &no_library) else {
            panic!("该是容器路")
        };
        c
    };
    for ours in [
        format!("http://127.0.0.1:8788/{key}/t/claude-code/_"),
        "http://127.0.0.1:8788/t/claude-code/q".to_string(),
    ] {
        let c = container_of(&ours);
        let full = render(&Plan::Container(c.clone()));
        assert_eq!(
            full.matches(BASE_URL_ENV).count(),
            0,
            "外层那条中转地址进了 pane（会顶掉目标账号的路由）：{full}"
        );
        assert!(!full.contains(&key), "钥匙进了渲出来的命令：{full}");
    }
    // 认不出 ⇒ 原样（期望 == 输入经 sq 的那一形）。
    for v in [
        "https://relay.example/v1".to_string(),
        format!("http://127.0.0.1:8788/{}/t/claude-code/_", &key[..63]),
        format!(
            "http://127.0.0.1:8788/{}/t/claude-code/_",
            key.to_uppercase()
        ),
        format!("http://192.0.2.1:8788/{key}/t/claude-code/_"),
    ] {
        assert!(
            container_of(&v)
                .payload
                .starts_with(&format!("export ANTHROPIC_BASE_URL={}; ", sq(&v))),
            "认不出的地址没有原样转：{v}"
        );
    }
}

/// 指定了号的每一种起法，中转路由都是**这一趟的号**的 —— 外层环境里带着别的号（q）的中转地址时也是
/// （ccm 自己注入的那一形：`/t/` 带钥匙 · `/t/` 不带 · `/s/` API 号带钥匙）。
/// 直起（`--account b` · `--base`）：按目标账号问真决策表（`relay_with`，中转当在听），渲出的路由恰是那个号的一句、
/// 与外层没有时逐字相同；这一发不注入 ⇒ 外层那一条清掉（不让 agent 拿着 q 的路由 / key 出去）。
/// 容器起（`--account b` · `--base`）：不把外层那一条带进 pane（pane 里那一趟走直路，同一个函数）。
#[test]
fn the_relay_route_follows_the_target_account_not_the_outer_shell() {
    use crate::accounts::relay::endpoint::{relay_with, LaunchAccount};
    fn listening(agent: &str, a: &LaunchAccount, own: bool) -> Result<Option<String>, String> {
        relay_with(agent, a, own, true, 8788, &[], &|_, _| true)
    }
    fn not_injecting(agent: &str, a: &LaunchAccount, own: bool) -> Result<Option<String>, String> {
        relay_with(agent, a, own, false, 8788, &[], &|_, _| true)
    }
    let key = "0123456789abcdef".repeat(4);
    // 账号表只认目录真在的号 ⇒ 夹具目录底下真建 b / q（路由里的账号段是目录名末段）。
    let root = tempdir();
    let dir = |n: &str| -> String {
        let d = std::path::Path::new(&root).join(n);
        std::fs::create_dir_all(&d).expect("造账号目录");
        d.to_string_lossy().to_string()
    };
    let (b, q) = (dir("b"), dir("q"));
    let t = table(&[("b", Some(&b), false), ("q", Some(&q), true)]);
    let outers = [
        None,
        Some(format!("http://127.0.0.1:8788/{key}/t/claude-code/q")),
        Some("http://127.0.0.1:8788/t/claude-code/q".to_string()),
        Some(format!("http://127.0.0.1:8788/{key}/s/claude-code/q")),
    ];
    // `/t/` ⇒ 那一行照字面插这台的只许直通那一把。
    let pass = "d".repeat(64);
    let route = |seg: &str| {
        format!("export ANTHROPIC_BASE_URL=http://127.0.0.1:8788/{pass}/t/claude-code/{seg}; ")
    };
    // 直起：(起法, 参数, 期望的账号段)。
    for (what, args, seg) in [
        (
            "直起 --account b",
            &["--account", "b", "--cwd", "/p"][..],
            "b",
        ),
        ("直起 --base", &["--base", "--cwd", "/p"][..], "0"),
    ] {
        let want = route(seg);
        let mut lines = Vec::new();
        for outer in &outers {
            let mut e = env();
            e.relay = Some(listening);
            e.relay_pass_key = Some(pass.clone());
            e.inherited_base_url = outer.clone();
            let line = render(&plan_of(args, &e, &t));
            assert_eq!(
                (
                    line.matches(BASE_URL_ENV).count(),
                    line.matches(&want).count()
                ),
                (1, 1),
                "{what}，外层 {outer:?}：渲出来的中转路由不是这一趟的号的：{line}"
            );
            lines.push(line);
            e.relay = Some(not_injecting);
            let Plan::Direct(d) = plan_of(args, &e, &t) else {
                panic!("{what} 该是直路")
            };
            let quiet = render(&Plan::Direct(d.clone()));
            let unset = format!("unset {BASE_URL_ENV}; ");
            assert_eq!(
                (
                    d.clears_inherited_relay,
                    quiet.matches(BASE_URL_ENV).count(),
                    quiet.matches(&unset).count()
                ),
                if outer.is_some() {
                    (true, 1, 1)
                } else {
                    (false, 0, 0)
                },
                "{what}，外层 {outer:?}：不注入时没把外层那一条清掉（或清了不存在的）：{quiet}"
            );
        }
        assert!(
            lines.windows(2).all(|w| w[0] == w[1]),
            "{what}：外层环境里那条中转地址改变了渲出来的命令：{lines:#?}"
        );
    }
    // 容器起：外层那一条一个字都不进 pane。
    for (what, args) in [
        (
            "容器起 --account b",
            &["--ccm-tmux=n1", "--account", "b", "--cwd", "/p"][..],
        ),
        (
            "容器起 --base",
            &["--ccm-tmux=n1", "--base", "--cwd", "/p"][..],
        ),
    ] {
        for outer in &outers {
            let mut e = env();
            e.relay = Some(listening);
            e.inherited_base_url = outer.clone();
            let Plan::Container(c) = plan_of(args, &e, &t) else {
                panic!("{what} 该是容器路")
            };
            let full = render(&Plan::Container(c));
            assert_eq!(
                full.matches(BASE_URL_ENV).count(),
                0,
                "{what}，外层 {outer:?}：把外层的中转地址带进了 pane：{full}"
            );
        }
    }
}

/// 〔`INVARIANTS §47` ②〕自由文本那几格拼进 shell 之前的放行判定 —— **正反各一格**（§47「拒过头也算违反」）。
///
/// 要求：`INVARIANTS §47` ②「走唯一的 quote ＋ 这一种值的形式判定 ＋ 拒绝集」：自由文本路径的拒绝集只收控制字符
/// （NUL / CR / LF）、形式判定按各自语境（cwd / 目录要绝对路径等）、然后唯一一处 quote —— 不拒 shell 元字符。模型名不在本条（交 DUP1）。
/// 交给 agent 的参数与登记备注可以跨行（`shell_quote_core::arg_text_ok`，「位置参数原样交给 claude」）：
/// 多行初始任务那一格正着放、原样进载荷；CR / NUL 照拒。
#[test]
fn free_text_values_pass_real_names_and_refuse_what_the_quote_cannot_hold() {
    let build_of = |args: &[&str], e: &Env| {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        match parse(&a).expect("该解析得动") {
            Parsed::Opts(o) => build(&o, e, &no_library, None),
            other => panic!("{other:?}"),
        }
    };
    // 正：带 `'` `(` 空格 `&` 的真实目录名 · 透传参数里的元字符。
    for args in [
        vec!["--cwd", "/home/u/Bob's notes (2019)"],
        vec!["--cwd", "/srv/a&b", "--", "--print", "a;b|c"],
    ] {
        build_of(&args, &env()).unwrap_or_else(|e| panic!("真实好值被拒了：{args:?} ⇒ {}", e.0));
    }
    // 正：多行初始任务（`ccm … -- "第一行<换行>第二行"` 那一形）—— 透传参数放行，且原样进 pane 里键入的载荷。
    let multi = "第一行\n第二行";
    let Plan::Container(c) = build_of(&["--ccm-tmux=n", "--detach", "--", multi], &env())
        .unwrap_or_else(|e| panic!("多行初始任务被拒了：{}", e.0))
    else {
        panic!("该是容器路")
    };
    assert!(
        c.payload.contains(&sq(multi)),
        "多行任务没原样进载荷：{}",
        c.payload
    );
    // 相对 `--cwd` 按当前目录补成绝对、折掉 `.` / `..`（这是「正」那一格）。
    let e0 = env();
    for (rel, want) in [
        ("rel/dir", format!("{}/rel/dir", e0.pwd)),
        (".", e0.pwd.clone()),
        ("../x/./y", "/x/y".to_string()),
    ] {
        let a: Vec<String> = ["--cwd", rel].iter().map(|s| s.to_string()).collect();
        let Parsed::Opts(o) = parse(&a).expect("解析得动") else {
            panic!()
        };
        assert_eq!(resolve_cwd(&o, &e0).expect("家写得成字"), want, "{rel:?}");
        build_of(&["--cwd", rel], &e0)
            .unwrap_or_else(|e| panic!("相对 {rel:?} 补全后被拒：{}", e.0));
    }
    // 启动器按空格拆词、打头 `~/` 是家目录（与载荷那条路交给 shell 拆词同一个结果）。
    for (l, want) in [
        ("ccr code", vec!["ccr", "code", "-p"]),
        ("~/bin/claude --x", vec!["/home/pi/bin/claude", "--x", "-p"]),
    ] {
        let Plan::Direct(d) = build_of(&["--launcher", l, "-p"], &e0).expect("该起得来") else {
            panic!("该是直路")
        };
        assert_eq!(d.argv, want, "{l:?}");
    }
    // Windows 写法的家（替身家）⇒ 打头 `~/` 展开时分隔符跟着家的写法走，不拼成 `C:\Users\pi/bin/claude`。
    let mut ew = env();
    ew.home = r"C:\Users\pi".into();
    let Plan::Direct(d) =
        build_of(&["--launcher", "~/bin/claude --x", "-p"], &ew).expect("该起得来")
    else {
        panic!("该是直路")
    };
    assert_eq!(d.argv, vec![r"C:\Users\pi\bin\claude", "--x", "-p"]);
    // 反：`..` 段 · 换行 / CR / NUL，分别落在工作目录 · 启动器 · 透传参数 · 备注（后两格可以跨行，只拒 CR / NUL）。
    for (args, what) in [
        (vec!["--cwd", "/home/u/../etc"], "--cwd"),
        (vec!["--cwd", "/home/u/x\ny"], "--cwd"),
        (vec!["--launcher", "claude\rrm"], "--launcher"),
        (vec!["--", "ok", "bad\0"], "--"),
        (vec!["--", "ok", "a\r\nb"], "--"),
    ] {
        let e = build_of(&args, &env())
            .err()
            .unwrap_or_else(|| panic!("坏值拼进去了：{args:?}"));
        assert!(
            e.0.contains(what),
            "拒了，但没说清是哪一格（{what}）：{}",
            e.0
        );
    }
    // 继承来的那三个：只有容器路会把它们显式化进载荷 ⇒ 只在那条路上判；直路上一个用不上的怪值不挡（拒过头）。
    let mut dirty = env();
    dirty.inherited_base_url = Some("http://x\nevil".into());
    build_of(&[], &dirty).unwrap_or_else(|e| panic!("直路上用不上的继承值挡住了起会话：{}", e.0));
    let e = build_of(&["--ccm-tmux=n"], &dirty).expect_err("容器路把带换行的继承值拼进载荷了");
    assert!(e.0.contains("ANTHROPIC_BASE_URL"), "{}", e.0);
}

/// 〔`INVARIANTS §47` ②〕manifest 里来的账号配置目录是本仓自管的路径 ⇒ 拼进容器路 / 直路那条 shell 串之前走**全表**
/// （`acct_core::config_dir_ok`：形式 ＋ 控制符 · 元字符 · 欺骗字符），不是自由文本那一层 —— **正反各一格**。
/// 要求住址：`INVARIANTS §47` ②「本仓自管的值（配置目录 · 后端落点）不走这一条，走全表」；TL3 交接：
/// 「账号配置目录全表住 `observe/accounts_query`，而 `control → observe` 是禁止方向」—— 全表搬进共享 crate，这里直接用。
#[test]
fn a_config_dir_from_the_manifest_goes_through_the_full_table() {
    let d = tempdir();
    let good = format!("{d}/.claude-alt/z");
    let bad = format!("{d}/a$b");
    for p in [&good, &bad] {
        std::fs::create_dir_all(p).expect("造夹具");
    }
    let t = table(&[
        ("z", Some(good.as_str()), true),
        ("x", Some(bad.as_str()), false),
    ]);
    let build_of = |args: &[&str]| {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        match parse(&a).expect("该解析得动") {
            Parsed::Opts(o) => build(&o, &env(), &t, None),
            other => panic!("{other:?}"),
        }
    };
    let ok = build_of(&["--cwd", "/p", "--account", "z"])
        .unwrap_or_else(|e| panic!("好目录被拒了：{}", e.0));
    assert!(render(&ok).contains("CLAUDE_CONFIG_DIR"));
    let e = build_of(&["--cwd", "/p", "--account", "x"])
        .expect_err("带 `$` 的配置目录拼进去了（自由文本那一层不拒元字符，全表拒）");
    assert!(e.0.contains("a$b"), "拒了，但没说清是哪个目录：{}", e.0);
}

/// 〔`INVARIANTS §47` ③〕`--launcher` 是**命令片段**，过全仓那一张白名单
/// （`shell_quote_core::launcher_refused_char`，与 monitor 本机 · 远端载荷同一条）—— 不只是拒 NUL / CR / LF。
/// 正反各一格：真实启动器（带参数 · 路径 · 家目录下）建得出计划；白名单外的字符拒，那一句点出是哪一格、哪一个字符。
#[test]
fn a_launcher_is_one_command_fragment_from_the_shared_whitelist() {
    let build_of = |launcher: &str| {
        let a: Vec<String> = ["--cwd", "/p", "--launcher", launcher]
            .iter()
            .map(|s| s.to_string())
            .collect();
        match parse(&a).expect("该解析得动") {
            Parsed::Opts(o) => build(&o, &env(), &no_library, None),
            other => panic!("{other:?}"),
        }
    };
    for good in [
        "claude",
        "ccr code",
        "/usr/local/bin/claude",
        "~/bin/claude --x",
    ] {
        build_of(good).unwrap_or_else(|e| panic!("真实启动器被拒了：{good:?} ⇒ {}", e.0));
    }
    for (bad, c) in [
        ("claude;rm", ';'),
        ("cla'ude", '\''),
        ("$(x)", '$'),
        ("a~b", '~'),
        ("clé", 'é'),
    ] {
        let e = build_of(bad)
            .err()
            .unwrap_or_else(|| panic!("坏启动器拼进去了：{bad:?}"));
        assert!(e.0.contains("--launcher"), "没说清是哪一格：{}", e.0);
        assert!(
            e.0.contains(&format!("{c:?}")),
            "{bad:?}：没说出是哪个字符：{}",
            e.0
        );
    }
}

/// `--launcher` 照 ccm 所在这一台的平台认：Windows 上 `C:\tools\claude.cmd` 这样的绝对路径建得出计划，POSIX 上照拒（`:`）。
#[test]
fn a_launcher_naming_a_windows_path_follows_this_machines_platform() {
    let cwd = if cfg!(windows) { r"C:\p" } else { "/p" };
    let a: Vec<String> = ["--cwd", cwd, "--launcher", r"C:\tools\claude.cmd"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let r = match parse(&a).expect("该解析得动") {
        Parsed::Opts(o) => build(&o, &env(), &no_library, None),
        other => panic!("{other:?}"),
    };
    match r {
        Ok(_) => assert!(cfg!(windows), "POSIX 上带 `:` 的启动器拼进去了"),
        Err(e) => {
            assert!(!cfg!(windows), "Windows 上的绝对路径启动器被拒了：{}", e.0);
            assert!(e.0.contains("':'"), "没说出是哪个字符：{}", e.0);
        }
    }
}

// ───────── 〔「ccm 只看不吃 `--resume` 以复用 tmux 名」〕resume 先查是否已在跑 ─────────
// 守的要求：「ccm 只「看」不「吃」`--resume` / `--continue` 以复用 tmux 名」；在跑 ⇒ 接上它，不另起。

fn snapshot_rows(rows: &[(&str, &str)]) -> TakenNames {
    let rows: Vec<crate::common::session_snapshot::SessionRow> = rows
        .iter()
        .map(|(n, s)| crate::common::session_snapshot::SessionRow {
            name: (*n).to_string(),
            ccm_sid: (*s).to_string(),
        })
        .collect();
    crate::common::session_snapshot::SessionSnapshot::with_prober(move || Ok(rows.clone()))
        .taken_names()
        .expect("固定夹具问得到")
}

/// ★ 快照里有 `@ccm_sid` 对上的 tmux 会话 ⇒ 三种写法的 resume（直路 / 容器路 / `--detach`）都接上它；对不上 / 没给值 ⇒ 照旧起。
#[test]
fn fix_a_resume_of_a_session_already_running_in_tmux_rejoins_it() {
    let snap = snapshot_rows(&[("other", ""), ("work", "sid-1"), ("third", "sid-9")]);
    let t = no_library;
    let rejoin = |detach| Plan::Rejoin {
        name: "work".into(),
        sid: "sid-1".into(),
        detach,
        host: TerminalHost::Tmux,
    };
    for (args, want) in [
        (&["--resume", "sid-1"][..], Some(rejoin(false))),
        (&["-r", "sid-1", "--model", "x"][..], Some(rejoin(false))),
        (&["--resume=sid-1"][..], Some(rejoin(false))),
        // 这一族的参数按旧写法写、由 `parse` 那层换排列（`mixed_to_split`）。
        (
            &["--ccm-tmux", "--resume", "sid-1"][..],
            Some(rejoin(false)),
        ),
        (
            &["--ccm-tmux", "--detach", "--resume", "sid-1"][..],
            Some(rejoin(true)),
        ),
        (&["--resume", "sid-2"][..], None),
        (&["--resume"][..], None),
        (&["--continue"][..], None),
        (&["-p", "sid-1"][..], None),
    ] {
        let got = plan_of_with(args, &env(), &t, Some(&snap));
        match want {
            Some(w) => assert_eq!(got, w, "{args:?}"),
            None => assert!(
                !matches!(got, Plan::Rejoin { .. }),
                "{args:?} 不该接：{got:?}"
            ),
        }
    }
    // 问不到快照 ⇒ 判不了「在跑」⇒ 照旧起（与避让同一个诚实降级）。
    assert!(!matches!(
        plan_of_with(&["--resume", "sid-1"], &env(), &t, None),
        Plan::Rejoin { .. }
    ));
    // `--ccm-print` 吐的就是真跑那一行：在不在 tmux 里是配方，不是宿主状态。
    assert_eq!(
        render(&rejoin(false)),
        "case x${TMUX:-} in x) tmux -u attach -t '=work:';; *) tmux -u switch-client -t '=work:';; esac"
    );
    assert_eq!(render(&rejoin(true)), "echo 'ccm-session=work'");
}

// 在跑但不在 ccm 认得的 tmux 会话里 ⇒ 不另起，明说。

/// 一个临时账号目录：里面照测试进程自己与 `kids` 各写一份持着 `sid` 的 pidfile（记它们真的启动时刻 ⇒ 活会话表认它们在写）。
#[cfg(target_os = "linux")]
fn config_dir_with_writers(sid: &str, kids: &[u32]) -> String {
    let d = tempdir();
    let sessions = crate::agents::IntoHomes::into_homes(std::path::Path::new(&d))[0]
        .pidfile_dir()
        .expect("那一家有 pidfile 目录");
    std::fs::create_dir_all(&sessions).expect("建 pidfile 目录");
    for pid in std::iter::once(std::process::id()).chain(kids.iter().copied()) {
        let ticks = crate::platform::proc::proc_starttime(pid).expect("读得到启动时刻");
        std::fs::write(
            sessions.join(format!("{pid}.json")),
            format!(r#"{{"sessionId":"{sid}","procStart":"{ticks}"}}"#),
        )
        .expect("写 pidfile");
    }
    d
}

/// ★ 这一趟那个账号目录的活会话表说 `sid-1` 在跑（测试进程自己）、快照里没它 ⇒ 拒并说出 pid；tmux 里认得出 ⇒ 仍是接上；
/// 问的是这一趟那个账号的目录（`--base` ⇒ 默认家目录，那里没有它 ⇒ 照旧起）；不问（预览 · 判据）⇒ 照旧起。
#[cfg(target_os = "linux")]
#[test]
fn fix_a_resume_of_a_session_running_outside_tmux_is_refused_and_says_where() {
    let t = no_library;
    let mut e = env();
    e.asks_live = true;
    e.inherited_config_dir = Some(config_dir_with_writers("sid-1", &[]));
    let me = std::process::id().to_string();
    let a: Vec<String> = ["--resume", "sid-1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Parsed::Opts(o) = parse(&a).expect("解析") else {
        panic!()
    };
    let Die(said) =
        build(&o, &e, &t, Some(&snapshot_rows(&[("other", "")]))).expect_err("在跑还另起了");
    assert!(said.contains(&me) && said.contains("sid-1"), "{said}");
    // 快照里认得出 ⇒ 接上（tmux 那一格在前）。
    assert!(matches!(
        build(&o, &e, &t, Some(&snapshot_rows(&[("work", "sid-1")]))),
        Ok(Plan::Rejoin { .. })
    ));
    // 别的 sid ⇒ 照旧起。
    let b: Vec<String> = ["--resume", "sid-2"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Parsed::Opts(o2) = parse(&b).expect("解析") else {
        panic!()
    };
    assert!(build(&o2, &e, &t, None).is_ok());
    // `--base` ⇒ 问默认家目录（沙箱里，没有它）⇒ 照旧起。
    let c: Vec<String> = ["--resume", "sid-1", "--base"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Parsed::Opts(o3) = parse(&c).expect("解析") else {
        panic!()
    };
    assert!(
        build(&o3, &e, &t, None).is_ok(),
        "--base 问的不是默认家目录"
    );
    // 不问 ⇒ 照旧起。
    e.asks_live = false;
    assert!(build(&o, &e, &t, None).is_ok(), "预览也去问活会话表了");
}

/// 活会话表说 `sid-1` 有两个活进程在写 ⇒ 拒并说出两个 pid（升序）：tmux 里认得出也不接（接哪一个都不对），更不另起。
#[cfg(target_os = "linux")]
#[test]
fn a_resume_of_a_session_two_processes_are_writing_is_refused() {
    let t = no_library;
    let mut kid = crate::platform::proc::test_support::spawn_settled_sleep(|_| {});
    let mut e = env();
    e.asks_live = true;
    e.inherited_config_dir = Some(config_dir_with_writers("sid-1", &[kid.id()]));
    let mut pids = [std::process::id(), kid.id()];
    pids.sort_unstable();
    let want = format!("{}, {}", pids[0], pids[1]);
    let a: Vec<String> = ["--resume", "sid-1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Parsed::Opts(o) = parse(&a).expect("解析") else {
        panic!()
    };
    let said: Vec<String> = [&[("other", "")][..], &[("work", "sid-1")][..]]
        .into_iter()
        .map(|rows| match build(&o, &e, &t, Some(&snapshot_rows(rows))) {
            Err(Die(said)) => said,
            other => format!("两个在写还接上 / 另起了（ok={}）", other.is_ok()),
        })
        .collect();
    let _ = kid.kill();
    let _ = kid.wait();
    for said in said {
        assert!(said.contains(&want) && said.contains("sid-1"), "{said}");
    }
}

// ── 起会话只有 ccm 一处：monitor 交来的三个选项 ＋ 中转地址在最终 exec 那一处定 ──

/// 原排列直接喂解析器（新选项不走上面那个换排列的夹具）。
fn plan_split(args: &[&str], env: &Env) -> Result<Plan, crate::ccm_line::argv::Die> {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match crate::ccm_line::argv::test_support::parse(&a)? {
        Parsed::Opts(o) => build(&o, env, &no_library, None),
        other => panic!("{other:?}"),
    }
}

/// `--account-dir` 就用那个目录（不查账号库），直路与容器路都交到。
#[test]
fn the_three_options_monitor_hands_over_reach_the_agent_on_both_paths() {
    let e = env();
    let Plan::Direct(d) = plan_split(
        &[
            "--resume",
            "s1",
            "--",
            "--account-dir",
            "/h/.claude-alt/w",
            "--cwd",
            "/p",
        ],
        &e,
    )
    .unwrap() else {
        panic!("该走直路")
    };
    assert_eq!(d.config_dir, "/h/.claude-alt/w");
    let line = render(&Plan::Direct(d));
    assert!(
        line.contains("export CLAUDE_CONFIG_DIR='/h/.claude-alt/w'; "),
        "{line}"
    );
    assert!(
        line.ends_with("cd '/p' && exec claude --resume s1"),
        "{line}"
    );

    let Plan::Container(c) = plan_split(
        &[
            "--resume",
            "s1",
            "--",
            "--ccm-tmux=p-cc",
            "--account-dir",
            "/h/.claude-alt/w",
            "--cwd",
            "/p",
        ],
        &e,
    )
    .unwrap() else {
        panic!("该走容器路")
    };
    assert!(
        c.payload.contains("'--account-dir' '/h/.claude-alt/w'"),
        "容器路没把 --account-dir 交进去：{}",
        c.payload
    );
}

/// 三个选项的形状闸与互斥：坏值 / 与 `--account` · `--base` 同给 ⇒ 用法错。
#[test]
fn the_three_options_are_judged_and_account_dir_excludes_the_other_account_forms() {
    for bad in [
        vec!["--", "--account-dir", "rel/x"],
        vec!["--", "--account-dir", "/h/x", "--account", "w"],
        vec!["--", "--account-dir", "/h/x", "--base"],
    ] {
        let a: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
        assert!(
            crate::ccm_line::argv::test_support::parse(&a).is_err(),
            "{bad:?} 该被拒"
        );
    }
}

/// 中转地址只在最终 exec 那一处定：问上游选择那一只手（带上这一发的账号），注入的那一句插上那条路由要的钥匙（`/t/` ⇒ 只许直通那一把）；
/// 环境里已经有用户自己的端点 ⇒ 照样问（说上游是自己的）、带来处注入、地址记进计划；不注入 ⇒ 原样不动；有的是我们那一形 ⇒ 照样问；拒 ⇒ 用法错带那一句。
#[test]
fn the_relay_address_is_decided_at_the_final_exec_and_only_there() {
    fn inject(
        agent: &str,
        a: &crate::accounts::relay::endpoint::LaunchAccount,
        own: bool,
    ) -> Result<Option<String>, String> {
        assert_eq!(agent, "claude-code", "问的不是这一家的适配器 id");
        assert_eq!(
            a,
            &crate::accounts::relay::endpoint::LaunchAccount::Named {
                config_dir: "/h/.claude-alt/w".into()
            },
            "带过去的不是这一发的账号"
        );
        assert!(!own, "环境里没有用户的地址却说上游是自己的");
        Ok(Some("http://127.0.0.1:8788/t/claude-code/w".into()))
    }
    fn own_upstream(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        own: bool,
    ) -> Result<Option<String>, String> {
        assert!(own, "环境里有用户的地址，问的时候没说上游是自己的");
        Ok(Some("http://127.0.0.1:8788/t/claude-code/w".into()))
    }
    fn never(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        panic!("容器路去问了")
    }
    fn refuse(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Err("中转没在听".into())
    }
    fn down(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }
    let args = ["--resume", "s1", "--", "--account-dir", "/h/.claude-alt/w"];
    let mut e = env();
    e.relay = Some(inject);
    let pass = "e".repeat(64);
    e.relay_pass_key = Some(pass.clone());
    let Plan::Direct(d) = plan_split(&args, &e).unwrap() else {
        panic!()
    };
    assert_eq!(
        d.relay.as_deref(),
        Some("http://127.0.0.1:8788/t/claude-code/w")
    );
    assert!(
        render(&Plan::Direct(d)).contains(&format!(
            "export ANTHROPIC_BASE_URL=http://127.0.0.1:8788/{pass}/t/claude-code/w; "
        )),
        "注入那一句的形状变了"
    );
    // ★ 第一条会红：环境里是用户自己的上游地址 ⇒ 照样问中转（说上游是自己的）、照样注入、带来处；那个地址进计划里那一格。
    e.relay = Some(own_upstream);
    e.inherited_base_url = Some("https://my.gateway/v1".into());
    e.origin_token = Some("0123abcd".into());
    let Plan::Direct(d) = plan_split(&args, &e).unwrap() else {
        panic!()
    };
    assert_eq!(
        d.relay.as_deref(),
        Some("http://127.0.0.1:8788/t/claude-code/w/~0123abcd"),
        "设了上游地址的会话没经中转口"
    );
    assert_eq!(d.own_upstream.as_deref(), Some("https://my.gateway/v1"));
    assert!(!d.clears_inherited_relay);
    // 中转不在 / 不注入 ⇒ 用户的地址原样留着（不清、不记）。
    e.relay = Some(down);
    let Plan::Direct(d) = plan_split(&args, &e).unwrap() else {
        panic!()
    };
    assert_eq!(
        (d.relay.as_deref(), d.own_upstream.as_deref()),
        (None, None)
    );
    assert!(!d.clears_inherited_relay, "用户自己的地址被清掉了");
    // 拼不上来处（中转按来处找描述）⇒ 不注入，用户的地址原样留着。
    e.relay = Some(own_upstream);
    e.origin_token = None;
    let Plan::Direct(d) = plan_split(&args, &e).unwrap() else {
        panic!()
    };
    assert_eq!(
        (d.relay.as_deref(), d.own_upstream.as_deref()),
        (None, None)
    );
    assert!(!d.clears_inherited_relay);
    // 外层留下的我们那一形（别的号的）⇒ 不认，按这一发的账号重问。
    e.relay = Some(inject);
    e.inherited_base_url = Some(format!(
        "http://127.0.0.1:8788/{}/t/claude-code/q",
        "a".repeat(64)
    ));
    let Plan::Direct(d) = plan_split(&args, &e).unwrap() else {
        panic!()
    };
    assert_eq!(
        d.own_upstream, None,
        "外层留下的我们那一形被当成了用户的端点"
    );
    assert_eq!(
        d.relay.as_deref(),
        Some("http://127.0.0.1:8788/t/claude-code/w"),
        "外层留下的中转地址顶掉了这一发的"
    );
    e.inherited_base_url = None;
    e.relay = Some(refuse);
    assert_eq!(plan_split(&args, &e).unwrap_err().0, "中转没在听");
    // 容器路不问（pane 里那一趟走直路时自己问）。
    e.relay = Some(never);
    assert!(matches!(
        plan_split(&["--resume", "s1", "--", "--ccm-tmux=p-cc"], &e).unwrap(),
        Plan::Container(_)
    ));
}

/// 就地 resume 键进去的正是那个 agent 已退、只剩 shell 的 tmux 会话：标记（`@ccm_sid`）还在，进程已经没了 ⇒
/// 不是「在跑」，照常起；进程真在 ⇒ 接上它（不另起第二份）；问不了进程 ⇒ 照旧按标记接上。
#[cfg(target_os = "linux")]
#[test]
fn a_stale_session_mark_alone_does_not_make_a_resume_rejoin() {
    let tagged = crate::common::session_snapshot::SessionSnapshot::with_prober(|| {
        Ok(vec![crate::common::session_snapshot::SessionRow {
            name: "p-cc".into(),
            ccm_sid: "s1".into(),
        }])
    })
    .taken_names()
    .unwrap();
    let a: Vec<String> = ["--resume", "s1", "--"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Parsed::Opts(o) = crate::ccm_line::argv::test_support::parse(&a).unwrap() else {
        panic!()
    };
    let mut e = env();
    e.asks_live = true;
    // 账号目录里没有持着它的进程 ⇒ 标记是旧的 ⇒ 照常起。
    e.inherited_config_dir = Some(tempdir());
    assert!(matches!(
        build(&o, &e, &no_library, Some(&tagged)).unwrap(),
        Plan::Direct(_)
    ));
    e.inherited_config_dir = Some(config_dir_with_writers("s1", &[]));
    assert!(matches!(
        build(&o, &e, &no_library, Some(&tagged)).unwrap(),
        Plan::Rejoin { .. }
    ));
    e.asks_live = false;
    assert!(matches!(
        build(&o, &e, &no_library, Some(&tagged)).unwrap(),
        Plan::Rejoin { .. }
    ));
}

/// `--cwd-if <在哪> <进哪>`：按写的顺序比、**正好**在那个目录才算（子目录不算，否则「在 ~ 敲」吃掉一切）、
/// 两边先展开 `~` 解开链接再比；都没对上 ⇒ `--cwd` ⇒ 当前目录。「在哪」写成相对路径 ⇒ 解析期就拒。
#[cfg(unix)]
#[test]
fn cwd_if_goes_where_the_first_exact_match_says() {
    let d = tempdir();
    std::fs::create_dir_all(format!("{d}/home/docs/sub")).expect("造夹具");
    std::os::unix::fs::symlink(format!("{d}/home/docs"), format!("{d}/link")).expect("造链接");
    let mut e = env();
    e.home = format!("{d}/home").into();
    let at = |right: &[&str], pwd: &str| -> String {
        let mut e = e.clone();
        e.pwd = pwd.to_string();
        let mut a = vec!["--".to_string()];
        a.extend(right.iter().map(|s| s.to_string()));
        match crate::ccm_line::argv::test_support::parse(&a)
            .unwrap_or_else(|x| panic!("{right:?}：{}", x.0))
        {
            Parsed::Opts(o) => resolve_cwd(&o, &e).expect("家写得成字"),
            other => panic!("{other:?}"),
        }
    };
    let home = format!("{d}/home");
    let docs = format!("{d}/home/docs");
    assert_eq!(at(&["--cwd-if", "~", "~/docs"], &home), docs);
    // 子目录不算对上。
    assert_eq!(
        at(&["--cwd-if", "~/docs", "/x"], &format!("{docs}/sub")),
        format!("{docs}/sub")
    );
    // 站在指向那个目录的链接里也算（解开链接再比）。
    assert_eq!(
        at(&["--cwd-if", "~/docs", "/x"], &format!("{d}/link")),
        "/x"
    );
    // 按写的顺序，第一条对上的算。
    assert_eq!(
        at(&["--cwd-if", "~", "/a", "--cwd-if", "~", "/b"], &home),
        "/a"
    );
    // 都没对上 ⇒ `--cwd` ⇒ 当前目录。
    assert_eq!(
        at(&["--cwd-if", "/nowhere", "/x", "--cwd", "/y"], &home),
        "/y"
    );
    assert_eq!(at(&["--cwd-if", "/nowhere", "/x"], &home), home);
    // 「进哪」相对 ⇒ 按当前目录补成绝对（与 `--cwd` 同一条）。
    assert_eq!(at(&["--cwd-if", "~", "docs"], &home), docs);
    let bad = ["--", "--cwd-if", "rel", "/x"].map(String::from);
    assert!(
        crate::ccm_line::argv::test_support::parse(&bad).is_err_and(|x| x.0.contains("--cwd-if")),
        "相对的「在哪」该在解析期就拒"
    );
    let half = ["--", "--cwd-if", "~"].map(String::from);
    assert!(
        crate::ccm_line::argv::test_support::parse(&half).is_err(),
        "只给了一个目录"
    );
}

/// `--cwd` 与 `--cwd-if` 同一种写法：打头的 `~` 是家目录（「其余情况 → 进 […]」那一格与分情况那两格收一样的值）；
/// 相对路径照旧按当前目录补成绝对。
#[test]
fn cwd_expands_a_leading_tilde_like_cwd_if() {
    let mut e = env();
    e.home = "/home/pi".into();
    e.pwd = "/p".into();
    let at = |right: &[&str]| -> String {
        let mut a = vec!["--".to_string()];
        a.extend(right.iter().map(|s| s.to_string()));
        match crate::ccm_line::argv::test_support::parse(&a)
            .unwrap_or_else(|x| panic!("{right:?}：{}", x.0))
        {
            Parsed::Opts(o) => resolve_cwd(&o, &e).expect("家写得成字"),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(at(&["--cwd", "~/w"]), "/home/pi/w");
    assert_eq!(at(&["--cwd", "~"]), "/home/pi");
    assert_eq!(at(&["--cwd", "rel"]), "/p/rel");
    assert_eq!(at(&["--cwd", "/abs"]), "/abs");
}

/// Codex 那一趟：交给它的那一串最前面垫 `--no-daemon`（新起与 resume 都垫，透传里写了的不重复），
/// resume 是它自己的子命令形；它没有账号这一维 ⇒ 不选号、不落默认号，`--base` 什么都不做。
#[test]
fn codex_runs_without_the_shared_daemon_and_without_an_account() {
    let d = tempdir();
    let t = table(&[("z", Some(d.as_str()), true)]);
    let e = Env {
        account_env: String::new(),
        ..env()
    };
    let line = |a: &[&str]| render(&plan_of(a, &e, &t));
    // 清的是它自己的嵌套标记 ∪ 各家的会话号变量（同起子进程原语，`nested_of`）。
    let sid = crate::platform::shell::posix::unset(&cleared_of("codex"));
    assert_eq!(
        line(&["resume", "s1", "--ccm-agent", "codex", "--cwd", "/p"]),
        format!("{sid}cd '/p' && exec codex --no-daemon resume s1")
    );
    assert_eq!(
        line(&["--cwd", "/p", "--ccm-agent", "codex", "--base"]),
        format!("{sid}cd '/p' && exec codex --no-daemon")
    );
    assert_eq!(
        line(&["--no-daemon", "--cwd", "/p", "--ccm-agent", "codex"]),
        format!("{sid}cd '/p' && exec codex --no-daemon")
    );
}

/// Codex 的钩子档经可重复的 `-c` 挂：垫在 `--no-daemon` 后、透传前；用户自己带 `-c model=…` 也照垫（不当设置文件读）；
/// 装的那一版低于版本门 · 认不出 ⇒ 不垫、标「版本」。
#[test]
fn codex_hooks_ride_a_repeatable_config_flag_behind_a_version_gate() {
    use crate::agents::asks::HookOff;
    let mut e = Env {
        account_env: String::new(),
        answer_hook_entry: Some("/h/ccm".into()),
        hook_version: Some(|_| Some([0, 167, 0])),
        ..env()
    };
    let args = ["--ccm-agent", "codex", "-c", "model=\"o3\""];
    let Plan::Direct(d) = plan_of(&args, &e, &no_library) else {
        panic!("该是 Direct")
    };
    let mut want = vec!["codex".to_string(), "--no-daemon".to_string()];
    want.extend(crate::agents::codex::asks::launch_args("/h/ccm"));
    want.extend(["-c".to_string(), "model=\"o3\"".to_string()]);
    assert_eq!(d.argv, want);
    assert_eq!(d.answer_hook_off, None);

    for probe in [
        Some((|_| Some([0, 166, 9])) as fn(&crate::agents::HookGate) -> Option<[u64; 3]>),
        Some(|_| None),
        None,
    ] {
        e.hook_version = probe;
        let Plan::Direct(d) = plan_of(&args, &e, &no_library) else {
            panic!("该是 Direct")
        };
        assert_eq!(d.argv, vec!["codex", "--no-daemon", "-c", "model=\"o3\""]);
        assert_eq!(d.answer_hook_off, Some(HookOff::Version));
    }
}

/// Windows 本机的终端是 PowerShell ⇒ `--ccm-print` / 别名预览那一行照 PowerShell 写（同一条计划、逐项对应 POSIX 那一行）：
/// 清环境 `Remove-Item Env:…` · 设环境 `$env:X = '…'` · 中转地址现读钥匙文件 · `Set-Location` · `& 'claude' …`。
#[test]
fn on_windows_the_printed_line_speaks_powershell() {
    use crate::platform::shell::dialect::Shell;
    let ps = |args: &[&str]| render_for(&plan_of(args, &env(), &no_library), Shell::PowerShell);
    let nested = format!(
        "Remove-Item {} -ErrorAction Ignore",
        claude_cleared()
            .iter()
            .map(|k| format!("Env:{k}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert_eq!(
        ps(&["--cwd", "/w/z's work", "--", "-p", "hi there"]),
        format!("{nested}; Set-Location -LiteralPath '/w/z''s work'; & 'claude' '-p' 'hi there'")
    );
    assert_eq!(
        ps(&["--cwd", "/p", "--base"]),
        format!("Remove-Item Env:CLAUDE_CONFIG_DIR -ErrorAction Ignore; {nested}; Set-Location -LiteralPath '/p'; & 'claude'")
    );
    // 同一条计划在 POSIX 那一侧照旧（真跑经 `sh -c` 的那一趟读的是它）。
    let p = plan_of(&["--cwd", "/p"], &env(), &no_library);
    assert_eq!(render_for(&p, Shell::Posix), render(&p));
    // `/s/` 中转地址：照字面插那一条路由的路由钥匙（根钥匙不进打印出来的命令）。
    let mut d = match p {
        Plan::Direct(d) => d,
        other => panic!("{other:?}"),
    };
    let url = relay_route_core::base_url(
        relay_route_core::PORT,
        relay_route_core::RouteMode::Substitute,
        "claude-code",
        "claude",
    )
    .unwrap();
    let (head, tail) = crate::accounts::relay::endpoint::base_url_halves(&url).unwrap();
    d.relay = Some(url.clone());
    let route = "e".repeat(64);
    d.relay_key = Some(route.clone());
    let line = render_for(&Plan::Direct(d.clone()), Shell::PowerShell);
    let url_word = crate::platform::shell::dialect::ps_literal(&format!("{head}{route}{tail}"));
    assert!(
        line.contains(&format!("$env:ANTHROPIC_BASE_URL = {url_word}; ")),
        "{line}"
    );
    assert!(
        !line.contains("unset ") && !line.contains("export ") && !line.contains("exec "),
        "{line}"
    );
}

/// ★ 地址放哪只看那一家的注入格：认地址环境变量的那一家 ⇒ 插钥匙的地址进**它那个**变量；
/// 地址只能拼进参数的那一家 ⇒ 地址垫在透传之前（计划里的 argv 不带钥匙，exec 那一刻才插）。插哪一把只看路由：
/// 同一条 `/t/` 地址两家都照字面插只许直通那一把。合成注册表里两家只差注入格。
#[test]
fn the_relay_is_injected_the_way_that_family_declares() {
    use crate::agents::{Adapter, DefaultUpstream, Inject};
    fn words(url: &str) -> Vec<String> {
        vec!["--relay-at".into(), url.into()]
    }
    fn home() -> Option<std::path::PathBuf> {
        None
    }
    fn inject(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(Some("http://127.0.0.1:8788/t/x/w".into()))
    }
    // 模型名映射那一只手：照那一号交（环境 · 参数各一条）；只在注入了中转地址时进计划。
    fn models(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
    ) -> crate::accounts::relay::endpoint::ModelLaunch {
        crate::accounts::relay::endpoint::ModelLaunch {
            env: vec![("FAKE_MODEL_VAR".into(), "m1".into())],
            args: vec!["--model-at".into(), "m1".into()],
        }
    }
    let row = |kind: &'static str, how: Inject| Adapter {
        kind,
        display_name: None,
        home,
        account_env: None,
        assets: None,
        history: None,
        upstream: Some(DefaultUpstream {
            inject: how,
            ..crate::agents::claudecode::UPSTREAM
        }),
        mcp: None,
        footprint: None,
        accounts: None,
        records: None,
        processes: None,
        launch: Some(crate::agents::fake::LAUNCH),
        compact_request: None,
        clear_request: None,
        shell_prefix: None,
        local: None,
        live: crate::agents::LiveBy::Unknown,
        asks: None,
        attach: None,
    };
    let reg = [
        row("via-env", Inject::Env("FAKE_URL_VAR")),
        row("via-args", Inject::Args(words)),
    ];
    let mut e = env();
    e.relay = Some(inject);
    e.models = Some(models);
    // 只许直通那一把（这台根钥匙派生的那一个）由 `Env` 交来；参数里那个词照字面插上它。
    let pass = "b".repeat(64);
    e.relay_pass_key = Some(pass.clone());
    let plan_for = |kind: &str| {
        let a: Vec<String> = ["--resume", "s1"].iter().map(|s| s.to_string()).collect();
        let Parsed::Opts(mut o) = parse(&a).expect("解析得动") else {
            panic!()
        };
        o.agent = kind.to_string();
        let Plan::Direct(d) = build_among(&reg, &o, &e, &no_library, None).unwrap() else {
            panic!("{kind} 该是直路")
        };
        d
    };
    let full_key = "$(cat ~/.cc-monitor/relay-key)";
    let pass_word = format!("http://127.0.0.1:8788/{pass}/t/x/w");

    let d = plan_for("via-env");
    assert_eq!(d.relay_via, RelayVia::Env("FAKE_URL_VAR".into()));
    assert_eq!(
        d.argv,
        vec!["fakeagent", "--model-at", "m1", "--resume", "s1"],
        "认环境变量那一家的 argv 里多了东西"
    );
    // 随地址一起设的那几条（适配层 `relay_env`）：进计划、打印那一行照实印（真跑那一趟按同一份设）。
    let rides: Vec<(String, String)> = crate::agents::claudecode::UPSTREAM
        .relay_env
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert!(!rides.is_empty());
    assert_eq!(
        d.relay_env,
        rides
            .iter()
            .cloned()
            .chain([("FAKE_MODEL_VAR".to_string(), "m1".to_string())])
            .collect::<Vec<_>>()
    );
    let line = render(&Plan::Direct(d));
    assert!(
        line.contains(&format!("export FAKE_URL_VAR={pass_word}; ")),
        "{line}"
    );
    for (k, _) in &rides {
        assert!(
            line.contains(&format!("export {k}=")),
            "{k} 没印出来：{line}"
        );
    }
    assert!(
        !line.contains(full_key),
        "`/t/` 那一行读了全权那一把：{line}"
    );

    let d = plan_for("via-args");
    assert_eq!(d.relay_via, RelayVia::Args);
    assert_eq!(
        d.argv,
        vec![
            "fakeagent",
            "--relay-at",
            "http://127.0.0.1:8788/t/x/w",
            "--model-at",
            "m1",
            "--resume",
            "s1"
        ],
        "地址没垫在透传之前"
    );
    let line = render(&Plan::Direct(d));
    assert!(line.contains(&format!("--relay-at {pass_word}")), "{line}");
    assert!(!line.contains(full_key), "全权那一把进了参数：{line}");
    assert!(!line.contains("FAKE_URL_VAR"), "{line}");

    // `/s/` 地址：地址进环境的那一家 shell 那一行照字面插那一条路由的路由钥匙（计划里的参数不带钥匙，真跑那一刻才插）；
    // 地址只能进参数的那一家参数与 shell 那一行都不带路由钥匙（它照号目录里自己的 key 发 `Authorization: Bearer`，门上照真 key 认）。
    // 根钥匙一处都不出现。
    fn inject_s(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(Some("http://127.0.0.1:8788/s/x/w".into()))
    }
    fn route_key(_: &std::path::Path, url: &str) -> Option<String> {
        url.contains("/s/x/w").then(|| "c".repeat(64))
    }
    let mut e = e.clone();
    e.relay = Some(inject_s);
    e.relay_route_key = Some(route_key);
    let route_word = format!("http://127.0.0.1:8788/{}/s/x/w", "c".repeat(64));
    for kind in ["via-args", "via-env"] {
        let a: Vec<String> = ["--resume", "s1"].iter().map(|s| s.to_string()).collect();
        let Parsed::Opts(mut o) = parse(&a).expect("解析得动") else {
            panic!()
        };
        o.agent = kind.to_string();
        let Plan::Direct(d) = build_among(&reg, &o, &e, &no_library, None).unwrap() else {
            panic!("{kind} 该是直路")
        };
        let argv = d.argv.join(" ");
        let line = render(&Plan::Direct(d));
        assert!(
            !argv.contains(&"c".repeat(64)),
            "{kind}：计划里的参数带了钥匙：{argv}"
        );
        if kind == "via-env" {
            assert!(line.contains(&route_word), "{kind}：没插路由钥匙：{line}");
        } else {
            assert!(
                line.contains("--relay-at http://127.0.0.1:8788/s/x/w")
                    && !line.contains(&"c".repeat(64)),
                "{kind}：参数那一家的 `/s/` 地址插了路由钥匙：{line}"
            );
        }
        assert!(!line.contains(full_key), "{kind}：根钥匙进了那一行：{line}");
    }
}

/// ★ 真跑那一刻（`direct_launch`）：地址只能进参数的那一家走 `/s/` 时参数里的地址不插路由钥匙；
/// 地址进环境的那一家照插那一条路由的路由钥匙。钥匙文件是夹具家里那一把。
#[test]
fn at_exec_only_the_env_family_gets_the_route_key_on_a_substitute_address() {
    let home = test_home::scratch("ccm-exec-s");
    let key_file = home.join(relay_route_core::KEY_FILE_REL);
    std::fs::create_dir_all(key_file.parent().expect("钥匙路径有父目录")).expect("夹具");
    std::fs::write(&key_file, "7e57".repeat(16)).expect("夹具钥匙");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600))
            .expect("改权限");
    }
    let h = home.display().to_string();
    let get = move |k: &str| matches!(k, "HOME" | "USERPROFILE").then(|| h.clone());
    let url = "http://127.0.0.1:8788/s/x/w".to_string();
    let route_key =
        crate::accounts::relay::endpoint::route_key_for_shell(&home, &url).expect("夹具家里有钥匙");
    let Plan::Direct(mut d) = plan_of(&["--cwd", "/p"], &env(), &no_library) else {
        panic!("该是直路")
    };
    d.argv = vec!["fakeagent".into(), "--relay-at".into(), url.clone()];
    d.relay = Some(url.clone());
    d.relay_via = RelayVia::Args;
    let (argv, ops) =
        crate::control::sessions::launch::ccm::direct_launch(&d, &get).expect("钥匙读得到");
    assert_eq!(
        argv,
        vec!["fakeagent", "--relay-at", url.as_str()],
        "参数那一家的 `/s/` 地址被插了钥匙"
    );
    assert!(
        ops.iter()
            .all(|(_, v)| !v.as_deref().is_some_and(|v| v.contains(&route_key))),
        "路由钥匙进了环境：{ops:?}"
    );
    d.argv = vec!["fakeagent".into()];
    d.relay_via = RelayVia::Env("FAKE_URL_VAR".into());
    let (_, ops) =
        crate::control::sessions::launch::ccm::direct_launch(&d, &get).expect("钥匙读得到");
    let set = ops
        .iter()
        .find(|(k, _)| k == "FAKE_URL_VAR")
        .and_then(|(_, v)| v.clone())
        .expect("地址进了那个变量");
    assert_eq!(set, format!("http://127.0.0.1:8788/{route_key}/s/x/w"));
}

/// 〔会话血缘〕直路：ccm 起会话那一发的中转地址尾上带来处（这一趟现铸的那个号）；被一个会话的 shell 调用时还带那个会话的编号当父。
/// 没铸来处（预览）⇒ 地址原样。
#[test]
fn the_relay_address_carries_where_the_session_came_from() {
    fn inject(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(Some("http://127.0.0.1:8788/t/claude-code/w".into()))
    }
    let args = ["--", "--account-dir", "/h/.claude-alt/w"];
    let var = crate::agents::self_sid_envs()[0];
    let mut e = env();
    e.relay = Some(inject);
    let relay_of = |e: &Env| {
        let Plan::Direct(d) = plan_split(&args, e).unwrap() else {
            panic!("该是直路")
        };
        d.relay
    };
    assert_eq!(
        relay_of(&e).as_deref(),
        Some("http://127.0.0.1:8788/t/claude-code/w"),
        "没铸来处却改了地址"
    );
    e.origin_token = Some("0a1b2c3d4e5f6071".into());
    assert_eq!(
        relay_of(&e).as_deref(),
        Some("http://127.0.0.1:8788/t/claude-code/w/~0a1b2c3d4e5f6071")
    );
    e.inherited_parent = Some((
        var.to_string(),
        "3f2a9c1e-7d44-4c3b-9a55-0e6b2f1d8c77".into(),
    ));
    assert_eq!(
        relay_of(&e).as_deref(),
        Some("http://127.0.0.1:8788/t/claude-code/w/~0a1b2c3d4e5f6071~3f2a9c1e-7d44-4c3b-9a55-0e6b2f1d8c77")
    );
    let Plan::Direct(d) = plan_split(&args, &e).unwrap() else {
        panic!()
    };
    assert!(
        render(&Plan::Direct(d))
            .contains("/t/claude-code/w/~0a1b2c3d4e5f6071~3f2a9c1e-7d44-4c3b-9a55-0e6b2f1d8c77'; "),
        "插钥匙那一句丢了来处段"
    );
}

/// 〔会话血缘〕容器路：外层认出的父恒以「只给这一条命令」的形状交给窗格里那一趟（窗格的环境来自 tmux server 的全局环境，
/// 可能是别的会话起 server 时留下的旧值）：有父 ⇒ 摘掉注册表里其余各家的会话号变量、只设父那一个（内层照注册序认父，
/// 不摘就先认出旧的那一个；父是哪一家都一样）；外层没有父 ⇒ 各家全摘，内层读不到旧值。自检那一趟同一个前缀。
#[test]
fn the_container_path_hands_its_parent_inward_and_never_a_stale_one() {
    let sids = crate::agents::self_sid_envs();
    assert!(
        sids.len() >= 2,
        "登记的会话号变量不到两个 —— 「摘其余」那半空转：{sids:?}"
    );
    let payload_of = |e: &Env| {
        let Plan::Container(c) = plan_of(&["--ccm-tmux=n1", "--cwd", "/p"], e, &no_library) else {
            panic!("该是容器路")
        };
        (c.payload, c.self_check)
    };
    let (none, none_check) = payload_of(&env());
    let all = env_u(&sids);
    let unset = format!("{all}'/usr/local/bin/ccm'");
    assert!(none.starts_with(&unset), "没有父却没摘掉：{none}");
    assert!(
        none_check.starts_with(&format!("{all}{SELF_CHECK_IN_PANE}'/usr/local/bin/ccm'")),
        "自检那一趟没摘：{none_check}"
    );
    for var in [sids[0], sids[1]] {
        let others: Vec<&str> = sids.iter().copied().filter(|k| *k != var).collect();
        let rest = env_u(&others);
        let mut e = env();
        e.inherited_parent = Some((var.to_string(), "s-p".into()));
        let (with, with_check) = payload_of(&e);
        let set = format!("{rest}{var}='s-p' '/usr/local/bin/ccm'");
        assert!(
            with.starts_with(&set),
            "父 {var}：没摘其余各家或没交父：{with}"
        );
        assert!(
            with_check.starts_with(&format!(
                "{rest}{var}='s-p' {SELF_CHECK_IN_PANE}'/usr/local/bin/ccm'"
            )),
            "父 {var}：自检那一趟前缀不同：{with_check}"
        );
        assert!(
            !with.contains("export "),
            "父被 export 进窗格的 shell 了（之后在那个窗格里敲的都会被算成它的孩子）：{with}"
        );
    }
}

/// 直路要清掉的环境 ＝ 那一家的嵌套标记 ∪ 各家「我是哪个会话」的变量：没有嵌套标记的那一家（codex）照样清会话号变量，
/// 打印出来的那一行与真跑那一趟（起子进程原语也摘它们）才一样；已在嵌套标记里的不重复。
#[test]
fn the_direct_path_clears_the_session_id_variables_even_without_nested_markers() {
    let sid_vars = crate::agents::self_sid_envs();
    assert!(!sid_vars.is_empty(), "没有登记会话号变量 —— 本条空转");
    let bare = nested_of(&[]);
    for k in &sid_vars {
        assert!(
            bare.iter().any(|v| v == k),
            "没有嵌套标记的那一家漏了 {k}：{bare:?}"
        );
    }
    let with = nested_of(&["X_NESTED", sid_vars[0]]);
    assert_eq!(
        with.iter().filter(|v| *v == sid_vars[0]).count(),
        1,
        "重复了：{with:?}"
    );
    assert_eq!(with[0], "X_NESTED");
}

/// ★★ 命令行不带 `--account`（裸终端、没继承号）落的号 == 金样的默认号（`tests/__fixtures__/account-default.golden.json`，
/// 与清单成品 `meta.effectiveDefault` · 界面同读）：一个都没标 ⇒ 第一个（不回落成不指定号）；
/// 默认号是账号 0 ⇒ 不指定号；清单空 ⇒ 不指定号。
#[test]
fn a_bare_launch_lands_on_the_same_default_as_the_listing() {
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../__fixtures__/account-default.golden.json"
    ))
    .unwrap();
    let a: Vec<String> = ["--cwd", "/p"].iter().map(|s| s.to_string()).collect();
    let o = match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => o,
        other => panic!("{other:?}"),
    };
    for case in golden["cases"].as_array().unwrap() {
        let what = case["what"].as_str().unwrap();
        let root = tempdir();
        let selectable = |n: &str| {
            case["selectable"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s == n)
        };
        // 成品照金样那几格造（能不能选由夹具照成品的规则算）；期望照金样逐字写着的 `selectable`。
        let accounts: Vec<AccountRow> = case["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                let name = a["name"].as_str().unwrap().to_string();
                let dir = a["hasDir"]
                    .as_bool()
                    .unwrap()
                    .then(|| format!("{root}/{name}"));
                crate::accounts::manage::library::test_support::row_with(&name, |r| {
                    r.agent = Some(crate::agents::default_kind().into());
                    r.config_dir = dir.clone();
                    r.is_default = a["isDefault"].as_bool().unwrap();
                    r.mode = a["mode"].as_str().unwrap().to_string();
                    r.auth_ready = a["authReady"].as_bool().unwrap();
                    r.exists = a["exists"].as_bool().unwrap();
                })
            })
            .collect();
        let want = case["effectiveDefault"].as_str().and_then(|d| {
            let row = case["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|a| a["name"] == d)?;
            // 默认号选得了才用（同界面「跟随」）；用不了 ⇒ 不指定号。
            (row["hasDir"].as_bool().unwrap() && selectable(d))
                .then(|| (format!("{root}/{d}"), d.to_string()))
        });
        let got = account_for(&o, &env(), &library_of(accounts))
            .unwrap_or_else(|Die(m)| panic!("{what}：{m}"));
        assert_eq!(got, want.unwrap_or_default(), "{what}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// 量具：一段 shell 文本里每一个 `tmux` 命令词（前面不连着字母数字 / `_` / `-`，后面跟空白、再跟一个小写字母或 `-` 打头的词）
/// 的下一个词必须是 `-u`；不是的那几处原样交回。头一个数是量到了几个。
fn tmux_words_without_utf8_flag(line: &str) -> (usize, Vec<String>) {
    let b = line.as_bytes();
    let (mut seen, mut bad) = (0, Vec::new());
    let mut from = 0;
    while let Some(k) = line[from..].find("tmux") {
        let at = from + k;
        from = at + 4;
        let before_ok =
            at == 0 || !(b[at - 1].is_ascii_alphanumeric() || matches!(b[at - 1], b'_' | b'-'));
        let after_ws = b.get(at + 4).is_some_and(|c| c.is_ascii_whitespace());
        if !(before_ok && after_ws) {
            continue;
        }
        let next = line[at + 4..].split_whitespace().next().unwrap_or_default();
        // 后面不是一个命令词（旗 / 子命令）⇒ 是一句话里的「tmux」（`tmux 会话名 … 已被占用`），不算。
        if !next.starts_with(|c: char| c.is_ascii_lowercase() || c == '-') {
            continue;
        }
        seen += 1;
        if next != crate::common::tmux_utf8::UTF8_CLIENT_FLAG {
            let end = (at + 40).min(line.len());
            let end = (end..=line.len())
                .find(|&e| line.is_char_boundary(e))
                .unwrap_or(line.len());
            bad.push(line[at..end].to_string());
        }
    }
    (seen, bad)
}

/// ★ **渲给客户端的每一条 tmux 子命令都是 UTF-8 客户端（`tmux -u <子命令>`）** —— 没有 UTF-8 locale 的终端（ssh 进来的手机终端）里，
/// 非 UTF-8 客户端把 tab 与中文画成 `_`（mobsmoke 10-11 查到）。三面一起量，各带不许空转的那一格：
/// ① 渲出来的成品：`ccm` 每一形计划（`--ccm-print` 那一份与短形）；
/// ② 渲那几行的源码（`control/sessions/launch/ccm/` · `control/sessions/launch/launch_render/` ＋ `common/tmux_utf8.rs` 的生产段）：同一把尺子，不等样本渲到。
#[test]
fn every_tmux_subcommand_rendered_for_a_client_is_a_utf8_client() {
    // 量具自检：该命中的命中、不该命中的不命中。
    assert_eq!(tmux_words_without_utf8_flag("tmux attach -t x").1.len(), 1);
    assert_eq!(
        tmux_words_without_utf8_flag("a; /usr/bin/tmux send-keys x")
            .1
            .len(),
        1
    );
    assert_eq!(
        tmux_words_without_utf8_flag(
            "tmux -u attach -t x; --ccm-tmux=n ${TMUX:-} cc_tmux x 缺 tmux; tmux 会话名 %s"
        ),
        (1, vec![])
    );

    let mut bad = Vec::new();
    let mut check = |what: &str, line: &str| {
        let (seen, b) = tmux_words_without_utf8_flag(line);
        assert!(
            seen > 0,
            "「{what}」里一个 tmux 都没量到 —— 样本挑错了，本条会空转着绿：{line}"
        );
        bad.extend(b.into_iter().map(|h| format!("{what}: {h}")));
    };

    // ① ccm 每一形：接回 · resume 接上在跑的 · 建容器接进去 / 不接。
    let t = no_library;
    let container = |args: &[&str]| match plan_of(args, &env(), &t) {
        Plan::Container(c) => c,
        other => panic!("该是容器路：{args:?} ⇒ {other:?}"),
    };
    let plans = [
        ("--attach", plan_of(&["--attach", "cc-p1"], &env(), &t)),
        (
            "resume 接上在跑的",
            Plan::Rejoin {
                name: "work".into(),
                sid: "sid-1".into(),
                detach: false,
                host: TerminalHost::Tmux,
            },
        ),
        (
            "建容器接进去",
            Plan::Container(container(&["--ccm-tmux=n1", "--cwd", "/p"])),
        ),
        (
            "建容器不接",
            Plan::Container(container(&["--ccm-tmux=n1", "--cwd", "/p", "--detach"])),
        ),
    ];
    for (what, p) in &plans {
        check(&format!("ccm {what}"), &render(p));
        check(&format!("ccm {what}（短形）"), &render_short(p, "/home/pi"));
    }

    // ② 源码：渲给客户端那几行住的地方（`control/sessions/launch/ccm/` · `control/sessions/launch/launch_render/` 两个目录 ＋ 接进去那一处 `common/tmux_utf8.rs`），
    //   生产段里每一处 `tmux <子命令>` 也用同一把尺子量（手写一条不带旗的，不等有样本渲到它就红）。
    let mut files = 0;
    let mut sources: Vec<(std::path::PathBuf, String)> = Vec::new();
    for dir in [
        "control/sessions/launch/ccm",
        "control/sessions/launch/launch_render",
    ] {
        sources.extend(guard_core::scan_tree!(
            &guard_core::addr::backend_src_root().join(dir),
            &["rs"]
        ));
    }
    let join_home = guard_core::addr::backend_src_root().join("common/tmux_utf8.rs");
    sources.push((
        join_home.clone(),
        std::fs::read_to_string(&join_home).expect("读不了 tmux_utf8.rs"),
    ));
    let mut source_tmux = 0;
    for (path, text) in &sources {
        files += 1;
        let (seen, b) = tmux_words_without_utf8_flag(&guard_core::production_code(text));
        source_tmux += seen;
        bad.extend(
            b.into_iter()
                .map(|h| format!("{}: 手写了不带旗的 {h}", path.display())),
        );
    }
    assert!(
        files >= 5,
        "源码那一面只扫到 {files} 份 —— 目录挪了，本条会空转着绿"
    );
    assert!(
        source_tmux >= 5,
        "源码那一面只量到 {source_tmux} 处 tmux —— 剥法或量具坏了，本条会空转着绿"
    );
    assert!(
        bad.is_empty(),
        "渲给客户端的 tmux 子命令没带 -u：\n{}",
        bad.join("\n")
    );
}
/// 答题 hook 只挂在 ccm 起的这一个会话上：知道入口 ⇒ 启动器后面垫那一家的 `--settings <只含那一个 hook 的 JSON>`，
/// 透传在后（用户自己的 `--` 之后的词照旧落在它后面）；不知道入口（预览 / 判据）⇒ 不垫。用户自己给了那个旗标那一形见下一条。
#[test]
fn the_answer_hook_rides_only_on_the_session_ccm_starts() {
    let mut e = env();
    e.answer_hook_entry = Some("/home/pi/.cc-monitor/bin/ccm".into());
    let Plan::Direct(d) = plan_of(&["--model", "opus"], &e, &no_library) else {
        panic!("该是 Direct")
    };
    let mut want = vec!["claude".to_string()];
    want.extend(crate::agents::claudecode::asks::launch_args(
        "/home/pi/.cc-monitor/bin/ccm",
    ));
    want.extend(["--model".to_string(), "opus".to_string()]);
    assert_eq!(d.argv, want);

    let Plan::Direct(d) = plan_of(&["--model", "opus"], &env(), &no_library) else {
        panic!("该是 Direct")
    };
    assert_eq!(
        d.argv,
        vec!["claude", "--model", "opus"],
        "不知道入口 ⇒ 不垫"
    );
}

/// 换了启动器那一支要问的这台事实（判据喂的几种）。
fn sideload_ok(_: &crate::agents::PluginFace) -> Sideload {
    Sideload {
        inherited: None,
        policy_blocked: false,
        env_readable: true,
    }
}
/// 装着的那一版（[`Env::hook_version`]，两种挂法问的是同一只手）：够得着 · 低一格 · 认不出。
fn version_current(_: &crate::agents::HookGate) -> Option<[u64; 3]> {
    Some([2, 1, 296])
}
fn version_old(_: &crate::agents::HookGate) -> Option<[u64; 3]> {
    Some([2, 1, 279])
}
fn version_unknown(_: &crate::agents::HookGate) -> Option<[u64; 3]> {
    None
}
/// 换了启动器、这台事实都够得着的那一份（插件能交下去）。
fn sideload_env() -> Env {
    Env {
        answer_hook_entry: Some("/home/pi/.cc-monitor/bin/ccm".into()),
        sideload: Some(sideload_ok),
        hook_version: Some(version_current),
        ..env()
    }
}
fn sideload_mine(f: &crate::agents::PluginFace) -> Sideload {
    Sideload {
        inherited: Some("/u/mine".into()),
        ..sideload_ok(f)
    }
}
fn sideload_has_ours(f: &crate::agents::PluginFace) -> Sideload {
    Sideload {
        inherited: Some("/u/mine:/home/pi/.cc-monitor/answer-plugin".into()),
        ..sideload_ok(f)
    }
}
fn sideload_policy(f: &crate::agents::PluginFace) -> Sideload {
    Sideload {
        policy_blocked: true,
        ..sideload_ok(f)
    }
}
fn sideload_blind(f: &crate::agents::PluginFace) -> Sideload {
    Sideload {
        env_readable: false,
        ..sideload_ok(f)
    }
}

const OUR_PLUGIN: &str = "/home/pi/.cc-monitor/answer-plugin";

/// 换了启动器（`--launcher`，别名配置里那一格）⇒ 后面的词一个不垫（它们由那个启动器自己原样转交，
/// `env VAR=x <agent>` 那一形里头几个词是 env 的）；答题 hook 改经环境交下去：`CLAUDE_CODE_PLUGIN_DIRS` 指到我们那个小插件，
/// 不标挂不上。启动器写的就是这一家的默认那一个（`claude`）⇒ 照垫 `--settings`、不设那个变量。
#[test]
fn a_changed_launcher_gets_the_answer_plugin_through_the_environment() {
    let e = sideload_env();
    // `env WRAPVAR=x <agent>` 那一形：首词给 `--launcher`，其余的词在透传最前面。
    for (launcher, lead) in [
        ("/opt/bin/fake-agent", &[][..]),
        ("env", &["WRAPVAR=x", "claude"][..]),
        ("ccr code", &[][..]),
    ] {
        let mut args: Vec<&str> = lead.to_vec();
        args.extend(["do-it", "--launcher", launcher]);
        let Plan::Direct(d) = plan_of(&args, &e, &no_library) else {
            panic!("该是 Direct")
        };
        let mut want: Vec<String> = launcher.split(' ').map(str::to_string).collect();
        want.extend(lead.iter().map(|w| w.to_string()));
        want.push("do-it".into());
        assert_eq!(d.argv, want, "换了启动器 {launcher} ⇒ 后面的词原样");
        assert_eq!(d.answer_hook_off, None, "{launcher} ⇒ 不标挂不上");
        assert_eq!(
            d.plugin_dirs,
            Some((
                crate::agents::claudecode::asks::PLUGIN_ENV.to_string(),
                OUR_PLUGIN.to_string()
            )),
            "{launcher} ⇒ 环境里交我们那个插件目录"
        );
        assert!(
            render(&Plan::Direct(d)).contains(&format!(
                "export {}='{OUR_PLUGIN}';",
                crate::agents::claudecode::asks::PLUGIN_ENV
            )),
            "打印那一行也看得见"
        );
    }
    let Plan::Direct(d) = plan_of(&["do-it", "--launcher", "claude"], &e, &no_library) else {
        panic!("该是 Direct")
    };
    let mut want = vec!["claude".to_string()];
    want.extend(crate::agents::claudecode::asks::launch_args(
        "/home/pi/.cc-monitor/bin/ccm",
    ));
    want.push("do-it".into());
    assert_eq!(d.argv, want, "启动器就是这一家默认那一个 ⇒ 照垫");
    assert_eq!(d.answer_hook_off, None);
    assert_eq!(d.plugin_dirs, None, "默认启动器不走环境那一路");
}

/// 用户自己已经设了那个变量 ⇒ 我们的目录接在后面、不覆盖；已经有我们的目录 ⇒ 不重复加。
#[test]
fn a_users_own_plugin_dirs_are_appended_to_not_replaced() {
    let mut e = sideload_env();
    for (probe, want) in [
        (
            sideload_mine as fn(&crate::agents::PluginFace) -> Sideload,
            format!("/u/mine:{OUR_PLUGIN}"),
        ),
        (sideload_has_ours, format!("/u/mine:{OUR_PLUGIN}")),
    ] {
        e.sideload = Some(probe);
        let Plan::Direct(d) = plan_of(
            &["WRAPVAR=x", "claude", "--launcher", "env"],
            &e,
            &no_library,
        ) else {
            panic!("该是 Direct")
        };
        assert_eq!(d.plugin_dirs.map(|(_, v)| v), Some(want));
    }
}

/// 挂不上的几种先在拼命令那一步挡住：本机策略不许 · 版本低于 2.1.280（或认不出版本）⇒ 不设那个变量、原因各是新的那一种；
/// 这台读不出别的进程起来时的环境（判子进程、判接没接上都靠它）· 没问（预览 / 判据没喂）⇒ 照「自定义启动器」标。
#[test]
fn a_changed_launcher_that_cannot_take_the_plugin_says_why() {
    use crate::agents::asks::HookOff;
    let mut e = sideload_env();
    type Sideloader = fn(&crate::agents::PluginFace) -> Sideload;
    type Prober = fn(&crate::agents::HookGate) -> Option<[u64; 3]>;
    let cases: [(Option<Sideloader>, Option<Prober>, HookOff); 6] = [
        (
            Some(sideload_policy),
            Some(version_current),
            HookOff::Policy,
        ),
        (Some(sideload_ok), Some(version_old), HookOff::Version),
        (Some(sideload_ok), Some(version_unknown), HookOff::Version),
        (Some(sideload_ok), None, HookOff::Version),
        (
            Some(sideload_blind),
            Some(version_current),
            HookOff::Launcher,
        ),
        (None, Some(version_current), HookOff::Launcher),
    ];
    for (probe, version, why) in cases {
        e.sideload = probe;
        e.hook_version = version;
        let Plan::Direct(d) = plan_of(
            &["WRAPVAR=x", "claude", "do-it", "--launcher", "env"],
            &e,
            &no_library,
        ) else {
            panic!("该是 Direct")
        };
        assert_eq!(d.argv, ["env", "WRAPVAR=x", "claude", "do-it"]);
        assert_eq!(d.plugin_dirs, None, "{why:?} ⇒ 不设那个变量");
        assert_eq!(d.answer_hook_off, Some(why));
        let line = render(&Plan::Direct(d));
        assert!(line.contains(&format!(
            "export {}={};",
            crate::agents::asks::ANSWER_HOOK_OFF_ENV,
            why.env_value()
        )));
        assert!(!line.contains(crate::agents::claudecode::asks::PLUGIN_ENV));
    }
    // 家说不出（空家）· 家名不是 UTF-8（替身家，环境变量那一串装不下）⇒ 插件目录交不下去：
    // 不设那个变量（不塞相对路径、不塞换了字节的路径），同写不成插件那一支照「自定义启动器」标。
    #[allow(unused_mut)]
    let mut homes = vec![std::path::PathBuf::new()];
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        homes.push(std::ffi::OsStr::from_bytes(b"/h\xffome").into());
    }
    for home in homes {
        let mut e = sideload_env();
        e.sideload = Some(sideload_ok);
        e.hook_version = Some(version_current);
        e.home = home.clone();
        let Plan::Direct(d) = plan_of(
            &["WRAPVAR=x", "claude", "do-it", "--launcher", "env"],
            &e,
            &no_library,
        ) else {
            panic!("该是 Direct")
        };
        assert_eq!(d.plugin_dirs, None, "{home:?} ⇒ 不设那个变量");
        assert_eq!(d.answer_hook_off, Some(HookOff::Launcher), "{home:?}");
    }
}

/// 用户自己给了会话级设置 ⇒ 不另垫，把 ccm 那几组 hook 并进他那一份（别的原样，只往每一种末尾加一组），换成并好的 JSON 串交出去；
/// 文件按工作目录补全去读，原文件一个字不动。读不出 / 形状不认 ⇒ 原样交出去、标挂不上（进程环境里带那个变量，打印那一行也看得见）。
#[test]
fn a_users_own_settings_get_the_answer_hook_merged_in_or_say_it_could_not() {
    fn read(p: &std::path::Path) -> Option<String> {
        match p.to_str()? {
            "/p/u.json" => Some(r#"{"model":"x","hooks":{"PermissionRequest":[{"hooks":[{"type":"command","command":"/mine"}]}],"Stop":[]}}"#.into()),
            "/p/bad.json" => Some("{not json".into()),
            "/p/arr.json" => Some("[1]".into()),
            _ => None,
        }
    }
    let mut e = env();
    e.answer_hook_entry = Some("/h/ccm".into());
    e.read_text = Some(read);
    let entry_group = |v: &serde_json::Value| {
        v["hooks"]["PermissionRequest"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["hooks"][0]["command"]
            .clone()
    };
    for args in [&["--settings", "u.json"][..], &["--settings=/p/u.json"][..]] {
        let Plan::Direct(d) = plan_of(args, &e, &no_library) else {
            panic!("该是 Direct")
        };
        assert_eq!(d.answer_hook_off, None);
        let raw = d.argv.last().unwrap();
        let json = raw.strip_prefix("--settings=").unwrap_or(raw);
        let v: serde_json::Value = serde_json::from_str(json).expect("交出去的是并好的 JSON 串");
        assert_eq!(v["model"], "x", "别的原样");
        assert_eq!(
            v["hooks"]["Stop"].as_array().unwrap().len(),
            1,
            "他那一份空的 Stop 接上我们那一组"
        );
        let pr = v["hooks"]["PermissionRequest"].as_array().unwrap();
        assert_eq!(pr.len(), 2, "用户那一组还在，我们的在末尾");
        assert_eq!(pr[0]["hooks"][0]["command"], "/mine");
        assert_eq!(entry_group(&v), "/h/ccm");
        assert_eq!(
            d.argv
                .iter()
                .filter(|w| w.starts_with("--settings"))
                .count(),
            1,
            "只一个旗标"
        );
    }
    // JSON 串也认。
    let Plan::Direct(d) = plan_of(&["--settings", r#"{"a":1}"#], &e, &no_library) else {
        panic!()
    };
    let v: serde_json::Value = serde_json::from_str(d.argv.last().unwrap()).unwrap();
    assert_eq!(
        (v["a"].clone(), entry_group(&v)),
        (serde_json::json!(1), serde_json::json!("/h/ccm"))
    );
    use crate::agents::asks::{HookOff, SettingsWhy};
    for (bad, why) in [
        (&["--settings", "bad.json"][..], SettingsWhy::NotJson),
        (&["--settings", "arr.json"][..], SettingsWhy::Shape),
        (&["--settings", "gone.json"][..], SettingsWhy::Unread),
        (&["--settings"][..], SettingsWhy::Unread),
    ] {
        let Plan::Direct(d) = plan_of(bad, &e, &no_library) else {
            panic!()
        };
        assert_eq!(
            d.answer_hook_off,
            Some(HookOff::Settings(why)),
            "{bad:?} ⇒ 挂不上、带原因"
        );
        assert_eq!(
            d.argv[1..],
            bad.iter().map(|s| s.to_string()).collect::<Vec<_>>()[..],
            "原样交出去"
        );
        assert!(render(&Plan::Direct(d)).contains(crate::agents::asks::ANSWER_HOOK_OFF_ENV));
    }
}

/// 透传里同一个旗标写了几次 ⇒ 认最后一个（那一家自己也是后写的盖前写的）；「那一家自己的 `--` 之后不看」钉在 `argv_tests`。
/// 会话级设置与先定会话ID两处都照这一条（找旗标位置只有 `ccm_line::argv::flag_at` 一份）。
#[test]
fn a_repeated_passthru_flag_counts_the_last_one() {
    fn read(p: &std::path::Path) -> Option<String> {
        match p.to_str()? {
            "/p/a.json" => Some(r#"{"from":"a"}"#.into()),
            "/p/b.json" => Some(r#"{"from":"b"}"#.into()),
            _ => None,
        }
    }
    let mut e = env();
    e.answer_hook_entry = Some("/h/ccm".into());
    e.read_text = Some(read);
    let Plan::Direct(d) = plan_of(
        &["--settings", "a.json", "--settings", "b.json"],
        &e,
        &no_library,
    ) else {
        panic!("该是 Direct")
    };
    assert_eq!(d.answer_hook_off, None);
    let merged: Vec<&String> = d
        .argv
        .iter()
        .filter(|w| w.trim_start().starts_with('{'))
        .collect();
    assert_eq!(merged.len(), 1, "只并一份：{:?}", d.argv);
    assert!(
        merged[0].contains(r#""from":"b""#),
        "该并后写的那一份：{:?}",
        d.argv
    );
    assert!(
        d.argv.contains(&"a.json".to_string()),
        "前写的那一份原样留着：{:?}",
        d.argv
    );
}

/// 非得经 shell 那一趟，钥匙段按地址的路由写：`/t/` ⇒ 照字面插只许直通那一把；`/s/` ⇒ 照字面插那一条路由的路由钥匙
/// （根钥匙 · 读钥匙文件那一形都不出现）。认地址环境变量的那一家（claude）两种 shell 都是这样。
#[test]
fn the_shell_line_writes_the_key_the_route_takes() {
    fn pass_route(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(Some("http://127.0.0.1:8788/t/claude-code/w".into()))
    }
    fn full_route(
        _: &str,
        _: &crate::accounts::relay::endpoint::LaunchAccount,
        _: bool,
    ) -> Result<Option<String>, String> {
        Ok(Some("http://127.0.0.1:8788/s/claude-code/w".into()))
    }
    use crate::platform::shell::dialect::Shell;
    let pass = "c".repeat(64);
    let mut e = env();
    e.relay_pass_key = Some(pass.clone());
    let args = ["--resume", "s1", "--", "--account-dir", "/h/.claude-alt/w"];
    let line_of = |e: &Env, shell: Shell| {
        let Plan::Direct(d) = plan_split(&args, e).unwrap() else {
            panic!("该是直路")
        };
        render_for(&Plan::Direct(d), shell)
    };
    e.relay = Some(pass_route);
    for shell in [Shell::Posix, Shell::PowerShell] {
        let line = line_of(&e, shell);
        assert!(
            line.contains(&format!("http://127.0.0.1:8788/{pass}/t/claude-code/w")),
            "{shell:?} `/t/` 那一行没照字面插只许直通那一把：{line}"
        );
        assert!(
            !line.contains(relay_route_core::KEY_FILE_REL),
            "{shell:?} `/t/` 那一行还在读钥匙文件（全权那一把）：{line}"
        );
    }
    fn route_key(_: &std::path::Path, url: &str) -> Option<String> {
        url.contains("/s/claude-code/w").then(|| "d".repeat(64))
    }
    e.relay = Some(full_route);
    e.relay_route_key = Some(route_key);
    for shell in [Shell::Posix, Shell::PowerShell] {
        let line = line_of(&e, shell);
        assert!(
            line.contains(&format!(
                "http://127.0.0.1:8788/{}/s/claude-code/w",
                "d".repeat(64)
            )),
            "{shell:?} `/s/` 那一行没照字面插那一条路由的路由钥匙：{line}"
        );
        assert!(
            !line.contains(relay_route_core::KEY_FILE_REL),
            "{shell:?} `/s/` 那一行还在读钥匙文件（根钥匙）：{line}"
        );
        assert!(
            !line.contains(&pass),
            "{shell:?} `/s/` 那一行插了只许直通那一把：{line}"
        );
    }
}

/// 一份固定快照：tmux 那几个名字 ＋ 这台活着的托管终端那几个名字（挂着的 sid 空）。
fn snapshot_with_hosted(tmux: &[&str], hosted: &[&str]) -> TakenNames {
    let rows = |names: &[&str]| -> Vec<crate::common::session_snapshot::SessionRow> {
        names
            .iter()
            .map(|n| crate::common::session_snapshot::SessionRow {
                name: (*n).to_string(),
                ccm_sid: String::new(),
            })
            .collect()
    };
    snapshot_of(tmux).with_hosted(rows(hosted))
}

/// 没说进哪种容器、不在 tmux 里敲 `cc` ⇒ 直路（就地起，不落托管）。
#[test]
fn with_no_container_named_a_plain_cc_runs_in_place() {
    let p = plan_of_with(
        &["--cwd", "/x/proj"],
        &env(),
        &no_library,
        Some(&snapshot_of(&[])),
    );
    assert!(matches!(p, Plan::Direct(_)), "没说容器该是直路：{p:?}");
}

/// `--hosted`（`cch` 那一段带的）、不在 tmux 里 ⇒ 托管容器；名字照 tmux 那一形铸，
/// `--ccm-print` 那一行里就是那个名字（真跑读同一份计划）。
#[test]
fn hosted_outside_tmux_goes_into_a_managed_container_named_like_tmux_would() {
    let e = env();
    let taken = snapshot_of(&[]);
    let p = plan_of_with(
        &["--hosted", "--cwd", "/x/proj"],
        &e,
        &no_library,
        Some(&taken),
    );
    let Plan::Container(c) = &p else {
        panic!("该是托管容器：{p:?}")
    };
    assert_eq!(c.host, crate::wire::TerminalHost::Managed);
    assert_eq!(c.name, "proj-cc");
    let line = render(&p);
    assert!(
        line.contains("'--host-run' 'proj-cc' 'name=proj-cc'"),
        "`--ccm-print` 该说出同一个托管名：{line}"
    );
    assert!(
        !line.contains("tmux -u new-session"),
        "托管那一形不建 tmux 会话：{line}"
    );
}

/// 托管名避让的那份「已占用」＝ tmux 快照 ∪ 这台活着的托管终端。
#[test]
fn the_managed_name_steps_aside_of_tmux_and_managed_names_alike() {
    let e = env();
    let name = |taken: &TakenNames| match plan_of_with(
        &["--hosted", "--cwd", "/x/proj"],
        &e,
        &no_library,
        Some(taken),
    ) {
        Plan::Container(c) => c.name,
        other => panic!("该是托管容器：{other:?}"),
    };
    assert_eq!(name(&snapshot_with_hosted(&["proj-cc"], &[])), "proj-cc-2");
    assert_eq!(name(&snapshot_with_hosted(&[], &["proj-cc"])), "proj-cc-2");
    assert_eq!(
        name(&snapshot_with_hosted(&["proj-cc"], &["proj-cc-2"])),
        "proj-cc-3"
    );
}

/// tmux 那一形的自检把「在 tmux 里」这一事实交给计划，不冒充 `$TMUX`：前缀里没有 `TMUX`（tmux 客户端照它找 server，
/// 冒充的值不是 socket 路径 ⇒ 算计划取会话快照时连错台）。照那段前缀设的环境读出来是「在 tmux 里 · 是自检」，算的是直路那一份；
/// 真 `$TMUX` 只说在 tmux 里、不是自检；都没有 ⇒ 都不是。
#[test]
fn the_pane_self_check_says_in_tmux_without_posing_as_tmux() {
    assert!(
        !SELF_CHECK_IN_PANE.contains("TMUX"),
        "自检前缀冒充了 $TMUX（tmux 客户端会照它找 server）：{SELF_CHECK_IN_PANE}"
    );
    // 前缀设的就是入口读的那一格（`Env::from_process` 读 [`PANE_SELF_CHECK_ENV`]，空值当没有）。
    let (k, v) = SELF_CHECK_IN_PANE
        .trim_end()
        .split_once('=')
        .expect("自检前缀是一格 名字=值");
    assert_eq!(k, PANE_SELF_CHECK_ENV, "自检前缀设的不是入口读的那一格");
    assert!(!v.is_empty(), "自检那一格是空值（入口当没有）");
    let check = Env {
        self_check: true,
        ..env()
    };
    assert!(check.in_tmux(), "自检那一趟没算成在 tmux 里");
    let p = plan_of(&["--cwd", "/x/proj"], &check, &no_library);
    assert!(matches!(p, Plan::Direct(_)), "自检该算直路那一份：{p:?}");
    let pane = Env {
        tmux: Some("/tmp/tmux-1000/default,1,0".into()),
        ..env()
    };
    assert!(
        pane.in_tmux() && !pane.self_check,
        "真 $TMUX 只说在 tmux 里"
    );
    assert!(!env().in_tmux(), "都没有 ⇒ 不在 tmux 里");
}

/// `--hosted` ⇒ 托管容器（在 tmux 窗格里也是）；`--detach` 认托管那一形；与 `--ccm-tmux` 不同时给。
#[test]
fn hosted_asks_for_a_managed_container_and_takes_detach() {
    let in_tmux = Env {
        tmux: Some("/tmp/tmux-1000/default,1,0".into()),
        ..env()
    };
    let p = plan_of(
        &["--hosted", "--detach", "--cwd", "/x/proj"],
        &in_tmux,
        &no_library,
    );
    let Plan::Container(c) = &p else {
        panic!("该是托管容器：{p:?}")
    };
    assert_eq!(c.host, crate::wire::TerminalHost::Managed);
    assert!(c.detach);
    let a: Vec<String> = ["--hosted", "--ccm-tmux", "--cwd", "/x/proj"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(parse(&a).is_err(), "`--hosted` 与 `--ccm-tmux` 同时给该拒");
}

/// resume 的那条正在一个托管终端里跑 ⇒ 接回那个托管终端，不另起。
#[test]
fn resuming_a_session_running_in_a_managed_terminal_rejoins_it() {
    let sid = "11111111-2222-4333-8444-555555555555";
    let taken = snapshot_of(&[]).with_hosted(vec![crate::common::session_snapshot::SessionRow {
        name: "proj-cc".into(),
        ccm_sid: sid.into(),
    }]);
    let p = plan_of_with(
        &["--resume", sid, "--cwd", "/x/proj"],
        &env(),
        &no_library,
        Some(&taken),
    );
    match p {
        Plan::Rejoin { name, host, .. } => {
            assert_eq!(name, "proj-cc");
            assert_eq!(host, crate::wire::TerminalHost::Managed);
        }
        other => panic!("该接回那个托管终端：{other:?}"),
    }
}

/// 托管进程里那一跳不经 `sh`：`--host-run` 那一串第二个 `--` 之后就是里面那一跳的 argv（同 tmux 那一形键进窗格的
/// 那一串命令的词，不是一段 POSIX 载荷）；外层没有父 ⇒ 会话血缘变量在脱离起托管进程那一下摘掉（`unset`）。
#[test]
fn a_managed_container_runs_the_inner_hop_as_argv_without_a_shell() {
    let p = plan_of_with(
        &["--hosted", "--cwd", "/x/proj"],
        &env(),
        &no_library,
        Some(&snapshot_of(&[])),
    );
    let Plan::Container(c) = &p else {
        panic!("该是托管容器：{p:?}")
    };
    let ends: Vec<usize> = c
        .host_run
        .iter()
        .enumerate()
        .filter(|(_, a)| a.as_str() == flag::END)
        .map(|(i, _)| i)
        .collect();
    let child = &c.host_run[ends[1] + 1..];
    assert_eq!(
        child.first().map(String::as_str),
        Some("/usr/local/bin/ccm"),
        "里面那一跳就是自己（不经 sh）：{:?}",
        c.host_run
    );
    assert!(
        !child.iter().any(|a| a == "sh" || a == "-c"),
        "{:?}",
        c.host_run
    );
    assert!(
        child.windows(2).any(|w| w == ["--cwd", "/x/proj"]),
        "{child:?}"
    );
    assert_eq!(
        c.self_check_argv.last().map(String::as_str),
        Some(flag::CCM_PRINT),
        "自检同一串、末尾多 `--ccm-print`：{:?}",
        c.self_check_argv
    );
    assert_eq!(&c.self_check_argv[..c.self_check_argv.len() - 1], child);
    let want: Vec<String> = crate::agents::self_sid_envs()
        .into_iter()
        .map(str::to_string)
        .collect();
    assert_eq!(c.unset, want, "没有父 ⇒ 摘掉会话血缘变量");
    let parent = crate::agents::self_sid_envs()[0];
    let with_parent = Env {
        inherited_parent: Some((parent.to_string(), "p1".into())),
        ..env()
    };
    let Plan::Container(c) = plan_of_with(
        &["--hosted", "--cwd", "/x/proj"],
        &with_parent,
        &no_library,
        Some(&snapshot_of(&[])),
    ) else {
        panic!("该是托管容器")
    };
    assert!(
        !c.unset.iter().any(|k| k == parent),
        "父那一个留着：{:?}",
        c.unset
    );
}

/// Windows 的目录用反斜杠分段 ⇒ 名字取最后一段（同 `/` 那一形），不把整条路径揉成名字。
#[test]
fn a_windows_directory_names_the_terminal_after_its_last_segment() {
    assert_eq!(derive_tmux_name(r"C:\Users\pi\proj"), "proj-cc");
    assert_eq!(derive_tmux_name(r"C:\Users\pi\proj\"), "proj-cc");
    assert_eq!(derive_tmux_name(r"C:\"), "C-cc");
}

/// 托管那一形把点名的号交给托管进程（`account=<号>`，落 `facts.json`，`cch ls` 列它）；没点名 ⇒ 不写这个键。
#[test]
fn a_hosted_container_tells_the_host_which_account_was_named() {
    let db = tempdir();
    let t = table(&[("b", Some(db.as_str()), true)]);
    let host_run = |args: &[&str]| match plan_of_with(args, &env(), &t, Some(&snapshot_of(&[]))) {
        Plan::Container(c) => c.host_run,
        other => panic!("该是托管容器：{other:?}"),
    };
    let named = host_run(&["--hosted", "--account", "b", "--cwd", "/x/proj"]);
    assert!(named.iter().any(|a| a == "account=b"), "{named:?}");
    let plain = host_run(&["--hosted", "--cwd", "/x/proj"]);
    assert!(
        !plain.iter().any(|a| a.starts_with("account=")),
        "{plain:?}"
    );
}

/// 〔会话血缘 · Codex〕Codex 给自己起的子 shell 导出它的线程号（叫什么、出处住 `agents/codex/resume.rs`，名字由 `agent-profile-golden.tsv` 钉）：
/// 登记成这一家的会话号变量 ⇒ 在 Codex 会话里调 ccm 认得出父（`Env::inherited_parent` 按 `agents::self_sid_envs` 读）；
/// 它也是嵌套标记 ⇒ 起 Codex 之前清掉（整行清哪几个由 `codex_runs_without_the_shared_daemon_and_without_an_account` 钉）。
#[test]
fn a_codex_shell_names_its_session_as_parent_and_codex_starts_without_its_markers() {
    let face = crate::agents::launch_face_among(crate::agents::REGISTRY, "codex")
        .expect("注册表里有这一家的起会话事实");
    let own = face
        .self_sid_env
        .expect("Codex 导给子 shell 的会话号变量没登记：在 Codex 会话里调 ccm 认不出父");
    assert!(
        face.nested_env.contains(&own),
        "Codex 的会话号变量不在嵌套标记里：{:?}",
        face.nested_env
    );
}

/// `--say` 交给起的时候不收第一句的那一家 ⇒ 那一句说的是它的叫法（问注册表），不露 kind。
#[test]
fn the_say_refusal_says_the_familys_name() {
    let reg = [crate::agents::Adapter {
        kind: "fake-mute",
        display_name: Some(crate::agents::fake::said_of("fake-mute")),
        launch: Some(crate::agents::LaunchFace {
            first_prompt_arg: false,
            ..crate::agents::fake::LAUNCH
        }),
        ..crate::agents::fake::full_row(crate::agents::fake::home)
    }];
    let a: Vec<String> = ["--hosted", "--cwd", "/x/proj"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut o = match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => o,
        other => panic!("{other:?}"),
    };
    o.agent = "fake-mute".into();
    o.say = "hi".into();
    let Die(msg) =
        build_among(&reg, &o, &env(), &no_library, None).expect_err("不收第一句的家该拒 --say");
    assert_eq!(
        msg,
        copy_core::copy_text(
            "bePlan.build.sayNotTaken",
            &[("agent", crate::agents::fake::said_of("fake-mute"))],
        )
    );
}

/// 接着的会话（`Opts.resuming`，不论带不带值）不接第一句：`--say` 照不交，起的时候不收第一句的那一家也不因它拒。
#[test]
fn a_resumed_session_never_takes_the_first_prompt() {
    let reg = [crate::agents::Adapter {
        kind: "fake-mute",
        display_name: Some(crate::agents::fake::said_of("fake-mute")),
        launch: Some(crate::agents::LaunchFace {
            first_prompt_arg: false,
            ..crate::agents::fake::LAUNCH
        }),
        ..crate::agents::fake::full_row(crate::agents::fake::home)
    }];
    let a: Vec<String> = ["--hosted", "--cwd", "/x/proj"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut o = match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => o,
        other => panic!("{other:?}"),
    };
    o.agent = "fake-mute".into();
    o.say = "hi".into();
    // 不带值的 resume：没有值（`resumes` 缺），可是接着的会话。
    o.resuming = true;
    assert!(
        build_among(&reg, &o, &env(), &no_library, None).is_ok(),
        "接着的会话不交第一句，不该因那一家不收第一句而拒"
    );
}

/// 看家：`--account` 点名的号是别家的 ⇒ 中止，那一句说出是哪一家的号、起的是哪一家（判只在 `launch_account::pick`），
/// 两家都说叫法（问注册表），不露 kind。
#[test]
fn an_account_of_another_agent_is_refused_saying_whose_it_is() {
    let reg = crate::agents::fake::two_families();
    let dz = tempdir();
    let mut other = product_row("b", Some(dz.as_str()), false);
    other.scanned.agent = Some(cmd_wire::AgentKind::new("fake2"));
    let t = library_of(vec![other]);
    let a: Vec<String> = ["--cwd", "/p", "--account", "b"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut o = match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => o,
        other => panic!("{other:?}"),
    };
    o.agent = "fake".into();
    let Die(msg) = build_among(reg, &o, &env(), &t, None).expect_err("别家的号必须中止");
    assert_eq!(
        msg,
        copy_core::copy_text(
            "bePlan.resolveAccount.otherAgent",
            &[
                ("account", "b"),
                ("owner", crate::agents::fake::said_of("fake2")),
                ("agent", crate::agents::fake::said_of("fake")),
            ],
        )
    );
}

// ── 钩子版本门 · 用户盖掉钩子表（替身家：默认启动器那一支与插件那一路带同一个 `HookGate`）──────────────────

/// 替身家那一行：答题口带插件那一路（[`crate::agents::fake::ASK_PLUGIN`]），两种挂法共用一个门。
fn hook_registry() -> [crate::agents::Adapter; 1] {
    [crate::agents::Adapter {
        kind: crate::agents::fake::AGENT_KIND,
        asks: Some(crate::agents::AskFace {
            plugin: Some(crate::agents::fake::ASK_PLUGIN),
            ..crate::agents::fake::ASK
        }),
        ..crate::agents::fake::full_row(crate::agents::fake::home)
    }]
}

/// 替身家起一发：`args` 是透传 ＋ ccm 自己的旗标。
fn hook_plan(args: &[&str], e: &Env) -> Direct {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let Parsed::Opts(mut o) = parse(&a).expect("解析得动") else {
        panic!()
    };
    o.agent = crate::agents::fake::AGENT_KIND.to_string();
    let Plan::Direct(d) = build_among(&hook_registry(), &o, e, &no_library, None).unwrap() else {
        panic!("该是直路")
    };
    d
}

/// 只认替身家那个门（包名对得上才答）：问的是不是那一家声明的门，也一起钉住。
fn fake_at_floor(g: &crate::agents::HookGate) -> Option<[u64; 3]> {
    (g.package == crate::agents::fake::GATE.package)
        .then_some(crate::agents::fake::GATE.min_version)
}
fn fake_below(g: &crate::agents::HookGate) -> Option<[u64; 3]> {
    (g.package == crate::agents::fake::GATE.package).then_some([1, 1, 9])
}

/// 版本门只判一处：默认启动器那一支（会话级旗标）与换了启动器那一支（插件）照同一个 `HookGate`、问同一只手，判出的一样 ——
/// 门内 ⇒ 两支都挂；低于门 · 认不出 · 没问 ⇒ 两支都不挂、原因都是「版本」。
#[test]
fn both_ways_of_hooking_judge_the_version_gate_the_same() {
    use crate::agents::asks::HookOff;
    type Prober = fn(&crate::agents::HookGate) -> Option<[u64; 3]>;
    let entry = "/home/pi/.cc-monitor/bin/ccm";
    for (probe, off) in [
        (Some(fake_at_floor as Prober), None),
        (Some(fake_below as Prober), Some(HookOff::Version)),
        (Some(version_unknown as Prober), Some(HookOff::Version)),
        (None, Some(HookOff::Version)),
    ] {
        let e = Env {
            answer_hook_entry: Some(entry.into()),
            sideload: Some(sideload_ok),
            hook_version: probe,
            ..env()
        };
        let own = hook_plan(&["go"], &e);
        let other = hook_plan(&["go", "--launcher", "/opt/wrap"], &e);
        assert_eq!(own.answer_hook_off, off, "默认启动器那一支");
        assert_eq!(other.answer_hook_off, off, "插件那一支与默认那一支判的一样");
        let hooked = off.is_none();
        assert_eq!(
            own.argv
                .iter()
                .any(|w| w == crate::agents::fake::ASK.launch_flag),
            hooked,
            "默认启动器那一支：门内才垫钩子 {:?}",
            own.argv
        );
        assert_eq!(
            other.plugin_dirs.is_some(),
            hooked,
            "插件那一支：门内才交插件目录"
        );
    }
}

/// 透传里写了那一家整格盖掉钩子表的写法（替身家的 `--ask-table`）⇒ 照旧起、用户的参数一个不动、我们的不垫；
/// 这一趟当没挂钩子，原因是「被用户的设置盖掉」，打印那一行带着它；不写 ⇒ 照常挂。
#[test]
fn a_passthru_that_overrides_the_hook_table_starts_unhooked_and_says_so() {
    use crate::agents::asks::HookOff;
    let entry = "/home/pi/.cc-monitor/bin/ccm";
    let e = Env {
        answer_hook_entry: Some(entry.into()),
        hook_version: Some(fake_at_floor),
        ..env()
    };
    let t = crate::agents::fake::TABLE_FLAG;
    let joined = format!("{t}=mine.toml");
    for args in [&[t, "mine.toml"][..], &[joined.as_str()][..]] {
        let d = hook_plan(args, &e);
        let mut want = vec![crate::agents::fake::DEFAULT_COMMAND.to_string()];
        want.extend(args.iter().map(|s| s.to_string()));
        assert_eq!(d.argv, want, "用户的参数原样、我们的不垫");
        assert_eq!(d.answer_hook_off, Some(HookOff::Overridden));
        assert!(render(&Plan::Direct(d)).contains(&format!(
            "export {}={};",
            crate::agents::asks::ANSWER_HOOK_OFF_ENV,
            HookOff::Overridden.env_value()
        )));
    }
    let d = hook_plan(&["--ask-tablet", "x"], &e);
    assert_eq!(d.answer_hook_off, None, "名字只像不算");
    assert!(
        d.argv
            .iter()
            .any(|w| w == crate::agents::fake::ASK.launch_flag),
        "照常垫钩子：{:?}",
        d.argv
    );
}

/// ccm 的家照环境原样（`PathBuf`），不经字符串转一道：家目录名里有非 UTF-8 的字节 ⇒ 字节原样留着（转一道会换成替换字符、读到另一个目录）。
/// Windows 那一形见下一条（那边的「不是 UTF-8」是落单的代理项，造法不同）。
#[cfg(unix)]
#[test]
fn a_home_with_non_utf8_bytes_is_kept_byte_for_byte() {
    use std::os::unix::ffi::OsStringExt as _;
    let raw = b"/home/p\xffi".to_vec();
    let home = home_of(|k: &str| (k == "HOME").then(|| std::ffi::OsString::from_vec(raw.clone())));
    assert_eq!(
        home,
        std::path::PathBuf::from(std::ffi::OsString::from_vec(raw))
    );
}

/// 同上的 Windows 那一形：家名里有落单的代理项（`0xD800`，转不成 UTF-8）⇒ 那几个 UTF-16 单元原样留着。
/// 本机门禁只交叉编译、不在 Windows 上跑，这一条在那边真跑才判得到。
#[cfg(windows)]
#[test]
fn a_home_with_a_lone_surrogate_is_kept_unit_for_unit() {
    use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
    let raw: Vec<u16> = "C:\\Users\\p"
        .encode_utf16()
        .chain([0xD800, u16::from(b'i')])
        .collect();
    let home = home_of(|k: &str| {
        (k == "USERPROFILE" || k == "HOME").then(|| std::ffi::OsString::from_wide(&raw))
    });
    assert_eq!(home.as_os_str().encode_wide().collect::<Vec<u16>>(), raw);
}

/// 家名里有非 UTF-8 的字节（替身家）：argv 与工作目录都是要写成字的那一步 ⇒ 打头 `~/` 的启动器 · `~` 开头的 `--cwd`
/// 照实拒（那一句同 `platform::paths::expand_tilde_text` 一处说），不有损拼成另一个目录；`--cwd-if` 那一比照家原样比、不拒；
/// 不碰家的那几形照常起。
#[cfg(unix)]
#[test]
fn a_non_utf8_home_is_refused_where_argv_needs_text_and_never_spelled_lossily() {
    use std::os::unix::ffi::OsStrExt as _;
    let mut e = env();
    e.home = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(b"/home/p\xffi"));
    let build_of = |args: &[&str]| {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        match parse(&a).expect("该解析得动") {
            Parsed::Opts(o) => build(&o, &e, &no_library, None),
            other => panic!("{other:?}"),
        }
    };
    for (args, raw) in [
        (
            vec!["--cwd", "/p", "--launcher", "~/bin/claude", "-p"],
            "~/bin/claude",
        ),
        (vec!["--cwd", "~/w", "-p"], "~/w"),
    ] {
        let got = build_of(&args)
            .err()
            .unwrap_or_else(|| panic!("有损拼进去了：{args:?}"));
        assert_eq!(
            got.0,
            crate::platform::paths::expand_tilde_text(raw, Some(&e.home)).unwrap_err(),
            "{args:?}"
        );
    }
    let Plan::Direct(d) = build_of(&["--cwd", "/p", "--launcher", "ccr code", "-p"])
        .unwrap_or_else(|e| panic!("不碰家的那几形被拒了：{}", e.0))
    else {
        panic!("该是直路")
    };
    assert_eq!(d.argv, vec!["ccr", "code", "-p"]);
    // `--cwd-if` 的「在哪」只拿来比：没对上 ⇒ 落回当前目录，不拒。
    let a: Vec<String> = ["--", "--cwd-if", "~/x", "/q"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Parsed::Opts(o) = crate::ccm_line::argv::test_support::parse(&a).expect("该解析得动")
    else {
        panic!()
    };
    assert_eq!(resolve_cwd(&o, &e).map_err(|d| d.0), Ok(e.pwd.clone()));
}

/// 预览那一形的当前目录就是家：家名不是 UTF-8（替身家）⇒ 写不成字、留空，不有损拼成另一个目录。
#[cfg(unix)]
#[test]
fn the_preview_does_not_spell_a_non_utf8_home_into_its_pwd() {
    use std::os::unix::ffi::OsStrExt as _;
    let home = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(b"/home/p\xffi"));
    assert_eq!(Env::for_preview_in(home).pwd, "");
    assert_eq!(Env::for_preview_in("/home/pi".into()).pwd, "/home/pi");
}

/// ★ 点名的号只差登录（没登录 · 上游说令牌不认，清单成品已并成没就绪）⇒ ccm 中止那一句说需登录（同界面那一句），
/// 不说「不在清单里」；Claude 不会被起来自己弹 /login。
#[test]
fn a_named_account_that_only_needs_login_is_refused_saying_so() {
    let dy = tempdir();
    let t = library_of(vec![
        crate::accounts::manage::library::test_support::row_with("y", |a| {
            a.agent = Some(crate::agents::default_kind().into());
            a.config_dir = Some(dy.clone());
            a.auth_ready = false;
            a.logged_in = true;
        }),
    ]);
    let a: Vec<String> = ["--cwd", "/p", "--account", "y"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let o = match parse(&a).expect("解析得动") {
        Parsed::Opts(o) => o,
        other => panic!("{other:?}"),
    };
    let Die(msg) = build(&o, &env(), &t, None).expect_err("只差登录 ⇒ 中止");
    assert!(
        copy_core::copy_matches_with("beLibrary.needsLogin.toBase", &[("name", "y")], &msg),
        "{msg}"
    );
}

/// 夹具家目录：钥匙文件放一把造的根钥匙（只给本人）。
fn home_with_relay_key(tag: &str) -> std::path::PathBuf {
    let home = test_home::scratch(tag);
    let key_file = home.join(relay_route_core::KEY_FILE_REL);
    std::fs::create_dir_all(key_file.parent().expect("钥匙路径有父目录")).expect("夹具");
    std::fs::write(&key_file, "7e57".repeat(16)).expect("夹具钥匙");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600))
            .expect("改权限");
    }
    home
}

/// ★ 帧命令 `ccm-print`（别名预览，上屏幕 · 剪贴板 · 手机）那一份环境里，直通钥匙与路由钥匙只出掩码（`SecretKey::masked` 那一形）；
/// 真钥匙一个字都不在里面。用户自己终端里的 `--ccm-print` 照真跑那一份（下一条）。
#[test]
fn the_alias_preview_shows_only_masked_relay_keys() {
    let home = home_with_relay_key("ccm-preview-mask");
    let url = "http://127.0.0.1:8788/s/x/w";
    let pass = crate::accounts::relay::endpoint::pass_key_for_shell(&home).expect("夹具家里有钥匙");
    let route =
        crate::accounts::relay::endpoint::route_key_for_shell(&home, url).expect("夹具家里有钥匙");
    let masked = |k: &str| creds_core::SecretKey::new(k.to_string()).masked();
    let e = Env::for_preview_in(home.clone());
    assert_eq!(
        e.relay_pass_key,
        Some(masked(&pass)),
        "预览里的直通钥匙不是掩码"
    );
    let shown = e.relay_route_key.map(|f| f(&home, url));
    assert_eq!(
        shown,
        Some(Some(masked(&route))),
        "预览里的路由钥匙不是掩码"
    );
    for k in [&pass, &route] {
        assert!(
            !format!("{:?} {:?}", e.relay_pass_key, shown).contains(k.as_str()),
            "真钥匙进了预览"
        );
    }
}

/// ★ 真跑非得经 shell 的那一趟（`sh -c`，参数同机别的用户读得到）：地址进环境的那一家，那一行里不写钥匙，
/// 插好钥匙的地址经子进程环境 `CCM_RELAY_URL_KEYED` 交给 sh、用完就 unset；`--ccm-print` 那一行（[`render`]）照旧带插好钥匙、能直接跑。
#[test]
fn the_shell_line_never_carries_the_relay_key() {
    let Plan::Direct(mut d) = plan_of(&["--cwd", "/p"], &env(), &no_library) else {
        panic!("该是直路")
    };
    let url = "http://127.0.0.1:8788/s/x/w".to_string();
    let route = "e".repeat(64);
    let keyed = format!("http://127.0.0.1:8788/{route}/s/x/w");
    d.relay = Some(url.clone());
    d.relay_via = RelayVia::Env("FAKE_URL_VAR".into());
    d.relay_key = Some(route.clone());
    let (line, env) = render_for_shell(&d);
    assert!(!line.contains(&route), "shell 那一行带了钥匙：{line}");
    assert!(
        line.contains(&format!(
            "export FAKE_URL_VAR=\"${KEYED_RELAY_ENV}\"; unset {KEYED_RELAY_ENV}; "
        )),
        "{line}"
    );
    assert_eq!(env, vec![(KEYED_RELAY_ENV.to_string(), keyed.clone())]);
    let printed = render(&Plan::Direct(d.clone()));
    assert!(
        printed.contains(&format!("export FAKE_URL_VAR={keyed}; ")),
        "`--ccm-print` 那一行该照旧能跑：{printed}"
    );
    // 没插钥匙（读不到 · 参数那一家的 `/s/`）⇒ 不另交环境，那一行同 `--ccm-print`。
    d.relay_key = None;
    let (line, env) = render_for_shell(&d);
    assert!(env.is_empty());
    assert_eq!(line, render(&Plan::Direct(d)));
}
