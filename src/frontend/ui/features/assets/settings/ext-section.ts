/**
 * 设置顶层页「扩展」：跨机器的 skill 与 MCP，一张表 ＋ 一个抽屉。
 *
 * 交互链路：看到（一行一个条目，每台机器一个点；有备注的行带一个记号）→ 点开（右侧抽屉：备注 ＋ 每台一行，展开成它的各处）
 * → 机器那一行的「装到…」或某一处的「卸载」→ 在确认卡上确认（装到哪在卡上选）。
 *
 * # 本文件只画、只问
 *
 * - 每格的点、那台上的各处（全局一行 ＋ 每个装着它的项目一行）与各自的态和「卸载」、「装到…」从哪台拿哪一版、
 *   能装到哪几处（不能选的为什么）、建议的那一处 —— 全是后端 `ext-list` 答的，这里照着画，不比较、不推断。
 * - 装：确认卡由本机后端当枢纽拼（`ext-hub-preview`，带用户在卡上选的那一处）；确认时交回卡上的记号（`ext-hub-apply`）；
 *   看过之后变了 ⇒ 后端答 `stale`，卡上说一句、给「重看」。卸：问被卸的那一台（`ext-uninstall-*`）。
 * - 备注：自带扩展的内置备注照画；用户写的经本机后端记进它的目录（`ext-note-set`），写完让本机后端同步一趟各台。
 * - 要加钩子的那一个（自带的 cc-bus）：抽屉里每台一行、行里每家一份钩子状态与要加的内容（声明了信任的那一家再带信任那一句与要加的那一段），问那台后端（`hooks-diag`，抽屉打开时问一次），
 *   界面不读那几份文件、也不写它们。
 * - MCP 那几行每台的小标（需登录 · 断开）与抽屉里那一行：随 `ext-list` 一条来（各台那一格 `mcp`：本机后端问到那台的 `mcp-read` 成品，
 *   界面不逐台问），哪一种、那一句、悬停那一截、原话都是那台写好的；停用不画（按项目记的，一格一台说不清是哪个项目）。
 *   需登录那一条的［登录…］：那一格里写好的解法各一颗（解法 `fix` 是那台写好的 `login-start` 入参），开登录抽屉。
 * - 做完之后重读那张表（远端那台先让本机后端对它同步一趟），点自己变；不轮询。
 */
import { copyText } from "../../../copy-table";
import { button } from "../../../kit/button";
import { el } from "../../../kit/el";
import { icon, type IconName } from "../../../kit/icon";
import { LOCAL, type Machine } from "../../../ipc/origin";
import { syncAssets } from "../assets-sync-reads";
import { filesPort } from "../../../feature-ports";
import { buildPasteBlock } from "../../../kit/paste-block";
import { fetchHooksReport, type FamilyHooks, type HookTone, type HooksReport } from "../../bus/public";
import {
  extHubApply,
  extHubPreview,
  extList,
  extNoteSet,
  extUninstallApply,
  extUninstallPreview,
  type ExtManyCard,
  type ExtCell,
  type ExtList,
  type ExtLoc,
  type ExtMachine,
  type ExtPlace,
  type ExtRow,
  type ExtUninstallCard,
  mcpOf,
  type McpEntry,
} from "../ext-reads";
import { copyDetailButton, saidOf, sayFailure } from "../../../kit/detail";
import { write } from "../../../ipc/write";
import { place } from "../../../kit/morph";
import { accountAvatarEl } from "../../../account-color";
import { openLoginDrawer } from "../../accounts/public";

type KindFilter = "all" | ExtRow["kind"];

/** 点的样式类（逐字写出：CSS 对账按字面认类名）。 */
const DOT_CLASS: Record<ExtCell["state"], string> = {
  same: "ext-dot is-same",
  differs: "ext-dot is-differs",
  missing: "ext-dot is-missing",
  project: "ext-dot is-project",
  off: "ext-dot is-off",
};

/** 钩子那一行的语气类（逐字写出，同上）。 */
const TONE_CLASS: Record<HookTone, string> = {
  ok: "ext-hook-state is-ok",
  bad: "ext-hook-state is-bad",
  unknown: "ext-hook-state is-unknown",
};

const DOT_ICON: Record<ExtCell["state"], IconName> = { same: "success", differs: "half", missing: "ring", project: "folder", off: "stop" };

/** MCP 那一格右上角的小标（哪一种由那台后端的 `mcp-read` 定：`mark`）。 */
const MARK_CLASS: Record<NonNullable<McpEntry["mark"]>, string> = {
  needsLogin: "ext-dot-mark is-login",
  failed: "ext-dot-mark is-fail",
};

/** 一格的点：态 ⇒ Phosphor 图标（代码画，颜色随 `DOT_CLASS`）；`mark` ⇒ 右上角一个小标；悬停 / 图例那一句由调用方给。 */
export function dotOf(state: ExtCell["state"], mark: McpEntry["mark"] = null): HTMLSpanElement {
  const d = el("span", DOT_CLASS[state]);
  const glyph = el("span", "ext-dot-glyph");
  glyph.appendChild(icon(DOT_ICON[state], "compact"));
  if (mark !== null) glyph.appendChild(el("span", MARK_CLASS[mark]));
  d.appendChild(glyph);
  return d;
}

/** 那一条的小标在悬停里那一截（后端写好的字）。 */
function markTip(e: McpEntry): string | null {
  if (e.mark === "failed") return e.failed?.tip ?? null;
  if (e.mark === "needsLogin") return e.login?.tip ?? null;
  return null;
}

/** 一处叫什么：全局 · 某个项目。 */
export function locText(at: ExtLoc): string {
  return at.level === "user" ? copyText("extPage.loc.user") : copyText("extPage.loc.project", { dir: at.dir });
}

/** 两处是不是同一处（卡上那一项选中没有）。 */
function sameLoc(a: ExtLoc, b: ExtLoc): boolean {
  return a.level === "user" ? b.level === "user" : b.level === "project" && a.dir === b.dir;
}

