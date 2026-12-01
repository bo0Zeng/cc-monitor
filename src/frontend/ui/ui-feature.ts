/**
 * **界面登记处的形状**：一个功能在界面上挂的东西，只登在它自己文件夹里的四份字面量里，
 * 汇总处（栏顶入口清单 · 快捷键表 · 快捷键总览 · 设置面板 · `main.ts`）照汇总表拼、不点名功能。
 *
 * 四份分开住，是因为读它们的窗口不一样：
 * - `features/<f>/index.ts` ⇒ [`UiFeature`]：栏顶入口 · 快捷键动作 · 快捷键总览里的行。每扇窗都读（栏顶清单 · 快捷键表在每扇窗的模块图里），只许引文案与类型。
 * - `features/<f>/settings-hook.ts` ⇒ [`UiSettings`]：设置窗里的几样。只设置面板读（那几块会引到快捷键分派器，住进上一份就成环）。
 * - `features/<f>/mount.ts` ⇒ [`UiMount`]：主窗口接线。只 `main.ts` 读（带着计划页这类引渲染栈的视图，不许进设置窗 · 查看窗）。
 * - `features/<f>/port.ts` ⇒ [`UiPorts`]：功能之间要对方的口（sessions ↔ accounts 不互相 import）。主窗 · 设置窗 · 查看窗起步时
 *   经 `feature-ports.ts::installPorts` 装上，用的那一处经那一份取（起会话 · 登录抽屉的调用链深、查看窗没有宿主，不往下传）。
 *
 * 主区（标签页栏 · 消息流 · 会话头 · 输入框 · 底部抽屉）归一个功能：它登 `body`，拿 [`ShellHost`]（`main.ts` 自己建的那几样）建好主区、
 * 交回 [`SessionsBody`]。别的功能登 `mount`，拿到的 [`AppHost`] ＝ 壳 ＋ 主区交出来的那几样。
 * 不做生命周期、不做依赖注入：`body` · `mount` 只在主窗口开页时各跑一次。
 */
import type { Changed, Topic } from "./changed-stream";
import type { EventHandlers } from "./events";
import type { ChoresMerged } from "./generated/machines/ChoresMerged";
import type { ManualItem } from "./generated/sessions/ManualItem";
import type { AgentsPanel } from "./features/sessions/agents-panel";
import type { FirstRun } from "./generated/machines/FirstRun";
import type { HeadEntry, HeadId } from "./global-dests";
import type { DialogRow } from "./kit/dialog";
import type { Action } from "./keybindings/actions";
import type { SettingsTarget } from "./open-settings";
import type { OverlayRouter } from "./overlay-router";
import type { SettingsRouter } from "./settings/router";
import type { Command } from "./views/command-bar";
import type { KeysRow } from "./views/keys-overview";
import type { NeedsBook } from "./features/sessions/asks/needs-book";
import type { SessionHeadHost } from "./features/sessions/session-head";
import type { TabManager } from "./features/sessions/tabs";
import type { AccountsState } from "./features/accounts/accounts";
import type { FileWindowTarget } from "./features/files/file-window";
import type { DrawerHandle } from "./kit/drawer";
import type { LoginStartReq } from "./generated/sessions/LoginStartReq";
import type { RotationStrategiesReply } from "./generated/accounts/RotationStrategiesReply";
import type { FeaturesMatrixReply } from "./generated/machines/FeaturesMatrixReply";
import type { FeatureColumn } from "./generated/machines/FeatureColumn";
import { budgetWithin, callTyped } from "./ipc/chan-caller";
import { LOCAL, isLocalOrigin, type Machine } from "./ipc/origin";

/**
 * 一个功能的命令在面板里分几段时，后面那一段的格名（`main.ts` 的 `commandsOf(name, cell)` 照它挑）：`views` 跟在计划之后（并排监控那一类视图）。
 * 住这里不住 `main.ts`：功能经宿主登命令，不许引 `main.ts`。
 */
export type CommandCell = "views";

