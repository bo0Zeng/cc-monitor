/**
 * machines 在栏顶清单里的那一颗（每扇窗都读：只引文案与类型）。点了做什么在 `machines-wiring.ts`。
 */
import { copyText } from "../../copy-table";
import type { HeadEntry } from "../../global-dests";

/** 栏顶入口「文件」：按远端台数分支开文件窗口（没有快捷键）。登在 machines，属 files：各台都不开 files ⇒ 不摆。 */
export const MACHINES_HEAD: readonly HeadEntry[] = [
  { id: "files", icon: "files", label: () => copyText("mobDrawer.item.files"), action: null, byDefault: true, feature: "files" },
];
