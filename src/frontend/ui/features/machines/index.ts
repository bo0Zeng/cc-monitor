// machines 在界面上挂的（每扇窗都读的那一份）：栏顶入口「文件」。形状见 `ui-feature.ts`。
import type { UiFeature } from "../../ui-feature";
import { MACHINES_HEAD } from "./machines-entries";

export const feature: UiFeature = { name: "machines", head: MACHINES_HEAD };
