/**
 * 设置窗「文件与数据」页：两栏 —— 待办（角标）· cc-monitor 放了什么。
 *
 * - 待办：顶上一行总数 ＋［全部重查］；按机器分段（照各台成品的先后键），段头 机器名 · 那台的数 ·［打开该机器］；
 *   每件一行：状态点 · 名字 · 类的小标签 · 下一行 文件位置小标签 ＋ 一句现状 · 主按钮。断开的那台：「{machine} 离线 · 未检查」。
 *   今天的件来自那台后端的 `data-report`（要装 / 要装 · 可选）；单件里每一格都照那份成品画，界面不判。
 * - cc-monitor 放了什么：机器 chip 切换；本机先「Claude 目录」（宿主交进来那一块），再「改过你的文件」（每处 改了什么 · 撤回在哪 ［前往］），
 *   再「cc-monitor 的文件」：照那台 `data-report` 的 `own` 排（本机远端同一套行，`own-block.ts`；本机那一台由本机后端连 monitor 数据目录
 *   里界面自己那几样与网页引擎目录一起答）；每行「写了多少 · 每分钟」两格另问那台 `own-io` 填（断开 · 那台没有这条命令 · 问失败 ⇒ 置灰带原因）；
 *   本机后面再接宿主交进来的本地存储与卸载说明。
 * - 一趟只问本机后端一次（`data-reads.ts::readChores`）：它问到各台的 `data-report`、件数合成一份；左栏角标与顶上那一行 ＝ 那一份合计
 *   （没问到的那台不计）；主窗口状态栏读同一个数。
 * 构造零 I/O：宿主在这一页第一次可见时调 [`loadNow`]；之后［全部重查］显式补一刀（切页不重读，不轮询）。
 */
import { tabs } from "../../../../kit/tabs";
import { button, setBusy } from "../../../../kit/button";
import { countBadge } from "../../../../kit/badge";
import { banner } from "../../../../kit/banner";
import { copyText } from "../../../../copy-table";
import { failSaid } from "../../../../kit/detail";
import { writeClipboard } from "../../../../clipboard";
import { isLocalOrigin, LOCAL, type Machine } from "../../../../ipc/origin";
import { budgetWithin, callTyped, machineName } from "../../../../ipc/chan-caller";
import { markChore, readChores, readOwnIo, recallDataReport, type Chore, type ChoreCounts, type DataReport } from "./data-reads";
import { fillIo, ownBlock, openCell } from "./own-block";
import { systemOpenButton } from "./data-section";
import { choreRow, countTags } from "../../../sessions/asks/public";
import { fold } from "../../../../kit/fold";
import { failToast } from "../../../../kit/toast";
import { filesPort } from "../../../../feature-ports";
import type { SettingsTarget } from "../../../../open-settings";
import { commands } from "../../../../ipc/commands";
import { confirmDialog, type ConfirmFn } from "../../../../kit/dialog";
import type { ChangedFile } from "../../../../generated/machines/ChangedFile";
import type { ChangedAct } from "../../../../generated/machines/ChangedAct";

export type DataTab = "chores" | "placed";

/** 从别处带进来时段头高亮多久（与设置窗跳锚点同值）。 */
const FOCUS_HIGHLIGHT_MS = 1500;
/** 撤回一份项目 MCP 配置：读一份 · 写回一份 · 摘一笔装记录，10 秒。 */
const REVERT_BUDGET_MS = 10_000;

export interface DataPageHost {
  /** 本机「Claude 目录」那一块（宿主建、宿主存）。 */
  claudeDir: HTMLElement;
  /** 本机「cc-monitor 的文件」后面接的界面这一侧那一块（本地存储 · 卸载说明；宿主建，接在那台 `own` 那一块后面）。 */
  ownFiles: HTMLElement;
  /** 跳到设置窗里那一页那一栏那一节。 */
  goTo: (t: SettingsTarget) => void;
  /** 左栏角标（各台合计的 `badge`）。 */
  setBadge: (n: number) => void;
  /** 删 · 覆盖整份之前问一句（不给 ⇒ `confirmDialog`；判据注入替身）。 */
  confirm?: ConfirmFn;
}

/** 一台这一趟的结果：读到 · 读不到（那一句 ＋ 本机后端记着的上次那一份，没有 ⇒ `null`）。 */
type Reading = { ok: true; report: DataReport } | { ok: false; why: string; last: Awaited<ReturnType<typeof recallDataReport>> };

