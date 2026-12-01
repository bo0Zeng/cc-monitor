//! `control/sessions/launch/exit_policy.rs` 的判据 —— `E1` / `E2` 后端那一半 ＋ 三态行为。
//!
//! # 买到的
//!
//! - 三态真的分得开（本机临时目录上真读真写，不是源码扫描）：没文件 ⇒ `Absent`；
//!   坏 JSON / 缺格 / 类型错 ⇒ `Unreadable` 且带原因；写过 ⇒ `Chosen`。
//! - **现读**（`E2` 的行为半）：同一进程里读一次、**绕过写口**在盘上改掉、再读 —— 必须读到新值。
//!   加一层 memo（哪怕只记一次）这里当场红。
//! - 写是原子的、只有一个写口、不留临时文件（`E1` 的后端半）。
//! - `E1` 的全仓半：文件名字面量在 `src/` 全部生产代码里**恰好一个家**（两向集合相等 ＋ 正控）。
//! - `E2` 的结构半：本模块生产段的缓存构件数 == 登记表里的 0（相等，不是「扫不到就绿」）；
//!   决策那一处（`stream/entry.rs` 流结束那一臂）是**唯一**一处引用本模块的地方、而且在那一臂里面。
//!
//! # 买不到的
//!
//! - 🔴 **真远端**：远端后端今天只走 stdio（SSH exec），它**没有**「最后一个客户走了」那一臂 ——
//!   远端那一行的值写得进去、读得回来，但**没有任何进程按它动手**（它本来就随 SSH 断而死）。
//! - 🔴 **真 Windows**：`USERPROFILE` 那一支只在编译面上存在，本族一格没在 Windows 上跑过。
//! - 常驻那条载体上「流断了 ⇒ 真的退出」没有 e2e（要真起一个脱离的后端再断流）；
//!   本族钉的是那一臂**在不在、读的是不是现值**，不是进程真退了。

use super::*;

// 回包写成线上那一份、入参经 typed 那一处收（同分派）：判据照线上形比（盖住 `super::*` 里的同名口）。
fn wire(r: &Read, path: Option<&Path>) -> serde_json::Value {
    serde_json::to_value(super::wire(r, path)).unwrap()
}

fn wire_as(r: &Read, path: Option<&Path>, resident: bool) -> serde_json::Value {
    serde_json::to_value(super::wire_as(r, path, resident, &default_on())).unwrap()
}

/// 缺省那一段（一天）写成给人看的一格：期望照毫秒现算（不抄 `said` 的分支）。
fn a_day() -> String {
    copy_core::format_duration(24 * 3600 * 1000)
}

fn answer_set(
    args: &serde_json::Value,
    own: &Own,
) -> Result<serde_json::Value, crate::common::said::Said> {
    let req: ExitPolicySetReq = crate::wire::typed::take(args)?;
    super::answer_set(&req, own).map(|r| serde_json::to_value(r).unwrap())
}

