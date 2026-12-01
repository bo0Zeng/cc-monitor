//! ★ **多功能包里功能之间只经对方的 `public.rs`**：faces · control 这种几个功能共住一个包的（`pub(crate)` 对整包开着，
//! 编译器挡不住），功能 g 要给别的功能用的，只经 `<包>/<g>/public.rs` 转出；那一份剥了注释与属性只剩 `pub(crate) use …;` / `pub use …;`。
//!
//! 人群与量法同功能边表（`feature_edges_guard.rs` 的 [`named`]）：后端生产源码里归功能 f 的文件，每一条点到多功能包里功能 g
//! （g ≠ f）的路径链；跨包（faces → control）同样算。链在包名之后只许是 `<g>::public::…`，别的是越过对方公开面。
//! 登记处 `registry/<f>.rs` 不在人群里：登记行点到命令本体，归不归自己由 `registry_owner_guard.rs` 判。
//! 还没收的登在表 `REGISTERED`（测试函数体里）：与量到的 `(文件, 路径链)` 两向相等、条数 == [`PAST_PUBLIC_CAP`]、
//! 理由与哪一步收不许空；上限对着与 main 的分叉点只许变小（`tests/common/guard-core/exit_debt_base_tests.rs` 的 `CEILINGS`）。
//! 什么时候删：多功能包拆成一个功能一个包、可见性由编译器挡住的那一步。
//!
//! `public` 只许是一份文件：写成文件夹（`<g>/public/…`）⇒ 红，不然底下能住实现。
//!
//! ⚠ 买不到（如实）：同功能边表 —— `super::` 起头的链、在包根那一层分组引的（`crate::{a, b}`）认不出；
//! 经 `use … as <名>` 引进来的短名只认 `use` 那一行（那一行经 `public` 就算经了）；宏展开出来的路径看不见；
//! 功能 `mod.rs` 里 `#[path = …] mod public;` 把公开面指到别处，属性剥掉后看不见。

use std::collections::{BTreeMap, BTreeSet};

use crate::stream::inbound::feature_edges_guard::{
    blank_reasons, items_of, multi_packages, named, registry_dir,
};

/// 欠账条数的上限：== 条数（收掉一条就跟着调低）；对着与 main 的分叉点只许变小（`exit_debt_base_tests.rs`）。
const PAST_PUBLIC_CAP: usize = 35;

/// 公开面那一份的模块名。
const PUBLIC: &str = "public";

/// 一条点到 `<包>::<rest…>` 的链，从功能 `from` 点到功能 `to`，是不是越过了对方公开面。
fn crosses(pkg: &str, rest: &[String], from: &str, to: &str, multi: &[String]) -> bool {
    from != to && multi.iter().any(|m| m == pkg) && rest.get(1).map(String::as_str) != Some(PUBLIC)
}

/// 一份 `public.rs` 剥了注释 · 串 · 属性之后，是不是每一项都是 `pub(crate) use <条目>;` / `pub use <条目>;`。
fn only_reexports(raw: &str) -> bool {
    items_of(raw).iter().all(|item| {
        let mut words = item.splitn(3, ' ');
        let vis = words.next();
        let kw = words.next();
        let path = words.next().unwrap_or_default();
        matches!(vis, Some("pub" | "pub(crate)")) && kw == Some("use") && names_items(path)
    })
}

/// 转出的是条目、不是整个模块：不带 `*`；`super::` 起头的至少再走两段（`super::<子模块>::<名>`），
/// 不然 `pub(crate) use super::record;` 就把整个子模块连内部一起放了出去。
fn names_items(path: &str) -> bool {
    let segs: Vec<&str> = path.split("::").collect();
    !path.chars().any(|c| c == '*') && (segs[0] != "super" || segs.len() >= 3)
}

