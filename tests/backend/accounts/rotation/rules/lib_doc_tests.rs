//! 原生积木的说明：挂 `lib` 那一处注册的每一块，在 `lib.rhai` 末尾「原生积木」那一段里各有一行 `lib::<名>(`
//! （`SKILL.md` 说参数与回值的全形在那里，漏一块 agent 就查不到）。

use super::code::LIB_SOURCE;

/// `lib.rhai` 里原生积木那一段的头（从它起到末尾）。
const NATIVE_HEAD: &str = "原生积木（后端里那一份";

/// 各块源文件里登记的名字（`set_native_fn("<名>"`）。
fn registered_names() -> Vec<String> {
    let mut out: Vec<String> = [
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/rotation/rules/rollout.rs"
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/rotation/rules/share.rs"
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/rotation/rules/weigh.rs"
        )),
    ]
    .iter()
    .flat_map(|src| src.split("set_native_fn(").skip(1))
    .filter_map(|rest| {
        let rest = rest.trim_start().strip_prefix('"')?;
        Some(rest[..rest.find('"')?].to_string())
    })
    .collect();
    out.sort();
    out.dedup();
    out
}

/// 挂 `lib` 那一处注册的块数（装进一个空模块数）。
fn installed_count() -> usize {
    let mut m = rhai::Module::new();
    super::rollout::install(&mut m);
    m.count().1
}

/// 那一段里没有自己那一行（行首 `// lib::<名>(`）的名字：别块说明里顺带提到的不算。
fn undocumented(src: &str, names: &[String]) -> Vec<String> {
    let at = src
        .find(NATIVE_HEAD)
        .unwrap_or_else(|| panic!("lib.rhai 里找不到「{NATIVE_HEAD}」那一段"));
    let sec = &src[at..];
    names
        .iter()
        .filter(|n| !sec.contains(&format!("\n// lib::{n}(")))
        .cloned()
        .collect()
}

#[test]
fn every_native_block_is_documented_at_the_end_of_lib_rhai() {
    let names = registered_names();
    assert_eq!(
        names.len(),
        installed_count(),
        "源文件里登记的名字（{names:?}）与挂 `lib` 时装进去的块数对不上 —— 有一块不是经 `set_native_fn(\"<名>\"` 注册的"
    );
    for want in ["demand", "rollout", "room", "share", "weigh"] {
        assert!(
            names.iter().any(|n| n == want),
            "没认出 `{want}`：{names:?}"
        );
    }
    assert_eq!(
        undocumented(LIB_SOURCE, &names),
        Vec::<String>::new(),
        "lib.rhai 末尾「原生积木」那一段漏了这几块的说明"
    );
}

/// 量具自检：那一段少了一块自己那一行 ⇒ 报出它，别块说明里顺带提到也不算。
#[test]
fn the_gauge_reports_a_block_left_out() {
    let names = registered_names();
    let cut = LIB_SOURCE.replace("\n// lib::room(", "\n// lib::r_o_o_m(");
    assert_eq!(undocumented(&cut, &names), ["room".to_string()]);
    let cut = LIB_SOURCE.replace("\n// lib::rollout(", "\n// lib::r_o_l_l_o_u_t(")
        + "\n//   各照 lib::rollout(pool, plan) 推一遍。\n";
    assert_eq!(undocumented(&cut, &names), ["rollout".to_string()]);
}