/**
 * 按「功能名 ＋ 格名」挑（栏顶清单 · 快捷键表 · 快捷键总览 · 命令面板都经这一处）：`owners` 里名为 `name` 的那几份登记，
 * 各自 `items` 取出的那几样里 `cell` 等于格名的，照那几份登记的先后、同一份里照登的先后；不给格名 ⇒ 没带 `cell` 的那几样（无格段）。
 */
export function pickCell<O extends { readonly name: string }, T extends { readonly cell?: string }>(
  owners: readonly O[],
  items: (owner: O) => readonly T[] | undefined,
  name: string,
  cell?: T["cell"],
): T[] {
  return owners.filter((o) => o.name === name).flatMap((o) => (items(o) ?? []).filter((e) => e.cell === cell));
}

// ── 插件开没开：本机后端 `features-matrix` 那一份成品记在这里，各汇总处照 [`onAt`] · [`onAny`] 摆入口 ──

/** `features-matrix` 等多久。 */
const MATRIX_BUDGET_MS = 5_000;

let matrix: FeaturesMatrixReply | null = null;
let matrixFailed: unknown = null;
let asking: Promise<void> | null = null;
let askAgain = false;
const movedFns = new Set<() => void>();

/** 别台最近一次读到的那一列（矩阵只报连着的台：那台断开了 ⇒ 照它最近一次读到的摆，入口不跳）。 */
const lastSeen = new Map<string, FeatureColumn>();

/** 那台那一列：头一列是本机，别台照名字；这一份里没有（断开了）⇒ 最近一次读到的那一列；从没读到过 ⇒ `undefined`。 */
function columnOf(origin: Machine): FeatureColumn | undefined {
  if (matrix === null) return undefined;
  if (isLocalOrigin(origin)) return matrix.columns[0];
  return matrix.columns.slice(1).find((c) => c.machine === origin) ?? lastSeen.get(origin);
}

/** 此刻算数的各列：这一份回包里的，加上断开了的那几台最近一次读到的。 */
function columnsNow(): FeatureColumn[] {
  if (matrix === null) return [];
  const here = new Set(matrix.columns.slice(1).map((c) => c.machine));
  return [...matrix.columns, ...[...lastSeen.values()].filter((c) => !here.has(c.machine))];
}

/** 那一列说得清（没带那一句、或带了也有格）。 */
const clear = (c: FeatureColumn): boolean => c.said === undefined || c.cells.length > 0;

/** 那台那个插件开着：那一列里那一格是 `on`。那一列没有 · 说不清 ⇒ 当开着（用的时候由那台说）。 */
export function onAt(origin: Machine, name: string): boolean {
  const c = columnOf(origin);
  if (c === undefined || !clear(c)) return true;
  return c.cells.some((x) => x.name === name && x.state === "on");
}

/** 有一台开着（全局入口照它）：书是空的 ⇒ 开着；说不清的那几列不算。 */
export function onAny(name: string): boolean {
  const cols = columnsNow().filter(clear);
  if (cols.length === 0) return true;
  return cols.some((c) => c.cells.some((x) => x.name === name && x.state === "on"));
}

/** 同 [`pickCell`]，那个功能各台都不开 ⇒ 一样都不挑。 */
export function pickOn<O extends { readonly name: string }, T extends { readonly cell?: string }>(
  owners: readonly O[],
  items: (owner: O) => readonly T[] | undefined,
  name: string,
  cell?: T["cell"],
): T[] {
  return onAny(name) ? pickCell(owners, items, name, cell) : [];
}

/** 书此刻那一份：最近一次回包（没问到过 ⇒ `null`）· 最近一次问不到的那一份（成了 ⇒ `null`）。 */
export function featuresBook(): { reply: FeaturesMatrixReply | null; failed: unknown } {
  return { reply: matrix, failed: matrixFailed };
}

/** 书换了一份（回包跟上一份不同 · 问不到 ⇄ 问到了）。回退订函数。 */
export function onFeaturesMoved(fn: () => void): () => void {
  movedFns.add(fn);
  return () => void movedFns.delete(fn);
}

