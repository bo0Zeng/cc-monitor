//! bus 单开的那一份 skill：cc-bus（源 `src/shared/bus/`，编译期内嵌；登记处 `registry/bus.rs` 登它，装是「装整套 ccm skill」那一处）。
//! cc-bus 不改名（命令行工具名 · 停下钩子路径写在用户设置里）；入口唯一 `scripts/cc-bus`，各动词的本体是 `cc-bus-<动词>.sh`。

use crate::wire::spec::Skill;

/// 加文件要同时登到这里（判据 `skill_map_tests::every_skill_embeds_exactly_its_source_dir` 两向对拍）。
pub const CC_BUS: Skill = Skill {
    name: "cc-bus",
    dir: "src/shared/bus",
    files: &[
        ("SKILL.md", include_bytes!("../../../shared/bus/SKILL.md")),
        (
            "scripts/cc-bus",
            include_bytes!("../../../shared/bus/scripts/cc-bus"),
        ),
        (
            "scripts/cc-bus-agent-claude.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-agent-claude.sh"),
        ),
        (
            "scripts/cc-bus-agent-codex.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-agent-codex.sh"),
        ),
        (
            "scripts/cc-bus-commit.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-commit.sh"),
        ),
        (
            "scripts/cc-bus-install.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-install.sh"),
        ),
        (
            "scripts/cc-bus-lib.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-lib.sh"),
        ),
        (
            "scripts/cc-bus-list.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-list.sh"),
        ),
        (
            "scripts/cc-bus-log.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-log.sh"),
        ),
        (
            "scripts/cc-bus-peek.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-peek.sh"),
        ),
        (
            "scripts/cc-bus-send.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-send.sh"),
        ),
        (
            "scripts/cc-bus-stop-hook.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-stop-hook.sh"),
        ),
        (
            "scripts/cc-bus-unread.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-unread.sh"),
        ),
        (
            "scripts/cc-bus-whoami.sh",
            include_bytes!("../../../shared/bus/scripts/cc-bus-whoami.sh"),
        ),
    ],
};
