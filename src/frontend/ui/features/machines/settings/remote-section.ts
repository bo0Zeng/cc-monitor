/**
 * 设置面板「远端 (SSH)」区：配置并启用远端模式 —— monitor 经 SSH 连 0..N 台远端，各台的后端作为数据源（与本机后端那一路聚合）。
 * 机器表住本机后端（`machines.json`，`machines-read` / `-try` / `-set`）；壳按 `changed {machines}` 重问、对齐远端流。
 *
 * camelCase key 必须与 Rust reader 一致（否则后端读不到）：
 *   enabled (bool) / hosts[] 内每台：label (可选，默认 host) / host / port (可缺：缺省只在拨号核心) / user / keyPath (可选)。
 *   落点恒是那台的 `~/.cc-monitor/bin/ccm`。
 *
 * 没有 `hosts` 键的单对象形状不认：一台都不显示，机器列表顶上说「远端配置认不出：…」（`remote-config.ts::REMOTE_CONFIG_UNRECOGNIZED`）。
 *
 * - 读写都经 `remote-config.ts`（`readRemoteConfig` · `patchRemoteConfig` · `tryRemoteConfig`，问本机后端）。
 * - **只动 `remote` 这一个键**：写口是按键补丁（`config.ts::patchConfigFrom` 现读 → 只交 `set ["remote"]`），
 *   盘上别的键不经这里。
 * - 改动后需**重启 monitor 才生效**（数据源在 setup() 启动时定型），保存后 banner 提示。
 * - 每次输入 change 立即保存（无"未保存"中间态）→ refresh() 可安全从 config 重建卡片。
 *
 * 从 ~/.ssh/config 导入别名（`ssh -G`）→ 作为新机器加入列表；
 * 每台各有「测试连接」（问本机后端 `remote-probe`）展示 SSH/指纹/backend，指纹可一键固化。
 */

import { openPortForwardPanel } from "./port-forward";
import type { Host } from "../../../generated/Host";
import type { MachineRow } from "../../../generated/MachineRow";
import { listForwards, stopForward } from "../port-forward-reads";
import { askForwards } from "../../sessions/asks/public";
// 配置数据层在 src/frontend/ui/features/machines/remote-config.ts，这里只排版。
import {
  readRemoteConfig,
  tryRemoteConfig,
  patchRemoteConfig,
  findHostByOrigin,
  type RemoteConfig,
} from "../remote-config";
import {
  MachineCard,
  shouldShowResetFingerprint,
  type MachineCardParts,
} from "./machine-card";
import { button } from "../../../kit/button";
import { openMenu, type MenuItem } from "../../../kit/menu";
import { statusDot, setDot } from "../../../kit/status-dot";
import { toast, undoToast } from "../../../kit/toast";
import { write } from "../../../ipc/write";
import { forgetSeen } from "../footprint/last-seen";
import { openAddMachine } from "./add-machine";
import { dotLabel, localMeta, machineMeta, NO_FACTS, UNKNOWN_FACE, type MachineFacts, type MachineSection } from "./machine-page";
import { fetchAccounts } from "../../accounts/public";
import { machineFace, paintProblem, type MachineFace, type MachineFix, type MachineState } from "./machine-state";
import { localBackendFace } from "../../../local-backend-face";
import type { LocalBackend } from "../../../generated/LocalBackend";
import type { FleetLines } from "../../../generated/FleetLines";
import { isLocalOrigin, LOCAL } from "../../../ipc/origin";
import { machineName } from "../../../ipc/chan-caller";
import type { AccountsState } from "../../accounts/public";
// 调用点（含测试）从本模块 import 它，原样再导出。
export { shouldShowResetFingerprint };
import { makeInfoIcon } from "../../../settings/info-icon";

// 这几个类型是生成物（源 `stream_source/`）。
import { importSshHosts } from "../ssh-config-reads";




// 做成函数、用到时才取文（模块顶层不留取文口调用 —— 顶层调用会让 Rollup 把设置面板挪进主窗共享 chunk）。
const REMOTE_INFO_TEXT = (): string =>
  copyText("remote.info.remote");

/**
 * 远端的别名块：只做**组合**（`cct() { ccm --tmux "$@"; }`），不含任何实现 —— 实现都在 `ccm` 里。
 * 不装成 shell 函数的理由：函数**优先于 PATH**，与用户已有同名函数硬冲突且必然遮蔽；远端是 zsh/fish 时 `.bashrc` 根本不被 source。
 */
import { copyText } from "../../../copy-table";
import { sayFailure } from "../../../kit/detail";

/**
 * 「每台机器一页」的宿主。由 `panel.ts` 用 `SettingsRouter` 实现。
 *
 * 抽成接口而不是直接把 router 传进来：本分节只需要「给我开一页 / 收掉一页 / 跳过去」
 * 这三件事，不该知道路由器长什么样（也让它在没有路由器的场合——如既有单测——照常工作）。
 */
export interface MachinePagesHost {
  /**
   * `parts` 有值时宿主可以把它拆成「连接 / 组件」两栏；
   * 本机页没有卡片、不带 parts。
   */
  addMachinePage(
    id: string,
    title: string,
    element: HTMLElement,
    parts?: MachineCardParts,
  ): void;
  removeMachinePage(id: string): void;
  navigateToMachinePage(id: string): void;
  /** 机器改了名称：那一页的导航项与页头跟着改（没有这一页 ⇒ 不动）。 */
  renameMachinePage?(id: string, title: string): void;
  /**
   * 这一趟「同步机器页」收尾了（成或败都叫一次）：宿主靠它分开「还在加载」与「一个机器页都注册不出来」，不靠定时器猜。
   * 可选：不带路由器的宿主（单测）不必实现。
   */
  machinePagesSettled?(): void;
  /** 进那台的页并展开卡头里的「连接设置」/「这台上的 cc-monitor」。 */
  openMachineSection?(id: string, section: MachineSection): void;
  /** 重问那台的连接（⋯ →「刷新」）。 */
  refreshMachine?(origin: string): void;
  /** 机器表刚对齐过（有台起了 / 断了）：宿主重问后端那几台、重画各台的点。 */
  machinesReconciled?(): void;
  /** 问题行上的修法按钮点了（那一页 · 哪一颗）。 */
  runFix?(pageId: string, fix: MachineFix): void;
}

