//! ★ **功能之间的边都登在清单的 `needs` 里**：后端生产源码里一个功能点名另一个功能的地方，量出来的每条 `(from, to)`
//! 都在登记处 `FEATURES` 里 from 那一个的 `needs` 里（[`unlisted_edges`]）；清单本身：`needs` 里的名字都在全集里、
//! 内核不 needs 可选、可选之间不成环（[`needs_faults`]）。
//!
//! 三端（这里 · 界面 `feature-edges.vitest.ts` · 手机 `FeatureEdgesTest.kt`）只判「量到的 ⊆ needs」：`needs` 至少包含三端量到的边，
//! 三份判据各跑在 cargo · vitest · gradle 里，没有一处看得见全部，「登了没量到」不判——多登只会让 `features-set` 多拒。
//!
//! 每份文件归哪个功能（照各功能在每一层的落点；两张表只住 [`PACKAGES_TABLE`]，界面那一侧读同一份）：
//! - 多功能包（表里 `folders` 落在 `src/backend/` 的那几层）：功能文件夹 `<层>/<功能>/…` 归那个功能，根上的是公共；
//! - 登记处 `registry/<功能>.rs` 归那个功能；
//! - 整包归一个功能的（表里 `packages`），`null` 的那一份是公共；
//! - 别的（platform · common · wire · agents · plugin · stream 的分派 / 信封 / 写帧 …）是公共，不算起点、也不算终点。
//!
//! 人群是 `src/backend/` 底下全部生产 `.rs`，二进制入口 `main.rs` 也在里面（它是公共的，点了功能就登欠账）。
//!
//! 「点名」认这几种路径的起头：`crate::…`（照那个包自己的模块 / `extern crate self` 的名 / 包根引进来的别的包认）·
//! `backend_<包>::…` · 包根或本文件里 `use backend_<包> as <名>` 引进来的 `<名>::…`（本文件或同目录有同名子模块的不算）。
//!
//! ⚠ 买不到（如实）：只认路径链的头几段，`use crate::{a, b}` 这种在包根那一层就分组的写法认不出；量的是剥了注释的生产段，
//! 字符串字面量没剥（字面量里写着 `<包>::…` 也算一处，量多不量少）；
//! 宏展开出来的路径、经 trait 对象 / 函数指针递进来的调用看不见。Rust 这一侧本条只判量到的边 ⊆ `needs` 与清单的形状；
//! 多功能包（faces · control 等七个功能共住一个包，`pub(crate)` 对整包开着）里越过对方公开面 `public.rs` 的点名，
//! 由 `feature_public_guard.rs` 照本条的 [`named`] 判。

use std::collections::{BTreeMap, BTreeSet};

/// 「文件属哪个功能」那两张表只住一份：`tests/test-support/feature-packages.json`（界面那一侧 `feature-of.ts` 读同一份）。
const PACKAGES_TABLE: &str = "tests/test-support/feature-packages.json";

/// 那份表里后端这一侧用得上的（住址都相对 `src/backend/`）。
struct Packages {
    /// 多功能包：底下按功能分文件夹（`control` · `faces`）。
    multi: Vec<String>,
    /// 整包归一个功能的包（目录名 ⇒ 功能）。
    whole: Vec<(String, String)>,
    /// 整包里那一份是公共的（去掉 `.rs` 的住址，如 `dial/remote_ask`）。
    common: Vec<String>,
    /// 登记处那一层（`stream/inbound/registry/`）。
    registry: String,
}

/// 多功能包（住址相对 `src/backend/`，如 `faces`）。
pub(crate) fn multi_packages() -> &'static [String] {
    &packages().multi
}

/// 登记处那一层（住址相对 `src/backend/`）。
pub(crate) fn registry_dir() -> &'static str {
    &packages().registry
}

/// 照 [`PACKAGES_TABLE`] 读一次。
fn packages() -> &'static Packages {
    static P: std::sync::OnceLock<Packages> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        let text = std::fs::read_to_string(guard_core::addr::repo_root().join(PACKAGES_TABLE))
            .unwrap_or_else(|e| panic!("读不动 {PACKAGES_TABLE}：{e}"));
        parse_packages(&text)
    })
}

