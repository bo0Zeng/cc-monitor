/**
 * 卡上译文那一格（`features/translate`）：四态各一个样子；「看原文 / 看译文」切换只换那一块；推送换格只动那几块；
 * 视口里的段 300 ms 内只交一次 `translate-want`、带的正是看着的那几段；会话头那一颗照开没开画。收发换替身，钟用假的。
 * 那四条命令问哪台只照信封（`callTyped` 的头一个参数），入参不另带 `machine`（cmd-wire 那几个入参 `deny_unknown_fields`）。
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("../../../src/frontend/ui/features/plan/plan-reads", () => ({ fetchMsgRefs: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(() => Promise.resolve()), listen: vi.fn(() => Promise.resolve(() => {})) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn().mockResolvedValue(undefined) }));
const callTyped = vi.fn();
vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (orig) => ({ ...(await orig<object>()), budgetWithin: () => 0, callTyped: (...a: unknown[]) => callTyped(...a) }));
import { copyText } from "../../../src/frontend/ui/copy-table";
import { compose, tailOf } from "../../../src/frontend/ui/features/translate/translate-cell";
import { REAL_IO, TranslateDesk, WANT_QUIET_MS, type TranslateIo } from "../../../src/frontend/ui/features/translate/translate-wiring";
import { langRow } from "../../../src/frontend/ui/features/translate/lang-row";
import { onProse, type ProseSlot } from "../../../src/frontend/ui/features/sessions/record/prose-cells";
import { renderMessage, type LineRecord, type RenderContext } from "../../../src/frontend/ui/features/sessions/record/cards";
import { askRefs, wirePlanRefs, __refsSettledForTests } from "../../../src/frontend/ui/features/plan/plan-refs";
import { fetchMsgRefs } from "../../../src/frontend/ui/features/plan/plan-reads";
import { WALL_CEILING_MS } from "../../test-support/wall-ceiling";

// 认编号那一格照各窗接线登上（plan 登进卡上的格口）。
wirePlanRefs();

type AnyDoc = { blocks: unknown[]; segs: number[] };

const p = (t: string): unknown => ({ t: "p", k: [t] });
const docOf = (...texts: string[]): AnyDoc => ({ blocks: texts.map(p), segs: [] });
const ready = (text: string): unknown => ({ t: "ready", alt: { t: "prose", blocks: [p(text)] } });
const cell = (id: string, state: unknown): unknown => ({ id, at: { t: "prose", b: 0, s: 0 }, state });

/** 一块正文的替身：记下每次换上的树与段尾。 */
function slot(id: string, cells: unknown[] = [], text = "Hello."): ProseSlot & { shown: { doc: AnyDoc; tail?: HTMLElement }[] } {
  const el = document.createElement("div");
  document.body.append(el);
  const shown: { doc: AnyDoc; tail?: HTMLElement }[] = [];
  return {
    origin: "<local>",
    sid: "s",
    recordId: id,
    block: 0,
    doc: docOf(text),
    cells: cells.length ? [{ plugin: "translate", cells }] : [],
    el,
    show(doc: AnyDoc, tail?: HTMLElement) {
      shown.push({ doc, tail });
    },
    shown,
  } as never;
}

describe("compose · tailOf：四态", () => {
  const doc = docOf("Hello.") as never;
  it("ready ⇒ 换成译文、段尾「看原文」；切到原文 ⇒ 原文、段尾「看译文」", () => {
    const c = compose(doc, () => ready("你好。") as never, false);
    expect(c.ready).toBe(true);
    expect((c.doc as unknown as AnyDoc).blocks).toEqual([p("你好。")]);
    expect(tailOf(c, false, () => {})?.textContent).toBe(copyText("translate.cell.original"));
    const o = compose(doc, () => ready("你好。") as never, true);
    expect(o.doc).toBe(doc);
    expect(tailOf(o, true, () => {})?.textContent).toBe(copyText("translate.cell.translated"));
  });
  it("pending ⇒ 原文、段尾照摆后端那一句；failed ⇒ 原文、段尾照摆后端那一句（标警示）；在译排在没译成前头；same · 没有 ⇒ 原文、没段尾", () => {
    const pend = compose(doc, () => ({ t: "pending", note: "note-p" }) as never, false);
    expect(pend.doc).toBe(doc);
    expect(tailOf(pend, false, () => {})?.textContent).toBe("note-p");
    const failed = { t: "failed", said: { code: "quota", said: "why-x", detail: "" }, note: "note-f" };
    const fail = tailOf(compose(doc, () => failed as never, false), false, () => {});
    expect(fail?.textContent).toBe("note-f");
    expect(fail?.dataset.tone).toBe("warn");
    const two = { blocks: [p("A."), p("B.")], segs: [1] } as never;
    const mixed = compose(two, (s) => (s === 0 ? failed : { t: "pending", note: "note-p" }) as never, false);
    expect(tailOf(mixed, false, () => {})?.textContent).toBe("note-p");
    expect(mixed.warn).toBe(false);
    expect(tailOf(compose(doc, () => ({ t: "same" }) as never, false), false, () => {})).toBeUndefined();
    expect(tailOf(compose(doc, () => undefined, false), false, () => {})).toBeUndefined();
  });
});

