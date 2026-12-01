/**
 * 设置窗 ↔ 主窗口的跨窗事件名（中立模块、零 import，免得 panel.ts ↔ keybindings/editor.ts 成环）。
 * 设置窗保存主题 / 行为开关 / 快捷键后 `emit`；主窗口 `listen` 后重读并应用（跨 OS 窗口回调够不到）。
 */
export const SETTINGS_APPLIED_EVENT = "settings-applied";

/** 设置窗「重新对齐」做完 → 主窗口（载荷 `{ origin }`）：标出那台上记录没了的固定条。 */
export const RESYNC_DONE_EVENT = "resync-done";

/**
 * 设置窗里一节要带目的地跳到别处（同一窗口内，DOM 冒泡事件；`detail` 是 `SettingsTarget` 那一形）：设置窗外框收到就落过去。
 * 例：账号页表下「共用 MCP：别名与配置文件」⇒ 同一台的「别名与配置文件」栏。
 */
export const SETTINGS_GO_EVENT = "settings-go";

/**
 * 机器页切到「别名与配置文件」那一栏：派到那一栏里每个带 `data-config-shown` 的块上（不冒泡）。
 * 那一块第一次收到才问那台，之后每次收到重读一遍。
 */
export const CONFIG_SHOWN_EVENT = "settings-config-shown";

/** 带目的地跳到一节时发给那一节的事件：折着的那一节据此展开（面板派，上下文上限那一行这类自己接）。 */
export const REVEAL_EVENT = "settings-reveal";
