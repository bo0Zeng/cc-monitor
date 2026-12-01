/**
 * 「现在重启」（重启条与行内那一句共用）：先问本机与各台会打断什么（I12），有才弹框（默认焦点在［取消］），
 * 确认 / 没有要打断的 ⇒ toast 一句、壳重起 cc-monitor（`restart_app`）。
 * 「会断哪几个会话」不在这里问：功能在设置登记处登 `exitInterrupts`，设置面板拼成一口（[`exitInterruptsOf`]）交进来。
 */
import { commands } from "../ipc/commands";
import { copyText } from "../copy-table";
import { confirmDialog, type ConfirmFn, type DialogRow } from "../kit/dialog";
import { toast, failToast } from "../kit/toast";
import { button } from "../kit/button";
import type { UiSettings } from "../ui-feature";

export interface RestartDeps {
  /** 退出 cc-monitor 会断哪几个会话（宿主交的那一口）。 */
  ask: () => Promise<DialogRow[]>;
  confirm?: ConfirmFn;
  restart?: () => Promise<void>;
}

/** 各功能登的 `exitInterrupts` 拼成一口：照登的先后问、行接在一起。 */
export function exitInterruptsOf(hooks: readonly Pick<UiSettings, "exitInterrupts">[]): () => Promise<DialogRow[]> {
  return async () => (await Promise.all(hooks.flatMap((h) => (h.exitInterrupts ? [h.exitInterrupts()] : [])))).flat();
}

/** 点了［现在重启］。回 `false` ＝ 用户在框里取消了。 */
export async function restartNow(deps: RestartDeps): Promise<boolean> {
  const rows = await deps.ask();
  if (rows.length > 0) {
    const ok = await (deps.confirm ?? confirmDialog)({
      title: copyText("restartNow.dialog.title"),
      action: copyText("backend.buildCells.restart"),
      danger: false,
      rows,
    });
    if (!ok) return false;
  }
  toast(copyText("restartNow.run.toast"), "", { level: "info" });
  try {
    await (deps.restart ?? commands.restart_app)();
  } catch (e) {
    failToast(copyText("restartNow.run.failed"), e, { level: "error" });
  }
  return true;
}

/** 那一颗［现在重启］按钮（重启条与行内那一句用同一颗）。 */
export function restartNowButton(deps: RestartDeps): HTMLButtonElement {
  const b = button({
    label: copyText("restartNow.bar.action"),
    size: "compact",
    onClick: () => {
      b.disabled = true;
      void restartNow(deps).finally(() => {
        b.disabled = false;
      });
    },
  });
  b.classList.add("settings-restart-now");
  b.dataset.action = "restart-now";
  return b;
}
