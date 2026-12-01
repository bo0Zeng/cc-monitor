// sessions 在界面上挂的（每扇窗都读的那一份）：栏顶入口 · 快捷键 · 快捷键总览里的行。形状见 `ui-feature.ts`；几段各接回汇总处哪一格见 `sessions-entries.ts`。
import type { UiFeature } from "../../ui-feature";
import { SESSIONS_ACTIONS, SESSIONS_HEAD, SESSIONS_KEYS } from "./sessions-entries";

export const feature: UiFeature = { name: "sessions", head: SESSIONS_HEAD, actions: SESSIONS_ACTIONS, keys: SESSIONS_KEYS };
