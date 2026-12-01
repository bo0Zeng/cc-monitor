/**
 * 设置窗：机器（＋ 各台）· 文件与数据 · 扩展 · 外观 · 通用（＋ 日志）。
 * 外观只调 `theme.ts`、数据目录只调 `paths.ts`；打开时只 `loadConfig()` 一次，几格各经自己那一家的 `*In(cfg)` 派生。
 * 两种承载（`windowMode`）：独立设置窗口（今天唯一的用法：关 ＝ 藏窗口，保存 / 行为开关 / 重置后
 * `emit(SETTINGS_APPLIED_EVENT)` 让主窗口重读）；主窗口内浮层（`windowMode:false`，行为改动经 `onBehaviorChange` 同窗直连）。
 */

import { openFileDialog } from "../ipc/commands";
import {
  applyTheme,
  applyThemeToken,
  saveTheme,
  themeIn,
  type ThemeConfig,
} from "../theme";
import { readClaudeDir, setClaudeDirOverride } from "../paths";
import { loadConfig } from "../config";
import { DiagnosticsSection } from "./diagnostics-section";
import { SettingsRouter } from "./router";
import { button } from "../kit/button";
import { icon, type IconName } from "../kit/icon";
// 「重启才生效」的改动给常驻条供货（`markRestartNeeded`）。
import { createRestartBar, markRestartNeeded } from "./restart-notice";
import { exitInterruptsOf, restartNowButton, type RestartDeps } from "./restart-now";
import { claudeDirProblem } from "./claude-dir-check";
import { createUnknownKeysBar, rerenderUnknownKeys } from "./unknown-keys-notice"; // 🔴 P12：未知键要出声
import { LOCAL, type Machine } from "../ipc/origin";
import { SETTINGS_TARGET } from "../generated/shell-names"; // 壳把目的地交给已开着的设置窗用的事件
import { toggleSwitch } from "../kit/switch";
import { select, type SelectHandle } from "../kit/select";

type SwitchHandle = ReturnType<typeof toggleSwitch>;
import {
  behaviorIn,
  setBehavior,
  type BehaviorConfig,
} from "../behavior";
import { buildConfigPage } from "./config-page";
import { dispatcher } from "../keybindings/registry";
import { KeybindingsEditor } from "../keybindings/editor";
// 跨 OS 窗口回调够不到 ⇒ 保存后广播 `settings-applied`，主窗口 listen 后重读（事件名在中立模块 events.ts）。
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { REVEAL_EVENT, SETTINGS_APPLIED_EVENT, SETTINGS_GO_EVENT } from "./events";
import { BEHAVIOR_TOGGLED_EVENT, type BehaviorToggled } from "../behavior-toggle";
import { confirmDialog } from "../kit/dialog";
import { copyText } from "../copy-table";
import { parseSettingsTarget, type SettingsTarget } from "../open-settings";
import { detailOf, failSaid, sayFailure, sayWithDetail, writtenSaid } from "../kit/detail";
import { ControlError, machineName } from "../control-said";
// 登记处的功能在设置窗里挂的几样（整页 · 机器页的块 · 「这台上的 cc-monitor」的行 · 目的地锚点）。
import { SETTINGS_HOOKS } from "../features/settings-hooks";
import { rowsAt, watchFeatures, type MachineRow, type PlacedBlock, type SettingsPages, type SettingsPagesHost } from "../ui-feature";
import { onMachineState } from "../machine-feed";
import { FeaturesPage } from "./features-page";
import { PORTS } from "../features/ports";
import { installPorts } from "../feature-ports";

/**
 * 字段控件类型：
 * - `color`/`number`/`text`：HTML `<input>`
 * - `font-base` / `font-mono`：kit 的下拉（`kit/select.ts`），选项来自 BASE_FONT_PRESETS / MONO_FONT_PRESETS
 *   + 自定义项（弹出文本输入）
 */
type FieldType = "color" | "number" | "text" | "font-base" | "font-mono";

interface FieldSpec {
  key: keyof ThemeConfig;
  label: string;
  type: FieldType;
  group: "font" | "color";
}

/**
 * 字体预设。value 是完整 CSS font-family 字符串；label 是给用户看的名字。
 * 第一个永远是"默认"（value 留空 → 删除覆盖，回到 styles.css :root）。
 */
// 下面这几张表与说明都做成函数、用到时才取文：模块顶层留一句取文调用，Rollup 就会把整个设置面板挪进主窗也加载的共享 chunk。
const BASE_FONT_PRESETS = (): ReadonlyArray<{ label: string; value: string }> => [
  { label: copyText("settingsPanel.font.default"), value: "" },
  { label: "Inter", value: "Inter, 'Segoe UI', system-ui, sans-serif" },
  {
    label: "Microsoft YaHei UI",
    value: "'Microsoft YaHei UI', 'PingFang SC', system-ui, sans-serif",
  },
  { label: "Segoe UI", value: "'Segoe UI', system-ui, sans-serif" },
  { label: copyText("settingsPanel.font.system"), value: "system-ui, sans-serif" },
];

const MONO_FONT_PRESETS = (): ReadonlyArray<{ label: string; value: string }> => [
  { label: copyText("settingsPanel.font.default"), value: "" },
  { label: "JetBrains Mono", value: "'JetBrains Mono', Consolas, monospace" },
  { label: "Cascadia Code", value: "'Cascadia Code', Consolas, monospace" },
  { label: "Fira Code", value: "'Fira Code', Consolas, monospace" },
  { label: "Source Code Pro", value: "'Source Code Pro', Consolas, monospace" },
  { label: "Consolas", value: "Consolas, monospace" },
  { label: copyText("settingsPanel.font.systemMono"), value: "monospace" },
];

/** 字体下拉里悬停一项浮出的小卡：用那一款字体写它的名字。 */
function fontSample(name: string, family: string): HTMLElement {
  const s = document.createElement("span");
  s.textContent = name;
  s.style.fontFamily = family;
  return s;
}

/** 基础字号的可读区间（px）：越界不存（0、1 能把字全弄没，连设置窗一起）。 */
const FONT_SIZE_MIN = 10;
const FONT_SIZE_MAX = 24;

const FIELDS = (): ReadonlyArray<FieldSpec> => [
  { key: "font-base", label: copyText("settingsPanel.field.fontBase"), type: "font-base", group: "font" },
  { key: "font-mono", label: copyText("settingsPanel.field.fontMono"), type: "font-mono", group: "font" },
  {
    key: "font-size-base",
    label: copyText("settingsPanel.field.fontSize"),
    type: "number",
    group: "font",
  },
  { key: "bg", label: copyText("settingsPanel.field.bg"), type: "color", group: "color" },
  { key: "bg-2", label: copyText("settingsPanel.field.bg2"), type: "color", group: "color" },
  { key: "card", label: copyText("settingsPanel.field.card"), type: "color", group: "color" },
  { key: "text", label: copyText("settingsPanel.field.text"), type: "color", group: "color" },
  { key: "text-2", label: copyText("settingsPanel.field.text2"), type: "color", group: "color" },
  // 「用户色」「Claude 色」不设取色器：没有 CSS 读那两个变量，拖了界面不会变。
  { key: "success", label: copyText("settingsPanel.field.success"), type: "color", group: "color" },
  { key: "warn", label: copyText("settingsPanel.field.warn"), type: "color", group: "color" },
  { key: "error", label: copyText("settingsPanel.field.error"), type: "color", group: "color" },
];

