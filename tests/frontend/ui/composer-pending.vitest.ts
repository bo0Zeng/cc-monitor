/**
 * 输入框照待发成品画（`composer.ts` ＋ `outbox.ts`）：那一排照本机后端那张桌子写好的成品行；结局照成品里那一条（一条只说一次）。
 * 怎么判（送进没有 · 撤问不问 · 那一行怎么说）在后端（`outbox_desk_tests.rs`），这里只钉输入框接的那一层。
 * 本机后端换成假桌子（命令记下来、成品由判据推，照生成的类型），读名单换成假的，脸取金样。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Composer, type ComposerReads } from "../../../src/frontend/ui/features/sessions/record/composer";
import { Outbox } from "../../../src/frontend/ui/features/sessions/record/outbox";
import type { OutboxIo, OutboxMoved, QueueMoved } from "../../../src/frontend/ui/features/sessions/record/session-queue";
import type { AttachIo } from "../../../src/frontend/ui/features/sessions/record/attach-draft";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { OutboxEnd } from "../../../src/frontend/ui/generated/sessions/OutboxEnd";
import type { OutboxAckReq } from "../../../src/frontend/ui/generated/sessions/OutboxAckReq";
import type { OutboxAdoptReq } from "../../../src/frontend/ui/generated/sessions/OutboxAdoptReq";
import type { OutboxListedReq } from "../../../src/frontend/ui/generated/sessions/OutboxListedReq";
import type { OutboxSayReq } from "../../../src/frontend/ui/generated/sessions/OutboxSayReq";
import type { OutboxWithdrawReq } from "../../../src/frontend/ui/generated/sessions/OutboxWithdrawReq";
import type { OutboxNote } from "../../../src/frontend/ui/generated/sessions/OutboxNote";
import type { OutboxRow } from "../../../src/frontend/ui/generated/sessions/OutboxRow";
import type { OutboxShown } from "../../../src/frontend/ui/generated/sessions/OutboxShown";
import type { OutboxWithdrawn } from "../../../src/frontend/ui/generated/sessions/OutboxWithdrawn";
import type { QueueList } from "../../../src/frontend/ui/generated/sessions/QueueList";
import { ChanError } from "../../../src/comms/inward/chan";
import { liveFace } from "../../test-support/session-faces";
import { LS_KEYS } from "../../../src/frontend/ui/local-storage";

const flush = async (): Promise<void> => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

const shownOf = (sid: string, more: Partial<OutboxShown> = {}): OutboxShown => ({ machine: "devbox", sid, rows: [], landed: [], editHeld: [], editUnclear: [], ends: [], ...more });
const row = (id: string, text: string, more: Partial<OutboxRow> = {}): OutboxRow => ({ id, text, said: "confirming", tone: "plain", withdrawable: true, ...more });

/** 假桌子：命令记下来、各回缺省；成品由判据推。 */
function fakeDesk() {
  let on: (m: OutboxMoved) => void = () => {};
  let n = 0;
  const io = {
    say: vi.fn(async (_r: OutboxSayReq): Promise<OutboxEnd> => new Promise<OutboxEnd>(() => {})),
    withdraw: vi.fn(async (_r: OutboxWithdrawReq): Promise<OutboxWithdrawn> => ({ at: "ignored" })),
    listed: vi.fn(async (_r: OutboxListedReq) => null),
    ack: vi.fn(async (_r: OutboxAckReq) => null),
    view: vi.fn(async (r: { machine: string; sid: string }) => shownOf(r.sid)),
    adopt: vi.fn(async (_r: OutboxAdoptReq) => ({ took: 0, dropped: 0 })),
    watch: vi.fn((f: (m: OutboxMoved) => void) => {
      on = f;
      return () => {};
    }),
  } satisfies OutboxIo;
  const push = (s: OutboxShown): void => on({ got: new Map([[s.sid, s]]), ask: [], all: false });
  /** 推一条新结局（号照先后长）；那条会话的那一排照 `rows`。 */
  const end = (sid: string, what: OutboxNote["what"], o: { id: string; text: string; rewindTo?: string; carried?: boolean }, rows: OutboxRow[] = []): void => {
    n += 1;
    push(shownOf(sid, { rows, ends: [{ n, id: o.id, text: o.text, carried: o.carried ?? false, what, ...(o.rewindTo !== undefined ? { rewindTo: o.rewindTo } : {}) }] }));
  };
  return { io, push, end, outbox: new Outbox(io) };
}

