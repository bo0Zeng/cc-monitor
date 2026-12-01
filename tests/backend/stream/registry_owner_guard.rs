//! ★ **登记文件点名的实现只住自己那个功能**：后端 `registry/<f>.rs` 里每一条 `crate::…` / `backend_<包>::…` 路径链
//! （命令的 typed 类型 · 只命令行子命令的处理函数 · skill · 成品的样本函数 · 上限常量 · `use` 那一行都是链）
//! 点到的模块只许归 f 自己；登记用语（[`VOCABULARY`]：登记处就是用它写的）不算点名实现。
//! 点到别的功能、或点到公共位置的，是还没收的欠账，登在表 `REGISTERED`（测试函数体里）：
//! 与量到的两向相等、条数 == [`REGISTRY_DEBT_CAP`]、理由与哪一步收不许空；上限对着与 main 的分叉点只许变小（`tests/common/guard-core/exit_debt_base_tests.rs` 的 `CEILINGS`；分叉点上还没有这份文件时没有可比的基线，过）。
//!
//! 一段模块路径归哪个功能只经 [`feature_of_file`]（它读 `tests/test-support/feature-packages.json` 那一份，功能边判据与界面同读它）：
//! 「模块即文件夹」，包名后面的各段用斜杠接起来、末尾补一段 `mod.rs` 当住址再问它；主包里引别的包用的名字与包的目录名相同（`use backend_faces as faces;` …）。
//! 分组引（`crate::{…}` · `crate::control::{…}`）只认到花括号前那一截：那一截归不到 f 就照样报出来，所以在功能以上那一层分组的引法过不了。
//!
//! ⚠ 买不到（如实）：`super::` 起头的与短名经 `use` 引进来的只认 `use` 那一行；
//! 主包经 `use backend_<包>::<子模块>;` 单引进来的子模块（如 `lineage`）折不回它的包、按公共算 ⇒ 多报一条（红），不会漏；
//! 经 `pub use` 转出到 f 自己文件夹里的别功能类型看不见（判的是路径写在哪，不追转出）；
//! 判的是「点名了谁」，不判那个类型是不是真的命令本体（一条命令的本体拆在几处的，只看登记行点到的那一处）。

use std::collections::{BTreeMap, BTreeSet};

use crate::stream::inbound::feature_edges_guard::feature_of_file;

/// 登记用语：登记处写登记行用的形状与主题表（`wire::spec` · `wire::Topic`），点到它们不是点名实现。
const VOCABULARY: &[&str] = &["crate::wire::spec", "crate::wire::Topic"];

/// 欠账条数的上限：== 条数（收掉一条就跟着调低）；对着与 main 的分叉点只许变小（`exit_debt_base_tests.rs`）。
const REGISTRY_DEBT_CAP: usize = 22;

/// 登记处住在 `src/backend/` 底下的哪一层。
const REGISTRY_DIR: &str = "stream/inbound/registry";

/// 一段代码里每一条以 `crate` 或 `backend_<包>` 打头、后面跟 `::` 的链（前面不是标识符或 `:`），按出现先后；
/// 每条连头上那一段。后面紧跟 `::{` 的分组引只取到花括号前（`crate::{…}` 就只剩 `crate` 一段）。
fn crate_chains(code: &str) -> Vec<Vec<String>> {
    let b = code.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start_ok = (b[i].is_ascii_alphabetic() || b[i] == b'_')
            && (i == 0 || !(ident(b[i - 1]) || b[i - 1] == b':'));
        if !start_ok {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && ident(b[j]) {
            j += 1;
        }
        let head = &code[i..j];
        let followed = b.get(j) == Some(&b':') && b.get(j + 1) == Some(&b':');
        if !(followed && (head == "crate" || head.starts_with("backend_"))) {
            i = j;
            continue;
        }
        let mut segs = vec![head.to_string()];
        while b.get(j) == Some(&b':')
            && b.get(j + 1) == Some(&b':')
            && b.get(j + 2)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
        {
            let s = j + 2;
            j = s;
            while j < b.len() && ident(b[j]) {
                j += 1;
            }
            segs.push(code[s..j].to_string());
        }
        out.push(segs);
        i = j;
    }
    out
}

/// 一条链点到的模块归哪个功能；公共 ⇒ `None`。`backend_<包>` 打头的折回 `<包>` 那个目录。
fn owner_of(chain: &[String], features: &BTreeSet<&str>) -> Option<String> {
    let mut path: Vec<&str> = chain[1..].iter().map(String::as_str).collect();
    if let Some(pkg) = chain[0].strip_prefix("backend_") {
        path.insert(0, pkg);
    }
    path.push("mod.rs");
    feature_of_file(&path.join("/"), features)
}

