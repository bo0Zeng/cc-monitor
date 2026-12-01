/**
 * 「这台上的 cc-monitor」（后端开关）：本机 ＋ 每台远端各一行，状态 · 起 / 停 · 「随 cc-monitor 退出停止」· 健康。
 * 四格挂在每台机器页「这台上的 cc-monitor」那一折里（`cellsFor`）；本机也有一份，所以不挂在 SSH 配置卡片上。
 *
 * 退出时会发生什么按机器分档（脱没脱离 × 勾没勾），那一句由那台后端出成品（`exit-policy-read` 的 `said`），本文件原样摆、不判哪一档。
 * 那个勾的值住后端所在那台：画之前问（`exit-policy-read`）、改勾交后端写（`exit-policy-set`），画的是写完读回来的那一份，
 * 都经通道直接问那台后端（[`askExitPolicy`] / [`putExitPolicy`]，入参回包都是后端类型生成的）。问不到 ⇒ 勾禁用、那一行不说话 ——
 * 不知道那台机器上是什么就不替它说，更不拿本地缺省值画一个看起来能用的勾。
 */

import { commands } from "../../../ipc/commands";
import { budgetWithin, callTyped } from "../../../ipc/chan-caller";
import { readMachineNames } from "../../../machine-feed";
import type { ExitPolicy } from "../../../generated/sessions/ExitPolicy";
import type { LogTail } from "../../../generated/sessions/LogTail";
import type { HealthFace } from "../../../generated/HealthFace";
import { LOCAL, type Machine } from "../../../ipc/origin";

/** 起/停之后轮询状态的次数与间隔 —— 命令是「发出去就返回」的，不轮询看到的是操作前的状态。 */
const SETTLE_TRIES = 30;
const SETTLE_INTERVAL_MS = 100;
import { toast, failToast } from "../../../kit/toast";
import { resync } from "../../../control-said";
import { resyncSaid } from "../../../resync";
import { emit } from "@tauri-apps/api/event";
import { RESYNC_DONE_EVENT } from "../../../settings/events";
import { makeInfoIcon } from "../../../settings/info-icon";
import { copyText } from "../../../copy-table";
import { confirmDialog, type ConfirmFn, type DialogRow } from "../../../kit/dialog";
import type { InterruptAct } from "../../../generated/InterruptAct";
import { machineName } from "../../../control-said";
import { askInterruptRows } from "../../sessions/asks/public";
import { button } from "../../../kit/button";
import { toggleSwitch } from "../../../kit/switch";
import { readRecordDrift } from "../../sessions/record/public";
import { ccRow } from "../../../settings/cc-row";
import type { MachineState } from "./machine-state";
import type { LocalBackend } from "../../../generated/LocalBackend";
import { sayFailure, sayWithDetail } from "../../../kit/detail";


/** 后端 `exit-policy-read` / `exit-policy-set` 回的那一份里，本区要用的三格（`said` 是成品那一句）。 */
interface ExitAnswer {
  policy: ExitPolicy["state"];
  killOnExit: boolean;
  said: string;
  /** 只在 `unreadable` 时有：复制详情（原话在这里，不在那一句）。 */
  detail: string;
}

/** 后端那一份 ⇒ 本区要用的三格（形状由握手时的形状指纹管，这里不逐格判）。 */
function exitAnswerOf(v: ExitPolicy): ExitAnswer {
  return { policy: v.state, killOnExit: v.killOnExit, said: v.said, detail: v.detail ?? "" };
}

/** 「退出行为」那两问的期限：10 秒。 */
const EXIT_POLICY_BUDGET_MS = 10_000;

/** 问那台机器（本机也一样）「退出行为」的值（`exit-policy-read`，经通道）。失败就抛（那一句 monitor 写好）。 */
async function askExitPolicy(origin: Machine): Promise<ExitAnswer> {
  return exitAnswerOf(await callTyped(origin, "exit-policy-read", {}, budgetWithin(EXIT_POLICY_BUDGET_MS)));
}