interface MachineEntry {
  origin: Machine;
  /** 叫什么：每次读都现问（那台的成品可能晚到，先叫「机器不明」、到了就换），不抄一份。 */
  readonly name: string;
}

const machineOf = (origin: Machine): MachineEntry => ({
  origin,
  get name() {
    return machineName(origin);
  },
});

export class DataPage {
  readonly element: HTMLElement;
  private readonly host: DataPageHost;
  private tab: DataTab = "chores";
  private readonly tabStrip: HTMLElement;
  private readonly choresPane: HTMLElement;
  private readonly placedPane: HTMLElement;
  private readonly chips: HTMLElement;
  private readonly changedBox: HTMLElement;
  private readonly offlineBar: HTMLElement;
  /** 只在本机 chip 上出现的两块（Claude 目录带段头 · 本地存储与卸载说明）。 */
  private readonly localClaude: HTMLElement;
  private readonly localOwn: HTMLElement;
  /** 「cc-monitor 的文件」段头 ＋ 那台后端家里那一块（照那台 `data-report` 的 `own` 排，本机远端都是）。 */
  private readonly ownFiles: HTMLElement;
  private readonly ownBody: HTMLElement;
  private machines: MachineEntry[] = [machineOf(LOCAL)];
  private readings = new Map<Machine, Reading>();
  /** 读成的那几台合起来的件数（本机后端合的；没合成 ⇒ `null`，顶上不出数）。 */
  private total: ChoreCounts | null = null;
  private picked: Machine = LOCAL;
  /** 点过复制、那台还没认出已做的那几件（界面只多记这一样）。键 ＝ 机器 ＋ 件。 */
  private readonly copied = new Set<string>();
  /** 展开着的那几件（重画不收起）。 */
  private readonly openRows = new Set<string>();
  /** 带进来的「滚到那台」还没落（那一段还没画出来）。 */
  private pendingFocus: Machine | null = null;
  private generation = 0;
  /** 撤回 · 不再列出那一问还在飞的那几行（键 ＝ 机器 ＋ 路径）：按钮禁用。 */
  private readonly inFlight = new Set<string>();

  constructor(host: DataPageHost) {
    this.host = host;
    const root = document.createElement("div");
    root.className = "data-page";
    this.element = root;

    this.tabStrip = document.createElement("div");
    this.tabStrip.className = "data-tabs";
    root.appendChild(this.tabStrip);

    // ── 待办 ──
    this.choresPane = document.createElement("div");
    this.choresPane.className = "data-pane";
    this.choresPane.dataset.pane = "chores";
    root.appendChild(this.choresPane);

    // ── cc-monitor 放了什么 ──
    this.placedPane = document.createElement("div");
    this.placedPane.className = "data-pane";
    this.placedPane.dataset.pane = "placed";
    this.chips = document.createElement("div");
    this.chips.className = "data-chips";
    this.offlineBar = document.createElement("div");
    this.offlineBar.className = "data-offline";
    this.offlineBar.hidden = true;
    const claudeHead = section(copyText("dataPage.claudeDir.title"), copyText("dataPage.claudeDir.sub"));
    const changedHead = section(copyText("dataPage.changed.title"), copyText("dataPage.changed.sub"));
    this.changedBox = document.createElement("div");
    this.changedBox.className = "data-card";
    const pasted = document.createElement("div");
    pasted.className = "settings-hint";
    pasted.textContent = copyText("dataPage.changed.pasted");
    const ownHead = section(copyText("dataPage.own.title"), copyText("dataPage.own.sub"));
    this.localClaude = document.createElement("div");
    this.localClaude.className = "data-local-only";
    this.localClaude.append(claudeHead, host.claudeDir);
    this.ownFiles = document.createElement("div");
    this.ownFiles.className = "data-own-files";
    this.ownBody = document.createElement("div");
    this.ownFiles.append(ownHead, this.ownBody);
    this.localOwn = document.createElement("div");
    this.localOwn.className = "data-local-only";
    this.localOwn.append(host.ownFiles);
    this.placedPane.append(this.chips, this.offlineBar, this.localClaude, changedHead, this.changedBox, pasted, this.ownFiles, this.localOwn);
    root.appendChild(this.placedPane);

    this.paintTabs(0);
    this.showTab();
    this.paintChores();
    this.paintPlaced();
  }

