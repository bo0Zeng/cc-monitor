/**
 * 设置窗里 machines 那两页：「机器」（机器列表 ＋ 各台的子页）·「文件与数据」。面板交 [`SettingsPagesHost`]（路由器 · 分区块隔离 ·
 * 首次可见才放的 I/O · 别的功能跟着当前机器搬的几块与几行 · Claude 目录那一块），这里建页、注册路由、画各台的状态，
 * 回给面板 [`SettingsPages`]（每次打开 · 目的地落在哪一页 · 切过去之后接走没有）。
 */
import { onLocalBackend, onMachineState } from "../../../machine-feed";
import type { LocalBackend } from "../../../generated/LocalBackend";
import { copyText } from "../../../copy-table";
import { makeSkeleton } from "../../../settings/skeleton";
import { setCurrentMachine } from "../../../machine-context";
import { LOCAL, isLocalOrigin, type Machine } from "../../../ipc/origin";
import { failToast } from "../../../kit/toast";
import { localBackendFace } from "../../../local-backend-face";
import { ADD_MACHINE_ANCHOR } from "../../../settings-dest";
import { machineName } from "../../../control-said";
import type { SettingsTarget } from "../../../open-settings";
import type { PlacedBlock, SettingsPages, SettingsPagesHost } from "../../../ui-feature";
import { updateBackend } from "../backend-deploy";
import { DataSection } from "../footprint/settings/data-section";
import { DataPage } from "../footprint/settings/data-page";
import { BackendSection } from "./backend-section";
import type { MachineCardParts } from "./machine-card";
import { rereadAliases } from "./machine-aliases"; // 机器页 ②「别名」（两个平台一份，含 PowerShell 的终端集成）
import { machineLaunchRows } from "./machine-launch-rows"; // 每台「这台上的 cc-monitor」里怎么起会话那两格
import { buildMachinePage, dotLabel, localMeta, UNKNOWN_FACE, type MachinePage } from "./machine-page";
import { machineFace, type MachineFix, type MachineState } from "./machine-state";
import { LOCAL_MACHINE_PAGE_ID, MACHINE_PAGE_PREFIX, RemoteSection } from "./remote-section";

/** 这两页的路由 id（目的地的 `page` 用同一套）。 */
const PAGE = { machines: "machines", data: "data" } as const;

/** 目的地 `tab` → 机器页里的栏。 */
const MACHINE_TAB_OF_TARGET: Record<string, string> = { acct: "acct", rot: "rot", config: "config" };

/** 面板建好路由器后叫一次（`settings-hook.ts` 登的 `pages`）。 */
export function machinesPages(host: SettingsPagesHost): SettingsPages {
  return new MachinesPages(host);
}

class MachinesPages implements SettingsPages {
  private readonly router: SettingsPagesHost["router"];
  /** 跟着当前机器页走的那几块分节（整块搬 DOM，不每台各起一份）。 */
  private perMachineSlot!: HTMLElement;
  /** 机器列表页上的加载态（不是兜底态）；机器页注册上来就撤掉。 */
  private perMachineFallbackHint!: HTMLElement;
  /** 机器页注册上来过没有：兜底态的判别式。 */
  private machinePageRegistered = false;
  private perMachineBlocks: PlacedBlock[] = [];
  /** 本次打开以来按机器那几块放过 I/O 没有。`open()` 清零（重开要看新读数）。 */
  private perMachineLoaded = false;
  /** pageId → 该页「账号 / 轮换 / 终端」三栏的容器。 */
  private machineTabSlots = new Map<string, { acct: HTMLElement; rot: HTMLElement; term: HTMLElement }>();
  /** 机器页 id → 它的卡头与两栏。 */
  private readonly machinePages = new Map<string, MachinePage>();
  /** 机器页 id → 那一页「怎么起会话」几格的改名口（说明里写着那台的名字，页改名时一起换）。 */
  private readonly launchRenames = new Map<string, (name: string) => void>();
  /** 机器表那一趟读完了（成或败）：还没注册的机器页不会再来了。 */
  private machinePagesSettled = false;
  /** 「数据位置」展示区。 */
  private dataSection?: DataSection;
  /** 「文件与数据」两栏那一页。 */
  private dataPage?: DataPage;
  /** 远端（SSH）配置区。 */
  private remoteSection?: RemoteSection;
  /** 后端开关区（并进机器列表各行）。 */
  private backendSection?: BackendSection;
  /** 后端报来的各台状态成品（按后端那套名字）。 */
  private readonly stateOf = new Map<string, MachineState>();
  /** 壳说本机后端此刻没起来的那一格（起着 ⇒ `null`）：有它时本机那台照它画。 */
  private localDown: LocalBackend | null = null;