/** 重问一次；问着时又叫 ⇒ 问完再问一次（不并发）。 */
export function refreshFeatures(): Promise<void> {
  if (asking !== null) {
    askAgain = true;
    return asking;
  }
  asking = (async () => {
    do {
      askAgain = false;
      const before = JSON.stringify([matrix, matrixFailed === null]);
      try {
        matrix = await callTyped(LOCAL, "features-matrix", {}, budgetWithin(MATRIX_BUDGET_MS));
        matrixFailed = null;
        for (const c of matrix.columns.slice(1)) if (clear(c)) lastSeen.set(c.machine, c);
      } catch (e) {
        console.warn("[features] 问不到各台的插件开关：", e);
        matrixFailed = e;
      }
      if (JSON.stringify([matrix, matrixFailed === null]) !== before)
        for (const fn of [...movedFns]) {
          // 一个听的人抛了不连累别的、不断补问。
          try {
            fn();
          } catch (e) {
            console.warn("[features] 书换了之后那一处没画成：", e);
          }
        }
    } while (askAgain);
  })().finally(() => {
    asking = null;
  });
  return asking;
}

/**
 * 跟着各台走：`subscribe` 是各台状态的推送（`machine-feed.ts::onMachineState`：连上 · 断开 · 机器表改了都推一帧），
 * 每来一帧重问一次；先问一次。由窗口起步时交（主窗口 · 设置窗各一次），本文件不引推送那一层（每扇窗都读本文件）。回退订函数。
 */
export function watchFeatures(subscribe: (each: (origin: string) => void) => () => void): () => void {
  const off = subscribe(() => void refreshFeatures());
  void refreshFeatures();
  return off;
}

/**
 * 跟着一台走的那几行（机器页「这台上的 cc-monitor」里功能登的）：那台没开那个插件 ⇒ 那一行摘下、原位留一个空记号（开了再换回去，
 * 不灰着摆）；书还没问到过 ⇒ 都先不摆、不发第一发，等书到了照它摆；问不到 ⇒ 说不清，照摆。`load` 是那一页每次第一次可见时调的：
 * 开着的那几行重发第一发，藏着时没发的开了再补；书一变照它重摆（只订一次，那几行都不在页上了就退订）。
 */
export function rowsAt(
  origin: Machine,
  made: readonly { readonly name: string; readonly row: HTMLElement; load(): void }[],
): { rows: HTMLElement[]; load(): void } {
  const known = (): boolean => matrix !== null || matrixFailed !== null;
  const loaded = new Set<HTMLElement>();
  const marks = new Map(made.map((r) => [r.row, document.createComment(r.name)]));
  const apply = (): void => {
    for (const r of made) {
      const on = known() && onAt(origin, r.name);
      const mark = marks.get(r.row)!;
      if (on && mark.parentNode !== null) mark.replaceWith(r.row);
      if (!on && r.row.parentNode !== null) r.row.replaceWith(mark);
      if (on && !loaded.has(r.row)) {
        loaded.add(r.row);
        r.load();
      }
    }
  };
  let subscribed = false;
  return {
    rows: made.map((r) => r.row),
    load: () => {
      loaded.clear();
      apply();
      if (subscribed) return;
      subscribed = true;
      const off = onFeaturesMoved(() => {
        if (made.every((r) => !r.row.isConnected && !marks.get(r.row)!.isConnected)) return off();
        apply();
      });
    },
  };
}

/** 仅供测试：书清空。 */
export function __resetFeaturesForTests(): void {
  matrix = null;
  matrixFailed = null;
  lastSeen.clear();
  asking = null;
  askAgain = false;
  movedFns.clear();
}

/** 每扇窗都读的那一份：栏顶入口（head）· 快捷键动作（actions）· 快捷键总览里的行（keys）。 */
export interface UiFeature {
  readonly name: string;
  /** 栏顶入口：接在栏顶清单里这个功能那一格（先后见 `global-dests.ts`）。 */
  readonly head?: readonly HeadEntry[];
  /** 快捷键动作：接在快捷键表里这个功能那一格（先后见 `keybindings/actions.ts`）。 */
  readonly actions?: readonly Action[];
  /** 快捷键总览（`?`）里的行：带格名，接在总览里这个功能那一格（先后见 `views/keys-overview.ts`）；不登 ⇒ 总览里没有这几个动作。 */
  readonly keys?: readonly KeysRow[];
}

