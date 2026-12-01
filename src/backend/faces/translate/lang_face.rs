//! `translate-lang-read` · `translate-lang-set`：这台的目标语言（标签由这里照文案表写，两端照摆）。
//! 换了语言 ⇒ 每条「译」开着的会话推一帧（`cells` 空），两端照 `translate` 主题重问。

use super::route::{blocking, of, TranslateErr};
use crate::control::translate::engine::Engine;
use crate::control::translate::{lang, on};
use crate::wire::typed::{self, Command, Cx, Handle};
use cmd_wire::translate::{
    Lang, LangChoice, TranslateLangRead, TranslateLangSet, TranslateLangs, TranslateNow,
};

fn langs(lang: Lang) -> TranslateLangs {
    TranslateLangs {
        lang,
        choices: Lang::ALL
            .iter()
            .map(|&l| LangChoice {
                lang: l,
                label: label(l),
            })
            .collect(),
    }
}

/// 一种语言的标签（文案表那一条）。
fn label(l: Lang) -> String {
    match l {
        Lang::Zh => copy_core::copy_text("beTranslate.lang.zh", &[]),
        Lang::En => copy_core::copy_text("beTranslate.lang.en", &[]),
    }
}

/// `translate-lang-read` 的本体。
pub fn read_with(e: &Engine) -> TranslateLangs {
    langs(lang::lang(e.own()))
}

/// `translate-lang-set` 的本体：写 · 给开着的每条会话推一帧。
pub fn set_with(e: &Engine, lang: Lang) -> Result<TranslateLangs, copy_core::said::Said> {
    lang::set_lang(e.own(), lang)?;
    for sid in on::on_sids(e.own()) {
        e.push(
            &sid,
            TranslateNow {
                on: true,
                lang,
                cells: Vec::new(),
            },
        );
    }
    Ok(langs(lang))
}

/// `translate-lang-read`。
pub struct TranslateLangReadCmd;
impl Command for TranslateLangReadCmd {
    const NAME: &'static str = "translate-lang-read";
    type Req = TranslateLangRead;
    type Reply = TranslateLangs;
    type Err = TranslateErr;
}
impl Handle for TranslateLangReadCmd {
    type Needs = typed::needs::Own;
    async fn run(
        _req: TranslateLangRead,
        cx: Cx<Self::Needs>,
    ) -> Result<TranslateLangs, TranslateErr> {
        let (_cx, own) = cx.split();
        blocking(move || Ok(read_with(super::ask_face::engine(&own))))
            .await
            .map_err(of)
    }
}

/// `translate-lang-set`（目标语言不在闭集里 ⇒ 入参解不出来，照入参不对拒）。
pub struct TranslateLangSetCmd;
impl Command for TranslateLangSetCmd {
    const NAME: &'static str = "translate-lang-set";
    type Req = TranslateLangSet;
    type Reply = TranslateLangs;
    type Err = TranslateErr;
}
impl Handle for TranslateLangSetCmd {
    type Needs = typed::needs::Own;
    async fn run(
        req: TranslateLangSet,
        cx: Cx<Self::Needs>,
    ) -> Result<TranslateLangs, TranslateErr> {
        let (_cx, own) = cx.split();
        blocking(move || set_with(super::ask_face::engine(&own), req.lang))
            .await
            .map_err(of)
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/translate/lang_face_tests.rs"]
mod lang_face_tests;