  constructor(private readonly host: SettingsPagesHost) {
    this.router = host.router;
    this.build();
    // 那台的状态一变，壳推一帧：点 · 词 · 问题行原位换（不轮询）。
    // 机器列表页头那一句（几台 · 离线 · 要更新）由本机后端合好随它推，照摆。
    onMachineState(
      (origin, m) => this.takeMachine(origin, m),
      (f) => this.remoteSection?.setFleet(f),
    );
    onLocalBackend((l) => this.paintLocalBackend(l));
  }

  open(): void {
    this.perMachineLoaded = false;
    // 每次打开重拉远端配置，跟外部改动对齐。`refresh()` 失败会画在那一块自己的 banner 上；这里 catch 掉，免得同一件事在状态栏再说一遍。
    void this.remoteSection?.refresh().catch(() => {});
    // 后端状态是运行期的东西，每次打开都重拉；它住落地页（「机器」），不在延后那一档。
    void this.backendSection?.refresh();
  }

  pageOf(t: SettingsTarget): string | "wait" | null {
    let pageId: string | null = null;
    if (t.machine) {
      pageId = isLocalOrigin(t.machine) ? LOCAL_MACHINE_PAGE_ID : (this.remoteSection?.pageIdOfMachine(t.machine) ?? null);
      if (!pageId || !this.router.has(pageId)) {
        // 机器页还没注册上来（读机器表是异步的）⇒ 留着，注册了再落；列表都读完了还没有 ⇒ 落在机器列表。
        if (!this.machinePagesSettled) return "wait";
        pageId = PAGE.machines;
      }
    } else if (t.page === PAGE.machines || t.page === PAGE.data) {
      pageId = t.page;
    } else {
      return null;
    }
    // 添加机器框（命令面板「加入机器表… · <名字>」）：等机器表读回来再开（框里「已在列表里」· 撞名都照它判）。
    if (this.adding(t, pageId) && !this.machinePagesSettled) return "wait";
    return pageId;
  }

  land(t: SettingsTarget, pageId: string): true | HTMLElement | null {
    if (this.adding(t, pageId)) {
      void this.remoteSection?.addMachine(t.anchor?.slice(ADD_MACHINE_ANCHOR.length) || undefined);
      return true;
    }
    // 文件与数据那一页的锚点带着机器（`chores:<origin>` · `placed:<origin>`）：交给那一页落（那一段可能还没读回来）。
    if (pageId === PAGE.data && t.anchor && /^(chores|placed):/.test(t.anchor)) {
      this.dataPage?.focus(t.anchor);
      return true;
    }
    const tabs = this.machinePages.get(pageId)?.tabs;
    const tabId = t.tab ? MACHINE_TAB_OF_TARGET[t.tab] : undefined;
    if (!tabs || !tabId) return null;
    tabs.navigate(`${pageId}#${tabId}`);
    return tabs.navButtonOf(`${pageId}#${tabId}`);
  }

  private adding(t: SettingsTarget, pageId: string): boolean {
    return pageId === PAGE.machines && t.anchor?.startsWith(ADD_MACHINE_ANCHOR) === true;
  }

  /** 那台的一份状态成品到了：记下，照它画（[`paintMachine`]）。 */
  private takeMachine(origin: string, m: MachineState): void {
    this.stateOf.set(origin, m);
    // 「这台上的 cc-monitor」那一格的在不在 · 版本照这份成品：换了一份就叫它重画（它写完那一句，折叠头跟着换）。
    this.backendSection?.machineChanged(origin);
    this.paintMachine(origin);
  }