/** 机器页里跟着当前机器搬的一块（同一时刻只在一台的页上）。 */
export interface MachineBlock {
  /** 本机页 · 远端页 · 两边都有。 */
  readonly appliesTo: "local" | "remote" | "both";
  /** 归机器页的哪一栏。 */
  readonly tab: "acct" | "rot" | "term";
  readonly title: () => string;
  /** 构造零 I/O；`loadNow` 是第一发，那台的页第一次可见时调。 */
  readonly make: () => { element: HTMLElement; loadNow(): void };
}

/** 外观页里的一块（不带标题行，标题只给出错兜底那一块用）。 */
export interface AppearanceBlock {
  readonly title: () => string;
  readonly build: (written: () => void) => HTMLElement;
}

/** 机器页「这台上的 cc-monitor」里的一行：那一页第一次可见时 `load`。 */
export type MachineRow = (origin: Machine) => { row: HTMLElement; load(): void };

/** 设置窗读的那一份。 */
export interface UiSettings {
  readonly name: string;
  readonly machineBlocks?: readonly MachineBlock[];
  readonly machineRows?: readonly MachineRow[];
  /** 目的地的锚点是这个功能的 ⇒ 接走、回 `true`。 */
  readonly focus?: (anchor: string | undefined) => boolean;
  /** 通用页「行为」那一组里跟在两个开关后面的几行：那一页第一次可见时建（这台用不上 ⇒ `null`，不占位）。 */
  readonly behaviorRows?: readonly (() => Promise<HTMLElement | null>)[];
  /** 外观页快捷键那一节之后的几块；`written` ＝ 存好了、告诉主窗口重读。 */
  readonly appearanceBlocks?: readonly AppearanceBlock[];
  /** 这个功能自己的整页（左栏里的顶层页与它们的子页）：面板建好路由器后交一次 [`SettingsPagesHost`]。 */
  readonly pages?: (host: SettingsPagesHost) => SettingsPages;
  /** 退出 cc-monitor 会断哪几个会话（［现在重启］的确认框照它列行；面板照登的先后拼）。 */
  readonly exitInterrupts?: () => Promise<DialogRow[]>;
  /** 重启那台后端（问会打断什么 → 有才确认 → 停 → 起）；在框里取消 ⇒ `false`。「插件」页的［现在重启］用它；至多一个功能登。 */
  readonly restartBackend?: (origin: Machine) => Promise<boolean>;
}

/** 机器页里跟着当前机器搬的一块，已由面板建好（构造失败的那块没有 `load`）。 */
export interface PlacedBlock {
  readonly appliesTo: MachineBlock["appliesTo"];
  readonly tab: MachineBlock["tab"];
  readonly el: HTMLElement;
  readonly load?: () => void;
}

/** 设置面板交给有整页的功能的那几样。 */
export interface SettingsPagesHost {
  readonly router: SettingsRouter;
  /** 分区块隔离：构造时抛 ⇒ 就地一块「此区块加载失败」。 */
  safeBlock(title: string, build: () => HTMLElement, opts?: { untitled?: boolean }): HTMLElement;
  /** 那一页第一次可见时才放的 I/O（每次打开设置重算）。 */
  onFirstVisit(pageId: string, load: () => void): void;
  /** 那一页登过的首次可见只留这一份（同一页重注册时）。 */
  resetFirstVisit(pageId: string, load: () => void): void;
  /** 这一次打开里那一页可见过没有。 */
  visited(pageId: string): boolean;
  /** 那一页没了：它的登记与「可见过」一起清。 */
  forget(pageId: string): void;
  /** 落一个目的地（同设置窗收到的）。 */
  goTo(t: SettingsTarget): void;
  /** 这个功能的页注册上来了 · 读完了：还在等的那个目的地再落一次。 */
  pagesChanged(): void;
  /** 机器页里跟着当前机器搬的那几块（别的功能登的与公共的，照摆的先后）。 */
  machineBlocks(): PlacedBlock[];
  /** 那台「这台上的 cc-monitor」里跟在起会话那两格之后的几行；`load` 是它们的第一发。 */
  machineRows(origin: Machine): { rows: HTMLElement[]; load(): void };
  /** 「文件与数据」本机那一块「Claude 目录」：建 · 第一发。 */
  readonly claudeDir: { build(): HTMLElement; load(): void };
}