/**
 * 机器列表那一行上**别人挂进来的格子**。
 *
 * 用途：后端的 状态 / 操作 / 退出行为 / 健康 四格并进列表行。本分节不认识那四格长什么样，只给每一行留个位置。
 */
export interface MachineRowExtras {
  /** 列表末尾：后端清单里有、机器列表里没有的那几台。 */
  tail(): HTMLElement;
}

export interface RemoteSectionOptions {
  /** 被别的分组包起来时传 headless: true，不渲染自己的小标题。 */
  headless?: boolean;
  /** 见 `MachineRowExtras`。不传就是老形态（行上只有名字 ＋ 状态条）。 */
  rowExtras?: MachineRowExtras;
  /**
   * 有它 ⇒ 每台机器的编辑表单在它自己那一页，列表里只留一行（名字 ＋ 状态 ＋ 点进去）；
   * 不传 ⇒ 卡片就地折叠展开（单测与不带路由器的宿主）。
   */
  pages?: MachinePagesHost;
}

/** 机器详情页的路由 id 前缀。 */
export const MACHINE_PAGE_PREFIX = "machine:";
/** 本机那一页的路由 id：本机的 origin（`LOCAL`）不是任何一台远端的名字，不会撞车。 */
export const LOCAL_MACHINE_PAGE_ID = `${MACHINE_PAGE_PREFIX}${LOCAL}`;

/**
 * 列表那一行右侧那一句：照摆那台 `accounts-list` 成品写好的 `meta.summary`（做不了多账号 · 没启用 · `账号 N · 默认 X`，判法住 `library::list_faces`）。
 * 这一次没问到 ⇒ 摆这次运行里那台最近一次答成的那一份（离线 / 要更新那台照出上次的值）；都没有 ⇒ 空。
 */
export function accountsSummary(state: AccountsState): string {
  const meta = state.available ? state.meta : (state.last?.meta ?? null);
  return meta?.summary ?? "";
}

/** 删掉的那台经它在转的端口转发一条条停掉（本机后端那本转发账；停不掉的只进日志）。 */
async function stopForwardsOf(origin: string): Promise<void> {
  try {
    for (const f of await listForwards()) if (f.origin === origin) await stopForward(f.id);
  } catch (e) {
    console.warn(`[remove] ${origin} 的端口转发没停干净：`, e);
  }
}

// === 共享 DOM 小工具 ===







// === 单台机器卡片 ===


/**
 * 一台远端机器的 UI 卡片：自己的字段输入 + 测试连接（含 TOFU 指纹固化）+ 删除。
 * collect() 读出 Host。所有字段 change 都通过 hooks.onChange 触发 section 保存。
 */

// === 远端区（机器列表容器）===

export class RemoteSection {
  private root: HTMLElement;
  private headless: boolean;
  /** 机器详情页宿主（没有就卡片就地展开）。 */
  private pages?: MachinePagesHost;
  /** 已注册的机器页 id —— 重建列表时按它收掉旧页。 */
  private machinePageIds: string[] = [];
  /**
   * Phase G：卡片 → 它那一页的 id。**创建时写一次，之后只读**。
   * 用 `Map` 而不是把 id 挂到 `MachineCard` 上：路由 id 是**列表这一层**的概念，
   * 卡片不该知道自己被谁注册成了哪一页。
   */
  private pageIdOf = new Map<MachineCard, string>();
  /** 页头计数那一句（本机后端合好的 `FleetLines.count`，照摆）。 */
  private countLine!: HTMLElement;
  /** 后端报来的各台事实（系统 · 版本），按后端那套名字。 */
  private readonly facts = new Map<string, MachineFacts>();
  /** 每台最近一帧的状态成品（比对指纹要那台出示的那一枚）。 */
  private readonly states = new Map<string, MachineState>();

  /** 打开面板时从 config 拉到的快照，用于判断是否变化（变了就提示重启）。 */
  private original: RemoteConfig = { hosts: [] };

  /**
   * 本编辑器加载时看到的机器 key 列表。保存时 `remove = loadedKeys − 现存卡片的 key`。
   * 基准取「加载时看到的」而非「盘上全量」：一页只对自己加载过的那几台负责。
   */
  private loadedKeys: string[] = [];

  private machinesContainer!: HTMLElement;
  private emptyHint!: HTMLElement;
  private banner!: HTMLElement;
  /** `remote` 段认不出时那一句（常驻，不像 banner 会被下一次动作冲掉）。 */
  private unrecognizedNote!: HTMLElement;
  private importHint!: HTMLElement;

  private cards: MachineCard[] = [];
  /** 删了、撤销条还在的那几张（界面上已拿掉，盘上那一条到点才删）：机器表这时读回来不为它另建一张。 */
  private readonly removing = new Set<MachineCard>();

  /** 见 `MachineRowExtras`。 */
  private rowExtras?: MachineRowExtras;
  /** 列表尾巴（`rowExtras.tail()`）。新加的行插在它前面，它永远在最后。 */
  private rowsTail: HTMLElement | null = null;

  constructor(opts: RemoteSectionOptions = {}) {
    this.headless = opts.headless ?? false;
    this.pages = opts.pages;
    this.rowExtras = opts.rowExtras;
    this.root = this.build();
    // 步 4：`refresh()` 自己会把失败画到这一块的 banner 上（见它的 catch），
    // 这里再收一次是为了**不产生未捕获 rejection** —— 那条路的终点是状态栏，
    // 而状态栏不是这一块的错误该去的地方。
    void this.refresh().catch(() => {});
  }

  get element(): HTMLElement {
    return this.root;
  }

