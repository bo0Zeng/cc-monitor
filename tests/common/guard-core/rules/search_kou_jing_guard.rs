//! **搜索那一族助手 monitor 这一侧零处**。
//!
//! # ✅ 它服务哪条要求：「一个判定只有一个家」·「本机与远端走同一条代码路径」
//!
//! 口径的家恰一份、后端搜索那一侧只调它，由后端 `tests/backend/history/search_rules_tests.rs::the_search_kou_jing_has_exactly_one_home` 钉。
//! 这里只剩 ③：monitor 生产树里零处定义那几个助手 —— 本机搜索只许经通道问本机后端。
//! 助手名与后端那条取同一张表（`guard_core::search_kou_jing`）；表里每个名字在家里恰一份（不留死名字）由后端那条的 ① 判。

use super::{none, rule};
use guard_core::search_kou_jing::{RULE_HELPERS, TEXT_HELPERS};

fn defs(prod: &str) -> Vec<&'static str> {
    RULE_HELPERS
        .iter()
        .chain(TEXT_HELPERS)
        .copied()
        .filter(|h| prod.contains(&format!("fn {h}(")))
        .collect()
}

#[test]
fn the_monitor_grows_no_search_helpers() {
    rule(|repo| {
        let stray: Vec<String> = repo
            .crate_tree("src/frontend/shell", &["rs"])
            .into_iter()
            .filter_map(|f| {
                let found = defs(f.prod());
                (!found.is_empty()).then(|| format!("{} （定义：{found:?}）", f.rel))
            })
            .collect();
        none(
            "monitor 生产树里又有人在搜会话了（本机搜索只许经通道问本机后端 —— 在 monitor 里再建一份就是 LOC1b 删掉的那个第二读者）",
            stray,
            defs("pub(crate) fn make_snippet(t: &str) {}\nfn user_text(f: &F) {}").len(),
        );
    });
}
