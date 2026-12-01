/**
 * 设置窗「轮换」栏的接线（`rot-mount.ts`）：手势翻成哪条 typed 命令、发给谁（「本机用」⇒ `rotation-plan`；目标 `{strategy}`：改一格当场存成新版；池子卡读 `{pool}`）。
 * 读写都经 `rot-reads.ts`（这里桩住）。会话面板那一处的判据在 `rot-session.vitest.ts`。期望手写。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ChanError } from "../../../src/comms/inward/chan";

const calls: { name: string; req: unknown }[] = [];
const poolReads: unknown[] = [];
const opened: { origin: string; at: unknown }[] = [];
vi.mock("../../../src/frontend/ui/features/files/file-window", () => ({
  openFileWindow: vi.fn(async (origin: string, at: unknown) => {
    opened.push({ origin, at });
    return true;
  }),
}));
const refuse = new Map<string, string>();
vi.mock("../../../src/frontend/ui/features/accounts/rotation/rot-reads", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/accounts/rotation/rot-reads")>()),
  readStrategies: vi.fn(async () => LIST),
  readView: vi.fn(async (_o: string, target: unknown) => {
    // 池子那一形另记（每次重读都带一次，不混进命令先后）。
    if (typeof target === "object" && target !== null && "pool" in target) {
      poolReads.push(target);
      if (shown.poolGate) await shown.poolGate;
      return shown.pool;
    }
    calls.push({ name: "rotation-view", req: target });
    return shown.view;
  }),
}));
vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/ipc/chan-caller")>()),
  callTyped: vi.fn(async (_o: string, name: string, req: unknown) => {
    calls.push({ name, req });
    const code = refuse.get(name);
    if (code) {
      refuse.delete(name);
      throw new ChanError({ layer: "peer", why: "refused", body: new TextEncoder().encode(JSON.stringify({ code, said: `那台说：${code}` })) }, `那台说：${code}`);
    }
    return name === "rotation-settings" ? { rev: "h:9" } : name === "rotation-strategy-add" ? { id: "新的" } : {};
  }),
}));

import { mountRotation } from "../../../src/frontend/ui/features/accounts/rotation/rot-mount";
import { readStrategies } from "../../../src/frontend/ui/features/accounts/rotation/rot-reads";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { recentToasts } from "../../../src/frontend/ui/kit/toast";
import type { RotationStrategiesReply } from "../../../src/frontend/ui/generated/accounts/RotationStrategiesReply";
import type { RotationViewReply } from "../../../src/frontend/ui/generated/accounts/RotationViewReply";
import { PORTS } from "../../../src/frontend/ui/features/ports";
import { installPorts } from "../../../src/frontend/ui/feature-ports";

// 开文件窗口经各窗起步时装的口：照窗口那样装上。
installPorts(PORTS);

const LIST: RotationStrategiesReply = { strategies: [{ id: "按权重轮换", description: "说明", summary: "说明", rev: "h:1", remove: { enabled: false, why: "夹具·新会话在用这份" }, plan: true, tzUnknown: false, hand: false }, { id: "夜里", description: "", summary: "", rev: "h:3", remove: { enabled: true }, plan: false, tzUnknown: false, hand: true }], plan: "按权重轮换", oldScripts: 0 };
const VIEW: RotationViewReply = {
  now: 1,
  nowText: "00:00", title: null,
  strategy: LIST.strategies[0],
  board: { all: [{ key: "close", kind: "percent", label: "夹具·容差", v: 25, num: 25, from: "own", min: 0, max: 100 }], rows: [{ account: "work", row: 0, line: "", hover: "", cells: [{ key: "caps", kind: "daySegments", window: "5h", label: "夹具·上限 5h", v: null, from: "own", segs: [{ from: 0, to: 1440, fromText: "00:00", toText: "24:00", v: 90, text: "夹具·90", tip: "夹具·全天 90" }] }], rules: [], marks: [] }] },
  start: "",
  current: "",
  lineup: [],
  manual: false,
  off: [],
  accounts: [{ account: "work", plate: { color: 0, label: "work", text: "wo" }, meters: [{ key: "5h", label: "5h", used: 99, full: false }, { key: "7d", label: "7d", used: 1, full: false }], kind: "sub", windows: [{ key: "5h", span: 18_000, open: true, used: 99 }, { key: "7d", span: 604_800, open: true, used: 1 }], login: "ok", blocked: { why: "used", text: "后端写的那一句" } }],
  listed: 1,
  decision: null,
  log: [],
  hints: [],
};
/** `poolGate` 有 ⇒ 池子那一问等它放行才回。 */
const shown: { view: RotationViewReply; pool: RotationViewReply; poolGate: Promise<void> | null } = { view: VIEW, pool: { ...VIEW, pool: [] }, poolGate: null };

