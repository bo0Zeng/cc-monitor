//! # （足迹：查不了就说「未确定」，而且只读）
//!
//! 核原文：红线格逐字「① 只读、按需读一次、不轮询」·「② 查不了的显示成「未确定」，
//! 绝不显示成「缺失」」；同节「数据从哪来」格：表的人群是 `tool_registry.rs` 的环境清单闭集。
//! 本族大头判 ②（Either 形态 · 列不出的目录 · 读不了的 settings · 分派不许有兜底臂 —— 一律 `Undetermined`），
//! `this_module_only_reads` 判 ①，`the_view_population_is_exactly_the_closed_set` 判闭集。
//! 生成待贴文本那一档的措辞另住（「措辞定在后端，界面不各写一遍」）。
//! ⚠ host / destination 那几条钉的是 `tool_registry` 今天的申报自洽，挂在本节「位置徽章要真实」底下，偏弱。〔JA1 点址 2026-09-24〕

use super::*;
use guard_core::ScanReport;

/// 受管工具 / 手写环境项的**全集**（本表 ＋ 注册表里各家足迹面带来的那一半）—— 判据按全集判。
static TOOLS: std::sync::LazyLock<Vec<crate::agents::footprint_decl::ToolSpec>> =
    std::sync::LazyLock::new(|| {
        crate::footprint::registry::tools_among(crate::agents::REGISTRY)
            .into_iter()
            .cloned()
            .collect()
    });

fn home() -> PathBuf {
    PathBuf::from("/h")
}

/// 一个什么都没有的文件系统。
fn empty_probe<'a>() -> FsProbe<'a> {
    FsProbe {
        user_path: &|| None,
        meta: &|_| None,
        list: &|_| None,
    }
}

/// 建表用的一套基准。**`path_env` 默认给一个非空值** —— 给 `None` 的话
/// `EnvProbe::OnPath` 那一族一律「查不动」，那是**另一个盘面**，
/// 要它就显式写出来（`the_prompt_tier_really_looks_before_it_speaks` 两边都跑）。
fn env_with<'a>(home: &'a Path, fs: &'a FsProbe<'a>, path_env: Option<&'a str>) -> SurfaceEnv<'a> {
    SurfaceEnv {
        home,
        agent_homes: Box::leak(Box::new(crate::agents::IntoHomes::into_homes(
            &home.join(".claude"),
        )))
        .as_slice(),
        fs,
        path_env,
        session_path: path_env,
        system_root: None,
        windows: false,
        vantage: Vantage::Monitor,
        registry: crate::agents::REGISTRY,
        accounts: &[],
    }
}

/// 「这台需要的东西」里 ssh 那一行走开远端终端用的同一个找法（`platform::ssh_client::locate_with`）：
/// Windows 上找 `ssh.exe`、先查 System32\OpenSSH，不在 PATH 上也算在；PATH 读不到 ⇒ 查不动，不说缺。
#[test]
fn the_ssh_row_uses_the_one_ssh_locator() {
    use crate::platform::ssh_client::WINDOWS_OPENSSH_REL;
    let h = home();
    let sys = Path::new("/sr").join(WINDOWS_OPENSSH_REL);
    let meta = move |p: &Path| (p == sys.as_path()).then_some((false, 1u64));
    let fs = FsProbe {
        user_path: &|| None,
        meta: &meta,
        list: &|_| None,
    };
    let mut env = env_with(&h, &fs, Some("/usr/bin"));
    env.windows = true;
    env.system_root = Some("/sr");
    assert_eq!(
        observe_unmanaged("ssh", EnvProbe::SshClient, &env),
        SurfaceState::Present
    );

    let none = empty_probe();
    let mut env = env_with(&h, &none, Some("/usr/bin"));
    env.windows = true;
    env.system_root = Some("/sr");
    assert_eq!(
        observe_unmanaged("ssh", EnvProbe::SshClient, &env),
        SurfaceState::Absent
    );

    let blind = env_with(&h, &none, None);
    assert_eq!(
        observe_unmanaged("ssh", EnvProbe::SshClient, &blind),
        SurfaceState::Undetermined
    );
    // 登记表里 ssh 那一行用的就是这个查法。
    let row = crate::footprint::registry::environment_among(crate::agents::REGISTRY, cfg!(windows))
        .into_iter()
        .find(|e| e.id == "ssh")
        .expect("ssh 那一行");
    assert!(matches!(
        row.backing,
        crate::footprint::registry::EnvBacking::Named {
            probe: EnvProbe::SshClient,
            ..
        }
    ));
}

// ===== 解析：五种结果各一条 =====

#[test]
fn resolves_local_home_paths() {
    let r = resolve_touched_path(
        Vantage::Monitor,
        "~/.local/bin/ccm",
        &ToolDestination::LocalHomeRelative("x"),
        HostScope::Client,
        &home(),
        &home().join(".claude"),
        crate::agents::REGISTRY,
    )
    .unwrap();
    assert_eq!(r, PathResolution::Local(PathBuf::from("/h/.local/bin/ccm")));
}

/// `~/.claude/…` 以调用方交来的 agent 家为基准（那条 `CLAUDE_CONFIG_DIR` 规则只在算 agent 家那一处解释一次，
/// `agents/claudecode/paths.rs`）；别的 `~/…` 照旧以家目录为基准。
/// monitor 旧规则「`CLAUDE_CONFIG_DIR` 不是目录就退 `~/.claude`」那一半随判定进后端没了（同 `hooks-diag` 那一次）。
#[test]
fn claude_paths_are_based_on_the_agent_home() {
    let acct = PathBuf::from("/h/.claude-alt/z");
    let at = |declared: &str| {
        resolve_touched_path(
            Vantage::Monitor,
            declared,
            &ToolDestination::LocalHomeRelative("x"),
            HostScope::Client,
            &home(),
            &acct,
            crate::agents::REGISTRY,
        )
        .unwrap()
    };
    assert_eq!(
        at("~/.claude/settings.json"),
        PathResolution::Local(PathBuf::from("/h/.claude-alt/z/settings.json"))
    );
    assert_eq!(
        at("~/.claude-alt/y"),
        PathResolution::Local(PathBuf::from("/h/.claude-alt/y")),
        "只有 `.claude/` 那一段才换基准，名字里带 `.claude` 前缀的别的目录不换"
    );
}

/// 各家的家逐家交：`~/…` 那几条照**认领它的那一家**的家解，不照交进来的头一个家（头一个是一家没有足迹面的家）。
#[test]
fn agent_home_paths_follow_the_family_that_claims_them() {
    let claimant = crate::agents::default_kind();
    let homes = [
        crate::agents::AgentHome {
            kind: "nobody",
            home: PathBuf::from("/h/.nobody"),
        },
        crate::agents::AgentHome {
            kind: claimant,
            home: PathBuf::from("/h/.claude-alt/z"),
        },
    ];
    let r = resolve_touched_path(
        Vantage::Monitor,
        "~/.claude/settings.json",
        &ToolDestination::LocalHomeRelative("x"),
        HostScope::Client,
        &home(),
        &homes[..],
        crate::agents::REGISTRY,
    )
    .unwrap();
    assert_eq!(
        r,
        PathResolution::Local(PathBuf::from("/h/.claude-alt/z/settings.json"))
    );
}

#[test]
fn resolves_one_level_glob() {
    let r = resolve_touched_path(
        Vantage::Monitor,
        "~/.local/bin/cc-*",
        &ToolDestination::LocalHomeRelative("x"),
        HostScope::Client,
        &home(),
        &home().join(".claude"),
        crate::agents::REGISTRY,
    )
    .unwrap();
    assert_eq!(
        r,
        PathResolution::LocalGlob {
            dir: PathBuf::from("/h/.local/bin"),
            prefix: "cc-".into(),
            suffix: String::new(),
        }
    );
}

#[test]
fn remote_project_and_profile_are_not_local() {
    assert_eq!(
        resolve_touched_path(
            Vantage::Monitor,
            "~/.local/bin/ccm-backend",
            &ToolDestination::RemoteHomeRelative("x"),
            HostScope::Remote,
            &home(),
            &home().join(".claude"),
            crate::agents::REGISTRY
        )
        .unwrap(),
        PathResolution::Remote
    );
    assert_eq!(
        resolve_touched_path(
            Vantage::Monitor,
            ".mcp.json",
            &ToolDestination::ProjectRelative("x"),
            HostScope::Either,
            &home(),
            &home().join(".claude"),
            crate::agents::REGISTRY
        )
        .unwrap(),
        PathResolution::NeedsProjectDir
    );
    assert_eq!(
        resolve_touched_path(
            Vantage::Monitor,
            "$PROFILE",
            &ToolDestination::UserShellProfile(ShellProfile::PowerShell),
            HostScope::Client,
            &home(),
            &home().join(".claude"),
            crate::agents::REGISTRY
        )
        .unwrap(),
        PathResolution::WindowsProfile
    );
}

/// 申报路径与落点**不自洽**时要报错，而不是猜一个。
#[test]
fn declaration_inconsistency_is_an_error_not_a_guess() {
    for (declared, dest) in [
        (
            "/etc/passwd",
            ToolDestination::LocalHomeRelative("x"), // 不以 ~/ 开头
        ),
        ("~/somewhere", ToolDestination::ProjectRelative("x")),
        (
            "~/.bashrc",
            ToolDestination::UserShellProfile(ShellProfile::PowerShell),
        ),
        (
            "$PROFILE",
            ToolDestination::UserShellProfile(ShellProfile::PosixRc), // 申报的是另一种 profile 的占位符
        ),
        (
            "~/.local/*/bin",
            ToolDestination::LocalHomeRelative("x"), // glob 不在最后一段
        ),
        (
            "~/.local/bin/*-*",
            ToolDestination::LocalHomeRelative("x"), // 两个 *
        ),
    ] {
        assert!(
            resolve_touched_path(
                Vantage::Monitor,
                declared,
                &dest,
                HostScope::Client,
                &home(),
                &home().join(".claude"),
                crate::agents::REGISTRY
            )
            .is_none(),
            "{declared:?} 配 {dest:?} 应判不自洽"
        );
    }
}

