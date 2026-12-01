/**
 * screens 在栏顶入口清单 · 快捷键表 · 快捷键总览里的那几行（每扇窗都读：只引文案与类型）。点了做什么在 `screens-wiring.ts`。
 */
import { copyText } from "../../copy-table";
import type { HeadEntry } from "../../global-dests";
import type { Action } from "../../keybindings/actions";
import type { KeysRow } from "../../views/keys-overview";

/** 栏顶入口「屏幕」（不默认上栏）。 */
export const SCREENS_HEAD: readonly HeadEntry[] = [{ id: "screens", icon: "screen", label: () => copyText("main.cmd.openScreens"), action: "app.open-screens" }];

/** 开 / 关屏幕那一格（默认不绑键）。 */
export const SCREENS_ACTIONS: readonly Action[] = [
  { id: "app.open-screens", label: copyText("main.cmd.openScreens"), category: "App", default: null, available: true, scope: "any" },
];

/** 快捷键总览里那一行（默认不绑 ⇒ 未设键那一组）。 */
export const SCREENS_KEYS: readonly KeysRow[] = [{ cell: "unbound", ids: ["app.open-screens"] }];