  /**
   * 设置面板每次 open 时调，确保展示的是 config.json 里的最新值。同一时刻只有一趟在读：读着时又叫（构造那一趟还没回、
   * 面板紧跟着 open）⇒ 跟那一趟，不另发一次 `machines-read`。
   */
  refresh(): Promise<void> {
    this.reading ??= this.readAndShow().finally(() => {
      this.reading = null;
    });
    return this.reading;
  }

  /** 正在读的那一趟（[`refresh`]）。 */
  private reading: Promise<void> | null = null;

  private async readAndShow(): Promise<void> {
    // 步 3：**成也好败也好，收尾时告诉宿主一声。**
    // `readRemoteConfig()` reject 时这个方法是 `void this.refresh()` 掉的一个
    // 未捕获 rejection ⇒ 一个机器页都不会注册，而宿主那边只看得到「什么都没来」。
    // `finally` 让两条路都经过这里。
    // 🔴 那个「自己从 ☐ 跳到 ☑」的复选框（`§8` 判据 #2）：读回来之前**不可交互**。
    //    否则用户在它变之前以为它是关的、点一下，结果是把它关掉（而他以为自己在打开）。
    //    读失败就一直灰着 —— 那一刻它显示的值不是盘上的值，点它就是写一个假状态回去。
    try {
      this.original = await readRemoteConfig();
      this.rebuildCards(this.original.hosts);
      this.unrecognizedNote.textContent = this.original.unrecognized ?? "";
      // ⚠ 用类不用 `hidden`：`.settings-banner-show` 的 `display: block` 盖得过 `hidden` 属性。
      this.unrecognizedNote.classList.toggle(
        "settings-banner-show",
        this.original.unrecognized !== undefined,
      );
      this.hideBanner();
    } catch (e) {
      // 异步失败就地说在这一块上：两个调用点都是 `void this.refresh()`，不说的话只会变成状态栏上一行 `REJ: …`，
      //   用户看不出机器列表为什么是空的。说完照样往外抛（调用方要判成不成功）。
      this.showFailure(copyText("settingsPanel.machines.buildFailed"), e);
      throw e;
    } finally {
      this.pages?.machinePagesSettled?.();
    }
  }

  /**
   * 本机行：列表第一行、不可删（`INVARIANTS §40`「本地 = 不走 ssh 的远端」：只是那几格取值不同）。
   * 它不是一张 `MachineCard`、不进 `this.cards`（那是保存路径的输入，混进去就往远端列表里写一台叫「本机」的假机器；
   * `remote-section.vitest.ts`「加了本机行之后写出去的机器数不变」钉着）。
   */
  private buildLocalRow(): HTMLElement {
    const row = this.buildRow(LOCAL_MACHINE_PAGE_ID, machineName(LOCAL), localMeta("list", this.factsOfOrigin(LOCAL)), LOCAL);
    row.classList.add("remote-machine-local");
    return row;
  }

  /**
   * 列表里的一行（本机远端同形）：点 · 名字（不健康时旁边一个词）· 地址与系统 · 右侧账号数 · ⋯；
   * 掉线时下面一行问题行 ＋ 修法。点整行进那台的页。
   */
  private buildRow(pageId: string, name: string, meta: string, origin: string): HTMLElement {
    const row = document.createElement("div");
    row.className = "remote-machine-row";
    row.dataset.pageId = pageId;
    row.dataset.origin = origin;
    row.addEventListener("click", (ev) => {
      if ((ev.target as HTMLElement).closest("button") && !(ev.target as HTMLElement).closest(".remote-machine-open")) return;
      this.pages?.navigateToMachinePage(pageId);
    });
    const dot = statusDot("unknown", copyText("settingsNav.dot.unknown", { machine: name }), "compact");
    dot.classList.add("remote-machine-dot");
    const main = document.createElement("div");
    main.className = "remote-machine-main";
    const line = document.createElement("div");
    line.className = "remote-machine-line";
    const nameBtn = document.createElement("button");
    nameBtn.type = "button";
    nameBtn.className = "remote-machine-name remote-machine-open one-line";
    nameBtn.textContent = name;
    const word = document.createElement("span");
    word.className = "remote-machine-word";
    line.append(nameBtn, word);
    const metaEl = document.createElement("div");
    metaEl.className = "remote-machine-meta one-line";
    metaEl.textContent = meta;
    main.append(line, metaEl);
    const side = document.createElement("div");
    side.className = "remote-machine-side";
    const summary = document.createElement("span");
    summary.className = "remote-machine-summary";
    const more = button({ label: copyText("history.row.more"), kind: "icon", icon: "more", size: "compact", hint: copyText("history.row.more") });
    more.addEventListener("click", (ev) => {
      ev.stopPropagation();
      openMenu({ el: more, align: "end" }, this.menuFor(pageId));
    });
    side.append(summary, more);
    const problem = document.createElement("div");
    problem.className = "machine-problem";
    problem.hidden = true;
    row.append(dot, main, side, problem);
    return row;
  }

  /**
   * 右侧那一句：那台账号库的概况（`N 个账号 · 默认 X` ／ 未启用多账号 ／ `Windows · 单账号`）。
   * 连上了才问（问的是已连着的那条通道，不另拨）；问不到 ⇒ 空着。
   */
  private async loadSummary(row: HTMLElement, link: "up" | "down"): Promise<void> {
    const origin = row.dataset.origin ?? "";
    if (origin === "" || row.dataset.summaryAsked === link) return;
    row.dataset.summaryAsked = link;
    const state = await fetchAccounts(origin);
    const box = row.querySelector<HTMLElement>(".remote-machine-summary");
    if (box) box.textContent = accountsSummary(state);
  }

  /** 那台后端报来的事实（系统 · 版本）；还没报 ⇒ 两格都空。 */
  private factsOfOrigin(origin: string): MachineFacts {
    return this.facts.get(origin) ?? NO_FACTS;
  }

