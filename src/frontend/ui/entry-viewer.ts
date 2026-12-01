/**
 * **独立查看窗**的入口（`viewer.html?viewer=<sid>&origin=<机器>` 加载它）：按会话 ID 开任意一个会话（在跑的跟着长，已结束的也开得了）。
 *
 * 外壳：细顶栏（收起 / 展开「你说过的话」· `{项目} › {标题}` · 在跑徽标 ｜［恢复 ▾］或［切过去］· 打开目录 · Windows 上在跑的多「终端」）·
 * 左侧「你说过的话」一栏 ＋ 消息流（与历史页右边同一个只读查看器、同一套卡）· 细状态栏 `只读 · {n} 条 · 实时` / `只读 · {n} 条 · 已结束`。
 * 系统标题 `{会话标题} · {状态} · {项目}`（远端再加 `· {机器}`），状态变了跟着改。`Esc` 不关窗。
 *
 * 这一行的事实（标题 · 项目 · 记录在哪 · 在不在跑 · 能做什么）问那台的 `history-list`（`sid` 那一形：只要这一个会话）；
 * 内容按记录读、在跑的订 `session-lines/<sid>` 跟着长（`SessionViewer` 的 `follow`）。
 *
 * 带 `run=<运行>` ⇒ 这扇窗是一个子运行自己的窗口（agent 窗口，`views/agent-window.ts`）。
 *
 * 🔴 本窗的模块图里**没有**设置面板 / 历史页 / 命令栏 —— 判据是 `tests/frontend/ui/entry-graphs.vitest.ts`。
 */
import "./entry-common"; // 全局错误捕获（模块副作用）
import { installGlobalClickDelegation } from "./entry-render-common";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { emit } from "@tauri-apps/api/event";
import { isLocalOrigin, LOCAL, type Machine } from "./ipc/origin";
import { loadTheme } from "./theme";
import { bindErrorToast } from "./backend-errors";
import { dispatcher } from "./keybindings/registry";
import { getKeybindings } from "./keybindings/store";
import { copyText } from "./copy-table";
import { fetchList, type HistoryRow } from "./features/sessions/history/history-list-reads";
import { SessionViewer } from "./features/sessions/record/views/session-viewer";
import { button, setBusy, setDisabled } from "./kit/button";
import { tag } from "./kit/badge";
import { banner } from "./kit/banner";
import { detailOf } from "./kit/detail";
import { icon } from "./kit/icon";
import { splitButton } from "./kit/split-button";
import { defaultPick, pickAsk, resumeAccounts, resumeHint, resumeMenuItems, resumeOff, type ResumeAccounts, type ResumePick } from "./features/sessions/launch/resume-menu";
import { openSession } from "./features/sessions/launch/session-open";
import { standingOf } from "./features/sessions/sessions-where";
import type { Launch } from "./generated/sessions/Launch";
import { openNewSession } from "./features/sessions/launch/new-session";
import { revealInFolder } from "./reveal-in-folder";
import { bringTerminalToFront } from "./features/sessions/tab-session-actions";
import { frontAskFailed, showFrontTold } from "./front-result";
import type { FrontTold } from "./generated/FrontTold";
import type { FrontWindow } from "./generated/FrontWindow";
import { onMachineState } from "./machine-feed";
import { openSettingsWindow } from "./open-settings";
import { connectTerminalOf } from "./settings-dest";
import { SWITCH_TO_SESSION_EVENT } from "./window-events";
import { windowStatus, windowTitle } from "./features/sessions/record/viewer-window-text";
import { frontBlocked, isLive, isUnclear } from "./features/sessions/face-can";
import { bootstrapAgentWindow } from "./features/sessions/views/agent-window";
import { displayNameOf } from "./agent-profile";
import { PORTS } from "./features/ports";
import { installPorts } from "./feature-ports";
import { wirePlanRefs } from "./features/plan/public";

// 功能之间的口（sessions ↔ accounts）：本窗起步先装上（恢复菜单的号 · 登录抽屉 · 新建都要）。
installPorts(PORTS);
// 卡上的格口：正文里的计划编号跟主窗同一段接线登（查看窗也认）。
wirePlanRefs();

// Vite HMR：任何热更新一律整页重载（理由见 `main.ts` 同名那段）。
if (import.meta.hot) {
  import.meta.hot.accept(() => {
    window.location.reload();
  });
}

window.addEventListener("DOMContentLoaded", async () => {
  await loadTheme();
  const q = new URLSearchParams(location.search);
  const sid = q.get("viewer");
  const status = document.getElementById("status-bar");
  if (!sid) {
    if (status) status.textContent = copyText("entryViewer.module.missingParam");
    return;
  }
  // 这个会话在哪台机器上（`history-list` 与会话流的寻址键）。缺 ⇒ 本机。
  const rawOrigin = q.get("origin");
  const origin: Machine = rawOrigin === null || rawOrigin === "" || isLocalOrigin(rawOrigin) ? LOCAL : rawOrigin;
  // 带 `run` ⇒ 这扇窗是这个会话里一个子运行自己的窗口（agent 窗口）。
  const run = q.get("run");
  // 这扇窗也订各台的机器成品：称呼哪台都照那台成品的 `name`（`machineName`），本机远端同一条路；这台的成品一到就重画标题。
  onMachineState((o) => {
    if (o === origin) repaint();
  });
  if (run) {
    await loadKeys();
    await bootstrapAgentWindow(sid, run, origin);
    return;
  }
  await bootstrapViewer(sid, origin);
});