/** 行为类开关改了通知外部（TabManager 同步）。 */
export interface SettingsPanelOptions {
  onBehaviorChange?: (cfg: BehaviorConfig) => void;
  /** 窗口模式：面板是独立设置窗口的全部内容（不压弹层栈；关 ＝ 关窗口；保存后 `emit(SETTINGS_APPLIED_EVENT)`）。 */
  windowMode?: boolean;
}

// 各模块 ? 图标的悬停说明

/** 面板自己那几页的图标（功能的整页由功能自己登）。 */
const NAV_ICON: Record<"plugins" | "appearance" | "general", IconName> = {
  plugins: "list",
  appearance: "text",
  general: "sliders",
};

/** 面板自己那几页的 id（目的地的 `page` 用同一套；功能的整页由它自己认）。 */
const PAGE = {
  plugins: "plugins",
  appearance: "appearance",
  general: "general",
  logs: "logs",
} as const;

/** 落地页：机器列表（machines 登的那一页，按 id 挑）。 */
const SETTINGS_LANDING_ROUTE = "machines";

/** 目的地的高亮停留多久。 */
export const SETTINGS_HIGHLIGHT_MS = 1500;

export class SettingsPanel {
  private el: HTMLElement;
  /** 页面路由器。 */
  private router!: SettingsRouter;
  /** 登记处的功能自己的整页（机器 · 文件与数据 …），照 `SETTINGS_HOOKS` 的先后。 */
  private featurePages: SettingsPages[] = [];
  /**
   * 页 → 它首次可见时才发的 I/O。块照常在 `buildBody` 里构造（构造时机不变、仍被 `safeBlock` 包着），
   * 只把那一发往返推到用户真看见那一页时；落地页之外的页打开设置时零 I/O。
   * 钩子在所有 `addRoute` 之后才挂：第一页注册的那一瞬它是 active 的，挂早了会被当成可见过而当场放行。
   */
  private readonly pageLoaders = new Map<string, Array<() => void>>();
  /** 各台开着哪几个插件那一份订上了没有（[`watchPlugins`]）。 */
  private pluginsWatched = false;
  /** 本次打开以来，哪几页已经放过 I/O 了。`open()` 会清空它（重开要看新读数）。 */
  private readonly pagesLoaded = new Set<string>();
  /** 还没落地的目的地（那一页还没注册上来时留着，注册了再落）。 */
  private pendingTarget: SettingsTarget | null = null;
  /** 当前编辑中的 theme（实时预览用）。 */
  private current: ThemeConfig = {};
  /** 盘上那一份（打开时读的，之后每次落盘跟着更新）—— 判「还有没落的那一格」用。 */
  private original: ThemeConfig = {};
  /** 外观那几格：取色 · 字号是输入框，两款字体是下拉。 */
  private inputs = new Map<keyof ThemeConfig, HTMLInputElement>();
  private fonts = new Map<keyof ThemeConfig, SelectHandle>();
  /** 各格下面那一行错误（用到时才建）。 */
  private fieldErrors = new Map<HTMLElement, HTMLElement>();
  private isOpen = false;

  /** Claude 数据目录输入框（改了要重启才生效）。 */
  private claudeDirInput!: HTMLInputElement;
  /** 机器页顶上「开始用」那一块。 */
  /** Claude 目录那一行下：「重启 cc-monitor 后生效 ［现在重启］」（存了一个新的目录之后出现）。 */
  private claudeDirRestart!: HTMLElement;
  /** 打开时 claudeDir 的快照（变了才提示重启）。 */
  private claudeDirOriginal: string = "";

  /** 顶部状态提示行（保存成功 / 需重启 等）。 */
  private banner!: HTMLElement;
  /** 「日志」块（「应用」页首次可见时叫醒它）。 */
  private logsSection?: DiagnosticsSection;
  /** 三处［现在重启］问「退出会断哪几个会话」的那一口：各功能登的 `exitInterrupts` 照 `SETTINGS_HOOKS` 的先后拼。 */
  private readonly restart: RestartDeps = { ask: exitInterruptsOf(SETTINGS_HOOKS) };

  // 通用页「行为」那几个开关与「恢复」那一组（拨了马上存；存失败拇指退回 ＋ 行下一句）
  private autoFollowSw!: SwitchHandle;
  private bringFrontSw!: SwitchHandle;
  /** 打开时读回的那一份行为（开关拨动按它改一格再存）。 */
  private behaviorNow: BehaviorConfig | null = null;
  /** 这一次打开读成了 config.json 没有：没读成 ⇒ 外观 · 行为两格禁用、一个字节不写。 */
  private configRead = false;
  /** 外观「恢复默认」那颗（读回之前与读不成时禁用）。 */
  private themeResetBtn?: HTMLButtonElement;
  /** 功能登的几行（「终端」…）的位置：通用页「行为」那一组末尾（这台用不上的不画）。 */
  private readonly behaviorRowsSlot = document.createElement("div");
  private onBehaviorChange?: (cfg: BehaviorConfig) => void;
  /** 见 `SettingsPanelOptions.windowMode`。 */
  private readonly windowMode: boolean;

  /** 窗口模式下关 ＝ 藏（不销毁）：本面板藏起来之后窗口再拿到焦点 ＝ 被重新 show 出来 ⇒ 重跑一遍 `open()`。 */
  private hiddenByUs = false;

  // 快捷键编辑器（首次打开时才建）
  private kbEditor?: KeybindingsEditor;
  private kbOverrideChip?: HTMLElement;

  constructor(opts: SettingsPanelOptions = {}) {
    // 功能之间的口（sessions ↔ accounts）：建面板之前装上（机器页起会话 · 账号页读启动档 · 账号页与扩展页开登录抽屉都要）。
    // 不写在模块顶上：那样本模块有了副作用，主窗经 `settings/index` 引事件名时整块面板摇不掉。
    installPorts(PORTS);
    this.onBehaviorChange = opts.onBehaviorChange;
    this.windowMode = opts.windowMode ?? false;
    this.el = this.build();
    // 窗里一节要跳到别处（如账号页表下「共用 MCP」⇒ 同一台的「别名与配置文件」）：冒泡上来的目的地照样落。
    this.el.addEventListener(SETTINGS_GO_EVENT, (ev) => this.goTo(parseSettingsTarget((ev as CustomEvent<unknown>).detail)));
    document.body.appendChild(this.el);
    if (this.windowMode) this.installWindowLifecycle();
    // 新建的窗：壳把目的地放在初始化脚本里。
    this.goTo(parseSettingsTarget((window as { __CCM_SETTINGS_TARGET__?: unknown }).__CCM_SETTINGS_TARGET__));
    // Esc 由 KeybindingDispatcher 统一调度：open 时压栈、close 时弹出，多弹层按 LIFO 关。
  }

  /** 弹层栈底：设置窗是窗口不是浮层，Esc 不关它（只关压在它上面的那一层）；关窗用 × 或 Ctrl+W。 */
  handleEsc(): void {}