  /**
   * 宿主把后端报来的那台的事实喂进来：列表那一行 · 卡头的第二行跟着换。
   * `origin` 是后端那套名字（本机 `<local>`）。
   */
  setFacts(origin: string, facts: MachineFacts): void {
    this.facts.set(origin, facts);
    const pageId = isLocalOrigin(origin) ? LOCAL_MACHINE_PAGE_ID : this.pageIdOfMachine(origin);
    if (!pageId) return;
    const meta = this.findMachineRow(pageId)?.querySelector<HTMLElement>(".remote-machine-meta");
    if (meta) meta.textContent = this.listMetaOfPage(pageId);
  }

  /**
   * 宿主照那台的状态成品喂进来：那一行的点 · 词 · 问题行 ＋ 修法（停用也是那一份写的）。那一行这几格只由这里与 [`setLocalBackend`] 写，
   * 哪一个由宿主定；`null` ＝ 那台还没有状态 ⇒「说不清」那一形。
   */
  setMachine(pageId: string, m: MachineState | null): void {
    if (m === null) {
      this.states.delete(pageId);
      this.paintFace(pageId, UNKNOWN_FACE, false, false);
      return;
    }
    this.states.set(pageId, m);
    // 本机那一行建页时成品多半还没到（标题是「机器不明」）⇒ 成品到一份、标题照成品的 `name` 换一次（先换、点那一句才叫对名字）。
    // 远端那几行的标题是机器表里的键（编辑那台时跟着卡片改），不归这里。
    if (pageId === LOCAL_MACHINE_PAGE_ID) this.retitleLocal(m.name);
    this.paintFace(pageId, machineFace(m), m.linked, m.askSummary);
  }

  /** 本机那一行与那一页的标题换成 `name`（同名 ⇒ 不动）。 */
  private retitleLocal(name: string): void {
    const nameBtn = this.findMachineRow(LOCAL_MACHINE_PAGE_ID)?.querySelector<HTMLElement>(".remote-machine-open");
    if (!nameBtn || nameBtn.textContent === name) return;
    nameBtn.textContent = name;
    this.pages?.renameMachinePage?.(LOCAL_MACHINE_PAGE_ID, name);
  }

  /**
   * 宿主照壳的「本机后端没起来」那一格喂进来（连着 ⇒ 不动，看本机后端那一台的成品）：本机那一行照同一个画法；
   * 合计数那一句的就是本机后端 ⇒ 页头那一句撤下，等下一份 [`setFleet`]。
   */
  setLocalBackend(l: LocalBackend): void {
    const face = localBackendFace(l);
    if (!face) return;
    this.countLine.textContent = "";
    this.states.delete(LOCAL_MACHINE_PAGE_ID);
    this.paintFace(LOCAL_MACHINE_PAGE_ID, face, false, true);
  }

  private paintFace(pageId: string, face: MachineFace, up: boolean, summary: boolean): void {
    const row = this.findMachineRow(pageId);
    if (!row) return;
    const name = row.querySelector<HTMLElement>(".remote-machine-open")?.textContent ?? "";
    const dot = row.querySelector<HTMLElement>(".remote-machine-dot");
    if (dot) setDot(dot, face.dot, dotLabel(name, face));
    const word = row.querySelector<HTMLElement>(".remote-machine-word");
    if (word) word.textContent = face.word;
    const problem = row.querySelector<HTMLElement>(".machine-problem");
    if (problem) paintProblem(problem, face, (fix) => this.runFix(pageId, fix));
    // 连着 ⇒ 问那台；没连着 ⇒ 问一次拿「上次的」（壳记的最近一次）。连没连着一变就重问。
    if (summary) void this.loadSummary(row, up ? "up" : "down");
  }

  /** 问题行的修法（列表那一行与机器单页卡头同一个口子）：连接这台 / 连接设置 / 比对指纹 / 推送公钥在这里就做得了，其余交宿主。 */
  runFix(pageId: string, fix: MachineFix): void {
    if (fix === "connect") this.setConnect(pageId, true);
    else if (fix === "conn_settings") this.pages?.openMachineSection?.(pageId, "conn");
    else if (fix === "compare_fingerprint") void this.compareFingerprint(pageId);
    else if (fix === "push_key") this.cardOfPage(pageId)?.pushKey();
    else this.pages?.runFix?.(pageId, fix);
  }

  private cardOfPage(pageId: string): MachineCard | undefined {
    return [...this.pageIdOf.entries()].find(([, id]) => id === pageId)?.[0];
  }

  /** 问题行［比对指纹…］：记下的那枚与那台这一次出示的那枚并排，信任与否在机器卡。 */
  async compareFingerprint(pageId: string): Promise<void> {
    const st = this.states.get(pageId);
    await this.cardOfPage(pageId)?.compareFingerprint(st?.expectedHostKey ?? null, st?.seenHostKey ?? null);
  }

  /** 问题行［更新］：把这一版换到那台上（那一颗住机器卡）。 */
  async updateMachine(pageId: string): Promise<void> {
    await this.cardOfPage(pageId)?.update();
  }

  /** 拨那台的「连接这台」（问题行［连接］· 连接设置里的开关）。 */
  setConnect(pageId: string, on: boolean): void {
    const card = [...this.pageIdOf.entries()].find(([, id]) => id === pageId)?.[0];
    card?.setConnect(on);
  }

  /** 宿主照本机后端合好的那几句喂进来：页头下那一句照摆 `count`，不数台。 */
  setFleet(f: FleetLines): void {
    this.countLine.textContent = f.count;
  }

  /** 页头右侧：添加机器 ＋ ⋯（端口转发 · 全部刷新）。 */
  headActions(): HTMLElement[] {
    const add = button({ label: copyText("mobHosts.fab.aria"), icon: "plus", onClick: () => void this.openAdd() });
    const more = button({ label: copyText("history.row.more"), kind: "icon", icon: "more", hint: copyText("history.row.more") });
    more.addEventListener("click", () =>
      openMenu({ el: more, align: "end" }, [
        { label: copyText("machineList.menu.portForward"), onClick: () => openPortForwardPanel() },
        {
          label: copyText("machineList.head.refreshAll"),
          onClick: () => {
            void this.refresh().catch(() => {});
          },
        },
      ]),
    );
    return [add, more];
  }