/** 这台在通道上叫什么（本机后端那一台 = `LOCAL`）。 */
function originOf(m: ExtMachine): Machine {
  return m.here || m.key === null ? LOCAL : m.key;
}

/** 界面自己的行键（只当 DOM 键与展开键，不往回发）：同名的两家各一行、同名插件几个来源各一行，所以带上行上的家与来源。 */
function rowKey(r: ExtRow): string {
  const named = r.agent === undefined ? `${r.kind}/${r.name}` : `${r.agent}/${r.kind}/${r.name}`;
  // 分隔用 `|`：那一家的写法里常带 `@`（`名字@市场`），用它会与名字里带 `@` 的行撞键。
  // 来源不明（旧对端，没有来源键）的那一行与有来源的同名行分开：键里留一个空来源。
  const base = r.source === undefined ? named : `${named}|${r.source.key ?? ""}`;
  // 同名不一致、后端拆成几行的：各带第几份。
  return r.variant === undefined ? base : `${base}#${r.variant}`;
}

/** 抽屉里一台机器那一行的键（临时状态按它记）。 */
function machineKey(m: ExtMachine): string {
  return m.here ? "" : (m.key ?? m.name);
}

/** 这一行过不过筛（名字 / 简介里含搜的字，种类对得上）。 */
export function passes(r: ExtRow, query: string, kind: KindFilter): boolean {
  if (kind !== "all" && r.kind !== kind) return false;
  const q = query.trim().toLowerCase();
  return q === "" || r.name.toLowerCase().includes(q) || (r.about ?? "").toLowerCase().includes(q);
}

/** 出错那一句说的是哪个动作。 */
type ExtVerb = "install" | "uninstall";

/** 一问没成 ⇒ 给人看的那一句：「装到 / 从…卸载 <那台> 失败：」＋ 那台后端说的那句本身（结局由统一写口判，`stale` 只决定给不给「重看」）。 */
function failLine(why: string, verb: ExtVerb, m: ExtMachine): string {
  const machine = m.name;
  return verb === "install" ? copyText("extPage.error.install", { machine, said: why }) : copyText("extPage.error.uninstall", { machine, said: why });
}

/** 抽屉里一台机器那一行的临时状态：打开的确认卡 · 在路上 · 那一句出错的话（整句，带动作与机器）· 做完那一句。 */
interface Slot {
  card?: { kind: "remove"; at: ExtLoc; card: ExtUninstallCard | null };
  busy?: boolean;
  /** `unsure` ⇒ 不知道那台做没做（那一句是后端写好的「结果未知」）：中性提示行，不挂错样式。 */
  error?: { text: string; stale: boolean; unsure?: boolean; again?: () => void };
  done?: string;
}

/** 抽屉里「装到 N 台」那一张卡：勾上的那几台 · 用户选的那一处 · 本机后端并好的那一张卡 · 只填一次的值 · 各台结局。 */
interface Install {
  /** 勾上的那几台（键同 [`machineKey`]）。 */
  picked: Set<string>;
  /** 用户选的那一处；`null` ＝ 照后端建议。 */
  place: ExtLoc | null;
  card: ExtManyCard | null;
  loading: boolean;
  /** 那一问没成那一句。 */
  error: string | null;
  fill: Record<string, Record<string, string>>;
  busy: boolean;
  /** 各台这一趟的结局（成了那一句 · 没成那一句 ＋ 那一台的原话，进那一行的复制详情）。 */
  results: Map<string, { ok: boolean; text: string; detail?: string | null }>;
}

const freshInstall = (): Install => ({ picked: new Set(), place: null, card: null, loading: false, error: null, fill: {}, busy: false, results: new Map() });

/** 一台的钩子状态：在问 · 问到了 · 问不出来。 */
type HookSlot = { kind: "loading" } | { kind: "report"; report: HooksReport } | { kind: "failed"; said: string };

export class ExtSection {
  readonly element: HTMLElement;
  private readonly status: HTMLElement;
  private readonly table: HTMLElement;
  private readonly drawer: HTMLElement;
  private list: ExtList | null = null;
  /** `list` 除各台 MCP 那一格以外的那一串（重读回来一字不差 ⇒ 不重画）· 各台 MCP 那一格的那一串（只它变了 ⇒ 只重建 MCP 那几行）。 */
  private listWire = "";
  private mcpWire = "";
  /** 这一份表里各行建好的那一行（按 `list.rows` 里那一项认）：筛选只挑行往表里放，不重建；换了一份表才清。 */
  private readonly rowEls = new Map<ExtRow, HTMLElement>();
  /** 表顶「cc-monitor 认得」那一组的组头（建一次，按身份留在原地）。 */
  private knownHead: HTMLElement | null = null;
  private query = "";
  private kind: KindFilter = "all";
  private openKey: string | null = null;
  private slots = new Map<string, Slot>();
  private install: Install = freshInstall();
  private hooks = new Map<string, HookSlot>();
  /** 备注正在改（那一段草稿；`null` = 没在改）· 写备注那一问没成时那一句。 */
  private noteDraft: string | null = null;
  private noteError: string | null = null;
  private seq = 0;

