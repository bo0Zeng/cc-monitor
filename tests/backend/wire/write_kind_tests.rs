//! 登记处每条命令都声明它的写法（读 · 目标态 · 条件写(字段) · 带键(字段) · 动作）。
//! 遍历编进来的全部 `FEATURES` 的每一条命令：没声明 ⇒ 红；条件写 · 带键点名的那一格必须真在那条命令的入参里、且必填
//! （照入参类型的 TS 声明核：`字段: ` 在、`字段?: ` 不在、不许 `| null`）。

use crate::wire::spec::Write;

/// 入参 TS 声明里那一格的写法：`None` ＝ 没这一格；`Some(true)` ＝ 必填、不可空。
fn required_in(decl: &str, field: &str) -> Option<bool> {
    // 声明里夹着文档注释与换行：空白先并成一个空格再找。
    let decl = decl.split_whitespace().collect::<Vec<_>>().join(" ");
    let opt = format!(" {field}?: ");
    if decl.contains(&opt) {
        return Some(false);
    }
    let at = decl.find(&format!(" {field}: "))?;
    let rest = &decl[at + field.len() + 3..];
    let ty = rest.split([',', '}']).next().unwrap_or_default();
    Some(!ty.contains("| null"))
}

#[test]
fn every_command_declares_how_it_writes_and_named_fields_are_required() {
    let mut missing = Vec::new();
    let mut bad = Vec::new();
    for c in super::commands_in(super::FEATURES) {
        match c.write {
            None => missing.push(c.name),
            Some(Write::Cas(field) | Write::Keyed(field)) => {
                let shape = c.run.shape();
                let decl = shape
                    .decls
                    .iter()
                    .find(|(n, _)| *n == shape.req)
                    .map(|(_, d)| d.as_str())
                    .unwrap_or_default();
                if required_in(decl, field) != Some(true) {
                    bad.push(format!("{} 点名 `{field}`：{decl}", c.name));
                }
            }
            Some(Write::Read | Write::Target | Write::Action) => {}
        }
    }
    assert!(
        missing.is_empty(),
        "这几条命令没声明写法（登记行上补 `.reads()` · `.target()` · `.cas(\"格\")` · `.keyed(\"格\")` · `.action()`）：{missing:?}"
    );
    assert!(
        bad.is_empty(),
        "条件写 · 带键点名的那一格不在入参里、或不是必填：\n{}",
        bad.join("\n")
    );
}

#[test]
fn a_named_field_must_be_present_and_required() {
    let d = "type R = { id: string, ifRev: string | null, /**\n * 票\n */\nticket?: string, };";
    assert_eq!(required_in(d, "id"), Some(true));
    assert_eq!(required_in(d, "ifRev"), Some(false), "可空不算必填");
    assert_eq!(required_in(d, "ticket"), Some(false), "可缺不算必填");
    assert_eq!(required_in(d, "key"), None);
}