  /**
   * 打开。好几个字段由 `safeBlock` 内部赋值，某块构造失败时它们仍是 undefined ⇒ 这里包一层：
   * 任何一步失败都照常打开并在 banner 里说明，不让 `open()` reject（隔离要覆盖整个生命周期，不只构造）。
   */
  async open(): Promise<void> {
    try {
      await this.openInner();
    } catch (e) {
      // 面板必须能打开：它是用户唯一的逃生口
      sayFailure(this.banner, copyText("settingsPanel.open.partialFailed"), e);
      this.banner.classList.add("settings-banner-show");
      this.el.classList.add("open");
      this.isOpen = true;
      dispatcher.pushOverlay(this);
    }
  }

  private async openInner(): Promise<void> {
    // 先开窗，再读一次配置派生外观 · 行为两格。
    this.banner.textContent = "";
    this.banner.classList.remove("settings-banner-show");
    // 重开设置 ＝ 每一页的「首次可见」重新算，但仍只拉用户此刻看得见的那一页。
    this.pagesLoaded.clear();
    // 功能的整页各自重拉运行期的读数（机器表 · 后端状态 …）。
    for (const p of this.featurePages) p.open();
    // 同步快捷键覆盖数（编辑器关闭时也可能改了）
    this.refreshKbChip();
    // 同一次运行里再打开：停在上次离开的那一页；带目的地的直达那里。
    this.applyPendingTarget();
    // `navigate()` 在「已经在这一页」时提前返回、不通知订阅者 ⇒ 第二次打开时落地页的首次可见必须在这里补一刀。
    this.flushPage(this.router.activeId);
    // 读回之前两格的控件是 pending（禁用）：勾选框此刻显示的是上一次的值，点上去就点在旧值上。
    this.setConfigCellsPending(true);
    this.el.classList.add("open");
    this.isOpen = true;
    // 面板始终是弹层栈底（窗口模式也是）：设置窗里的快捷键编辑器等压在上面时 Esc 逐层关，最后才关面板 → 关窗。
    dispatcher.pushOverlay(this);
    this.configRead = false;
    let cfg: Record<string, unknown>;
    try {
      cfg = await loadConfig();
    } catch (e) {
      // 读不回来 ⇒ 不知道盘上是什么：两格不按缺省画、保持禁用（改了就会拿缺省盖掉盘上那份），横幅照实说；关窗再开重读。
      this.behaviorNow = null;
      sayFailure(this.banner, copyText("settingsPanel.config.readFailed"), e);
      this.banner.classList.add("settings-banner-show");
      return;
    }
    this.fillConfigCells(cfg);
    this.configRead = true;
    this.setConfigCellsPending(false);
    // 「config.json 里有认不出的项」那条跟着这一份重算（窗口是藏起来再开，那条不会自己重建）。
    rerenderUnknownKeys(cfg);
  }

  /** 外观 · 行为两格读回之前（与读不成时）的 pending 态：这几格的控件一律禁用（数据目录那一格另读本机偏好，[`loadClaudeDir`]）。 */
  private setConfigCellsPending(pending: boolean): void {
    for (const c of this.inputs.values()) c.disabled = pending;
    for (const s of this.fonts.values()) s.setDisabled(pending);
    if (this.themeResetBtn) this.themeResetBtn.disabled = pending;
    for (const sw of this.behaviorSwitches()) sw.input.setAttribute("aria-disabled", String(pending));
    if (!pending) this.updateBringFrontEnabled();
  }

  /** 从**一份**读成了的配置派生外观 · 行为两格（派生规则各住 `theme.ts` / `behavior.ts`，这里不另写）。 */
  private fillConfigCells(cfg: Record<string, unknown>): void {
    this.original = themeIn(cfg);
    applyTheme(this.original);
    this.current = { ...this.original };
    // 每次打开拉最新的行为设置
    const behavior = behaviorIn(cfg);
    this.behaviorNow = behavior;
    this.autoFollowSw.set(behavior.autoFollowUserActive);
    this.bringFrontSw.set(behavior.bringMonitorToFrontOnUserActive);
    this.syncInputs();
  }

  /** 自动跟随关 ⇒ 「同时提到前台」灰显（依赖前者）。 */
  private updateBringFrontEnabled(): void {
    const on = this.behaviorNow?.autoFollowUserActive ?? true;
    this.bringFrontSw.input.setAttribute("aria-disabled", String(!on));
  }

  /** 行为那几个开关（读配置时整组禁用）。 */
  private behaviorSwitches(): SwitchHandle[] {
    return [this.autoFollowSw, this.bringFrontSw];
  }

  /** 拨一个开关：只存这一格（不把读回的另几格一起写回去）；没读回 / 存失败 ⇒ `false`（拇指退回）。 */
  private async flipBehavior(patch: Partial<BehaviorConfig>, errorAt: HTMLElement): Promise<boolean> {
    const b = this.behaviorNow;
    if (!b) return false;
    return this.saveBehavior(patch, { ...b, ...patch }, errorAt);
  }

  /**
   * 存一格行为（开关都走这里）：盘上只交 `patch` 那几个键。存成了才换内存里那份、通知主窗口；
   * 存失败 ⇒ 回 `false`、行下那一句说为什么，盘上与界面都还是原来那份。
   */
  private async saveBehavior(patch: Partial<BehaviorConfig>, next: BehaviorConfig, errorAt: HTMLElement): Promise<boolean> {
    errorAt.hidden = true;
    try {
      await setBehavior(patch);
    } catch (e) {
      console.warn("save behavior failed:", e);
      sayWithDetail(errorAt, copyText("settings.behavior.saveFailedLine", { why: String(e) }), detailOf(e));
      errorAt.hidden = false;
      return false;
    }
    this.behaviorNow = next;
    this.updateBringFrontEnabled();
    this.onBehaviorChange?.(next); // 同窗（主窗口浮层）直接同步 TabManager
    this.broadcastApplied(); // 窗口模式：广播让主窗口 applyBehavior
    return true;
  }

  /**
   * 窗口模式下接管两件事：系统标题栏的 X（`onCloseRequested` 一律 `preventDefault`，交给 [`requestClose`]）
   * 与藏起来之后又被 show 出来（focus ⇒ 重跑 `open()`）。挂了监听 Tauri 就不替我们关窗，放行的只剩 `hide()`；
   * 本面板从不 destroy / close（主窗销毁时后端把本窗一起 destroy，否则藏着的窗口会吊住进程）。
   * 挂监听失败不许把面板炸穿：那时系统 X 退回默认行为（销毁），只是少了拦截。
   */
  private installWindowLifecycle(): void {
    window.addEventListener("keydown", (ev) => {
      if ((ev.ctrlKey || ev.metaKey) && !ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === "w") {
        ev.preventDefault();
        this.requestClose();
      }
    });
    void Promise.resolve()
      .then(() => listen<unknown>(SETTINGS_TARGET, (e) => this.goTo(parseSettingsTarget(e.payload))))
      .catch((e: unknown) => console.warn("[settings] 挂目的地监听失败：", e));
    try {
      const w = getCurrentWindow();
      void w
        .onCloseRequested((e) => {
          e.preventDefault();
          this.requestClose();
        })
        .catch((e: unknown) => console.warn("[settings] 挂关窗拦截失败：", e));
      void w
        .onFocusChanged(({ payload: focused }) => {
          if (!focused || !this.hiddenByUs) return;
          this.hiddenByUs = false;
          void this.open();
        })
        .catch((e: unknown) => console.warn("[settings] 挂重新打开监听失败：", e));
      // 主窗口用快捷键翻了「自动跟随 / 自动切到前台」⇒ 这一页的两个开关跟着变（不然下一次在这页改别的会把旧值写回去）。
      void listen<BehaviorToggled>(BEHAVIOR_TOGGLED_EVENT, (e) => this.showBehaviorToggled(e.payload)).catch((e: unknown) =>
        console.warn("[settings] 挂行为开关同步失败：", e),
      );
    } catch (e) {
      console.warn("[settings] 窗口生命周期接管失败：", e);
    }
  }