  constructor() {
    this.element = el("div", "ext-page");
    const main = el("div", "ext-main");
    const bar = el("div", "ext-toolbar");
    const search = el("input", "ext-search");
    search.type = "search";
    search.placeholder = copyText("extPage.search.placeholder");
    search.setAttribute("aria-label", copyText("extPage.search.aria"));
    search.addEventListener("input", () => {
      this.query = search.value;
      this.renderTable();
    });
    bar.appendChild(search);
    const filter = el("div", "ext-filter");
    const kinds: [KindFilter, string][] = [
      ["all", copyText("extPage.filter.all")],
      ["skill", copyText("mobPlus.row.skills")],
      ["mcp", copyText("extPage.filter.mcp")],
      ["plugin", copyText("beExt.kind.plugin")],
    ];
    for (const [k, label] of kinds) {
      const b = button({ label, onClick: () => {
        this.kind = k;
        for (const c of filter.children) c.classList.toggle("is-active", c === b);
        this.renderTable();
      } });
      b.classList.toggle("is-active", k === "all");
      filter.appendChild(b);
    }
    bar.appendChild(filter);
    main.appendChild(bar);
    this.status = el("div", "settings-hint ext-status");
    main.appendChild(this.status);
    this.table = el("div", "ext-table");
    main.appendChild(this.table);
    this.element.appendChild(main);
    this.drawer = el("aside", "ext-drawer");
    this.drawer.hidden = true;
    this.element.appendChild(this.drawer);
  }

  /** 这一页变可见：先画本机后端手上那一份（算「来看了一次」），再让它同步一趟各台、重读。 */
  loadNow(): void {
    void this.reload(true, null);
  }

  /** 重读那张表；`sync` = 先让本机后端对那台（`LOCAL` = 各台）同步一趟。 */
  private async reload(visit: boolean, sync: Machine | null): Promise<void> {
    const my = ++this.seq;
    if (!this.list) this.status.textContent = copyText("kit.state.reading");
    try {
      const synced = sync === null ? "" : await this.syncOnce(sync);
      const list = await extList(visit);
      if (my !== this.seq) return;
      // 进页先画手上那份、同步完再读一遍：两份常常一样 ⇒ 一样就不重画（几百行 × 十几台，整张表建一遍上百毫秒）。
      // 各台 MCP 那一格单算一串：只它变了 ⇒ 别的行原样留着（行按 `list.rows` 那一项认，表留旧的那一份、只换各台那几格）。
      const wire = JSON.stringify({ ...list, machines: list.machines.map((m) => ({ ...m, mcp: null })) });
      const mcpWire = JSON.stringify(list.machines.map((m) => m.mcp ?? null));
      const changed = wire !== this.listWire;
      const mcpChanged = mcpWire !== this.mcpWire;
      if (changed) {
        this.list = list;
        this.listWire = wire;
        this.rowEls.clear();
      } else if (mcpChanged && this.list) {
        this.list = { ...this.list, machines: list.machines };
      }
      this.mcpWire = mcpWire;
      const problems = list.problems.length > 0 ? copyText("extPage.status.problems", { n: String(list.problems.length), list: list.problems.join(copyText("kit.text.sep")) }) : "";
      this.status.textContent = [problems, synced].filter((x) => x !== "").join(" ");
      if (changed) {
        this.renderTable();
        this.renderDrawer();
      } else if (mcpChanged) {
        this.repaintMcp();
      }
      if (visit) void this.reload(false, LOCAL);
    } catch (e) {
      if (my !== this.seq) return;
      sayFailure(this.status, copyText("extPage.status.failed"), e);
    }
  }

  /** MCP 列表变了：只重建 MCP 那几行（别的行原样留着）、重画表与抽屉。 */
  private repaintMcp(): void {
    for (const r of [...this.rowEls.keys()]) if (r.kind === "mcp") this.rowEls.delete(r);
    this.renderTable();
    this.renderDrawer();
  }

  /** 那台的 MCP 列表（`ext-list` 回包里那台那一格 `mcp`）里这个名字的那一条（全局那一段）；没问到 ⇒ `null`。 */
  private mcpEntry(r: ExtRow, m: ExtMachine): McpEntry | null {
    if (r.kind !== "mcp" || !m.reachable) return null;
    const at = this.list?.machines.findIndex((x) => machineKey(x) === machineKey(m)) ?? -1;
    const own = at < 0 ? m : this.list!.machines[at];
    const entries = mcpOf(own)?.entries ?? [];
    // 后端拆成几行的（同名不一致）：照行上那台的下标挑（后端照配置对好的），界面不再筛。
    if (r.picks !== undefined) {
      const i = at < 0 ? null : (r.picks[at] ?? null);
      return i === null ? null : (entries[i] ?? null);
    }
    // 照名字与家一起挑：两家同名各取各家那一条（默认那一家两边都不写家）。
    return entries.find((e) => e.name === r.name && e.agent === r.agent) ?? null;
  }

  /** 让本机后端对那台（`LOCAL` = 各台）同步一趟；没对上的那几台说出来（表照画手上那一份）。
   * 每台那一格是后端写好的那一句（原话它记进日志，不随应答来）；整趟没成那一句是通道那一层的（{@link syncAssets}）。 */
  private async syncOnce(on: Machine): Promise<string> {
    try {
      const s = await syncAssets(on);
      return s.synced
        .flatMap((x) => (x.error === null ? [] : [x.unsure ? x.error : copyText("extPage.status.syncRow", { machine: x.origin, said: x.error })]))
        .join(" ");
    } catch (e) {
      return copyText("extPage.status.syncFailed", { said: e instanceof Error ? e.message : String(e) });
    }
  }

