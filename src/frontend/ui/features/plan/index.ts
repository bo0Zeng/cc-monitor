// plan 在界面上挂的（每扇窗都读的那一份）：栏顶入口 · 快捷键。形状见 `ui-feature.ts`。
import type { UiFeature } from "../../ui-feature";
import { PLAN_ACTIONS, PLAN_HEAD } from "./plan-entries";

export const feature: UiFeature = { name: "plan", head: PLAN_HEAD, actions: PLAN_ACTIONS };