const settle = async (): Promise<void> => {
  for (let i = 0; i < 6; i++) await Promise.resolve();
};
const btn = (root: HTMLElement, text: string): HTMLButtonElement => [...root.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.trim() === text)!;
/** 读一遍、点开那个号的号牌（按下 ＋ 松开，没拖开）⇒ 编辑小窗。 */
const openCard = async (m: { root: HTMLElement; refresh(): Promise<void> }, account: string): Promise<void> => {
  await m.refresh();
  const c = m.root.querySelector<HTMLElement>(`button[data-account="${account}"]`)!;
  c.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  document.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
  await settle();
};
const editClose = (root: HTMLElement, v: string): void => {
  const input = root.querySelector<HTMLInputElement>('input[aria-label="夹具·容差"]')!;
  input.value = v;
  input.dispatchEvent(new Event("change"));
};

beforeEach(() => {
  calls.length = 0;
  opened.length = 0;
  refuse.clear();
  shown.view = VIEW;
  shown.pool = { ...VIEW, pool: [] };
  shown.poolGate = null;
  poolReads.length = 0;
});

describe("头一趟回包之前", () => {
  it("★ 只出读取中那一句：不画「本机用」那一格（不当「不轮换」）· 不画号牌；目录与池子两问同时发出，读到了才画", async () => {
    let open = (): void => {};
    vi.mocked(readStrategies).mockImplementationOnce(() => new Promise((r) => (open = () => r(LIST))));
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    document.body.replaceChildren(m.root);
    const reading = (): boolean => [...m.root.querySelectorAll("[role=status], [data-intent]")].some((e) => e.textContent?.includes(copyText("kit.state.reading")));
    expect(reading(), "一挂上就是读取中").toBe(true);
    const flying = m.refresh();
    await settle();
    expect(reading(), "目录没回来 ⇒ 仍是读取中").toBe(true);
    expect(m.root.querySelector("[data-rot-plan]"), "没读到不画「本机用」").toBeNull();
    expect(m.root.textContent).not.toContain(copyText("rot.none.label"));
    expect(m.root.querySelector("button[data-account]"), "没读到不画号牌").toBeNull();
    expect(poolReads, "池子那一问不等目录").toEqual([{ pool: null }]);
    open();
    await flying;
    expect(reading(), "读到了 ⇒ 读取中那一句摘掉").toBe(false);
    expect(m.root.querySelector("[data-rot-plan]")).not.toBeNull();
    expect(m.root.querySelector('button[data-account="work"]')).not.toBeNull();
  });

  it("★ 看哪份那一问只等目录、不等池子", async () => {
    let open = (): void => {};
    shown.poolGate = new Promise<void>((r) => (open = r));
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    const flying = m.refresh();
    await settle();
    expect(calls.filter((c) => c.name === "rotation-view").map((c) => c.req), "池子没回来 ⇒ 看哪份照样发").toEqual([{ strategy: "按权重轮换" }]);
    open();
    await flying;
    shown.poolGate = null;
  });

  it("★ 头一趟读不出 ⇒ 红条 ＋［重试］，不画「本机用」那一格", async () => {
    vi.mocked(readStrategies).mockImplementationOnce(async () => {
      throw new Error("夹具·断开");
    });
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    await m.refresh();
    expect(m.root.querySelector("[data-intent=error]")?.textContent).toContain("夹具·断开");
    expect(btn(m.root, copyText("front.act.retry"))).toBeDefined();
    expect(m.root.querySelector("[data-rot-plan]")).toBeNull();
  });
});

describe("设置窗（目标 {strategy}）", () => {
  it("★ 改一格 ⇒ rotation-settings（那个意图 ＋ 文件此刻的版本，不带整份）⇒ 重读文件此刻的", async () => {
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    await m.refresh();
    expect(calls.at(-1)).toEqual({ name: "rotation-view", req: { strategy: "按权重轮换" } });
    editClose(m.root, "40");
    await settle();
    expect(calls.at(-2)).toEqual({ name: "rotation-settings", req: { strategy: "按权重轮换", edit: { set: { key: "close", v: 40 } }, ifRev: "h:1" } });
    expect(calls.at(-1)).toEqual({ name: "rotation-view", req: { strategy: "按权重轮换" } });
  });
});

