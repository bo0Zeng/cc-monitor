//! sessions 单开的两份 skill（源 `src/shared/sessions/<子块>/`，编译期内嵌；登记处 `registry/sessions.rs` 登它们，装是「装整套 ccm skill」那一处）。
//! 加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。

use crate::wire::spec::Skill;

/// 查会话：会话在做什么、做过什么、卡在哪、谁说过什么。
pub const QUERY: Skill = Skill {
    name: "ccm-sessions",
    dir: "src/shared/sessions/query",
    files: &[(
        "SKILL.md",
        include_bytes!("../../../shared/sessions/query/SKILL.md"),
    )],
};

/// 驱动会话：起 · 说一句 · 停 · 中断 · 换模型与权限 · 答批准。
pub const DRIVE: Skill = Skill {
    name: "ccm-drive",
    dir: "src/shared/sessions/drive",
    files: &[(
        "SKILL.md",
        include_bytes!("../../../shared/sessions/drive/SKILL.md"),
    )],
};
