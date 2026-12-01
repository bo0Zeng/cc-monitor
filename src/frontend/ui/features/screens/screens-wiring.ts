/**
 * screens 的 mount（主窗口接线）：「屏幕」那一格是顶层视图，登进 overlay 路由；栏顶入口 · 命令面板只开，快捷键开着关、关着开。
 * 订那台的 `screens` 主题与机器表；那一格的［操作者会话］切到那条会话的标签（`host.tabs`）。只在主窗口跑一次（`main.ts` 照 `features/mounts.ts` 交 `AppHost`）。
 */
import { copyText } from "../../copy-table";
import { destLabel } from "../../global-dests";
import { LOCAL, type Machine } from "../../ipc/origin";
import { dispatcher } from "../../keybindings/registry";
import type { AppHost } from "../../ui-feature";
import { REAL_READS } from "./screens-reads";
import { ScreensView } from "./screens-view";

export function wireScreens(host: AppHost): void {
  const { overlays } = host;
  let machines: Machine[] = [LOCAL];
  const view = new ScreensView(REAL_READS, machines, (_origin, sid) => host.tabs.switchTo(sid));
  overlays.register("screens", view);
  host.head("screens", () => overlays.open("screens"));
  dispatcher.bind("app.open-screens", () => overlays.toggle("screens"));
  host.commands((hint) => [
    { id: "open-screens", group: "open", icon: "screen", title: destLabel("screens"), keywords: copyText("main.cmd.screensKeywords"), hint: hint("app.open-screens"), run: () => overlays.open("screens") },
  ]);
  host.onChanged("screens", (origin) => view.changed(origin));
  host.onMachinesAdded((added) => {
    machines = [...machines, ...added.filter((m) => !machines.includes(m))];
    view.machinesMoved(machines);
  });
}