describe("设置窗：加时段那一行（草稿）", () => {
  /** 设置窗、开 work 的编辑小窗、点「加时段」、「从」填 20:00（交不出：还缺两格）。 */
  const started = async (): Promise<ReturnType<typeof mountRotation>> => {
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    document.body.replaceChildren(m.root);
    await openCard(m, "work");
    await settle();
    btn(m.root, copyText("rot.seg.add")).click();
    const from = m.root.querySelector<HTMLInputElement>('[data-rot-seg="new"] input')!;
    from.value = "20:00";
    from.dispatchEvent(new Event("input"));
    from.dispatchEvent(new Event("change"));
    return m;
  };
  const fresh = (root: HTMLElement): HTMLInputElement[] => [...root.querySelectorAll<HTMLInputElement>('[data-rot-seg="new"] input')];
  const fill = (root: HTMLElement): void => {
    const [, to, v] = fresh(root);
    to.value = "23:00";
    to.dispatchEvent(new Event("change"));
    v.value = "0";
    v.dispatchEvent(new Event("change"));
  };

  it("★ 没填完时来一次重读（推送）⇒ 那一行 · 已打的字 · 焦点都还在、没交；填完交出的是那一段", async () => {
    const m = await started();
    await m.refresh();
    const line = fresh(m.root);
    expect(line.length, "草稿行还在").toBe(3);
    expect(line[0].value).toBe("20:00");
    expect(document.activeElement).toBe(line[0]);
    expect(calls.some((c) => c.name === "rotation-settings")).toBe(false);
    fill(m.root);
    await settle();
    expect(calls.filter((c) => c.name === "rotation-settings").map((c) => c.req)).toEqual([
      { strategy: "按权重轮换", edit: { seg: { key: "caps", window: "5h", row: 0, seg: { from: "20:00", to: "23:00", v: 0 } } }, ifRev: "h:1" },
    ]);
  });

  it("★ 已存的那一段改了一半（没交）来一次重读 ⇒ 那一格字还在、焦点还在", async () => {
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    document.body.replaceChildren(m.root);
    await openCard(m, "work");
    await settle();
    const at = m.root.querySelector<HTMLInputElement>('[data-rot-seg="0"] input')!;
    at.focus();
    at.value = "06:";
    await m.refresh();
    const after = m.root.querySelector<HTMLInputElement>('[data-rot-seg="0"] input')!;
    expect(after.value).toBe("06:");
    expect(after.value).toBe("06:");
    expect(document.activeElement).toBe(after);
  });

  it("★ 交成功 ⇒ 草稿清掉（再重读不再有那一行）", async () => {
    const m = await started();
    fill(m.root);
    await settle();
    await m.refresh();
    expect(fresh(m.root)).toEqual([]);
  });

  it("★ 交出去撞上 stale ⇒ 草稿与已打的字留着、照后端那一句说（不静默丢）", async () => {
    const m = await started();
    refuse.set("rotation-settings", "stale");
    fill(m.root);
    await settle();
    expect(fresh(m.root).map((x) => x.value)).toEqual(["20:00", "23:00", "0"]);
    expect(document.body.textContent).toContain("那台说：stale");
  });
});