  /**
   * 画那台（导航点 · 列表那一行 · 卡头 · 第二行的系统与版本）：这几格只由这里写，照一份样子 ——
   * 本机后端没起来 ⇒ 壳那一格（本机那台此刻没有后端写的状态）；有那台的状态成品 ⇒ 照它（停用也是它写的）；都没有 ⇒「说不清」。
   * 页 · 列表那一行还没建好 ⇒ 建好那一刻再来一次（`addMachinePage` · `onMachinePagesSettled`）。
   */
  private paintMachine(origin: string): void {
    const local = isLocalOrigin(origin);
    const pageId = local ? LOCAL_MACHINE_PAGE_ID : this.remoteSection?.pageIdOfMachine(origin);
    if (!pageId) return;
    const name = local ? machineName(LOCAL) : machineName(origin);
    const page = this.machinePages.get(pageId);
    const down = local && this.localDown ? localBackendFace(this.localDown) : null;
    if (down && this.localDown) {
      this.remoteSection?.setLocalBackend(this.localDown);
      this.router.setNavDot(pageId, down.dot, dotLabel(name, down));
      page?.setMachine(down);
      return;
    }
    const m = this.stateOf.get(origin) ?? null;
    const face = m ? machineFace(m) : UNKNOWN_FACE;
    if (m) this.remoteSection?.setFacts(origin, { os: m.os, version: m.version });
    this.remoteSection?.setMachine(pageId, m);
    this.router.setNavDot(pageId, face.dot, dotLabel(m?.name ?? name, face));
    if (!page) return;
    page.setMachine(face);
    const meta = this.remoteSection?.metaOfPage(pageId);
    if (meta !== undefined && meta !== null) page.setMeta(meta);
  }

  /** 每台都照已到的重画一遍（列表重建完 · 机器表改完）。 */
  private repaintMachines(): void {
    for (const origin of new Set([...this.stateOf.keys(), ...(this.localDown ? [LOCAL] : [])])) this.paintMachine(origin);
  }

  /**
   * 壳说本机后端起没起来：没起来 ⇒ 本机那台照壳那一格画（本机后端写过的那份已不作数，丢掉）；
   * 起来了 ⇒ 撤下壳那一格，照本机后端推来的那一份（还没到 ⇒「说不清」）。
   */
  private paintLocalBackend(l: LocalBackend): void {
    const down = localBackendFace(l) !== null;
    if (!down && this.localDown === null) return;
    if (down && this.localDown === null) this.stateOf.delete(LOCAL);
    this.localDown = down ? l : null;
    this.paintMachine(LOCAL);
  }

  /** 问题行上交到宿主的修法：重试（叫那条流当场重拨）· 更新（换上这一版，再重拨）。 */
  private async runFix(pageId: string, fix: MachineFix): Promise<void> {
    const origin = pageId === LOCAL_MACHINE_PAGE_ID ? LOCAL : this.remoteSection?.originOfPage(pageId);
    if (!origin) return;
    if (fix === "compare_fingerprint") {
      await this.remoteSection?.compareFingerprint(pageId);
      return;
    }
    try {
      // 本机的［更新］（口上是上一版 app 留下的后端）：同一个更新框问过、停掉它、起这一版；取消 ⇒ 不再去起。
      if (fix === "update" && isLocalOrigin(origin)) {
        if ((await updateBackend(origin, machineName(origin))) === null) return;
      } else if (fix === "update") await this.remoteSection?.updateMachine(pageId);
      await this.backendSection?.reconnect(origin);
    } catch (e) {
      failToast(copyText("mobIdentity.op.failed"), e);
    }
  }

  /** 把按机器的那几块分节搬到某一页上（`appendChild` 即搬，同一时刻只在一页上），并按对本机 / 远端有没有意义显隐。 */
  private movePerMachineTo(page: HTMLElement, isLocal: boolean, pageId?: string): void {
    const movable = this.perMachineBlocks;
    for (const b of movable) {
      b.el.hidden = b.appliesTo !== "both" && b.appliesTo !== (isLocal ? "local" : "remote");
    }
    const slots = pageId ? this.machineTabSlots.get(pageId) : undefined;
    if (slots) {
      // 分栏页：每块按 `tab` 归到「账号 / 轮换 / 终端」栏里。
      for (const b of movable) slots[b.tab].appendChild(b.el);
      return;
    }
    // 没有分栏（本机页 · 兜底落点）⇒ 整块搬。
    for (const b of movable) this.perMachineSlot.appendChild(b.el);
    page.appendChild(this.perMachineSlot);
  }