  /** 主窗口翻过的那两格照它说的值摆上。 */
  private showBehaviorToggled(b: BehaviorToggled): void {
    if (this.behaviorNow) {
      this.behaviorNow = { ...this.behaviorNow, autoFollowUserActive: b.autoFollowUserActive, bringMonitorToFrontOnUserActive: b.bringMonitorToFrontOnUserActive };
    }
    this.autoFollowSw.set(b.autoFollowUserActive);
    this.bringFrontSw.set(b.bringMonitorToFrontOnUserActive);
    if (this.autoFollowSw.input.getAttribute("aria-disabled") !== "true") this.updateBringFrontEnabled(); // 还在读配置（整组禁用）时不提前放开
  }

  /** 带目的地打开：直达那一页（那一栏），高亮那一节 1.5 秒。认不出的格忽略。 */
  goTo(target: SettingsTarget | null): void {
    if (!target) return;
    this.pendingTarget = target;
    this.applyPendingTarget();
  }

  private applyPendingTarget(): void {
    const t = this.pendingTarget;
    if (!t) return;
    // 归哪个功能的整页先问那个功能（那台的页 · 添加机器框 …；还没注册上来 ⇒ 留着，注册了再落）；都不认 ⇒ 面板自己那几页。
    let pageId: string | null = null;
    for (const p of this.featurePages) {
      const at = p.pageOf(t);
      if (at === "wait") return;
      if (at !== null) {
        pageId = at;
        break;
      }
    }
    if (pageId === null && t.page &&(Object.values(PAGE) as string[]).includes(t.page)) pageId = t.page;
    this.pendingTarget = null;
    if (!pageId) return;
    this.router.navigate(pageId);
    // 那个功能接走了（开添加框 · 交给那一页落 …）⇒ 到此为止；没接走 ⇒ 它可能给一处高亮兜底（机器页的栏按钮）。
    let fallback: HTMLElement | null = null;
    for (const p of this.featurePages) {
      const landed = p.land(t, pageId);
      if (landed === true) return;
      if (landed) {
        fallback = landed;
        break;
      }
    }
    // 功能自己认得的锚点（轮换栏「看哪份 · 开哪个号」· 账号栏一个号那一行 …）：交给那个功能（还没画出来 ⇒ 画完再落）。
    if (SETTINGS_HOOKS.some((h) => h.focus?.(t.anchor) === true)) return;
    const page = this.router.pageOf(pageId);
    if (!page) return;
    const spot =
      (t.anchor ? [...page.querySelectorAll<HTMLElement>("[data-anchor]")].find((e) => e.dataset.anchor === t.anchor) : null) ??
      fallback ??
      page.querySelector<HTMLElement>(":scope > .settings-page-head");
    if (!spot) return;
    spot.dispatchEvent(new Event(REVEAL_EVENT));
    spot.scrollIntoView?.({ block: "nearest" });
    spot.classList.add("settings-highlight");
    // 调度：一次性 —— 带目的地打开：1.5 秒后撤掉那一节的高亮
    window.setTimeout(() => spot.classList.remove("settings-highlight"), SETTINGS_HIGHLIGHT_MS);
  }

  /** 还有没落盘的那一格没有：输入框里改了、焦点还没离开（`change` 还没触发）就关窗 —— 由 `requestClose` 顺手落掉。 */
  isDirty(): boolean {
    const norm = (t: ThemeConfig): string =>
      JSON.stringify(
        Object.entries(t)
          .filter(([, v]) => v !== undefined && v !== null && v !== "")
          .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
      );
    return (
      norm(this.current) !== norm(this.original) ||
      this.claudeDirInput.value.trim() !== this.claudeDirOriginal
    );
  }

  /** 系统 X、页头 ×、Esc 都走这里：关之前把还没落的那一格落掉，落不下就不关。 */
  requestClose(): void {
    if (!this.isDirty()) {
      this.close();
      return;
    }
    void this.flushPending()
      .then(() => {
        if (this.isOpen) this.close();
      })
      .catch((e: unknown) => {
        // 落不下就不关：窗口留着、说出原因，用户的改动还在输入框里。
        sayFailure(this.banner, copyText("remote.save.failed"), e);
        this.banner.classList.add("settings-banner-show");
      });
  }

  /** 把还没触发 `change` 的那一格落掉（外观 ＋ Claude 数据目录，各自只在真的改了时写）。 */
  private async flushPending(): Promise<void> {
    await this.persistTheme();
    await this.persistClaudeDir();
  }

  close(): void {
    // 关之前 blur 掉面板里仍聚焦的输入框：面板只是藏起来、焦点不会自己释放，单键快捷键守卫会以为还在打字、把单键全吞掉。
    const active = document.activeElement;
    if (active instanceof HTMLElement && this.el.contains(active))
      active.blur();
    // 窗口模式：关 ＝ 藏窗口，面板状态照样收好；下一次 show 出来由 focus 那一路重跑 `open()`。
    if (this.windowMode) {
      this.el.classList.remove("open");
      this.isOpen = false;
      dispatcher.popOverlay(this);
      this.hiddenByUs = true;
      void getCurrentWindow()
        .hide()
        .catch((e: unknown) => {
          // 藏不掉就别假装藏了：窗口还在屏幕上，面板得回到能用的样子并说出原因。
          this.hiddenByUs = false;
          void this.open().then(() => {
            sayFailure(this.banner, copyText("settingsPanel.close.failed"), e);
            this.banner.classList.add("settings-banner-show");
          });
        });
      return;
    }
    this.el.classList.remove("open");
    this.isOpen = false;
    dispatcher.popOverlay(this);
  }

  /** 窗口模式下广播「设置已应用」，主窗口重读并应用；浮层模式同窗直接生效，不广播。 */
  private broadcastApplied(): void {
    if (this.windowMode) void emit(SETTINGS_APPLIED_EVENT);
  }

  /**
   * 外观改了就落：`input` 只做实时预览（拖取色器 ~60Hz，不逐帧写盘），
   * `change`（松手 / 失焦 / 选中）才调这里。没变就不写。
   */
  private async persistTheme(): Promise<void> {
    if (JSON.stringify(this.current) === JSON.stringify(this.original)) return;
    await saveTheme(this.current);
    this.original = { ...this.current };
    this.broadcastApplied(); // 主窗口重读主题并应用
  }