/// 表的正文 ⇒ 后端这一侧（`src/backend/` 以外的条目不归后端，跳过）。
fn parse_packages(text: &str) -> Packages {
    let v: serde_json::Value =
        serde_json::from_str(text).unwrap_or_else(|e| panic!("{PACKAGES_TABLE} 不是 JSON：{e}"));
    const BACKEND: &str = "src/backend/";
    let backend = |path: &str| path.strip_prefix(BACKEND).map(str::to_string);
    let multi = v["folders"]
        .as_array()
        .expect("folders 是数组")
        .iter()
        .filter_map(|f| backend(f.as_str().expect("folders 里是串")))
        .map(|f| f.trim_end_matches('/').to_string())
        .collect();
    let mut whole = Vec::new();
    let mut common = Vec::new();
    for row in v["packages"].as_array().expect("packages 是数组") {
        let prefix = row[0].as_str().expect("packages 每行头一格是串");
        let Some(rel) = backend(prefix) else { continue };
        match row[1].as_str() {
            Some(f) => {
                let dir = rel.trim_end_matches('/');
                assert!(
                    !dir.contains('/'),
                    "{PACKAGES_TABLE}：后端整包那一行 `{prefix}` 不是一个包目录"
                );
                whole.push((dir.to_string(), f.to_string()));
            }
            None => common.push(rel.trim_end_matches(".rs").to_string()),
        }
    }
    let registry = backend(v["registry"].as_str().expect("registry 是串"))
        .expect("registry 在 src/backend/ 底下");
    Packages {
        multi,
        whole,
        common,
        registry,
    }
}

/// 后端拆出去的包（`src/backend/<目录>/Cargo.toml` 在）的根文件：`<目录>/lib.rs` 或 `<目录>/mod.rs`。
fn crate_root_file(root: &std::path::Path, dir: &str) -> Option<std::path::PathBuf> {
    if !root.join(dir).join("Cargo.toml").is_file() {
        return None;
    }
    ["lib.rs", "mod.rs"]
        .into_iter()
        .map(|f| root.join(dir).join(f))
        .find(|p| p.is_file())
}

/// 一个包根里引进来的名字 ⇒ 它是哪个包（目录名）：`use backend_<包> as <名>;` · `extern crate self as <名>;`。
fn aliases(root_src: &str, own: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in root_src.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("extern crate self as ") {
            out.insert(rest.trim_end_matches(';').to_string(), own.to_string());
        } else if let Some(rest) = line.strip_prefix("use backend_") {
            if let Some((pkg, name)) = rest.trim_end_matches(';').split_once(" as ") {
                out.insert(name.trim().to_string(), pkg.trim().to_string());
            }
        }
    }
    out
}

/// 一段生产代码里每一条 `a::b::c` 链（至少两段），按出现先后。
fn chains(src: &str) -> Vec<Vec<String>> {
    let b = src.as_bytes();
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
        let mut segs = Vec::new();
        let mut j = i;
        loop {
            let s = j;
            while j < b.len() && ident(b[j]) {
                j += 1;
            }
            segs.push(src[s..j].to_string());
            if j + 2 < b.len()
                && b[j] == b':'
                && b[j + 1] == b':'
                && (b[j + 2].is_ascii_alphabetic() || b[j + 2] == b'_')
            {
                j += 2;
                continue;
            }
            break;
        }
        if segs.len() > 1 {
            out.push(segs);
        }
        i = j.max(i + 1);
    }
    out
}

/// 一份文件（住址相对 `src/backend/`）归哪个功能；公共 ⇒ `None`。
pub(crate) fn feature_of_file(rel: &str, features: &BTreeSet<&str>) -> Option<String> {
    let p = packages();
    let segs: Vec<&str> = rel.split('/').collect();
    let first = *segs.first()?;
    if p.multi.iter().any(|m| m == first) {
        return (segs.len() > 2 && features.contains(segs[1])).then(|| segs[1].to_string());
    }
    if let Some(f) = rel
        .strip_prefix(p.registry.as_str())
        .and_then(|f| f.strip_suffix(".rs"))
    {
        return features.contains(f).then(|| f.to_string());
    }
    if p.common
        .iter()
        .any(|c| rel == format!("{c}.rs") || rel.starts_with(&format!("{c}/")))
    {
        return None;
    }
    if segs.len() > 1 {
        if let Some((_, f)) = p.whole.iter().find(|(d, _)| d == first) {
            return Some(f.clone());
        }
    }
    None
}