  /** 一台的 ⋯ 菜单（列表那一行与机器页卡头同一份）。 */
  menuFor(pageId: string): MenuItem[] {
    if (pageId === LOCAL_MACHINE_PAGE_ID) {
      return [
        { label: copyText("accountChip.menu.refresh"), onClick: () => this.pages?.refreshMachine?.(LOCAL) },
        { divider: true, label: "" },
        { label: copyText("machineList.menu.cc"), onClick: () => this.pages?.openMachineSection?.(pageId, "cc") },
      ];
    }
    const card = [...this.pageIdOf.entries()].find(([, id]) => id === pageId)?.[0];
    if (!card) return [];
    const origin = card.savedName();
    return [
      { label: copyText("main.cmd.newSession"), onClick: () => void card.openLauncher() },
      { label: copyText("machineAliases.rc.open"), onClick: () => void card.openFiles() },
      { label: copyText("machineList.menu.portForward"), onClick: () => openPortForwardPanel() },
      { label: copyText("accountChip.menu.refresh"), enabled: origin !== "", onClick: () => this.pages?.refreshMachine?.(origin) },
      { divider: true, label: "" },
      { label: copyText("machinePage.conn.toggle"), onClick: () => this.pages?.openMachineSection?.(pageId, "conn") },
      { label: copyText("machineList.menu.cc"), onClick: () => this.pages?.openMachineSection?.(pageId, "cc") },
      { divider: true, label: "" },
      { label: copyText("machineList.menu.remove"), danger: true, onClick: () => void this.removeCard(card) },
    ];
  }

  /** 那一页那台的 `user@host`（`withPort` ⇒ 带 `:端口`）；不是远端机器页 ⇒ `null`；没填主机 ⇒ 空串。 */
  private whoOfPage(pageId: string, withPort: boolean): string | null {
    const card = [...this.pageIdOf.entries()].find(([, id]) => id === pageId)?.[0];
    if (!card) return null;
    const c = card.collect();
    if (!c.host) return "";
    const who = c.user ? `${c.user}@${c.host}` : c.host;
    return withPort && c.port !== undefined ? `${who}:${c.port}` : who;
  }

  /** 列表那一行的第二行：`user@host · 系统`。 */
  private listMetaOfPage(pageId: string): string {
    if (pageId === LOCAL_MACHINE_PAGE_ID) return localMeta("list", this.factsOfOrigin(LOCAL));
    const who = this.whoOfPage(pageId, false);
    if (!who) return "";
    return machineMeta("list", who, this.factsOfOrigin(this.originOfPage(pageId) ?? ""));
  }

  /** 机器页卡头第二行：`user@host:端口 · 系统 · 版本 x`（没填主机 ⇒ 空；不是远端机器页 ⇒ `null`）。 */
  metaOfPage(pageId: string): string | null {
    if (pageId === LOCAL_MACHINE_PAGE_ID) return localMeta("head", this.factsOfOrigin(LOCAL));
    const who = this.whoOfPage(pageId, true);
    if (who === null || who === "") return who;
    return machineMeta("head", who, this.factsOfOrigin(this.originOfPage(pageId) ?? ""));
  }

  /**
   * 照读回的机器表对账（按盘上的名字认卡，不整批重建）：没变的那台卡 · 页 · 行原样留着；盘上改了值的那台在原页上换新值；
   * 盘上没了的才撤它那一页；多出来的照常加；行照盘上的先后排。本机那一行 · 那一页建一次就留着。
   * 整批撤了重建会撤掉正在看的那一页，路由退回父页「机器」（点进一台之后回包才到 ⇒ 被弹回列表）。
   */
  private rebuildCards(hosts: MachineRow[]): void {
    const onDisk = new Set(hosts.map((h) => h.name));
    // 盘上没了的那几台：那一行 · 那一页拿掉，卡作废、页 id 一起释放。还没落过盘的新卡不归盘上管，留着。
    for (const c of [...this.cards]) {
      if (c.persistedKey === null || onDisk.has(c.persistedKey)) continue;
      this.dropCard(c);
      c.dispose();
      this.pageIdOf.delete(c);
    }
    let localRow = this.findMachineRow(LOCAL_MACHINE_PAGE_ID);
    if (localRow === null) {
      localRow = this.buildLocalRow();
      if (this.pages) {
        // 本机页的内容由宿主（panel）填 —— 它拿得到那几块 per-machine 分节，本分节拿不到。
        const localPage = document.createElement("div");
        localPage.className = "machine-page-local";
        this.pages.addMachinePage(LOCAL_MACHINE_PAGE_ID, machineName(LOCAL), localPage);
        this.machinePageIds.push(LOCAL_MACHINE_PAGE_ID);
      }
    }
    this.machinesContainer.prepend(localRow);
    if (this.rowExtras && this.rowsTail === null) {
      this.rowsTail = this.guardedExtra(() => this.rowExtras!.tail());
      this.machinesContainer.appendChild(this.rowsTail);
    }
    // 照名字认卡；同名的（手改出来的）照先后一张认一条。删了 · 撤销条还在的那几张也算认过：盘上那一条到点才删，不另建一张。
    const byKey = new Map<string, MachineCard[]>();
    for (const c of [...this.removing, ...this.cards]) {
      if (c.persistedKey !== null) byKey.set(c.persistedKey, [...(byKey.get(c.persistedKey) ?? []), c]);
    }
    const order: MachineCard[] = [];
    for (const h of hosts) {
      const had = byKey.get(h.name)?.shift();
      if (had && this.removing.has(had)) continue;
      if (had) {
        if (!sameHost(had.collect(), h.host)) {
          had.takeSaved(h.host);
          this.refreshMachineRow(had);
        }
        had.setHostKeys(this.original.hostKeys?.[h.name] ?? []);
        order.push(had);
        continue;
      }
      // 从 config 来的卡片默认折叠（只显示机器名）——多机时列表整洁；点名称展开编辑。
      // 从盘上来的卡片带着后端读回的名字当 persistedKey。
      order.push(this.appendCard(h.host, true, h.name));
    }
    // 照盘上的先后排（还没落过盘的新卡排在后面）；尾巴永远在最后。
    for (const c of [...order, ...this.cards.filter((c) => c.persistedKey === null)]) {
      const pageId = this.pageIdFor(c);
      const el = this.pages && pageId ? this.findMachineRow(pageId) : c.element;
      if (el) this.machinesContainer.insertBefore(el, this.rowsTail);
    }
    this.cards = [...order, ...this.cards.filter((c) => !order.includes(c))];
    // 本编辑器这次加载时看到的 key 集合：删除以它为基准，不以盘上全量（一页只对自己加载过的负责）。
    this.loadedKeys = hosts.map((r) => r.name);
    this.updateEmptyHint();
  }