/** 交那台机器写那个值：后端 `exit-policy-set`，经通道；回**写完读回来**的那一份。失败就抛。 */
async function putExitPolicy(origin: Machine, kill: boolean): Promise<ExitAnswer> {
  return exitAnswerOf(await callTyped(origin, "exit-policy-set", { killOnExit: kill }, budgetWithin(EXIT_POLICY_BUDGET_MS)));
}

/** 那台后端的 stderr 诊断文件尾部（后端 `backend-log` 的应答）。 */
export type BackendLog = LogTail;

/** 问那台机器的后端要它的诊断文件尾部（经通道、只读面）。失败就抛（一句人话）。 */
async function askBackendLog(origin: Machine): Promise<BackendLog> {
  return await callTyped(origin, "backend-log", {}, budgetWithin(EXIT_POLICY_BUDGET_MS));
}

/** 那一份怎么摆：头一行（路径 · 后端写好的大小 · 截没截）＋ 正文；没落文件（路径与大小一起缺）⇒ 只一行说清。 */
export function backendLogLines(log: BackendLog): { head: string; body: string } {
  if (log.path === null || log.size_text === null) return { head: copyText("backend.log.none"), body: "" };
  const head = copyText("backend.log.head", { path: log.path, size: log.size_text });
  return {
    head: log.truncated ? `${head} ${copyText("backend.log.truncated")}` : head,
    body: log.text === "" ? copyText("rsFilewinChrome.command.newFile") : log.text,
  };
}

/** 一台机那一行的四栏：栏名只在这里写一次，表头与每一格的 `data-col` 都从这张表来。 */
// 做成函数、用到时才取文（顶层不留取文口调用）。
export const BACKEND_COLUMNS = () =>
  [
    ["state", copyText("backend.column.status")],
    ["exit", copyText("backend.column.exit")],
    ["drift", copyText("backend.cc.drift")],
    ["ops", copyText("backend.column.actions")],
  ] as const;
export type BackendColumn = ReturnType<typeof BACKEND_COLUMNS>[number][0];

/** 列表里有、后端清单里没有的那一台 —— 「未登记」那一格的 ⓘ。 */
export const BACKEND_UNREGISTERED_WHY = (): string =>
  copyText("backend.unregistered.why");

/** 宿主往「这台上的 cc-monitor」里挂的东西：插在退出那一行后面的几行 · 底行右侧那一颗。 */
export interface CellsExtra {
  rows?: HTMLElement[];
  trailing?: HTMLElement;
}

/** 一台机在这一区里的身份。`origin` 是唯一键，`title` 只给人看。 */
interface MachineEntry {
  origin: string;
  title: string;
}

/** 停 / 重启那台之前：问会打断什么（经它的会话请求 · 开着看的会话 · 端口转发），有才弹框；在框里取消 ⇒ `false`。 */
async function askBeforeStop(
  origin: Machine,
  what: "stop" | "restart",
  ask: ConfirmFn,
  interrupts: (origin: Machine, act: InterruptAct) => Promise<DialogRow[]>,
): Promise<boolean> {
  const restart = what === "restart";
  const rows = await interrupts(origin, what);
  if (rows.length === 0) return true;
  return ask({
    title: restart
      ? copyText("backend.restart.title", { machine: machineName(origin) })
      : copyText("backend.stop.title", { machine: machineName(origin) }),
    action: restart ? copyText("backend.buildCells.restart") : copyText("composer.input.stop"),
    danger: !restart,
    rows,
  });
}

/**
 * 重启那台后端（「插件」页的［立即重启］经设置登记处的 `restartBackend` 用它）：与这一区那颗［重启］同一条路 ——
 * 问会打断什么 → 有才确认 → 停 → 起。在框里取消 ⇒ `false`；停 / 起没成 ⇒ 抛（那一句壳写好）。
 */
export async function restartBackend(
  origin: Machine,
  deps: { confirm?: ConfirmFn; interrupts?: (origin: Machine, act: InterruptAct) => Promise<DialogRow[]> } = {},
): Promise<boolean> {
  if (!(await askBeforeStop(origin, "restart", deps.confirm ?? confirmDialog, deps.interrupts ?? askInterruptRows))) return false;
  await runBackend(origin, "restart");
  return true;
}

