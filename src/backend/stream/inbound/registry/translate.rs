//! 命令表 · 翻译：`translate-*`。本体在 `control/translate/`（存 · 抽字 · 攒批一次问），帧面薄壳在 `faces/translate/`；
//! 读记录时给开着「译」的会话的每一行填 `record_cells` 那一格（`faces::translate::cells_face::translate_cells`）。

use crate::wire::spec::Feature;
use crate::wire::Topic;

pub(super) const FEATURE: Feature = Feature {
    name: "translate",
    tier: crate::wire::spec::Tier::Optional,
    needs: &[super::sessions::FEATURE.name, super::accounts::FEATURE.name],
    start: &[],
    touches: &[],
    summary: "翻译：把会话中 agent 已完成的回复翻译成本机的目标语言并保存，两端共享同一份译文，可随时切回原文",
    skills: &[],
    audience: AUDIENCE,
    cardless: &[],
    hosted: None,
    flows: &[],
    topics: &[Topic::Translate],
    products: &[],
    oneshots: &[],
    record_cells: Some(crate::faces::translate::cells_face::translate_cells),
    need_items: None,
    relay_tap: None,
    title: Some(|| copy_core::copy_text("beTranslate.title.plugin", &[])),
    commands: &[
        super::typed::blocking::<crate::faces::translate::want_face::TranslateWantCmd>(
            "屏上这几段要译文：有存的直接回，没有的攒一批去翻，翻好推 translate 主题",
        )
        .target(),
        super::typed::blocking::<crate::faces::translate::want_face::TranslateSetCmd>(
            "这条会话开 · 关「译」（关了清掉没译成的账）",
        )
        .target(),
        super::typed::blocking::<crate::faces::translate::lang_face::TranslateLangReadCmd>(
            "本机的目标语言与可选语言",
        )
        .reads(),
        super::typed::blocking::<crate::faces::translate::lang_face::TranslateLangSetCmd>(
            "修改本机的目标语言",
        )
        .target(),
    ],
};

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[(
    super::Audience::NoSkill,
    &[
        "translate-want",
        "translate-set",
        "translate-lang-read",
        "translate-lang-set",
    ],
)];