// ===== 观测：查不动绝不冒充"缺失" =====

#[test]
fn unresolvable_here_is_undetermined_not_absent() {
    for res in [
        PathResolution::Remote,
        PathResolution::NeedsProjectDir,
        PathResolution::NeedsUserConfig,
        PathResolution::WindowsProfile,
    ] {
        assert_eq!(
            observe(&res, &empty_probe()),
            SurfaceState::Undetermined,
            "{res:?} 不该被判成别的——那是对能用的安装报假警报"
        );
    }
}

#[test]
fn present_absent_and_dir_listing() {
    let f = FsProbe {
        user_path: &|| None,
        meta: &|p| match p.to_string_lossy().as_ref() {
            "/h/f" => Some((false, 42)),
            "/h/d" => Some((true, 0)),
            _ => None,
        },
        list: &|p| {
            if p == Path::new("/h/d") {
                Some(vec!["a".into(), "b".into()])
            } else {
                None
            }
        },
    };
    assert_eq!(
        observe(&PathResolution::Local("/h/f".into()), &f),
        SurfaceState::Present
    );
    assert_eq!(
        observe(&PathResolution::Local("/h/d".into()), &f),
        SurfaceState::Present
    );
    assert_eq!(
        observe(&PathResolution::Local("/h/nope".into()), &f),
        SurfaceState::Absent
    );
}

/// 目录在但**列不出来**（权限）≠ 空目录。混掉的话用户会以为东西被删了。
#[test]
fn unlistable_dir_is_undetermined_not_empty() {
    let f = FsProbe {
        user_path: &|| None,
        meta: &|_| Some((true, 0)),
        list: &|_| None,
    };
    assert_eq!(
        observe(&PathResolution::Local("/h/d".into()), &f),
        SurfaceState::Undetermined
    );
}

#[test]
fn glob_counts_only_real_matches() {
    let f = FsProbe {
        user_path: &|| None,
        meta: &|_| None,
        list: &|_| {
            Some(vec![
                "cc-send".into(),
                "cc-recv".into(),
                "ccm".into(), // 不匹配 cc-*（缺连字符）
                "other".into(),
            ])
        },
    };
    let g = PathResolution::LocalGlob {
        dir: "/h/.local/bin".into(),
        prefix: "cc-".into(),
        suffix: String::new(),
    };
    assert_eq!(observe(&g, &f), SurfaceState::Present);
    // 一个都不匹配（`ccm` 缺连字符）→ 是真的没有，可以说 Absent
    let none = FsProbe {
        user_path: &|| None,
        meta: &|_| None,
        list: &|_| Some(vec!["ccm".into(), "x".into()]),
    };
    assert_eq!(observe(&g, &none), SurfaceState::Absent);
    // 目录列不出来 → **不能说 Absent**
    assert_eq!(observe(&g, &empty_probe()), SurfaceState::Undetermined);
}

// ===== 结构性守卫：注册表里**每一条**申报路径都必须可解析 =====

/// 要件 1+2+3：枚举 `TOOLS` 里每一条 `touches[].path`，逐条要求它能被解析成五种之一，
/// 落进 `None` 就是违规；`require` 拿计数自检。
///
/// 这条守的是一个具体的退化：有人图省事把散文写回 `path`
/// （第一版 6 个工具里就有 4 条是散文），于是审计页那一行永远显示"申报路径与落点不自洽"。
fn every_declared_path_resolves() -> ScanReport {
    let mut r = ScanReport {
        checked: 0,
        violations: Vec::new(),
    };
    for t in TOOLS.iter() {
        for (c, f) in t.carrier_touches() {
            r.checked += 1;
            if resolve_touched_path(
                Vantage::Monitor,
                f.path,
                &c.destination,
                f.host,
                &home(),
                &home().join(".claude"),
                crate::agents::REGISTRY,
            )
            .is_none()
            {
                r.violations
                    .push(format!("{}/{:?}：申报路径与落点不自洽", t.id, f.path));
            }
        }
    }
    r
}

#[test]
fn all_registry_paths_are_machine_resolvable() {
    every_declared_path_resolves()
        .require(10, "TOOLS 的申报路径")
        .unwrap();
}

/// **反向自检**：守卫真的会抓散文。把 T01 第一版那四条散文路径各喂一次，必须全红。
/// （不是构造的边角——它们是这个文件昨天的真实内容。）
#[test]
fn prose_paths_are_rejected() {
    for declared in [
        "~/.bashrc（或所选 profile）",
        "~/.claude/settings.json 的 hooks 段",
        "~/.local/bin/cc-*（12 条软链）",
        "<项目目录>/.mcp.json",
    ] {
        let dest = if declared.starts_with('<') {
            ToolDestination::ProjectRelative("x")
        } else {
            ToolDestination::LocalHomeRelative("x")
        };
        let r = resolve_touched_path(
            Vantage::Monitor,
            declared,
            &dest,
            HostScope::Client,
            &home(),
            &home().join(".claude"),
            crate::agents::REGISTRY,
        );
        // **必须直接判不自洽（`None`）。** 第一版这里写的是"Err 或者解析出带括号的假路径都算抓到"，
        // 于是 `~/.local/bin/cc-*（12 条软链）` 溜了过去——它成功解析成
        // `LocalGlob { prefix: "cc-", suffix: "（12 条软链）" }`，`dir` 干干净净，
        // 我的谓词只看了 `dir`。测试当场红，才补上 `resolve_touched_path` 开头那道
        // ASCII-graphic 白名单。**断言要打在"解析必须失败"上，不是打在结果长相上。**
        assert!(
            r.is_none(),
            "散文路径 {declared:?} 必须被判不自洽，实得 {r:?}"
        );
    }
    // 而现在真文件里一条散文都没有
    assert!(every_declared_path_resolves().violations.is_empty());
}

// 原先这里有一条按落点推本地 / 远端的判据，**删了**（T02 审计重要 1）。
// 审计实测它是**同义反复**：`PathResolution::Remote` 只由 `RemoteHomeRelative` 臂产生、
// 且必然产生，所以 `matches!(res, Remote(_)) == remote` 对任意输入恒真——把 `ccm` 的
// `destination` 翻成 `LocalHomeRelative`（会让两行从"远端未确定"变成去 stat 本机 `~/.bashrc`）
// **492 项照样全绿**。而它自称守的那件事（"本机落点却申报远端文件"）在类型上根本
// 表达不出来（`TouchedFile` 没有 host 字段），永远不会红。
//
// **如实登记：远端性没有门禁。** 它现在只是 `resolve_touched_path` 的一条实现约定 +
// 文档。真要门禁得给 `TouchedFile` 加 `host`，而那件事有个真实的第二消费者在等着：
// `~/.cc-bus/` 被本页解析成**本机**，可 `cc_bus.rs` 是按 `origin` 在**可能是远端**的
// 主机上读它——一个 `const destination` 表达不了"按运行期 origin 跨主机"。
// 这条留给 T04（五套机制收编）时连着 origin 模型一起做，不在 T02 硬塞。
// 替代的有牙测试放在 `tool_registry.rs`：`installable_tools_declare_where_they_land`
// 与 `owned_file_implies_installable`（两条都是跨字段一致性，改任一边就红）。

// ===== T04：`host` 维度 =====

/// **这一条是 T04 存在的理由。** `cc-bus` 三条 touches 原先被当纯本机路径，
/// 于是在**生产平台 Windows** 上审计页会说"不存在"，而同一个 app 的驾驶舱
/// 正从远端把 inbox 读得好好的——T02 专门要防的假警报，出现在那一页上格外讽刺。
/// （人群是 `Either` 的**文件**落点；用户级 `PATH` 那一格不是文件，见下面的过滤。）
#[test]
fn either_host_never_says_absent() {
    // 审计指出：原先只用 `empty_probe`（meta/list 恒 None），而 bug 的输出恰好就是
    // 它想要的 `Undetermined` —— 断言与 bug 撞了同一个答案。现在两种探针都跑：
    // ① 全空（本机什么都没有）② 目录列得出但一条都不匹配。两种都不许说 Absent。
    for f in [
        empty_probe(),
        FsProbe {
            user_path: &|| None,
            meta: &|_| None,
            list: &|_| Some(vec!["unrelated".to_string()]),
        },
    ] {
        either_never_absent_with(&f);
    }
}

fn either_never_absent_with(probe: &FsProbe) {
    let nothing = probe;
    for f in TOOLS
        .iter()
        .flat_map(|t| t.carrier_touches())
        .filter(|(_, f)| f.host == HostScope::Either)
        // 用户级 `PATH` 那一格也是 `Either`，但它不是文件：探针问的就是答这张表的那台自己，答「不在」就是真不在
        //（「本机没找到 ≠ 不存在」那条顾虑不落在它身上）⇒ 不在这条的人群里，它说得出「缺」由
        // `the_user_path_row_is_answered_by_its_own_probe` 钉。
        .filter(|(c, _)| c.destination != ToolDestination::UserPath)
        .map(|(c, f)| {
            resolve_touched_path(
                Vantage::Monitor,
                f.path,
                &c.destination,
                f.host,
                &home(),
                &home().join(".claude"),
                crate::agents::REGISTRY,
            )
            .unwrap()
        })
    {
        // 项目目录里的那几条也是 `Either`：解析由落点 `ProjectRelative` 定（「查不动」）。
        assert!(
            matches!(
                f,
                PathResolution::EitherHost { .. } | PathResolution::NeedsProjectDir
            ),
            "Either 的文件落点必须解析成 EitherHost（或项目目录相对），实得 {f:?}"
        );
        assert_eq!(
            observe(&f, nothing),
            SurfaceState::Undetermined,
            "本机没找到不等于不存在：{f:?}"
        );
    }
}

/// 但本机**真找到了**就该确定地说存在——`Either` 不是"永远说不知道"。
#[test]
fn either_host_reports_present_when_found_locally() {
    let f = FsProbe {
        user_path: &|| None,
        meta: &|_| Some((false, 7)),
        list: &|_| None,
    };
    let r = PathResolution::EitherHost(Box::new(PathResolution::Local("/h/.cc-bus".into())));
    assert_eq!(observe(&r, &f), SurfaceState::Present);
}