describe("TranslateDesk", () => {
  let wants: { units: unknown[] }[];
  let io: TranslateIo;
  let seen: (() => void)[];
  let heads: number;

  beforeEach(() => {
    vi.useFakeTimers();
    wants = [];
    seen = [];
    heads = 0;
    io = {
      want: async (_o, _s, units) => {
        wants.push({ units });
        return { on: true, lang: "zh", cells: [] } as never;
      },
      set: async (_o, _s, on) => ({ on, lang: "zh", cells: [] }) as never,
    };
  });
  afterEach(() => vi.useRealTimers());

  const desk = (): TranslateDesk => new TranslateDesk(io, () => (heads += 1), (_el, cb) => seen.push(cb));

  it("行上带着存好的译文 ⇒ 建卡那一下就换上，不等问", () => {
    const d = desk();
    const a = slot("r1", [cell("r1", ready("你好。"))]);
    d.prose(a);
    expect(a.shown.at(-1)?.doc.blocks).toEqual([p("你好。")]);
  });

  it("点「原文」只换那一块；再点换回", () => {
    const d = desk();
    const a = slot("r1", [cell("r1", ready("你好。"))]);
    const b = slot("r2", [cell("r2", ready("再见。"))], "Bye.");
    d.prose(a);
    d.prose(b);
    const bCount = b.shown.length;
    a.shown.at(-1)?.tail?.click();
    expect(a.shown.at(-1)?.doc.blocks).toEqual([p("Hello.")]);
    expect(b.shown.length, "别的块不动").toBe(bCount);
    a.shown.at(-1)?.tail?.click();
    expect(a.shown.at(-1)?.doc.blocks).toEqual([p("你好。")]);
  });

  it("推送的体只换那几块的样子", () => {
    const d = desk();
    const a = slot("r1", [cell("r1", { t: "pending", note: "note-p" })]);
    d.prose(a);
    d.apply("<local>", "s", { on: true, lang: "zh", cells: [cell("r1", ready("你好。"))] } as never);
    expect(a.shown.at(-1)?.doc.blocks).toEqual([p("你好。")]);
  });

  it("露出来的段 300 ms 内只交一次 want，带的正是看着的那几段", async () => {
    const d = desk();
    const a = slot("r1");
    const b = slot("r2");
    const c = slot("r3");
    d.prose(a);
    d.prose(b);
    d.prose(c);
    seen[0]();
    vi.advanceTimersByTime(WANT_QUIET_MS - 1);
    seen[1]();
    vi.advanceTimersByTime(WANT_QUIET_MS - 1);
    expect(wants.length).toBe(0);
    vi.advanceTimersByTime(1);
    await vi.runAllTimersAsync();
    expect(wants.length).toBe(1);
    expect(wants[0].units).toEqual([
      { id: "r1", at: { t: "prose", b: 0, s: 0 } },
      { id: "r2", at: { t: "prose", b: 0, s: 0 } },
    ]);
  });

  it("会话头一直在重画（别的会话在变）⇒ 头一次问开没开不被往后推", async () => {
    const d = desk();
    const tab = { origin: "<local>", sessionId: "s" } as never;
    d.head(tab);
    // 每 200 ms 重画一次，到 400 ms：头一回画起 300 ms 那一刻就该问了。
    for (let i = 0; i < 2; i++) {
      vi.advanceTimersByTime(WANT_QUIET_MS - 100);
      d.head(tab);
    }
    expect(wants.length, "头一回画起 WANT_QUIET_MS 就该问了，不随每次重画重新计时").toBe(1);
  });

  it("「译」关着 ⇒ 卡上照原文、不带段尾；会话头那一颗照开没开画", async () => {
    const d = desk();
    const a = slot("r1");
    d.prose(a);
    d.apply("<local>", "s", { on: false, lang: "zh", cells: [] } as never);
    expect(a.shown.at(-1)?.tail).toBeUndefined();
    const tab = { origin: "<local>", sessionId: "s" } as never;
    expect(d.head(tab).getAttribute("aria-pressed")).toBe("false");
    d.apply("<local>", "s", { on: true, lang: "zh", cells: [] } as never);
    expect(heads).toBeGreaterThan(0);
    expect(d.head(tab).getAttribute("aria-pressed")).toBe("true");
  });
});

