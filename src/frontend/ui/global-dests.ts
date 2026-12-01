/**
 * **栏顶那一排能放的入口**（全局去处）：不属于哪一条会话的几处 ＋ 新建会话 · 存好的几组。能上栏顶的只这一张清单（[`HEAD_ENTRIES`]：
 * 各功能登的照功能名与格名接回原格，公共的「设置」写在这里）；缺省那一排 ＝ 清单里带 `byDefault` 的（[`DEFAULT_HEAD`]）；用户排的那一份存 `config.json` 的 `tabBar.head`（读写只在这里：[`getTabBarHead`] · [`setTabBarHead`]；设置窗也读写它，
 * 所以不放 `tab-bar-state.ts` —— 设置窗不带 tab 管理那一截），不在里面的都进右端 ⋯
 * （⋯ 恒在最右、不进清单、编不掉）。命令面板里同名；手机抽屉里同一件事引同一个文案键（文件 · 终端名单 · 计划，`DrawerEntries.kt`）。
 */
import { copyText } from "./copy-table";
import { sanitizeRow } from "./kit/button-row";
import { loadConfig, patchConfig, removeAt, setAt } from "./config";
import type { IconName } from "./kit/icon";
import type { ActionId } from "./keybindings/actions";
import { UI_FEATURES } from "./features";
import { onAny, pickCell } from "./ui-feature";

/** 栏顶能放的一颗的 id：各功能在自己那份登记里写（汇总处不点名功能），清单里没有的由 [`headEntry`] 当场抛。 */
export type HeadId = string;

/** 一个功能的入口在清单里分几段时，前面那一段的格名（不带格名的接在那个功能默认那一格）。 */
export type HeadCell = "lead";

export interface HeadEntry {
  id: HeadId;
  icon: IconName;
  label: () => string;
  /** 有快捷键的那几项：悬停与 ⋯ 菜单第二格写它此刻的键。 */
  action: ActionId | null;
  /** 缺省就在栏上。 */
  byDefault?: true;
  /** 接在清单里哪一格（见 [`HeadCell`]）。 */
  cell?: HeadCell;
  /** 这一颗属哪个插件（摆不摆照它开没开）；缺 ⇒ 登它的那个功能。 */
  feature?: string;
}

/** 登记处里那个功能登的栏顶入口（`features/index.ts`）：经 [`pickCell`] 按功能名与格名挑，接在清单里那一格。 */
const featureHead = (name: string, cell?: HeadCell): readonly HeadEntry[] => pickCell(UI_FEATURES, (f) => f.head, name, cell);

/** 那一颗属哪个插件：标了 `feature` 的照它，不然是登它的那个功能（公共的那几颗 ⇒ `undefined`）。 */
const ownerOf = (id: HeadId): string | undefined => {
  const f = UI_FEATURES.find((x) => (x.head ?? []).some((e) => e.id === id));
  return f?.head?.find((e) => e.id === id)?.feature ?? f?.name;
};

/** 清单（编辑清单下段 · ⋯ 菜单都按这个先后）：登记处的功能登的那几颗按名接在各自那一格。 */
export const HEAD_ENTRIES: readonly HeadEntry[] = [
  ...featureHead("sessions", "lead"),
  ...featureHead("plan"),
  ...featureHead("machines"),
  { id: "settings", icon: "settings", label: () => copyText("mobDrawer.settings.aria"), action: "app.open-settings", byDefault: true },
  ...featureHead("sessions"),
  ...featureHead("bus"),
  ...featureHead("screens"),
];

/** 全集的 id（按清单先后）。 */
export const HEAD_IDS: readonly HeadId[] = HEAD_ENTRIES.map((e) => e.id);

/** 缺省那一排：清单里带 `byDefault` 的，照清单先后。 */
export const DEFAULT_HEAD: readonly HeadId[] = HEAD_ENTRIES.filter((e) => e.byDefault).map((e) => e.id);

/** 盘上那一格 ⇒ 栏上那几颗（按顺序）：不是表 ⇒ 缺省；认不得的丢、重复的只留头一个；空表 ⇒ 一颗都没有。 */
export function headOf(raw: unknown): HeadId[] {
  return sanitizeRow(raw, HEAD_IDS) ?? [...DEFAULT_HEAD];
}

/**
 * 此刻摆得出来的那几颗（照给的先后）：登它的那个功能各台都不开 ⇒ 不摆（[`onAny`]）。清单与用户排的那一份不动，
 * 那个功能哪台又开了就照原位回来。
 */
export function shownHead(ids: readonly HeadId[]): HeadId[] {
  return ids.filter((id) => {
    const f = ownerOf(id);
    return f === undefined || onAny(f);
  });
}

/** 不在栏上的那几项（照清单先后，摆不出来的不算）：都进 ⋯。 */
export function overflowOf(head: readonly HeadId[]): HeadId[] {
  return shownHead(HEAD_IDS.filter((id) => !head.includes(id)));
}

/** 那一项（清单里一定有）。 */
export function headEntry(id: HeadId): HeadEntry {
  const d = HEAD_ENTRIES.find((x) => x.id === id);
  if (!d) throw new Error(`head entry ${id}`);
  return d;
}

/** 那一处叫什么（栏顶 · ⋯ · 命令面板 · 那一页的页头同一个字）。 */
export function destLabel(id: HeadId): string {
  return headEntry(id).label();
}

/** 读栏顶那一排：没存 · 段坏了 · 读失败 ⇒ 缺省那一排；认不得的丢、重复的只留头一个（[`headOf`]）。 */
export async function getTabBarHead(): Promise<HeadId[]> {
  try {
    const seg = ((await loadConfig()) as Record<string, unknown>).tabBar;
    return headOf(seg && typeof seg === "object" && !Array.isArray(seg) ? (seg as Record<string, unknown>).head : undefined);
  } catch (e) {
    console.warn("getTabBarHead failed:", e);
    return [...DEFAULT_HEAD];
  }
}

/** 写栏顶那一排；`null` ＝ 恢复缺省（删掉这个键）。**只动 `tabBar.head` 这一个键**（按键补丁，段里别的键原样留着）。 */
export async function setTabBarHead(ids: readonly HeadId[] | null): Promise<void> {
  await patchConfig([ids === null ? removeAt(["tabBar", "head"]) : setAt(["tabBar", "head"], [...ids])]);
}