  /** 一台机器的页（本机远端同形）：卡头（连接设置 · 这台上的 cc-monitor）＋ 账号 · 别名与配置文件。 */
  private buildMachinePage(pageId: string, title: string, parts?: MachineCardParts): MachinePage {
    const local = pageId === LOCAL_MACHINE_PAGE_ID;
    const origin: Machine = local ? LOCAL : (this.remoteSection?.originOfPage(pageId) ?? "");
    const cc: HTMLElement[] = [];
    if (origin && this.backendSection) {
      try {
        // 那台的偏好那几格（启动程序 · 恢复到 tmux 里 · 别的功能登的几行 · 状态行 · 上下文上限）：这一页第一次可见才问那台。
        const launch = machineLaunchRows(origin, title);
        this.launchRenames.set(pageId, launch.rename);
        const more = this.host.machineRows(origin);
        const load = (): void => {
          launch.load();
          more.load();
        };
        if (this.host.visited(pageId)) load();
        else this.host.onFirstVisit(pageId, load);
        const rows = [...launch.rows, ...more.rows, ...(parts ? [parts.components] : [])];
        cc.push(this.backendSection.cellsFor(origin, { rows, trailing: parts?.uninstall }));
      } catch (e) {
        // 那几格没建起来不许把这一页带走（那台退到后端清单的尾巴里）。
        console.warn("[settings] 这台上的 cc-monitor 那几格没建起来：", e);
        if (parts) cc.push(parts.components);
      }
    } else if (parts) {
      cc.push(parts.components);
    }
    const page = buildMachinePage({
      pageId,
      name: title,
      meta: (local ? localMeta("head") : this.remoteSection?.metaOfPage(pageId)) ?? "",
      connection: parts?.connection,
      ccMonitor: cc,
      menu: () => this.remoteSection?.menuFor(pageId) ?? [],
      // 卡头问题行的修法：远端那几颗与机器列表那一行同一个口子；本机只有重试 / 更新（宿主做）。
      onFix: (fix) => (local ? void this.runFix(pageId, fix) : this.remoteSection?.runFix(pageId, fix)),
    });
    if (parts) page.slots.config.appendChild(parts.terminal);
    this.machinePages.set(pageId, page);
    this.machineTabSlots.set(pageId, { acct: page.slots.acct, rot: page.slots.rot, term: page.slots.config });
    return page;
  }