/** 有整页的功能回给面板的口子。 */
export interface SettingsPages {
  /** 每次打开设置窗。 */
  open(): void;
  /** 目的地落在这个功能的哪一页：不归它 ⇒ `null`；页还没注册上来 ⇒ `"wait"`（注册了面板再问）。 */
  pageOf(t: SettingsTarget): string | "wait" | null;
  /** 面板已切到那一页：它接走了 ⇒ `true`；没接走 ⇒ 高亮兜底的那一处（没有 ⇒ `null`）。 */
  land(t: SettingsTarget, pageId: string): true | HTMLElement | null;
}

/** `main.ts` 自己建的那几样（壳）：先交主区那个功能的 `body`，再并进 [`AppHost`] 交各功能的 `mount`。 */
export interface ShellHost {
  /** 主区的两个容器：标签页栏 · 消息流。 */
  readonly main: { readonly tabBar: HTMLElement; readonly stream: HTMLElement };
  /** 顶层视图的开关。 */
  readonly overlays: OverlayRouter;
  /** 状态栏：`lead` ＝ 消息之后、空白之前那一格（待办）；`chip` ＝ 竖线前那一组（会话的几枚）；`divider` ＝ 竖线本身；`el` ＝ 整条。 */
  readonly status: { readonly el: HTMLElement; lead(el: HTMLElement): void; chip(el: HTMLElement): void; readonly divider: HTMLElement };
  /** 底部抽屉里 agent 那一页（登 `agents` 的那个功能建，`main.ts` 在建主区之前建好交来）。 */
  readonly agents: AgentsPanel;
  /** 那台的某个主题变了（订的主题 ＝ 各功能登的；同一主题照登的先后）。 */
  onChanged(topic: Topic, fn: (origin: Machine, change: Changed) => void): void;
  /** 机器表新添了几台。 */
  onMachinesAdded(fn: (added: readonly Machine[]) => void): void;
  /** 栏顶入口那一颗点了做什么。 */
  head(id: HeadId, run: (anchor: HTMLButtonElement) => void): void;
  /** 替栏顶那一颗点一下（谁接的照 `head` 登的）。 */
  runHead(id: HeadId, anchor: HTMLButtonElement): void;
  /** 命令面板里这个功能的几条（`hint` ＝ 那个动作此刻的键；接在面板里这个功能那一格，带 `cell` ⇒ 接在那个格名那一格）。 */
  commands(fn: (hint: (action: string) => string | undefined) => Command[], cell?: CommandCell): void;
  /** 设置窗改过、广播之后（主窗口重读主题与键位之外各功能要重读的）。 */
  settingsApplied(fn: () => void): void;
  /** 会话流的订阅都登记好之后（frontend-ready 之前）。 */
  ready(fn: () => void): void;
}