  private renderTable(): void {
    const items: HTMLElement[] = [];
    const list = this.list;
    if (!list) return place(this.table, []);
    const rows = list.rows.filter((r) => passes(r, this.query, this.kind));
    if (rows.length === 0) {
      const said = list.rows.length === 0 ? copyText("extPage.table.empty") : copyText("extPage.table.noMatch");
      place(this.table, [el("div", "settings-hint", said)]);
      return;
    }
    // 表头：名字 · 种类 · 做什么 · 每台一列（列头是机器名）；断开的那台整列半透明 ＋ 表上方一条。
    const head = el("div", "ext-row ext-head");
    head.append(el("span", "", copyText("machineForm.field.name")), el("span", "", copyText("rsFilewinSource.sort.type")), el("span", "", copyText("extPage.table.headAbout")));
    const cols = el("span", "ext-dots");
    for (const m of list.machines) {
      const c = el("span", m.reachable ? "ext-col one-line" : "ext-col one-line is-offline", m.name);
      cols.appendChild(c);
    }
    head.appendChild(cols);
    // 那一句（带那一列记下的时刻）由后端写好。
    for (const m of list.machines) if (m.offlineSaid !== undefined) items.push(el("div", "ext-offline", m.offlineSaid));
    items.push(head);
    // 认得的那几样后端排在最前：它们前面一条组头（哪几样算认得照后端那一格 `known`，这里不认名字）。
    if (rows.some((r) => r.known !== null)) {
      if (this.knownHead?.textContent !== list.knownTitle) this.knownHead = el("div", "ext-drawer-section", list.knownTitle);
      items.push(this.knownHead);
    }
    for (const r of rows) {
      let line = this.rowEls.get(r);
      if (!line) {
        line = this.rowEl(r, list);
        this.rowEls.set(r, line);
      }
      items.push(line);
    }
    const legend = el("div", "ext-legend");
    // 列哪几态、各说什么都是后端那一份（「关着」只在有插件行时列）。
    for (const g of list.legend) {
      const item = el("span", "ext-legend-item");
      item.append(dotOf(g.state), el("span", "", g.said));
      legend.appendChild(item);
    }
    if (rows.some((r) => r.kind === "mcp")) {
      for (const [mark, said] of [
        ["needsLogin", copyText("acct.tag.login")],
        ["failed", copyText("beServer.words.cantConnect")],
      ] as const) {
        const item = el("span", "ext-legend-item");
        item.append(dotOf("same", mark), el("span", "", said));
        legend.appendChild(item);
      }
    }
    items.push(legend);
    // 留着的行原地不动（按身份 · kit place）：筛选只挑行，不重建、不丢焦点。
    place(this.table, items);
  }

  /** 表里的一行（名字 · 种类 · 做什么 · 每台一个点）。 */
  private rowEl(r: ExtRow, list: ExtList): HTMLElement {
    const line = el("button", "ext-row");
    line.type = "button";
    line.dataset.key = rowKey(r);
    const name = el("span", "ext-name one-line", r.name);
    if (r.new) name.appendChild(el("span", "ext-new", copyText("extPage.row.new")));
    if ((r.known?.note ?? null) !== null || r.note !== null) {
      const mark = el("span", "ext-note-mark");
      mark.appendChild(icon("note", "compact"));
      mark.title = copyText("extPage.row.noteMarkTitle");
      mark.setAttribute("role", "img");
      mark.setAttribute("aria-label", mark.title);
      name.appendChild(mark);
    }
    // 认得的那几样：名字后面一句从哪来（cc-monitor 自带 · 发布处；后端写好）。
    if (r.known !== null) name.append(" ", el("span", "ext-kind", r.known.from));
    // 插件：名字后面一句从哪来（哪个市场；后端写好）——同名几个来源各一行，靠它分。
    if (r.source !== undefined) name.append(" ", el("span", "ext-kind ext-source", r.source.said));
    // 同名各号配置不一致、后端拆成几行的：名字后面那一行自己的标记（后端写好）。
    if (r.heldSaid !== undefined) name.append(" ", el("span", "ext-kind ext-mismatch", r.heldSaid));
    line.appendChild(name);
    line.appendChild(el("span", "ext-kind", r.kindSaid));
    // 哪一家（后端给的叫法；只一家时不给 ⇒ 不画）。
    if (r.agentSaid !== undefined) name.append(" ", el("span", "ext-kind ext-family", r.agentSaid));
    line.appendChild(el("span", "ext-about one-line", r.about ?? ""));
    const dots = el("span", "ext-dots");
    r.cells.forEach((c, i) => {
      const m = list.machines[i];
      const e = this.mcpEntry(r, m);
      const d = dotOf(c.state, e?.mark ?? null);
      if (!m.reachable) d.classList.add("is-offline");
      const tip = e ? markTip(e) : null;
      d.title =
        tip === null
          ? copyText("extPage.dot.title", { machine: m.name, state: c.said })
          : copyText("extPage.dot.titleMark", { machine: m.name, state: c.said, mark: tip });
      dots.appendChild(d);
    });
    line.appendChild(dots);
    line.addEventListener("click", () => this.openRow(r));
    return line;
  }

  /** 点开一行：抽屉换成它；要加钩子的那一个顺手问各台一次钩子状态。 */
  private openRow(r: ExtRow): void {
    this.openKey = rowKey(r);
    this.slots.clear();
    this.install = freshInstall();
    this.hooks.clear();
    this.noteDraft = null;
    this.noteError = null;
    this.renderDrawer();
    if (r.known?.hooks && this.list) for (const m of this.list.machines) if (m.reachable) void this.readHooks(m);
  }

  /** 问那台后端它的钩子装了没、要加的内容是什么（只读）。 */
  private async readHooks(m: ExtMachine): Promise<void> {
    const key = machineKey(m);
    this.hooks.set(key, { kind: "loading" });
    this.renderDrawer();
    try {
      const report = await fetchHooksReport(originOf(m));
      this.hooks.set(key, { kind: "report", report });
    } catch (e) {
      this.hooks.set(key, { kind: "failed", said: e instanceof Error ? e.message : String(e) });
    }
    this.renderDrawer();
  }

  private current(): ExtRow | null {
    return this.list?.rows.find((r) => rowKey(r) === this.openKey) ?? null;
  }

