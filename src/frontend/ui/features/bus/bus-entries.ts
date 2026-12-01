/**
 * bus 在栏顶入口清单 · 快捷键表 · 快捷键总览里的那几行（每扇窗都读：只引文案与类型）。点了做什么在 `bus-wiring.ts`。
 */
import { copyText } from "../../copy-table";
import type { HeadEntry } from "../../global-dests";
import type { Action } from "../../keybindings/actions";
import type { KeysRow } from "../../views/keys-overview";

/** 栏顶入口「cc-bus」。 */
export const BUS_HEAD: readonly HeadEntry[] = [{ id: "cc-bus", icon: "bus", label: () => copyText("main.cmd.openCcBus"), action: "app.open-cc-bus" }];

/** 开 / 关 cc-bus 驾驶舱（默认不绑键）。 */
export const BUS_ACTIONS: readonly Action[] = [
  { id: "app.open-cc-bus", label: copyText("main.cmd.openCcBus"), category: "App", default: null, available: true, scope: "any" },
];

/** 快捷键总览里那一行（默认不绑 ⇒ 未设键那一组）。 */
export const BUS_KEYS: readonly KeysRow[] = [{ cell: "unbound", ids: ["app.open-cc-bus"] }];