  private build(): void {
    const { router, host } = this;
    // 文件与数据：两栏（待办 · cc-monitor 放了什么）；本机那两块（Claude 目录 · cc-monitor 的文件）建好交进去。
    const dataPage = document.createElement("div");
    const ownFiles = host.safeBlock(
      copyText("data.ctor.title"),
      () => {
        const sec = new DataSection({ headless: true });
        this.dataSection = sec;
        return sec.element;
      },
      { untitled: true },
    );
    dataPage.appendChild(
      host.safeBlock(
        copyText("settingsPanel.nav.data"),
        () => {
          const page = new DataPage({
            claudeDir: host.claudeDir.build(),
            ownFiles,
            goTo: (t) => host.goTo(t),
            setBadge: (n) => router.setBadge(PAGE.data, n),
          });
          this.dataPage = page;
          return page.element;
        },
        { untitled: true },
      ),
    );

    // ---- 机器：改某一台机器的状态 ----
    const machinesPage = document.createElement("div");
    // 后端开关并进机器列表那一行上（`BackendSection.cellsFor`）。它构造失败不许把机器列表带走：
    // 失败时行上不挂那几格，这里亮一块「此区块加载失败」。
    let backend: BackendSection | undefined;
    try {
      backend = new BackendSection({
        headless: true,
        hosted: true,
        onSummary: (origin, text) => this.machinePages.get(isLocalOrigin(origin) ? LOCAL_MACHINE_PAGE_ID : (this.remoteSection?.pageIdOfMachine(origin) ?? ""))?.setCcSummary(text),
        stateOf: (origin) => this.stateOf.get(origin) ?? null,
      });
      this.backendSection = backend;
    } catch (e) {
      machinesPage.appendChild(
        host.safeBlock(copyText("backend.ctor.title"), () => {
          throw e;
        }),
      );
    }
    // 必须在 `safeBlock` 里：`RemoteSection` 构造会同步抛（远端分节里三句话必填的那个 `throw`），裸构造会让整个设置窗什么都上不了屏。
    // 失败时 `this.remoteSection` 留 `undefined`（`open()` 那边是 `?.refresh()`）。
    machinesPage.appendChild(
      host.safeBlock(
        copyText("settingsPanel.group.remote"),
        () => {
          // 每台机器的编辑表单去它自己那一页，列表里只留一行；分节只要「开页 / 收页 / 跳过去」。
          const sec = new RemoteSection({
            headless: true,
            rowExtras: backend && {
              // 后端清单里有、机器列表里没有的那几台（重名被后缀化 / 列表还没读出来）。
              tail: () => backend.element,
            },
            pages: {
              machinePagesSettled: () => this.onMachinePagesSettled(),
              addMachinePage: (id, title, _element, parts) => {
                // 机器页真注册上来了 ⇒ 兜底态不该出现。（那两句 `.hidden =` 住在 `onMachinePageRegistered()` 里：
                // `css-conventions.vitest.ts` 那把尺子只往上游找类名赋值，写在这儿它就看不见了。）
                this.onMachinePageRegistered();
                // 登记只能在这一刻填，只留这一份（每次 refresh 都会重注册同一批页）。按机器那几块是单例、跟着子页搬 ⇒
                // 任意一台子页第一次可见时放一次（`loadPerMachineOnce` 自己去重）；之后切机器由各块自己的订阅重读。
                host.resetFirstVisit(id, () => this.loadPerMachineOnce());
                // 机器页拆成横向几栏：复用 `SettingsRouter`（横向 ＋ 无页头），不另造一套 tab 原语。
                const pageEl = this.buildMachinePage(id, title, parts).element;
                router.addRoute({ id, title, element: pageEl, parentId: PAGE.machines, hideHead: true });
                // 本机页一出现就让那几块分节落在它上面（与 `machine-context` 的初始值本机对齐），否则用户点进某台之前它们不在文档里。
                if (id === LOCAL_MACHINE_PAGE_ID) this.movePerMachineTo(pageEl, true, id);
                const origin = id === LOCAL_MACHINE_PAGE_ID ? LOCAL : this.remoteSection?.originOfPage(id);
                if (origin) this.paintMachine(origin);
                host.pagesChanged();
              },
              removeMachinePage: (id) => {
                router.removeRoute(id);
                this.machinePages.delete(id);
                this.machineTabSlots.delete(id);
                this.launchRenames.delete(id);
                // 机器没了 ⇒ 它那一页的登记与「放过了没有」一起清（同名机器再出现时不会被当成已放过）。
                host.forget(id);
              },
              navigateToMachinePage: (id) => router.navigate(id),
              renameMachinePage: (id, title) => {
                router.setTitle(id, title);
                this.machinePages.get(id)?.setTitle(title);
                this.launchRenames.get(id)?.(title);
                const meta = this.remoteSection?.metaOfPage(id);
                if (meta !== undefined && meta !== null) this.machinePages.get(id)?.setMeta(meta);
              },
              openMachineSection: (id, section) => {
                router.navigate(id);
                this.machinePages.get(id)?.open(section);
              },
              refreshMachine: (origin) => void this.backendSection?.refreshOrigin(origin),
              runFix: (id, fix) => void this.runFix(id, fix),
              machinesReconciled: () => {
                this.repaintMachines();
                void this.backendSection?.refresh();
              },
            },
          });
          this.remoteSection = sec;
          return sec.element;
        },
        { untitled: true },
      ),
    );
    // 这几块讲的是某一台机器的事 ⇒ 单例、跟着「当前在看哪台机器」搬 DOM（不每台各起一份：同一时刻只有一页可见）。
    // `appliesTo` 决定它在本机页 / 远端页出不出现。
    this.perMachineSlot = document.createElement("div");
    this.perMachineSlot.className = "machine-page-sections";
    this.perMachineBlocks = host.machineBlocks();
    for (const b of this.perMachineBlocks) this.perMachineSlot.appendChild(b.el);
    // 兜底落点：`RemoteSection` 挂掉就没有机器页被注册，这几块会一起从界面上消失 ⇒ 那时把它们留在列表页上（位置不理想，但都能用）。
    // 平时机器列表是异步加载的 ⇒ slot 默认藏起来、先给一块骨架；机器页注册上来骨架撤掉、slot 被搬走。
    // 只在真失败时亮兜底：构造同步抛（`this.remoteSection` 留 `undefined`），或 `refresh()` reject 一个页都没来
    // （`machinePagesSettled()` 回调兜，不靠定时器猜）。
    this.perMachineSlot.hidden = true;
    this.perMachineFallbackHint = makeSkeleton("backend", copyText("kit.state.reading"));
    machinesPage.appendChild(this.perMachineFallbackHint);
    machinesPage.appendChild(this.perMachineSlot);
    // 构造同步抛 ⇒ 当场亮兜底。必须排在 slot 与提示建出来之后，否则它读两个还没赋值的字段，把一块挂了变成整个面板挂了。
    if (!this.remoteSection) this.revealPerMachineFallback(copyText("settingsPanel.machines.buildFailed"));
    router.addRoute({
      id: PAGE.machines,
      title: copyText("detail.label.machine"),
      element: machinesPage,
      icon: "machine",
      headActions: this.remoteSection?.headActions() ?? [],
    });
    router.addRoute({
      id: PAGE.data,
      title: copyText("settingsPanel.nav.data"),
      sub: copyText("dataPage.page.sub"),
      element: dataPage,
      icon: "files",
      gapBefore: true,
    });
    // 第一次切进来才问（之后靠［全部重查］显式补一刀；切页不是轮询）。
    host.onFirstVisit(PAGE.data, () => {
      this.dataSection?.loadNow();
      this.dataPage?.loadNow();
      host.claudeDir.load();
    });

    // 切到某台机器页 ⇒ 把那几块分节搬进来、同步「当前在看哪台」。挂在路由器这一层：切页有两个入口（导航项 · 列表行），这里两条都覆盖。
    router.onNavigate((id) => {
      if (!id.startsWith(MACHINE_PAGE_PREFIX)) return;
      const isLocal = id === LOCAL_MACHINE_PAGE_ID;
      // 页 id 建卡时定死、不跟着改名走 ⇒ 这页讲的是哪台问机器列表（改过名的是新名；刚导入的是它的别名）。
      // 还没填主机地址的卡不是一台连得上的机器 ⇒ 不切当前机器、不把按机器的那几块搬过来（它们会去问一台不存在的机器）。
      if (!isLocal && this.remoteSection?.isUnconfiguredPage(id)) return;
      setCurrentMachine(isLocal ? LOCAL : (this.remoteSection?.originOfPage(id) ?? id.slice(MACHINE_PAGE_PREFIX.length)));
      // 回到机器页 ＝ 展开过的那几块重读一次（照提示在终端里改完回来，不该还是旧的）。
      // 换了机器的由各块自己的订阅重读，这里只管同一台再进来；本机别名块不跟机器走，进本机页就重读。
      if (isLocal) rereadAliases(LOCAL);
      const page = router.pageContentOf(id);
      if (page) this.movePerMachineTo(page, isLocal, id);
    });
  }

