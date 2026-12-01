/**
 * 设置窗 → 机器 → 「轮换」栏：那台「本机用」哪份 · 池子卡 · 策略目录 · 看的那一份的设置与模拟。
 * 接线在 `rot-mount.ts`（「本机用」交 `rotation-plan`；看哪份 ＝ 缺省本机用的那份，右边写「设置 · 那台」）；
 * 改一格当场存成那份的新版（这台在用旧版 ⇒ 池子卡上一条［载入新版］）。跟着「当前在看哪台机器」换；那台推来策略目录 / 会话变了 ⇒ 重读。
 * 判据：`tests/frontend/ui/settings/rot-section.vitest.ts`。
 */
import { machineName } from "../../../../control-said";
import { subscribeTopics } from "../../../../events";
import { LOCAL, type Machine } from "../../../../ipc/origin";
import { readMachineNames } from "../../../../machine-feed";
import { mountRotation, type RotMount } from "../rot-mount";
import { getCurrentMachine, subscribeMachine } from "../../../../machine-context";

export class RotationSection {
  readonly element: HTMLElement;
  private mount: RotMount | null = null;
  private origin: Machine = LOCAL;
  private loaded = false;
  private subscribed = false;

  constructor() {
    this.element = document.createElement("div");
    this.element.dataset.rotSection = "true";
    subscribeMachine((origin) => {
      if (!this.loaded || origin === this.origin) return;
      this.origin = origin;
      this.remount();
    });
  }

  /** 宿主在这一栏第一次可见时调（重开设置再调一次）。 */
  loadNow(): void {
    this.loaded = true;
    this.origin = getCurrentMachine();
    this.remount();
    void this.subscribe();
  }

  private remount(): void {
    this.mount = mountRotation({ origin: this.origin, machine: machineName(this.origin) });
    this.element.replaceChildren(this.mount.root);
    void this.mount.refresh();
  }

  private async subscribe(): Promise<void> {
    if (this.subscribed) return;
    this.subscribed = true;
    const origins: Machine[] = await readMachineNames().catch(() => [LOCAL]);
    try {
      await subscribeTopics(origins, ["rotation_strategies", "rotation"], (origin) => {
        if (origin === this.origin) void this.mount?.refresh();
      });
    } catch (e) {
      console.warn("[rot] 订不上轮换推送：", e);
    }
  }
}
