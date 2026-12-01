// screens 在界面上挂的（每扇窗都读的那一份）：栏顶入口 · 快捷键 · 快捷键总览里的行。形状见 `ui-feature.ts`。
import type { UiFeature } from "../../ui-feature";
import { SCREENS_ACTIONS, SCREENS_HEAD, SCREENS_KEYS } from "./screens-entries";

export const feature: UiFeature = { name: "screens", head: SCREENS_HEAD, actions: SCREENS_ACTIONS, keys: SCREENS_KEYS };
