/**
 * issue #5: 快捷键系统的 **Action 清单 = 单一源头**。
 *
 * 这里改一条新增/改默认/标可用性，全套（dispatcher / 编辑器 UI / 持久化 schema）
 * 自动收敛 —— 各处只引 ACTIONS 不要自己写动作 id 字面量。
 *
 * ## 设计
 *
 * - `id`：稳定字符串 key，进 config.json `keybindings.<id>` 持久化字段
 * - `default`：默认 chord（规范化串，详 `registry.ts::normalizeChord`）；`null` = 默认未绑
 * - `available`：false 表示功能未上线（editor.ts 灰显那一行），用户既不能
 *   触发它（因为代码没 bind）也不能改它的绑定。今天清单里没有未上线的：
 *   用不上的预留位不留，真要做时再加
 * - `category`：UI 表格分组用，纯展示
 *
 * ## chord 字符串规范
 *
 * 见 `registry.ts::normalizeChord`：modifier 固定顺序 `Ctrl+Shift+Alt+Meta+<code>`，
 * 用 `KeyboardEvent.code`（不是 `key`）避免布局差异 —— 法语键盘 `Ctrl+Comma` 永远
 * 对得上 `e.code === "Comma"`，而 `e.key === ","` 在那个布局压根触发不了。
 */

import { copyText } from "../copy-table";
import { UI_FEATURES } from "../features";
import { onAny, pickCell } from "../ui-feature";

export type Category = "Tab" | "Term" | "App" | "Beh" | "Panel";

/**
 * 何时生效（作用范围）。带修饰键的那一档（Ctrl / Alt / ⌘）由 dispatcher 现判，这里写的是默认键的那一档：
 * - `any`：随时（输入框里也算；模态开着时只放行 Esc）；
 * - `idle`：没有输入焦点时；
 * - `main`：焦点在主区（消息流 · 会话头 · 没焦点）；
 * - `nav`：焦点在主区或标签页栏；
 * - `bare`：单键规则 —— 焦点在主区或标签页栏，且没有浮层 / 对话框 / 输入焦点。用户改成带修饰键的键 ⇒ 按 `any` 算；
 * - `bar`：焦点在标签页栏里（栏里的挪位 · 改名；带修饰键也只在栏里）；
 * - `session`：焦点在主区或会话的输入框里（回到底部：输入框里也按得到，这一下归我们、光标不动）；
 * - `rest`：会话页空闲 —— 焦点什么都不在，或就落在消息流容器本身上（Esc 离开输入框后焦点就在那里）；消息流里的按钮 · 链接 · 折叠头上不算。
 *
 * 作用范围不相交的几个动作可以分到同一个键上（`Alt+↑`：主区上一轮 · 栏里往上挪），按下时按焦点在哪取放行的那一个。
 */
export type Scope = "any" | "idle" | "main" | "nav" | "bare" | "bar" | "session" | "rest";

export interface Action {
  /** 稳定 id，进 config 的 key */
  readonly id: string;
  /** UI 表格显示的名字 */
  readonly label: string;
  /** 表格分组列 */
  readonly category: Category;
  /**
   * 默认 chord（normalize 过的串，如 `"Ctrl+Tab"` / `"Ctrl+Shift+KeyW"` / `"Escape"`）。
   * `null` = 默认无绑定（用户可在编辑器里给它绑）。
   */
  readonly default: string | null;
  /**
   * 功能是否已上线。false 时编辑器灰显那一行，主程序也不会
   * `bind()` 它（即使 config 里有覆盖也不会触发）。
   */
  readonly available: boolean;
  /** 何时生效（见 [`Scope`]）。 */
  readonly scope: Scope;
  /** 另一个固定的键（不进配置、改不了），例如菜单键之于 `Shift+F10`。 */
  readonly also?: string;
  /** 接在表里哪一格（见 [`ActionCell`]）；不带 ⇒ 那个功能默认那一格。 */
  readonly cell?: ActionCell;
}

