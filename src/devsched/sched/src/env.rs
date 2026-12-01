//! 带去远端的环境：项目配置 `env` 列的、调用方此刻设着的（空值照带，空 ＝ 不要），
//! 再加项目配置 `set` 写死的那几个（每趟都设，盖过调用方的）。工具给的变量与 PATH 段由环境声明给（`environ`）。
//! 调度自己替作业设的只有 [`CPUS_VAR`]（这一趟申请的核数），远端本机两支同一份，盖过上面几样。

use crate::config::Project;
use crate::plan::{Plan, Vars};
use std::collections::BTreeMap;

/// 这一趟申请了几核：作业照它定自己并几路（不拿整台的核数）。
pub const CPUS_VAR: &str = "DEVSCHED_CPUS";

/// 调度自己替作业设的变量。
pub fn granted(plan: &Plan) -> [(&'static str, String); 1] {
    [(CPUS_VAR, plan.cpus.to_string())]
}

/// 项目配置 `env` 列的、调用方此刻设着的。
pub fn carried(project: &Project, vars: &Vars) -> BTreeMap<String, String> {
    project
        .list("env")
        .into_iter()
        .filter_map(|k| vars.get(&k).map(|v| (k, v.clone())))
        .collect()
}

/// 项目配置 `set = 键=值 …`（空白分隔，值可以空）：每趟都替作业设、盖过调用方的；远端与本机两支都照这一份。
/// 例：项目写 `set = X_WRAPPER=` ⇒ 作业里那个变量一律是空串（给「不用某个包装」是正确性问题的项目）。
pub fn forced(project: &Project) -> BTreeMap<String, String> {
    project
        .list("set")
        .into_iter()
        .filter_map(|kv| {
            kv.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
        })
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{fixtures, Config};

    #[test]
    fn only_listed_vars_are_carried_and_empty_values_kept() {
        let c = Config::load(&fixtures()).unwrap();
        let p = &c.projects[0]; // env = CARGO_INCREMENTAL RUSTC_WRAPPER CC
        let mut v = Vars::new();
        v.insert("RUSTC_WRAPPER".into(), "w".into());
        v.insert("CARGO_INCREMENTAL".into(), "".into());
        v.insert("SECRET_TOKEN".into(), "x".into());
        let env = carried(p, &v);
        assert_eq!(env.len(), 2, "只带 env 列的；空值照带：{env:?}");
        assert_eq!(env.get("CARGO_INCREMENTAL").map(|s| s.as_str()), Some(""));
        assert!(carried(p, &Vars::new()).is_empty());
    }

    #[test]
    fn set_forces_vars_including_empty_ones() {
        let p = Project::parse("q", "marker = m\nset = QW= QX=1 bogus\n");
        let f = forced(&p);
        assert_eq!(
            f.into_iter().collect::<Vec<_>>(),
            [("QW".to_string(), String::new()), ("QX".into(), "1".into())]
        );
    }
}