  private renderDrawer(): void {
    const r = this.current();
    const list = this.list;
    this.drawer.hidden = r === null;
    this.drawer.replaceChildren();
    if (!r || !list) return;
    const head = el("div", "ext-drawer-head");
    head.appendChild(el("strong", "", r.name));
    head.appendChild(el("span", "ext-kind", r.kindSaid));
    if (r.agentSaid !== undefined) head.appendChild(el("span", "ext-kind ext-family", r.agentSaid));
    if (r.known !== null) head.appendChild(el("span", "ext-kind", r.known.from));
    if (r.source !== undefined) head.appendChild(el("span", "ext-kind ext-source", r.source.said));
    head.appendChild(
      button({ label: copyText("kit.drawer.close"), onClick: () => {
        this.openKey = null;
        this.renderDrawer();
      } }),
    );
    this.drawer.appendChild(head);
    this.drawer.appendChild(this.notesOf(r));
    if (r.known?.hooks) this.drawer.appendChild(this.hooksOf(list));
    if (r.about) this.drawer.appendChild(el("p", "ext-drawer-about", r.about));
    if (r.detail.length > 0) {
      const more = el("details", "ext-detail");
      more.appendChild(el("summary", "", copyText("messages.record.expand")));
      for (const d of r.detail) more.appendChild(el("div", "ext-detail-line", copyText("extPage.drawer.detailLine", { label: d.label, value: d.value })));
      this.drawer.appendChild(more);
    }
    this.drawer.appendChild(el("div", "ext-drawer-section", copyText("extPage.install.where")));
    r.cells.forEach((c, i) => this.drawer.appendChild(this.machineRow(r, c, list.machines[i])));
    if (r.cells.some((c) => c.bring !== null)) this.drawer.appendChild(this.installCard(r, list));
  }

  /** 抽屉顶部的备注：内置的（自带的扩展）照画；用户的可以写 / 改 / 清（清 = 存一段空的）。 */
  private notesOf(r: ExtRow): HTMLElement {
    const box = el("div", "ext-notes");
    const builtIn = r.known?.note ?? null;
    if (builtIn !== null) box.appendChild(el("p", "ext-note-builtin", builtIn));
    if (this.noteDraft !== null) {
      const input = el("textarea", "settings-input ext-note-input");
      input.rows = 3;
      input.value = this.noteDraft;
      input.setAttribute("aria-label", copyText("extPage.note.aria"));
      input.addEventListener("input", () => {
        this.noteDraft = input.value;
      });
      box.appendChild(input);
      const save = button({ label: copyText("extPage.note.save"), kind: "primary", onClick: () => void this.saveNote(r) });
      const cancel = button({ label: copyText("kit.dialog.cancel"), onClick: () => {
        this.noteDraft = null;
        this.noteError = null;
        this.renderDrawer();
      } });
      box.appendChild(el("div", "ext-card-buttons")).append(save, cancel);
    } else {
      if (r.note !== null) box.appendChild(el("p", "ext-note-user", r.note));
      box.appendChild(
        button({ label: r.note === null ? copyText("extPage.note.write") : copyText("extPage.note.edit"), onClick: () => {
          this.noteDraft = r.note ?? "";
          this.renderDrawer();
        } }),
      );
    }
    if (this.noteError !== null) box.appendChild(el("div", "ext-error", this.noteError));
    return box;
  }

  /** 写备注：记进本机后端的目录，再让它同步一趟各台、重读。 */
  private async saveNote(r: ExtRow): Promise<void> {
    const text = this.noteDraft ?? "";
    try {
      await extNoteSet(r, text);
      this.noteDraft = null;
      this.noteError = null;
      await this.reload(false, LOCAL);
    } catch (e) {
      this.noteError = copyText("extPage.note.failed", { said: e instanceof Error ? e.message : String(e) });
      this.renderDrawer();
    }
  }

  /** 每台一行：钩子装了没有（那台后端读它自己那份配置判）＋ 要加的内容（那台的 cc-bus 装着才有）。 */
  private hooksOf(list: ExtList): HTMLElement {
    const box = el("div", "ext-hooks");
    box.appendChild(el("div", "settings-label", copyText("extPage.hooks.title")));
    for (const m of list.machines) {
      const line = el("div", "ext-hook");
      line.appendChild(el("span", "ext-machine-name", m.name));
      const h = this.hooks.get(machineKey(m));
      if (!m.reachable) line.appendChild(el("div", "settings-hint", copyText("kit.offline.later")));
      else if (!h || h.kind === "loading") line.appendChild(el("div", "settings-hint", copyText("extPage.hooks.loading")));
      else if (h.kind === "failed") line.appendChild(el("div", "ext-error", copyText("extPage.hooks.failed", { said: h.said })));
      else this.hookReport(line, h.report);
      box.appendChild(line);
    }
    return box;
  }

  private hookReport(line: HTMLElement, rep: HooksReport): void {
    if (!rep.supported) {
      line.appendChild(el("div", "settings-hint ext-hook-unsupported", copyText("extPage.hooks.unsupported")));
      return;
    }
    for (const fam of rep.families) this.familyHooks(line, fam);
  }

  /** 一家那一份：钩子那一态 ＋ 要加的钩子那一段；那一家声明了信任 ⇒ 再一句信任 ＋ 未对上时要加的那一段。 */
  private familyHooks(line: HTMLElement, fam: FamilyHooks): void {
    // 那一态的那一句与色调是那台后端写好的（`diagnosis.said` · `tone`），照抄。
    const d = fam.diagnosis;
    const s = el("div", TONE_CLASS[d.tone], copyText("extPage.hooks.familyLine", { agent: fam.name, hook: copyText("extPage.hooks.stop"), state: d.said }));
    s.dataset.kind = d.stop.kind;
    line.appendChild(s);
    if (d.note) line.appendChild(el("div", "settings-hint", d.note));
    const snippet = fam.snippet;
    if (snippet === null) {
      line.appendChild(el("div", "settings-hint ext-hook-install-first", copyText("extPage.hooks.installFirst")));
      return;
    }
    line.appendChild(this.pasteIn(copyText("extPage.hooks.copy"), snippet, copyText("extPage.hooks.target", { source: fam.source }), copyText("ccBusHooks.snippet.merge")));
    const t = fam.trust;
    if (t === null) return;
    const ts = el("div", TONE_CLASS[t.tone], t.said);
    ts.dataset.trust = t.trusted ? "trusted" : "untrusted";
    line.appendChild(ts);
    if (t.line !== null) line.appendChild(this.pasteIn(copyText("extPage.hooks.copyTrust"), t.line, t.file, copyText("ccBusHooks.trust.merge")));
  }

