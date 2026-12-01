//! screens 单开的那一份 skill：ccm-screens（源 `src/shared/screens/`，编译期内嵌；登记处 `registry/screens.rs` 登它，装是「装整套 ccm skill」那一处）。

use crate::wire::spec::Skill;

/// 加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。
pub const SCREENS: Skill = Skill {
    name: "ccm-screens",
    dir: "src/shared/screens",
    files: &[(
        "SKILL.md",
        include_bytes!("../../../shared/screens/SKILL.md"),
    )],
};