/// 这条链是不是登记用语。
fn vocabulary(chain: &str) -> bool {
    VOCABULARY
        .iter()
        .any(|v| chain == *v || chain.starts_with(&format!("{v}::")))
}

/// 盘上量到的：`(登在, 路径链)` ⇒ 点到的归谁（「公共」或功能名）；另交七份里一共量到几条链。
fn measured(features: &BTreeSet<&str>) -> (BTreeMap<(String, String), String>, usize) {
    let root = guard_core::addr::backend_src_root().join(REGISTRY_DIR);
    let mut out = BTreeMap::new();
    let mut seen = 0;
    for f in features {
        let raw = std::fs::read_to_string(root.join(format!("{f}.rs")))
            .unwrap_or_else(|e| panic!("读不动 registry/{f}.rs：{e}"));
        let code = guard_core::code_only(&guard_core::production_code(&raw));
        for c in crate_chains(&code) {
            seen += 1;
            let chain = c.join("::");
            if vocabulary(&chain) {
                continue;
            }
            let owner = owner_of(&c, features);
            if owner.as_deref() != Some(*f) {
                out.insert(
                    ((*f).to_string(), chain),
                    owner.unwrap_or_else(|| "公共".to_string()),
                );
            }
        }
    }
    (out, seen)
}