  /** 收起的那一段要加的内容（后端给的原文，照抄）。 */
  private pasteIn(summary: string, text: string, where: string, note: string): HTMLElement {
    const more = el("details", "ext-hook-snippet");
    more.appendChild(el("summary", "", summary));
    const paste = buildPasteBlock({
      text: () => text,
      target: where,
      mergeNote: note,
      activation: copyText("ccBusHooks.snippet.activation"),
      multiline: true,
      rows: 10,
    });
    paste.refresh();
    more.appendChild(paste.element);
    return more;
  }

  private machineRow(r: ExtRow, c: ExtCell, m: ExtMachine): HTMLElement {
    const key = machineKey(m);
    const slot = this.slots.get(key) ?? {};
    // 断开的那台：这一行照表上「离线整列半透明」那一套变淡、勾不了、卸不了，现状后面点明是上次同步的样子。
    const line = el("div", m.reachable ? "ext-machine" : "ext-machine is-offline");
    const top = el("label", "ext-machine-top");
    const bring = c.bring;
    // 装得了的那台才给勾（勾上 ＝ 装到 / 换成这一版）；装了而且一样的勾不了，卸在它那几处。
    const pick = el("input", "ext-pick");
    pick.type = "checkbox";
    pick.dataset.machine = key;
    pick.checked = this.install.picked.has(key);
    pick.disabled = bring === null || !m.reachable || this.install.busy;
    pick.addEventListener("change", () => void this.togglePick(r, m, pick.checked));
    top.appendChild(pick);
    top.appendChild(el("span", "ext-machine-name", m.name));
    top.appendChild(dotOf(c.state));
    const said = c.state === "differs" && bring && m.reachable ? copyText("extPage.install.differsPick", { state: c.said }) : c.said;
    top.appendChild(el("span", "ext-machine-state", m.reachable ? said : copyText("extPage.install.offline", { state: said })));
    // 只有全局那一处 ⇒ 不另起一行，「卸载…」直接跟在这一台后面；装在几个项目里的才逐处列。
    const only = c.places.length === 1 && c.places[0].at.level === "user" ? c.places[0] : null;
    if (only?.uninstall) {
      const b = button({ label: copyText("extPage.button.uninstall"), onClick: () => void this.openRemove(r, m, only.at) });
      b.disabled = slot.busy === true || slot.card !== undefined || !m.reachable;
      top.appendChild(b);
    }
    line.appendChild(top);
    const mcp = this.mcpEntry(r, m);
    if (mcp) this.mcpLines(line, m, mcp);
    if (!bring && c.note) line.appendChild(el("div", "settings-hint", c.note));
    if (!only || only.note !== null || only.line !== undefined || (r.kind === "skill" && only.dir !== null)) {
      const places = el("div", "ext-places");
      for (const p of c.places) places.appendChild(this.placeRow(r, m, p, slot, only !== null));
      line.appendChild(places);
    }
    if (slot.done) line.appendChild(el("div", "settings-hint ext-done", slot.done));
    if (slot.error) {
      const err = el("div", slot.error.unsure ? "settings-hint" : "ext-error", slot.error.text);
      const again = slot.error.again;
      if (slot.error.stale && again) err.appendChild(button({ label: copyText("accountChip.menu.refresh"), onClick: again }));
      line.appendChild(err);
    }
    if (slot.card) line.appendChild(this.cardOf(r, m, key, slot));
    return line;
  }

  /** 抽屉里那台下面的 MCP 那几行（都没有 ⇒ 不画）：在哪几个号里 · 各号不一致那一句（悬停那一截）；需登录那一句 ＋［登录…］（开登录抽屉）；断开那一句 ＋ 原话 ＋［复制详情］。字都是那台后端写好的。 */
  private mcpLines(line: HTMLElement, m: ExtMachine, e: McpEntry): void {
    // 在哪几个号里 · 各号不一致：那一句与悬停那一截都是那台后端写好的。
    const held = e.held;
    if (held) {
      const box = el("div", e.mismatch === true ? "ext-mcp is-mismatch" : "ext-mcp is-held");
      box.appendChild(el("div", "ext-mcp-said", held.said));
      if (held.tip !== null) box.title = held.tip;
      line.appendChild(box);
    }
    const login = e.login;
    if (login) {
      const box = el("div", "ext-mcp is-login");
      box.appendChild(el("div", "ext-mcp-said")).append(el("span", "ext-mcp-pip"), login.said);
      // 每个要登的号各一颗［登录…］（几个号都要登 ⇒ 前面带那个号的号牌）。没有解法的那一项写它的 `why`。
      const items = login.fix;
      const origin = originOf(m);
      const acts = el("div", "ext-mcp-acts");
      for (const it of items) {
        const fix = it.fix;
        if (fix === null) {
          acts.appendChild(el("span", "settings-hint", it.why ?? ""));
          continue;
        }
        const go = button({ label: copyText("newSession.account.login"), onClick: () => void openLoginDrawer({ origin, target: fix.args, onDone: () => this.loadNow() }) });
        go.dataset.action = "mcp-login";
        if (items.length > 1 && it.account !== null) go.prepend(accountAvatarEl(it.account, { size: 14, origin }));
        acts.appendChild(go);
      }
      if (acts.childElementCount > 0) box.appendChild(acts);
      line.appendChild(box);
    }
    const failed = e.failed;
    if (failed) {
      const box = el("div", "ext-mcp is-fail");
      box.appendChild(el("div", "ext-mcp-said")).append(el("span", "ext-mcp-pip"), failed.said);
      if (failed.detail !== null) {
        box.appendChild(el("pre", "ext-mcp-raw", failed.detail));
        const copy = copyDetailButton(failed.said, failed.detail);
        if (copy) box.appendChild(el("div", "ext-mcp-acts")).appendChild(copy);
      }
      line.appendChild(box);
    }
  }

