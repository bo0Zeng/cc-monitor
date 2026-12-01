//! 编辑器那一份（`src/shared/accounts/rotation/editor.rhai`，随后端带、只读）：界面上「新建策略」照它存成一份策略文件（换上号列表与时区），
//! 设置页照它的声明画格。不是随包策略：不进策略目录、不当任何会话的默认。代码或声明跟它此刻的不一样的那几份，界面标「手写」。

use super::script;
use serde_json::Value;

/// 编辑器那一份的原文。
pub(crate) const SOURCE: &str = include_str!("../../../../shared/accounts/rotation/editor.rhai");

/// 读懂的那一份（随包的原文，判据钉着它读得懂；读不懂 ⇒ 缺）。
fn parsed() -> Option<&'static script::File> {
    static F: std::sync::OnceLock<Option<script::File>> = std::sync::OnceLock::new();
    F.get_or_init(|| script::parse(SOURCE).ok()).as_ref()
}

/// ★ 照编辑器那一份新建：号列表 ＝ `accounts`（照这个先后；空 ⇒ 开会话的号那一行）· 时区 ＝ `tz`，别的照声明默认。
pub fn fresh(accounts: &[String], tz: Option<String>) -> String {
    let Some(e) = parsed() else {
        return SOURCE.to_string();
    };
    let mut head = e.head.clone();
    let rows: Vec<Value> = if accounts.is_empty() {
        vec![serde_json::json!({"start": true})]
    } else {
        accounts
            .iter()
            .map(|a| serde_json::json!({"id": a}))
            .collect()
    };
    head.settings[super::form::ACCOUNTS] = Value::Array(rows);
    head.tz = tz;
    script::with_head(SOURCE, &head).unwrap_or_else(|_| SOURCE.to_string())
}

/// 照编辑器重写不了的原因。
#[derive(Debug)]
pub enum Unfit {
    /// 头读不懂（或编辑器那一份自己读不懂、拼不回去）。
    Head(crate::accounts::rotation::strategy::Fail),
    /// 留下的设置里有一格对不上编辑器此刻的声明：头一格 · 留下的设置（号那一行照它认号名）。
    Cell {
        bad: super::form::Bad,
        settings: Value,
    },
}

/// ★ 照编辑器此刻那一份重写一份策略的原文：说明 · 代码 · 声明换成编辑器的，头里的设置值 · 时区原样留（ctx 换形以后旧写法的
/// 那几份照它换成新版）。头读不懂 · 留下的设置对不上此刻的声明 ⇒ 照实拒（[`Unfit`]），原文不动。
/// 读者：`rotation-strategy-rewrite`（`faces/accounts/rotation/rotation_edit_face.rs`）。
pub fn rewrite(source: &str) -> Result<String, Unfit> {
    let old = script::head_of(source).map_err(Unfit::Head)?;
    let e = parsed().ok_or_else(|| {
        Unfit::Head(crate::accounts::rotation::strategy::Fail::shape(
            "the editor strategy does not read",
        ))
    })?;
    let mut head = e.head.clone();
    head.settings = old.settings;
    head.tz = old.tz;
    head.tz_unknown = old.tz_unknown;
    if let Some(b) = super::form::check(&head.form, &head.settings)
        .into_iter()
        .next()
    {
        return Err(Unfit::Cell {
            bad: b,
            settings: head.settings,
        });
    }
    script::with_head(SOURCE, &head).map_err(Unfit::Head)
}

/// 编辑器声明里键是 `key` 的那一格的标签（没有这一格 ⇒ 空）。
pub fn label_of(key: &str) -> Option<&'static script::Text> {
    parsed()?
        .head
        .form
        .iter()
        .find(|c| c.key == key)
        .map(|c| &c.label)
}

/// ★ 这一份是不是照编辑器那一份存出来的：代码与声明跟它此刻的一字不差（设置 · 时区 · 说明怎么改都还算）。
pub fn made_by(f: &script::File) -> bool {
    parsed().is_some_and(|e| f.head.form == e.head.form && f.code_text.trim() == e.code_text.trim())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/accounts/rotation/setup/editor_tests.rs"]
mod tests;
