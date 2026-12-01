/**
 * plan 在栏顶清单与快捷键表里的那几行（每扇窗都读：只引文案与类型）。点了做什么在 `plan-wiring.ts`。
 */
import { copyText } from "../../copy-table";
import type { HeadEntry } from "../../global-dests";
import type { Action } from "../../keybindings/actions";

/** 栏顶入口「计划」。 */
export const PLAN_HEAD: readonly HeadEntry[] = [{ id: "plan", icon: "plan", label: () => copyText("plan.page.title"), action: "app.toggle-plan", byDefault: true }];

/** 开 / 关计划页。 */
export const PLAN_ACTIONS: readonly Action[] = [
  { id: "app.toggle-plan", label: copyText("plan.page.title"), category: "App", default: "KeyP", available: true, scope: "bare" },
];
