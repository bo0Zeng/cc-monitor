/**
 * rotation 的 mount（主窗口接线）：会话轮换 · 策略目录推来了 ⇒ 交 `acct-center.ts` 落进 store；
 * 标签页上的账号格照会话那台 `rotation-view` 的在用号 · 停发标画，store 那一片变了就原地重画。
 */
import { appStore } from "../../../app-store";
import type { AppHost } from "../../../ui-feature";
import { onQuotaChanged } from "../acct-center";

export function wireRotation(host: AppHost): void {
  appStore.sessionRotation.subscribe(() => host.tabs.repaintTabBar());
  host.onChanged("rotation", (origin, change) => onQuotaChanged(origin, "rotation", change));
  host.onChanged("rotation_strategies", (origin, change) => onQuotaChanged(origin, "rotation_strategies", change));
}