  /** Claude 数据目录改了就落（`change` / 浏览… / 重置）。要重启才生效 ⇒ 给常驻条供货 ＋ 当场一条 banner。 */
  private async persistClaudeDir(): Promise<void> {
    const nextDir = this.claudeDirInput.value.trim();
    if (nextDir === this.claudeDirOriginal) return;
    // 不在的目录不存：照收的话重启后会被悄悄忽略。那一句（「{path} 不存在」这一族）抛出去，调用方接在「Claude 数据目录未保存 · 」后面。
    const problem = nextDir === "" ? null : await claudeDirProblem(nextDir);
    if (problem !== null) throw new ControlError(problem, "");
    await setClaudeDirOverride(nextDir === "" ? null : nextDir);
    this.claudeDirOriginal = nextDir;
    // 当场的 banner 关窗即没，而「还没生效」一直为真到重启为止 ⇒ 两样都要。
    markRestartNeeded(copyText("settingsPanel.save.claudeDir"));
    this.claudeDirRestart.hidden = false;
    this.banner.textContent =
      copyText("settingsPanel.claudeDir.updated");
    this.banner.classList.add("settings-banner-show");
  }

  /** 「Claude 数据目录」那一格读本机后端的偏好（数据页第一次可见时问）：读回之前那一格禁用；读不到 ⇒ 说出来、那一格仍禁用。 */
  private async loadClaudeDir(): Promise<void> {
    this.claudeDirInput.disabled = true;
    try {
      this.claudeDirOriginal = (await readClaudeDir()) ?? "";
      this.claudeDirInput.value = this.claudeDirOriginal;
      this.claudeDirInput.disabled = false;
    } catch (e) {
      sayFailure(this.banner, copyText("settingsPanel.claudeDir.readFailed"), e);
      this.banner.classList.add("settings-banner-show");
    }
  }

  /** 落盘失败时说出来（全即时的每一格都走它，不许静默吞）。 */
  private reportSaveFailure(what: string, e: unknown): void {
    // 「哪一项」只有界面知道 ⇒ 打头；出错那端写好的那一句跟在后面一格。JS 自己抛的 ⇒「{what}保存失败」，原文进控制台。
    const said = writtenSaid(e);
    const line = said === null ? failSaid(copyText("settingsPanel.save.failed", { what }), e) : copyText("settingsPanel.save.notSaved", { what, said });
    sayWithDetail(this.banner, line, detailOf(e));
    this.banner.classList.add("settings-banner-show");
  }

  private async resetAll(): Promise<void> {
    if (!this.configRead) return; // 读不成时那颗是禁用的；这里再挡一下，不拿缺省盖盘上那份
    if (
      !(await confirmDialog({
        title: copyText("settingsPanel.appearance.reset"),
        action: copyText("rot.cell.reset"),
        body: copyText("settingsPanel.appearance.resetConfirm"),
      }))
    ) {
      return;
    }
    this.current = {};
    applyTheme({});
    await saveTheme({});
    this.original = {};
    this.syncInputs();
    this.broadcastApplied(); // 窗口模式：主窗口也回默认主题（否则停在旧自定义配色）
  }

  private async pickClaudeDir(): Promise<void> {
    try {
      const selected = await openFileDialog({
        directory: true,
        multiple: false,
        title: copyText("settingsPanel.claudeDir.pickTitle"),
      });
      if (typeof selected === "string" && selected) {
        this.claudeDirInput.value = selected;
        // 选完就落（全即时）。
        await this.persistClaudeDir().catch((e: unknown) =>
          this.reportSaveFailure(copyText("settingsPanel.save.claudeDir"), e),
        );
      }
    } catch (e) {
      console.warn("dialog open failed:", e);
      // 点了「选择…」却什么都没发生 ⇒ 说出来（落在同一块 banner 上）。
      sayFailure(this.banner, copyText("settingsPanel.claudeDir.pickFailed"), e);
      this.banner.classList.add("settings-banner-show");
    }
  }

  private resetClaudeDir(): void {
    this.claudeDirInput.value = "";
    // 重置也是改了就落。
    void this.persistClaudeDir().catch((e: unknown) =>
      this.reportSaveFailure(copyText("settingsPanel.save.claudeDir"), e),
    );
  }

  // === DOM 构建 ===

  private build(): HTMLElement {
    const root = document.createElement("div");
    root.className = "settings-panel";
    root.appendChild(this.buildBody());
    // 两条常驻条与保存提示住内容区顶（导航不受影响），排在窄窗下拉之后。
    const content = this.router.contentElement;
    const anchor = content.querySelector(":scope > .settings-nav-select");
    const top = [createUnknownKeysBar(), createRestartBar(this.restart), this.banner];
    if (anchor) anchor.after(...top);
    else content.prepend(...top);
    return root;
  }

  /** 交给有整页的功能的那几样（见 `SettingsPagesHost`）。 */
  private pagesHost(): SettingsPagesHost {
    return {
      router: this.router,
      safeBlock: (title, build, opts) => this.safeBlock(title, build, opts),
      onFirstVisit: (pageId, load) => this.loadOnFirstVisit(pageId, load),
      resetFirstVisit: (pageId, load) => void this.pageLoaders.set(pageId, [load]),
      visited: (pageId) => this.pagesLoaded.has(pageId),
      forget: (pageId) => {
        this.pageLoaders.delete(pageId);
        this.pagesLoaded.delete(pageId);
      },
      goTo: (t) => this.goTo(t),
      pagesChanged: () => this.applyPendingTarget(),
      machineBlocks: () => this.machineBlocks(),
      machineRows: (origin) => this.machineRows(origin),
      claudeDir: {
        build: () => this.buildDataGroup(),
        load: () => {
          if (this.claudeDirInput) void this.loadClaudeDir();
        },
      },
    };
  }

  /** 机器页里跟着当前机器搬的那几块：功能登的（账号 · 「轮换」栏 …）· 本机那一格「别名」。 */
  private machineBlocks(): PlacedBlock[] {
    return [
      // 功能登的那几块（账号 · 「轮换」栏 …）：照登记处的先后。
      ...SETTINGS_HOOKS.flatMap((h) => h.machineBlocks ?? []).map((b) => ({
        appliesTo: b.appliesTo,
        tab: b.tab,
        ...this.loadableBlock(b.title(), b.make),
      })),
      // 本机那一格「别名」（本机后端说 PowerShell 时是那一侧的别名块）；远端那一格在 `MachineCard` 的「组件」栏里。
      // 构造零 I/O：它是个 `<details>`，第一次展开才读盘。
      {
        appliesTo: "local",
        tab: "term",
        el: this.safeBlock(
          copyText("newSession.label.alias"),
          // 说哪种 shell 由本机后端在读回里答（壳不猜）。
          () =>
            buildConfigPage({
              origin: () => LOCAL,
              machine: () => machineName(LOCAL),
            }),
        ),
      },
    ];
  }