/**
 * 一个功能的动作在表里分几段时，后面几段的格名：`pages` 跟在「设置」后面（开某一页）· `start` 跟在开页那几条后面 · `panels` 表尾（底部面板）。
 */
export type ActionCell = "pages" | "start" | "panels";

/** 各功能登的动作登的那个 `available`：第一次接进表时记在那个对象自己身上（本模块再求值也认得，`Symbol.for` 全局同一个）。 */
const LISTED_KEY = Symbol.for("ccm.action.listedAvailable");
const LISTED = {
  has: (a: Action): boolean => Object.prototype.hasOwnProperty.call(a, LISTED_KEY),
  set: (a: Action, v: boolean): void => void Object.defineProperty(a, LISTED_KEY, { value: v, enumerable: false }),
  get: (a: Action): boolean | undefined => (a as unknown as Record<symbol, boolean | undefined>)[LISTED_KEY],
};

/**
 * 登记处里那个功能登的动作（`features/index.ts`）：经 [`pickCell`] 按功能名与格名挑，接在表里那一格（登的那一个对象本身，不另拷）；
 * 它的 `available` 换成现问：登的那个值 ＋ 那个功能有没有一台开着（[`onAny`]）——都不开 ⇒ 编辑器灰显、分派器不放行。
 */
const featureActions = (name: string, cell?: ActionCell): readonly Action[] =>
  pickCell(UI_FEATURES, (f) => f.actions, name, cell).map((a) => {
    // 登的那个值只取一回（本模块再求值时读到的已是换过的 getter，不能再当登的值）。
    if (!LISTED.has(a)) LISTED.set(a, a.available);
    const listed = LISTED.get(a)!;
    Object.defineProperty(a, "available", { get: () => listed && onAny(name), configurable: true, enumerable: true });
    if (!Object.prototype.hasOwnProperty.call(a, OFF_KEY)) Object.defineProperty(a, OFF_KEY, { get: () => !onAny(name), enumerable: false });
    return a;
  });

/** 功能登的动作「那个插件各台都不开」那一问（第一次接进表时挂在那个对象上，`Symbol.for` 全局同一个）。 */
const OFF_KEY = Symbol.for("ccm.action.pluginOff");

/** 这个动作是不是登它的那个插件各台都不开（编辑器据此不列；公共的 · 预留的 ⇒ `false`）。 */
export function pluginOff(a: Action): boolean {
  return (a as unknown as Record<symbol, boolean | undefined>)[OFF_KEY] === true;
}

/**
 * 全部 action 清单。**顺序 = 编辑器 UI 表格里的显示顺序**（同 category 内手工排）：各功能登的动作照功能名与格名接回原格。
 *
 * 加新 action 时：
 *  1. 公共的写在这里；归某个功能的登在它自己那份（`features/<f>/*-entries.ts`），这里按功能名（与格名）接
 *  2. 绑处理函数：公共的在 main.ts，功能的在它的 `*-wiring.ts`（`dispatcher.bind("<id>", callback)`）
 *  3. （如果是预留）`available: false`〔预留位不留 —— 真做时再加〕
 */
