/**
 * 快捷键覆盖的持久化。
 *
 * 存 config.json 顶层 `keybindings` 字段。schema：
 *
 * ```json
 * {
 *   "keybindings": {
 *     "tab.next": "Ctrl+Tab",            // 用户显式绑了一个（同 default 时存不存都行）
 *     "behavior.toggle-auto-follow": "Ctrl+Shift+KeyF",
 *     "tab.close-archived": null         // 用户显式解绑（即使有 default 也不绑）
 *   }
 * }
 * ```
 *
 * - 缺失的 id → 用 ACTIONS 表 default
 * - 已知 id 但 value 不是 string|null → 视为不存在（兜底脏数据）
 * - 未知 id → 读时不进分派器；写只按 id 写，盘上那一条原样留着（用户从老版本升级或手动改的）
 */

import { loadConfig, patchConfig, removeAt, setAt, type ConfigEdit } from "../config";
import { findAction } from "./actions";

const KEY = "keybindings";

/** 从一份读回的配置里取覆盖（已过滤无效）。空对象 = 全部走默认。 */
function overridesIn(cfg: Record<string, unknown>): Record<string, string | null> {
  const raw = cfg[KEY];
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  const out: Record<string, string | null> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (!findAction(k)) continue; // 未知 id
    if (v === null) out[k] = null;
    else if (typeof v === "string") out[k] = v;
    // 其他类型静默丢
  }
  return out;
}

/** 严格读：读不成就抛（编辑器打开时 · 主窗口热应用用它 —— 读不成时不拿空表当盘上那份）。 */
export async function readKeybindings(): Promise<Record<string, string | null>> {
  return overridesIn((await loadConfig()) as Record<string, unknown>);
}

/** 宽容读：读不成回空（开页那几处用：读不成就按默认键起，不挡开页）。要据此改的用 [`readKeybindings`]。 */
export async function getKeybindings(): Promise<Record<string, string | null>> {
  try {
    return await readKeybindings();
  } catch (e) {
    console.warn("getKeybindings failed:", e);
    return {};
  }
}

/**
 * 只写交给它的那几个 id（`keybindings.<id>`）：字符串 = 绑这个键，`null` = 解绑（原样存），`undefined` = 删那一条（回默认）。
 * 盘上别的 id（连本版认不出的）不碰 —— 不整键替换。不碰其他顶层键（按键补丁）。
 */
export async function setKeybindings(changes: Record<string, string | null | undefined>): Promise<void> {
  const edits: ConfigEdit[] = Object.entries(changes).map(([id, v]) => (v === undefined ? removeAt([KEY, id]) : setAt([KEY, id], v)));
  if (edits.length > 0) await patchConfig(edits);
}