  /**
   * 那台「这台上的 cc-monitor」里跟在起会话那两格之后的几行：功能登的，按功能名放回原格 ——
   * plan 的 pb 路径在前，sessions 的状态行 · 上下文上限在后，translate 的「译成」最后（先后照搬之前；登了行的功能都要在这里点到，`ui-features.vitest.ts` 盯着）。
   */
  private machineRows(origin: Machine): { rows: HTMLElement[]; load(): void } {
    // 每行记着是哪个功能登的：那台没开那个插件 ⇒ 那几行藏起来、不发它们的第一发（`onAt`；说不清 ⇒ 照摆）。
    const rowsOf = (name: string): (ReturnType<MachineRow> & { name: string })[] =>
      (SETTINGS_HOOKS.find((h) => h.name === name)?.machineRows ?? []).map((make) => ({ ...make(origin), name }));
    const placed = rowsAt(origin, [...rowsOf("plan"), ...rowsOf("sessions"), ...rowsOf("translate")]);
    return {
      rows: placed.rows,
      load: () => {
        this.watchPlugins();
        placed.load();
      },
    };
  }

  /** 各台开着哪几个插件：头一回用到时起订（先问一次，那台连上 · 断开 · 机器表改了再问）。起了 ⇒ `true`；早已起过 ⇒ `false`。 */
  private watchPlugins(): boolean {
    if (this.pluginsWatched) return false;
    this.pluginsWatched = true;
    watchFeatures((each) => onMachineState((origin) => each(origin)));
    return true;
  }

  private buildBody(): HTMLElement {
    const body = document.createElement("div");
    body.className = "settings-body";

    this.banner = document.createElement("div");
    this.banner.className = "settings-banner";

    const router = new SettingsRouter({ landingId: SETTINGS_LANDING_ROUTE });
    this.router = router;

    // 页按导航顺序注册：机器（＋ 各台）· 文件与数据 · 扩展 · 外观 · 通用（＋ 日志）。
    //   各页内容先建好，注册集中在机器页之后（机器子页异步注册，插在「机器」后面）。
    const appearancePage = document.createElement("div");
    appearancePage.appendChild(this.buildGroup(copyText("settingsPanel.group.fonts"), FIELDS().filter((f) => f.group === "font")));
    appearancePage.appendChild(this.buildGroup(copyText("settingsPanel.group.colors"), FIELDS().filter((f) => f.group === "color")));
    const kbBlock = this.safeBlock(copyText("keys.title.main"), () => this.buildKeybindingsGroup());
    // 主窗口快捷键一览的「改快捷键…」开 `{page: "appearance", anchor: "keybindings"}`：落到这一节。
    kbBlock.dataset.anchor = "keybindings";
    appearancePage.appendChild(kbBlock);
    // 功能登的几块（栏顶按钮 …），照登记处的先后；存好了告诉主窗口重读。
    for (const b of SETTINGS_HOOKS.flatMap((h) => h.appearanceBlocks ?? [])) {
      appearancePage.appendChild(this.safeBlock(b.title(), () => b.build(() => this.broadcastApplied()), { untitled: true }));
    }
    const resetRow = document.createElement("div");
    resetRow.className = "settings-row settings-row-end";
    this.themeResetBtn = button({ label: copyText("settingsPanel.appearance.reset"), onClick: () => void this.resetAll() });
    resetRow.appendChild(this.themeResetBtn);
    appearancePage.appendChild(resetRow);

    const generalPage = document.createElement("div");
    generalPage.appendChild(this.safeBlock(copyText("settingsPanel.group.behavior"), () => this.buildBehaviorGroup()));

    const logsPage = document.createElement("div");
    logsPage.appendChild(
      this.safeBlock(
        copyText("settingsPanel.nav.logs"),
        () => {
          const sec = new DiagnosticsSection(this.restart);
          this.logsSection = sec;
          return sec.element;
        },
        { untitled: true },
      ),
    );

    // 功能自己的整页（machines：机器（＋ 各台）· 文件与数据；assets：扩展），照 `SETTINGS_HOOKS` 的先后，排在面板自己那几页之前。
    const pagesHost = this.pagesHost();
    for (const h of SETTINGS_HOOKS) if (h.pages) this.featurePages.push(h.pages(pagesHost));

    // 「插件」页（公共件）：各台各可选插件的开关；［现在重启］经登 `restartBackend` 的那个功能。
    const restartBackend = SETTINGS_HOOKS.find((h) => h.restartBackend)?.restartBackend;
    const pluginsPage = document.createElement("div");
    let plugins: FeaturesPage | undefined;
    pluginsPage.appendChild(
      this.safeBlock(
        copyText("featuresPage.nav.title"),
        () => {
          plugins = new FeaturesPage({ restartBackend });
          return plugins.element;
        },
        { untitled: true },
      ),
    );
    router.addRoute({
      id: PAGE.plugins,
      title: copyText("featuresPage.nav.title"),
      element: pluginsPage,
      icon: NAV_ICON.plugins,
      gapBefore: true,
      sub: copyText("featuresPage.page.sub"),
    });
    // 头一回 ⇒ 起订（它先问一次）；之后每次打开设置再看这一页 ⇒ 重问一次。
    this.loadOnFirstVisit(PAGE.plugins, () => {
      if (!this.watchPlugins()) plugins?.load();
    });
    router.addRoute({ id: PAGE.appearance, title: copyText("settingsPanel.nav.appearance"), element: appearancePage, icon: NAV_ICON.appearance });
    router.addRoute({ id: PAGE.general, title: copyText("settingsPanel.nav.general"), element: generalPage, icon: NAV_ICON.general });
    router.addRoute({
      id: PAGE.logs,
      title: copyText("settingsPanel.nav.logs"),
      element: logsPage,
      parentId: PAGE.general,
      sub: copyText("diagnostics.page.sub"),
      headActions: this.logsSection ? [this.logsSection.headButton()] : [],
    });
    this.loadOnFirstVisit(PAGE.logs, () => this.logsSection?.loadNow());
    this.loadOnFirstVisit(PAGE.general, () => {
      // 功能登的几行（「终端」…）：问回来才画；这台用不上的（`null`）不占位。
      void Promise.all(SETTINGS_HOOKS.flatMap((h) => h.behaviorRows ?? []).map((make) => make()))
        .then((rows) => this.behaviorRowsSlot.replaceChildren(...rows.filter((r): r is HTMLElement => r !== null)))
        .catch((e: unknown) => console.warn("[settings] behavior rows", e));
    });

    // 所有 `addRoute` 跑完之后才挂首次可见的钩子，只放行此刻真正 active 的那一页（见 `pageLoaders`）。
    router.onNavigate((id) => this.flushPage(id));
    this.flushPage(router.activeId);

    body.appendChild(router.element);
    return body;
  }

  /** 登记「这一页首次可见时要做的事」。不删条目（放过没有另记在 `pagesLoaded`）：`open()` 要能整体清零，重开时真的重拉。 */
  private loadOnFirstVisit(pageId: string, load: () => void): void {
    const list = this.pageLoaders.get(pageId);
    if (list) list.push(load);
    else this.pageLoaders.set(pageId, [load]);
  }

  /** 构造一块按机器的分节（照常在 `safeBlock` 里），把它的 `loadNow` 留给「机器子页第一次可见」。构造失败 ⇒ 没有 `load`。 */
  private loadableBlock(
    title: string,
    make: () => { element: HTMLElement; loadNow(): void },
  ): { el: HTMLElement; load?: () => void } {
    let sec: { loadNow(): void } | undefined;
    const el = this.safeBlock(title, () => {
      const s = make();
      sec = s;
      return s.element;
    });
    return { el, load: sec ? () => sec!.loadNow() : undefined };
  }

