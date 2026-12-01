//! plan 单开的那一份 skill：ccm-plan（源 `src/shared/plan/`，编译期内嵌；登记处 `registry/plan.rs` 登它，装是「装整套 ccm skill」那一处）。

use crate::wire::spec::Skill;

/// planned-build 的计划。加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。
pub const PLAN: Skill = Skill {
    name: "ccm-plan",
    dir: "src/shared/plan",
    files: &[("SKILL.md", include_bytes!("../../../shared/plan/SKILL.md"))],
};
