/**
 * sessions 在栏顶入口清单 · 快捷键表 · 快捷键总览里的那几行（每扇窗都读：只引文案与类型）。点了做什么在 `sessions-wiring.ts`。
 * sessions 的几段跟设置 · 别的功能交错：带 `cell` 的按格名接回汇总处那一格，不带的接在 sessions 默认那一格（格名见 `HeadCell` · `ActionCell`）。
 */
import { copyText } from "../../copy-table";
import type { HeadEntry } from "../../global-dests";
import type { Action } from "../../keybindings/actions";
import type { KeysRow } from "../../views/keys-overview";

/** 栏顶入口：清单最前的新建会话 · 存好的几组 · 历史（`lead`），设置之后的并排监控 · 终端名单（默认那一格）。 */
export const SESSIONS_HEAD: readonly HeadEntry[] = [
  { id: "new", icon: "plus", label: () => copyText("main.cmd.newSession"), action: "app.new-session", byDefault: true, cell: "lead" },
  { id: "sets", icon: "list", label: () => copyText("setMenu.open.label"), action: null, byDefault: true, cell: "lead" },
  { id: "history", icon: "history", label: () => copyText("main.cmd.openHistory"), action: "app.toggle-history", byDefault: true, cell: "lead" },
  { id: "grid", icon: "grid", label: () => copyText("main.cmd.openGrid"), action: null },
  { id: "terminals", icon: "terminal", label: () => copyText("main.cmd.openTerminals"), action: null },
];

/**
 * 快捷键动作（编辑器表格的先后照汇总处拼出来的那一张）：
 * 标签页 · 会话 · 输入框 · 需手动 · 标签页栏 · 终端提到前面（默认那一格，表头）；开历史（`pages`：跟在「设置」后面）；
 * 新建会话（`start`：跟在开页那几条后面）；三个底部面板（`panels`：表尾）。
 * 主视图不接受文本输入 ⇒ 导航多用单键；单键只在主区 / 标签页栏、没有浮层与输入焦点时生效（`Scope`）。
 */