#[test]
fn three_states_are_told_apart() {
    let d = test_home::scratch("states");
    let f = d.join(DIR_NAME).join(FILE_NAME);
    assert_eq!(read_at(&f), Read::Absent, "没文件应当是「没人选过」");
    assert!(!Read::Absent.kill_on_exit(), "没人选过 ⇒ 缺省不结束");

    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    for (body, why) in [
        ("{not json", "不是 JSON"),
        ("{}", "缺那一格"),
        ("{\"killOnExit\":\"yes\"}", "类型不对"),
    ] {
        std::fs::write(&f, body).unwrap();
        match read_at(&f) {
            Read::Unreadable(reason) => assert!(
                !reason.said.trim().is_empty(),
                "「{why}」读成了 Unreadable，但原因是空的 —— 读不出来要说出为什么"
            ),
            other => panic!("「{why}」应当是读不出来，实得 {other:?}"),
        }
        assert!(!read_at(&f).kill_on_exit(), "读不出来 ⇒ 按缺省（不结束）办");
        assert_eq!(read_at(&f).state(), cmd_wire::FileState::Unreadable);
    }
    assert_eq!(Read::Absent.state(), cmd_wire::FileState::Absent);
    assert_eq!(
        Read::Chosen(true).state(),
        cmd_wire::FileState::Ok,
        "选过 ⇒ 同一张文件三态里的 ok"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★★ `E2` 的行为半：**现读**。
///
/// 读一次 → **绕过本模块的写口**直接在盘上改（模拟「另一台 monitor 刚改过它」）→ 再读。
/// 必须读到新值。任何一种记忆（`OnceLock` / 读一次存下 / 按 mtime 缓存而 mtime 粒度不够）都会在这里红。
#[test]
fn every_read_goes_to_disk() {
    let d = test_home::scratch("fresh");
    let f = d.join(DIR_NAME).join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_at(&d);
    write_at(&own, false).expect("写 false");
    assert_eq!(read_at(&f), Read::Chosen(false));
    std::fs::write(&f, "{\"killOnExit\":true}").unwrap();
    assert_eq!(
        read_at(&f),
        Read::Chosen(true),
        "盘上已经是 true，读到的还是旧值 —— 读取路径上有记忆（E2 要防的正是这个：远端改了不生效，而且不报错）"
    );
    std::fs::remove_file(&f).unwrap();
    assert_eq!(read_at(&f), Read::Absent, "文件没了还读得出值 —— 有记忆");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_writer_is_atomic_creates_its_own_dir_and_leaves_nothing_behind() {
    let d = test_home::scratch("write");
    let f = d.join(DIR_NAME).join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_at(&d);
    assert!(!f.parent().unwrap().exists(), "前提：家目录下还没有那一层");
    write_at(&own, true).expect("第一次写（顺带建那一层目录）");
    assert_eq!(read_at(&f), Read::Chosen(true));
    write_at(&own, false).expect("第二次写（盖掉既有的）");
    assert_eq!(read_at(&f), Read::Chosen(false));
    let tmp = f
        .parent()
        .unwrap()
        .join(format!("{FILE_NAME}.{}.tmp", std::process::id()));
    assert!(
        !tmp.exists(),
        "写完之后临时文件还在（{}）—— 没挪过去，或者挪了个副本",
        tmp.display()
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_written_file_carries_the_declared_version_and_a_newer_one_reads_unreadable() {
    let d = test_home::scratch("version");
    let f = d.join(DIR_NAME).join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_at(&d);
    write_at(&own, true).expect("写");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(v, serde_json::json!({ "version": 1, "killOnExit": true }));
    std::fs::write(&f, "{\"version\":2,\"killOnExit\":true}").unwrap();
    assert!(
        matches!(read_at(&f), Read::Unreadable(_)),
        "比声明新的一份 ⇒ 读不出来，不当成谁选过"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 盘上那份读不懂 ⇒ 设的时候拒，原字节不动（删掉或改好那份再设）。
#[test]
fn setting_over_an_unreadable_file_is_refused_and_keeps_its_bytes() {
    let d = test_home::scratch("over-bad");
    let f = d.join(DIR_NAME).join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_at(&d);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, "{").unwrap();
    assert!(write_at(&own, true).is_err(), "盖掉了一份读不懂的退出策略");
    assert_eq!(std::fs::read(&f).unwrap(), b"{", "原字节被动了");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn set_rejects_a_non_boolean_and_writes_nothing() {
    for bad in [
        serde_json::json!({}),
        serde_json::json!({ "killOnExit": "true" }),
        serde_json::json!({ "killOnExit": 1 }),
    ] {
        let d = test_home::scratch("set-bad");
        let own = crate::platform::fs::Own::issue_at(&d);
        let err = answer_set(&bad, &own).expect_err("非布尔应当被拒");
        assert!(!d.join(DIR_NAME).exists(), "拒了却建了目录");
        assert_eq!(
            err.code.as_deref(),
            Some("bad_args"),
            "{bad} 应当回 bad_args"
        );
    }
}

#[test]
fn the_wire_shape_carries_the_three_states() {
    let v = wire(&Read::Unreadable("坏了".into()), None);
    assert_eq!(v["state"], "unreadable");
    assert_eq!(v["reason"], "坏了");
    assert_eq!(v["killOnExit"], DEFAULT_KILL_ON_EXIT);
    let v = wire(&Read::Chosen(true), None);
    assert_eq!(v["state"], "ok");
    assert_eq!(v["killOnExit"], true);
    assert!(v["reason"].is_null(), "选过的那一态不该带原因");
    let v = wire(&Read::Absent, None);
    assert_eq!(v["state"], "absent");
    assert!(v["reason"].is_null());
}

/// 读不出来那一句带上原因（读的哪份 · 原因词），不再只说「读不出」；盘上的原值不上句子，只进复制详情。
#[test]
fn the_unreadable_said_names_the_reason_and_keeps_the_raw_value_off_the_line() {
    let dir = test_home::scratch("why");
    let path = dir.join(FILE_NAME);
    std::fs::write(&path, "{\"killOnExit\":\"zz-raw-value\"}").unwrap();
    let r = read_at(&path);
    assert_eq!(r.state(), cmd_wire::FileState::Unreadable);
    let v = wire_as(&r, Some(&path), false);
    let said = v["said"].as_str().unwrap();
    let reason = v["reason"].as_str().unwrap();
    assert!(said.contains(reason), "那一句没带原因：{said}");
    assert!(
        reason.contains(&path.display().to_string()),
        "原因没说读的哪份：{reason}"
    );
    assert!(!said.contains("zz-raw-value"), "盘上的原值上了句子：{said}");
    assert!(
        v["detail"].as_str().unwrap().contains("zz-raw-value"),
        "原值没进复制详情：{}",
        v["detail"]
    );
    std::fs::write(&path, "{}").unwrap();
    let v = wire_as(&read_at(&path), Some(&path), false);
    assert!(v["said"]
        .as_str()
        .unwrap()
        .contains(&path.display().to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 线上形状**恰好**是那几格：真跑出来的 JSON（三态 × 常驻 / 被监护各跑一遍 `wire_as`，取键的并集）对一份手写的字面量
/// （四格 ＋ 成品 `said`）。两条命令的回包是同一个类型 `ExitPolicy`，协议参考与形状指纹都从它生成，不另有手写的 `fields`。
///
/// 它防的是 `shell` 那一格的回潮（「折进前端进程」那一档已放弃）。
#[test]
fn the_wire_shape_is_exactly_the_registered_fields() {
    let mut produced = std::collections::BTreeSet::new();
    for r in [
        Read::Chosen(true),
        Read::Absent,
        Read::Unreadable("x".into()),
    ] {
        for resident in [false, true] {
            let v = wire_as(&r, Some(std::path::Path::new("/p")), resident);
            let obj = v.as_object().expect("wire 回的不是对象");
            produced.extend(obj.keys().cloned());
        }
    }
    let want: std::collections::BTreeSet<String> =
        ["detail", "killOnExit", "path", "reason", "said", "state"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    assert_eq!(
        produced, want,
        "线上形状漂了 —— `shell` 回来了？成品 `said` 丢了？"
    );
}

/// 「这台退出时会发生什么」逐格相等（四种读数 × 常驻 / 被监护，外加读不出来的两格），
/// 期望按键写（异源：本表是读 `§3.3b` 手写的规格，不是抄 `said` 的分支）。原先这张表在前端 `describeExitBehavior`，
/// 判定挪进后端之后判据跟着挪。「无人监护」只许出现在「没勾 ＋ 常驻」那一格（K14）。
#[test]
fn the_said_line_is_exact_on_every_cell() {
    let want = |state: cmd_wire::FileState, kill: bool, resident: bool| -> &'static str {
        match (state, kill, resident) {
            (cmd_wire::FileState::Unreadable, _, _) => "backendPolicy.exit.unreadable",
            (_, true, _) => "backendPolicy.exit.kills",
            (_, false, true) => "backendPolicy.exit.unattended",
            (_, false, false) => "backendPolicy.exit.selfDies",
        }
    };
    let mut cells = 0;
    for r in [
        Read::Chosen(true),
        Read::Chosen(false),
        Read::Absent,
        Read::Unreadable("x".into()),
    ] {
        for resident in [false, true] {
            let v = wire_as(&r, None, resident);
            let key = want(r.state(), r.kill_on_exit(), resident);
            let day = a_day();
            let args: &[(&str, &str)] = match key {
                "backendPolicy.exit.unreadable" => &[("why", "x")],
                "backendPolicy.exit.unattended" => &[("dur", &day)],
                _ => &[],
            };
            assert_eq!(
                v["said"],
                copy_text(key, args),
                "（{:?}/{}/常驻={resident}）说的不是 `{key}` 那一句",
                r.state(),
                r.kill_on_exit()
            );
            cells += 1;
        }
    }
    // 读不出来那一态另跑一遍「勾上」（套过缺省的值恒 false，得显式造一格）：读不出来不看勾。
    for resident in [false, true] {
        assert_eq!(
            said(&Read::Unreadable("x".into()), resident, &default_on()),
            copy_text("backendPolicy.exit.unreadable", &[("why", "x")])
        );
        cells += 1;
    }
    assert_eq!(cells, 10, "穷举的格数不对 —— 循环坏了");
    // 「无人监护」只许出现在常驻那两句：别的几句不承诺它（照不会自己退那一句的字认）。
    let stays = copy_text("backendPolicy.exit.unattendedStays", &[]);
    let watchless = stays.split(" · ").nth(1).expect("那一句分得出第二截");
    assert!(
        copy_text("backendPolicy.exit.unattended", &[("dur", "x")]).contains(watchless),
        "常驻会自己退那一句没说「{watchless}」（K14 那一半）"
    );
    for key in [
        "backendPolicy.exit.kills",
        "backendPolicy.exit.selfDies",
        "backendPolicy.exit.unreadable",
    ] {
        assert!(
            !copy_text(key, &[("why", "x")]).contains(watchless),
            "`{key}` 承诺了无人监护 —— 那一档它不会继续跑"
        );
    }
}

/// 造句照读到的 `on`：常驻 ＋ `killOnExit` 为假 ⇒ 有 `idle` 那一条 ⇒ `{dur}` 照最短的那一条填；没有（`idle:off`）⇒ 不会自己退那一句。
#[test]
fn the_resident_line_follows_the_idle_trigger() {
    let on = |spec: &str| on_of(Some(&serde_json::Value::String(spec.into()))).triggers;
    assert_eq!(
        said(&Read::Absent, true, &on("idle>=2h:exit,idle>=30m:exit")),
        copy_text(
            "backendPolicy.exit.unattended",
            &[("dur", &copy_core::format_duration(30 * 60 * 1000))]
        ),
        "{{dur}} 不是最短的那一条"
    );
    assert_eq!(
        said(&Read::Absent, true, &on("idle:off")),
        copy_text("backendPolicy.exit.unattendedStays", &[])
    );
    assert_eq!(
        said(&Read::Absent, false, &on("idle:off")),
        copy_text("backendPolicy.exit.selfDies", &[]),
        "被监护那一档不看 `on`"
    );
}

const WIRE_CHILD_MARK: &str = "CCM_EXITPOL_WIRE_CHILD";

/// 子进程入口：在父判据给的环境里答一次生产那一格的 `said`，印到 stdout。
#[test]
#[ignore = "子进程入口：只在被父判据用 CCM_EXITPOL_WIRE_CHILD 拉起时才跑"]
fn wire_child() {
    if std::env::var(WIRE_CHILD_MARK).is_err() {
        return;
    }
    println!("SAID {}", wire(&Read::Absent, None)["said"]);
}

/// 生产那一格真读载体：环境由本格给（不继承跑测试那一方的），两档各起一个子进程答 ——
/// 没有常驻开关 ⇒ 被监护那一句；开关在 ⇒ 常驻那一句。
#[test]
fn the_production_wire_reads_the_carrier_from_the_listen_mode() {
    use crate::platform::child_env::RESIDENT;
    let home = test_home::scratch("wire-child");
    let said = |env: &[(&str, &str)]| -> serde_json::Value {
        let out = test_home::rerun("sessions::launch::exit_policy::tests::wire_child")
            .env(WIRE_CHILD_MARK, "1")
            .env("HOME", &home)
            .envs(env.iter().copied())
            .output()
            .expect("起子进程");
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text
            .lines()
            .find_map(|l| l.split_once("SAID ").map(|(_, r)| r))
            .unwrap_or_else(|| {
                panic!(
                    "子进程没答：{text}\n{}",
                    String::from_utf8_lossy(&out.stderr)
                )
            });
        serde_json::from_str(line).expect("SAID 后面是一个 JSON 串")
    };
    assert_eq!(said(&[]), copy_text("backendPolicy.exit.selfDies", &[]));
    assert_eq!(
        said(&[(RESIDENT, "1")]),
        copy_text("backendPolicy.exit.unattended", &[("dur", &a_day())])
    );
    let _ = std::fs::remove_dir_all(&home);
}

// ═══════════════════════════ E1：写者全仓只有一处 ═══════════════════════════

/// 本模块生产段里的落盘原语 —— 几种写法加起来**恰好**一处，就是 `DOC.write(`
/// （经声明的读写口原子写进去，真正落进 `backend.json` 的唯一一下）。
/// 数的写法：`.write(` · `write_all(` · `fs::write` · `File::create` · `OpenOptions` · `rename(` · `.put(`。
/// 买不到：经别的模块转一手的写（那一半归下面 `E1` 的全仓半）。
#[test]
fn the_module_has_exactly_one_commit_point() {
    let prod = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/exit_policy.rs"
    ));
    let writes: Vec<(&str, usize)> = [
        ".write(",
        "write_all(",
        "fs::write",
        "File::create",
        "OpenOptions",
        "rename(",
        ".put(",
    ]
    .into_iter()
    .map(|n| (n, prod.matches(n).count()))
    .filter(|(_, c)| *c > 0)
    .collect();
    assert_eq!(
        writes,
        vec![(".write(", 1)],
        "`exit_policy.rs` 生产段的落盘写法不是恰好一处 `.write(`"
    );
    guard_core::find_pinned(&prod, "DOC.write(")
        .unwrap_or_else(|e| panic!("那一处 `.write(` 不是 `DOC.write(`：{e}"));
}

/// 一份生产源码去掉注释之后的样子（按扩展名分流，剥法全走共享原语，不另写一份）：
/// `.rs` 走 `production_code`（剥测试段 ＋ 注释）；`.ts` 走 `strip_comment_lines`（`//` 与块注释）；
/// `.sh` 走 `strip_hash_comment_lines`。
fn code_of(path: &std::path::Path, src: &str) -> String {
    match path.extension().and_then(|e| e.to_str()) {
        Some("rs") => guard_core::production_code(src),
        Some("ts") => guard_core::strip_comment_lines(src),
        _ => guard_core::strip_hash_comment_lines(src),
    }
}

/// ★★ `E1` 的全仓半：**`backend.json` 这个名字在 `src/` 全部生产代码里谁叫得出**（字面量或契约常量名）。
///
/// 〔「家里的都进数据位置那一份唯一枚举」〕两个家：定义（契约 crate `relay_route_core::BACKEND_POLICY_REL`）·
/// 写者（本模块）。数据页那一行由后端照契约那张表（`OWN_HOME_ENTRIES`）列，monitor 不再另叫它的名字；前端 `.ts` 仍零命中。
/// **两向集合相等**：多一个家 = 第二个写者（或读者）冒出来了；少了本模块 = 正控失败（判据在一个空集上绿）。
///
/// ⚠ 漏判面（如实登记）：把名字拆开拼（`format!("{}.json", "backend")`）骗得过它；
/// 仓外的脚本 / 用户手工编辑不在人群里（那也不是「我们的写者」）。
#[test]
fn the_file_name_has_exactly_one_home_in_all_production_code() {
    let src = guard_core::addr::repo_root().join("src");
    let needle = format!("{}.{}", "backend", "json");
    let via_const = format!("{}_{}_REL", "BACKEND", "POLICY");
    let mut scanned = 0usize;
    let mut homes: std::collections::BTreeSet<String> = Default::default();
    for (path, body) in guard_core::scan_tree_excluding(&src, &["rs", "ts", "sh"], &[]) {
        scanned += 1;
        let code = code_of(&path, &body);
        if code.contains(needle.as_str()) || code.contains(via_const.as_str()) {
            let rel = path
                .strip_prefix(&src)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            homes.insert(rel);
        }
    }
    assert!(
        scanned > 500,
        "只扫到 {scanned} 份源码 —— 遍历坏了，零命中在空人群上恒绿"
    );
    let want: std::collections::BTreeSet<String> = [
        "common/relay-route-core/src/lib.rs".to_string(),
        "backend/control/sessions/launch/exit_policy.rs".to_string(),
    ]
    .into();
    assert_eq!(
        homes,
        want,
        "\n`{needle}` 在生产代码里的家与期望对不上。\n  多出来的（🔴 第二个写者 / 读者）：{:?}\n  \
         少了的（本模块自己都没命中 ⇒ 判据在空转）：{:?}\n\
只有后端写，前端改它走一条后端命令，**前端从不碰那个文件**。",
        homes.difference(&want).collect::<Vec<_>>(),
        want.difference(&homes).collect::<Vec<_>>()
    );
}

// ═══════════════════════════ E2：决策处现读 ═══════════════════════════

/// 会让「读」变成「记」的构件。`static` 带空格：`'static` 生命周期不算。
const CACHE_CONSTRUCTS: &[&str] = &[
    "static ",
    "OnceLock",
    "OnceCell",
    "LazyLock",
    "Lazy<",
    "lazy_static",
    "thread_local",
    "Mutex",
    "RwLock",
    "Atomic",
];

fn cache_points(prod: &str) -> Vec<&'static str> {
    CACHE_CONSTRUCTS
        .iter()
        .filter(|c| {
            // `static ` 要排掉生命周期写法（`&'static str` 里也有 `static ` 这一串）。
            prod.match_indices(**c)
                .any(|(k, _)| !(**c == "static " && prod[..k].ends_with('\'')))
        })
        .copied()
        .collect()
}

/// ★★ `E2` 的结构半：本模块生产段零缓存构件。**带正控**：
/// 扫描器对一份真的带缓存的样本必须报出来，否则下面那条相等是在一台瞎了的尺子上成立的。
#[test]
fn the_decision_path_has_no_cache_point() {
    let sample =
        "fn f() -> bool { static V: OnceLock<bool> = OnceLock::new(); *V.get_or_init(|| true) }";
    assert_eq!(
        cache_points(sample),
        vec!["static ", "OnceLock"],
        "正控失败：一份明摆着带 `static` ＋ `OnceLock` 的样本，扫描器没看全 —— 尺子瞎了"
    );
    assert!(
        cache_points("fn g() -> &'static str { \"x\" }").is_empty(),
        "负控失败：生命周期 `'static` 被当成了一个缓存点 —— 那会逼人去「绕」这条判据"
    );
    let prod = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/exit_policy.rs"
    ));
    assert!(
        prod.contains("fn read_at("),
        "生产段里找不到 `read_at` —— 剥法或住址坏了，下面那条相等在空串上成立"
    );
    let found = cache_points(&prod);
    assert!(
        found.is_empty(),
        "`exit_policy.rs` 生产段里有缓存构件 {found:?}。\n\
**不缓存、不在启动时读一次存内存** —— 用户可能刚从另一台 monitor 改过它。\n\
         缓存回来 ⇒ 远端改了不生效，**而且不报错**（E2 防的就是这一形）。"
    );
}

/// 退的判定点，逐条：(哪份 · 那一臂的锚点 · 臂里恰好一处的那一下)。臂 ＝ 锚点之后第一个花括号块。
const DECISION_SITES: &[(&str, &str, &str)] = &[
    // 常驻那条载体最后一个客户走了：现读 `killOnExit`。
    (
        "stream/entry.rs",
        "Some(id) = done_rx.recv()",
        "exit_policy::last_client_left()",
    ),
    // 闲到点的触发：接受循环那一圈里判（判到退 ⇒ 交给下面那一处排空再退）。
    (
        "stream/entry.rs",
        "let quit: Option<String> = tokio::select!",
        "=> wind.beat(clock()),",
    ),
    // 判到退的那一句都从这里走：排空再退（不当场 `exit`）。
    (
        "stream/entry.rs",
        "if let Some(why) = quit",
        "drain::exit_after_drain(&why",
    ),
    // monitor 退出臂现问一次。
    (
        "faces/sessions/record/read_face.rs",
        "fn interrupts_at(",
        "exit_policy::read_now().kill_on_exit()",
    ),
];

fn backend_src(rel: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    guard_core::production_code(&std::fs::read_to_string(root.join(rel)).unwrap())
}

/// 锚点之后第一个花括号块（配平）。
fn arm_after<'a>(src: &'a str, anchor: &str) -> &'a str {
    let at = guard_core::find_pinned(src, anchor)
        .unwrap_or_else(|e| panic!("锚点 `{anchor}` 不是恰好一处（{e}）—— 形状变了，先修锚点"));
    let open = at + src[at..].find('{').expect("锚点之后没有块");
    let mut depth = 0i32;
    for (i, b) in src.as_bytes()[open..].iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &src[open..open + i + 1];
                }
            }
            _ => {}
        }
    }
    panic!("锚点 `{anchor}` 之后的块没配平")
}

