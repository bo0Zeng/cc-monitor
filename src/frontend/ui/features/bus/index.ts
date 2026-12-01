// bus 在界面上挂的（每扇窗都读的那一份）：栏顶入口 · 快捷键 · 快捷键总览里的行。形状见 `ui-feature.ts`。
import type { UiFeature } from "../../ui-feature";
import { BUS_ACTIONS, BUS_HEAD, BUS_KEYS } from "./bus-entries";

export const feature: UiFeature = { name: "bus", head: BUS_HEAD, actions: BUS_ACTIONS, keys: BUS_KEYS };
