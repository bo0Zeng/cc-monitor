/**
 * 落盘契约（`tabBar` 段）的判据 —— 这扇窗自己的看法：收着的组；旧键 `hiddenOpen` 起来时换进 `collapsed` 那一步（5.4.0 删）也在这里。
 * 组 · 固定 · 栏上的先后是后端的数据（`group-book.ts` 读回来的 `bar`），不在这个段里。
 *
 * # 🔴 反空真：绿从哪来
 *
 * 每一格都是**相等断言**（对一个写出来的期望值），不是「没抛异常就绿」。`③` 先证明「清洗真的在清」——否则下面几格可以靠一个恒等清洗函数全绿。
 *
 * # 🔴 那条承重不变量：**不写没别人的键**
 *
 * 段里还有别的键（`head` 归栏顶那一排）。任何一侧整段覆盖 ⇒ 别的当场被清空，而且是**静默**的（下次启动才看得见）。
 * `⑤` 钉「交出去的补丁只有自己那一格」，写的那一格就是读的那一格。
 * 补丁落到盘上段里别的键留不留，是 Rust 写口的事（金样 `config-patch.golden.json`，`config_tests.rs` 判）。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

// config 写只交补丁；替身记下交出去的补丁（`sentEdits()`），不应用。
vi.mock("../../../src/frontend/ui/config", async (orig) => (await import("./config-patch-fake")).mockedConfigModule(orig));

import { loadConfig } from "../../../src/frontend/ui/config";
import { sentEdits } from "./config-patch-fake";
import {
  sanitizeCollapsed,
  getCollapsed,
  setCollapsed,
  collapsedAtStart,
  upgradeHiddenOpen,
  getLegacyHiddenOpen,
  COLLAPSED_CAP,
} from "../../../src/frontend/ui/features/sessions/tab-bar-state";

const mockLoad = vi.mocked(loadConfig);

describe("③ 量具自检：`sanitizeCollapsed` 真的在清", () => {
  it("非字符串 · 空白 · 重复各被清掉一种，且上界恰好在 `COLLAPSED_CAP`", () => {
    expect(sanitizeCollapsed(["g1", 7, "  ", "g1", " g2 "])).toEqual(["g1", "g2"]);
    expect(sanitizeCollapsed("不是数组")).toEqual([]);
    const many = Array.from({ length: COLLAPSED_CAP + 5 }, (_, i) => `g${i}`);
    expect(sanitizeCollapsed(many)).toEqual(many.slice(0, COLLAPSED_CAP));
  });
});

describe("④ 读收着的组：坏配置不许阻断启动", () => {
  beforeEach(() => vi.clearAllMocks());
  it("`loadConfig` 抛了 ⇒ 当没有（`null`，缺省照 `collapsedAtStart`），不往外抛", async () => {
    mockLoad.mockRejectedValueOnce(new Error("坏了"));
    await expect(getCollapsed()).resolves.toBeNull();
  });
  it("段不是对象 ⇒ 当没有；不是数组 ⇒ 空表；读回来的照清洗", async () => {
    mockLoad.mockResolvedValueOnce({ tabBar: "坏" } as never);
    await expect(getCollapsed()).resolves.toBeNull();
    mockLoad.mockResolvedValueOnce({ tabBar: { collapsed: "坏" } } as never);
    await expect(getCollapsed()).resolves.toEqual([]);
    mockLoad.mockResolvedValueOnce({ tabBar: { collapsed: ["g1", "g1", 3] } } as never);
    await expect(getCollapsed()).resolves.toEqual(["g1"]);
  });
});

describe("⑤ 🔴 只交自己那一格 —— 段里别的键 · 段外的键都不在补丁里", () => {
  beforeEach(() => vi.clearAllMocks());

  it("写两趟，每一趟只交 `tabBar.collapsed` 一格，值逐字对得上（写进去的也过一遍清洗）", async () => {
    await setCollapsed(["g1"]);
    await setCollapsed(["g2", "g2", " g3 "]);
    expect(sentEdits(), "🔴 有一趟交了整段 ⇒ 别的键被冲掉").toEqual([
      { op: "set", path: ["tabBar", "collapsed"], value: ["g1"] },
      { op: "set", path: ["tabBar", "collapsed"], value: ["g2", "g3"] },
    ]);
  });

  it("写的那一格就是读的那一格：照补丁的路径摆回盘上，读回来是同一份", async () => {
    await setCollapsed(["g2", "g3"]);
    expect(sentEdits().map((e) => e.path)).toEqual([["tabBar", "collapsed"]]);
    mockLoad.mockResolvedValue({ tabBar: { head: ["new"], collapsed: ["g2", "g3"] } } as never);
    await expect(getCollapsed()).resolves.toEqual(["g2", "g3"]);
  });
});

describe("⑥ 旧键 `tabBar.hiddenOpen` 起来时换进 `collapsed`（5.4.0 删这一组）", () => {
  beforeEach(() => vi.clearAllMocks());
  const HID = "隐藏组那个id";

  it("四种起点：旧键 true ⇒ 不收、写回；旧键 false ⇒ 收、写回；都没有 ⇒ 缺省收着、不写；有 collapsed 没旧键 ⇒ 照盘、不写", () => {
    expect(collapsedAtStart(["g1"], true, HID)).toEqual({ collapsed: ["g1"], upgrade: true });
    expect(collapsedAtStart(["g1", HID], true, HID)).toEqual({ collapsed: ["g1"], upgrade: true });
    expect(collapsedAtStart(null, false, HID)).toEqual({ collapsed: [HID], upgrade: true });
    expect(collapsedAtStart(null, undefined, HID)).toEqual({ collapsed: [HID], upgrade: false });
    expect(collapsedAtStart(["g1"], undefined, HID)).toEqual({ collapsed: ["g1"], upgrade: false });
  });

  it("写回那一下是一次补丁：设 `collapsed` ＋ 删旧键", async () => {
    await upgradeHiddenOpen(["g1", HID]);
    expect(sentEdits()).toEqual([
      { op: "set", path: ["tabBar", "collapsed"], value: ["g1", HID] },
      { op: "remove", path: ["tabBar", "hiddenOpen"] },
    ]);
  });

  it("读口只读：旧键没有 ⇒ `undefined`；有 ⇒ 只认 `true` 是展开着；`collapsed` 没有这个键 ⇒ `null`", async () => {
    mockLoad.mockResolvedValue({ tabBar: { head: [] } } as never);
    await expect(getLegacyHiddenOpen()).resolves.toBeUndefined();
    await expect(getCollapsed()).resolves.toBeNull();
    mockLoad.mockResolvedValue({ tabBar: { hiddenOpen: "坏" } } as never);
    await expect(getLegacyHiddenOpen()).resolves.toBe(false);
    mockLoad.mockResolvedValue({ tabBar: { hiddenOpen: true } } as never);
    await expect(getLegacyHiddenOpen()).resolves.toBe(true);
    expect(sentEdits(), "读不写盘").toEqual([]);
  });
});
