//! accounts 单开的两份 skill（源 `src/shared/accounts/<子块>/`，编译期内嵌；登记处 `registry/accounts.rs` 登它们，装是「装整套 ccm skill」那一处）。
//! 加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。

use crate::wire::spec::Skill;

/// 写轮换策略（积木库与编辑器那一份随它装）。
pub const ROTATION: Skill = Skill {
    name: "ccm-rotation",
    dir: "src/shared/accounts/rotation",
    files: &[
        (
            "SKILL.md",
            include_bytes!("../../../shared/accounts/rotation/SKILL.md"),
        ),
        (
            "editor.rhai",
            include_bytes!("../../../shared/accounts/rotation/editor.rhai"),
        ),
        (
            "form-words.json",
            include_bytes!("../../../shared/accounts/rotation/form-words.json"),
        ),
        (
            "lib.rhai",
            include_bytes!("../../../shared/accounts/rotation/lib.rhai"),
        ),
    ],
};

/// 让各号的 5 小时窗口早点开始计时。
pub const QUOTA: Skill = Skill {
    name: "ccm-quota",
    dir: "src/shared/accounts/quota",
    files: &[
        (
            "SKILL.md",
            include_bytes!("../../../shared/accounts/quota/SKILL.md"),
        ),
        (
            "scripts/quota-warm",
            include_bytes!("../../../shared/accounts/quota/scripts/quota-warm"),
        ),
    ],
};
