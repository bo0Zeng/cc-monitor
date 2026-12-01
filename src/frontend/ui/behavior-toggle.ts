/**
 * 快捷键翻「自动跟随」「自动切到前台」：写盘 → 主窗口用上 → 右下角说一句翻成了什么 → 告诉设置窗（开着的那一页开关跟着变）。
 */
import { emit } from "@tauri-apps/api/event";
import { readBehavior, setBehavior, type BehaviorConfig } from "./behavior";
import { failToast, toast } from "./kit/toast";
import { copyText } from "./copy-table";

/**
 * 翻完发的跨窗事件（载荷：翻完之后这两格的值）。住这里、不住设置窗的事件表：翻转这一侧不认识设置窗，
 * 设置窗要让开着的那一页开关跟着变（免得它之后用旧值把这一下写回去），自己来引这一份。
 */
export const BEHAVIOR_TOGGLED_EVENT = "behavior-toggled";

export interface BehaviorToggled {
  autoFollowUserActive: boolean;
  bringMonitorToFrontOnUserActive: boolean;
}

export type BehaviorSwitch = "autoFollowUserActive" | "bringMonitorToFrontOnUserActive";

/** 翻完之后那一句。 */
function said(which: BehaviorSwitch, on: boolean): string {
  if (which === "autoFollowUserActive") return on ? copyText("behaviorToggle.autoFollow.on") : copyText("behaviorToggle.autoFollow.off");
  return on ? copyText("behaviorToggle.bringFront.on") : copyText("behaviorToggle.bringFront.off");
}

/**
 * 翻一格；`apply` = 主窗口用上新值（`TabManager.applyBehavior`）。只写翻的那一格。
 * 读不成 ⇒ 不知道此刻是开是关：一个字节不写、主窗口不动，右下角说一句读不成。
 */
export async function flipBehavior(which: BehaviorSwitch, apply: (b: BehaviorConfig) => void): Promise<void> {
  let cur: BehaviorConfig;
  try {
    cur = await readBehavior();
  } catch (e) {
    failToast(copyText("behaviorToggle.flip.readFailed"), e);
    return;
  }
  const next: BehaviorConfig = { ...cur, [which]: !cur[which] };
  await setBehavior({ [which]: next[which] });
  apply(next);
  toast(said(which, next[which]), "", { level: "info" });
  const payload: BehaviorToggled = {
    autoFollowUserActive: next.autoFollowUserActive,
    bringMonitorToFrontOnUserActive: next.bringMonitorToFrontOnUserActive,
  };
  await emit(BEHAVIOR_TOGGLED_EVENT, payload).catch((e: unknown) => console.warn("[behavior] 通知不到设置窗：", e));
}
