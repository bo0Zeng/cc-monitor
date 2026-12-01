/**
 * **配置落盘失败要出声**（E §3.3 吞错普查：分组 / 固定 / 顺序 / 行为设置 / 快捷键 落盘失败只打 console）。
 *
 * 守的要求（住址）：`INVARIANTS §12`「**关键失败必须** …… 状态栏 toast 红色 3-5s 提示」。
 * ⚠ 与「先改内存再落盘，落盘失败只记日志」相反 —— 按 §12 改成出声
 *（后果是「重启后分组 / 固定 / 顺序没了」，正是用户看不见的那一类损失）；那句由 DD2 改写。
 *
 * 形状：每一处写者注入一次失败 ⇒ toast **恰好一条**、标题 == 文案表里那句（期望从表里取 —— 表是对外文案的唯一来源，
 * 这里要钉的是「出了、出的是这一句」，不是那句话本身怎么写）。反面对照：写成功 ⇒ 零条。
 * 历史浏览器的星标 / 改名 / 隐藏三处在 `tests/frontend/ui/views/history-actions.vitest.ts`（那边有现成的行替身）。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

const fail = vi.hoisted(() => ({ on: true }));
const boom = async (): Promise<void> => {
  if (fail.on) throw new Error("盘写不进去");
};

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: class {} }));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(), listen: vi.fn(async () => () => {}) }));
vi.mock("../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn(), failToast: vi.fn() }));
// 写这台 `config.json` 的写者各自被替掉；分组 · 固定交给组的账（各台后端），失败注入在账的替身上（`failingBook`）。
vi.mock("../../../src/frontend/ui/config", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  patchConfig: vi.fn(() => boom()),
}));
vi.mock("../../../src/frontend/ui/features/sessions/tab-bar-state", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  setCollapsed: vi.fn(() => boom()),
  setTabOrder: vi.fn(() => boom()),
}));
vi.mock("../../../src/frontend/ui/behavior", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  setBehavior: vi.fn(() => boom()),
}));
vi.mock("../../../src/frontend/ui/keybindings/store", () => ({ setKeybindings: vi.fn(() => boom()) }));
vi.mock("../../../src/frontend/ui/keybindings/registry", () => ({
  dispatcher: { exportOverrides: () => ({}) },
  KeybindingDispatcher: class {},
}));

import { failToast } from "../../../src/frontend/ui/kit/toast";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { TabBarPrefs } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import { GroupBook } from "../../../src/frontend/ui/features/sessions/group-book";
import { KeybindingsEditor } from "../../../src/frontend/ui/keybindings/editor";

const toast = vi.mocked(failToast);

function prefs(): TabBarPrefs {
  const store = { orderedIds: [], tabs: new Map() };
  const host = { refreshTabBar: () => {} };
  return new TabBarPrefs(store as never, host as never);
}

/** 组的账的替身：写一律照 `fail.on` 失败（读回一份空账）。 */
function failingBook(): GroupBook {
  const empty = { groups: [], pinned: [], machines: [], bar: [] };
  return new GroupBook(async (_origin, cmd) => {
    if (cmd === "groups-read") return empty as never;
    await boom();
    return (cmd === "groups-write" ? { is: "sent", id: "g", missed: [] } : { entry: {}, prev: null }) as never;
  }, 60_000);
}

/** 栏里一个 tab 在组 `g` 里（组员在本机）—— 解散它就是一次分组写，固定它就是一次固定写。 */
function groupedPrefs(): TabBarPrefs {
  const store = { orderedIds: ["s"], tabs: new Map([["s", { sessionId: "s", origin: "<local>", group: "g", pinned: false }]]) };
  const p = new TabBarPrefs(store as never, { refreshTabBar: () => {} } as never);
  p.attachBook(failingBook());
  p.collections = [{ id: "g", name: "n", counts: [] }];
  p.pinnedLoaded = true;
  return p;
}

const CASES: readonly { name: string; run: () => Promise<unknown>; head: string }[] = [
  { name: "分组", run: () => groupedPrefs().dissolveGroup("g"), head: copyText("tabBar.persist.collectionsFailed") },
  { name: "固定", run: () => groupedPrefs().setPinnedMany(["s"], true), head: copyText("tabBar.persist.pinnedFailed") },
  { name: "收着的组", run: () => prefs().setCollapsed(["g"], true), head: copyText("tabBar.persist.collectionsFailed") },
  {
    name: "快捷键",
    run: () =>
      // 改之前那份覆盖表里有一条、替身分派器此刻是空的 ⇒ 这一下删了那一条，要落一次盘。
      (Object.create(KeybindingsEditor.prototype) as { persist(before: Record<string, string | null>): Promise<void> }).persist({ "tab.next": "KeyQ" }),
    head: copyText("keybindings.persist.failed"),
  },
];

describe("CFG1 J8 · 配置落盘失败出声", () => {
  beforeEach(() => {
    toast.mockClear();
    vi.spyOn(console, "warn").mockImplementation(() => {});
  });

  for (const c of CASES) {
    it(`${c.name}：写失败 ⇒ 恰好一条失败 toast、标题是表里那句、那次失败交给它（带详情的换成那一句）；写成功 ⇒ 零条`, async () => {
      fail.on = true;
      await c.run();
      expect(toast.mock.calls.map((a) => a[0])).toEqual([c.head]);
      expect(String(toast.mock.calls[0]![1])).toContain("盘写不进去");
      toast.mockClear();
      fail.on = false;
      await c.run();
      expect(toast).not.toHaveBeenCalled();
    });
  }
});