/** 起 / 停 / 重启那台后端（壳那两条，停在前）：停过 ⇒ 回壳写好的那一份结局。没成 ⇒ 抛（那一句壳写好）。 */
async function runBackend(origin: Machine, what: "start" | "stop" | "restart"): Promise<Awaited<ReturnType<typeof commands.backend_stop>> | null> {
  const end = what === "start" ? null : await commands.backend_stop({ origin });
  if (what !== "stop") await commands.backend_start({ origin });
  return end;
}

/**
 * 状态格那一句与在不在：只照成品摆，不按本机 / 远端分两套 —— 壳交来本机那一格（`local`，远端 `null`）：没起来 ⇒ 照它那个词，起来了 ⇒ 在；
 * 没有那一格 ⇒ 照那台的状态成品（`linked` · 名字旁那个词）；成品还没到 ⇒ `null`（说不清，不当断了）。连着时名字旁那个词空 ⇒「运行中」。
 */
function stateFace(local: LocalBackend | null, m: MachineState | null): { on: boolean; word: string } | null {
  const connected = (word: string): string => (word !== "" ? word : copyText("backend.status.connected"));
  if (local !== null) return local.state === "up" ? { on: true, word: connected(m?.word ?? "") } : { on: false, word: local.word };
  if (m === null) return null;
  return { on: m.linked, word: m.linked ? connected(m.word) : m.word };
}

export class BackendSection {
  readonly element: HTMLElement;
  private rows = new Map<string, HTMLElement>();
  /** origin → 那一台的四格容器（挂在那台机器页「这台上的 cc-monitor」那一折里）。重画与起停只认这里。 */
  private cellHosts = new Map<string, HTMLElement>();
  /** origin → 那一台「随 cc-monitor 退出停止」那个开关。 */
  private killSwitches = new Map<string, ReturnType<typeof toggleSwitch>>();


  /** 寄居模式：四格挂在那台机器页「这台上的 cc-monitor」那一折里（`cellsFor`），本块自己的 `element` 只装后端清单里有、机器列表里没有的那几台。 */
  private readonly hosted: boolean;
  private readonly onSummary: ((origin: string, text: string) => void) | undefined;
  private readonly stateOf: ((origin: string) => MachineState | null) | undefined;
  /** origin → 状态格上次照的那两样（离不离线 · 版本）：成品换了一份、这两样没变 ⇒ 不重问。 */
  private readonly paintedOf = new Map<string, string>();
  /** 后端清单（`readMachineNames`）。`null` = 还没问到 —— 那时寄居的四格先不画。 */
  private registered: Set<string> | null = null;

  /** 停之前那一问 · 数会话那一问（注入缝：判据换成同步答 / 假数据）。 */
  private readonly confirm: ConfirmFn;
  private readonly interrupts: (origin: Machine, act: InterruptAct) => Promise<DialogRow[]>;

  constructor(
    opts: {
      headless?: boolean;
      hosted?: boolean;
      confirm?: ConfirmFn;
      interrupts?: (origin: Machine, act: InterruptAct) => Promise<DialogRow[]>;
      /** 状态格每写一次（「这台上的 cc-monitor」折叠头照摆同一句，不另拼）。 */
      onSummary?: (origin: string, text: string) => void;
      /** 那台手上最新那一份成品（各台含本机由本机后端推，`backend_status` 不带）。 */
      stateOf?: (origin: string) => MachineState | null;
    } = {},
  ) {
    this.onSummary = opts.onSummary;
    this.stateOf = opts.stateOf;
    this.hosted = opts.hosted ?? false;
    this.confirm = opts.confirm ?? confirmDialog;
    this.interrupts = opts.interrupts ?? askInterruptRows;
    this.element = document.createElement("div");
    this.element.className = "settings-section backend-section";
    if (!opts.headless) {
      const h = document.createElement("h3");
      h.textContent = copyText("backend.ctor.title");
      this.element.appendChild(h);
    }
    if (!this.hosted) {
      const hint = document.createElement("p");
      hint.className = "settings-hint";
      // 这一句不承诺任何一种退出行为：它按机器分档，住在每一行里、由那台后端出成品。
      hint.textContent = copyText("backend.ctor.intro");
      this.element.appendChild(hint);
      // 表格式四栏：状态 / 退出行为 / 未识别内容 / 操作（`BACKEND_COLUMNS`）。
      this.element.appendChild(BackendSection.columnHead());
    }
    this.list = document.createElement("div");
    this.list.className = "backend-list";
    this.element.appendChild(this.list);
    void this.refresh();
  }

