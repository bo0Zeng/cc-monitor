//! 分派找不到的命令（[`super::not_here`]）：编进来、这台没开的插件登的 ⇒ `feature_off` 与那一句（带插件名）；
//! 编进来的都没登 ⇒ `unknown_command`。拿编进来的全集当 `all`，「这台开着的」那一份与这一判无关（分派先查开着的，查不到才到这里）。

use super::registry::FEATURES;
use super::{not_here, FEATURE_OFF};

#[test]
fn a_command_of_a_plugin_that_is_compiled_in_but_off_says_feature_off() {
    // 每个插件登的头一条命令都判一回：不写名字，随登记处走。
    let mut seen = 0;
    for f in FEATURES {
        let Some(c) = f.commands.first() else {
            continue;
        };
        let s = not_here(c.name, FEATURES);
        assert_eq!(
            s.code.as_deref(),
            Some(FEATURE_OFF),
            "{} 的 {}",
            f.name,
            c.name
        );
        assert!(
            s.said.contains(f.name),
            "那一句要说出是哪个插件（{}）：{}",
            f.name,
            s.said
        );
        seen += 1;
    }
    assert!(seen >= 5, "登了命令的插件只有 {seen} 个 —— 本条在空转");
}

#[test]
fn a_name_no_compiled_in_plugin_registers_stays_unknown_command() {
    let s = not_here("no-such-command", FEATURES);
    assert_eq!(s.code.as_deref(), Some(cmd_wire::UNKNOWN_COMMAND));
    // 认法只看给的那一份全集：全集是空的 ⇒ 谁都不认。
    let first = FEATURES
        .iter()
        .find_map(|f| f.commands.first())
        .expect("编进来的里至少一条命令");
    let s = not_here(first.name, &[]);
    assert_eq!(s.code.as_deref(), Some(cmd_wire::UNKNOWN_COMMAND));
}