  private appendCard(
    initial: Host,
    collapsed = false,
    persistedKey: string | null = null,
  ): MachineCard {
    const card = new MachineCard(
      initial,
      {
        onChange: () => void this.save(),
        onRemove: (c) => void this.removeCard(c),
        onStatusChanged: (c) => this.refreshMachineRow(c),
        tryCells: (c, next) => tryRemoteConfig({ upsert: [{ key: c.persistedKey, value: next, was: c.persistedKey === null ? undefined : findHostByOrigin(this.original.hosts, c.persistedKey)?.host }] }),
      },
      collapsed,
      persistedKey,
    );
    if (persistedKey !== null) card.setHostKeys(this.original.hostKeys?.[persistedKey] ?? []);
    this.cards.push(card);
    if (this.pages) {
      // 表单在这台机器自己那一页；列表里只留一行（名字 ＋ 状态 ＋ 点进去）。
      const id = this.assignPageId(card, persistedKey ?? card.displayName());
      card.setPageMode();
      this.pages.addMachinePage(id, card.displayName(), card.element, card.parts());
      this.machinePageIds.push(id);
      const row = this.machinesContainer.insertBefore(
        this.buildRow(id, card.displayName(), "", card.savedName()),
        this.rowsTail,
      );
      const meta = row.querySelector<HTMLElement>(".remote-machine-meta");
      if (meta) meta.textContent = this.listMetaOfPage(id);
    } else {
      this.machinesContainer.appendChild(card.element);
    }
    this.updateEmptyHint();
    return card;
  }

  /** 往一行上挂宿主给的格子。宿主那一侧抛了**不许把机器列表带走**（同 `safeBlock` 的隔离）。 */
  private guardedExtra(make: () => HTMLElement): HTMLElement {
    try {
      return make();
    } catch (e) {
      console.warn("[remote-section] 行上的附加格子没建起来：", e);
      return document.createElement("span");
    }
  }

  /**
   * 列表里的一行：名字 ＋ 状态条 ＋ 点进去（编辑表单在那台机器自己那页）。
   * 状态条只在行上：详情页上看的是那些动作按钮本身的结果，不需要再来一份缓存结论。
   */
  private findMachineRow(pageId: string): HTMLElement | null {
    for (const el of this.machinesContainer.children) {
      if ((el as HTMLElement).dataset?.pageId === pageId) return el as HTMLElement;
    }
    return null;
  }

  /**
   * 给这张卡定一个此后不再变的页 id：只在创建时定一次，之后一律查表 ——「这一条是谁」不能从会变的显示值（名字、origin）里现推，
   * 否则空白卡连点两次「添加」撞重复注册，改名之后列表行 / 导航项 / 详情页对不上、删不掉。
   * 冲突时加 `#n` 后缀而不是抛：重名是用户输入的正常后果，不该炸掉整个列表。
   */
  private assignPageId(card: MachineCard, base: string): string {
    // 空白卡（还没填 host/label）没有可读身份 —— 给个占位，别让它变成裸 `machine:`。
    const stem = `${MACHINE_PAGE_PREFIX}${base || "<new>"}`;
    let id = stem;
    for (let n = 2; this.machinePageIds.includes(id); n += 1) id = `${stem}#${n}`;
    this.pageIdOf.set(card, id);
    return id;
  }

  /**
   * 某一页此刻讲的是哪台：按那张卡现在的名字（改过名的是新名）。还没名字的空白卡、不是机器页 ⇒ `null`。
   * 页 id 建卡时定死、不跟着改名走，所以「切到这一页 = 看哪台」要问这里，不能从页 id 里抠。
   */
  /** 这一页的卡还没填主机地址（不是一台连得上的机器：名字填了也一样）。 */
  isUnconfiguredPage(pageId: string): boolean {
    for (const [card, id] of this.pageIdOf) {
      if (id === pageId) return card.collect().host.trim() === "";
    }
    return false;
  }

  /** 这台（按名字）的页 id；列表里没有 ⇒ `null`。 */
  pageIdOfMachine(origin: string): string | null {
    for (const [card, id] of this.pageIdOf) if (card.persistedKey === origin) return id;
    return null;
  }

  originOfPage(pageId: string): string | null {
    for (const [card, id] of this.pageIdOf) {
      if (id === pageId) return card.persistedKey;
    }
    return null;
  }

  /** 这张卡的页 id。创建时定死，**绝不重算**（理由见 `assignPageId`）。 */
  private pageIdFor(card: MachineCard): string | null {
    return this.pageIdOf.get(card) ?? null;
  }