  private list: HTMLElement;

  /**
   * 那台机器页「这台上的 cc-monitor」那一折里的四格：每次调都建一份新的（列表每重建一次来要一次），旧的随旧行摘掉。
   * 这台若正以「列表里没有」的身份挂在本块自己的列表里，那一行当场收掉 —— 一台机只许一份四格。
   */
  cellsFor(origin: string, extra: CellsExtra = {}): HTMLElement {
    this.rows.get(origin)?.remove();
    this.rows.delete(origin);
    const cells = this.buildCells(origin, extra);
    this.paintOne(origin);
    return cells;
  }

  /** 问题行［重试］/［更新］之后：叫那条流当场重拨（断着就不等退避），再问一次状态。失败就抛。 */
  async reconnect(origin: string): Promise<void> {
    await commands.backend_start({ origin });
    await this.paintStatus(origin);
  }

  /** 重问一台（⋯ →「刷新」）。 */
  async refreshOrigin(origin: string): Promise<void> {
    await this.paintStatus(origin);
  }

  /**
   * 那台的成品（`MachineState`）刚换了一份：状态格读的那两样（离不离线 · 版本）真变了才重画、重问；
   * 每一帧都来，别的格变了不关这一格的事。
   */
  machineChanged(origin: string): void {
    if (!this.cellHosts.has(origin)) return;
    if (this.paintedOf.get(origin) === this.paintKey(origin)) return;
    void this.paintStatus(origin);
  }

  /** 状态格照那台成品读的那两样，拼成一个键（还没有成品 ⇒ 空）。 */
  private paintKey(origin: string): string {
    const m = this.stateOf?.(origin) ?? null;
    return m === null ? "" : `${m.offline}|${m.version ?? ""}`;
  }

  /** 画一台：后端清单还没到 ⇒ 等 `refresh`；到了 ⇒ `paintStatus`（清单里没有的它只说没登记）。 */
  private paintOne(origin: string): void {
    if (this.registered === null) return;
    void this.paintStatus(origin);
  }

  /**
   * 列表里有、后端清单里没有（远端模式关着 / 改了配置还没重启 / 重名被后端改了名）。
   * 起 / 停 / 退出行为对它都**没有把手** ⇒ 那几格不摆控件，状态那一格说清为什么。
   */
  private paintUnregistered(origin: string): void {
    const cells = this.cellHosts.get(origin);
    if (!cells) return;
    const state = cells.querySelector<HTMLElement>(".backend-row-state");
    if (state) {
      this.sayState(origin, state, copyText("backend.paintUnregistered.unregistered"));
      state.dataset.on = "unregistered";
      if (state.nextElementSibling?.hasAttribute("data-unregistered-why") !== true) {
        const why = makeInfoIcon(BACKEND_UNREGISTERED_WHY());
        why.dataset.unregisteredWhy = "";
        state.after(why);
      }
    }
    for (const col of ["ops", "exit", "drift"] as const) {
      cells.querySelector<HTMLElement>(`[data-col="${col}"]`)?.replaceChildren();
    }
    cells.querySelector<HTMLElement>('[data-col="state"] .machine-cc-controls')?.replaceChildren();
  }