/// **`Either` + glob 必须照 glob 去匹配**（T04 审计阻塞 1）。
///
/// 第一版 `EitherHost { local: PathBuf }` 把 glob 拍成 `dir.join("cc-*")`，
/// 于是 `observe` 去 stat 一个**字面含 `*` 的文件名**、匹配分支永远走不到，
/// 那一行从 T04 之前正确的「在」退化成「未确定」（实测 `ls -d ~/.local/bin/'cc-*'` 报不存在，
/// 而那个目录下真有 12 条 `cc-*`）。
#[test]
fn either_host_keeps_the_glob_match() {
    // 真实盘面：`~/.local/bin` 下 12 条 cc-*（其中一条属于 cc-acct-iso）
    let names: Vec<String> = (0..11)
        .map(|i| format!("cc-{i}"))
        .chain(["cc-acct-iso".to_string()])
        .collect();
    let f = FsProbe {
        user_path: &|| None,
        meta: &|_| None, // 目录本身 stat 不到也不影响 glob 走 list
        list: &|_| Some(names.clone()),
    };
    let ccbus = TOOLS.iter().find(|t| t.id == "ccm-skill").unwrap();
    let (carrier, glob) = ccbus
        .carrier_touches()
        .find(|(_, f)| f.path == "~/.local/bin/cc-*")
        .expect("整套那一条应有一条 ~/.local/bin/cc-* 的 glob touch");
    assert_eq!(glob.host, HostScope::Either, "前提：这条是 Either");
    let r = resolve_touched_path(
        Vantage::Monitor,
        glob.path,
        &carrier.destination,
        glob.host,
        &home(),
        &home().join(".claude"),
        crate::agents::REGISTRY,
    )
    .unwrap();
    assert_eq!(
        observe(&r, &f),
        SurfaceState::Present,
        "有 12 条匹配却不报在——这正是阻塞 1 的形态"
    );
}

/// **跨字段一致性**：`host == Remote` ⇔ 解析结果不含任何本机路径。
///
/// 这条**不是**同义反复（T02 那条被删的"钉子"是）：`host` 与 `destination` 是
/// **两个独立字段**，解析要先按 destination 全量校验、再用 host 投影。
/// 改任一边都会红——变异验证见 §5。
#[test]
fn remote_host_never_resolves_to_a_local_path() {
    let mut checked = 0;
    for t in TOOLS.iter() {
        for (c, f) in t.carrier_touches() {
            let r = resolve_touched_path(
                Vantage::Monitor,
                f.path,
                &c.destination,
                f.host,
                &home(),
                &home().join(".claude"),
                crate::agents::REGISTRY,
            )
            .unwrap();
            let local = matches!(
                r,
                PathResolution::Local(_)
                    | PathResolution::LocalGlob { .. }
                    | PathResolution::EitherHost { .. }
            );
            if f.host == HostScope::Remote {
                checked += 1;
                assert!(
                    !local,
                    "{}/{:?} 声明在远端，却解析出本机路径 {r:?}——本机不许替远端回答\
                         「这个路径在不在」（T03 阻塞 3 的根因）",
                    t.id, f.path
                );
            }
        }
    }
    // 计数自检：一条 Remote 都没扫到 = 守卫空转
    // **等号而不是 `>=`**（T04 审计重要 5）：真实是 5 条，写 `>= 4` 恰好容忍一次
    // 静默降级——审计实测单独改一条 host 就是全绿。改 TOOLS 时要来改这个数。
    // 6 → 7：`ccm` 多一行旧落点 `~/.cc-monitor/bin/cc-monitor-backend`（旧默认 `backendPath`，认出是我们编的就删，`RetiredLegacy`）；
    //   `backend` 推给远端那一格从 `$BACKEND_PATH` 换成固定落点 `~/.cc-monitor/bin/ccm`（条数不变）。
    // 7 → 6：旧工具推给远端那一格（`$ACCT_ISO_DEST`）随它删了（账号库改由那台后端自己建，`Either`）。
    // 6 → 5：代码全景组件推给远端那一格随代码全景一起删了。
    // 5 → 3：旧版遗留那两行（`~/.local/bin/ccm` · `~/.cc-monitor/bin/cc-monitor-backend`）随「认出旧装法并清掉」那条链删了。
    assert_eq!(
        checked, 3,
        "Remote 条目数变了（真实应为 3）——改 TOOLS 就要来确认这个数。\
             ★ P4c（08-12）5→4：`~/.cc-bus/` 转 Either（`P4a` 把读面做成本机可用）；\
5→6：`ccm` 多一行旧版入口 `~/.local/bin/ccm`（认出是我们放的就删；合并时按两边增量相加）；\
6→7：`ccm` 多一行旧落点 `~/.cc-monitor/bin/cc-monitor-backend`；7→6 旧工具那一格删；6→5 代码全景组件那一格删；5→3 旧版遗留两行删"
    );
}

/// **逐条钉死 `(tool_id, path) → host`**（T04 审计阻塞 3）。
///
/// 审计实测：把 `~/.claude-alt/` 的 host 改回**我上一版刚更正的那个错值**
/// （`Remote → Client`），`cargo test` **512 项全绿**。也就是说 commit message 里
/// 「跨字段守卫…改任一边都红」**是假的**——那条守卫只守 `destination` 那一边
/// （变异 B 改的是 `project_onto_host` 的代码，证明的是代码承重，不是两个字段相互约束）。
///
/// T04 的中心论据是「host 把我一直在犯的错变成了必须逐条声明的东西」。声明是有了，
/// **门禁没有**——我上一次犯的那个错今天改回去仍然全绿。这张表就是那道门禁：
/// 改任何一条 host 都会红，且报错直接指出改了哪一条。
///
/// 改 `TOOLS` 时**必须来改这张表**——这是有意的摩擦：host 判错过三次
/// （T02 的 `~/.cc-bus/`、T03 的 basename 猜远端、T04 的 `~/.claude-alt/` 连错两版），
/// 让它必须被显式确认一次。
#[test]
fn every_host_declaration_is_pinned() {
    use HostScope::*;
    let want: &[(&str, &str, HostScope)] = &[
        // 远端入口 `~/.local/bin/ccm` → `~/.cc-monitor/bin/ccm`（远端写只许两处）。
        ("ccm", "~/.cc-monitor/bin/ccm", Remote),
        // 🔴 **本机那条** —— `Client` 是刻意的、也是这里的正题：
        //    没有它，闭集里落点是 `…/ccm` 的只有上面那一条（远端）⇒ 本机 0 条，
        //    用户逐字要的「旧的干净退役」就没有承接方。
        //    ⚠ 标 `Either` 会**说假话**：这一份是 monitor 自己在**它跑着的那台**上
        //    放下去的（`local_backend::install_local_ccm_entry`），远端那台上没有它。
        ("ccm", "~/.cc-monitor/bin/ccm*", Client),
        ("ccm", "~/.bashrc", Remote),
        // 整套 ccm skill 装成的那几个目录（常驻 `ccm` 与各插件单开的 `ccm-…` · cc-bus）：
        // 「装得了就必须申报装到哪」—— 装口真正写的就是这几个目录。
        // `Either`：整套跟着 Claude Code 走（装在哪台的 skills 根就在哪台）。
        ("ccm-skill", "~/.claude/skills/ccm*", Either),
        ("ccm-skill", "~/.claude/skills/cc-bus", Either),
        // 钩子诊断真有本机+远端两条路径（`control::bus::hooks::diagnose` 本机那一路与经那台后端那一路）
        ("ccm-skill", "~/.claude/settings.json", Either),
        ("ccm-skill", "~/.local/bin/cc-*", Either),
        // 收件箱在后端自己的数据目录 `~/.cc-monitor/cc-bus/`，不另记一行。
        // 账号库：哪台机器的后端建它就在哪台（本机远端同一条路）→ 两端皆可。
        ("accounts", "~/.cc-monitor/accounts/", Either),
        // 各号共用的用户级 MCP 与改写前的备份：那台后端自己的状态，账号库在哪台就写哪台 ⇒ `Either`。
        ("accounts", "~/.cc-monitor/accounts-mcp.json", Either),
        ("accounts", "~/.cc-monitor/backups/accounts-mcp", Either),
        // 额度账 · 账号轮换：账号域自己的状态，在会话跑的那台（本机远端同形）。
        ("accounts", "~/.cc-monitor/quota.json", Either),
        ("accounts", "~/.cc-monitor/rotation.json", Either),
        // 起会话用的号与起会话便条：会话跑的那台的后端自己的状态。
        ("accounts", "~/.cc-monitor/launch-accounts.json", Either),
        ("accounts", "~/.cc-monitor/launch-pending", Either),
        // 换了启动器起会话时交给那一家的答题插件：起会话的那台后端写（本机远端同形）。
        ("accounts", "~/.cc-monitor/answer-plugin", Either),
        // 🔴 `backend`：同一份后端在这里只有推给远端那台的那一行（`Remote`）——
        //    「远端」说的是「相对这台 monitor」，**不是它的身份**：在那台机器上它就是那台机器的本地后端。
        //    本机那份是 exe 内嵌、放到 `~/.cc-monitor/bin/ccm*` 的那一个，记在 `ccm` 那一条底下；
        //    安装包旁边不放它。
        // 自释放那一份的本机落点并进 `ccm` 那一条（`~/.cc-monitor/bin/ccm*`）；旧释放名挂成那一条的 `RetiredLegacy`。
        // `$BACKEND_PATH` → 固定落点（它就是远端的 `ccm`，与下面 `ccm` 那一行是同一个文件的两种说法）。
        ("backend", "~/.cc-monitor/bin/ccm", Remote),
        // 同一份文件的第二个写入来源（推 / 拉：条目原样从另一台机器拷来）。
        //    `Either`：写在你选定的那个项目目录里，那个目录在哪台机器上就算哪台的。
        ("project-mcp", ".mcp.json", Either),
        // 资产目录里「装到这台」的 skill：装到哪台就写哪台（本机页与远端页都能装）⇒ `Either`。
        ("skill-install", "~/.claude/skills", Either),
        // 装到某个项目里的那一份：写在你在确认卡上选的那个项目目录里 ⇒ 同 `.mcp.json` 那一行，`Either`。
        ("skill-install", ".claude/skills", Either),
        // 同一格的第二个文件：那台后端自己的装记录（装到哪台就记在哪台）⇒ `Either`。
        ("skill-install", "~/.cc-monitor/skill-installs.json", Either),
        // 卸掉不是 cc-monitor 装的之前放一份的地方：在被卸的那台 ⇒ `Either`。
        ("skill-install", "~/.cc-monitor/backups", Either),
        ("powershell-profile", "$PROFILE", Client),
        // 本机 POSIX 那一格补上之后升进 `TOOLS` 的那一条。
        // `Client`：它写的是 **cc-monitor 跑着的这台**的 rc（远端那份 rc 归 `ccm` 那两行）。
        // 路径是占位符而不是 `~/.bashrc`：那份 rc 由界面上的人从盘上真实存在的几份里选，
        // 申报一个我们其实没在用的常量，这一页会拿它去查一个没人写的路径再报「缺失」。
        ("posix-rc-aliases", "$POSIX_RC", Client),
        // 装不了、只读的那一档。`Either` 的理由与 cc-bus 那几条同源：
        // Claude Code 跑在哪台，这份记录就在哪台（`remote_history.rs` 真的从远端读它），
        // 标 `Client` 会让远端会话的用户在这一页上看到一句假话。
        ("claude-code", "~/.claude/projects/", Either),
        // 用户级 `PATH` 那一段：问的是答这张表的那台后端自己的（本机远端同一条 `ccm-user-path`）⇒ `Either`。
        ("ccm-user-path", r"HKCU\Environment\Path", Either),
    ];
    let mut actual: Vec<(&str, &str, HostScope)> = TOOLS
        .iter()
        .flat_map(|t| t.touches().map(move |f| (t.id, f.path, f.host)))
        .collect();
    let mut expect = want.to_vec();
    actual.sort_by_key(|(a, b, _)| (*a, *b));
    expect.sort_by_key(|(a, b, _)| (*a, *b));
    assert_eq!(
        actual, expect,
        "host 声明与钉死的表不一致——改 TOOLS 就要来改这张表，并说清为什么"
    );
}