  /** 第一次可见 / 每次切进来：读机器表，再逐台问一次。 */
  loadNow(): void {
    void this.refresh();
  }

  /** 带目的地进来：直达那一栏。 */
  openTab(t: DataTab): void {
    this.tab = t;
    this.showTab();
  }

  /**
   * 带目的地进来：`chores:<origin>` ⇒ 待办那一栏、滚到那台那一段、段头高亮 1.5 秒；`placed:<origin>` ⇒ 放了什么那一栏、选中那台。
   * 那台那一段还没画出来（机器表 / 那台还没读回）⇒ 记着，读回来再落。
   */
  focus(anchor: string): void {
    const [kind, ...rest] = anchor.split(":");
    const origin = rest.join(":");
    if (kind === "placed") {
      this.picked = origin;
      this.openTab("placed");
      this.paintPlaced();
      return;
    }
    if (kind !== "chores") return;
    this.openTab("chores");
    this.pendingFocus = origin;
    this.landFocus();
  }

  private landFocus(): void {
    const origin = this.pendingFocus;
    if (origin === null) return;
    const sec = [...this.choresPane.querySelectorAll<HTMLElement>(".data-machine")].find((e) => e.dataset.machine === origin);
    if (!sec || !this.readings.has(origin)) return;
    this.pendingFocus = null;
    sec.scrollIntoView?.({ block: "start" });
    const head = sec.querySelector<HTMLElement>(".data-machine-head");
    head?.classList.add("settings-highlight");
    // 调度：一次性 —— 段头高亮 1.5 秒后摘掉
    window.setTimeout(() => head?.classList.remove("settings-highlight"), FOCUS_HIGHLIGHT_MS);
  }

  private async refresh(): Promise<void> {
    const gen = ++this.generation;
    let got: Awaited<ReturnType<typeof readChores>> | null = null;
    let why = "";
    try {
      got = await readChores();
      // 列哪几台照回包（本机后端照它的机器表每台必列，没答上的带那台那一句）；整问失败 ⇒ 照上一趟列的。
      this.machines = got.machines.map((m) => machineOf(m.origin));
    } catch (e) {
      // 整问失败：通道写好的那一句；JS 自己抛的原文不上屏（进控制台），摆「读不到」。
      why = failSaid(copyText("acct.val.unreadable"), e);
    }
    if (gen !== this.generation) return;
    await Promise.all(
      this.machines.map(async (m) => {
        const at = got?.machines.find((x) => x.origin === m.origin);
        const r: Reading = at?.report ? { ok: true, report: at.report } : { ok: false, why: at?.said ?? why, last: await recallDataReport(m.origin) };
        if (gen !== this.generation) return;
        this.readings.set(m.origin, r);
        this.dropCopied(m.origin, r);
      }),
    );
    if (gen !== this.generation) return;
    const total = got?.total ?? null;
    this.total = total;
    this.host.setBadge(total?.badge ?? 0);
    this.paintTabs(total?.badge ?? 0);
    this.paintChores();
    this.paintPlaced();
    this.landFocus();
  }

  /** 问那台 `own-io`、填那一块的两格（置灰与原因由 `readOwnIo` 交）。块已换掉 ⇒ 不填。 */
  private async fillOwnIo(block: HTMLElement, origin: Machine): Promise<void> {
    const fill = await readOwnIo(origin);
    if (block.isConnected) fillIo(block, fill);
  }

  private paintTabs(total: number): void {
    const strip = tabs<DataTab>({
      items: [
        { key: "chores", label: copyText("dataPage.tab.chores") },
        { key: "placed", label: copyText("dataPage.tab.placed") },
      ],
      current: this.tab,
      label: copyText("dataPage.tab.aria"),
      onChange: (k) => {
        this.tab = k;
        this.showTab();
      },
    });
    const badge = countBadge(total, "warn");
    if (badge) strip.querySelector('[data-key="chores"]')?.appendChild(badge);
    this.tabStrip.replaceChildren(strip);
  }

  private showTab(): void {
    this.choresPane.hidden = this.tab !== "chores";
    this.placedPane.hidden = this.tab !== "placed";
  }

  // ── 待办 ──────────────────────────────────────────────────────────────

  private key(origin: Machine, id: string): string {
    return `${origin}\u0000${id}`;
  }