  /**
   * 重拉机器清单 ＋ 每台的状态。寄居模式下：机器列表那一行来要过四格的只重画；没来要过的（重名被后缀化 · 远端模式关着时列表照样列全部）
   * 在本块自己的列表里另起一行，不丢；列表那一行晚到时由 `cellsFor` 把它收掉。
   */
  async refresh(): Promise<void> {
    const machines = await this.machines();
    this.registered = new Set(machines.map((m) => m.origin));
    this.list.innerHTML = "";
    this.rows.clear();
    for (const m of machines) {
      const hostedCells = this.hosted ? this.cellHosts.get(m.origin) : undefined;
      if (hostedCells?.isConnected) {
        void this.paintStatus(m.origin);
        continue;
      }
      const row = this.buildRow(m);
      this.rows.set(m.origin, row);
      this.list.appendChild(row);
      void this.paintStatus(m.origin);
    }
    if (this.hosted) {
      for (const [origin, cells] of this.cellHosts) {
        if (cells.isConnected && !this.registered.has(origin)) this.paintUnregistered(origin);
      }
    }
  }

  /**
   * 机器清单问本机后端要（`machine-feed.ts`：它的机器表就是源头），不自己按 label 拼。
   * 本机永远在第一行：它只是不走 ssh 的那一台。
   */
  private async machines(): Promise<MachineEntry[]> {
    try {
      const origins = await readMachineNames();
      return origins.map((origin) => ({ origin, title: machineName(origin) }));
    } catch (e) {
      console.warn(`[P2s] 问后端要机器清单失败，只显示本机：${String(e)}`);
      return [{ origin: LOCAL, title: machineName(LOCAL) }];
    }
  }

  /** 四栏的表头。栏名与 `buildRow` 里每一格的 `data-col` 一一对应（`BACKEND_COLUMNS`）。 */
  static columnHead(): HTMLElement {
    const head = document.createElement("div");
    head.className = "settings-hint";
    head.dataset.backendColumns = "head";
    for (const [col, title] of BACKEND_COLUMNS()) {
      const cell = document.createElement("span");
      cell.dataset.col = col;
      cell.textContent = title;
      head.appendChild(cell);
    }
    return head;
  }

  /**
   * 一台机那一行：名字 ＋ 四格。每一格是带 `data-col` 的容器，里面沿用 `.backend-row-*` 类名（判据按类名找）；
   * 分栏这一维走 `data-*`，不新造 CSS 类。
   */
  private buildRow(m: MachineEntry): HTMLElement {
    const row = document.createElement("div");
    row.className = "backend-row";
    row.dataset.origin = m.origin;

    const name = document.createElement("span");
    name.className = "backend-row-name";
    name.textContent = m.title;
    row.appendChild(name);
    row.appendChild(this.buildCells(m.origin));
    return row;
  }

  /** 「重新对齐」：问那台后端 `resync`（整机），结果说一句。 */
  private async realign(origin: string, btn: HTMLButtonElement): Promise<void> {
    btn.disabled = true;
    try {
      const r = await resync(origin);
      toast(copyText("resync.machines.title"), resyncSaid(r), { level: "info" });
      void emit(RESYNC_DONE_EVENT, { origin }); // ㉟①：主窗口标出这台上记录没了的固定条
    } catch (e) {
      failToast(copyText("backend.resync.failed"), e);
    } finally {
      btn.disabled = false;
    }
  }

