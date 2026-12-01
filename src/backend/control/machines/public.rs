//! machines 在控制面里给别的功能用的那几样（只有转出行；别的功能点 machines 的控制面件只经这一份）。

// 装记录（cc-monitor 在这台写过的用户文件那本账）：资产装 · 卸 · 改 MCP 配置都经它的写口记、读也经它；账号那一侧说「装记录格式太老」读它。
pub use super::skill_ledger::{
    ledger_path, load_at, mcp_digest, older_at, record_at, revert_of, valid_name, valid_rel,
    McpPrior, ProjectRevert, Record, RecordReply, RecordReq, Recorded, SkillRoot, SKILL_MAX_FILES,
};

// 整套 ccm skill：扩展页 ccm 那一行折摘要、经枢纽问 `ccm-skill-state` · `ccm-skill-install`。
pub use super::ccm_skill::{
    embedded_digest, fold, hooked, set, set_of, CcmSkillInstallCmd, CcmSkillState,
    CcmSkillStateCmd, Skill, RESIDENT_SKILL,
};

// 部署那一趟换进落点之后装整套（`--place-self`，起会话那一块的 `place_self`）。
pub(crate) use super::ccm_skill::{after_place_at, skills_root};
