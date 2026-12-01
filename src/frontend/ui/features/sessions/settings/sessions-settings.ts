/**
 * sessions 交给设置窗的两样适配（登在 `settings-hook.ts`）：机器页「这台上的 cc-monitor」里那台的上下文上限表一行；
 * 外观页「栏顶按钮」那一节（存好了告诉主窗口重读）。
 */
import { copyText } from "../../../copy-table";
import type { Machine } from "../../../ipc/origin";
import { REVEAL_EVENT } from "../../../settings/events";
import type { AppearanceBlock } from "../../../ui-feature";
import { ContextLimitsSection } from "./context-limits-section";
import { tabBarHeadSection } from "./tab-bar-head-section";

/** 那台的上下文上限表：面板落到它（锚点 `context-limits`）⇒ 展开。那一页第一次可见时读。 */
export function contextLimitsRow(origin: Machine): { row: HTMLElement; load(): void } {
  const limits = new ContextLimitsSection(origin);
  limits.element.addEventListener(REVEAL_EVENT, () => limits.reveal());
  return { row: limits.element, load: () => void limits.load() };
}

/** 栏顶按钮（栏顶右键 · ⋯「调整栏顶按钮…」开 `{page: "appearance", anchor: "tab-bar-head"}`：落到这一节）。 */
export const TAB_BAR_HEAD_BLOCK: AppearanceBlock = {
  title: () => copyText("tabBarHead.edit.title"),
  build: (written) => tabBarHeadSection({ written }),
};