  /** 刷新某台机器在列表里那一行（名字 ＋ 状态条）。没有分页宿主时什么都不用做。 */
  private refreshMachineRow(card: MachineCard): void {
    if (!this.pages) return;
    const pageId = this.pageIdFor(card);
    if (!pageId) return;
    const row = this.findMachineRow(pageId);
    if (!row) return;
    const nameBtn = row.querySelector<HTMLElement>(".remote-machine-open");
    if (nameBtn) nameBtn.textContent = card.displayName();
    const meta = row.querySelector<HTMLElement>(".remote-machine-meta");
    if (meta) meta.textContent = this.listMetaOfPage(pageId);
    const origin = card.savedName();
    if (row.dataset.origin !== origin) {
      row.dataset.origin = origin;
      delete row.dataset.summaryAsked;
    }
    this.pages.renameMachinePage?.(pageId, card.displayName());
  }

  /** 「添加机器」：框里点「添加」才建卡、写盘；没存上 ⇒ 卡收回去、框不关。 */
  /** 机器表里有几台（上一次读回的那一份）。 */
  machineCount(): number {
    return this.original.hosts.length;
  }

  /** 页头［添加机器］·「开始用」第三步 · 命令面板「加入机器表… · <名字>」同一个口（`prefill`：打的名字）。 */
  addMachine(prefill?: string): Promise<boolean> {
    return this.openAdd(prefill);
  }

  private openAdd(prefill?: string): Promise<boolean> {
    return openAddMachine({
      prefill,
      tryAdd: (cfgs) => tryRemoteConfig({ upsert: cfgs.map((value) => ({ key: null, value })) }),
      imported: () => importSshHosts(),
      add: async (cfgs) => {
        const cards = cfgs.map((c) => this.appendCard(c));
        const said = await this.save();
        if (said === null) {
          this.hideBanner();
          toast(copyText("addMachine.save.done", { names: cards.map((c) => c.displayName()).join(copyText("kit.text.sep")) }), "", { level: "success" });
          return null;
        }
        // 没存上 ⇒ 卡收回去，框顶照那一句说（后端说的原因，不一律说「别处改过」）。
        for (const c of cards) this.dropCard(c);
        this.hideBanner();
        return said;
      },
    });
  }

  /** 界面上拿掉一张卡（那一行 · 那一页），不写盘。 */
  private dropCard(card: MachineCard): { idx: number; pageId: string | null; row: HTMLElement | null; after: Element | null } {
    const idx = this.cards.indexOf(card);
    const pageId = this.pageIdFor(card);
    const row = pageId ? this.findMachineRow(pageId) : null;
    const after = row?.nextElementSibling ?? null;
    if (idx >= 0) this.cards.splice(idx, 1);
    card.element.remove();
    if (pageId) {
      this.pages?.removeMachinePage(pageId);
      this.machinePageIds = this.machinePageIds.filter((x) => x !== pageId);
      row?.remove();
    }
    this.updateEmptyHint();
    return { idx, pageId, row, after };
  }

  /**
   * 从列表删除（撤得回 ⇒ 不问）：那一行、那一页当场拿掉，出「已删除 X ［撤销］」8 秒；
   * 撤销 ⇒ 原样放回（连接设置一格不丢）；没撤 ⇒ 到点才写盘、清那台的上次值（本机后端记的）、停掉经它的端口转发。
   * 那台正有端口转发 ⇒ 那一句带上「停止转发 n」（数由壳答，`machine_interrupts`）。
   */
  private async removeCard(card: MachineCard): Promise<void> {
    if (!this.cards.includes(card)) return;
    const name = card.displayName();
    const origin = card.persistedKey;
    const forwards = origin ? await askForwards(origin) : 0;
    if (!this.cards.includes(card)) return;
    const { idx, pageId, row, after } = this.dropCard(card);
    this.removing.add(card);
    let undone = false;
    undoToast(
      forwards > 0 ? copyText("machineList.remove.doneForwards", { machine: name, n: forwards }) : copyText("machineList.remove.done", { machine: name }),
      () => {
        undone = true;
        this.removing.delete(card);
        this.cards.splice(Math.min(idx, this.cards.length), 0, card);
        if (pageId && this.pages) {
          this.pages.addMachinePage(pageId, card.displayName(), card.element, card.parts());
          this.machinePageIds.push(pageId);
        }
        if (row) this.machinesContainer.insertBefore(row, after?.parentNode === this.machinesContainer ? after : this.rowsTail);
        this.updateEmptyHint();
        void this.save();
      },
      () => {
        if (undone) return;
        this.removing.delete(card);
        card.dispose();
        if (card.persistedKey) void forgetSeen(card.persistedKey);
        this.pageIdOf.delete(card);
        void this.save();
        if (origin && forwards > 0) void stopForwardsOf(origin);
      },
    );
  }

  private updateEmptyHint(): void {
    this.emptyHint.style.display = this.cards.length === 0 ? "block" : "none";
  }

  // === DOM 构建 ===

  private build(): HTMLElement {
    const group = document.createElement("div");
    group.className = this.headless ? "settings-headless" : "settings-group";

    if (!this.headless) {
      const heading = document.createElement("div");
      heading.className = "settings-group-title";
      heading.textContent = copyText("remote.build.title");
      heading.appendChild(makeInfoIcon(REMOTE_INFO_TEXT()));
      group.appendChild(heading);
    }

    this.banner = document.createElement("div");
    this.banner.className = "settings-banner";
    group.appendChild(this.banner);

    // 紧跟在 banner 后面、仍在工具条与列表之上。⚠ 排在 banner **之后**：
    //   `pending-and-block-errors.vitest.ts` 按「这一块第一个 `.settings-banner`」找动作结果那一条。
    this.unrecognizedNote = document.createElement("div");
    this.unrecognizedNote.className = "settings-banner remote-config-unrecognized";
    group.appendChild(this.unrecognizedNote);

    // 一条工具条：＋ 添加 · 从 ssh config 导入 · 批量导入 · 端口转发 · [x] 启用远端模式。
    //   都是改这份列表本身的（加一台 / 导入一批 / 全局开关 / 跨机器的隧道台）；某一台的事在它的详情页上。
    this.countLine = document.createElement("div");
    this.countLine.className = "settings-page-sub remote-machine-count";
    group.appendChild(this.countLine);

    this.importHint = document.createElement("div");
    this.importHint.className = "settings-hint";
    this.importHint.style.display = "none";
    group.appendChild(this.importHint);

    // 「还差什么」—— 新用户一站式的落点：只读账本、不发请求；空的时候整块不渲染。
    this.machinesContainer = document.createElement("div");
    this.machinesContainer.className = "remote-machines";
    group.appendChild(this.machinesContainer);

    // 空列表提示（控件都在上方那条工具条上）。
    this.emptyHint = document.createElement("div");
    this.emptyHint.className = "settings-hint";
    this.emptyHint.textContent =
      copyText("remote.build.empty");
    this.emptyHint.style.display = "none";
    group.appendChild(this.emptyHint);

    // 4. Feature ②：远端 ↗ 拉前用的只读 ccm wrapper 片段

    return group;
  }

