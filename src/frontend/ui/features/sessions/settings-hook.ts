// sessions 在设置窗里挂的：机器页「这台上的 cc-monitor」里状态行 · 上下文上限两行；通用页「终端」那一行；外观页栏顶按钮那一节；［现在重启］问的「退出会断哪几个会话」。
import type { UiSettings } from "../../ui-feature";
import { askAppExitInterruptRows } from "./asks/settings/interrupts";
import { contextLimitsRow, TAB_BAR_HEAD_BLOCK } from "./settings/sessions-settings";
import { buildTerminalRow } from "./terminals/settings/terminal-row";
import { statusLineRow } from "./terminals/settings/status-line-row";

export const settings: UiSettings = {
  name: "sessions",
  machineRows: [statusLineRow, contextLimitsRow],
  behaviorRows: [buildTerminalRow],
  appearanceBlocks: [TAB_BAR_HEAD_BLOCK],
  exitInterrupts: askAppExitInterruptRows,
};
