/**
 * **单独终端窗口**的入口（`terminal.html?origin=<机器>&terminal=<句柄>&name=<tmux 会话名>&title=<标题>` 加载它）：
 * 整扇窗只装终端面部件（`TerminalPage`，与抽屉 · 「终端」视图同一个），看 URL 里那一台的那个终端。
 * 规矩同 agent 窗口：一个终端一扇（壳按「那台 ＋ 句柄」定窗口名，再点拉前）；终端结束了窗不关（面上照「已结束」画）；退出 app 一起关。
 */
import "./entry-common"; // 全局错误捕获（模块副作用）
import { installGlobalClickDelegation } from "./entry-render-common";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isLocalOrigin, LOCAL, type Machine } from "./ipc/origin";
import { loadTheme } from "./theme";
import { bindErrorToast } from "./backend-errors";
import { dispatcher } from "./keybindings/registry";
import { getKeybindings } from "./keybindings/store";
import { TerminalPage, type Watched } from "./features/sessions/terminals/terminal-page";
import { onMachineUp } from "./machine-feed";

// Vite HMR：任何热更新一律整页重载（理由见 `main.ts` 同名那段）。
if (import.meta.hot) {
  import.meta.hot.accept(() => {
    window.location.reload();
  });
}

window.addEventListener("DOMContentLoaded", async () => {
  await loadTheme();
  const q = new URLSearchParams(location.search);
  const terminal = q.get("terminal");
  const root = document.getElementById("terminal-window");
  // 壳开这扇窗时恒带句柄；缺了 ⇒ 不是壳开的，什么都不挂。
  if (!terminal || !root) return;
  const raw = q.get("origin");
  const origin: Machine = raw === null || raw === "" || isLocalOrigin(raw) ? LOCAL : raw;
  const watched: Watched = { kind: "slot", origin, terminal, name: q.get("name") ?? "", title: q.get("title") ?? "" };
  installGlobalClickDelegation();
  dispatcher.bind("app.minimize", () => void getCurrentWindow().minimize());
  dispatcher.applyOverrides(await getKeybindings());
  dispatcher.start();
  bindErrorToast();
  // 离开输入框 ⇒ 焦点回空闲处（什么都不在）；空闲时 Enter 进这一页的输入框（同主窗口会话页那一下：同一个动作 · 同一个作用范围）。
  const page: TerminalPage = new TerminalPage({ active: () => watched, focusStream: () => (document.activeElement as HTMLElement | null)?.blur() });
  dispatcher.bind("composer.focus", () => page.focus());
  root.replaceChildren(page.el);
  // 那台断开又连上 ⇒ 实时自己重新订上。
  onMachineUp((o) => page.machineUp(o));
  page.sessionChanged();
  page.setVisible(true);
});