  /** 那台不再说「要做」的那几件，「已复制 · 等你贴」那一枚摘掉（界面只多记这一样）。 */
  private dropCopied(origin: Machine, r: Reading): void {
    if (!r.ok) return;
    for (const c of r.report.todo) if (c.state !== "todo") this.copied.delete(this.key(origin, c.id));
  }

  private paintChores(): void {
    const pane = this.choresPane;
    pane.replaceChildren();
    const head = document.createElement("div");
    head.className = "data-summary";
    if (this.total) {
      const lead = document.createElement("span");
      lead.textContent = copyText("dataPage.chores.open", { n: this.total.open });
      head.append(lead, ...countTags(this.total));
    }
    const sp = document.createElement("span");
    sp.className = "data-sp";
    head.appendChild(sp);
    head.appendChild(button({ label: copyText("dataPage.chores.recheck"), icon: "refresh", kind: "ghost", size: "compact", onClick: () => void this.refresh() }));
    pane.appendChild(head);
    // 照各台成品的先后键排（同一档照机器表）；没读成的那几台排最后。
    const rank = (m: MachineEntry): number => {
      const r = this.readings.get(m.origin);
      return r?.ok ? r.report.rank : Number.MAX_SAFE_INTEGER;
    };
    const order = [...this.machines].sort((a, b) => rank(a) - rank(b));
    for (const m of order) pane.appendChild(this.machineSection(m));
  }

  private machineSection(m: MachineEntry): HTMLElement {
    const sec = document.createElement("section");
    sec.className = "data-machine";
    sec.dataset.machine = m.origin;
    const head = document.createElement("div");
    head.className = "data-machine-head";
    const name = document.createElement("span");
    name.className = "data-machine-name";
    name.textContent = m.name;
    head.appendChild(name);
    const r = this.readings.get(m.origin);
    if (r?.ok) head.append(...countTags(r.report.counts));
    const sp = document.createElement("span");
    sp.className = "data-sp";
    head.appendChild(sp);
    head.appendChild(
      button({
        label: copyText("dataPage.chores.openMachine"),
        kind: "ghost",
        size: "compact",
        onClick: () => this.host.goTo({ machine: m.origin }),
      }),
    );
    sec.appendChild(head);
    if (!r) {
      sec.appendChild(note(copyText("kit.state.reading")));
      return sec;
    }
    if (!r.ok) {
      sec.appendChild(note(copyText("dataPage.placed.offline", { machine: m.name })));
      return sec;
    }
    // 「已认出 …」只照那台写好的 `newlyDone`（新认出做成的那几件，判法住后端 `chores::recognize`），页上不记上一趟、不比前后。
    const seen = r.report.todo.filter((c) => c.newlyDone).map((c) => c.name);
    if (seen.length) {
      const ok = document.createElement("div");
      ok.className = "data-recognized";
      ok.textContent = copyText("dataPage.chores.recognized", { names: seen.join(copyText("plan.page.listSep")) });
      sec.appendChild(ok);
    }
    const active = r.report.todo.filter((c) => c.state !== "done" && c.state !== "declined");
    const done = r.report.todo.filter((c) => c.state === "done");
    const declined = r.report.todo.filter((c) => c.state === "declined");
    const card = document.createElement("div");
    card.className = "data-card";
    if (active.length === 0) card.appendChild(note(copyText("dataPage.chores.noneOn", { machine: m.name })));
    for (const c of active) card.appendChild(this.row(m.origin, c));
    for (const [list, which, title] of [
      [done, "done", copyText("dataPage.chores.doneN", { n: done.length })],
      [declined, "declined", copyText("dataPage.chores.declinedN", { n: declined.length })],
    ] as const) {
      if (!list.length) continue;
      const k = this.key(m.origin, `\u0000${which}`);
      const inner = document.createElement("div");
      for (const c of list) inner.appendChild(this.row(m.origin, c));
      card.appendChild(fold({ title, open: this.openRows.has(k), body: inner, bare: true, onToggle: (o) => (o ? this.openRows.add(k) : this.openRows.delete(k)) }));
    }
    sec.appendChild(card);
    return sec;
  }