/** 那台的成品到了要重画的那几处（查看窗起好之后才有；agent 窗口没有要重画的）。 */
let repaint: () => void = () => {};

/** 这扇窗也认的那几条快捷键（最小化 · 全屏）＋ 出错提示。 */
async function loadKeys(): Promise<void> {
  installGlobalClickDelegation();
  dispatcher.bind("app.minimize", () => void getCurrentWindow().minimize());
  dispatcher.bind("app.toggle-fullscreen", () => {
    const w = getCurrentWindow();
    void w
      .isFullscreen()
      .then((f) => w.setFullscreen(!f))
      .catch((e) => console.warn("toggle-fullscreen failed:", e));
  });
  dispatcher.applyOverrides(await getKeybindings());
  dispatcher.start();
  bindErrorToast();
}

async function bootstrapViewer(sid: string, origin: Machine): Promise<void> {
  document.body.classList.add("viewer-mode");
  const app = document.getElementById("app");
  const streamRoot = document.getElementById("message-stream");
  const statusEl = document.getElementById("status-bar");
  if (!app || !streamRoot || !statusEl) {
    console.error("viewer: layout containers missing");
    return;
  }
  installGlobalClickDelegation();

  // 细顶栏（`#app` 网格的 top 那一格）。
  const topbar = document.createElement("div");
  topbar.className = "viewer-topbar";
  const sideBtn = button({ label: copyText("sessionViewer.tools.saidLabel"), kind: "icon", icon: "list", hint: copyText("sessionViewer.tools.saidLabel") });
  sideBtn.dataset.role = "side";
  const crumbs = document.createElement("div");
  crumbs.className = "viewer-topbar-title";
  const acts = document.createElement("div");
  acts.className = "viewer-topbar-acts";
  topbar.append(sideBtn, crumbs, acts);
  app.insertBefore(topbar, app.firstChild);

  const viewer = new SessionViewer({ window: { foot: statusEl } });
  streamRoot.replaceChildren(viewer.element);
  sideBtn.addEventListener("click", () => viewer.toggleSide());

  dispatcher.bind("app.minimize", () => void getCurrentWindow().minimize());
  dispatcher.bind("app.toggle-fullscreen", () => {
    const w = getCurrentWindow();
    void w
      .isFullscreen()
      .then((f) => w.setFullscreen(!f))
      .catch((e) => console.warn("toggle-fullscreen failed:", e));
  });
  dispatcher.bind("session.find", () => viewer.openFind());
  dispatcher.applyOverrides(await getKeybindings());
  dispatcher.start();
  bindErrorToast();

  let row: HistoryRow | null;
  try {
    const list = await fetchList(origin, { sid });
    row = list.rows.find((r) => r.sessionId === sid) ?? null;
  } catch (e) {
    viewer.showBanner(banner("error", copyText("sessionViewer.load.failed", { why: String(e) }), [], detailOf(e)));
    return;
  }
  if (!row) {
    // 记录不在了（被删了 / 那台没有这个会话）：顶上一条，窗口照留。
    viewer.showBanner(banner("warn", copyText("viewerWindow.record.gone"), []));
    return;
  }
  const r = row;
  let live: boolean | null = isUnclear(r.face) ? null : isLive(r.face);
  const win = getCurrentWindow();
  const paint = (): void => {
    void win.setTitle(windowTitle(r, live)).catch(() => {});
    crumbs.replaceChildren(...crumbsOf(r, live === true));
    acts.replaceChildren(...actionsOf(r, live === true));
  };
  paint();
  repaint = paint;
  await viewer.load({
    jsonlPath: r.jsonlPath,
    sessionId: r.sessionId,
    displayTitle: r.label,
    origin,
    cwd: r.projectPath,
    suppressBranch: !r.can.fork,
    statusOf: windowStatus,
    follow: {
      sid,
      live: live === true,
      onLive: (l) => {
        live = l;
        paint();
      },
    },
  });
}

/** `{项目} › {标题}` ＋ 在跑的徽标。 */
function crumbsOf(r: HistoryRow, live: boolean): Node[] {
  const project = document.createElement("span");
  project.className = "viewer-topbar-project";
  project.textContent = r.projectName;
  const sep = icon("caretRight", "compact");
  const title = document.createElement("span");
  title.className = "viewer-topbar-label one-line";
  title.textContent = r.label;
  const out: Node[] = [project, sep, title];
  if (live) {
    const b = tag(copyText("runs.state.running"));
    b.dataset.emph = "live";
    out.push(b);
  }
  if (r.agentTag) out.push(tag(r.agentTag));
  return out;
}