/// **`host` 必须携带 `destination` 之外的信息**（T04 审计重要 1 的机器化）。
///
/// 审计核实：T04 第一版的 `destination → host` 是一张 **1:1 表**
/// （`RemoteHomeRelative→Remote`、`LocalHomeRelative→Either`、
///  `UserConfiguredPath→Remote`、`ProjectRelative→ProjectDir`、`UserShellProfile→Client`），
/// 于是那条"跨字段"断言在真实 `TOOLS` 上**可以完全由 destination 推出**
/// ——与 T02 被删的那颗钉子同一类。
///
/// 把两条标错的改对之后它才真正独立：`LocalHomeRelative` 同时映到
/// `Either`（settings.json / cc-*）与 `Remote`（~/.cc-bus/），
/// `UserConfiguredPath` 同时映到 `Remote`（两个占位符）与 `Either`（~/.claude-alt/）。
/// **这条测试就是"host 不是 destination 的函数"这句话的门禁**——
/// 哪天它变回 1:1，说明 host 退化成了冗余标签，那时该删掉这个字段而不是留着装样子。
#[test]
fn host_is_not_a_function_of_destination() {
    use std::collections::HashMap;
    let mut by_dest: HashMap<String, std::collections::HashSet<HostScope>> = HashMap::new();
    for t in TOOLS.iter() {
        // 🔴 `destination` 在**载体**上 ⇒ 这条性质也按载体走：
        //    按工具走的话 `ccm` 那两条落点会被同一个 key 盖住；按载体走两个载体各自入表。
        for c in t.carriers {
            let key = match &c.destination {
                ToolDestination::RemoteHomeRelative(_) => "RemoteHomeRelative",
                ToolDestination::LocalHomeRelative(_) => "LocalHomeRelative",
                ToolDestination::UserShellProfile(_) => "UserShellProfile",
                ToolDestination::ProjectRelative(_) => "ProjectRelative",
                ToolDestination::NotInstalledByUs => "NotInstalledByUs",
                ToolDestination::UserPath => "UserPath",
            };
            for f in c.touches {
                by_dest.entry(key.to_string()).or_default().insert(f.host);
            }
        }
    }
    let multi: Vec<_> = by_dest
        .iter()
        .filter(|(_, hosts)| hosts.len() >= 2)
        .map(|(d, hosts)| (d.clone(), hosts.len()))
        .collect();
    // ★★ **门槛从 2 降到 1（P4c 08-12），账写在这里** —— 这不是为了让测试变绿。
    //
    // 本条命名的性质是「**`host` 不是 `destination` 的函数**」，
    // 而那句话被证伪当且仅当**每个** destination 都只映到一个 host。
    // 「≥2 个变体各多 host」是当年按**当时那张表**选的门槛，比性质本身更严。
    //
    // 今天真实变了一格：`P4a` 把 cc-bus 读面做成本机可用 ⇒ `~/.cc-bus/` 从
    // `Remote` 改成 `Either`（理由的长版住 `tool_registry.rs`）。
    // 于是 `LocalHomeRelative` 只剩 `{Either}`，多 host 的变体从 2 个降到 1 个
    // （size2 10-11 起 `UserConfiguredPath` 并进了 `UserShellProfile`，剩下的多 host 变体以 `multi` 现打为准）。
    //
    // ⇒ **字段没有退化成冗余标签**（头注那条「变回 1:1 就该删字段」的准则未触发），
    // 只是余量少了一格。降门槛的同时把这句话留下：**再少一格就真的是 1:1**，
    // 那时按头注办 —— 删字段，别留着装样子。
    assert!(
        !multi.is_empty(),
        "没有任何 destination 变体映到 ≥2 个 host ⇒ `host` 就是 `destination` 的函数、\
             这条跨字段守卫等于同义反复（T02 删掉的那颗钉子就是这个病）。\
             **此时该删掉 `host` 字段，而不是留着装样子**（见本条头注）。实得 {multi:?}，\
             全表 {by_dest:?}"
    );
}

/// `host` 的三个变体都得有真实使用者。
///
/// **如实登记一处尺子不一致**（T04 审计重要 4）：这条用 **≥1**，而同文件
/// `shell_profile_destinations_declare_their_own_placeholder` 用 **≥2**。
/// 变体真实用户数现算（上面那张钉死的表）。
///
/// 为什么**不**统一到 ≥2：同文件的 `ToolSource` 5 个变体里 4 个是单用户（T01 保留了它），
/// `TouchEffect` 的门禁也只要求 `>= 3` 种被用到。**描述数据的 enum 允许变体各自单用户**
/// ——这一点 T01 论证过（变体差异是数据的本性，不是过度设计）。
/// 而 `UserShellProfile` 那条 ≥2 守的是**别的东西**：那是"这个变体值不值得存在"的判据，
/// 因为它是我为了不写死一个假常量而**新造**的。两把尺子各有其位，但**同一文件里并存
/// 就该写明**，不能让人以为是疏忽。
#[test]
fn all_host_scopes_are_really_used() {
    let used: std::collections::HashSet<_> = TOOLS
        .iter()
        .flat_map(|t| t.touches().map(|f| f.host))
        .collect();
    for want in [HostScope::Client, HostScope::Remote, HostScope::Either] {
        assert!(
            used.contains(&want),
            "{want:?} 没有任何使用者，那它不该存在"
        );
    }
}

/// **`host` 投影只改写本机可解析的那两种**：`NeedsUserConfig` 原样留下，不被改写成 `Remote`。
#[test]
fn host_projection_preserves_the_richer_resolution() {
    // 今天闭集里没有「远端 × 用户选的 profile」那一格的真成员 ⇒ 造一个落点喂同一个解析函数。
    let dest = ToolDestination::UserShellProfile(ShellProfile::PosixRc);
    let r = resolve_touched_path(
        Vantage::Monitor,
        ShellProfile::PosixRc.token(),
        &dest,
        HostScope::Remote,
        &home(),
        &home().join(".claude"),
        crate::agents::REGISTRY,
    )
    .unwrap();
    assert_eq!(
        r,
        PathResolution::NeedsUserConfig,
        "远端投影把 NeedsUserConfig 吞成了 {r:?}"
    );
}

/// **destination 的校验不许被 host 短路。**
///
/// 第一版 host 优先短路，于是 `LocalHomeRelative` 的"必须 `~/` 开头"与
/// "glob 只许在最后一段 / 只许一个 `*`"对所有 `Remote`/`Either` 的 touches
/// **完全不再执行**——而 10 条 touches 里 7 条是这两种 host。
#[test]
fn destination_checks_still_run_under_every_host() {
    for host in [HostScope::Client, HostScope::Remote, HostScope::Either] {
        for bad in ["/etc/passwd", "~/.local/*/bin", "~/.local/bin/*-*"] {
            let e = resolve_touched_path(
                Vantage::Monitor,
                bad,
                &ToolDestination::LocalHomeRelative("x"),
                host,
                &home(),
                &home().join(".claude"),
                crate::agents::REGISTRY,
            );
            assert!(
                e.is_none(),
                "host={host:?} 时 {bad:?} 仍该判不自洽，实得 {e:?}"
            );
        }
    }
}

// ===== 注册表 ↔ 真写入方对齐（T02 审计重要 6：此前零耦合） =====

