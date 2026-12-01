/**
 * `config.json` 的 `tabBar` 段 —— 这扇窗自己的看法。组 · 固定 · 栏上的先后是后端的数据（`group-book.ts` 读回来的 `bar`），不在这里。
 *
 * 这里只一个键：`collapsed`（这扇窗收着的组 id，连隐藏组）。`writeSegKey` 是它唯一的写口；起来时换掉旧键那一下另有一口（文件末尾，5.4.0 删）。
 * 段里还有 `head`（栏顶那一排）：设置窗也读写它、设置窗不带这一截 ⇒ 它的读写住入口清单 `global-dests.ts`，只动它自己那一格。
 */
import { loadConfig, patchConfig, removeAt, setAt } from "../../config";

const KEY = "tabBar";

/**
 * 段里那个键唯一的写口 —— 只交 `tabBar.<field>` 这一条路径（按键补丁；读出整段再写回去，会盖掉段里别的键）。
 * 不做 try/catch：写失败要让调用方知道（日志由调用方打，不是这里吞掉）。
 */
async function writeSegKey(field: "collapsed", value: unknown): Promise<void> {
  await patchConfig([setAt([KEY, field], value)]);
}

/**
 * 段里那几个键唯一的读口。段不是对象（数组 / 字符串 / 缺失）⇒ 回 `undefined`，
 * 由 `sanitizeCollapsed` 把它变成空表。
 */
async function readSegKey(field: "collapsed" | typeof LEGACY_HIDDEN_OPEN): Promise<unknown> {
  const cfg = (await loadConfig()) as Record<string, unknown>;
  const seg = cfg[KEY];
  if (!seg || typeof seg !== "object" || Array.isArray(seg)) return undefined;
  return (seg as Record<string, unknown>)[field];
}

// ===== 收着的组（`tabBar.collapsed`）=====

/** 收着的组最多记几个（组 id；多出来的丢，最坏是那一组展开着）。 */
export const COLLAPSED_CAP = 64;

/** 清洗盘上的收着的组：只认非空字符串，去重，有上界。认不出就丢，不抛。 */
export function sanitizeCollapsed(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  for (const x of raw) {
    const v = typeof x === "string" ? x.trim() : "";
    if (!v || out.includes(v)) continue;
    out.push(v);
    if (out.length >= COLLAPSED_CAP) break;
  }
  return out;
}

/**
 * 读收着的组。盘上没有这个键（新装 · 段坏了 · 读失败）⇒ `null`：起来时收哪几组由 [`collapsedAtStart`] 定缺省。
 * 读失败不阻断启动。
 */
export async function getCollapsed(): Promise<string[] | null> {
  try {
    const raw = await readSegKey("collapsed");
    return raw === undefined ? null : sanitizeCollapsed(raw);
  } catch (e) {
    console.warn("getCollapsed failed:", e);
    return null;
  }
}

/** 写收着的组。**只动 `tabBar.collapsed` 这一个键**。 */
export async function setCollapsed(ids: readonly string[]): Promise<void> {
  await writeSegKey("collapsed", sanitizeCollapsed(ids));
}

/**
 * 起来时收着哪几组（`TabBarPrefs` 读到盘上两格、组的账里认出隐藏组 `hid` 的那一刻调一次）。
 * 旧键在 ⇒ 隐藏组那一格以它为准（`true` ＝ 展开着 ⇒ 不收；别的值 ⇒ 收），要写回；
 * 没有旧键 ⇒ 盘上的 `collapsed` 照用，盘上也没有 ⇒ 隐藏组收着（缺省只在这一处），都不写回。
 */
export function collapsedAtStart(onDisk: readonly string[] | null, legacyOpen: boolean | undefined, hid: string): { collapsed: string[]; upgrade: boolean } {
  const others = (onDisk ?? []).filter((id) => id !== hid);
  if (legacyOpen !== undefined) return { collapsed: legacyOpen ? others : [...others, hid], upgrade: true };
  return { collapsed: onDisk === null ? [hid] : [...onDisk], upgrade: false };
}

// ===== 旧键 `tabBar.hiddenOpen`（栏底「已隐藏」那一行收没收）换进 `collapsed`：起来时一次。5.4.0 删这一节与 `collapsedAtStart` 里旧键那一支 =====

const LEGACY_HIDDEN_OPEN = "hiddenOpen";

/** 读旧键：没有 ⇒ `undefined`（不用换）；有 ⇒ 只认 `true` 是展开着。读失败 ⇒ 当没有。只读，不写盘。 */
export async function getLegacyHiddenOpen(): Promise<boolean | undefined> {
  try {
    const raw = await readSegKey(LEGACY_HIDDEN_OPEN);
    return raw === undefined ? undefined : raw === true;
  } catch (e) {
    console.warn("getLegacyHiddenOpen failed:", e);
    return undefined;
  }
}

/** 换算那一下：同一次补丁把 `collapsed` 写成这一份、把旧键删掉（之后再起来就没有旧键，不再写）。 */
export async function upgradeHiddenOpen(collapsed: readonly string[]): Promise<void> {
  await patchConfig([setAt([KEY, "collapsed"], sanitizeCollapsed(collapsed)), removeAt([KEY, LEGACY_HIDDEN_OPEN])]);
}