function rig() {
  const tabOf = (sid: string): Tab => ({ origin: "devbox", sessionId: sid, face: liveFace("idle", true), label: "t", labelProject: null, background: false, forkedFromSessionId: null, stream: { pendingElement: document.createElement("div") } }) as unknown as Tab;
  let tab = tabOf("s-1");
  let pushQueue: (m: QueueMoved) => void = () => {};
  const reads: ComposerReads = {
    io: () => ({}) as AttachIo,
    read: vi.fn(async (): Promise<QueueList> => ({ items: [], sent: [] })),
    cancel: vi.fn(async () => ({ cancelled: true, said: "said-cancelled", queue: { items: [], sent: [] } })),
    watch: vi.fn((_o: string, on: (m: QueueMoved) => void) => {
      pushQueue = on;
      return () => {};
    }),
  };
  const desk = fakeDesk();
  const c = new Composer({ active: () => tab, resume: async () => true, focusStream: () => {} }, desk.outbox, reads);
  document.body.replaceChildren(c.el);
  c.render();
  const setSid = (sid: string): void => {
    tab = tabOf(sid);
    c.render();
  };
  return { c, desk, reads, setSid, pushQueue: (m: QueueMoved) => pushQueue(m) };
}

const box = (c: Composer): HTMLTextAreaElement => c.el.querySelector("textarea") as HTMLTextAreaElement;
const type = (c: Composer, text: string): void => {
  box(c).value = text;
  box(c).dispatchEvent(new Event("input"));
};
const enter = (c: Composer, text: string): void => {
  type(c, text);
  box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
};
const lines = (c: Composer): HTMLElement[] => Array.from(c.el.querySelectorAll<HTMLElement>('[data-role="queue-line"]'));
const cancelIn = (c: Composer): void => (c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
const note = (c: Composer): string | null => c.el.querySelector('[class*="composerNoteError"]')?.textContent ?? null;
const sendBusy = (c: Composer): boolean => (c.el.querySelector('[data-role="composer-send"]') as HTMLElement | null)?.dataset.busy === "true";
const drafts = (): Record<string, string> => JSON.parse(localStorage.getItem(LS_KEYS.composerDrafts) ?? "{}") as Record<string, string>;

beforeEach(() => localStorage.clear());

describe("那一排照成品行画", () => {
  it("★ 成品行的那一句照画、淡着 · 错误色照色调；成品里没有了 ⇒ 那一行没了", async () => {
    const r = rig();
    await flush();
    r.desk.push(shownOf("s-1", { rows: [row("a", "甲", { said: "等回执（夹具）", tone: "faint" }), row("b", "乙", { said: "队满", tone: "refused" })] }));
    await flush();
    expect(lines(r.c).map((l) => [l.textContent?.includes("等回执（夹具）"), l.dataset.state])).toEqual([
      [true, "held"],
      [false, "undelivered"],
    ]);
    expect(lines(r.c)[1]!.textContent).toContain("队满");
    r.desk.push(shownOf("s-1"));
    await flush();
    expect(lines(r.c)).toEqual([]);
  });

  it("成品说那一行此刻撤不了（withdrawable 假）⇒ 那一行没有［撤回］", async () => {
    const r = rig();
    await flush();
    r.desk.push(shownOf("s-1", { rows: [row("a", "甲", { withdrawable: false }), row("b", "乙")] }));
    await flush();
    expect(lines(r.c).map((l) => l.querySelector("button") !== null)).toEqual([false, true]);
  });

  it("★ Enter ⇒ 交 outbox-say（那台 ＋ 会话 ＋ 字），不直接投 session-queue-put", async () => {
    const r = rig();
    await flush();
    enter(r.c, "一句话（夹具）");
    await flush();
    expect(r.desk.io.say.mock.calls.map((c) => c[0])).toEqual([{ machine: "devbox", sid: "s-1", text: "一句话（夹具）" }]);
  });
});

describe("说一句的结局照成品里那一条", () => {
  it("★ 结局 sent（名单说已送，say 还没回）⇒ 框清了、➤ 解开", async () => {
    const r = rig();
    await flush();
    enter(r.c, "已送出");
    await flush();
    expect(sendBusy(r.c), "交着").toBe(true);
    r.desk.end("s-1", { at: "sent" }, { id: "a", text: "已送出" });
    await flush();
    expect(box(r.c).value).toBe("");
    expect(sendBusy(r.c), "那一句有了结局 ⇒ ➤ 当场解开").toBe(false);
  });

  it("★ say 回包（回执 · 已送进 · 说不清）先于推来的结局到 ⇒ 当场清框（不留 ➤ 已解开、框里还是那一句的窗口）", async () => {
    for (const end of [{ at: "receipt", said: "q" }, { at: "sent" }, { at: "unclear" }] as const) {
      const r = rig();
      await flush();
      r.desk.io.say.mockResolvedValueOnce(end);
      enter(r.c, "那一句");
      await flush();
      expect(box(r.c).value, end.at).toBe("");
      expect(sendBusy(r.c), end.at).toBe(false);
    }
  });

  it("结局 receipt · unclear ⇒ 框清了；refused ⇒ 字留着", async () => {
    for (const [what, kept] of [
      [{ at: "receipt", said: "q" }, ""],
      [{ at: "unclear" }, ""],
      [{ at: "refused", said: "队满" }, "那一句"],
    ] as const) {
      const r = rig();
      await flush();
      type(r.c, "那一句");
      r.desk.end("s-1", what, { id: "a", text: "那一句" });
      await flush();
      expect(box(r.c).value, what.at).toBe(kept);
    }
  });

  it("别的会话的结局 ⇒ 清它的草稿（那条会话框里还是那一句）", async () => {
    const r = rig();
    await flush();
    type(r.c, "乙那条的");
    r.setSid("s-2");
    await flush();
    r.desk.end("s-1", { at: "receipt", said: "q" }, { id: "a", text: "乙那条的" });
    await flush();
    expect(drafts()["devbox\u0000s-1"]).toBeUndefined();
  });

  it("本机后端拒了说一句（那一句没进待发）⇒ 字留着、框下写那一句", async () => {
    const r = rig();
    await flush();
    const enc = new TextEncoder();
    r.desk.io.say.mockRejectedValueOnce(new ChanError({ layer: "peer", why: "refused", body: enc.encode(JSON.stringify({ code: "outbox_unreadable", said: "读不懂待发" })) }, "读不懂待发"));
    enter(r.c, "那一句");
    await flush();
    expect(box(r.c).value).toBe("那一句");
    expect(note(r.c)).toBe("读不懂待发");
  });
});

describe("名单只交编号", () => {
  it("★ 推来的名单（这一条 · 同一帧别的会话的）⇒ outbox-listed 只交编号", async () => {
    const r = rig();
    await flush();
    r.desk.push(shownOf("s-1", { rows: [row("a", "甲")] }));
    r.desk.push(shownOf("s-2", { rows: [row("b", "乙")] }));
    r.pushQueue({
      got: new Map([
        ["s-1", { items: [{ seq: 1, id: "q", end: "mobile", text: "t", state: "queued", said: "排着" }], sent: ["a"] }],
        ["s-2", { items: [], sent: ["b"] }],
      ]),
      ask: [],
      all: false,
    });
    await flush();
    expect(r.desk.io.listed.mock.calls.map((c) => c[0]).sort((x, y) => x.sid.localeCompare(y.sid))).toEqual([
      { machine: "devbox", sid: "s-1", sent: ["a"], queued: ["q"] },
      { machine: "devbox", sid: "s-2", sent: ["b"], queued: [] },
    ]);
  });
});

describe("撤待发那一句", () => {
  it("★［撤回］⇒ 交 outbox-withdraw（那台 ＋ 会话 ＋ 编号）；结局到之前字不回框；back ⇒ 字回框", async () => {
    const r = rig();
    await flush();
    r.desk.push(shownOf("s-1", { rows: [row("a", "要撤的")] }));
    await flush();
    cancelIn(r.c);
    await flush();
    expect(r.desk.io.withdraw.mock.calls.map((c) => c[0])).toEqual([{ machine: "devbox", sid: "s-1", id: "a" }]);
    expect(box(r.c).value, "结局没到").toBe("");
    r.desk.end("s-1", { at: "back" }, { id: "a", text: "要撤的" });
    await flush();
    expect(box(r.c).value).toBe("要撤的");
    expect(note(r.c)).toBeNull();
  });

  it("★ back、结局到时已切到别的会话 ⇒ 字进那条会话的草稿", async () => {
    const r = rig();
    await flush();
    r.setSid("s-2");
    r.desk.end("s-1", { at: "back" }, { id: "a", text: "回到甲" });
    await flush();
    expect(drafts()["devbox\u0000s-1"]).toBe("回到甲");
    expect(box(r.c).value).toBe("");
  });

  it("★ in ⇒ 字不回框、框下写那台那一句；lost ⇒ 字不回框、框下写那一句", async () => {
    const r = rig();
    await flush();
    r.desk.end("s-1", { at: "in", said: "已送进", queue: { items: [], sent: ["a"] } }, { id: "a", text: "甲" });
    await flush();
    expect([box(r.c).value, note(r.c)]).toEqual(["", "已送进"]);
    r.desk.end("s-1", { at: "lost", said: "没答复", detail: "d" }, { id: "b", text: "乙" });
    await flush();
    expect([box(r.c).value, note(r.c)]).toEqual(["", "没答复"]);
  });

  it("撤那一问本机后端拒了 ⇒ 框下写那一句；没答复 ⇒ 不说（桌子可能还在问，结局照成品到）", async () => {
    const r = rig();
    await flush();
    r.desk.push(shownOf("s-1", { rows: [row("a", "甲")] }));
    const enc = new TextEncoder();
    r.desk.io.withdraw.mockRejectedValueOnce(new ChanError({ layer: "peer", why: "refused", body: enc.encode(JSON.stringify({ code: "outbox_unreadable", said: "读不懂待发" })) }, "读不懂待发"));
    await flush();
    cancelIn(r.c);
    await flush();
    expect(note(r.c)).toBe("读不懂待发");
    const q = rig();
    await flush();
    q.desk.push(shownOf("s-1", { rows: [row("a", "甲")] }));
    q.desk.io.withdraw.mockRejectedValueOnce(new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "本机后端没答复"));
    await flush();
    cancelIn(q.c);
    await flush();
    expect(note(q.c)).toBeNull();
  });

  it("编辑已发的那一句 back ⇒ 字留在编辑草稿、不回框；草稿已不在 ⇒ 字回框", async () => {
    const r = rig();
    await flush();
    localStorage.setItem(LS_KEYS.saidEditDrafts, JSON.stringify({ "devbox\u0000s-1\u0000u1": "改过的" }));
    r.desk.end("s-1", { at: "back" }, { id: "a", text: "改过的", rewindTo: "u1" });
    await flush();
    expect(box(r.c).value).toBe("");
    localStorage.removeItem(LS_KEYS.saidEditDrafts);
    r.desk.end("s-1", { at: "back" }, { id: "b", text: "改过的", rewindTo: "u1" });
    await flush();
    expect(box(r.c).value).toBe("改过的");
  });
});