export const SESSIONS_ACTIONS: readonly Action[] = [
  { id: "tab.next", label: copyText("keybindingActions.tab.next"), category: "Tab", default: "BracketRight", available: true, scope: "bare" },
  { id: "tab.prev", label: copyText("keybindingActions.tab.prev"), category: "Tab", default: "BracketLeft", available: true, scope: "bare" },
  { id: "tab.jump-1", label: copyText("keybindingActions.tab.jump1"), category: "Tab", default: "Digit1", available: true, scope: "bare" },
  { id: "tab.jump-2", label: copyText("keybindingActions.tab.jump2"), category: "Tab", default: "Digit2", available: true, scope: "bare" },
  { id: "tab.jump-3", label: copyText("keybindingActions.tab.jump3"), category: "Tab", default: "Digit3", available: true, scope: "bare" },
  { id: "tab.jump-4", label: copyText("keybindingActions.tab.jump4"), category: "Tab", default: "Digit4", available: true, scope: "bare" },
  { id: "tab.jump-5", label: copyText("keybindingActions.tab.jump5"), category: "Tab", default: "Digit5", available: true, scope: "bare" },
  { id: "tab.jump-6", label: copyText("keybindingActions.tab.jump6"), category: "Tab", default: "Digit6", available: true, scope: "bare" },
  { id: "tab.jump-7", label: copyText("keybindingActions.tab.jump7"), category: "Tab", default: "Digit7", available: true, scope: "bare" },
  { id: "tab.jump-8", label: copyText("keybindingActions.tab.jump8"), category: "Tab", default: "Digit8", available: true, scope: "bare" },
  { id: "tab.jump-9", label: copyText("keybindingActions.tab.jump9"), category: "Tab", default: "Digit9", available: true, scope: "bare" },
  { id: "tab.close-archived", label: copyText("sessionState.closeEnded.shortcut"), category: "Tab", default: "KeyW", available: true, scope: "bare" },
  { id: "tab.open-cwd", label: copyText("tabBarView.tab.cwdHint"), category: "Tab", default: "KeyE", available: true, scope: "bare" },
  { id: "tab.pop-out", label: copyText("history.menu.openWindow"), category: "Tab", default: "KeyN", available: true, scope: "bare" },
  // 在当前标签页上开右键菜单（会话头「更多」是同一份菜单）。菜单键是固定的另一个键。
  { id: "tab.context-menu", label: copyText("keybindingActions.tab.menu"), category: "Tab", default: "Shift+F10", available: true, scope: "nav", also: "ContextMenu" },
  // 下一个待答请求（核心合好的那一列，在这里就能当场答完的）。带 Ctrl：任何时候都要能按到。
  { id: "asks.next", label: copyText("tabBar.asks.hint"), category: "Tab", default: "Ctrl+KeyJ", available: true, scope: "any" },
  // 下一个需手动（答不了的会话在前、计划项在后）：多半要去终端或别处，默认不绑（Ctrl+Shift+J 在 webview 里常是开发者工具，不抢）。
  { id: "manual.next", label: copyText("tabBar.manual.hint"), category: "Tab", default: null, available: true, scope: "any" },
  // 会话内查找（大纲在同一块面板里）：只搜当前 tab 这一份会话；跨全部会话的全文搜索在历史页里。
  { id: "session.find", label: copyText("sessionHead.act.find"), category: "Tab", default: "Ctrl+KeyF", available: true, scope: "any" },
  // 会话内查找的两个开关：范围「全部 ⇄ 用户」· 含工具输出与思考。只在焦点在查找面板 / 查找条里时由它自己认（`find-strip.ts`，不经全局派发）。
  { id: "session.find-scope-user", label: copyText("keybindingActions.session.findScopeUser"), category: "Tab", default: "Alt+KeyU", available: true, scope: "any" },
  { id: "session.find-tools", label: copyText("keybindingActions.session.findTools"), category: "Tab", default: "Alt+KeyT", available: true, scope: "any" },
  // 调整会话头按钮（编辑浮层锚在会话头「⋯」下方；默认不绑键，命令面板 · 按钮排右键 ·「⋯」里都有）。
  { id: "sessionHead.edit", label: copyText("keybindingActions.sessionHead.edit"), category: "Tab", default: null, available: true, scope: "any" },
  // 过程默认展开 / 折起：完成的轮把过程折成一行，这一键全部摊开 / 全部收回。
  { id: "session.toggle-process", label: copyText("keybindingActions.session.toggleProcess"), category: "Tab", default: "Ctrl+KeyO", available: true, scope: "any" },
  // 上 / 下一轮（轮次刻度的键盘那一半）· 回到底部。
  { id: "session.prev-turn", label: copyText("keybindingActions.session.prevTurn"), category: "Tab", default: "Alt+ArrowUp", available: true, scope: "main" },
  { id: "session.next-turn", label: copyText("keybindingActions.session.nextTurn"), category: "Tab", default: "Alt+ArrowDown", available: true, scope: "main" },
  { id: "session.to-bottom", label: copyText("keybindingActions.session.toBottom"), category: "Tab", default: "Ctrl+End", available: true, scope: "session" },
  // 会话页空闲时 Enter 进输入框（光标在末尾、不送）；说不了（框锁着）⇒ 什么都不做。
  { id: "composer.focus", label: copyText("keybindingActions.composer.focus"), category: "Tab", default: "Enter", available: true, scope: "rest" },
  // 打断这一轮（同框旁 ■）：Esc 只退一层、不兼打断，键盘打断靠这一条，默认不绑。
  { id: "session.interrupt", label: copyText("keybindingActions.session.interrupt"), category: "Tab", default: null, available: true, scope: "any" },
  // 标签页栏里（焦点在栏里时）：挪一格（跨过组边界就进 / 出那个组；组头上 ＝ 整组挪）· 出组 · 与上一个成组 · 改名（标签页上改它的名、组头上改组名）。
  { id: "tabBar.move-up", label: copyText("keybindingActions.tabBar.moveUp"), category: "Tab", default: "Alt+ArrowUp", available: true, scope: "bar" },
  { id: "tabBar.move-down", label: copyText("keybindingActions.tabBar.moveDown"), category: "Tab", default: "Alt+ArrowDown", available: true, scope: "bar" },
  { id: "tabBar.leave-group", label: copyText("tabMenu.collection.remove"), category: "Tab", default: "Alt+ArrowLeft", available: true, scope: "bar" },
  { id: "tabBar.join-prev", label: copyText("keybindingActions.tabBar.joinPrev"), category: "Tab", default: "Alt+ArrowRight", available: true, scope: "bar" },
  { id: "tabBar.rename", label: copyText("rsFilewinWriteops.label.rename"), category: "Tab", default: "F2", available: true, scope: "bar" },
  // 焦点在主区与标签页栏之间轮（输入框里也能跳出来）。
  { id: "tabBar.focus-cycle", label: copyText("keybindingActions.tabBar.focusCycle"), category: "Tab", default: "F6", available: true, scope: "any" },

  { id: "terminal.bring-front", label: copyText("terminal.head.front"), category: "Term", default: "Backquote", available: true, scope: "bare" },
  { id: "app.toggle-history", label: copyText("main.cmd.openHistory"), category: "App", default: "KeyH", available: true, scope: "bare", cell: "pages" },
  // 新建会话（同栏顶「＋」：起在此刻那个标签页的那台、那个目录）。带 Ctrl：单键 N 是在新窗口打开。
  { id: "app.new-session", label: copyText("main.cmd.newSession"), category: "App", default: "Ctrl+KeyN", available: true, scope: "any", cell: "start" },
  { id: "panel.toggle-tasks", label: copyText("tasksPanel.page.title"), category: "Panel", default: "KeyT", available: true, scope: "bare", cell: "panels" },
  { id: "panel.toggle-agents", label: copyText("beProfile.slot.agent"), category: "Panel", default: "KeyA", available: true, scope: "bare", cell: "panels" },
  { id: "panel.toggle-terminal", label: copyText("sessionHead.act.terminal"), category: "Panel", default: "Ctrl+Backquote", available: true, scope: "any", cell: "panels" },
];