describe("设置窗：看哪份 · 新建", () => {
  const pick = (root: HTMLElement, label: string): void => {
    root.querySelector<HTMLButtonElement>(`button[aria-label="${copyText("rot.top.pick")}"]`)!.click();
    [...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].find((e) => e.textContent?.startsWith(label))!.click();
  };

  it("★ 下拉选一份 ⇒ 只换着看（不改这台用哪份）；看的下拉里没有「不轮换」（那是「本机用」的事）", async () => {
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    document.body.replaceChildren(m.root);
    await m.refresh();
    pick(m.root, "夜里");
    await settle();
    expect(calls.at(-1)).toEqual({ name: "rotation-view", req: { strategy: "夜里" } });
    expect(calls.some((c) => c.name === "rotation-plan")).toBe(false);
    m.root.querySelector<HTMLButtonElement>(`button[aria-label="${copyText("rot.top.pick")}"]`)!.click();
    expect([...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].some((e) => e.textContent?.startsWith(copyText("rot.none.label")))).toBe(false);
  });

  it("★「本机用」：值 ＝ 目录的 plan；选一份 ⇒ rotation-plan {那一份}；选「不轮换」⇒ rotation-plan null；「⋯」里没有新会话用 · 所有会话改用", async () => {
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    document.body.replaceChildren(m.root);
    await m.refresh();
    const plan = (): HTMLButtonElement => m.root.querySelector<HTMLButtonElement>(`[data-rot-plan] button[aria-label="${copyText("rot.plan.label")}"]`)!;
    expect(plan().textContent).toContain("按权重轮换");
    const choose = (label: string): void => {
      plan().click();
      [...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].find((e) => e.textContent?.startsWith(label))!.click();
    };
    choose("夜里");
    await settle();
    choose(copyText("rot.none.label"));
    await settle();
    expect(calls.filter((c) => c.name === "rotation-plan").map((c) => c.req)).toEqual([{ strategy: "夜里" }, { strategy: null }]);
    m.root.querySelector<HTMLButtonElement>(`button[aria-label="${copyText("rot.more.label")}"]`)!.click();
    const items = [...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].map((e) => e.textContent);
    expect(items, "复制 · 改名 · 删除 · 新建 · 添加，只这五项").toHaveLength(5);
  });

  it("★ 池子卡：读 rotation-view {pool}；每号一行（号牌 · 上面几条 · 几点满 · 几点重置的字照摆）；没有行 ⇒ 不画；这台那份改过了 ⇒ 一条提示 ＋［载入新版］⇒ rotation-plan 同一份", async () => {
    shown.pool = {
      ...VIEW,
      nowText: "13:27",
      title: "夹具·Claude · 2 条会话",
      hints: [{ hint: { k: "newer" }, tone: "plain", text: "夹具·改过了那一句" }],
      pool: [
        { account: "work", plate: { color: 0, label: "work", text: "wo" }, sessions: [{ sid: "s1", title: "夹具·修中转那条", account: "work" }], fullAt: "夹具·17:40 满", resetsAt: "夹具·18:00" },
        { account: "team", plate: { color: 2, label: "team", text: "te" }, sessions: [], fullAt: "夹具·推演内不满", resetsAt: "夹具·说不清" },
      ],
    };
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    document.body.replaceChildren(m.root);
    await m.refresh();
    expect(poolReads.at(-1), "家不由界面写：交 null ＝ 这台缺省那一家").toEqual({ pool: null });
    expect(m.root.querySelector("[data-rot-pool]")?.textContent, "卡头照后端写的那一句").toContain("夹具·Claude · 2 条会话");
    const rows = [...m.root.querySelectorAll<HTMLElement>("[data-rot-pool] [data-rot-pool-row]")];
    expect(rows.map((r) => r.dataset.rotPoolRow)).toEqual(["work", "team"]);
    expect([...rows[0].querySelectorAll("td")].map((t) => t.textContent)).toEqual(["wo", "夹具·修中转那条", "夹具·17:40 满", "夹具·18:00"]);
    expect([...rows[1].querySelectorAll("td")].slice(2).map((t) => t.textContent)).toEqual(["夹具·推演内不满", "夹具·说不清"]);
    expect(m.root.textContent).toContain("夹具·改过了那一句");
    btn(m.root, copyText("rot.hint.loadNew")).click();
    await settle();
    expect(calls.filter((c) => c.name === "rotation-plan").map((c) => c.req)).toEqual([{ strategy: "按权重轮换" }]);
    shown.pool = { ...VIEW, pool: [] };
    await m.refresh();
    expect(m.root.querySelector("[data-rot-pool]"), "这台不轮换 ⇒ 不画池子卡").toBeNull();
  });

  it("★ 新建策略 ⇒ 问名字 ⇒ rotation-strategy-add 只带名字（照编辑器那一份建是后端的）⇒ 接着看新建的那一份", async () => {
    const asked: (string | undefined)[] = [];
    const m = mountRotation({ origin: "<local>", machine: "夹具机", ask: async (_t, _i, note) => (asked.push(note), "新的") });
    document.body.replaceChildren(m.root);
    await m.refresh();
    // 那台建好之后目录里就有它（这里的目录桩照加一份）。
    LIST.strategies.push({ ...LIST.strategies[1], id: "新的", plan: false });
    m.root.querySelector<HTMLButtonElement>(`button[aria-label="${copyText("rot.more.label")}"]`)!.click();
    [...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].find((e) => e.textContent === copyText("rot.more.create"))!.click();
    await settle();
    await settle();
    expect(asked).toEqual([copyText("rot.ask.createNote")]);
    expect(calls.find((c) => c.name === "rotation-strategy-add")?.req).toEqual({ name: "新的" });
    expect(calls.filter((c) => c.name === "rotation-view").at(-1)?.req, "接着看新建的那一份").toEqual({ strategy: "新的" });
    LIST.strategies.pop();
  });

  // 两处写跟别的写同一个结局（统一写口 `ipc/write.ts`）：没成 ⇒ 失败 toast（标题是那一项的字）；撞上别处改过 ⇒ 还重读一次；别的失败不重读。
  const more = (root: HTMLElement, label: string): void => {
    root.querySelector<HTMLButtonElement>(`button[aria-label="${copyText("rot.more.label")}"]`)!.click();
    [...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].find((e) => e.textContent === label)!.click();
  };
  for (const [what, cmd, label] of [
    ["create", "rotation-strategy-add", () => copyText("rot.more.create")],
  ] as const) {
    for (const [code, reread] of [["stale", true], ["boom", false]] as const) {
      it(`★「${what}」撞上 ${code} ⇒ 失败 toast${reread ? "、重读一次" : "、不重读"}`, async () => {
        const m = mountRotation({ origin: "<local>", machine: "夹具机", ask: async () => "新的" });
        document.body.replaceChildren(m.root);
        await m.refresh();
        calls.length = 0;
        refuse.set(cmd, code);
        more(m.root, label());
        await settle();
        await settle();
        expect(calls.map((c) => c.name)).toEqual(reread ? [cmd, "rotation-view"] : [cmd]);
        // 同一句的 toast 会并进前面那条（计数），不一定排在最前 ⇒ 只问有没有。
        expect(recentToasts().some((t) => t.level === "error" && t.title.includes(`那台说：${code}`)), "失败 toast 照后端那一句说").toBe(true);
      });
    }
  }
});