  // === 数据 ===

  /** 任一控件变化 → 组装 → merge 进 config.json → 提示重启；写走统一写口。存进去了 ⇒ `null`；没存进去 ⇒ 那一句（原因也画在横幅上）。 */
  private async save(): Promise<string | null> {
    // 地址 · 用户填没填不在这里判：写口照机器表那一道拒、那一句画在横幅上（新加的卡都过了添加框那一问）。
    const saving = this.cards;

    // 局部合并，不整表覆盖（整表覆盖会把不在本页的机器静默删光）：
    // - upsert 用每张卡的 `persistedKey` 定位盘上那一条 ⇒ 改 label（换 origin）仍是改那一条，不变成「新增 ＋ 孤儿」；
    // - remove 只取「加载时见过、现在卡片没了」的那些 ⇒ 没加载过的机器字节不动。
    // 按出现次数比、不按集合比：两台 origin 相同时删掉其中一台，集合比会算出 remove=[]。
    const countBy = (keys: (string | null)[]): Map<string, number> => {
      const m = new Map<string, number>();
      for (const k of keys) if (k !== null) m.set(k, (m.get(k) ?? 0) + 1);
      return m;
    };
    const liveCount = countBy(saving.map((c) => c.persistedKey));
    // 每张已在盘上的卡带上加载时那份（origin 在加载时恰好一台的才带）⇒ 数据层按格改、只交动过的格。
    const loadedCount = countBy(this.loadedKeys);
    const wasOf = (k: string | null): Host | undefined =>
      k !== null && loadedCount.get(k) === 1 ? findHostByOrigin(this.original.hosts, k)?.host : undefined;
    const end = await write(() =>
      patchRemoteConfig({
        upsert: saving.map((c) => ({
          key: c.persistedKey,
          value: c.collect(),
          was: wasOf(c.persistedKey),
        })),
        remove: [...countBy(this.loadedKeys)]
          .filter(([k, n]) => n > (liveCount.get(k) ?? 0))
          .map(([k]) => k),
      }),
    );
    if (!end.ok) {
      console.warn("save remote config failed:", end.error);
      this.showFailure(copyText("remote.save.failed"), end.error);
      return end.said;
    }
    // 落盘成功后卡片身份跟到写口读回的那个名字上（用户这次可能就是在改名；名字只认后端算好的那一格）。
    const next = end.value ?? this.original;
    for (const c of saving) {
      const now = c.collect();
      const row = next.hosts.find((r) => sameHost(r.host, now));
      if (row) {
        c.persistedKey = row.name;
        // 库里记着的那几枚照写口读回的那一份交给卡（新加的那台建卡时还没有名字，指纹只在这一刻拿得到）。
        c.setHostKeys(next.hostKeys?.[row.name] ?? []);
      }
      c.renderStatusStrip();
    }
    this.loadedKeys = saving.map((c) => c.persistedKey!);

    const changed = !sameRemote(next, this.original);
    this.original = next;
    if (changed) {
      this.showBanner(copyText("remote.save.done"));
    }
    // 机器表改了 ⇒ 本机后端推 `changed {machines}`，壳照它当场对齐那几条流（加的去连、删的 · 停用的断开、改了连接参数的重连）。
    // 停用 · 开回来由那台的下一份状态画（后端照存下的机器表写「已停用」），这里不照表单先画一遍。
    if (changed) this.pages?.machinesReconciled?.();
    return null;
  }

  private showBanner(text: string): void {
    this.banner.textContent = text;
    this.banner.classList.add("settings-banner-show");
  }

  /** 一次失败出在横幅上：那一句（[`sayFailure`]）＋［复制详情］。 */
  private showFailure(title: string, e: unknown): void {
    sayFailure(this.banner, title, e);
    this.banner.classList.add("settings-banner-show");
  }

  private hideBanner(): void {
    this.banner.textContent = "";
    this.banner.classList.remove("settings-banner-show");
  }
}

// === config.json 读写（多机）===

/** 把一个任意 JSON 对象规整成 Host（缺失/类型不对走默认）。 */
// 读写都在 `remote-config.ts`（写入口 `patchRemoteConfig`，按键认元素局部合并）；`sameHost` / `sameRemote`（下方）是界面的 dirty-check。

function sameHost(a: Host, b: Host): boolean {
  return (
    a.label === b.label &&
    a.host === b.host &&
    a.port === b.port &&
    a.user === b.user &&
    a.keyPath === b.keyPath &&
    a.jump === b.jump &&
    a.connect === b.connect &&
    // 只改「备用地址」也算变更：漏了它，「需重启生效」横幅不出，新地址不生效。
    a.addresses.length === b.addresses.length &&
    a.addresses.every((x, i) => x === b.addresses[i])
  );
}

function sameRemote(a: RemoteConfig, b: RemoteConfig): boolean {
  return (
    a.hosts.length === b.hosts.length &&
    a.hosts.every((h, i) => h.name === b.hosts[i].name && sameHost(h.host, b.hosts[i].host))
  );
}