  /** 按机器那几块的第一发：一次打开里只放一次（单例）。 */
  private loadPerMachineOnce(): void {
    if (this.perMachineLoaded) return;
    this.perMachineLoaded = true;
    for (const b of this.perMachineBlocks) {
      try {
        b.load?.();
      } catch (e) {
        console.warn("[settings] per-machine 分节首次加载抛异常：", e);
      }
    }
  }

  /**
   * 机器页一个都没注册上来 ⇒ 真失败，亮兜底态。两个调用点：构造同步抛；`refresh()` reject（`machinePagesSettled()` 回调）。
   * 不用定时器：「等 N 毫秒没来算失败」会在慢机器上把正常加载判成失败。
   */
  private onMachinePageRegistered(): void {
    this.machinePageRegistered = true;
    this.perMachineFallbackHint.hidden = true;
    this.perMachineSlot.hidden = false;
  }

  private revealPerMachineFallback(why: string): void {
    if (this.machinePageRegistered) return;
    // 后端那几行本该挂在机器列表的行上；列表没建起来 ⇒ 退回列表页（同一个兜底思路）。
    const backendRows = this.backendSection?.element;
    if (backendRows && !backendRows.isConnected) this.perMachineFallbackHint.before(backendRows);
    // 兜底态下这几块就摆在落地的列表页上、用户看得见 ⇒ 这时才放它们的第一发。
    this.loadPerMachineOnce();
    this.perMachineSlot.hidden = false;
    this.perMachineFallbackHint.hidden = false;
    this.perMachineFallbackHint.removeAttribute("aria-busy");
    this.perMachineFallbackHint.dataset.fallback = "per-machine";
    this.perMachineFallbackHint.textContent = copyText("settingsPanel.fallback.body", { why });
  }

  /** `RemoteSection` 那趟 `refresh()` 收尾了（成或败）：一个页都没来 ⇒ 兜底。 */
  private onMachinePagesSettled(): void {
    this.machinePagesSettled = true;
    // 列表那几行此刻才都建好（页先注册、行后建）⇒ 已到的那几份再画一遍，行上落的才是成品。
    this.repaintMachines();
    this.host.pagesChanged();
    if (this.machinePageRegistered) return;
    this.revealPerMachineFallback(copyText("settingsPanel.machines.buildFailed"));
  }
}