describe("提示里的按钮", () => {
  const withHints = (over: Partial<RotationViewReply> = {}): RotationViewReply => ({
    ...VIEW,
    strategy: { ...LIST.strategies[0], rev: "h:2" },
    hints: [
      { hint: { k: "newer" }, tone: "plain", text: "夹具·改过了那一句" },
      { hint: { k: "older", n: 2 }, tone: "plain", text: "夹具·2 个会话那一句" },
      { hint: { k: "tzUnknown", zone: "Asia/Shanghai" }, tone: "need", text: "时区不明" },
      {
        hint: { k: "strategyError", error: { msg: "坏了" } },
        tone: "fail",
        text: "夹具·出错那一句",
        acts: [
          { does: { k: "rewrite" }, label: "夹具·重写" },
          { does: { k: "code", path: "/夹具/strategies/按权重轮换.rhai" }, label: "夹具·看代码" },
        ],
      },
    ],
    ...over,
  });

  it("★ 照编辑器重写 ⇒ rotation-strategy-rewrite（那一份 ＋ 文件此刻的版本，别的不带）⇒ 重读此刻的", async () => {
    shown.view = withHints();
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    await m.refresh();
    calls.length = 0;
    btn(m.root, "夹具·重写").click();
    await settle();
    expect(calls.map((c) => c.name)).toEqual(["rotation-strategy-rewrite", "rotation-view"]);
    expect(calls[0].req).toEqual({ id: "按权重轮换", ifRev: "h:2" });
  });

  it("★ 编辑小窗底行「全部载入新版」⇒ rotation-plan 同一份（这台载入那份此刻的版本）", async () => {
    shown.view = withHints();
    const page = mountRotation({ origin: "<local>", machine: "夹具机" });
    await openCard(page, "work");
    await settle();
    btn(page.root, copyText("rot.hint.loadAll")).click();
    await settle();
    expect(calls.find((c) => c.name === "rotation-plan")?.req).toEqual({ strategy: "按权重轮换" });
  });

  it("★ 设时区 ⇒ rotation-strategy-tz（设成后端给的那个、带文件此刻的版本）；看代码 ⇒ 照「在文件窗口打开」那一路开那份文件", async () => {
    shown.view = withHints();
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    await m.refresh();
    btn(m.root, copyText("rot.hint.setTz")).click();
    await settle();
    expect(calls.find((c) => c.name === "rotation-strategy-tz")?.req).toEqual({ id: "按权重轮换", tz: "Asia/Shanghai", ifRev: "h:2" });
    btn(m.root, "夹具·看代码").click();
    await settle();
    expect(opened).toEqual([{ origin: "<local>", at: { revealFile: "/夹具/strategies/按权重轮换.rhai" } }]);
  });

  it("★ 写撞上 stale ⇒ 不自己造提示（照后端那一句出失败 toast，见草稿那组），重读此刻的", async () => {
    const m = mountRotation({ origin: "<local>", machine: "夹具机" });
    await m.refresh();
    calls.length = 0;
    refuse.set("rotation-settings", "stale");
    editClose(m.root, "30");
    await settle();
    expect(calls.map((c) => c.name)).toEqual(["rotation-settings", "rotation-view"]);
    expect(m.root.querySelector('[data-rot-hint="newer"]')).toBeNull();
  });
});