/// ★★ `E2` 的另一半：**决策那几处**各在它该在的那一臂里，而且是**唯一**一处。
///
/// 进程入口（`stream/entry.rs`）里对本模块的引用：判定点各一处（在登记的那一臂里）＋ 起常驻那一下造 [`WindDown`] 一处 ⇒
/// 「启动时读一次、存进一个变量、流结束时用那个变量」这一形（启动时快照）过不了：那需要再多一处引用。
/// [`WindDown`] 每喂一回 · 每判一回都现读 `on`（[`a_written_on_is_read_at_every_beat`]）。
#[test]
fn every_decision_site_is_registered_and_lives_in_its_arm() {
    for (file, anchor, pinned) in DECISION_SITES {
        let src = backend_src(file);
        let body = arm_after(&src, anchor);
        assert!(
            body.len() > 20 && body.len() < 8000,
            "`{file}` 里 `{anchor}` 那一臂切出 {} 字节 —— 配平切错了",
            body.len()
        );
        guard_core::find_pinned(body, pinned).unwrap_or_else(|e| {
            panic!("`{file}` 里 `{anchor}` 那一臂没有恰好一处 `{pinned}`（{e}）。\n臂体：{body}")
        });
    }
    let entry = backend_src("stream/entry.rs");
    assert_eq!(
        entry.matches("exit_policy::").count(),
        2,
        "`stream/entry.rs` 生产段里 `exit_policy::` 不是恰好两处（流结束那一下 ＋ 造 `WindDown` 那一下）—— 多一处多半是启动时快照"
    );
    guard_core::find_pinned(&entry, "exit_policy::WindDown::resident(")
        .expect("常驻那一份 `WindDown` 不是恰好在一处造的");
}