  /**
   * 「这台上的 cc-monitor」一行一项：状态（版本 · 运行中 · 本次无异常退出 ＋［停止…］［重启］/［启动］）·
   * 随 cc-monitor 退出停止（开关）·（宿主挂进来的几行，如恢复命令）· 未识别内容 · 底行［最近输出］［刷新］…［卸载…］。
   * 每一行的那一格容器带 `data-col`，重画只认它。
   */
  private buildCells(origin: string, extra: CellsExtra = {}): HTMLElement {
    const cells = document.createElement("div");
    cells.dataset.backendCells = origin;
    const col = (name: BackendColumn, row: HTMLElement): HTMLElement => {
      row.dataset.col = name;
      cells.appendChild(row);
      return row;
    };

    // ── 状态 ──
    const help = document.createElement("div");
    const state = document.createElement("span");
    state.className = "backend-row-state";
    state.textContent = copyText("backend.buildCells.querying");
    const sep = document.createElement("span");
    sep.textContent = copyText("kit.text.sep");
    const healthCol = document.createElement("span");
    healthCol.dataset.col = "health";
    const health = document.createElement("span");
    health.className = "backend-row-health";
    healthCol.appendChild(health);
    help.append(state, sep, healthCol);
    const stop = button({ label: copyText("backend.buildCells.stop"), size: "compact", onClick: () => void this.act(origin, "stop") });
    stop.dataset.op = "stop";
    const restart = button({ label: copyText("backend.buildCells.restart"), size: "compact", onClick: () => void this.act(origin, "restart") });
    restart.dataset.op = "restart";
    const start = button({ label: copyText("backend.buildCells.start"), size: "compact", onClick: () => void this.act(origin, "start") });
    start.dataset.op = "start";
    start.style.display = "none";
    col("state", ccRow(copyText("backend.column.status"), help, [stop, restart, start]));

    // ── 随 cc-monitor 退出停止 ──（值问那台的后端要；问到之前开关不可拨。下面那一行是后端的成品 `said`。）
    const kill = toggleSwitch({
      label: copyText("backend.buildCells.exitKills"),
      on: false,
      onChange: (on) => this.toggleKill(origin, on),
    });
    kill.root.classList.add("backend-row-kill");
    kill.input.setAttribute("aria-disabled", "true");
    const exit = document.createElement("div");
    exit.className = "backend-row-exit";
    kill.root.querySelector("span")?.appendChild(exit);
    const exitRow = document.createElement("div");
    exitRow.className = "machine-cc-row";
    exitRow.appendChild(kill.root);
    col("exit", exitRow);
    this.killSwitches.set(origin, kill);

    for (const r of extra.rows ?? []) cells.appendChild(r);

    // ── 未识别内容（那台记下的认不出的会话流种类）──
    const drift = document.createElement("div");
    drift.className = "backend-row-drift";
    col("drift", ccRow(copyText("backend.cc.drift"), drift, []));

    // ── 底行：最近输出 · 刷新 ……… 从 X 卸载… ──
    const ops = document.createElement("div");
    ops.className = "machine-cc-foot";
    const log = button({ label: copyText("backend.buildCells.log"), size: "compact" });
    log.addEventListener("click", () => void this.toggleLog(origin, cells, log));
    // 事件驱动漏了一拍时的手动兜底：这台后端重跑起步那套对齐（会话 · 判死 · tmux · 身份标签 · 账号清单 · 监视）。
    const realign = button({ label: copyText("accountChip.menu.refresh"), size: "compact" });
    realign.addEventListener("click", () => void this.realign(origin, realign));
    const sp = document.createElement("span");
    sp.className = "machine-head-sp";
    ops.append(log, realign, sp);
    if (extra.trailing) ops.appendChild(extra.trailing);
    // 上一次「停」的结局（壳写好的 `said`）；没停过就空着。
    const said = document.createElement("div");
    said.className = "settings-hint";
    said.dataset.stopSaid = "";
    col("ops", ops);
    cells.appendChild(said);

    this.cellHosts.set(origin, cells);
    return cells;
  }

  /**
   * 重画一行的「退出时会发生什么」＋ 那个勾：那一句是后端的成品 `said`。`answer` ＝ 后端答的那一份；`null` ＝ 问不到 ⇒ 勾禁用、那一行不说话。
   */
  private paintExit(origin: string, answer: ExitAnswer | null): void {
    const cells = this.cellHosts.get(origin);
    const el = cells?.querySelector<HTMLElement>(".backend-row-exit");
    const kill = this.killSwitches.get(origin);
    if (!el || !kill) return;
    if (answer === null) {
      kill.input.setAttribute("aria-disabled", "true");
      el.textContent = "";
      el.dataset.exit = "unasked";
      return;
    }
    el.dataset.exit = answer.policy;
    kill.input.removeAttribute("aria-disabled");
    kill.set(answer.killOnExit);
    sayWithDetail(el, answer.said, answer.detail);
  }