  private row(origin: Machine, c: Chore): HTMLElement {
    const k = this.key(origin, c.id);
    return choreRow(c, {
      open: this.openRows.has(k),
      copied: this.copied.has(k),
      onToggle: (o) => {
        if (o) this.openRows.add(k);
        else this.openRows.delete(k);
        this.paintChores();
      },
      onCopied: (text, ids) => void this.copyFor(origin, text, ids),
      onGo: (x) => this.go(origin, x),
      onOpenFile: (path) => this.reveal(origin, path),
      onDecline: (x, yes) => void this.decline(origin, x, yes),
      onRecheck: () => void this.refresh(),
    });
  }

  /** 那台上的一份文件：开文件窗口定位到它（「待办」那一件要改的那份 · 改过之后撤不回的那一份）。 */
  private reveal(origin: Machine, path: string): void {
    void filesPort().openFileWindow(origin, { revealFile: path });
  }

  private async copyFor(origin: Machine, text: string, ids: string[]): Promise<void> {
    try {
      await writeClipboard(text);
    } catch (e) {
      failToast(copyText("detail.act.failed"), e, { level: "error" });
      return;
    }
    for (const id of ids) this.copied.add(this.key(origin, id));
    this.paintChores();
  }

  private go(origin: Machine, c: Chore): void {
    if (c.action === "how" && c.howUrl) {
      void commands.os_open({ kind: "url", url: c.howUrl }).catch((e: unknown) => console.warn("[data-page] os_open howUrl failed:", e));
      return;
    }
    const g = c.go;
    if (!g) return;
    this.host.goTo(g.page === "machine" ? { machine: origin, tab: g.tab, anchor: g.anchor } : { page: g.page, anchor: g.anchor });
  }

  /**
   * 一行就地的那一下（撤回 · 不再列出）：先问一句（删整份 · 覆盖整份 · 原文一起丢各照那一句），点了头才问那台；
   * 在飞时那一行的按钮禁用；成不成都重读一次（那台的清单才是准的）。
   */
  private async act(origin: Machine, c: ChangedFile, a: ChangedAct): Promise<void> {
    if (a.does === "reveal") {
      this.reveal(origin, c.path);
      return;
    }
    const key = this.key(origin, c.path);
    if (this.inFlight.has(key)) return;
    const ask = this.host.confirm ?? confirmDialog;
    if (a.ask !== null && !(await ask({ ...a.ask, danger: true }))) return;
    this.inFlight.add(key);
    this.paintPlaced();
    const at = isLocalOrigin(origin) ? LOCAL : origin;
    try {
      // 那台判、写：撤回先摘记录再写文件（成了就是两样都成了，没成整趟报错）；不再列出只摘记录。
      if (a.does === "forget") await callTyped(at, "mcp-project-forget", { file: c.path }, budgetWithin(REVERT_BUDGET_MS));
      else await callTyped(at, "mcp-project-revert", { file: c.path }, budgetWithin(REVERT_BUDGET_MS));
    } catch (e) {
      failToast(a.label, e, { level: "error" });
    } finally {
      this.inFlight.delete(key);
    }
    await this.refresh();
  }

  private async decline(origin: Machine, c: Chore, yes: boolean): Promise<void> {
    try {
      await markChore(origin, { op: yes ? "decline" : "undecline", id: c.id });
    } catch (e) {
      failToast(copyText("dataPage.chore.markFailed"), e, { level: "error" });
      return;
    }
    await this.refresh();
  }

  // ── cc-monitor 放了什么 ────────────────────────────────────────────────────