/// 「流结束」那一臂在旧的锚点上还切得出（正控：切法认得出一臂、认得出臂里那一下）。
#[test]
fn the_arm_cutter_finds_a_pinned_call() {
    let fake = "loop { select! { Some(id) = done_rx.recv() => { if exit_policy::last_client_left() { go() } } } }";
    let body = arm_after(fake, "Some(id) = done_rx.recv()");
    assert!(guard_core::find_pinned(body, "exit_policy::last_client_left()").is_ok());
    assert!(guard_core::find_pinned(body, "drain::exit_after_drain(&why").is_err());
}

// ═══════════════════════════ 闲多久退：`on` 与 `WindDown` ═══════════════════════════

fn spec(s: &str) -> On {
    on_of(Some(&serde_json::Value::String(s.into())))
}

/// 没写 ⇒ 缺省、不带原因（不出声）；写了 ⇒ 照 life-core 合并（写了的种类整种盖过缺省）。
#[test]
fn an_unwritten_on_is_the_resident_default_and_says_nothing() {
    let none = on_of(None);
    assert_eq!(life_core::render(&none.triggers), "idle>=86400s:exit");
    assert_eq!(none.bad, None);
    let d = test_home::scratch("on-absent");
    assert_eq!(on_at(&d.join(FILE_NAME)), none, "文件不在 ⇒ 同没写");
    let w = spec("idle>=2h:exit,threads>=nproc-80:refuse");
    assert_eq!(
        life_core::render(&w.triggers),
        "idle>=7200s:exit,threads>=nproc-80:refuse"
    );
    assert_eq!(w.bad, None);
    let off = spec("idle:off");
    assert!(off.triggers.is_empty() && off.bad.is_none());
    let _ = std::fs::remove_dir_all(&d);
}

