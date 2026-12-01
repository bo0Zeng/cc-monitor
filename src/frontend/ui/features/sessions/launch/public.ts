// 对别的功能的公开面（这一块里别的功能要用的件只经这一份引，`tests/frontend/ui/feature-edges.vitest.ts` 判）：只转出、不写逻辑，没人要的不转。
export { allowLocalScripts, installAliasBlock, readAliases, readCcmOnPath, removeAliasBlock, renderAliasBlock, userPath } from "./alias-reads";
export type { ExecPolicy, PsHost, Shell, StartupFile } from "./alias-reads";
export { diagnoseRemoteLauncher } from "./launcher-diagnostics";
export { openNewSession } from "./new-session";
export type { NewSessionSpec } from "./new-session";
export { askFacts } from "./new-session-reads";
export { buildProfilesList } from "./settings/profiles-list";
export { ResumeSelect } from "./settings/resume-select";