export const ACTIONS: ReadonlyArray<Action> = [
  // ===== Tab · Terminal =====（sessions 默认那一格）
  ...featureActions("sessions"),

  // ===== App =====
  { id: "app.open-settings", label: copyText("mobDrawer.settings.aria"), category: "App", default: "Comma", available: true, scope: "bare" },
  ...featureActions("sessions", "pages"),
  ...featureActions("plan"),
  ...featureActions("sessions", "start"),
  { id: "app.open-command-bar", label: copyText("keybindingActions.app.commandBar"), category: "App", default: "Ctrl+KeyK", available: true, scope: "any" },
  { id: "app.keys", label: copyText("main.cmd.keys"), category: "App", default: "Shift+Slash", available: true, scope: "bare" },
  { id: "app.minimize", label: copyText("main.cmd.minimize"), category: "App", default: "Ctrl+KeyM", available: true, scope: "any" },
  { id: "app.toggle-fullscreen", label: copyText("main.cmd.fullscreen"), category: "App", default: "F11", available: true, scope: "any" },
  { id: "app.zoom-in", label: copyText("main.cmd.zoomIn"), category: "App", default: "Ctrl+Equal", available: true, scope: "any" },
  { id: "app.zoom-out", label: copyText("main.cmd.zoomOut"), category: "App", default: "Ctrl+Minus", available: true, scope: "any" },
  { id: "app.zoom-reset", label: copyText("main.cmd.zoomReset"), category: "App", default: "Ctrl+Digit0", available: true, scope: "any" },
  { id: "app.toggle-tab-bar", label: copyText("keybindingActions.app.toggleTabBar"), category: "App", default: null, available: true, scope: "any" },
  ...featureActions("bus"),
  ...featureActions("screens"),
  { id: "overlay.close", label: copyText("keybindingActions.app.closeOverlay"), category: "App", default: "Escape", available: true, scope: "any" },
  // 撤销刚才那一步（最近一条还开着的撤销提示）。输入框里的 Ctrl+Z 归输入框。
  { id: "app.undo", label: copyText("kit.toast.undo"), category: "App", default: "Ctrl+KeyZ", available: true, scope: "idle" },

  // ===== Behavior toggles =====
  { id: "behavior.toggle-auto-follow", label: copyText("keybindingActions.behavior.autoFollow"), category: "Beh", default: null, available: true, scope: "any" },
  { id: "behavior.toggle-bring-monitor", label: copyText("keybindingActions.behavior.autoFront"), category: "Beh", default: null, available: true, scope: "any" },

  // ===== Panel =====
  ...featureActions("sessions", "panels"),
] as const;

/** 全部已注册 action 的 id 联合类型；调用方 `bind(id, ...)` 时 TS 检查拼写 */
export type ActionId = (typeof ACTIONS)[number]["id"];

/** id → Action 反查 */
export function findAction(id: string): Action | undefined {
  return ACTIONS.find((a) => a.id === id);
}

/** 按 category 分桶，编辑器表格用 */
export function groupByCategory(): Map<Category, Action[]> {
  const map = new Map<Category, Action[]>();
  for (const a of ACTIONS) {
    const arr = map.get(a.category) ?? [];
    arr.push(a);
    map.set(a.category, arr);
  }
  return map;
}

/** Scope → 键位总览「何时生效」那一列的字（`bare` 改成带修饰键的键按 `any` 算，由总览照键挑档）。 */
export const SCOPE_LABEL: Record<Scope, string> = {
  any: copyText("keys.scope.any"),
  idle: copyText("keys.scope.idle"),
  main: copyText("keys.scope.main"),
  nav: copyText("keys.scope.nav"),
  bare: copyText("keys.scope.bare"),
  bar: copyText("keys.group.bar"),
  session: copyText("keys.scope.session"),
  rest: copyText("keys.scope.rest"),
};

/** Category → 表头标签 */
export const CATEGORY_LABEL: Record<Category, string> = {
  Tab: copyText("beProfile.slot.tab"),
  Term: copyText("mobDrawer.item.terminal"),
  App: copyText("keybindingActions.category.app"),
  Beh: copyText("settingsPanel.group.behavior"),
  Panel: copyText("keybindingActions.category.panel"),
};

/**
 * 编辑器里各分组的**显示顺序**。放这里而不是 editor.ts 里手抄一份数组——漏加一个 Category 会让
 * 整组 action 在编辑器里**静默消失**（用户既看不到、也没法绑），而 TS 不会因为数组少一个成员报错。
 * `CATEGORY_LABEL` 是 `Record<Category,…>`（漏加会编译失败），这份用 vitest 锁死覆盖完整。
 */
export const CATEGORY_ORDER: ReadonlyArray<Category> = [
  "Tab",
  "Term",
  "App",
  "Beh",
  "Panel",
];