  /**
   * 重画一行的「上次崩没崩」：排版后端给的成品（`backend_status` 的 `health`，壳导出的类型；与界面同一个构建，不手核）。长的那一半不进格子：
   * 无记录 ⇒ ⓘ 里说为什么这不等于没崩过；记到过事 ⇒［详情］展开。重画会跑很多遍（`settleStatus`），先摘上一次的附件再挂。
   */
  private paintHealth(origin: string, face: HealthFace): void {
    const col = this.cellHosts.get(origin)?.querySelector<HTMLElement>('[data-col="health"]');
    const el = col?.querySelector<HTMLElement>(".backend-row-health");
    if (!col || !el) return;
    for (const extra of col.querySelectorAll("[data-health-extra]")) extra.remove();
    el.textContent = face.summary;
    el.dataset.health = face.state;
    if (face.why !== null) {
      const why = makeInfoIcon(face.why);
      why.dataset.healthExtra = "why";
      col.appendChild(why);
    }
    if (face.detail !== null) {
      const more = document.createElement("details");
      more.dataset.healthExtra = "detail";
      const sum = document.createElement("summary");
      sum.textContent = copyText("messages.record.expand");
      const body = document.createElement("div");
      body.className = "settings-hint";
      body.textContent = face.detail;
      more.append(sum, body);
      col.appendChild(more);
    }
  }

  /** 点「日志」：没开 ⇒ 取回来摆在四格后面（不进四格本身，栏数不变）；开着 ⇒ 收起。 */
  private async toggleLog(origin: string, cells: HTMLElement, btn: HTMLButtonElement): Promise<void> {
    const open = cells.nextElementSibling as HTMLElement | null;
    if (open?.dataset.backendLog !== undefined) {
      open.remove();
      return;
    }
    const box = document.createElement("div");
    box.dataset.backendLog = origin;
    const head = document.createElement("div");
    head.className = "settings-hint";
    const pre = document.createElement("pre");
    box.append(head, pre);
    btn.disabled = true;
    try {
      const { head: h, body } = backendLogLines(await askBackendLog(origin));
      head.textContent = h;
      pre.textContent = body;
    } catch (e) {
      sayFailure(head, copyText("backend.log.failed"), e);
    } finally {
      btn.disabled = false;
    }
    cells.after(box);
  }

  /**
   * 起 / 停 / 重启一台：两条命令都是发出去就返回 ⇒ 操作期间禁用本行按钮、轮询到状态落定（或超时）再放开；超时不是失败。
   * 停：那台上一次性的 `--resident-stop` 先 SIGTERM、宽限期内等它收尾、还在才强杀，等完才返回；结局在这一行照抄壳写好的那一句（`said`）。
   */
  private async act(origin: string, what: "start" | "stop" | "restart"): Promise<void> {
    const cells = this.cellHosts.get(origin);
    const btns = cells ? [...cells.querySelectorAll<HTMLButtonElement>("[data-op]")] : [];
    for (const b of btns) b.disabled = true;
    // 停 / 重启之前：问一次会打断什么（经它的会话请求 · 开着看的会话 · 端口转发）；有才弹框。
    if (what !== "start" && !(await askBeforeStop(origin, what, this.confirm, this.interrupts))) {
      for (const b of btns) b.disabled = false;
      return;
    }
    const said = cells?.querySelector<HTMLElement>("[data-stop-said]") ?? null;
    if (said) said.textContent = "";
    try {
      const end = await runBackend(origin, what);
      if (end !== null) {
        if (said && what === "stop") said.textContent = end.said;
        console.info(`[P2s] ${origin} stop: ${end.stopped} ${end.pid ?? ""}`);
      }
    } catch (e) {
      failToast(what === "stop" ? copyText("backend.stop.failed") : copyText("backend.start.failed"), e);
    }
    await this.settleStatus(origin, what !== "stop");
    for (const b of btns) b.disabled = false;
  }