  /** 那台上的一处：在哪 · 态 · 「卸载」（有才给）· skill 有目录的 ⇒「在文件窗口里打开」（本机远端一样）。 */
  private placeRow(r: ExtRow, m: ExtMachine, p: ExtPlace, slot: Slot, uninstallAbove = false): HTMLElement {
    const row = el("div", "ext-place");
    row.appendChild(el("span", "ext-place-at", locText(p.at)));
    row.appendChild(el("span", "ext-machine-state", p.said));
    if (p.line !== undefined) row.appendChild(el("span", "ext-place-line", p.line));
    if (p.uninstall && !uninstallAbove) {
      const b = button({ label: copyText("extPage.button.uninstall"), onClick: () => void this.openRemove(r, m, p.at) });
      b.disabled = slot.busy === true || slot.card !== undefined || !m.reachable;
      row.appendChild(b);
    }
    if (r.kind === "skill" && p.dir !== null) {
      // 本机远端一样：文件窗口开进那台那个目录（认不出那台那一句由壳说）。
      const dir = p.dir;
      const origin = originOf(m);
      row.appendChild(button({ label: copyText("data.item.reveal"), onClick: () => void filesPort().openFileWindow(origin, { dir }) }));
    }
    if (p.note) row.appendChild(el("span", "settings-hint", p.note));
    return row;
  }

  private setSlot(key: string, s: Slot): void {
    this.slots.set(key, s);
    this.renderDrawer();
  }

  /** 点了某一处的「卸载」：先问被卸的那一台要一张卡。 */
  private async openRemove(r: ExtRow, m: ExtMachine, at: ExtLoc): Promise<void> {
    const key = machineKey(m);
    this.setSlot(key, { busy: true, card: { kind: "remove", at, card: null } });
    try {
      const card = await extUninstallPreview(originOf(m), r, at);
      this.setSlot(key, { card: { kind: "remove", at, card } });
    } catch (e) {
      this.setSlot(key, { error: { text: failLine(saidOf(e), "uninstall", m), stale: false, again: () => void this.openRemove(r, m, at) } });
    }
  }

  private cardOf(r: ExtRow, m: ExtMachine, key: string, slot: Slot): HTMLElement {
    const box = el("div", "ext-card");
    const c = slot.card;
    const cancel = button({ label: copyText("kit.dialog.cancel"), onClick: () => this.setSlot(key, {}) });
    if (!c) return box;
    if (c.kind === "remove") {
      const card = c.card;
      if (card === null) {
        box.appendChild(el("div", "settings-hint", copyText("extPage.card.loading")));
        return box;
      }
      box.appendChild(el("div", "ext-card-title", copyText("extPage.card.removeTitle", { machine: m.name, path: card.path })));
      box.appendChild(el("div", "ext-card-said", card.said));
      const files = el("ul", "ext-card-files");
      for (const f of card.files) files.appendChild(el("li", "", f));
      box.appendChild(files);
      const ok = button({ label: copyText("extPage.button.uninstall"), kind: "primary", onClick: () =>
          void this.run(r, key, m, "uninstall", async () => {
            const done = await extUninstallApply(originOf(m), r, card, c.at);
            return done.note ?? copyText("extPage.done.removed", { n: String(done.changed.length) });
          }) });
      ok.disabled = slot.busy === true;
      box.appendChild(el("div", "ext-card-buttons")).append(ok, cancel);
      return box;
    }
    return box;
  }

  /** 勾上 / 去掉一台：照勾上的几台重问那一张卡。 */
  private async togglePick(r: ExtRow, m: ExtMachine, on: boolean): Promise<void> {
    const key = machineKey(m);
    const inst = this.install;
    inst.results.delete(key);
    if (on) inst.picked.add(key);
    else inst.picked.delete(key);
    await this.refreshCard(r);
  }

  /** 问本机后端那一张卡（它向勾上的几台问完并好：落点交集 · 要填格并成一份 · 各台的卡）。 */
  private async refreshCard(r: ExtRow): Promise<void> {
    const inst = this.install;
    const list = this.list;
    if (!list) return;
    const to = list.machines.filter((m) => inst.picked.has(machineKey(m))).map((m) => (m.here ? null : m.key));
    if (to.length === 0) {
      inst.card = null;
      inst.error = null;
      this.renderDrawer();
      return;
    }
    inst.loading = true;
    this.renderDrawer();
    try {
      const card = await extHubPreview(r, to, inst.place);
      if (this.install !== inst) return;
      inst.card = card;
      inst.error = null;
    } catch (e) {
      if (this.install !== inst) return;
      inst.card = null;
      inst.error = e instanceof Error ? e.message : String(e);
    }
    inst.loading = false;
    this.renderDrawer();
  }