/**
 * 快捷键总览（`?`）里 sessions 的那几行，按格名接回总览那一组（各组里公共的几行排在哪见 `views/keys-overview.ts`）。
 * 没登的（调整会话头按钮 · 打断这一轮）不进总览。
 */
export const SESSIONS_KEYS: readonly KeysRow[] = [
  { cell: "between", label: () => copyText("keys.row.jump"), ids: ["tab.jump-1", "tab.jump-9"], range: true },
  { cell: "between", label: () => copyText("keys.row.nextPrev"), ids: ["tab.next", "tab.prev"] },
  { cell: "between", ids: ["asks.next"] },
  { cell: "between", ids: ["app.new-session"] },

  { cell: "current", ids: ["session.find"] },
  { cell: "current", ids: ["session.find-scope-user"] },
  { cell: "current", ids: ["session.find-tools"] },
  { cell: "current", label: () => copyText("keys.row.turns"), ids: ["session.prev-turn", "session.next-turn"] },
  { cell: "current", ids: ["session.to-bottom"] },
  { cell: "current", ids: ["session.toggle-process"] },
  { cell: "current", label: () => copyText("keys.row.panels"), ids: ["panel.toggle-tasks", "panel.toggle-agents"] },
  { cell: "current", ids: ["terminal.bring-front"] },
  { cell: "current", ids: ["panel.toggle-terminal"] },
  { cell: "current", ids: ["tab.open-cwd"] },
  { cell: "current", ids: ["tab.pop-out"] },
  { cell: "current", ids: ["tab.close-archived"] },
  { cell: "current", ids: ["tab.context-menu"] },

  { cell: "bar", ids: ["tabBar.focus-cycle"] },
  { cell: "bar", label: () => copyText("keys.row.move"), ids: ["tabBar.move-up", "tabBar.move-down"] },
  { cell: "bar", ids: ["tabBar.leave-group"] },
  { cell: "bar", ids: ["tabBar.join-prev"] },
  { cell: "bar", ids: ["tabBar.rename"] },

  { cell: "app", ids: ["app.toggle-history"] },

  { cell: "unbound", ids: ["manual.next"] },
];