/// 盘上量到的越过：`(文件, 路径链)` ⇒ `from → to`；另交经 `public` 的跨功能点名落在哪几份文件（反空真用）。
fn measured(features: &BTreeSet<&str>) -> (BTreeMap<(String, String), String>, BTreeSet<String>) {
    let multi = multi_packages();
    let registry = registry_dir();
    let mut out = BTreeMap::new();
    let mut via_public = BTreeSet::new();
    for n in named(features) {
        let Some(from) = n.from.as_deref() else {
            continue;
        };
        let in_registry = std::path::Path::new(&n.file).starts_with(registry);
        if from == n.to || !multi.iter().any(|m| *m == n.pkg) || in_registry {
            continue;
        }
        if crosses(&n.pkg, &n.rest, from, &n.to, multi) {
            let edge = format!("{from} → {}", n.to);
            out.insert((n.file, n.chain), edge);
        } else {
            via_public.insert(n.file);
        }
    }
    (out, via_public)
}

#[test]
fn features_reach_each_other_only_through_public() {
    /// 越过对方公开面的点名（欠账）：`(文件, 路径链, 理由, 哪一步收)`，后两栏不许空。只许删行。
    const REGISTERED: &[(&str, &str, &str, &str)] = &[
        // ── control ──
        (
            "control/bus/scope.rs",
            "crate::control::machines::resident::groups_via_resident",
            "名单的组照各台常驻问",
            "machines 在 control 开 `public.rs` 那一步",
        ),
        (
            "control/machines/deploy_plan.rs",
            "crate::control::sessions::launch::place_self::BACKEND_BYTES_CAP",
            "部署计划量后端大小用自放那一份的上限，`place_self` 还住 sessions 的起会话",
            "`place_self` 挪进 machines 那一步",
        ),
        (
            "control/sessions/asks/hook.rs",
            "crate::control::machines::resident::Here::open",
            "答批准的钩子要开那台的常驻",
            "machines 在 control 开 `public.rs` 那一步",
        ),
        // ── faces：accounts → sessions ──
        (
            "faces/accounts/launch_account_face.rs",
            "crate::control::sessions::launch::launch_account::Facts",
            "起会话挑号的事实住 sessions 的起会话",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/accounts/session_account_face.rs",
            "crate::control::sessions::launch::launch_account",
            "起会话挑号的事实住 sessions 的起会话",
            "起会话用哪个号收进一处那一步",
        ),
        // ── faces：machines → sessions ──
        (
            "faces/machines/diagnostics_face.rs",
            "crate::faces::sessions::record::read_face::DriftReportCmd",
            "漂移账住读记录那份帧面",
            "漂移账挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/machines/diagnostics_face.rs",
            "crate::faces::sessions::record::read_face::drift_hub",
            "漂移账住读记录那份帧面",
            "漂移账挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/machines/diagnostics_face.rs",
            "crate::faces::sessions::record::read_face::machine_names",
            "漂移账住读记录那份帧面",
            "漂移账挪出 `read_face.rs` 那一步",
        ),
        // ── faces：plan → accounts ──
        (
            "faces/plan/plan_ask_face.rs",
            "crate::accounts::launch_account_face::Files",
            "问图开框前挑号",
            "起会话用哪个号收进一处那一步",
        ),
        // ── faces：sessions → accounts · machines ──
        (
            "faces/sessions/history/history_face.rs",
            "crate::faces::accounts::login_face::manual_here",
            "需手动列表要登录那几条",
            "accounts 在 faces 开 `public.rs` 那一步",
        ),
        (
            "faces/sessions/launch/profiles_face.rs",
            "crate::faces::accounts::launch_account_face::list_at",
            "起会话挑号",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/launch/session_batch_face.rs",
            "crate::faces::accounts::launch_account_face",
            "起一组会话挑号",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/launch/session_batch_face.rs",
            "crate::faces::accounts::launch_account_face::host_of",
            "起一组会话挑号",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/launch/session_batch_face.rs",
            "crate::faces::accounts::launch_account_face::with_facts",
            "起一组会话挑号",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/launch/session_open_face.rs",
            "crate::accounts::launch_account_face::Files",
            "起会话挑号",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/launch/session_open_face.rs",
            "crate::accounts::rotation::rotation_edit_face::forget_preset_with",
            "起会话时记 · 忘这条会话的轮换预设",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/launch/session_open_face.rs",
            "crate::accounts::rotation::rotation_edit_face::preset_with",
            "起会话时记 · 忘这条会话的轮换预设",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/launch/session_open_face.rs",
            "crate::accounts::rotation::rotation_face::Ctx::here",
            "起会话按轮换挑号",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/monitor_board_face.rs",
            "crate::control::machines::answer_read_in",
            "监控板问到各台合成一份，经 machines 的读口",
            "machines 在 control 开 `public.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::control::machines::answer_read_in",
            "账号清单问到各台合成一份，经 machines 的读口",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::launch_account_face::list_of",
            "账号清单住读记录那份帧面",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::quota::quota_read::QuotaRead",
            "账号清单住读记录那份帧面，带额度那几格",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::quota::quota_rows::account_line_rows",
            "账号清单住读记录那份帧面，带额度那几格",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::quota::quota_rows::head_five_hour",
            "账号清单住读记录那份帧面，带额度那几格",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::quota::quota_rows::slot_reset",
            "账号清单住读记录那份帧面，带额度那几格",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::quota::quota_rows::stale_tone",
            "账号清单住读记录那份帧面，带额度那几格",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::rotation::rotation_face::Ctx::here",
            "账号清单住读记录那份帧面，带轮换那几格",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/record/read_face.rs",
            "crate::faces::accounts::rotation::rotation_face::quota_read_with",
            "账号清单住读记录那份帧面，带轮换那几格",
            "账号清单挪出 `read_face.rs` 那一步",
        ),
        (
            "faces/sessions/session_commands_face.rs",
            "crate::accounts::launch_account_face::last_of",
            "斜杠命令照会话用的号列",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/session_commands_face.rs",
            "crate::accounts::launch_account_face::list_of",
            "斜杠命令照会话用的号列",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/session_self_face.rs",
            "crate::control::machines::resident::groups_via_resident",
            "agent 自问在哪几组，组照各台常驻问",
            "machines 在 control 开 `public.rs` 那一步",
        ),
        (
            "faces/sessions/session_set_face.rs",
            "crate::accounts::launch_account_face::Files",
            "补足一组会话要挑号",
            "起会话用哪个号收进一处那一步",
        ),
        (
            "faces/sessions/terminals/status_line_face.rs",
            "crate::faces::accounts::launch_account_face::list_of",
            "状态栏带这条会话的号与额度",
            "accounts 在 faces 开 `public.rs` 那一步",
        ),
        (
            "faces/sessions/terminals/status_line_face.rs",
            "crate::faces::accounts::rotation::rotation_face::Ctx::here",
            "状态栏带这条会话的号与额度",
            "accounts 在 faces 开 `public.rs` 那一步",
        ),
        (
            "faces/sessions/terminals/status_line_face.rs",
            "crate::faces::accounts::rotation::rotation_face::quota_read_with",
            "状态栏带这条会话的号与额度",
            "accounts 在 faces 开 `public.rs` 那一步",
        ),
    ];

    let features: BTreeSet<&str> = crate::stream::inbound::registry::FEATURES
        .iter()
        .map(|f| f.name)
        .collect();
    let multi = multi_packages();
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
    // 判法自己：越过的认得出，经 public 的、自己功能里的、点到整包功能的不算。
    assert!(crosses(
        "faces",
        &s(&["plan", "plan_face", "x"]),
        "sessions",
        "plan",
        multi
    ));
    assert!(crosses(
        "control",
        &s(&["machines", "resident"]),
        "bus",
        "machines",
        multi
    ));
    assert!(!crosses(
        "faces",
        &s(&["plan", "public", "x"]),
        "sessions",
        "plan",
        multi
    ));
    assert!(!crosses(
        "faces",
        &s(&["plan", "plan_face"]),
        "plan",
        "plan",
        multi
    ));
    assert!(!crosses(
        "history",
        &s(&["session_queue"]),
        "plan",
        "sessions",
        multi
    ));

    let (got, via_public) = measured(&features);
    let have: BTreeSet<(String, String)> = got.keys().cloned().collect();
    let want: BTreeSet<(String, String)> = REGISTERED
        .iter()
        .map(|(f, c, ..)| ((*f).to_string(), (*c).to_string()))
        .collect();
    let listed: Vec<String> = got
        .iter()
        .map(|((f, c), e)| format!("{f}：{c}（{e}）"))
        .collect();
    assert_eq!(
        have,
        want,
        "\n越过对方公开面的点名与 `REGISTERED` 对不上（量到的在下面）：\n  多出来的 = 点名了别的功能的内部，改经 `<包>/<功能>/public.rs` 转出再引；\n  \
         少了的 = 那一处已经不在了，删那一行、`PAST_PUBLIC_CAP` 跟着调低。\n  {}",
        listed.join("\n  ")
    );
    // 反空真：同一个量法认得出经 `public` 的那几处（不然「零处越过」与「量法瞎了」一个样）；
    // 按文件数，至少两份（全名 `crate::faces::<g>::public` 与包内短写 `crate::<g>::public` 各有一份）。
    assert!(
        via_public.len() >= 2,
        "经 `public` 的跨功能点名只在 {via_public:?} 量到 —— 量法瞎了"
    );
    assert_eq!(REGISTERED.len(), want.len(), "`REGISTERED` 里有重复的行");
    assert_eq!(
        REGISTERED.len(),
        PAST_PUBLIC_CAP,
        "欠账条数要 == `PAST_PUBLIC_CAP`：收掉一条就把上限跟着调低（上限对着与 main 的分叉点只许变小，\
         判在 `tests/common/guard-core/exit_debt_base_tests.rs`）"
    );
    let blank = blank_reasons(
        REGISTERED
            .iter()
            .map(|(f, c, why, when)| (format!("{f} {c}"), vec![*why, *when])),
    );
    assert!(
        blank.is_empty(),
        "`REGISTERED` 这几行的理由或哪一步收空着：{blank:?}"
    );
}