  /** 某一页可见了 ⇒ 放出它那几块的第一发 I/O。重复调用不做事。 */
  private flushPage(id: string | null): void {
    if (id === null || this.pagesLoaded.has(id)) return;
    this.pagesLoaded.add(id);
    for (const load of this.pageLoaders.get(id) ?? []) {
      try {
        load();
      } catch (e) {
        // 一块的加载抛异常不能连累同一页上的其它块 —— 同 `safeBlock` 的隔离思路。
        console.warn("[settings] 该页首次可见时的加载抛异常：", e);
      }
    }
  }


  /** 一个开关行 ＋ 它下面那一句（存失败时说为什么）。`indent` ＝ 挂在上一项下面（上一项关着时禁用）。 */
  private behaviorSwitch(
    into: HTMLElement,
    label: string,
    help: string | undefined,
    patch: (on: boolean) => Partial<BehaviorConfig>,
    indent = false,
  ): SwitchHandle {
    const row = document.createElement("div");
    row.className = indent ? "settings-switch-row settings-switch-row-indent" : "settings-switch-row";
    const err = document.createElement("div");
    err.className = "settings-row-error";
    err.hidden = true;
    const sw = toggleSwitch({ label, help, on: false, onChange: (on) => this.flipBehavior(patch(on), err) });
    row.append(sw.root, err);
    into.appendChild(row);
    return sw;
  }

  /** 通用页「行为」：两个开关，拨了马上生效、马上存。「同时提到前台」挂在上一项下，上一项关着时禁用。 */
  private buildBehaviorGroup(): HTMLElement {
    const group = document.createElement("div");
    group.className = "settings-group settings-headless";
    this.autoFollowSw = this.behaviorSwitch(group, copyText("settingsPanel.behavior.autoFollow"), undefined, (on) => ({ autoFollowUserActive: on }));
    this.bringFrontSw = this.behaviorSwitch(
      group,
      copyText("settingsPanel.behavior.autoFront"),
      copyText("settingsPanel.behavior.autoFrontHelp"),
      (on) => ({ bringMonitorToFrontOnUserActive: on }),
      true,
    );
    // 「终端」那一行跟在开关后面（判定在壳的平台层：通用页第一次可见时问、问回来才画；不用挑的平台上没有这一行）。
    group.appendChild(this.behaviorRowsSlot);
    return group;
  }

  /** 「快捷键」一节：［快捷键…］开编辑器（浮在设置之上，首次点开才建）＋ 当前覆盖数。 */
  private buildKeybindingsGroup(): HTMLElement {
    const group = document.createElement("div");
    group.className = "settings-group settings-headless";

    const row = document.createElement("div");
    row.className = "settings-row";
    row.style.gap = "8px";
    row.style.alignItems = "center";

    const openBtn = button({
      label: copyText("settingsPanel.keybindings.open"),
      onClick: () => {
        if (!this.kbEditor) this.kbEditor = new KeybindingsEditor({ onChange: () => this.refreshKbChip() });
        this.kbEditor.open();
      },
    });
    row.appendChild(openBtn);

    const chip = document.createElement("span");
    chip.className = "settings-kb-chip";
    this.kbOverrideChip = chip;
    this.refreshKbChip();
    row.appendChild(chip);

    group.appendChild(row);
    return group;
  }

  /** 更新覆盖数（open() 时 / 编辑器改过之后）。 */
  private refreshKbChip(): void {
    if (!this.kbOverrideChip) return;
    const n = Object.keys(dispatcher.exportOverrides()).length;
    this.kbOverrideChip.textContent = n > 0 ? copyText("settingsPanel.keybindings.customized", { n }) : copyText("settingsPanel.keybindings.allDefault");
  }

  /** 「文件与数据 → cc-monitor 放了什么」本机那一块「Claude 目录」：一行路径（留空 ＝ 默认）＋［更换…］［用回默认］；存前问在不在、像不像。 */
  private buildDataGroup(): HTMLElement {
    const group = document.createElement("div");
    group.className = "data-card data-claude-dir";
    const row = document.createElement("div");
    row.className = "data-item";
    this.claudeDirInput = document.createElement("input");
    this.claudeDirInput.type = "text";
    this.claudeDirInput.className = "settings-input settings-input-mono data-claude-input";
    this.claudeDirInput.placeholder = copyText("settingsPanel.dataDir.pathHint");
    this.claudeDirInput.spellcheck = false;
    // 值住本机后端的偏好：数据页第一次可见时读回（[`loadClaudeDir`]）之前不让改。
    this.claudeDirInput.disabled = true;
    // 全即时：失焦 / 回车（`change`）就落。逐键写盘没意义（路径没打完是个半截串）。
    this.claudeDirInput.addEventListener("change", () => {
      void this.persistClaudeDir().catch((e: unknown) =>
        this.reportSaveFailure(copyText("settingsPanel.save.claudeDir"), e),
      );
    });
    row.appendChild(this.claudeDirInput);
    const resetBtn = button({ label: copyText("settingsPanel.dataDir.reset"), hint: copyText("settingsPanel.dataDir.resetHint"), onClick: () => this.resetClaudeDir() });
    const pickBtn = button({ label: copyText("acctPage.detail.keyChange"), onClick: () => void this.pickClaudeDir() });
    row.append(resetBtn, pickBtn);
    group.appendChild(row);
    this.claudeDirRestart = document.createElement("div");
    this.claudeDirRestart.className = "diag-restart";
    this.claudeDirRestart.dataset.role = "claude-dir-restart";
    this.claudeDirRestart.hidden = true;
    this.claudeDirRestart.append(icon("warning", "compact"), document.createTextNode(copyText("diagnostics.file.restart")), restartNowButton(this.restart));
    group.appendChild(this.claudeDirRestart);
    return group;
  }

  private buildGroup(
    title: string,
    fields: ReadonlyArray<FieldSpec>,
  ): HTMLElement {
    const group = document.createElement("div");
    group.className = "settings-group";
    const heading = document.createElement("div");
    heading.className = "settings-group-title";
    heading.textContent = title;
    group.appendChild(heading);
    for (const f of fields) {
      group.appendChild(this.buildField(f));
    }
    return group;
  }

  /**
   * 分区块隔离：构造时抛出 ⇒ 就地渲染「此区块加载失败」，其余区块照常出，不让整个设置窗白屏。每块一个 catch。
   * 收 thunk 而不是 `HTMLElement`：`new Foo()` 作实参在进函数之前就求值，抛了走不到这里的 try。
   * 只挡构造期同步抛；构造期 `void this.loadX()` 的 reject 是未捕获 rejection，靠各块自己的 catch。
   */
  private safeBlock(
    title: string,
    build: () => HTMLElement,
    opts: { untitled?: boolean } = {},
  ): HTMLElement {
    try {
      // `untitled`：这一块独占一个子页、页头已是它的名字 ⇒ 不再自带标题。失败时照旧带标题（得说清是哪一块坏了）。
      const body = build();
      if (!opts.untitled) return this.titledSection(title, body);
      const wrap = document.createElement("div");
      wrap.className = "settings-group";
      wrap.appendChild(body);
      return wrap;
    } catch (e) {
      const wrap = document.createElement("div");
      wrap.className = "settings-group settings-block-failed";
      wrap.dataset.failedBlock = title;
      const heading = document.createElement("div");
      heading.className = "settings-group-title";
      heading.textContent = title;
      wrap.appendChild(heading);
      const msg = document.createElement("div");
      msg.className = "settings-block-failed-msg";
      sayFailure(msg, copyText("settingsPanel.safeBlock.failed"), e);
      wrap.appendChild(msg);
      // 可复制：报障要的是原文，不是转述
      const out = document.createElement("textarea");
      out.readOnly = true;
      out.rows = 3;
      out.className = "settings-input settings-block-failed-out";
      out.value = `[${title}] ${String(e)}`;
      wrap.appendChild(out);
      return wrap;
    }
  }

