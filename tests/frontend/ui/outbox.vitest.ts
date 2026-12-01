/**
 * 待发（`outbox.ts`）只照本机后端那张桌子的成品画：订 `changed {outbox}`、交 `outbox-*` 那几条命令；怎么判都在后端（`outbox_desk_tests.rs` · face-core 判据）。
 * 这里钉接线：成品原样交出（那一排 · 回执先到的 · 编辑框两张单子）· 结局一条只交一次、交完认 · 命令的形 · 名单只交编号 · 迁一次旧格。
 * 本机后端换成假的（照生成的类型回）。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Outbox, type Settle, type Withdrawn } from "../../../src/frontend/ui/features/sessions/record/outbox";
import type { OutboxIo, OutboxMoved } from "../../../src/frontend/ui/features/sessions/record/session-queue";
import type { OutboxEnd } from "../../../src/frontend/ui/generated/sessions/OutboxEnd";
import type { OutboxAckReq } from "../../../src/frontend/ui/generated/sessions/OutboxAckReq";
import type { OutboxAdoptReq } from "../../../src/frontend/ui/generated/sessions/OutboxAdoptReq";
import type { OutboxListedReq } from "../../../src/frontend/ui/generated/sessions/OutboxListedReq";
import type { OutboxSayReq } from "../../../src/frontend/ui/generated/sessions/OutboxSayReq";
import type { OutboxWithdrawReq } from "../../../src/frontend/ui/generated/sessions/OutboxWithdrawReq";
import type { OutboxNote } from "../../../src/frontend/ui/generated/sessions/OutboxNote";
import type { OutboxShown } from "../../../src/frontend/ui/generated/sessions/OutboxShown";
import type { OutboxWithdrawn } from "../../../src/frontend/ui/generated/sessions/OutboxWithdrawn";
import type { QueueList } from "../../../src/frontend/ui/generated/sessions/QueueList";
import { ChanError } from "../../../src/comms/inward/chan";
import { LS_KEYS } from "../../../src/frontend/ui/local-storage";

const flush = async (): Promise<void> => {
  for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
};

const shown = (machine: string, sid: string, more: Partial<OutboxShown> = {}): OutboxShown => ({
  machine,
  sid,
  rows: [],
  landed: [],
  editHeld: [],
  editUnclear: [],
  ends: [],
  ...more,
});

const note = (n: number, what: OutboxNote["what"], more: Partial<OutboxNote> = {}): OutboxNote => ({ n, id: `id-${n}`, text: `t-${n}`, carried: false, what, ...more });

function rig() {
  let on: (m: OutboxMoved) => void = () => {};
  const io = {
    say: vi.fn(async (_r: OutboxSayReq): Promise<OutboxEnd> => ({ at: "none", said: "no-answer" })),
    withdraw: vi.fn(async (_r: OutboxWithdrawReq): Promise<OutboxWithdrawn> => ({ at: "ignored" })),
    listed: vi.fn(async (_r: OutboxListedReq) => {}),
    ack: vi.fn(async (_r: OutboxAckReq) => {}),
    view: vi.fn(async (r: { machine: string; sid: string }) => shown(r.machine, r.sid)),
    adopt: vi.fn(async (_r: OutboxAdoptReq) => ({ took: 1, dropped: 0 })),
    watch: vi.fn((f: (m: OutboxMoved) => void) => {
      on = f;
      return () => {};
    }),
  } satisfies OutboxIo;
  const box = new Outbox(io);
  const settled: [string, string, Settle][] = [];
  const withdrawn: [string, string, Withdrawn][] = [];
  box.onSettled((origin, o, end) => settled.push([origin, o.id, end]));
  box.onWithdrawn((origin, o, w) => withdrawn.push([origin, o.id, w]));
  box.start();
  const push = (...s: OutboxShown[]): void => on({ got: new Map(s.map((x) => [x.sid, x])), ask: [], all: false });
  const moved = (m: OutboxMoved): void => on(m);
  return { io, box, settled, withdrawn, push, moved };
}

beforeEach(() => localStorage.clear());

describe("只照成品画", () => {
  it("★ 起来订一次 changed {outbox}；推来的成品原样交出：那一排 · 回执先到的 · 编辑框两张单子，变了叫一声", async () => {
    const r = rig();
    r.box.start();
    expect(r.io.watch).toHaveBeenCalledTimes(1);
    const rang = vi.fn();
    r.box.onChange(rang);
    const row = { id: "a", text: "hi", said: "在飞（夹具）", tone: "plain" as const, withdrawable: true };
    r.push(shown("devbox", "s-1", { rows: [row], landed: [{ id: "b", text: "yo", said: "q" }], editHeld: ["u1"], editUnclear: ["u2"] }));
    expect(rang).toHaveBeenCalled();
    expect(r.box.of("devbox", "s-1")).toEqual([row]);
    expect(r.box.landedOf("devbox", "s-1")).toEqual([{ id: "b", text: "yo", said: "q" }]);
    expect([r.box.editHeld("devbox", "s-1", "u1"), r.box.editHeld("devbox", "s-1", "u2")]).toEqual([true, false]);
    expect([r.box.editUnclear("devbox", "s-1", "u2"), r.box.editUnclear("devbox", "s-1", "u1")]).toEqual([true, false]);
    // 同一个会话编号在别台：另一格。
    expect(r.box.of("gpu", "s-1")).toEqual([]);
  });

  it("★ 手上没有那一条的成品 ⇒ 问一次 outbox-view（照那台 ＋ 会话），回来照它画", async () => {
    const r = rig();
    r.io.view.mockResolvedValueOnce(shown("devbox", "s-9", { rows: [{ id: "x", text: "t", said: "s", tone: "faint", withdrawable: true }] }));
    expect(r.box.of("devbox", "s-9")).toEqual([]);
    r.box.of("devbox", "s-9");
    await flush();
    expect(r.io.view).toHaveBeenCalledTimes(1);
    expect(r.io.view.mock.calls[0]![0]).toEqual({ machine: "devbox", sid: "s-9" });
    expect(r.box.of("devbox", "s-9").map((x) => x.id)).toEqual(["x"]);
  });

  it("★ outbox-view 问出去之后又推来一份 ⇒ 晚到的答复不盖掉推来的（那一份可能是更早那一刻的）", async () => {
    const r = rig();
    let answer: (s: OutboxShown) => void = () => {};
    r.io.view.mockImplementationOnce(() => new Promise<OutboxShown>((ok) => (answer = ok)));
    r.box.of("devbox", "s-1");
    const row = { id: "a", text: "hi", said: "在飞（夹具）", tone: "plain" as const, withdrawable: true };
    r.push(shown("devbox", "s-1", { rows: [row] }));
    answer(shown("devbox", "s-1"));
    await flush();
    expect(r.box.of("devbox", "s-1")).toEqual([row]);
  });

  it("推来没带体的那一格 ⇒ 手上有这条会话的那几台各问一次；`all` ⇒ 手上的全问", async () => {
    const r = rig();
    r.push(shown("devbox", "s-1"), shown("devbox", "s-2"));
    r.push(shown("gpu", "s-1"));
    r.moved({ got: new Map(), ask: ["s-1"], all: false });
    await flush();
    expect(r.io.view.mock.calls.map((c) => c[0]).sort((a, b) => a.machine.localeCompare(b.machine))).toEqual([
      { machine: "devbox", sid: "s-1" },
      { machine: "gpu", sid: "s-1" },
    ]);
    r.io.view.mockClear();
    r.moved({ got: new Map(), ask: [], all: true });
    await flush();
    expect(r.io.view).toHaveBeenCalledTimes(3);
  });
});

describe("结局：一条只交一次，交完认", () => {
  it("★ 成品里新的结局各交一次（说一句的 ⇒ onSettled，撤一句的 ⇒ onWithdrawn），交完 outbox-ack 到最大那一号；同一份再推不再交、不再认", async () => {
    const r = rig();
    const q: QueueList = { items: [], sent: ["z"] };
    const s = shown("devbox", "s-1", {
      ends: [
        note(5, { at: "receipt", said: "落盘了" }),
        note(6, { at: "back", queue: q }, { id: "w" }),
        note(7, { at: "lost", said: "没答复", detail: "d" }, { id: "l" }),
        note(8, { at: "back" }, { id: "w2" }),
      ],
    });
    r.push(s);
    await flush();
    expect(r.settled).toEqual([["devbox", "id-5", { at: "receipt", said: "落盘了" }]]);
    expect(r.withdrawn).toEqual([
      ["devbox", "w", { at: "back", queue: q }],
      ["devbox", "l", { at: "lost", said: "没答复", detail: "d" }],
      ["devbox", "w2", { at: "back", queue: null }],
    ]);
    expect(r.io.ack.mock.calls.map((c) => c[0])).toEqual([{ machine: "devbox", sid: "s-1", upto: 8 }]);
    r.push(s);
    await flush();
    expect(r.settled.length + r.withdrawn.length, "已交过的不再交").toBe(4);
    expect(r.io.ack).toHaveBeenCalledTimes(1);
    r.push(shown("devbox", "s-1", { ends: [...s.ends, note(9, { at: "sent" })] }));
    await flush();
    expect(r.settled.at(-1)).toEqual(["devbox", "id-9", { at: "sent" }]);
    expect(r.io.ack.mock.calls.at(-1)![0]).toEqual({ machine: "devbox", sid: "s-1", upto: 9 });
  });

  it("结局带出那一句：会话 · 字 · 编辑的是哪一句 · 带没带附件", async () => {
    const r = rig();
    const got: unknown[] = [];
    r.box.onSettled((_o, o) => got.push(o));
    r.push(shown("devbox", "s-1", { ends: [note(1, { at: "unclear" }, { rewindTo: "u1", carried: true })] }));
    await flush();
    expect(got).toEqual([{ id: "id-1", sid: "s-1", text: "t-1", rewindTo: "u1", carried: true }]);
  });
});

describe("命令", () => {
  it("★ say 交 outbox-say（那台 ＋ 会话 · 字；附件有才带 · 编辑的那一句带 rewind），回本机后端回的那一个结局", async () => {
    const r = rig();
    r.io.say.mockResolvedValueOnce({ at: "receipt", said: "q" });
    expect(await r.box.say("devbox", "s-1", "hi", [])).toEqual({ at: "receipt", said: "q" });
    const rewind = { to: "u1", how: "conversation" as const, when: "now" as const };
    await r.box.say("devbox", "s-1", "hi2", ["a1"], rewind);
    expect(r.io.say.mock.calls.map((c) => c[0])).toEqual([
      { machine: "devbox", sid: "s-1", text: "hi" },
      { machine: "devbox", sid: "s-1", text: "hi2", attachments: ["a1"], rewind },
    ]);
  });

  it("say：本机后端拒了 ⇒ failed（那一句不在待发里）；那一问没答复 ⇒ none（说不准在不在，不说失败）", async () => {
    const r = rig();
    const enc = new TextEncoder();
    r.io.say.mockRejectedValueOnce(new ChanError({ layer: "peer", why: "refused", body: enc.encode(JSON.stringify({ code: "outbox_unreadable", said: "读不懂" })) }, "读不懂", "d"));
    expect(await r.box.say("devbox", "s-1", "hi", [])).toMatchObject({ at: "failed", said: "读不懂" });
    r.io.say.mockRejectedValueOnce(new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "no-answer"));
    expect(await r.box.say("devbox", "s-1", "hi", [])).toMatchObject({ at: "none" });
  });

  it("★ withdraw 交 outbox-withdraw（那台 ＋ 会话 ＋ 编号），回本机后端回的那一个", async () => {
    const r = rig();
    r.io.withdraw.mockResolvedValueOnce({ at: "in", said: "送过了", queue: { items: [], sent: [] } });
    expect(await r.box.withdraw("devbox", "s-1", "a")).toEqual({ at: "in", said: "送过了", queue: { items: [], sent: [] } });
    expect(r.io.withdraw.mock.calls[0]![0]).toEqual({ machine: "devbox", sid: "s-1", id: "a" });
  });

  it("★ listed 只交名单里的编号（已送进的 · 队里那几条）；晚到的那一份只交 sent；名单里没有编号 ⇒ 不交；手上那份成品没有待发也照交（它可能还没收到刚说那一句）", async () => {
    const r = rig();
    r.push(shown("devbox", "s-1", { rows: [{ id: "a", text: "t", said: "s", tone: "plain", withdrawable: true }] }));
    const q: QueueList = { items: [{ seq: 1, id: "b", end: "monitor", text: "t", attachments: [], state: "queued", said: "排着（夹具）" }], sent: ["a"] };
    r.box.listed("devbox", "s-1", q);
    r.box.listed("devbox", "s-1", q, true);
    // 名单里没有一个编号（没 sent · 队空）⇒ 没什么可交；晚到的那一份没有 sent ⇒ 也没什么可交。
    r.box.listed("devbox", "s-1", { items: [], sent: [] });
    r.box.listed("devbox", "s-1", { items: q.items, sent: [] }, true);
    r.push(shown("devbox", "s-2"));
    r.box.listed("devbox", "s-2", q);
    await flush();
    expect(r.io.listed.mock.calls.map((c) => c[0])).toEqual([
      { machine: "devbox", sid: "s-1", sent: ["a"], queued: ["b"] },
      { machine: "devbox", sid: "s-1", sent: ["a"], queued: [] },
      { machine: "devbox", sid: "s-2", sent: ["a"], queued: ["b"] },
    ]);
  });

  it("★ 成品里的号全比认到的小（本机后端重启过、号重数）⇒ 照新号交、认到新号", async () => {
    const r = rig();
    r.push(shown("devbox", "s-1", { ends: [note(9, { at: "sent" })] }));
    await flush();
    r.push(shown("devbox", "s-1", { ends: [note(2, { at: "receipt", said: "q" })] }));
    await flush();
    expect(r.settled.map(([, id]) => id)).toEqual(["id-9", "id-2"]);
    expect(r.io.ack.mock.calls.map((c) => c[0].upto)).toEqual([9, 2]);
  });

  it("withdraw：本机后端拒了 ⇒ failed；没答复 ⇒ null（结局照成品到，不说失败）", async () => {
    const r = rig();
    const enc = new TextEncoder();
    r.io.withdraw.mockRejectedValueOnce(new ChanError({ layer: "peer", why: "refused", body: enc.encode(JSON.stringify({ code: "bad_args", said: "形状不对" })) }, "形状不对"));
    expect(await r.box.withdraw("devbox", "s-1", "a")).toMatchObject({ at: "failed", said: "形状不对" });
    r.io.withdraw.mockRejectedValueOnce(new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "no-answer"));
    expect(await r.box.withdraw("devbox", "s-1", "a")).toBeNull();
  });
});

describe("迁一次：旧版本地存储里的待发（5.4.0 删）", () => {
  it("★ 起来时那一格还在 ⇒ 原样交 outbox-adopt，收下了才删", async () => {
    const old = { "devbox\u0000s-1": [{ id: "monitor-1", sid: "s-1", text: "hi", attachments: [], bornMs: 1 }] };
    localStorage.setItem(LS_KEYS.queuePending, JSON.stringify(old));
    const r = rig();
    await flush();
    expect(r.io.adopt.mock.calls.map((c) => c[0])).toEqual([{ pending: old }]);
    expect(JSON.parse(localStorage.getItem(LS_KEYS.queuePending) ?? "null")).toBeNull();
    // 再起一份：没有那一格 ⇒ 不交。
    rig();
    await flush();
    expect(r.io.adopt).toHaveBeenCalledTimes(1);
  });

  it("交不成 ⇒ 那一格留着（下回起来再交）", async () => {
    const old = { "devbox\u0000s-1": [] };
    localStorage.setItem(LS_KEYS.queuePending, JSON.stringify(old));
    let on: (m: OutboxMoved) => void = () => {};
    const io: OutboxIo = {
      say: vi.fn(),
      withdraw: vi.fn(),
      listed: vi.fn(),
      ack: vi.fn(),
      view: vi.fn(),
      adopt: vi.fn(async (_r: OutboxAdoptReq) => Promise.reject(new Error("down"))),
      watch: (f) => {
        on = f;
        return () => {};
      },
    };
    new Outbox(io).start();
    await flush();
    void on;
    expect(io.adopt).toHaveBeenCalledTimes(1);
    expect(JSON.parse(localStorage.getItem(LS_KEYS.queuePending) ?? "null")).toEqual(old);
  });
});