/// 一个包里的一段模块路径落在哪个功能；公共 ⇒ `None`。
fn feature_of_target(pkg: &str, rest: &[String], features: &BTreeSet<&str>) -> Option<String> {
    let p = packages();
    if p.multi.iter().any(|m| m == pkg) {
        return rest
            .first()
            .filter(|f| features.contains(f.as_str()))
            .cloned();
    }
    if rest
        .first()
        .is_some_and(|s| p.common.contains(&format!("{pkg}/{s}")))
    {
        return None;
    }
    p.whole
        .iter()
        .find(|(d, _)| d == pkg)
        .map(|(_, f)| f.clone())
}

/// 盘上量到的跨功能引用：`(from, to)` ⇒ 第一处是哪份文件。
fn measured(features: &BTreeSet<&str>) -> BTreeMap<(String, String), String> {
    let mut out = BTreeMap::new();
    for n in named(features) {
        if let Some(from) = n.from {
            if from != n.to {
                out.entry((from, n.to)).or_insert(n.file);
            }
        }
    }
    out
}

/// 一处点名：哪份文件（住址）· 它归哪个功能（公共 ⇒ `None`）· 点到的功能 · 那一条路径链 ·
/// 点到的包（目录名）与包名后的那几段。
pub(crate) struct Named {
    pub(crate) file: String,
    pub(crate) from: Option<String>,
    pub(crate) to: String,
    pub(crate) chain: String,
    pub(crate) pkg: String,
    pub(crate) rest: Vec<String>,
}

/// 后端生产源码里每一处点名功能的路径链（起点不论是功能还是公共）。
pub(crate) fn named(features: &BTreeSet<&str>) -> Vec<Named> {
    let root = guard_core::addr::backend_src_root();
    let files: Vec<(String, String)> = guard_core::scan_tree!(&root, &["rs"])
        .into_iter()
        .map(|(p, raw)| {
            (
                guard_core::module_address(&root, &p),
                guard_core::production_code(&raw),
            )
        })
        .collect();
    // 各包根引进来的名字（主包的根是 `lib.rs`）。
    let mut alias_of: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (rel, src) in &files {
        let dir = rel.split('/').next().unwrap_or_default();
        if crate_root_file(&root, dir).is_some_and(|p| p == root.join(rel)) {
            alias_of.insert(dir.to_string(), aliases(src, dir));
        } else if rel == "lib.rs" {
            alias_of.insert("main".to_string(), aliases(src, "main"));
        }
    }
    let mut out = Vec::new();
    for (rel, src) in &files {
        let from = feature_of_file(rel, features);
        let dir = rel.split('/').next().unwrap_or_default();
        let own = if crate_root_file(&root, dir).is_some() {
            dir
        } else {
            "main"
        };
        let mut names = alias_of.get(own).cloned().unwrap_or_default();
        names.extend(aliases(src, own));
        let here = std::path::Path::new(rel)
            .parent()
            .map(|p| root.join(p))
            .unwrap_or_else(|| root.clone());
        let child = |name: &str| {
            src.contains(&format!("mod {name};"))
                || here.join(format!("{name}.rs")).is_file()
                || here.join(name).join("mod.rs").is_file()
        };
        for c in chains(src) {
            let target = match c[0].as_str() {
                "crate" => {
                    let head = &c[1];
                    if own == "main" {
                        names.get(head).map(|pkg| (pkg.clone(), c[2..].to_vec()))
                    } else if names.get(head).is_some_and(|p| p == own) {
                        Some((own.to_string(), c[2..].to_vec()))
                    } else if root.join(own).join(format!("{head}.rs")).is_file()
                        || root.join(own).join(head).join("mod.rs").is_file()
                    {
                        Some((own.to_string(), c[1..].to_vec()))
                    } else {
                        names.get(head).map(|pkg| (pkg.clone(), c[2..].to_vec()))
                    }
                }
                h if h.starts_with("backend_") => {
                    Some((h["backend_".len()..].to_string(), c[1..].to_vec()))
                }
                h if names.contains_key(h) && !child(h) => {
                    names.get(h).map(|pkg| (pkg.clone(), c[1..].to_vec()))
                }
                _ => None,
            };
            let Some((pkg, rest)) = target else { continue };
            let Some(to) = feature_of_target(&pkg, &rest, features) else {
                continue;
            };
            out.push(Named {
                file: rel.clone(),
                from: from.clone(),
                to,
                chain: c.join("::"),
                pkg,
                rest,
            });
        }
    }
    out
}

