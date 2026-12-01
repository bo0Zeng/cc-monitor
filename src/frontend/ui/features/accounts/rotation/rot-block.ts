/**
 * 设置窗机器页「轮换」栏那一块（跟着当前机器搬；渲染与接线在 `settings/rot-section.ts`）。
 */
import { copyText } from "../../../copy-table";
import type { MachineBlock } from "../../../ui-feature";
import { RotationSection } from "./settings/rot-section";

/** 那台「本机用」哪份 · 池子卡 · 策略目录 · 那一份的设置与模拟（策略文件按机器存：本机远端两页都有）。 */
export const ROT_BLOCK: MachineBlock = {
  appliesTo: "both",
  tab: "rot",
  title: () => copyText("machinePage.tab.rot"),
  make: () => new RotationSection(),
};