  /**
   * 「装到 N 台」那一张卡（本机后端并好的）：装到哪（勾上的几台都能装的那一处才可选）· 要填的值只填一次（哪几台已经有了照它说）
   * · 会写的文件逐台 ·［装到 N 台］。做完每台一行结局，一台没成不挡别台。界面只排版。
   */
  private installCard(r: ExtRow, _list: ExtList): HTMLElement {
    const inst = this.install;
    const box = el("div", "ext-card ext-install");
    const card = inst.card;
    if (inst.picked.size === 0) box.appendChild(el("div", "settings-hint", copyText("extPage.install.noneChecked")));
    if (inst.loading && !card) box.appendChild(el("div", "settings-hint", copyText("extPage.card.loading")));
    if (inst.error) box.appendChild(el("div", "ext-error", inst.error));
    if (card) {
      const where = el("fieldset", "ext-targets");
      where.appendChild(el("legend", "", copyText("extPage.card.where")));
      for (const t of card.places) {
        const row = el("label", t.ok ? "ext-target" : "ext-target is-off");
        const radio = el("input", "");
        radio.type = "radio";
        radio.name = `ext-install-${rowKey(r)}`;
        radio.checked = card.place !== null && sameLoc(t.at, card.place);
        radio.disabled = !t.ok || inst.busy;
        radio.addEventListener("change", () => {
          if (!radio.checked) return;
          inst.place = t.at;
          void this.refreshCard(r);
        });
        row.append(radio, el("span", "", locText(t.at)));
        if (t.note) row.appendChild(el("span", "ext-target-note", t.note));
        where.appendChild(row);
      }
      box.appendChild(where);
      for (const k of card.slots) {
        const row = el("label", "ext-card-field", copyText("extPage.card.slot", { field: k.field, key: k.key }));
        const input = el("input", "ext-card-secret");
        input.type = "password";
        input.autocomplete = "off";
        input.value = inst.fill[k.field]?.[k.key] ?? "";
        input.addEventListener("input", () => {
          (inst.fill[k.field] ??= {})[k.key] = input.value;
        });
        row.appendChild(input);
        box.appendChild(row);
        const hint = k.kept.length > 0 ? copyText("extPage.install.kept", { machines: k.kept.join(copyText("kit.text.sep")), key: k.key }) : copyText("extPage.install.shared");
        box.appendChild(el("div", "settings-hint", hint));
      }
      box.appendChild(el("div", "ext-card-title", copyText("extPage.install.files")));
      for (const m of card.machines) {
        const line = el("div", "ext-install-files");
        line.dataset.machine = m.to ?? "";
        if (m.error) {
          const text = copyText("extPage.error.install", { machine: m.name, said: m.error });
          line.textContent = text;
          const copy = m.detail === null ? null : copyDetailButton(text, m.detail);
          if (copy) line.appendChild(copy);
        } else if (m.card?.unchanged) line.textContent = copyText("extPage.install.filesSame", { machine: m.name });
        else line.textContent = copyText("extPage.install.filesLine", { machine: m.name, files: m.files.join(copyText("kit.text.sep")) });
        box.appendChild(line);
        for (const x of m.card?.suspects ?? []) box.appendChild(el("div", "ext-card-suspect", copyText("kit.text.machineSaid", { machine: m.name, said: x })));
        if (m.card?.stop) box.appendChild(el("div", "ext-error", copyText("kit.text.machineSaid", { machine: m.name, said: m.card.stop })));
      }
    }
    for (const [key, res] of inst.results) {
      const line = el("div", res.ok ? "settings-hint ext-done" : "ext-error", res.text);
      line.dataset.result = key;
      const copy = res.detail ? copyDetailButton(res.text, res.detail) : null;
      if (copy) line.appendChild(copy);
      box.appendChild(line);
    }
    const ready = card?.machines.filter((m) => m.card && !m.card.stop && !m.card.unchanged) ?? [];
    const ok = button({ label: copyText("extPage.install.confirm", { n: ready.length }), kind: "primary", onClick: () => void this.installAll(r) });
    ok.dataset.action = "install-many";
    ok.disabled = inst.busy || inst.loading || ready.length === 0 || card?.place === null;
    box.appendChild(el("div", "ext-card-buttons")).append(ok);
    return box;
  }

  /** ［装到 N 台］：本机后端各台照它那张卡装、各自结局；做完重问那张卡（没成的那几台拿到新卡，再点就是重试它们）、重读那张表。 */
  private async installAll(r: ExtRow): Promise<void> {
    const inst = this.install;
    const card = inst.card;
    if (!card) return;
    inst.busy = true;
    this.renderDrawer();
    try {
      const got = await extHubApply(r, card, inst.fill);
      for (const m of got.machines) {
        const key = m.to ?? "";
        if (m.done) {
          const text = copyText("extPage.install.doneOne", { machine: m.name, said: m.done.note ?? copyText("extPage.done.written", { n: String(m.done.changed.length) }) });
          inst.results.set(key, { ok: true, text });
          inst.picked.delete(key);
        } else if (m.error) {
          // 写那一跳写出去之后断：那台做没做说不清 —— 后端已把整句写好（不说安装失败），照摆；下面整张表重读一次，照那台现在的样子画。
          const text = m.unsure ? m.error : copyText("extPage.error.install", { machine: m.name, said: m.error });
          inst.results.set(key, { ok: false, text, detail: m.detail });
        }
      }
    } catch (e) {
      inst.error = e instanceof Error ? e.message : String(e);
    }
    inst.busy = false;
    await this.reload(false, LOCAL);
    await this.refreshCard(r);
    if (r.known?.hooks && this.list) for (const m of this.list.machines) if (m.reachable) void this.readHooks(m);
  }

  /** 确认之后：做 → 成了就重读那张表（那台先同步一趟），点自己变；没成就在那一行说。 */
  private async run(r: ExtRow, key: string, m: ExtMachine, verb: ExtVerb, go: () => Promise<string>): Promise<void> {
    const keep = this.slots.get(key) ?? {};
    this.setSlot(key, { ...keep, busy: true, error: undefined });
    const end = await write(go);
    if (end.ok) {
      this.setSlot(key, { done: end.value });
      await this.reload(false, m.here ? null : originOf(m));
      if (r.known?.hooks) void this.readHooks(m);
      return;
    }
    if (end.unsure) {
      // 写出去之后断了：那台做没做说不清 ⇒ 摆后端那一句（不说安装失败），照那台此刻的样子重读。
      // 确认卡收掉：卡上的主按钮再点就是重试（再发无害）。
      this.setSlot(key, { ...keep, card: undefined, busy: false, error: { text: end.said, stale: false, unsure: true } });
      await this.reload(false, m.here ? null : originOf(m));
      return;
    }
    const card = keep.card;
    const again = card?.kind === "remove" ? () => void this.openRemove(r, m, card.at) : undefined;
    this.setSlot(key, { ...keep, busy: false, error: { text: failLine(end.said, verb, m), stale: end.stale, again } });
  }
}