/** 主区那个功能（`body`）建好交回给别的功能的那几样。 */
export interface SessionsSurface {
  /** 标签管理。 */
  readonly tabs: TabManager;
  /** 「需手动」的账。 */
  readonly needs: NeedsBook;
  /** 会话头：重画；它那一枚标由谁出（后挂的盖过先挂的）。 */
  readonly sessionHead: { render(): void; mark(fn: SessionHeadHost["planMark"]): void };
  /** 栏顶那一颗的按钮（命令面板开的弹层锚在它上面；用到时才取）。 */
  headAnchor(id: HeadId): HTMLElement;
  /** 状态栏「待办 N」问谁（主区建那一枚、照它问；登上那一刻问第一次）。 */
  chores(read: () => Promise<ChoresMerged>): void;
  /** 空态「开始用」卡问谁（问不到 ⇒ `null`）· 点「跳过」找谁（登上那一刻问第一次）。 */
  firstRun(src: { read(): Promise<FirstRun | null>; skip(): Promise<void> }): void;
  /** 标签页的集合 · 状态变了（同一拍里先于主区自己那几处重画）。 */
  onTabsChanged(fn: () => void): void;
  /** 「需手动」里会话外那一行（带 `fix`）点了怎么修。 */
  needsFix(fn: (origin: Machine, item: ManualItem) => void): void;
}

/** `body` 交回的全部：给别的功能的那几样，加上 `main.ts` 订会话流要的。 */
export interface SessionsBody extends SessionsSurface {
  /** 会话流那几格的处理（主题那一格由 `main.ts` 照各功能登的分发）。 */
  readonly events: Omit<EventHandlers, "onChanged">;
  /** 机器表动了（会话那一侧；新添的几台另交各功能 `onMachinesAdded`）。 */
  machinesMoved(now: readonly Machine[], added: readonly Machine[], dropped: readonly Machine[]): void;
  /** 订阅都登记好、各功能 `ready` 跑完之后：建起步那一格，回上次所在的会话（frontend-ready 先发它）。 */
  started(): string | null;
  /** 只在 DEV 的探针：键位装好之后、订会话流之前等它（生产构建里什么都不做）。 */
  probe(): Promise<void>;
}

/** 交给各功能 mount 的：壳 ＋ 主区交出来的。 */
export type AppHost = ShellHost & SessionsSurface;

/**
 * 主窗口读的那一份：主区那个功能登 `body`（恰一个），底部抽屉里 agent 那一页（连状态栏那一枚）由恰一个功能登 `agents`
 * （主区建在各功能 `mount` 之前、又要这一页 ⇒ 同 `body` 是建主区之前的一格），别的登 `mount`（主窗口接线）。
 */
export interface UiMount {
  readonly name: string;
  readonly body?: (shell: ShellHost) => SessionsBody;
  readonly agents?: () => AgentsPanel;
  readonly mount?: (host: AppHost) => void;
}

/** accounts 交给别的功能的口（sessions 要：起会话 · 恢复菜单 · 选不了号时那一条［登录…］）。 */
export interface AccountsPort {
  /** 那台 `agent` 那一家的账号清单（不入 store；失败 ⇒ `available:false`）。 */
  readonly accountsOf: (origin: Machine, agent: string) => Promise<AccountsState>;
  /** 开登录抽屉（开着另一个 ⇒ 先关那一个）。 */
  readonly openLoginDrawer: (spec: { origin: Machine; target: LoginStartReq; onDone?: () => void }) => DrawerHandle;
  /** 那台的轮换策略目录。 */
  readonly strategies: (origin: Machine) => Promise<RotationStrategiesReply>;
}

/** sessions 交给别的功能的口（accounts 要：登录抽屉开终端）。 */
export interface SessionsPort {
  /** 在这台开一个终端窗口跑 `origin` 那台的那一行；这台开不了终端窗口 ⇒ 已说过、答 `false`；别的没成 ⇒ 抛。 */
  readonly openTerminal: (origin: Machine, command: string) => Promise<boolean>;
}

/** files 交给别的功能的口（accounts · machines · assets 要：在文件窗口里打开那台的一处）。 */
export interface FilesPort {
  /** 在那台开文件窗口（落点见 `features/files/file-window.ts`）；没开成 ⇒ 已出声、答 `false`。 */
  readonly openFileWindow: (machine: string, at?: FileWindowTarget) => Promise<boolean>;
}

/** 一个功能交出的口（`features/<f>/port.ts` 登这一形）；每样口恰一个功能交。 */
export interface UiPorts {
  readonly name: string;
  readonly accounts?: AccountsPort;
  readonly sessions?: SessionsPort;
  readonly files?: FilesPort;
}
