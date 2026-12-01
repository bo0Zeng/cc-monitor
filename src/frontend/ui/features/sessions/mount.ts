// sessions 的主窗口接线：主区整块归它（`body`），实体在 `sessions-wiring.ts`；底部抽屉里 agent 那一页（连状态栏那一枚）也归它（`agents`），实体在 `agents-panel.ts`。
import type { UiMount } from "../../ui-feature";
import { newAgentsPanel } from "./agents-panel";
import { wireSessions } from "./sessions-wiring";

export const mount: UiMount = { name: "sessions", body: wireSessions, agents: newAgentsPanel };