/// **申报的落点必须与真正执行写入的那段代码逐字一致。**
///
/// 审计说得对：此前没有一条测试把 `TOOLS` 的申报与 `sftp.rs` / `mcp.rs` /
/// 当时那条账号工具的部署命令对齐，所以这张告知页可以自信地说错而门禁不会红。
/// 追查下去比审计报的更严重——**六条声明里三条没有任何代码支撑**：
/// `remote-daemon` 的 `.local/bin/ccm-backend` 全仓只出现在注册表自己里
/// （真实是 `RemoteConfig.backend_path`）、当时那个账号工具声明成本机而实际是远端 +
/// 前端传的 `dest_dir`、`cc-bus` 的落点是未实现的愿景。
/// 前两条已改成 `ToolDestination::UserConfiguredPath`（承认"这是配置项"），
/// 剩下**真有常量**的两条在这里用 `pin_definition` 钉死。
///
/// 🔴 **登记着、没治：本条与那一族是同一个病，而它仍是专名的。**
///
/// 「申报 ↔ 现实」这条性质在 `tool_registry` 的两个 `bool`（`installable` / `uninstallable`）
/// 上已经收成**一条覆盖全表**的判据了
/// （`registry_tests.rs::every_tool_declares_install_and_uninstall_as_the_implementations_really_are`
/// ：对拍表与 `TOOLS` 的 id 集合逐字相等，多一条少一条都红）。
/// **本条守的是同一族的第三格 `destination`，而它逐个工具手写、只钉了 `TOOLS` 里的两条**
/// （`ccm` 与 `project-mcp`；这个「两条」是下面那段代码自己数得出来的，不写死在这里）。
/// ⇒ 别的工具的 `destination` 申报错了，**这一格不会红** ——
/// 与没有那条覆盖全表的判据时 `uninstallable` 的处境同形。
/// ⇒ **登记在这里，等裁**，不靠人记得。
#[test]
fn declared_destinations_are_pinned_to_the_real_writers() {
    use guard_core::pin_definition;

    // ① ccm：真落点只由那台后端自己写（`Own::place_staged` 换进 · `Own::clear_landing` 删掉，都取 `relay_route_core` 那一个常量），
    //   那一份逐字是 `.cc-monitor/bin/ccm`（字面量只在布局宏 `backend_landing_rel!` 里，常量与足迹申报都由它给）。
    pin_definition(
        include_str!("../../../src/common/relay-route-core/src/lib.rs"),
        "pub const BACKEND_LANDING_REL: &str = backend_landing_rel!();",
        "pub const BACKEND_LANDING_REL",
        "后端落点",
    )
    .unwrap();
    assert_eq!(relay_route_core::BACKEND_LANDING_REL, ".cc-monitor/bin/ccm");
    let ccm = TOOLS.iter().find(|t| t.id == "ccm").unwrap();
    // 🔴 `ccm` 现在**两台机器上各一个落点** ⇒ 这一格从
    //    「与 `CCM_CLI_REMOTE_PATH` 相等」变成「**远端那一半**与它相等」。
    //    本机那一半钉在别处（`tool_registry` 的
    //    `the_declared_local_ccm_path_really_matches_the_name_we_install`：
    //    申报的那个串要盖得住 `local_backend::local_ccm_entry_name()` 真放下去的名字）——
    //    两处钉的是两个真落点，别在这里再抄一份本机那个名字（`13b`：闭集只许一个住址）。
    // 🔴 `ccm` 现在是**两个载体**（远端 shim / 本机那份改名副本）
    //    ⇒ 这一格从「那个双值变体逐字相等」改成「**远端那个载体**的落点相等」。
    //    本机那一半仍钉在别处（`tool_registry` 的
    //    `the_declared_local_ccm_path_really_matches_the_name_we_install`）——
    //    两处钉的是两个真落点，别在这里再抄一份本机那个名字（`13b`：闭集只许一个住址）。
    let remote_dests: Vec<&ToolDestination> = ccm
        .carriers
        .iter()
        .map(|c| &c.destination)
        .filter(|d| matches!(d, ToolDestination::RemoteHomeRelative(_)))
        .collect();
    assert_eq!(
        remote_dests,
        vec![&ToolDestination::RemoteHomeRelative(".cc-monitor/bin/ccm")],
        "注册表声明的 ccm 远端落点与 relay_route_core::BACKEND_LANDING_REL 不一致"
    );

    // ② 项目 MCP：写进了那台后端（`assets/mcp_edit.rs`），落点是资产面那一家的项目级 MCP 文件名
    let mcp = include_str!("../../../src/backend/assets/mcp_edit.rs");
    assert_eq!(
        crate::assets::mcp_edit::project_mcp_of(crate::agents::REGISTRY, None)
            .expect("默认那一家没有项目级 MCP")
            .0,
        ".mcp.json",
        "写面的项目级 MCP 落点与足迹申报的不是同一个文件名"
    );
    let pm = TOOLS.iter().find(|t| t.id == "project-mcp").unwrap();
    assert_eq!(
        pm.carriers
            .iter()
            .map(|c| &c.destination)
            .collect::<Vec<_>>(),
        // 一个载体（推 / 拉）。落点只问 `mcp_edit.rs::project_mcp_of` 一处（装 · 推 · 拉 · 卸都引它）。
        vec![&ToolDestination::ProjectRelative(".mcp.json")]
    );

    // ③ 反向自检：确认上面读到的是真源码，不是空串
    assert!(mcp.len() > 3_000, "include_str! 读空了");
}

/// **用户选的 shell profile 不许冒充常量**：`UserShellProfile` 的每一个载体，申报路径里都有它那种 profile 的占位符
/// （`$PROFILE` / `$POSIX_RC`，[`ShellProfile::token`]），否则就是又一次"凭印象写个常量"；
/// 用户自己选的那一种（POSIX rc）解析成「查不动」（[`PathResolution::NeedsUserConfig`]），不是一条假路径。
///
/// 「路径由用户配置决定」不单设一个变体：它只有 POSIX rc 一个使用者，按 ≥2 规矩归在 `UserShellProfile`
/// （它说的本来就是同一件事：用户选的 shell profile）。
#[test]
fn shell_profile_destinations_declare_their_own_placeholder() {
    let mut n = 0;
    for t in TOOLS.iter() {
        // 🔴 按**载体**判：占位符要出现在**它自己那个载体**的 touches 里，
        //    不是「这个工具的某一条 touch 里」—— 后者在多载体下会**静默配错对**。
        for c in t.carriers {
            if let ToolDestination::UserShellProfile(p) = &c.destination {
                n += 1;
                let token = p.token();
                assert!(token.starts_with('$'), "{}: {token:?} 不像占位符", t.id);
                assert!(
                    c.touches.iter().any(|f| f.path == token),
                    "{}: 载体（落点 {:?}）的 touches 里没有 {token:?}",
                    t.id,
                    c.destination
                );
            }
        }
    }
    // 计数自检：≥2 个使用者才配有这个变体（本工作区的 ≥2 判据）
    assert!(
        n >= 2,
        "UserShellProfile 只有 {n} 个使用者——不够 2 个就不该是一个变体"
    );
    let r = resolve_touched_path(
        Vantage::Monitor,
        ShellProfile::PosixRc.token(),
        &ToolDestination::UserShellProfile(ShellProfile::PosixRc),
        HostScope::Client,
        &home(),
        &home().join(".claude"),
        crate::agents::REGISTRY,
    )
    .unwrap();
    assert_eq!(
        r,
        PathResolution::NeedsUserConfig,
        "用户自己选的 POSIX rc 解析成了 {r:?}"
    );
}

/// 🔴 **这个视图的人群 = 环境清单的闭集**，一项不多、一项不少。
///
/// 只看 `TOOLS` 的 `touches` 的话，app 真正要的环境项有一大半不在里面，「齐了没有」这个问题答不了，
/// 用户读到的却是一张看起来很干净的表 —— 拿「cc-monitor 到底动过哪些文件」当「环境齐了没有」用是**分母对不上**。
///
/// **死值验**：往闭集里加一项而不动这个视图（或把建表退回 `TOOLS.iter()`）⇒ 本条红。
#[test]
fn the_view_population_is_exactly_the_closed_set() {
    use crate::footprint::registry::environment_among;
    use std::collections::BTreeSet;
    let h = home();
    let fs = empty_probe();
    let rows = build_rows(&env_with(&h, &fs, Some("/usr/bin")), None);
    let shown: BTreeSet<&str> = rows.iter().map(|r| r.tool_id).collect();
    let want: BTreeSet<&str> = environment_among(crate::agents::REGISTRY, cfg!(windows))
        .iter()
        .map(|e| e.id)
        .collect();
    assert!(
        !want.is_empty(),
        "闭集是空的 —— 先查 environment_among，别改断言"
    );
    assert_eq!(
        shown, want,
        "这一页的人群与环境清单的闭集对不上 —— 少掉的那几项，\n\
             用户在这一页上**看不见**，而这一页正是他问「齐了没有」时唯一能看的地方。\n\
             （闭集住 `footprint::registry::environment_among`，它是唯一一份；这里不许再抄一张名单。）"
    );
}

// ===== 「提示用户装」那一档**真的会出声** =====

/// 一台**假机器**：`PATH` 上只有 `/usr/bin`，那里只放着 `present` 里列的那几个名字，
/// 家目录下只放着 `home_files` 里那几条绝对路径。
///
/// ⚠ 名字刻意取**中性**的（`present` / `home_files`），不含被断言的任何子串
/// 〔断言用的子串别取自夹具的名字〕。
fn machine_with<'a>(
    present: &'a [&'a str],
    home_files: &'a [&'a str],
) -> impl Fn(&Path) -> Option<(bool, u64)> + 'a {
    move |p: &Path| {
        let s = p.to_string_lossy().into_owned();
        let on_path = present.iter().any(|n| s == format!("/usr/bin/{n}"));
        if on_path || home_files.contains(&s.as_str()) {
            Some((false, 42))
        } else {
            None
        }
    }
}