/**
 * 顶栏「终端」拉窗：切过去了 ⇒ 什么都不出；分不清是哪个窗口 ⇒ 候选列成菜单（锚在这颗按钮上），挑一个带着它再拉一次；
 * 其余结局底部一条（这扇窗做得了的那几颗按钮；更新 · 重新连接 · 在 cc-monitor 里打开在主窗口做）。
 * 连那一张都没问到（壳那一问失败）⇒ 照壳交来的那一句进失败提示（详情可复制）。
 */
async function viewerFront(b: HTMLElement, r: HistoryRow, origin: Machine, pick: FrontWindow | null = null): Promise<void> {
  let res: FrontTold;
  try {
    res = await bringTerminalToFront(origin, r.sessionId, pick);
  } catch (e) {
    frontAskFailed(e);
    return;
  }
  showFrontTold(
    res,
    { el: b },
    (w) => viewerFront(b, r, origin, w),
    async (a) => {
      if (a.kind === "retry") await viewerFront(b, r, origin);
      else if (a.kind === "connect") await openSettingsWindow(undefined, connectTerminalOf(LOCAL));
      else if (a.kind === "open-in-terminal") await openSession(origin, { what: { kind: "look", sid: r.sessionId }, local: isLocalOrigin(origin) });
    },
    (a) => a.kind !== "update" && a.kind !== "reconnect" && a.kind !== "open-here",
  );
}

/** 右端：［恢复 ▾］或［切过去］· 打开目录（本机）· Windows 上在跑的「终端」。 */
function actionsOf(r: HistoryRow, live: boolean): HTMLElement[] {
  const out: HTMLElement[] = [];
  if (live) {
    // 切过去：主窗口拉前、切到那个会话的标签页（窗口留着）。
    out.push(
      button({
        label: copyText("history.row.switch"),
        kind: "primary",
        size: "compact",
        hint: copyText("history.row.switchHint"),
        onClick: () => void emit(SWITCH_TO_SESSION_EVENT, { sessionId: r.sessionId }).catch((e: unknown) => console.warn("[viewer] 交不给主窗口：", e)),
      }),
    );
  } else {
    out.push(resumeControl(r));
  }
  if (r.reveal) {
    out.push(button({ label: copyText("history.menu.openDir"), kind: "icon", icon: "folder", hint: copyText("history.menu.openDir"), onClick: () => void revealInFolder(r.projectPath) }));
  }
  // 拉前：这扇窗只给拉前（看它的终端 ⇒ 走［切过去］到主窗口）；点得了才给。
  if (live && frontBlocked(r.face) === null) {
    const label = copyText("terminal.head.front");
    out.push(
      button({
        label,
        kind: "icon",
        icon: "front",
        hint: label,
        onClick: (ev) => void viewerFront(ev.currentTarget as HTMLElement, r, r.origin),
      }),
    );
  }
  return out;
}

/** ［恢复 ▾］：与历史页同一个组件；起了 ⇒ 主窗口那边等它出现（窗口留着）；没起 ⇒ 那一句已经说过。 */
function resumeControl(r: HistoryRow): HTMLElement {
  const agent = r.agent;
  if (agent === undefined) return resumeOff(r.can.resumeWhy ?? null);
  const origin = r.origin;
  const pick: ResumePick = defaultPick();
  let accounts: ResumeAccounts = !r.can.accounts
    ? { kind: "none", agentName: r.agentTag ?? displayNameOf(agent) }
    : r.lastAccount
      ? { kind: "list", items: [{ name: r.lastAccount, label: r.lastAccount, quota: null, last: true }] }
      : { kind: "off" };
  let machineRun: Launch | undefined;
  const go = async (): Promise<void> => {
    setBusy(sb.main, copyText("history.resume.busy"));
    try {
      await openSession(origin, { what: { kind: "resume", sid: r.sessionId }, ...pickAsk(pick), local: isLocalOrigin(origin) });
    } finally {
      setBusy(sb.main, null);
    }
  };
  const sb = splitButton({
    label: copyText("history.row.resume"),
    hint: resumeHint(accounts, pick),
    onClick: () => void go(),
    moreLabel: copyText("history.resume.more"),
    items: async () => {
      const [a, where] = await Promise.all([
        resumeAccounts(origin, { agent, hasAccounts: r.can.accounts, agentName: r.agentTag ?? displayNameOf(agent), last: r.lastAccount }),
        standingOf(origin, r.sessionId),
      ]);
      accounts = a;
      machineRun = where?.run;
      sb.main.title = resumeHint(accounts, pick, machineRun);
      return resumeMenuItems({
        accounts,
        pick,
        machineRun,
        onChange: (p) => (sb.main.title = resumeHint(accounts, p, machineRun)),
        newInDir: () => void openNewSession({ origin, cwd: r.projectPath, agent }),
      });
    },
  });
  sb.root.dataset.role = "resume";
  const blocked = r.can.resumeWhy ?? null;
  setDisabled(sb.main, blocked);
  setDisabled(sb.more, blocked);
  return sb.root;
}