#[test]
fn the_edges_between_features_are_listed_in_needs() {
    let features: BTreeSet<&str> = super::registry::FEATURES.iter().map(|f| f.name).collect();
    // 反空真：量法认得出一条写在合成文本里的跨功能引用（不然「量到零条」与「量法瞎了」一个样）。
    assert_eq!(
        feature_of_target("faces", &["accounts".into(), "x".into()], &features).as_deref(),
        Some("accounts")
    );
    assert_eq!(
        feature_of_file("faces/plan/plan_face.rs", &features).as_deref(),
        Some("plan")
    );
    assert_eq!(feature_of_file("faces/project.rs", &features), None);
    assert!(
        chains("let a = crate::faces::accounts::rotation::x();").contains(&vec![
            "crate".into(),
            "faces".into(),
            "accounts".into(),
            "rotation".into(),
            "x".into()
        ])
    );

    let got = measured(&features);
    assert!(!got.is_empty(), "量到的跨功能边一条都没有：量法坏了");
    let needs: BTreeMap<&str, &[&str]> = super::registry::FEATURES
        .iter()
        .map(|f| (f.name, f.needs))
        .collect();
    let bad = unlisted_edges(&got, &needs);
    assert!(
        bad.is_empty(),
        "\n这几条功能之间的边没登进 from 那一个的 `needs`（登记处 `registry/<功能>.rs`）：登上，或者拆掉。\n  {}",
        bad.join("\n  ")
    );
}

#[test]
fn unlisted_edges_reports_only_what_needs_lacks() {
    let got: BTreeMap<(String, String), String> = [
        (
            ("plan".to_string(), "sessions".to_string()),
            "a.rs".to_string(),
        ),
        (("bus".to_string(), "plan".to_string()), "b.rs".to_string()),
    ]
    .into_iter()
    .collect();
    let some: BTreeMap<&str, &[&str]> = [("plan", &["sessions"][..]), ("bus", &[][..])]
        .into_iter()
        .collect();
    assert_eq!(
        unlisted_edges(&got, &some),
        vec!["(bus → plan) 头一处 b.rs".to_string()]
    );
    let all: BTreeMap<&str, &[&str]> = [("plan", &["sessions"][..]), ("bus", &["plan"][..])]
        .into_iter()
        .collect();
    assert!(unlisted_edges(&got, &all).is_empty());
}

#[test]
fn the_registry_needs_are_well_formed() {
    let rows: Vec<(&str, crate::wire::spec::Tier, &[&str])> = super::registry::FEATURES
        .iter()
        .map(|f| (f.name, f.tier, f.needs))
        .collect();
    assert_eq!(needs_faults(&rows), Vec::<String>::new());
}

#[test]
fn needs_faults_spots_unknown_names_core_on_optional_and_optional_cycles() {
    use crate::wire::spec::Tier::{Core, Optional};
    // 内核之间成环不算；可选 needs 内核不算。
    let ok: &[(&str, _, &[&str])] = &[
        ("a", Core, &["b"]),
        ("b", Core, &["a"]),
        ("x", Optional, &["a"]),
    ];
    assert_eq!(needs_faults(ok), Vec::<String>::new());
    let unknown: &[(&str, _, &[&str])] = &[("a", Core, &["nope"])];
    let e = needs_faults(unknown);
    assert!(e.len() == 1 && e[0].contains("nope"), "{e:?}");
    let core_on_opt: &[(&str, _, &[&str])] = &[("a", Core, &["x"]), ("x", Optional, &[])];
    let e = needs_faults(core_on_opt);
    assert!(e.len() == 1 && e[0].contains("a → x"), "{e:?}");
    let cycle: &[(&str, _, &[&str])] = &[
        ("x", Optional, &["y"]),
        ("y", Optional, &["z"]),
        ("z", Optional, &["x"]),
        ("w", Optional, &["x"]),
    ];
    let e = needs_faults(cycle);
    assert!(e.len() == 1 && e[0].ends_with("x · y · z"), "{e:?}");
}

/// 量到的边里不在 from 那一个 `needs` 里的那几条，一条一句「(from → to) 头一处 <文件>」。
fn unlisted_edges(
    got: &BTreeMap<(String, String), String>,
    needs: &BTreeMap<&str, &[&str]>,
) -> Vec<String> {
    got.iter()
        .filter(|((f, t), _)| {
            !needs
                .get(f.as_str())
                .is_some_and(|n| n.contains(&t.as_str()))
        })
        .map(|((f, t), at)| format!("({f} → {t}) 头一处 {at}"))
        .collect()
}