  /** 轮询到「通道在不在」与期望一致，或超时。每次都重绘，用户看得到中间态。 */
  private async settleStatus(origin: string, want: boolean): Promise<void> {
    for (let i = 0; i < SETTLE_TRIES; i++) {
      if ((await this.paintStatus(origin)) === want) return;
      // 调度：自链 —— 起 / 停之后等状态落定：上限 30 次 × 100ms，落定即停
      await new Promise((r) => setTimeout(r, SETTLE_INTERVAL_MS));
    }
  }

  /** 拨开关：交那台的后端写，画的是它写完读回来的那一份；存不下 ⇒ 开关退回、说一句。 */
  private async toggleKill(origin: string, want: boolean): Promise<boolean> {
    try {
      await putExitPolicy(origin, want);
      // 开关变了 ⇒ 那句「退出时会发生什么」也变了，同一拍重画。
      void this.paintStatus(origin);
      return true;
    } catch (e) {
      failToast(copyText("backend.policy.saveFailed"), e);
      return false;
    }
  }

  /** 那台后端记下的认不出的会话流：照抄那台写好的那一句；读不到 ⇒ 说读不到。 */
  private async paintDrift(origin: string): Promise<void> {
    const el = this.cellHosts.get(origin)?.querySelector<HTMLElement>(".backend-row-drift");
    if (!el) return;
    try {
      el.textContent = await readRecordDrift(origin);
    } catch {
      el.textContent = copyText("acct.val.unreadable");
    }
  }

  /** 状态格写一句，「这台上的 cc-monitor」折叠头跟着照摆同一句（那一句只在这里拼）。 */
  private sayState(origin: string, state: HTMLElement, text: string): void {
    state.textContent = text;
    this.onSummary?.(origin, text);
  }

  /** 画一次状态，并把「通道在不在」返回给 `settleStatus` 判落定。查不到 · 后端清单里没有它回 `null`。 */
  private async paintStatus(origin: string): Promise<boolean | null> {
    const cells = this.cellHosts.get(origin);
    if (!cells) return null;
    const state = cells.querySelector<HTMLElement>(".backend-row-state");
    if (!state) return null;
    // 后端清单里没有它：那一格只说「未登记」，不问状态、不盖它。
    if (this.registered !== null && !this.registered.has(origin)) {
      this.paintUnregistered(origin);
      return null;
    }
    this.paintedOf.set(origin, this.paintKey(origin));
    try {
      const st = await commands.backend_status({ origin });
      const m = this.stateOf?.(origin) ?? null;
      if (state.nextElementSibling?.hasAttribute("data-unregistered-why")) state.nextElementSibling.remove();
      const face = stateFace(st.local, m);
      if (face === null) {
        // 说不清（那台成品还没到）⇒ 照说「状态不明」，不当它断了；起停那几颗不动。
        this.sayState(origin, state, copyText("runs.state.unknown"));
        delete state.dataset.on;
        // 健康是同一份状态回包里的，照画。
        this.paintHealth(origin, st.health);
        return null;
      }
      const { on, word } = face;
      const ver = m?.version ?? null;
      this.sayState(origin, state, ver ? `${ver}${copyText("kit.text.sep")}${word}` : word);
      state.dataset.on = String(on);
      for (const b of cells.querySelectorAll<HTMLElement>("[data-op]")) b.style.display = (b.dataset.op === "start") === on ? "none" : "";
      if (on) void this.paintDrift(origin);
      // 那个值问那台机器的后端要（**每次现问**，不用上一次的）；问不到就是 `null`。
      let answer: ExitAnswer | null;
      try {
        answer = await askExitPolicy(origin);
      } catch (e) {
        console.warn(`[B2] ${origin} 的退出策略问不到：${String(e)}`);
        answer = null;
      }
      this.paintExit(origin, answer);
      // 健康：同一份状态 JSON，不另问一次。
      this.paintHealth(origin, st.health);
      return on;
    } catch (e) {
      this.sayState(origin, state, copyText("runs.state.unknown"));
      console.warn(`[P2s] ${origin} 状态查询失败：${String(e)}`);
      return null;
    }
  }
}
