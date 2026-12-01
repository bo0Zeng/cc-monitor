//! files 单开的那一份 skill：ccm-files（源 `src/shared/files/`，编译期内嵌；登记处 `registry/files.rs` 登它，装是「装整套 ccm skill」那一处）。

use crate::wire::spec::Skill;

/// 各台的文件：看 · 读 · 搜 · 写 · 传。加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。
pub const FILES: Skill = Skill {
    name: "ccm-files",
    dir: "src/shared/files",
    files: &[("SKILL.md", include_bytes!("../../../shared/files/SKILL.md"))],
};