/// 登在别的功能、或实现住公共位置的登记行（欠账）：`(登在, 路径链, 理由, 哪一步收)`，后两栏不许空。只许删行。
const REGISTERED: &[(&str, &str, &str, &str)] = &[
    // ── sessions 那一份 ──
    (
        "sessions",
        "crate::wire::conn::Cancel",
        "撤一条请求是连接级的，不属哪个功能，本体住帧面零件",
        "连接级命令另立一份不归功能的登记那一步",
    ),
    (
        "sessions",
        "crate::wire::conn::Ping",
        "探活是连接级的，不属哪个功能，本体住帧面零件",
        "连接级命令另立一份不归功能的登记那一步",
    ),
    (
        "sessions",
        "crate::wire::conn::StreamWatch",
        "订流是连接级的，不属哪个功能，本体住帧面零件",
        "连接级命令另立一份不归功能的登记那一步",
    ),
    (
        "sessions",
        "crate::stream::resync_face::ResyncCmd",
        "重报住入口那一层（公共欠账 `stream/resync_face.rs`）",
        "挪进 `faces/sessions/` 那一步",
    ),
    (
        "sessions",
        "crate::faces::feature_face::TasksListCmd",
        "任务列表的帧面住 faces 根上（公共欠账 `faces/feature_face.rs`）",
        "挪进 `faces/sessions/` 那一步",
    ),
    (
        "sessions",
        "crate::faces::feature_face::SessionTerminals",
        "会话的终端列表帧面住 faces 根上（公共欠账 `faces/feature_face.rs`）",
        "挪进 `faces/sessions/` 那一步",
    ),
    (
        "sessions",
        "crate::dial::terminal::TerminalSsh",
        "开 ssh 终端那一行住拨号包（machines）",
        "开终端那一行与拨号拆开、挪进 sessions/terminals 那一步",
    ),
    // ── accounts 那一份 ──
    (
        "accounts",
        "crate::faces::sessions::record::read_face::AccountsListCmd",
        "账号清单住改版前整份搬来的 `read_face.rs`",
        "拆 `read_face.rs` 那一步",
    ),
    (
        "accounts",
        "crate::faces::sessions::record::read_face::MachineInterrupts",
        "「停一台会打断什么」住整份搬来的 `read_face.rs`",
        "拆 `read_face.rs` 那一步",
    ),
    // ── machines 那一份 ──
    (
        "machines",
        "crate::faces::sessions::launch::profiles_face::CcmPrint",
        "别名预览出现在机器设置页，与 `ccm --print` 同一个计划函数，帧面住 sessions/launch",
        "`ccm` 那一族定归属那一步",
    ),
    (
        "machines",
        "crate::control::sessions::launch::ccm::CcmProbe",
        "这台的 `ccm` 出现在机器设置页，本体住起会话那一块",
        "`ccm` 那一族定归属那一步",
    ),
    (
        "machines",
        "crate::control::sessions::launch::ccm::user_path::CcmUserPath",
        "`ccm` 进用户 PATH 出现在机器设置页，本体住起会话那一块",
        "`ccm` 那一族定归属那一步",
    ),
    (
        "machines",
        "crate::control::sessions::launch::exit_policy::ExitPolicyRead",
        "退出时会话怎么办出现在机器设置页，本体住起会话那一块",
        "登记行挪进 `registry/sessions.rs` 那一步",
    ),
    (
        "machines",
        "crate::control::sessions::launch::exit_policy::ExitPolicySetCmd",
        "退出时会话怎么办出现在机器设置页，本体住起会话那一块",
        "登记行挪进 `registry/sessions.rs` 那一步",
    ),
    (
        "machines",
        "crate::faces::sessions::terminals::status_line_face::StatusLinePreviewCmd",
        "状态栏预览出现在机器设置页，本体住终端那一块",
        "登记行挪进 `registry/sessions.rs` 那一步",
    ),
    (
        "machines",
        "crate::faces::sessions::record::read_face::DriftReportCmd",
        "漂移账住整份搬来的 `read_face.rs`",
        "拆 `read_face.rs` 那一步",
    ),
    (
        "machines",
        "crate::faces::sessions::record::read_face::BackendLog",
        "后端日志尾住整份搬来的 `read_face.rs`",
        "拆 `read_face.rs` 那一步",
    ),
    (
        "machines",
        "crate::control::machine_state::MachineReadCmd",
        "机器那一格住 control 根上（公共欠账 `control/machine_state.rs`）",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
    (
        "machines",
        "crate::control::feeds::MachineWake",
        "叫醒住 control 根上的常驻流（公共欠账 `control/feeds.rs`）",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
    (
        "machines",
        "crate::control::feeds::MachineStop",
        "停一台住 control 根上的常驻流（公共欠账 `control/feeds.rs`）",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
    (
        "machines",
        "crate::control::machine_prefs::PrefsRead",
        "各台偏好住 control 根上",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
    (
        "machines",
        "crate::control::machine_prefs::PrefsSetCmd",
        "各台偏好住 control 根上",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
];

/// 欠账表里沾到可选插件的那几行，一行一句：登在可选插件名下的，或点到的实现归可选插件的（档照 `tier_of`，不写名字）。
/// 可选插件要能整个关掉：它登的点名别处、别处的实现指着它，关了都会断。
fn optional_debts(
    rows: &[(&str, &str, &str, &str)],
    features: &BTreeSet<&str>,
    tier_of: &dyn Fn(&str) -> Option<crate::wire::spec::Tier>,
) -> Vec<String> {
    use crate::wire::spec::Tier;
    let optional = |n: &str| tier_of(n) == Some(Tier::Optional);
    rows.iter()
        .filter_map(|(f, c, ..)| {
            let chain: Vec<String> = c.split("::").map(str::to_string).collect();
            let owner = owner_of(&chain, features);
            if optional(f) {
                Some(format!("登在可选插件 {f} 名下：{c}"))
            } else if let Some(o) = owner.filter(|o| optional(o)) {
                Some(format!("registry/{f}.rs 点到可选插件 {o} 的实现：{c}"))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn optional_plugins_have_no_registry_debt() {
    use crate::wire::spec::Tier;
    let features: BTreeSet<&str> = crate::stream::inbound::registry::FEATURES
        .iter()
        .map(|f| f.name)
        .collect();
    let real = |n: &str| {
        crate::stream::inbound::registry::FEATURES
            .iter()
            .find(|f| f.name == n)
            .map(|f| f.tier)
    };
    // 反空真：编进来的里至少有一个可选插件，不然这一条恒绿。
    assert!(
        features.iter().any(|n| real(n) == Some(Tier::Optional)),
        "编进来的插件里一个可选的都没有：这一条判不出东西"
    );
    let bad = optional_debts(REGISTERED, &features, &real);
    assert!(
        bad.is_empty(),
        "\n可选插件名下或指向它的登记欠账要为零（关掉它时这几行会断）：挪登记行进实现所属那一份、或把实现挪进来：\n  {}",
        bad.join("\n  ")
    );

    // 正控：合成的可选插件 `toy`（借 files 的文件夹当它的实现落点）。登在它名下的 · 内核点到它的，各判得出；内核之间的不算。
    let mut fs = features.clone();
    fs.insert("toy");
    let synth = |n: &str| match n {
        "toy" | "files" => Some(Tier::Optional),
        _ => real(n),
    };
    let rows: &[(&str, &str, &str, &str)] = &[
        ("toy", "crate::faces::sessions::X", "", ""),
        ("sessions", "crate::faces::files::Y", "", ""),
        ("sessions", "crate::faces::machines::Z", "", ""),
    ];
    assert_eq!(
        optional_debts(rows, &fs, &synth),
        vec![
            "登在可选插件 toy 名下：crate::faces::sessions::X".to_string(),
            "registry/sessions.rs 点到可选插件 files 的实现：crate::faces::files::Y".to_string(),
        ]
    );
}

#[test]
fn registry_files_name_only_their_own_feature() {
    let features: BTreeSet<&str> = crate::stream::inbound::registry::FEATURES
        .iter()
        .map(|f| f.name)
        .collect();
    let chain = |s: &str| s.split("::").map(str::to_string).collect::<Vec<_>>();
    // 反空真：同一个认法在合成链上各认对一回（功能文件夹 · 整包 · 整包里的公共那一份 · 多功能包根上的公共 · 别的包）。
    assert_eq!(
        owner_of(&chain("crate::faces::sessions::launch::X"), &features).as_deref(),
        Some("sessions")
    );
    assert_eq!(
        owner_of(&chain("crate::faces::sessions"), &features).as_deref(),
        Some("sessions")
    );
    assert_eq!(
        owner_of(&chain("crate::history::live_table::f"), &features).as_deref(),
        Some("sessions")
    );
    assert_eq!(
        owner_of(&chain("crate::dial::remote_ask::X"), &features),
        None
    );
    assert_eq!(
        owner_of(&chain("crate::faces::feature_face::X"), &features),
        None
    );
    assert_eq!(owner_of(&chain("crate::wire::conn::Ping"), &features), None);
    assert_eq!(
        crate_chains(
            "x::<crate::a::B>(); y::crate::c; super::crate_x::d; pub(crate) fn e(); \
             use crate::{f::G}; use crate::h::{i, j}; backend_faces::files::K; xbackend_l::m;"
        ),
        vec![
            chain("crate::a::B"),
            chain("crate"),
            chain("crate::h"),
            chain("backend_faces::files::K"),
        ]
    );
    assert_eq!(
        owner_of(&chain("backend_faces::files::K"), &features).as_deref(),
        Some("files")
    );
    assert_eq!(owner_of(&chain("crate"), &features), None);
    assert!(vocabulary("crate::wire::spec") && vocabulary("crate::wire::Topic"));
    assert!(!vocabulary("crate::wire::conn::Ping") && !vocabulary("crate::wire::Topics"));

    let (got, seen) = measured(&features);
    assert!(
        seen >= 100,
        "七份登记文件里只量到 {seen} 条 `crate::` 链 —— 量法瞎了"
    );
    let have: BTreeSet<(String, String)> = got.keys().cloned().collect();
    let want: BTreeSet<(String, String)> = REGISTERED
        .iter()
        .map(|(f, c, ..)| ((*f).to_string(), (*c).to_string()))
        .collect();
    let extra: Vec<String> = got
        .iter()
        .filter(|(k, _)| !want.contains(*k))
        .map(|((f, c), o)| format!("registry/{f}.rs → {c}（归 {o}）"))
        .collect();
    let gone: Vec<String> = want
        .difference(&have)
        .map(|(f, c)| format!("registry/{f}.rs → {c}"))
        .collect();
    assert_eq!(
        (extra.len(), gone.len()),
        (0, 0),
        "\n登记点名的实现与 `REGISTERED` 对不上：\n多出来的（登在这个功能、实现却在别处）：挪登记行进实现所属那一份、或把实现挪进来，\
         一时收不了就登一行带理由与哪一步收：\n  {}\n已经不在了的：删那一行、`REGISTRY_DEBT_CAP` 跟着调低：\n  {}",
        extra.join("\n  "),
        gone.join("\n  ")
    );
    assert_eq!(REGISTERED.len(), want.len(), "`REGISTERED` 里有重复的行");
    assert_eq!(
        REGISTERED.len(),
        REGISTRY_DEBT_CAP,
        "欠账条数要 == `REGISTRY_DEBT_CAP`：收掉一条就把上限跟着调低（上限对着与 main 的分叉点只许变小，\
         判在 `tests/common/guard-core/exit_debt_base_tests.rs`）"
    );
    let blank: Vec<String> = REGISTERED
        .iter()
        .filter(|(.., why, when)| why.trim().is_empty() || when.trim().is_empty())
        .map(|(f, c, ..)| format!("{f} → {c}"))
        .collect();
    assert!(
        blank.is_empty(),
        "`REGISTERED` 这几行的理由或哪一步收空着：{blank:?}"
    );
}