/// ★ **`public.rs` 只有转出行**：多功能包里每个功能文件夹的 `public.rs` 剥了注释 · 串 · 属性只剩 `pub(crate) use …;` / `pub use …;`。
#[test]
fn public_files_only_reexport() {
    assert!(only_reexports(
        "//! 头注\npub(crate) use super::a::b; // 说明\n#[doc = \"x;\"]\npub use super::c::{d, e};"
    ));
    assert!(!only_reexports(
        "pub(crate) use super::a::b;\npub fn x() {}"
    ));
    assert!(!only_reexports("use super::a::b;"));
    assert!(!only_reexports(
        "pub(crate) use super::a::b;\nconst N: usize = 1;"
    ));
    assert!(!only_reexports("pub(crate) use super::record::*;"));
    assert!(!only_reexports("pub(crate) use super::record;"));
    assert!(!only_reexports("pub usex super::a::b;"));

    let root = guard_core::addr::backend_src_root();
    let mut seen = 0;
    let mut bad = Vec::new();
    for layer in multi_packages() {
        for (p, raw) in guard_core::scan_tree!(&root.join(layer), &["rs"]) {
            let rel = guard_core::module_address(&root, &p);
            let segs: Vec<&str> = rel.split('/').collect();
            // 写成文件夹的 `public/` 底下能住实现 ⇒ 整份记坏。
            if segs.len() > 3 && segs[2] == PUBLIC {
                bad.push(rel);
                continue;
            }
            if segs.len() != 3 || segs[2] != format!("{PUBLIC}.rs") {
                continue;
            }
            seen += 1;
            if !only_reexports(&raw) {
                bad.push(rel);
            }
        }
    }
    assert!(seen >= 2, "功能的 `public.rs` 只量到 {seen} 份 —— 量法瞎了");
    assert!(
        bad.is_empty(),
        "这几份 `public.rs` 里有转出行以外的东西（实现住功能自己的文件，这里只转出）：{bad:?}"
    );
}
