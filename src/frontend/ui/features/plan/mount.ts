// plan 的 mount（主窗口接线），实体在 `plan-wiring.ts`。
import type { UiMount } from "../../ui-feature";
import { wirePlan } from "./plan-wiring";

export const mount: UiMount = { name: "plan", mount: wirePlan };