/// 🔴 正题：**这一档真去查，而且「缺了」与「查不动」是两回事。**
///
/// 一律 `Undetermined` 的话，一台缺了 `tmux` 的机器和一台查不动的机器**长得一模一样**。
///
/// 本条三格一起断（缺一格都能装样子）：
///   ① 装着的 ⇒ `Present`；
///   ② 没装的 ⇒ `Absent` —— **查了、确认没有**，前端据此劝人去装；
///   ③ 读不到 `PATH` ⇒ `Undetermined` —— **查不动**，绝不说成「不存在」。
///
/// **失效方向**（件计划逐字）：「把 9 项的 `tier` 改个名就收工」⇒ ①②③ 全红。
/// **死值验**：把 `observe_unmanaged` 的 `OnPath` 那一支退回 `Undetermined{..}`
/// ⇒ ①② 红；把 `Some(false)` 那一臂也答成 `Undetermined` ⇒ ② 红（而 ③ 仍绿，
/// 那正说明 ② 与 ③ 是分开的两格）。
#[test]
fn the_prompt_tier_really_looks_before_it_speaks() {
    use crate::footprint::registry::{environment_among, EnvTier};
    let h = home();
    // `git` 装着、`tmux` 没装 —— 两条都在「你自己装」那一档里。
    let meta = machine_with(&["git"], &[]);
    let fs = FsProbe {
        user_path: &|| None,
        meta: &meta,
        list: &|_| None,
    };

    let rows = build_rows(&env_with(&h, &fs, Some("/usr/bin")), None);
    let pick = |id: &str| {
        rows.iter()
            .find(|r| r.tool_id == id)
            .unwrap_or_else(|| panic!("这一页上没有 `{id}` 这一行"))
    };

    // 反向自检：这两条**确实在那一档**（不然下面断的是别人）。
    for id in ["git", "tmux"] {
        let e = environment_among(crate::agents::REGISTRY, cfg!(windows))
            .into_iter()
            .find(|e| e.id == id)
            .unwrap();
        assert_eq!(
            e.tier,
            EnvTier::UserInstallsWePrompt,
            "`{id}` 不在「{:?}」那一档 —— 先查闭集，别改断言",
            EnvTier::UserInstallsWePrompt
        );
    }

    // ① 装着的：Present
    let ok = pick("git");
    assert!(
        ok.state == SurfaceState::Present,
        "PATH 上有它，这一行却不是 Present —— 实得 {:?}",
        ok.state
    );

    // ② 没装的：**Absent**，不是 Undetermined —— 这一格就是这里买到的东西
    let gone = pick("tmux");
    assert_eq!(
        gone.state,
        SurfaceState::Absent,
        "PATH 上查过、确认没有，这一行却没说「缺」——\n\
             一片 Undetermined，用户读不出自己缺了什么。"
    );

    // ③ 读不到 PATH：查不动 —— 与 ② **必须是两回事**
    let blind_rows = build_rows(&env_with(&h, &fs, None), None);
    let blind = blind_rows.iter().find(|r| r.tool_id == "tmux").unwrap();
    assert_eq!(
        blind.state,
        SurfaceState::Undetermined,
        "读不到 PATH 时必须是「查不动」"
    );
    assert_ne!(
        gone.state, blind.state,
        "「查了、确认没有」与「查不动」显示成了同一格 —— \
             死值验要求它们是两回事"
    );
}

/// 死值验落点：**同一个名字，换一种查法，出来的是不同的一格。**
///
/// 「把某一项的探测掐掉、让它变成『查不动』」这个动作在这里可以直接做出来 ——
/// 三种 [`EnvProbe`] 各喂一次，三格互不相同。
///
/// ⚠ 断言用的是 `SurfaceState` 的**变体**，不是措辞里的子串
/// 〔断言用的子串别取自夹具的名字，也别靠一句话恒真〕。
#[test]
fn the_same_name_under_three_probes_gives_three_different_cells() {
    let h = home();
    let meta = machine_with(&[], &[]);
    let fs = FsProbe {
        user_path: &|| None,
        meta: &meta,
        list: &|_| None,
    };
    let env = env_with(&h, &fs, Some("/usr/bin"));

    // 查得动、确认没有 ⇒ 缺
    let missing = observe_unmanaged("tmux", EnvProbe::OnPath, &env);
    assert_eq!(missing, SurfaceState::Absent);

    // 探测掐掉 ⇒ 查不动（**同一个名字、同一台机器**，只换了查法）
    let blind = observe_unmanaged("tmux", EnvProbe::CannotProbe, &env);
    assert_eq!(blind, SurfaceState::Undetermined);
    assert_ne!(
        missing, blind,
        "掐掉探测之后这一行仍然说「缺」—— 那是替用户下了一个他没做过的结论"
    );
}

/// 🔴 **「档」在行上**：`data-report` 按档分「改过你的文件」与「要装」，档错了两样一起错。
///
/// **死值验**：把 `SurfaceRow::tier` 摘掉 ⇒ 编译不过。
#[test]
fn every_row_carries_its_tier() {
    use crate::footprint::registry::{environment_among, EnvTier};
    use std::collections::BTreeSet;
    let h = home();
    let fs = empty_probe();
    let rows = build_rows(&env_with(&h, &fs, Some("/usr/bin")), None);

    // ① 每一行的档 = 闭集里那一项的档（不是这一页自己算的第二份）
    let want: std::collections::HashMap<&str, EnvTier> =
        environment_among(crate::agents::REGISTRY, cfg!(windows))
            .iter()
            .map(|e| (e.id, e.tier))
            .collect();
    for r in &rows {
        assert_eq!(
            Some(&r.tier),
            want.get(r.tool_id),
            "`{}` 这一行的档与闭集对不上",
            r.tool_id
        );
    }
    // ② 档在这一页上真有区分力（一档一色的表等于没有档）
    let seen: BTreeSet<EnvTier> = rows.iter().map(|r| r.tier).collect();
    assert!(
        seen.len() >= 3,
        "这一页上只出现了 {} 档（{seen:?}）",
        seen.len(),
    );
}

// ===== 建表：人群 = 闭集 =====

#[test]
fn rows_cover_every_touched_file() {
    let f = empty_probe();
    let h = home();
    let rows = build_rows(&env_with(&h, &f, Some("/usr/bin")), None);
    // 人群换成闭集之后，行数 = 有 ToolSpec 那一半的 touches 数
    //   + 手写那一半（这台平台上的那几条）每项一行。**两半都现算**，不写死一个数。
    let named =
        crate::footprint::registry::environment_among(crate::agents::REGISTRY, cfg!(windows))
            .iter()
            .filter(|e| matches!(e.backing, EnvBacking::Named { .. }))
            .count();
    let expected: usize = TOOLS.iter().map(|t| t.touches().count()).sum::<usize>() + named;
    assert_eq!(
        rows.len(),
        expected,
        "有 ToolSpec 的每条 touches 一行、手写的每项一行"
    );
    for r in &rows {
        assert!(!r.tool_id.is_empty() && !r.tool_name.is_empty()); // id / display_name
        assert!(!r.path_declared.is_empty()); // touches[].path
    }
    // destination：远端那条从这台看不进本机 stat ⇒ 查不动，不说「在」也不说「缺」
    let backend: Vec<&SurfaceState> = rows
        .iter()
        .filter(|r| r.tool_id == "backend")
        .map(|r| &r.state)
        .collect();
    assert!(
        backend.iter().any(|s| **s == SurfaceState::Undetermined),
        "{backend:?}"
    );
}

/// **本模块只准读，不准写**（红线）。守法是**白名单**而不是"不许出现哪些写法"
/// ——本会话的教训：黑名单版本被审计用五种我没想到的写法绕过，
/// 而白名单枚举每一处 `fs::` 用法并要求它们**都**在允许集合里，新写法自动被拦。
/// ★ **`PathResolution` 的分派不许有兜底臂**。
///
/// # 它钉的是「谁是被偶然守住的」那一类
///
/// 本页（配置面审计）把每一项的解析结果渲染给用户。原来那条 match 是
/// `_ => None` —— 七个变体里**四个**落进兜底、显示为空，而这在界面上与
/// 「这一项不存在」**长得一模一样**：用户读不出区别，判据也不会红。
///
/// 已把兜底换成四条具名臂（零行为变更）。⇒ 第 8 个变体会**编译失败**。
/// 但「靠编译器」本身是个**没人盯的前提**：谁再加一条 `_`，穷尽性当场消失。
/// 本条就钉这一件事，与 `watcher.rs` 那条同型（backend 侧七路信号分派）。
#[test]
fn the_path_resolution_dispatch_has_no_catch_all_arm() {
    // 与隔壁 `this_module_only_reads` 用同一种剥法（按首个 cfg-test 切），
    // 免得同一文件里出现第二套口径。
    let src = include_str!("../../../src/backend/footprint/rows.rs");
    let prod = src
        .split(concat!("#[cfg", "(test)]"))
        .next()
        .unwrap_or(src)
        .to_string();
    let prod = prod.as_str();
    // ⚠ **不锚在 `PathResolution::Local(p) =>` 上**：那个字符串在本文件里
    //   出现两次，锚它会命中更早的另一处 match，判据看错对象：
    //   给真正要守的那处加回兜底臂，本条**照样绿**（变异实测）。
    //   改成扫**所有** `PathResolution` 分派，不再挑一个锚点。
    let lines: Vec<&str> = prod.lines().collect();
    let ind = |l: &str| l.len() - l.trim_start().len();
    let mut arms = 0usize;
    let mut offenders: Vec<usize> = Vec::new();
    for (n, l) in lines.iter().enumerate() {
        if l.trim_start().starts_with("PathResolution::") {
            arms += 1;
            continue;
        }
        if !l.trim_start().starts_with("_ =>") {
            continue;
        }
        let d = ind(l);
        for k in (0..n).rev() {
            let prev = lines[k];
            if prev.trim().is_empty() {
                continue;
            }
            if ind(prev) < d {
                break;
            }
            if ind(prev) == d && prev.trim_start().starts_with("PathResolution::") {
                offenders.push(n + 1);
                break;
            }
        }
    }
    // 分派今天只剩 `observe` 那一处（展示用的 `describe_target` 随「查不动的理由」一起删了），七个变体各一臂。
    assert!(
        arms >= 7,
        "只扫到 {arms} 条 `PathResolution::` 臂（11-04 实测 7）—— 抽取坏了，本条此刻是空转的"
    );
    assert!(
        offenders.is_empty(),
        "`PathResolution` 的分派里出现了兜底臂（生产段第 {offenders:?} 行）。\n\
             ⚠ 后果不是报错，是**这一项在审计页上显示为空** —— 与「它不存在」看起来一样。\n\
             新增变体请写成具名臂；确实不显示也请显式写出来并加一句为什么。"
    );
}

