/**
 * bus 的 mount（主窗口接线）：cc-bus 驾驶舱是顶层运营视图（现在谁在跑、给谁发消息），登进 overlay 路由；
 * 栏顶入口 · 命令面板只开，快捷键开着关、关着开。只在主窗口跑一次（`main.ts` 照 `features/mounts.ts` 交 `AppHost`）。
 */
import { copyText } from "../../copy-table";
import { destLabel } from "../../global-dests";
import { dispatcher } from "../../keybindings/registry";
import type { AppHost } from "../../ui-feature";
import { CcBusView } from "./views/cc-bus-view";

export function wireBus(host: AppHost): void {
  const { overlays } = host;
  overlays.register("cc-bus", new CcBusView());
  host.head("cc-bus", () => overlays.open("cc-bus"));
  dispatcher.bind("app.open-cc-bus", () => overlays.toggle("cc-bus"));
  host.commands((hint) => [
    { id: "open-cc-bus", group: "open", icon: "bus", title: destLabel("cc-bus"), keywords: copyText("main.cmd.ccBusKeywords"), hint: hint("app.open-cc-bus"), run: () => overlays.open("cc-bus") },
  ]);
}