/// 清单（`(名, 档, needs)`）的毛病，一样一句：needs 里的名字不在清单里 · 内核 needs 了可选 · 可选之间成环（一个环一句）。
fn needs_faults(rows: &[(&str, crate::wire::spec::Tier, &[&str])]) -> Vec<String> {
    use crate::wire::spec::Tier;
    let tier: BTreeMap<&str, Tier> = rows.iter().map(|(n, t, _)| (*n, *t)).collect();
    let mut out = Vec::new();
    for (n, t, needs) in rows {
        for g in *needs {
            match tier.get(g) {
                None => out.push(format!("{n} 的 needs 里有清单里没有的「{g}」")),
                Some(Tier::Optional) if *t == Tier::Core => {
                    out.push(format!("内核 needs 了可选：{n} → {g}"))
                }
                _ => {}
            }
        }
    }
    // 只看可选之间的边：两两互相够得着的归一个环（强连通），一个环报一句，列环上的名字。
    let opt: BTreeMap<&str, Vec<&str>> = rows
        .iter()
        .filter(|(_, t, _)| *t == Tier::Optional)
        .map(|(n, _, needs)| {
            let to = needs
                .iter()
                .copied()
                .filter(|g| tier.get(g) == Some(&Tier::Optional))
                .collect();
            (*n, to)
        })
        .collect();
    let reach = |from: &str| -> BTreeSet<&str> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<&str> = opt.get(from).cloned().unwrap_or_default();
        while let Some(x) = stack.pop() {
            if seen.insert(x) {
                stack.extend(opt.get(x).cloned().unwrap_or_default());
            }
        }
        seen
    };
    let reached: BTreeMap<&str, BTreeSet<&str>> = opt.keys().map(|n| (*n, reach(n))).collect();
    let mut rings: BTreeSet<BTreeSet<&str>> = BTreeSet::new();
    for (n, r) in &reached {
        if r.contains(n) {
            rings.insert(
                r.iter()
                    .copied()
                    .filter(|m| reached[m].contains(n))
                    .collect(),
            );
        }
    }
    for ring in rings {
        let names: Vec<&str> = ring.into_iter().collect();
        out.push(format!("可选之间成环：{}", names.join(" · ")));
    }
    out
}

/// 登记表里理由那几栏去空白后为空的行（交回行名）：后端欠账表（[`PUBLIC_DEBT`] · `feature_public_guard.rs` 的 `REGISTERED`）都只经它判。
pub(crate) fn blank_reasons<'a>(
    rows: impl IntoIterator<Item = (String, Vec<&'a str>)>,
) -> Vec<String> {
    rows.into_iter()
        .filter(|(_, cols)| cols.iter().any(|c| c.trim().is_empty()))
        .map(|(name, _)| name)
        .collect()
}

#[test]
fn blank_reasons_spots_empty_and_whitespace_only_columns() {
    let rows = vec![
        ("a".to_string(), vec!["有", "有"]),
        ("b".to_string(), vec!["", "有"]),
        ("c".to_string(), vec!["有", " \n\t"]),
    ];
    assert_eq!(blank_reasons(rows), vec!["b".to_string(), "c".to_string()]);
}

/// ★ **多功能包里的功能文件夹 ⊆ 登记处**：多功能包（[`Packages::multi`]）底下每个文件夹的名字都是 `FEATURES` 里的一个功能。
/// 多一个没登的文件夹 ⇒ 红（它不是哪个功能的，就该住根上当公共，或者先登一个功能）。盘上现取；反空真：每一层都量到了文件夹。
#[test]
fn the_feature_folders_of_the_multi_feature_crates_are_registered_features() {
    let root = guard_core::addr::backend_src_root();
    let names: BTreeSet<&str> = super::registry::FEATURES.iter().map(|f| f.name).collect();
    let multi = &packages().multi;
    assert!(
        !multi.is_empty(),
        "{PACKAGES_TABLE} 里一个后端多功能包都没读到"
    );
    let mut folders: BTreeSet<(&str, String)> = BTreeSet::new();
    for layer in multi {
        for (p, _) in guard_core::scan_tree!(&root.join(layer), &["rs"]) {
            let rel = guard_core::module_address(&root, &p);
            let segs: Vec<&str> = rel.split('/').collect();
            if segs.len() > 2 {
                folders.insert((layer.as_str(), segs[1].to_string()));
            }
        }
    }
    for layer in multi {
        assert!(
            folders.iter().any(|(l, _)| l == layer),
            "`{layer}/` 底下一个功能文件夹都没量到 —— 量法瞎了"
        );
    }
    let stray: Vec<String> = folders
        .iter()
        .filter(|(_, f)| !names.contains(f.as_str()))
        .map(|(l, f)| format!("{l}/{f}/"))
        .collect();
    assert!(
        stray.is_empty(),
        "多功能包里有不是登记过的功能的文件夹：{stray:?}（功能名是 {names:?}）"
    );
}

