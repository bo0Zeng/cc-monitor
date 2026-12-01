//! machines 单开的那一份 skill：ccm-machines（源 `src/shared/machines/`，编译期内嵌；登记处 `registry/machines.rs` 登它，装是「装整套 ccm skill」那一处）。

use crate::wire::spec::Skill;

/// 机器与部署。加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。
pub const MACHINES: Skill = Skill {
    name: "ccm-machines",
    dir: "src/shared/machines",
    files: &[(
        "SKILL.md",
        include_bytes!("../../../shared/machines/SKILL.md"),
    )],
};