  private paintPlaced(): void {
    this.chips.replaceChildren(
      ...this.machines.map((m) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "data-chip";
        b.textContent = m.name;
        b.setAttribute("aria-pressed", String(m.origin === this.picked));
        b.addEventListener("click", () => {
          this.picked = m.origin;
          this.paintPlaced();
        });
        return b;
      }),
    );
    const local = isLocalOrigin(this.picked);
    this.localClaude.hidden = !local;
    this.localOwn.hidden = !local;
    // 段头本机总在（本地存储那一块挂在它下面）；远端那台读回之前不出。
    this.ownFiles.hidden = !local;
    this.ownBody.replaceChildren();
    const r = this.readings.get(this.picked);
    const name = this.machines.find((m) => m.origin === this.picked)?.name ?? this.picked;
    this.offlineBar.hidden = !(r && !r.ok);
    if (r && !r.ok) {
      const said = r.last ? copyText("dataPage.placed.stale", { machine: name, seen: r.last.seen.said }) : copyText("dataPage.placed.offline", { machine: name });
      this.offlineBar.replaceChildren(
        banner("warn", said, [button({ label: copyText("front.act.retry"), size: "compact", onClick: () => void this.refresh() })]),
      );
    }
    this.changedBox.replaceChildren();
    if (!r) {
      this.changedBox.appendChild(note(copyText("kit.state.reading")));
      return;
    }
    // 断开的那台：有上次的就照上次的画（警告条说多旧），没有就照实说读不到。
    const report = r.ok ? r.report : r.last?.report;
    if (!report) {
      this.changedBox.appendChild(note(copyText("acct.val.unreadable")));
      return;
    }
    this.ownFiles.hidden = false;
    const origin = this.picked;
    // 「在文件窗口里打开」本机远端同一颗（不在盘上 · 断开都置灰、提示照后端那一句）；本机那台前面多一颗系统打开。
    const actions = openCell(
      r.ok ? { open: (abs) => void filesPort().openFileWindow(origin, { revealFile: abs }) } : { offline: r.why },
      local ? systemOpenButton : undefined,
    );
    // 本机那一台的 `own` 连同界面自己那几样（本机后端一起答），本机远端同一块、不另起标题。
    const block = ownBlock(report.own, actions);
    this.ownBody.replaceChildren(block);
    // 写了多少 · 每分钟：连着的那台再问它的 `own-io`；断开的不问、置灰带那台没问到的那一句。
    if (r.ok) void this.fillOwnIo(block, origin);
    else fillIo(block, { grey: r.why });
    if (report.changedFiles.length === 0) {
      this.changedBox.appendChild(note(copyText("hostKey.compare.none")));
      return;
    }
    for (const c of report.changedFiles) {
      const row = document.createElement("div");
      row.className = "data-item";
      const body = document.createElement("div");
      body.className = "data-item-body";
      const path = document.createElement("div");
      path.className = "data-item-path";
      // 那台写的就是 `~/…` 那一形（`footprint/data.rs::changed`），照抄。
      path.textContent = c.path;
      const what = document.createElement("div");
      what.className = "data-item-sub";
      what.textContent = c.undo ? copyText("dataPage.changed.line", { what: c.what, where: undoWhere(c.undo) }) : c.what;
      body.append(path, what);
      row.appendChild(body);
      const undo = c.undo;
      const busy = this.inFlight.has(this.key(origin, c.path));
      const acts = c.acts ?? [];
      // cc-monitor 改过的项目 MCP 配置：那几颗按钮（字 · 问的那一句）那台写好（撤得回 ⇒ 撤回；之后又被改过 ⇒ 打开 · 不再列出）。
      for (const a of acts) row.appendChild(inFlight(button({ label: a.label, size: "compact", onClick: () => void this.act(origin, c, a) }), busy && a.ask !== null));
      if (acts.length === 0 && undo) {
        row.appendChild(
          button({
            label: copyText("dataPage.changed.go"),
            size: "compact",
            onClick: () => this.host.goTo(undo.page === "machine" ? { machine: this.picked, tab: undo.tab, anchor: undo.anchor } : { page: undo.page, anchor: undo.anchor }),
          }),
        );
      }
      this.changedBox.appendChild(row);
    }
  }
}

/** 那一问还在飞 ⇒ 按钮转圈、不可再点（字不换）。 */
function inFlight(b: HTMLButtonElement, busy: boolean): HTMLButtonElement {
  if (busy) setBusy(b, b.textContent ?? "");
  return b;
}

/** 撤回在哪（按后端给的页 · 栏取那一句）。 */
function undoWhere(u: { page: string; tab?: string }): string {
  if (u.page === "ext") return copyText("dataPage.undo.ext");
  if (u.page === "machine" && u.tab === "config") return copyText("dataPage.undo.config");
  return u.page;
}

function section(title: string, sub: string): HTMLElement {
  const h = document.createElement("div");
  h.className = "data-section-head";
  const t = document.createElement("span");
  t.className = "data-section-title";
  t.textContent = title;
  const s = document.createElement("span");
  s.className = "settings-hint";
  s.textContent = sub;
  h.append(t, s);
  return h;
}

function note(text: string): HTMLElement {
  const d = document.createElement("div");
  d.className = "settings-hint data-note";
  d.textContent = text;
  return d;
}