/// 多功能包里许住实现的功能 `mod.rs`（住址 → 为什么）：只有与功能同名、并进功能文件夹的那一份。
const IMPL_MODS: &[(&str, &str)] = &[
    (
        "control/bus/mod.rs",
        "cc-bus 的控制面本体与功能同名，并进了功能文件夹的 mod.rs",
    ),
    (
        "control/machines/mod.rs",
        "机器的控制面本体与功能同名，并进了功能文件夹的 mod.rs",
    ),
    (
        "control/screens/mod.rs",
        "屏那几条命令的本机那一半与功能同名，并进了功能文件夹的 mod.rs（屏本体住整包 `backend-screens`）",
    ),
    (
        "faces/screens/mod.rs",
        "屏那十条的帧面薄壳与功能同名，并进了功能文件夹的 mod.rs",
    ),
];

/// 一份文件剥了注释 · 串 · 属性之后按 `;` 切成的项（空白压成一个空格，末尾的空项去掉）。
/// 功能 `mod.rs` 那条与 `public.rs` 那条（`feature_public_guard.rs`）共用。
pub(crate) fn items_of(raw: &str) -> Vec<String> {
    let code = guard_core::code_only(&guard_core::production_code(raw));
    let b = code.as_bytes();
    let mut kept = String::new();
    let mut i = 0;
    while i < b.len() {
        let attr = b[i] == b'#'
            && (b.get(i + 1) == Some(&b'[')
                || (b.get(i + 1) == Some(&b'!') && b.get(i + 2) == Some(&b'[')));
        if !attr {
            kept.push(b[i] as char);
            i += 1;
            continue;
        }
        let mut depth = 0usize;
        while i < b.len() {
            match b[i] {
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    let rest = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut parts: Vec<String> = rest.split(';').map(|p| p.trim().to_string()).collect();
    if parts.last().is_some_and(String::is_empty) {
        parts.pop();
    }
    parts
}

/// 一份 mod.rs 剥了注释 · 串 · 属性之后，是不是只剩 `[可见性] mod 名;`。
fn only_declares_submodules(raw: &str) -> bool {
    let item = |s: &str| {
        let s = ["pub(crate) ", "pub(super) ", "pub "]
            .iter()
            .find_map(|v| s.strip_prefix(v))
            .unwrap_or(s);
        s.strip_prefix("mod ").is_some_and(|n| {
            let n = n.trim();
            !n.is_empty() && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
    };
    items_of(raw).iter().all(|p| item(p))
}

/// ★ **功能 mod.rs 只声明子模块**：多功能包里每个功能文件夹的 `mod.rs` 剥了注释 · 串 · 属性只剩 `[可见性] mod 名;`；
/// 许住实现的那几份登在 [`IMPL_MODS`]，两向：住了实现没登 ⇒ 红，登了却只剩声明 ⇒ 红。
#[test]
fn feature_mod_files_only_declare_submodules() {
    assert!(only_declares_submodules(
        "//! 头注\npub mod a; // 说明\n#[expect(clippy::x, reason = \"y]\")]\npub(crate) mod b;\nmod c;"
    ));
    assert!(!only_declares_submodules("pub mod a;\nuse x::y;"));
    assert!(!only_declares_submodules("pub mod a;\nfn f() {}"));
    assert!(!only_declares_submodules("pub mod a {\n}"));

    let root = guard_core::addr::backend_src_root();
    let mut seen = 0;
    let mut has_impl = BTreeSet::new();
    for layer in &packages().multi {
        for (p, raw) in guard_core::scan_tree!(&root.join(layer), &["rs"]) {
            let rel = guard_core::module_address(&root, &p);
            let segs: Vec<&str> = rel.split('/').collect();
            if segs.len() != 3 || segs[2] != "mod.rs" {
                continue;
            }
            seen += 1;
            if !only_declares_submodules(&raw) {
                has_impl.insert(rel);
            }
        }
    }
    assert!(seen >= 7, "功能 mod.rs 只量到 {seen} 份 —— 量法瞎了");
    let want: BTreeSet<String> = IMPL_MODS.iter().map(|(f, _)| (*f).to_string()).collect();
    assert_eq!(
        has_impl, want,
        "\n功能 mod.rs 里住了实现的与 `IMPL_MODS` 对不上：\n  多出来的 = 实现挪进子模块，mod.rs 只声明；\n  \
         少了的 = 那份已经只剩声明了，删那一行。"
    );
}

/// 公共文件里还点名功能的那几份（欠账）：`(住址, 理由, 哪一步收)`，后两栏不许空。与量到的文件集两向相等，只许删行。
const PUBLIC_DEBT: &[(&str, &str, &str)] = &[
    (
        "control/feeds.rs",
        "常驻流接各台走 machines 的拨号（`dial::probe`）",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
    (
        "control/machine_state.rs",
        "机器那一格读拨号的转发账（`dial::links`）",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
    (
        "dial/remote_ask.rs",
        "问远端那一跳住拨号包里，用拨号本体（`dial::DialRequest`）",
        "「在哪台」的钥匙与拨号分开那一步",
    ),
    (
        "faces/feature_face.rs",
        "任务列表 · 会话的终端的帧面住 faces 根上（引 `observe::tasks_query`）",
        "挪进 `faces/sessions/` 那一步",
    ),
    (
        "lib.rs",
        "包根直接引会话血缘（`backend_history::lineage`），给判据用",
        "判据改经 history 的公开面那一步",
    ),
    (
        "stream/claim.rs",
        "认领常驻那一下用 machines 的常驻（`control::machines::resident`）",
        "进程入口的装配进登记处那一步",
    ),
    (
        "stream/cli.rs",
        "CLI 面认托管宿主的安装（`host::managed::install`）",
        "进程入口的装配进登记处那一步",
    ),
    (
        "stream/entry.rs",
        "进程入口逐个起各功能的后台事（读记录 · 账号 · 资产 · 宿主）",
        "进程入口的装配进登记处那一步",
    ),
    (
        "stream/inbound/doors.rs",
        "文件管理那扇门的本体住入方向（`faces::files`）",
        "门挪进 `faces/files/` 那一步",
    ),
    (
        "stream/inbound/mod.rs",
        "分派里直接造终端跟随那一份（`control::sessions::terminals`）",
        "进程入口的装配进登记处那一步",
    ),
    (
        "stream/resync_face.rs",
        "重报那一条直接叫观测面（`observe::watcher::resync`）",
        "挪进 `faces/sessions/` 那一步",
    ),
    (
        "stream/tap.rs",
        "抄送按主题现造各功能的帧（`observe::live` · `relay`）",
        "主题的发端各归各功能那一步",
    ),
    (
        "stream/topic_body.rs",
        "推送帧里的小成品现算按主题叫各功能的处理器",
        "主题的发端各归各功能那一步",
    ),
    (
        "stream/writer.rs",
        "写帧那一层引观测面的出方向（`observe`）",
        "出方向通道挪进公共那一步",
    ),
];

/// 欠账条数的上限：== 条数（收掉一份就跟着调低）；对着与 main 的分叉点只许变小（`exit_debt_base_tests.rs`）。
const PUBLIC_DEBT_CAP: usize = 14;

/// 登记处汇总那一份：唯一许点名功能的公共文件，而且只点 `<功能>::FEATURE`。
const REGISTRY_ROOT: &str = "stream/inbound/registry/mod.rs";

/// ★ **公共部分不点名功能**（后端那半）：后端生产源码里归公共的文件（[`feature_of_file`] 认不出功能的），
/// 解析得到功能的路径链一条都不许有（量法同 [`named`]）；还没收的登在 [`PUBLIC_DEBT`]、两向相等、条数只许减。
/// 登记处汇总那一份（[`REGISTRY_ROOT`]）里以功能名打头的链只许是 `<功能>::FEATURE`。
#[test]
fn the_common_parts_name_no_feature() {
    let features: BTreeSet<&str> = super::registry::FEATURES.iter().map(|f| f.name).collect();
    let all = named(&features);
    // 反空真：同一个量法在功能文件里认得出成百处点名（不然「公共里零处」与「量法瞎了」一个样）。
    assert!(
        all.iter().filter(|n| n.from.is_some()).count() >= 100,
        "功能文件里点名功能的只量到 {} 处 —— 量法瞎了",
        all.iter().filter(|n| n.from.is_some()).count()
    );
    let mut got: BTreeMap<String, String> = BTreeMap::new();
    for n in all.into_iter().filter(|n| n.from.is_none()) {
        got.entry(n.file)
            .or_insert(format!("{} → {}", n.chain, n.to));
    }
    let have: BTreeSet<&str> = got.keys().map(String::as_str).collect();
    let want: BTreeSet<&str> = PUBLIC_DEBT.iter().map(|(f, ..)| *f).collect();
    let listed: Vec<String> = got.iter().map(|(f, c)| format!("{f}：{c}")).collect();
    assert_eq!(
        have,
        want,
        "\n公共文件点名功能的与 `PUBLIC_DEBT` 对不上（量到的在下面，每份只列头一处）：\n  多出来的 = 公共部分伸手进了功能，挪进那个功能、或经登记处拿；\n  \
         少了的 = 那份已经不点名了，删那一行、`PUBLIC_DEBT_CAP` 跟着调低。\n  {}",
        listed.join("\n  ")
    );
    assert_eq!(PUBLIC_DEBT.len(), want.len(), "`PUBLIC_DEBT` 里有重复的行");
    assert_eq!(
        PUBLIC_DEBT.len(),
        PUBLIC_DEBT_CAP,
        "欠账条数要 == `PUBLIC_DEBT_CAP`：收掉一份就把上限跟着调低（上限对着与 main 的分叉点只许变小，\
         判在 `tests/common/guard-core/exit_debt_base_tests.rs`）"
    );
    let blank = blank_reasons(
        PUBLIC_DEBT
            .iter()
            .map(|(f, why, when)| ((*f).to_string(), vec![*why, *when])),
    );
    assert!(
        blank.is_empty(),
        "`PUBLIC_DEBT` 这几行的理由或哪一步收空着：{blank:?}"
    );

    let root = guard_core::addr::backend_src_root();
    let src = guard_core::production_code(
        &std::fs::read_to_string(root.join(REGISTRY_ROOT)).expect("读登记处汇总"),
    );
    let feature_chains: Vec<Vec<String>> = chains(&src)
        .into_iter()
        .filter(|c| features.contains(c[0].as_str()))
        .collect();
    assert!(
        feature_chains.len() >= features.len(),
        "登记处汇总里点到 `<功能>::FEATURE` 的只有 {} 处 —— 量法瞎了",
        feature_chains.len()
    );
    let bad: Vec<String> = feature_chains
        .iter()
        .filter(|c| c.len() != 2 || c[1] != "FEATURE")
        .map(|c| c.join("::"))
        .collect();
    assert!(
        bad.is_empty(),
        "`{REGISTRY_ROOT}` 只许点 `<功能>::FEATURE`，多点了：{bad:?}"
    );
}

/// 一段代码里有没有 `fn` 这个词（前后不是标识符字符）。
fn has_fn_word(code: &str) -> bool {
    let b = code.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    code.match_indices("fn")
        .any(|(at, _)| (at == 0 || !ident(b[at - 1])) && b.get(at + 2).is_none_or(|c| !ident(*c)))
}

/// ★ **登记处只有常量**（后端那半）：`registry/<功能>.rs` 剥了注释 · 串 · 测试段之后不出 `fn` 这个词
/// （闭包是字面量，不算）。登记处长出函数 ＝ 长成第二个装配层，函数住功能文件夹、这里只引。
#[test]
fn the_registry_holds_only_constants() {
    assert!(has_fn_word("pub fn x() {}") && has_fn_word("fn"));
    assert!(!has_fn_word("let fname = |c| defn(c);"));
    let features: BTreeSet<&str> = super::registry::FEATURES.iter().map(|f| f.name).collect();
    let root = guard_core::addr::backend_src_root().join("stream/inbound/registry");
    let mut seen = 0;
    let mut bad = Vec::new();
    for f in &features {
        let raw = std::fs::read_to_string(root.join(format!("{f}.rs"))).expect("读登记处");
        seen += 1;
        if has_fn_word(&guard_core::code_only(&guard_core::production_code(&raw))) {
            bad.push(format!("registry/{f}.rs"));
        }
    }
    assert_eq!(seen, features.len());
    assert!(
        bad.is_empty(),
        "登记处里出了函数（只许常量与字面量表，函数住功能文件夹）：{bad:?}"
    );
}