describe("卡上那一块：译文与计划格引用各摆各的", () => {
  const slots: ProseSlot[] = [];
  onProse((s) => slots.push(s));
  const ctx = (): RenderContext => ({
    parentPath: "/p/s.jsonl",
    origin: "devbox",
    toolUseNames: new Map(),
    toolUseElements: new Map(),
    pendingToolResults: new Map(),
  });

  it("引用回来晚于译文 ⇒ 译文与段尾不被盖掉；切回原文 ⇒ 摆标过引用的那一棵", async () => {
    slots.length = 0;
    const doc = { blocks: [p("see cell-x")], segs: [] };
    const marked = { blocks: [{ t: "p", k: ["see ", { t: "ref", x: "cell-x", ids: ["cell-x"], label: "label-x" }] }], segs: [] };
    (fetchMsgRefs as unknown as ReturnType<typeof vi.fn>).mockResolvedValueOnce({ workspace: "/w", slice: "s", refs: [], docs: [marked] });
    const rec = { agent: "claude", t: "reply", id: "a", at: "2026-01-01T00:00:00.000Z", blocks: [{ type: "prose", doc, more: "" }], autoReply: false, draw: "card", human: false };
    const r = renderMessage(rec as never as LineRecord, ctx(), undefined, { sid: "sid-1", cells: [] });
    if (r.kind !== "card") throw new Error(r.kind);
    const slot = slots.at(-1)!;
    const tail = document.createElement("button");
    tail.textContent = "tail-x";
    slot.show({ blocks: [p("译-x")], segs: [] } as never, tail);
    askRefs(r.element, "devbox", "sid-1");
    await __refsSettledForTests();
    const block = r.element.querySelector(".block-text")!;
    expect(block.textContent).toContain("译-x");
    expect(block.textContent).toContain("tail-x");
    slot.show(slot.doc);
    expect(block.textContent).toContain("label-x");
    expect(block.textContent).not.toContain("tail-x");
  });
});

describe("translate 只照信封", () => {
  /** 最近一次那条命令：台 · 入参。 */
  const lastCall = (cmd: string): [unknown, unknown] => {
    const hit = callTyped.mock.calls.filter((c) => c[1] === cmd).at(-1);
    expect(hit, `发过 ${cmd}`).toBeDefined();
    return [hit![0], hit![2]];
  };
  beforeEach(() => {
    callTyped.mockReset();
    callTyped.mockResolvedValue({ lang: "zh", choices: [{ lang: "zh", label: "夹具·中" }, { lang: "en", label: "夹具·英" }] });
  });

  it("translate-want · translate-set：台在信封，入参只有 sid 与那一格", async () => {
    const units = [{ id: "r1", at: { t: "prose", b: 0, s: 0 } }] as never;
    await REAL_IO.want("devbox", "s1", units);
    await REAL_IO.set("devbox", "s1", true);
    expect(lastCall("translate-want")).toEqual(["devbox", { sid: "s1", units }]);
    expect(lastCall("translate-set")).toEqual(["devbox", { sid: "s1", on: true }]);
  });

  it("translate-lang-read · translate-lang-set：台在信封，读的入参是空的、写的只带 lang", async () => {
    const { row, load } = langRow("devbox");
    document.body.replaceChildren(row);
    load();
    expect(lastCall("translate-lang-read")).toEqual(["devbox", {}]);
    const pick = row.querySelector<HTMLButtonElement>("button[aria-haspopup=listbox]")!;
    await vi.waitFor(() => expect(pick.disabled).toBe(false), { timeout: WALL_CEILING_MS });
    pick.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(lastCall("translate-lang-set")).toEqual(["devbox", { lang: "en" }]);
  });
});