  private titledSection(title: string, body: HTMLElement): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "settings-group";
    const heading = document.createElement("div");
    heading.className = "settings-group-title";
    heading.textContent = title;
    wrap.appendChild(heading);
    wrap.appendChild(body);
    return wrap;
  }

  private buildField(f: FieldSpec): HTMLElement {
    const row = document.createElement("label");
    row.className = "settings-row";

    const label = document.createElement("span");
    label.className = "settings-label";
    label.textContent = f.label;
    row.appendChild(label);

    row.appendChild(this.buildControl(f));

    // 单项「恢复默认」：清掉该字段的覆盖，CSS 变量回到 :root 默认
    const resetBtn = document.createElement("button");
    resetBtn.type = "button";
    resetBtn.className = "settings-field-reset";
    resetBtn.appendChild(icon("reset", "compact"));
    resetBtn.title = copyText("settingsPanel.field.resetHint", { label: f.label });
    resetBtn.setAttribute("aria-label", resetBtn.title);
    resetBtn.addEventListener("click", (e) => {
      // row 是 <label>，点击会冒泡到关联的 input ⇒ 阻止默认与冒泡
      e.preventDefault();
      e.stopPropagation();
      this.resetField(f);
    });
    row.appendChild(resetBtn);
    return row;
  }

  /** 单项重置：清掉覆盖，单 token 应用，重画该 input 的占位值。 */
  private resetField(f: FieldSpec): void {
    delete this.current[f.key];
    applyThemeToken(f.key, undefined);
    this.syncOneInput(f);
    // 单项恢复默认也是改了就落。
    void this.persistTheme().catch((e: unknown) => this.reportSaveFailure(copyText("settingsPanel.nav.appearance"), e));
  }

  /** 把单个 token 的当前值（覆盖了的）或 :root 计算值写到对应 input。 */
  private syncOneInput(f: FieldSpec): void {
    const override = this.current[f.key];
    const set = override !== undefined && override !== null && override !== "";
    const font = this.fonts.get(f.key);
    if (font) {
      font.setValue(set ? String(override) : "");
      return;
    }
    const input = this.inputs.get(f.key);
    if (!input) return;
    this.showFieldError(input, null); // 回到存过的值，上一次「没存」那句跟着撤
    if (set) {
      input.value = String(override);
      return;
    }
    const computed = getComputedStyle(document.documentElement)
      .getPropertyValue(`--${f.key}`)
      .trim();
    if (f.type === "color") {
      input.value = isShortHex(computed) ? computed : "#000000";
    } else if (f.type === "number") {
      input.value = computed.replace(/px$/, "").trim() || "14";
    } else {
      input.value = computed;
    }
  }

  /** 外观那一格落盘（失败说出来，不静默吞）。 */
  private commitTheme(): void {
    void this.persistTheme().catch((e: unknown) => this.reportSaveFailure(copyText("settingsPanel.nav.appearance"), e));
  }

  private buildControl(f: FieldSpec): HTMLElement {
    if (f.type === "font-base" || f.type === "font-mono") {
      const presets =
        f.type === "font-base" ? BASE_FONT_PRESETS() : MONO_FONT_PRESETS();
      const sel = select({
        label: f.label,
        // 悬停一项 ⇒ 小卡里用那一款字体写它的名字（看一眼长什么样）。
        options: presets.map((p) => ({ value: p.value, label: p.label, peek: p.value ? () => fontSample(p.label, p.value) : undefined })),
        value: "",
        fixed: true,
        onChange: (v) => {
          this.onFieldChange(f, v, sel.el);
          this.commitTheme();
        },
      });
      this.fonts.set(f.key, sel);
      return sel.el;
    }
    const input = document.createElement("input");
    input.type = f.type; // color / number / text
    input.className = "settings-input";
    if (f.type === "number") {
      input.min = String(FONT_SIZE_MIN);
      input.max = String(FONT_SIZE_MAX);
    }
    // `input` 只预览（拖取色器 ~60Hz，不逐帧写盘）；`change`（松手 / 失焦 / 回车）才落。
    input.addEventListener("input", () => this.onFieldChange(f, input.value, input));
    input.addEventListener("change", () => {
      this.onFieldChange(f, input.value, input);
      this.commitTheme();
    });
    this.inputs.set(f.key, input);
    return input;
  }

  // === 数据同步 ===

  /** 一格改成 `v`（`input` ＝ 那一格的控件，越界那一句挂它那一行后面）。 */
  private onFieldChange(f: FieldSpec, v: string, input: HTMLElement): void {
    let nextValue: string | number | undefined;
    if (v === "") {
      delete this.current[f.key];
      nextValue = undefined;
    } else if (f.type === "number") {
      const n = Number(v);
      if (!Number.isFinite(n) || n < FONT_SIZE_MIN || n > FONT_SIZE_MAX) {
        // 越界：不预览、不存（下次打开显示存过的值），就地说一句。
        this.showFieldError(input, copyText("settingsPanel.field.fontSizeRange"));
        return;
      }
      (this.current as Record<string, unknown>)[f.key] = n;
      nextValue = n;
    } else {
      (this.current as Record<string, unknown>)[f.key] = v;
      nextValue = v;
    }
    this.showFieldError(input, null);
    // 拖取色器时 `input` 约 60Hz：只更新这一个 token，不每帧把整组都设一遍（整棵 :root 子树重算）。
    applyThemeToken(f.key, nextValue);
  }

  /** 一格下面那一行错误：有话说时挂在那一格所在行的后面，没话说时摘掉。 */
  private showFieldError(input: HTMLElement, text: string | null): void {
    let err = this.fieldErrors.get(input);
    if (text === null) {
      err?.remove();
      this.fieldErrors.delete(input);
      input.removeAttribute("aria-invalid");
      return;
    }
    if (!err) {
      err = document.createElement("div");
      err.className = "remote-test-line remote-test-err";
      input.closest(".settings-row")?.after(err);
      this.fieldErrors.set(input, err);
    }
    err.textContent = text;
    input.setAttribute("aria-invalid", "true");
  }

  /** 把 this.current 写回所有 input；无覆盖的字段读 :root 计算值作占位。 */
  private syncInputs(): void {
    for (const f of FIELDS()) {
      this.syncOneInput(f);
    }
  }
}

/** input[type=color] 只接受 #rrggbb；过滤掉 #rgb / rgb() / 字体串。 */
function isShortHex(s: string): boolean {
  return /^#[0-9a-fA-F]{6}$/.test(s);
}
