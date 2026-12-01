//! assets 单开的那一份 skill：ccm-assets（源 `src/shared/assets/`，编译期内嵌；登记处 `registry/assets.rs` 登它，装是「装整套 ccm skill」那一处）。

use crate::wire::spec::Skill;

/// MCP · skill · 插件。加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。
pub const ASSETS: Skill = Skill {
    name: "ccm-assets",
    dir: "src/shared/assets",
    files: &[(
        "SKILL.md",
        include_bytes!("../../../shared/assets/SKILL.md"),
    )],
};