/// 搬进后端之后：判定（`rows.rs`）**零** `fs::`；这台自己 stat 的那几下住 face（`footprint/mod.rs`），恰好是只读那几样。
/// 「把写交给别人」那一半由后端全树的 `readonly_guard` 接住（人群是本 crate 全部 `.rs`）。
#[test]
fn this_module_only_reads() {
    // 剥掉注释与测试段：注释里出现 `fs::write` 这个词不该判红。
    let fs_uses = |src: &str| -> (Vec<String>, Vec<String>) {
        let stripped = guard_core::production_code(src);
        // 读盘走 `platform::fs::Ro`（`Ro::metadata` …）⇒ `Ro::` 后面那个词与 `fs::` 后面那个词一起数。
        let mut uses: Vec<String> = ["fs::", "Ro::"]
            .iter()
            .flat_map(|pre| stripped.match_indices(pre).map(move |(i, _)| i + pre.len()))
            .map(|at| {
                stripped[at..]
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .filter(|n| !n.is_empty())
            .collect();
        uses.sort();
        // **钉死 `use` 列表**（要件 4）：`use tokio::fs as fs;` 之类能把白名单整体架空。
        let use_lines = stripped
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("use "))
            .map(str::to_string)
            .collect();
        (uses, use_lines)
    };
    let (rows_fs, rows_use) = fs_uses(include_str!("../../../src/backend/footprint/rows.rs"));
    let (face_fs, face_use) = fs_uses(include_str!("../../../src/backend/footprint/mod.rs"));
    assert!(rows_fs.is_empty(), "判定那一层碰了 fs：{rows_fs:?}");
    assert_eq!(
        face_fs,
        ["Ro", "metadata", "read_dir"],
        "face 的 fs:: 用法变了（只准只读的 stat / 列目录）"
    );
    assert_eq!(
        rows_use,
        [
            "use super::registry::{EnvBacking, EnvEntry, EnvTier};",
            "use crate::agents::footprint_decl::{",
            "use std::path::{Path, PathBuf};"
        ],
        "判定那一层的 use 列表被改了——它是上面那条「零 fs::」的前提"
    );
    assert_eq!(
        face_use,
        [
            // 包根那几行：依赖的包各起一个短名（照旧写 `crate::<名>::…`）。
            "use backend_accounts as accounts;",
            "use backend_agents as agents;",
            "use backend_assets as assets;",
            "use backend_common as common;",
            "use backend_history as history;",
            "use backend_host as host;",
            "use backend_platform as platform;",
            "use backend_wire as wire;",
            "use crate::common::said::Said;",
            "use crate::platform::fs::Ro;",
            "use copy_core::copy_text;",
            "use std::path::{Path, PathBuf};",
            "use rows::{build_rows, ConfigSurfaceReport, FsProbe, SurfaceEnv, Vantage};"
        ],
        "face 的 use 列表被改了——它是上面那条 fs:: 白名单的前提"
    );
    for src in [
        include_str!("../../../src/backend/footprint/rows.rs"),
        include_str!("../../../src/backend/footprint/mod.rs"),
    ] {
        let stripped = guard_core::production_code(src);
        for bad in [
            "OpenOptions",
            "create_dir",
            "remove_file",
            "set_permissions",
        ] {
            assert!(!stripped.contains(bad), "足迹不得出现 {bad}——这一页只读");
        }
    }
}

/// 要求：「足迹页仍有『C:\Users\user\.cc-monitor/bin/ccm*』混拼」。
/// Windows 那一臂（喂 `\`，本机是 Linux）：申报里 `/` 写的相对段换成这台的分隔符；通配那一格与目录之间也用它 —— 整串不含 `/`。
/// Linux 那一臂（`/`）原样（异源 = 手写期望）。
#[test]
fn a_local_footprint_path_uses_one_separator_throughout() {
    assert_eq!(native_rel(".cc-monitor/bin", '\\'), ".cc-monitor\\bin");
    assert_eq!(native_rel(".cc-monitor/bin", '/'), ".cc-monitor/bin");
    assert!(
        !native_rel(".cc-monitor/bin/ccm", '\\').contains('/'),
        "Windows 那一臂整串不许留 `/`"
    );
}

/// 夹具：`dir` 底下只有 `files` 这几个普通文件（`dirs` 是同名的目录）。
fn one_dir_with<'a>(
    dir: &'a str,
    files: &'a [&'a str],
    dirs: &'a [&'a str],
) -> impl Fn(&Path) -> Option<(bool, u64)> + 'a {
    move |p: &Path| {
        let named = |n: &&str| p == Path::new(dir).join(n);
        if files.iter().any(named) {
            Some((false, 1))
        } else if dirs.iter().any(named) {
            Some((true, 0))
        } else {
            None
        }
    }
}

/// 缺陷（10-10）：Windows 上 agent 命令行「装没装」只认不带后缀的那个文件 ⇒ 原生安装器的 `.exe` 认不出、npm 全局碰巧靠那份 sh 壳认得。
/// 会话在 Windows 上开在 PowerShell 里 ⇒ 按它的找法：`PATH` 上 `.exe` · `.cmd` · `.bat` · `.ps1` 各算装了；
/// 只剩不带后缀的那份（npm 给 Git Bash 的 sh 壳，PowerShell 起不了）、或同名的是个目录 ⇒ 缺。
/// unix 那一臂照旧只认原名。几种装法各一格（夹具造的，不读真机）。
#[test]
fn the_session_shell_finds_each_windows_install_form() {
    let h = home();
    let dir = "/w/bin";
    // 一格：哪种装法 · 是不是 Windows · 目录里的文件 · 目录里的子目录 · 认不认得。
    type Case<'a> = (&'a str, bool, &'a [&'a str], &'a [&'a str], bool);
    let cases: &[Case] = &[
        ("原生安装器（.exe）", true, &["claude.exe"], &[], true),
        (
            "npm 全局（.cmd ＋ .ps1 ＋ sh 壳）",
            true,
            &["claude", "claude.cmd", "claude.ps1"],
            &[],
            true,
        ),
        ("只有 .cmd", true, &["claude.cmd"], &[], true),
        ("只有 .ps1", true, &["claude.ps1"], &[], true),
        ("只有 .bat", true, &["claude.bat"], &[], true),
        ("只有不带后缀的 sh 壳", true, &["claude"], &[], false),
        ("同名的是目录", true, &[], &["claude.exe"], false),
        ("unix：原名", false, &["claude"], &[], true),
        ("unix：只有 .exe", false, &["claude.exe"], &[], false),
    ];
    for &(what, windows, files, dirs, found) in cases {
        let meta = one_dir_with(dir, files, dirs);
        let fs = FsProbe {
            user_path: &|| None,
            meta: &meta,
            list: &|_| None,
        };
        let mut env = env_with(&h, &fs, Some(dir));
        env.windows = windows;
        let state = observe_unmanaged("claude", EnvProbe::InSessionShell, &env);
        let want = if found {
            state == SurfaceState::Present
        } else {
            state == SurfaceState::Absent
        };
        assert!(
            want,
            "{what}：该{}，实得 {state:?}",
            if found { "认得" } else { "说缺" }
        );
    }
}

