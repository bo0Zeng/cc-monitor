/**
 * 撤没撤成照那台说（`composer.ts`）· 编辑框认得「撤了」「已送进」（`said-edit.ts`）。
 * 撤待发那一句（结局照待发成品里那一条）· 撤名单里那一条（那台的撤回包），没撤成 ⇒ 框下写那台那一句；撤成了 ⇒ 框下不写。
 * 编辑已发的那一句撤成了（`say` 回 `{at:"cancelled"}`）⇒ 编辑框开着、字还在、卡上不挂「改后的一版待发」；回 `{at:"sent"}` ⇒ 同回执：草稿清掉、框收起。
 * 本机后端换成假桌子（命令记下来、成品由判据推），读名单换成假的，脸取金样。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Composer, type ComposerReads } from "../../../src/frontend/ui/features/sessions/record/composer";
import { Outbox } from "../../../src/frontend/ui/features/sessions/record/outbox";
import { SaidEdit, type SaidAt, type SaidEditIo } from "../../../src/frontend/ui/features/sessions/record/said-edit";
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
import type { OutboxShown } from "../../../src/frontend/ui/generated/sessions/OutboxShown";
import type { OutboxWithdrawn } from "../../../src/frontend/ui/generated/sessions/OutboxWithdrawn";
import type { QueueCancelled } from "../../../src/frontend/ui/generated/sessions/QueueCancelled";
import type { QueueList } from "../../../src/frontend/ui/generated/sessions/QueueList";
import type { RewindOptions } from "../../../src/frontend/ui/generated/sessions/RewindOptions";
import { LS_KEYS } from "../../../src/frontend/ui/local-storage";
import { liveFace } from "../../test-support/session-faces";

const flush = async (): Promise<void> => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

const empty = (sent: string[] = []): QueueList => ({ items: [], sent });
const shownOf = (sid: string, more: Partial<OutboxShown> = {}): OutboxShown => ({ machine: "devbox", sid, rows: [], landed: [], editHeld: [], editUnclear: [], ends: [], ...more });

/** 假桌子：命令记下来、各回缺省；成品由判据推。 */
function fakeDesk() {
  let on: (m: OutboxMoved) => void = () => {};
  let n = 0;
  const io = {
    say: vi.fn(async (_r: OutboxSayReq): Promise<OutboxEnd> => ({ at: "none", said: "no-answer" })),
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
  const end = (sid: string, what: OutboxNote["what"], o: { id: string; text: string }): void => {
    n += 1;
    push(shownOf(sid, { ends: [{ n, id: o.id, text: o.text, carried: false, what }] }));
  };
  return { io, push, end, outbox: new Outbox(io) };
}

function rig(cancel: (id: string) => Promise<QueueCancelled>) {
  const tab = { origin: "devbox", sessionId: "s-1", face: liveFace("idle", true), label: "t", labelProject: null, background: false, forkedFromSessionId: null, stream: { pendingElement: document.createElement("div") } } as unknown as Tab;
  let push: (m: QueueMoved) => void = () => {};
  const reads: ComposerReads = {
    io: () => ({}) as AttachIo,
    read: vi.fn(async () => empty()),
    cancel: vi.fn(async (_o: string, _sid: string, id: string) => cancel(id)),
    watch: vi.fn((_o: string, on: (m: QueueMoved) => void) => {
      push = on;
      return () => {};
    }),
  };
  const desk = fakeDesk();
  const c = new Composer({ active: () => tab, resume: async () => true, focusStream: () => {} }, desk.outbox, reads);
  document.body.replaceChildren(c.el);
  c.render();
  return { c, desk, push: (m: QueueMoved) => push(m) };
}

const box = (c: Composer): HTMLTextAreaElement => c.el.querySelector("textarea") as HTMLTextAreaElement;
const lines = (c: Composer): HTMLElement[] => Array.from(c.el.querySelectorAll<HTMLElement>('[data-role="queue-line"]'));
const cancelIn = (c: Composer): void => (c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
const note = (c: Composer): string | null => c.el.querySelector('[class*="composerNoteError"]')?.textContent ?? null;

beforeEach(() => localStorage.clear());

describe("撤没撤成照那台说", () => {
  it("★ 撤待发那一句、结局说没撤成（in）⇒ 框下写那台那一句、字不回框", async () => {
    const r = rig(async () => ({ cancelled: false, said: "x", queue: empty() }));
    await flush();
    r.desk.end("s-1", { at: "in", said: "said-sent", queue: empty() }, { id: "a", text: "已送进去的" });
    await flush();
    expect(note(r.c)).toBe("said-sent");
    expect(box(r.c).value).toBe("");
  });

  it("★ 撤名单里那一条、那台答没撤成 ⇒ 框下写那台那一句", async () => {
    const r = rig(async () => ({ cancelled: false, said: "said-sending", queue: empty() }));
    await flush();
    r.push({ got: new Map([["s-1", { items: [{ seq: 1, id: "q-1", end: "mobile", text: "别端那一句", state: "queued", said: "排着" }], sent: [] }]]), ask: [], all: false });
    await flush();
    expect(lines(r.c).length).toBe(1);
    cancelIn(r.c);
    await flush();
    expect(note(r.c)).toBe("said-sending");
    expect(box(r.c).value, "没撤成：字不回框").toBe("");
  });

  it("撤名单里那一条、那台答撤成了 ⇒ 框下不写", async () => {
    const r = rig(async () => ({ cancelled: true, said: "said-done", queue: empty() }));
    await flush();
    r.push({ got: new Map([["s-1", { items: [{ seq: 1, id: "q-1", end: "mobile", text: "别端那一句", state: "queued", said: "排着" }], sent: [] }]]), ask: [], all: false });
    await flush();
    cancelIn(r.c);
    await flush();
    expect(note(r.c)).toBeNull();
    expect(lines(r.c)).toEqual([]);
  });

  it("撤待发那一句、结局撤成了（back）⇒ 字回框（框里已有字另起一行）、框下不写", async () => {
    const r = rig(async () => ({ cancelled: true, said: "said-done", queue: empty() }));
    await flush();
    box(r.c).value = "别的";
    box(r.c).dispatchEvent(new Event("input"));
    r.desk.end("s-1", { at: "back", queue: empty() }, { id: "a", text: "要撤的" });
    await flush();
    expect(box(r.c).value).toBe("别的\n要撤的");
    expect(note(r.c)).toBeNull();
  });
});

const AT: SaidAt = { origin: "devbox", sid: "s-1", id: "u-2", text: "第二句" };
const IDLE: RewindOptions = { how: [{ how: "conversation", text: "how-conv", default: true, enabled: true }], when: [] };

function card(): HTMLElement {
  const content = document.createElement("div");
  content.className = "stream-content";
  const c = document.createElement("div");
  c.className = "card card-user";
  const body = document.createElement("div");
  body.className = "card-body";
  body.textContent = "第二句";
  c.appendChild(body);
  content.appendChild(c);
  document.body.replaceChildren(content);
  return c;
}

const editBox = (): HTMLTextAreaElement | null => document.querySelector('[data-role="said-edit-box"]');
const confirm = (): void => (document.querySelector('[data-role="said-edit-confirm"]') as HTMLButtonElement).click();
const pendingMark = (c: HTMLElement): Element | null => c.querySelector('[data-role="said-edit-pending"]');
const editDrafts = (): Record<string, string> => JSON.parse(localStorage.getItem(LS_KEYS.saidEditDrafts) ?? "{}") as Record<string, string>;

describe("编辑框认得「撤了」「已送进」", () => {
  it("★ send 回撤了 ⇒ 编辑框开着、字还在、卡上不挂「改后的一版待发」", async () => {
    const c = card();
    const io: SaidEditIo = { options: vi.fn(async () => IDLE), send: vi.fn(async (): Promise<OutboxEnd> => ({ at: "cancelled" })) };
    const edit = new SaidEdit(io, fakeDesk().outbox);
    edit.open(c, AT);
    await flush();
    editBox()!.value = "改过的";
    editBox()!.dispatchEvent(new Event("input"));
    confirm();
    await flush();
    expect(editBox()?.value).toBe("改过的");
    expect(pendingMark(c)).toBeNull();
  });

  it("★ send 回已送进（在飞时名单说已送）⇒ 同回执：编辑草稿清掉、编辑框收起、不挂「待发」", async () => {
    const c = card();
    const io: SaidEditIo = { options: vi.fn(async () => IDLE), send: vi.fn(async (): Promise<OutboxEnd> => ({ at: "sent" })) };
    const edit = new SaidEdit(io, fakeDesk().outbox);
    edit.open(c, AT);
    await flush();
    editBox()!.value = "改过的";
    editBox()!.dispatchEvent(new Event("input"));
    confirm();
    await flush();
    expect(editBox()).toBeNull();
    expect(editDrafts()["devbox\u0000s-1\u0000u-2"]).toBeUndefined();
    expect(pendingMark(c)).toBeNull();
  });
});