/// 读不懂（写法错 · 常驻没有的级 · 量不到的种类 · 不是字符串 · 整份读不懂）⇒ 照缺省办、带原因；级与种类那两形说第几条。
#[test]
fn an_unreadable_on_falls_back_to_the_default_and_names_why() {
    let default = default_on();
    for (s, want_index) in [
        ("idle>=1h:exit, mem<1:shed", Some(2)),
        ("idle>=1h:clear", Some(1)),
        ("mem<1:refuse,,disk<1:wipe", Some(3)),
        ("procs>100:exit", Some(1)),
        ("idle>=5:exit", None),
    ] {
        let on = spec(s);
        assert_eq!(on.triggers, default, "「{s}」没照缺省办");
        match on.bad {
            Some(OnBad::Level { index, .. }) | Some(OnBad::Kind { index, .. }) => {
                assert_eq!(Some(index), want_index, "「{s}」说错了第几条")
            }
            Some(OnBad::Parse(_)) => assert_eq!(want_index, None, "「{s}」该是级或种类不认"),
            other => panic!("「{s}」读成了 {other:?}"),
        }
    }
    assert_eq!(on_of(Some(&serde_json::json!(3))).bad, Some(OnBad::NotText));
    let d = test_home::scratch("on-bad-file");
    let f = d.join(FILE_NAME);
    std::fs::write(&f, "{").unwrap();
    let on = on_at(&f);
    assert_eq!(on.triggers, default);
    assert!(
        matches!(on.bad, Some(OnBad::File(_))),
        "整份读不懂没带原因：{on:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 写 `killOnExit` 只改那一格：`on` 原样在。
#[test]
fn setting_kill_on_exit_keeps_the_on_field() {
    let d = test_home::scratch("keep-on");
    let own = crate::platform::fs::Own::issue_at(&d);
    write_at(&own, false).unwrap();
    let f = d.join(DIR_NAME).join(FILE_NAME);
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v[KEY_ON] = serde_json::json!("idle>=3h:exit");
    std::fs::write(&f, v.to_string()).unwrap();
    write_at(&own, true).unwrap();
    assert_eq!(read_at(&f), Read::Chosen(true));
    assert_eq!(
        life_core::render(&on_at(&f).triggers),
        "idle>=10800s:exit",
        "写 `killOnExit` 把 `on` 盖掉了"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 一份固定触发的账本（量事实那一口交 `sample`）。
fn wind(spec_text: &'static str, sample: life_core::Sample, t0: tokio::time::Instant) -> WindDown {
    WindDown::new(
        Box::new(move || spec(spec_text)),
        Box::new(move |_| sample),
        t0,
    )
}

fn after(t0: tokio::time::Instant, secs: u64) -> tokio::time::Instant {
    t0 + std::time::Duration::from_secs(secs)
}

/// 假客户端走光、又没在管的会话 ⇒ 到点判退；没到点不判。
#[test]
fn no_clients_and_no_sessions_exits_at_the_idle_mark() {
    let t0 = tokio::time::Instant::now();
    let mut w = wind("idle>=1h:exit", Default::default(), t0);
    w.feed(1, 0, t0);
    assert_eq!(w.wake(), None, "有人连着 ⇒ 没有醒的时刻");
    w.feed(0, 0, after(t0, 10));
    assert_eq!(
        w.wake(),
        Some(after(t0, 10 + 3600)),
        "醒的时刻 ＝ 闲起点 ＋ 阈值"
    );
    assert_eq!(w.beat(after(t0, 10 + 3599)), None, "没到点就判了");
    let why = w.beat(after(t0, 10 + 3600)).expect("到点没判退");
    assert!(
        why.contains("idle>=3600s:exit"),
        "那一句没说是哪一条：{why}"
    );
}

/// 有在管的会话 ⇒ 不闲：没有醒的时刻，醒了也不判。
#[test]
fn a_session_under_watch_keeps_it_alive() {
    let t0 = tokio::time::Instant::now();
    let mut w = wind("idle>=1h:exit", Default::default(), t0);
    w.feed(0, 1, t0);
    assert_eq!(w.wake(), None);
    assert_eq!(w.beat(after(t0, 7 * 86400)), None, "有会话也判退了");
}

/// 到点之前有人又连上 ⇒ 闲起点重设；再走光从那一刻重新计。
#[test]
fn a_client_coming_back_restarts_the_count() {
    let t0 = tokio::time::Instant::now();
    let mut w = wind("idle>=1h:exit", Default::default(), t0);
    w.feed(0, 0, t0);
    w.feed(1, 0, after(t0, 3000));
    w.feed(0, 0, after(t0, 3500));
    assert_eq!(w.wake(), Some(after(t0, 3500 + 3600)));
    assert_eq!(w.beat(after(t0, 3600)), None, "又连上过还照旧的闲起点判");
    // 数没变的喂（会话数又推了一回 0）不动闲起点
    w.feed(0, 0, after(t0, 5000));
    assert!(w.beat(after(t0, 3500 + 3600)).is_some());
}

/// 配了量事实的种类 ⇒ 每 `SAMPLE_SECS` 一拍，闲着时取两样里早的；量到的连着成立两回才退。
#[test]
fn other_kinds_beat_every_sample_period() {
    let t0 = tokio::time::Instant::now();
    let hot = life_core::Sample {
        threads: Some(500),
        nproc: Some(1000),
        ..Default::default()
    };
    let mut w = wind("threads>=400:exit,idle>=1h:exit", hot, t0);
    w.feed(1, 0, t0);
    assert_eq!(
        w.wake(),
        Some(after(t0, SAMPLE_SECS)),
        "不闲 ⇒ 只剩量事实的拍"
    );
    w.feed(0, 0, t0);
    assert_eq!(w.wake(), Some(after(t0, SAMPLE_SECS)), "取两样里早的");
    w.feed(1, 0, t0);
    assert_eq!(w.beat(after(t0, SAMPLE_SECS)), None, "头一回成立就退了");
    assert_eq!(
        w.wake(),
        Some(after(t0, 2 * SAMPLE_SECS)),
        "下一拍从刚判过的时刻起算"
    );
    assert!(w.beat(after(t0, 2 * SAMPLE_SECS)).is_some(), "连着两回没退");
    // 闲的那一段比拍短 ⇒ 醒的时刻取闲到点那一刻。
    let mut w = wind("threads>=400:exit,idle>=30s:exit", hot, t0);
    w.feed(0, 0, t0);
    assert_eq!(w.wake(), Some(after(t0, 30)), "闲到点更早却照拍醒");
}

/// 文件比这一版新（版本读不懂）⇒ `on` 照缺省办、带原因。
#[test]
fn a_newer_file_version_reads_the_default_on_with_a_reason() {
    let d = test_home::scratch("on-newer");
    let f = d.join(FILE_NAME);
    std::fs::write(&f, r#"{"version":999,"killOnExit":true,"on":"idle:off"}"#).unwrap();
    let on = on_at(&f);
    assert_eq!(on.triggers, default_on(), "版本读不懂还照写的那一格办了");
    assert!(matches!(on.bad, Some(OnBad::File(_))), "没带原因：{on:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// 拒新：`refuse` 那一条此刻成立 ⇒ 原因是那一条的写法；不成立 ⇒ 照接。
#[test]
fn a_holding_refuse_trigger_refuses_new_streams() {
    let t0 = tokio::time::Instant::now();
    let hot = life_core::Sample {
        threads: Some(950),
        nproc: Some(1000),
        ..Default::default()
    };
    let mut w = wind("threads>=nproc-80:refuse", hot, t0);
    assert_eq!(w.refusal(t0).as_deref(), Some("threads>=nproc-80:refuse"));
    let cool = life_core::Sample {
        threads: Some(10),
        ..hot
    };
    let mut w = wind("threads>=nproc-80:refuse", cool, t0);
    assert_eq!(w.refusal(t0), None);
    assert_eq!(
        wind("idle>=1h:exit", hot, t0).refusal(t0),
        None,
        "没配 refuse 也拒了"
    );
}

/// 每判一回都现读 `on`：盘上改了，下一拍就照新的判（不是起来时读一次存着）。
#[test]
fn a_written_on_is_read_at_every_beat() {
    let flip = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let f = flip.clone();
    let t0 = tokio::time::Instant::now();
    let mut w = WindDown::new(
        Box::new(move || {
            if f.load(std::sync::atomic::Ordering::SeqCst) {
                spec("idle:off")
            } else {
                spec("idle>=1h:exit")
            }
        }),
        Box::new(|_| Default::default()),
        t0,
    );
    w.feed(0, 0, t0);
    flip.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(w.beat(after(t0, 7200)), None, "写了 idle:off 还照旧的判");
    assert_eq!(w.wake(), None);
}