/// 缺陷：足迹里按 `PATH` 找的那一族（git · bash · tmux …）在 Windows 上只认不带后缀的名字
/// ⇒ Git for Windows 的 `git.exe` / `bash.exe`、MSYS2 的 `tmux.exe` 装着也报缺。今天它们与 agent 命令行问同一个找法
/// （`platform::shell::find_session_command`，只是 `PATH` 用后端进程自己那一份）。每样按 Windows 的装法各一格（夹具造的）。
#[test]
fn every_path_row_finds_each_windows_install_form() {
    let h = home();
    let dir = "/w/bin";
    // 一格：哪种装法 · 找的名字 · 是不是 Windows · 目录里的文件 · 目录里的子目录 · 认不认得。
    type Case<'a> = (&'a str, &'a str, bool, &'a [&'a str], &'a [&'a str], bool);
    let cases: &[Case] = &[
        (
            "Git for Windows 的 cmd\\git.exe",
            "git",
            true,
            &["git.exe"],
            &[],
            true,
        ),
        (
            "scoop / choco 的 shim（.exe）",
            "git",
            true,
            &["git.exe", "git.ps1"],
            &[],
            true,
        ),
        ("包了一层 .cmd", "git", true, &["git.cmd"], &[], true),
        ("只有不带后缀的 sh 壳", "git", true, &["git"], &[], false),
        (
            "Git for Windows 的 bin\\bash.exe",
            "bash",
            true,
            &["bash.exe"],
            &[],
            true,
        ),
        ("MSYS2 的 tmux.exe", "tmux", true, &["tmux.exe"], &[], true),
        ("同名的是目录", "tmux", true, &[], &["tmux.exe"], false),
        ("unix：原名", "git", false, &["git"], &[], true),
        ("unix：只有 .exe", "git", false, &["git.exe"], &[], false),
        ("unix：同名的是目录", "git", false, &[], &["git"], false),
    ];
    for &(what, named, windows, files, dirs, found) in cases {
        let meta = one_dir_with(dir, files, dirs);
        let fs = FsProbe {
            user_path: &|| None,
            meta: &meta,
            list: &|_| None,
        };
        let mut env = env_with(&h, &fs, Some(dir));
        // 这一族看的是后端进程自己的 PATH，不是起会话那个 shell 的
        env.session_path = None;
        env.windows = windows;
        let state = observe_unmanaged(named, EnvProbe::OnPath, &env);
        let want = if found {
            state == SurfaceState::Present
        } else {
            state == SurfaceState::Absent
        };
        assert!(
            want,
            "{what}（{named}）：该{}，实得 {state:?}",
            if found { "认得" } else { "说缺" }
        );
    }
}

/// 用户级 `PATH` 那一格不是文件：申报只许写那一个占位，在不在只照探针答（问不出 ⇒「未确定」，不说缺；
/// 别的平台那台不说 PowerShell，探针恒答问不出）。表里那一行的状态就是探针那一答。
#[test]
fn the_user_path_row_is_answered_by_its_own_probe() {
    use crate::agents::footprint_decl::USER_PATH_TOKEN;
    let h = home();
    let agent = h.join(".claude");
    for (asked, want) in [
        (Some(true), SurfaceState::Present),
        (Some(false), SurfaceState::Absent),
        (None, SurfaceState::Undetermined),
    ] {
        let probe = move || asked;
        let fs = FsProbe {
            user_path: &probe,
            meta: &|_| None,
            list: &|_| None,
        };
        let res = resolve_touched_path(
            Vantage::Monitor,
            USER_PATH_TOKEN,
            &ToolDestination::UserPath,
            HostScope::Either,
            &h,
            &agent,
            crate::agents::REGISTRY,
        )
        .expect("占位那一形解析得了");
        assert_eq!(observe(&res, &fs), want, "探针答 {asked:?}");
        let rows = build_rows(&env_with(&h, &fs, Some("/usr/bin")), None);
        let row = rows.iter().find(|r| r.tool_id == "ccm-user-path");
        assert_eq!(row.map(|r| r.state), Some(want), "表里那一行照探针答");
    }
    assert!(
        resolve_touched_path(
            Vantage::Monitor,
            "~/x",
            &ToolDestination::UserPath,
            HostScope::Either,
            &h,
            &agent,
            crate::agents::REGISTRY,
        )
        .is_none(),
        "用户级 PATH 那一格写成文件路径 ⇒ 申报自相矛盾"
    );
}

// ═══ 认多家 · 按号申报（两家替身，`agents::fake::footprint`）═══

use std::collections::BTreeSet;

/// 两家替身的一套基准：账号库里甲家两个号（一个清单里没写家 ⇒ 缺省那一家）· 乙家一个号 · 一个认不出家的号。
fn two_family_rows(fs: &FsProbe) -> Vec<SurfaceRow> {
    let h = home();
    let accounts = vec![
        AccountDir {
            agent: Some("fake".into()),
            name: "a1".into(),
            dir: h.join(".cc-monitor/accounts/a1"),
        },
        AccountDir {
            agent: None,
            name: "a2".into(),
            dir: PathBuf::from("/elsewhere/a2"),
        },
        AccountDir {
            agent: Some("fake2".into()),
            name: "b1".into(),
            dir: h.join(".cc-monitor/accounts/b1"),
        },
        AccountDir {
            agent: Some("nobody".into()),
            name: "x".into(),
            dir: h.join(".cc-monitor/accounts/x"),
        },
    ];
    let mut env = env_with(&h, fs, Some("/usr/bin"));
    env.registry = crate::agents::fake::footprint::two_footprint_families();
    env.accounts = Box::leak(accounts.into_boxed_slice());
    build_rows(&env, None)
}

/// 汇总照每一家的足迹面各收一份：两家各自的受管工具 · 环境项那几行都在。
#[test]
fn the_footprint_collects_every_familys_face() {
    let rows = two_family_rows(&empty_probe());
    let ids: BTreeSet<&str> = rows.iter().map(|r| r.tool_id).collect();
    for id in [
        "fake-a-records",
        "fake-b-records",
        "fake-a-cli",
        "fake-b-cli",
    ] {
        assert!(ids.contains(id), "少了 {id} 那一行：{ids:?}");
    }
    let path_of = |id: &str| {
        rows.iter()
            .find(|r| r.tool_id == id)
            .map(|r| r.path_declared.to_string())
    };
    assert_eq!(
        path_of("fake-a-records").as_deref(),
        Some("~/.fake-a/convos/")
    );
    assert_eq!(
        path_of("fake-b-records").as_deref(),
        Some("~/.fake-b/logs/")
    );
}

/// 按号申报：每个号照它那一家的身份表，各号目录底下碰的那几份各一行；认不出家的号不出行；家目录外的号写绝对路径。
#[test]
fn every_account_lists_the_files_its_family_touches() {
    let a1 = home().join(".cc-monitor/accounts/a1/fake-login.ndjson");
    let meta = move |p: &Path| (p == a1.as_path()).then_some((false, 3u64));
    let fs = FsProbe {
        user_path: &|| None,
        meta: &meta,
        list: &|_| None,
    };
    let rows = two_family_rows(&fs);
    let got: Vec<(String, SurfaceState)> = rows
        .iter()
        .filter(|r| r.tool_id == ACCOUNT_FILES_ID)
        .map(|r| (r.path_declared.to_string(), r.state))
        .collect();
    let want: Vec<(String, SurfaceState)> = [
        (
            "~/.cc-monitor/accounts/a1/fake-login.ndjson",
            SurfaceState::Present,
        ),
        (
            "~/.cc-monitor/accounts/a1/fake-config.json",
            SurfaceState::Absent,
        ),
        ("/elsewhere/a2/fake-login.ndjson", SurfaceState::Absent),
        ("/elsewhere/a2/fake-config.json", SurfaceState::Absent),
        ("~/.cc-monitor/accounts/b1/b-token", SurfaceState::Absent),
        (
            "~/.cc-monitor/accounts/b1/b-token.lock",
            SurfaceState::Absent,
        ),
        ("~/.cc-monitor/accounts/b1/b.toml", SurfaceState::Absent),
    ]
    .into_iter()
    .map(|(p, s)| (p.to_string(), s))
    .collect();
    assert_eq!(got, want);
}

// ═══ 足迹两处照注入的注册表═══
// 替身家另声明一份与生产不同的「哪一段算那一家的家底下」与环境项：解出来的必须是替身这一份，不是生产注册表碰巧对上的缺省。

/// 换过的那一家只认 `~/.fake-a/…` 为自己家底下（生产里没有一家认这一段）。
fn swapped_under(rest: &str) -> Option<&str> {
    rest.strip_prefix(".fake-a/")
}

/// 换过的那一家的环境项：一条必装、带怎么装；一条缺了也不劝装（生产里都没有这两个 id ⇒ 照生产查只得缺省）。
const SWAPPED_ENV: &[crate::agents::footprint_decl::UnmanagedEnv] = &[
    crate::agents::footprint_decl::UnmanagedEnv {
        id: "fake-swap-must",
        display_name: crate::agents::footprint_decl::Text(|| "替身必装".to_string()),
        required: true,
        how: Some("https://example.invalid/fake-swap"),
        asks_install: true,
        who: crate::agents::footprint_decl::Provisioning::UserProvides,
        probe: EnvProbe::OnPath,
        named: "fakeswapmust",
        host: HostScope::Either,
        site: "tests/backend/footprint/rows_tests.rs::SWAPPED_ENV",
    },
    crate::agents::footprint_decl::UnmanagedEnv {
        id: "fake-swap-quiet",
        display_name: crate::agents::footprint_decl::Text(|| "替身不劝装".to_string()),
        required: false,
        how: None,
        asks_install: false,
        who: crate::agents::footprint_decl::Provisioning::UserProvides,
        probe: EnvProbe::OnPath,
        named: "fakeswapquiet",
        host: HostScope::Either,
        site: "tests/backend/footprint/rows_tests.rs::SWAPPED_ENV",
    },
];

/// 只有一家替身（`fake`）的注册表，足迹面照甲家、换掉家底下那一段与环境项。
fn swapped_registry() -> &'static [crate::agents::Adapter] {
    static ONE: std::sync::OnceLock<Vec<crate::agents::Adapter>> = std::sync::OnceLock::new();
    ONE.get_or_init(|| {
        let row = crate::agents::fake::family_row("fake", "CCM_FAKE_A", "fakea", true, || None);
        vec![crate::agents::Adapter {
            footprint: Some(crate::agents::FootprintFace {
                env: SWAPPED_ENV,
                under_agent_home: swapped_under,
                ..crate::agents::fake::footprint::FACE_A
            }),
            ..row
        }]
    })
}

fn swapped_env<'a>(h: &'a Path, fs: &'a FsProbe<'a>) -> SurfaceEnv<'a> {
    let mut env = env_with(h, fs, Some("/usr/bin"));
    env.registry = swapped_registry();
    env.agent_homes = Box::leak(Box::new([crate::agents::AgentHome {
        kind: "fake",
        home: PathBuf::from("/h/.fa"),
    }]));
    env
}

/// `~/.fake-a/convos/` 照替身声明的那一段落到替身的家（`/h/.fa/convos`）底下；照生产注册表查不到这一家 ⇒ 落回家目录、本机没有 ⇒ 未确定。
#[test]
fn the_agent_home_split_follows_the_injected_registry() {
    let at = PathBuf::from("/h/.fa/convos");
    let meta = move |p: &Path| (p == at.as_path()).then_some((true, 0u64));
    let fs = FsProbe {
        user_path: &|| None,
        meta: &meta,
        list: &|_| Some(vec![]),
    };
    let h = home();
    let rows = build_rows(&swapped_env(&h, &fs), None);
    let r = rows
        .iter()
        .find(|r| r.tool_id == "fake-a-records")
        .expect("替身那一行");
    assert_eq!(
        r.state,
        SurfaceState::Present,
        "没照注入的那一家答家底下那一段"
    );
}

/// 要装那一类照替身声明的环境项：必装 · 怎么装照它带，缺了不劝装的那一条不进。
#[test]
fn the_install_asks_follow_the_injected_registry() {
    let fs = empty_probe();
    let h = home();
    let env = swapped_env(&h, &fs);
    let report = ConfigSurfaceReport {
        rows: build_rows(&env, None),
        home: "/h".into(),
    };
    let got = crate::footprint::data::needs_install(&report, env.registry);
    let mine: Vec<_> = got
        .iter()
        .filter(|m| m.id.starts_with("fake-swap"))
        .map(|m| (m.id, m.required, m.how_url))
        .collect();
    assert_eq!(
        mine,
        vec![(
            "fake-swap-must",
            true,
            Some("https://example.invalid/fake-swap")
        )],
        "环境项的必装 · 怎么装 · 劝不劝装没照注入的那一家"
    );
}
