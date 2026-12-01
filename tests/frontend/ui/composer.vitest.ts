/**
 * 消息流底下的输入框（`composer.ts`）：说一句只在这一处，不用开抽屉终端页。交出只走 `session-queue-put`（经待发）；
 * 上方一排照那台推来的整份名单画 ＋ 这一端的待发；能不能说只读脸上的 `can.say`。读写换成假的（照真的形状回），脸取金样。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Composer, type ComposerReads } from "../../../src/frontend/ui/features/sessions/record/composer";
import { Outbox } from "../../../src/frontend/ui/features/sessions/record/outbox";
import type { OutboxIo, OutboxMoved, QueueMoved } from "../../../src/frontend/ui/features/sessions/record/session-queue";
import type { OutboxAckReq } from "../../../src/frontend/ui/generated/sessions/OutboxAckReq";
import type { OutboxEnd } from "../../../src/frontend/ui/generated/sessions/OutboxEnd";
import type { OutboxListedReq } from "../../../src/frontend/ui/generated/sessions/OutboxListedReq";
import type { OutboxNote } from "../../../src/frontend/ui/generated/sessions/OutboxNote";
import type { OutboxSayReq } from "../../../src/frontend/ui/generated/sessions/OutboxSayReq";
import type { OutboxShown } from "../../../src/frontend/ui/generated/sessions/OutboxShown";
import type { OutboxWithdrawReq } from "../../../src/frontend/ui/generated/sessions/OutboxWithdrawReq";
import type { OutboxWithdrawn } from "../../../src/frontend/ui/generated/sessions/OutboxWithdrawn";
import type { QueueCancelled } from "../../../src/frontend/ui/generated/sessions/QueueCancelled";
import type { Rewind } from "../../../src/frontend/ui/generated/sessions/Rewind";
import { PUT_NO_RECEIPT } from "../../../src/frontend/ui/generated/judgment-rules";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { refusalIn } from "../../../src/frontend/ui/ipc/chan-caller";
import { detailOf, saidOf } from "../../../src/frontend/ui/kit/detail";
import type { AttachIo } from "../../../src/frontend/ui/features/sessions/record/attach-draft";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { SessionFace } from "../../../src/frontend/ui/generated/SessionFace";
import type { QueuePut } from "../../../src/frontend/ui/generated/sessions/QueuePut";
import type { QueueItem } from "../../../src/frontend/ui/generated/sessions/QueueItem";
import type { QueueList } from "../../../src/frontend/ui/generated/sessions/QueueList";
import type { SessionQueuePutReq } from "../../../src/frontend/ui/generated/sessions/SessionQueuePutReq";
import { ChanError } from "../../../src/comms/inward/chan";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import type { TerminalSent } from "../../../src/frontend/ui/features/sessions/terminals/terminal-reads";
import type { HintFn } from "../../../src/frontend/ui/features/sessions/record/compose-complete";
import type { ComposeHint } from "../../../src/frontend/ui/generated/sessions/ComposeHint";

const flush = async (): Promise<void> => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

const item = (id: string, place: number): QueueItem => ({ seq: place, id, end: "mobile", text: `text of ${id}`, state: "queued", said: `place-${place}` });
const list = (...items: QueueItem[]): QueueList => ({ items, sent: [] });
const tabOf = (face: SessionFace, sid = "s-1"): Tab => ({ origin: "devbox", sessionId: sid, face, label: "t", labelProject: null, background: false, forkedFromSessionId: null, stream: { pendingElement: document.createElement("div") } }) as unknown as Tab;
const down = (): ChanError => new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "no-answer");

/**
 * 假待发桌子（本机后端 `outbox_desk.rs` 的替身，照生成的类型回）：说一句照原样交给 `put`（同那台的 `session-queue-put`）、撤交给 `cancel`，
 * 那一排与结局照后端的分法推（只到这几份判据用得着的那几支：回执 · 没回执 · 拒了 · 名单说已送 · 撤的三种结局 · 接上照原编号重交）。
 */
function deskFor(
  put: (o: string, r: SessionQueuePutReq) => Promise<QueuePut>,
  cancel?: (o: string, sid: string, id: string) => Promise<QueueCancelled>,
) {
  let on: (m: OutboxMoved) => void = () => {};
  let n = 0;
  let minted = 0;
  const st = new Map<string, OutboxShown>();
  const keyOf = (m: string, sid: string): string => `${m}\u0000${sid}`;
  const get = (m: string, sid: string): OutboxShown => st.get(keyOf(m, sid)) ?? { machine: m, sid, rows: [], landed: [], editHeld: [], editUnclear: [], ends: [] };
  const set = (s: OutboxShown): void => {
    st.set(keyOf(s.machine, s.sid), s);
    on({ got: new Map([[s.sid, s]]), ask: [], all: false });
  };
  const noted = (s: OutboxShown, id: string, text: string, what: OutboxNote["what"]): OutboxShown => ({ ...s, ends: [...s.ends, { n: ++n, id, text, carried: false, what }] });
  const lines = new Map<string, { attachments?: string[]; rewind?: Rewind }>();
  const send = async (m: string, sid: string, id: string, text: string): Promise<OutboxEnd> => {
    const extra = lines.get(id) ?? {};
    try {
      const got = await put(m, { machine: LOCAL, sid, id, end: "monitor", text, ...extra });
      const s = get(m, sid);
      set(noted({ ...s, rows: s.rows.filter((r) => r.id !== id), landed: [...s.landed, { id, text, said: got.said }] }, id, text, { at: "receipt", said: got.said }));
      return { at: "receipt", said: got.said };
    } catch (e) {
      const no = refusalIn(e);
      const s = get(m, sid);
      if (no === null || PUT_NO_RECEIPT.includes(no.code)) {
        set({ ...s, rows: s.rows.map((r) => (r.id === id ? { ...r, said: copyText("beQueue.said.noAnswer"), tone: "faint" as const } : r)) });
        return { at: "none", said: saidOf(e) };
      }
      set(noted({ ...s, rows: s.rows.map((r) => (r.id === id ? { ...r, said: no.said, tone: "refused" as const } : r)) }, id, text, { at: "refused", said: no.said }));
      return { at: "refused", said: no.said };
    }
  };
  const io = {
    say: vi.fn(async (r: OutboxSayReq): Promise<OutboxEnd> => {
      const s = get(r.machine, r.sid);
      const same = s.rows.find((x) => x.text === r.text);
      const id = same?.id ?? `monitor-${++minted}`;
      lines.set(id, { ...(r.attachments !== undefined ? { attachments: r.attachments } : {}), ...(r.rewind !== undefined ? { rewind: r.rewind } : {}) });
      const flying = { id, text: r.text, said: copyText("beQueue.said.confirming"), tone: "plain" as const, withdrawable: true };
      set({ ...s, rows: same ? s.rows.map((x) => (x.id === id ? flying : x)) : [...s.rows, flying] });
      return send(r.machine, r.sid, id, r.text);
    }),
    withdraw: vi.fn(async (r: OutboxWithdrawReq): Promise<OutboxWithdrawn> => {
      const s = get(r.machine, r.sid);
      const row = s.rows.find((x) => x.id === r.id);
      if (row === undefined) return { at: "ignored" };
      if (row.tone === "refused" || cancel === undefined) {
        set(noted({ ...s, rows: s.rows.filter((x) => x.id !== r.id) }, r.id, row.text, { at: "back" }));
        return { at: "back" };
      }
      let w: OutboxWithdrawn & OutboxNote["what"];
      try {
        const c = await cancel(r.machine, r.sid, r.id);
        w = c.cancelled ? { at: "back", queue: c.queue } : { at: "in", said: c.said, queue: c.queue };
      } catch (e) {
        w = { at: "lost", said: saidOf(e), detail: detailOf(e) };
      }
      const now = get(r.machine, r.sid);
      set(noted({ ...now, rows: now.rows.filter((x) => x.id !== r.id) }, r.id, row.text, w));
      return w;
    }),
    listed: vi.fn(async (r: OutboxListedReq) => {
      let s = get(r.machine, r.sid);
      for (const id of r.sent) {
        const row = s.rows.find((x) => x.id === id);
        if (row !== undefined) s = noted({ ...s, rows: s.rows.filter((x) => x.id !== id) }, id, row.text, { at: "sent" });
      }
      set({ ...s, landed: s.landed.filter((x) => !r.sent.includes(x.id) && !r.queued.includes(x.id)) });
      return null;
    }),
    ack: vi.fn(async (r: OutboxAckReq) => {
      const s = get(r.machine, r.sid);
      st.set(keyOf(r.machine, r.sid), { ...s, ends: s.ends.filter((x) => x.n > r.upto) });
      return null;
    }),
    view: vi.fn(async (r: { machine: string; sid: string }) => get(r.machine, r.sid)),
    adopt: vi.fn(async () => ({ took: 0, dropped: 0 })),
    watch: (f: (m: OutboxMoved) => void) => {
      on = f;
      return () => {};
    },
  } satisfies OutboxIo;
  /** 那台接上：它名下没回执的那几句照原编号各交一次（同后端照机器状态重交）。 */
  const up = async (m: string): Promise<void> => {
    for (const s of [...st.values()]) if (s.machine === m) for (const r of s.rows) if (r.tone === "faint") await send(m, s.sid, r.id, r.text);
  };
  return { io, outbox: new Outbox(io), up, push: set };
}

function rig(
  opts: {
    face?: SessionFace;
    first?: QueueList;
    put?: (o: string, r: SessionQueuePutReq) => Promise<QueuePut>;
    resume?: () => Promise<boolean>;
    interrupt?: () => Promise<TerminalSent>;
    hint?: HintFn;
    confirm?: () => Promise<boolean>;
  } = {},
) {
  let tab: Tab | null = tabOf(opts.face ?? liveFace("idle", true));
  let push: (m: QueueMoved) => void = () => {};
  const put = vi.fn(opts.put ?? (async (): Promise<QueuePut> => ({ outcome: "queued", seq: 9, said: "q-1" })));
  const reads: ComposerReads = {
    io: () => ({}) as AttachIo,
    read: vi.fn(async () => opts.first ?? list()),
    cancel: vi.fn(async (_o: string, _sid: string, id: string) => ({ cancelled: true, said: copyText("beQueue.cancel.done"), queue: list(...(opts.first?.items ?? []).filter((i) => i.id !== id)) })),
    watch: vi.fn((_o: string, on: (m: QueueMoved) => void) => {
      push = on;
      return () => {};
    }),
  };
  const interrupt = vi.fn(opts.interrupt ?? (async (): Promise<TerminalSent> => ({ result: "delivered", note: "S-delivered", acts: [] })));
  const resume = vi.fn(opts.resume ?? (async () => true));
  const desk = deskFor(put, reads.cancel);
  const outbox = desk.outbox;
  const hint = vi.fn(opts.hint ?? (async (): Promise<ComposeHint> => ({ open: false, rows: [], said: null })));
  const confirm = vi.fn(opts.confirm ?? (async () => true));
  const c = new Composer({ active: () => tab, resume, focusStream: () => {} }, outbox, reads, interrupt, hint, confirm);
  document.body.replaceChildren(c.el);
  c.render(); // 第一次画由宿主叫（构造里不画，A2-17-10-1-2）
  return {
    c,
    desk,
    put,
    reads,
    interrupt,
    resume,
    outbox,
    hint,
    confirm,
    push: (m: QueueMoved) => push(m),
    setTab: (t: Tab | null) => {
      tab = t;
      c.render();
    },
  };
}

const box = (c: Composer): HTMLTextAreaElement => c.el.querySelector("textarea") as HTMLTextAreaElement;
const enter = (c: Composer, text: string): void => {
  box(c).value = text;
  box(c).dispatchEvent(new Event("input"));
  box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
};
/** 一轮在跑、说得了的那张脸：金样里「在干活」那一张（`can.stop = yes`），说一句那一格换成闲着那一张的（在终端宿主里活着）。 */
const runningFace = (): SessionFace => {
  const f = liveFace("working", true);
  f.can.say = liveFace("idle", true).can.say;
  return f;
};
const shown = (b: HTMLElement | null): boolean => b !== null && b.style.display !== "none";
const stopBtn = (c: Composer): HTMLButtonElement | null => c.el.querySelector<HTMLButtonElement>('[data-role="composer-stop"]');
const sendBtn = (c: Composer): HTMLButtonElement | null => c.el.querySelector<HTMLButtonElement>('[data-role="composer-send"]');
const rows = (c: Composer): string[] => Array.from(c.el.querySelectorAll<HTMLElement>('[data-role="queue-line"]')).map((l) => l.textContent ?? "");

beforeEach(() => localStorage.clear());

describe("消息流底下的输入框", () => {
  it("★ 打到一半的草稿落本地存储：重开窗口（新起一个输入框）那条会话的框里还是那一句；发出去、回执到了 ⇒ 不再留", async () => {
    const first = rig();
    await flush();
    box(first.c).value = "半句-甲";
    box(first.c).dispatchEvent(new Event("input"));
    const again = rig();
    await flush();
    expect(box(again.c).value, "重开还在").toBe("半句-甲");
    enter(again.c, "半句-甲");
    await flush();
    const third = rig();
    await flush();
    expect(box(third.c).value, "回执到了 ⇒ 草稿删").toBe("");
  });

  it("★ 打开一条闲着的会话、不开抽屉 ⇒ 消息流底下有输入框，Enter 发出一问 session-queue-put；回执到了清框、框下不另写", async () => {
    const { c, put } = rig();
    await flush();
    expect(c.el.hidden).toBe(false);
    expect(box(c).disabled).toBe(false);
    enter(c, "hello");
    await flush();
    expect(put).toHaveBeenCalledTimes(1);
    expect(put.mock.calls[0]![0]).toBe("devbox");
    expect(put.mock.calls[0]![1]).toMatchObject({ sid: "s-1", text: "hello" });
    expect(box(c).value).toBe("");
    expect(c.el.textContent, "回执那一句不写到框下（那一句此刻什么样只在那一排照名单说）").not.toContain("q-1");
  });

  it("Shift+Enter 不发（换行）", async () => {
    const { c, put } = rig();
    box(c).value = "a";
    box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: true, bubbles: true }));
    await flush();
    expect(put).not.toHaveBeenCalled();
  });

  it("组字中的回车归输入法：带 isComposing 或 keyCode 229 ⇒ 不发、框里的字不清；组完的回车才发", async () => {
    const { c, put } = rig();
    await flush();
    box(c).value = "pinyin";
    box(c).dispatchEvent(new Event("input"));
    box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", isComposing: true, bubbles: true, cancelable: true }));
    box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", keyCode: 229, bubbles: true, cancelable: true } as KeyboardEventInit));
    await flush();
    expect(put).not.toHaveBeenCalled();
    expect(box(c).value).toBe("pinyin");
    box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await flush();
    expect(put).toHaveBeenCalledTimes(1);
  });

  it("★ 脸上 can.say = no{why} ⇒ 框灰着、占位就是那一句；换成 yes ⇒ 可写", async () => {
    const no = goldenFace("unclear");
    expect(no.can.say.can).toBe("no");
    const { c, put, setTab } = rig({ face: no });
    expect(box(c).disabled).toBe(true);
    expect(box(c).placeholder).toBe(no.can.say.can === "no" ? no.can.say.why : "");
    enter(c, "x");
    await flush();
    expect(put).not.toHaveBeenCalled();
    setTab(tabOf(liveFace("idle", true)));
    expect(box(c).disabled).toBe(false);
    expect(box(c).placeholder).toBe(copyText("chat.input.placeholder"));
  });

  it("已结束能恢复 ⇒ 可写、占位说发一句会先恢复；Enter ⇒ 先恢复再交进队；恢复没成 ⇒ 不交、字留着", async () => {
    const r = rig({ face: goldenFace("ended") });
    expect(box(r.c).disabled).toBe(false);
    expect(box(r.c).placeholder).toBe(copyText("composer.input.ended"));
    enter(r.c, "again");
    await flush();
    expect(r.resume).toHaveBeenCalledWith("s-1");
    expect(r.put).toHaveBeenCalledTimes(1);
    const failed = rig({ face: goldenFace("ended"), resume: async () => false });
    enter(failed.c, "keep");
    await flush();
    expect(failed.put).not.toHaveBeenCalled();
    expect(box(failed.c).value).toBe("keep");
  });

  it("★ 那台看不见 ⇒ 照常可写可发；没回执 ⇒ 字留着、那一排那一行照成品说（那台离线时那一句也照成品，不照机器状态另挑），框下不另起一行", async () => {
    const { c, desk } = rig({ face: goldenFace("unseen"), put: async () => Promise.reject(down()) });
    c.machineChanged("devbox", { offline: false, offlineSaid: "devbox 离线" });
    expect(box(c).disabled).toBe(false);
    enter(c, "later");
    await flush();
    expect(box(c).value).toBe("later");
    expect(rows(c).length).toBe(1);
    expect(rows(c)[0]).toContain(copyText("beQueue.said.noAnswer"));
    // 那台断了：本机后端照它的机器状态把那一行换成 heldSaid，推来的成品就是那一句。
    const id = (await desk.io.view({ machine: "devbox", sid: "s-1" })).rows[0]!.id;
    c.machineChanged("devbox", { offline: true, offlineSaid: "devbox 离线" });
    desk.push({ machine: "devbox", sid: "s-1", rows: [{ id, text: "later", said: "devbox held-said", tone: "faint", withdrawable: true }], landed: [], editHeld: [], editUnclear: [], ends: [] });
    await flush();
    expect(rows(c)[0]).toContain("devbox held-said");
    expect(rows(c)[0]).toContain("later");
    expect(c.el.textContent, "没回执那一句不在框下再说一遍").not.toContain("no-answer");
  });

  it("★ 交出去、回执还没到 ⇒ 那一行「发送中 · 等确认」（不是无应答 · 离线那两句）", async () => {
    const { c } = rig({ put: () => new Promise<QueuePut>(() => {}) });
    enter(c, "flying");
    await flush();
    expect(rows(c).length).toBe(1);
    expect(rows(c)[0]).toContain(copyText("beQueue.said.confirming"));
    expect(rows(c)[0]).not.toContain(copyText("beQueue.said.noAnswer"));
  });

  it("★［撤回］待发那一句 ⇒ 字回到输入框：框里已有别的字 ⇒ 另起一行接在后面；还是那一句 ⇒ 不重一遍", async () => {
    const r = rig({ put: async () => Promise.reject(down()) });
    enter(r.c, "later");
    await flush();
    box(r.c).value = "other";
    (r.c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
    await flush();
    expect(box(r.c).value).toBe("other\nlater");
    const same = rig({ put: async () => Promise.reject(down()) });
    enter(same.c, "kept");
    await flush();
    (same.c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
    await flush();
    expect(box(same.c).value).toBe("kept");
  });

  it("★ 那台拒了 ⇒ 字留着；那一句留在那一排、那一行写那台那一句（错误色），框下不另写；［撤回］⇒ 拿掉", async () => {
    const refused = new ChanError({ layer: "peer", why: "refused", body: new TextEncoder().encode(JSON.stringify({ code: "queue_full", said: "full-said" })) }, "full-said");
    const { c, reads } = rig({ put: async () => Promise.reject(refused) });
    enter(c, "x");
    await flush();
    expect(box(c).value).toBe("x");
    const line = c.el.querySelector<HTMLElement>('[data-role="queue-line"]');
    expect(rows(c).length).toBe(1);
    expect(line?.dataset.state).toBe("undelivered");
    expect(line?.textContent).toContain("full-said");
    expect(c.el.textContent?.split("full-said").length, "只在那一行说一遍").toBe(2);
    line?.querySelector("button")?.click();
    await flush();
    expect(rows(c)).toEqual([]);
    expect(box(c).value, "字没重一遍").toBe("x");
    expect(reads.cancel, "拒了的没进那台的队：不去请那台撤").not.toHaveBeenCalled();
  });

  it("上方那一排照那台推来的名单画：别的一端撤掉第 1 条 ⇒ 当场少一条", async () => {
    const { c, push, reads } = rig({ first: list(item("a", 1), item("b", 2)) });
    await flush();
    expect(reads.read).toHaveBeenCalledWith("devbox", "s-1");
    expect(rows(c).length).toBe(2);
    push({ got: new Map([["s-1", list(item("b", 1))]]), ask: [], all: false });
    await flush();
    expect(rows(c).length).toBe(1);
    expect(rows(c)[0]).toContain("text of b");
  });

  it("★ 那台断开又接上 ⇒ 名单只重问一次：订阅重连那一格（`all`）问", async () => {
    const { push, reads } = rig({ first: list(item("a", 1)) });
    await flush();
    expect(reads.read).toHaveBeenCalledTimes(1);
    // 接上那一刻那台 `changed {session_queue}` 订阅收一格 `seen`（⇒ all）；输入框不另听「那台接上」。
    push({ got: new Map(), ask: [], all: true });
    await flush();
    expect(reads.read).toHaveBeenCalledTimes(2);
  });

  it("［撤回］名单里那一条 ⇒ 照编号请那台撤，照回的名单画", async () => {
    const { c, reads } = rig({ first: list(item("a", 1)) });
    await flush();
    (c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
    await flush();
    expect(reads.cancel).toHaveBeenCalledWith("devbox", "s-1", "a");
    expect(rows(c)).toEqual([]);
    expect(box(c).value, "撤掉的那一句回到输入框").toBe("text of a");
  });

  it("撤待发那一问回拒 ⇒ 写那台那一句（不吞）", async () => {
    const r = rig({ put: async () => Promise.reject(down()) });
    (r.reads.cancel as ReturnType<typeof vi.fn>).mockRejectedValueOnce(new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "cancel-said"));
    enter(r.c, "x");
    await flush();
    (r.c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
    await flush();
    expect(r.outbox.of("devbox", "s-1")).toEqual([]);
    expect(r.c.el.querySelector('[class*="composerNoteError"]')).not.toBeNull();
  });

  it("没有当前标签页 ⇒ 框收起；换会话 ⇒ 没发的字按会话各记一份", async () => {
    const { c, setTab } = rig();
    box(c).value = "draft-1";
    setTab(tabOf(liveFace("idle", true), "s-2"));
    expect(box(c).value).toBe("");
    setTab(tabOf(liveFace("idle", true), "s-1"));
    expect(box(c).value).toBe("draft-1");
    setTab(null);
    expect(c.el.hidden).toBe(true);
  });

  it("★ 脸上 can.stop = yes、框里没字 ⇒［发送］换成 ■，点了交一次 session-interrupt；框里有字 ⇒ 还是［发送］", async () => {
    const face = runningFace();
    expect(face.can.stop.can).toBe("yes");
    const { c, interrupt, put } = rig({ face });
    await flush();
    expect(shown(stopBtn(c)), "在跑、没字 ⇒ ■").toBe(true);
    expect(shown(sendBtn(c)), "■ 与［发送］二选一").toBe(false);
    expect(stopBtn(c)!.getAttribute("aria-label") ?? stopBtn(c)!.textContent).toContain(copyText("composer.input.stop"));
    stopBtn(c)!.click();
    await flush();
    expect(interrupt).toHaveBeenCalledTimes(1);
    expect(interrupt).toHaveBeenCalledWith("devbox", "s-1");
    expect(put).not.toHaveBeenCalled();
    box(c).value = "more";
    box(c).dispatchEvent(new Event("input"));
    expect(shown(stopBtn(c)), "有字 ⇒ 不是 ■").toBe(false);
    expect(shown(sendBtn(c))).toBe(true);
  });

  it("🔴 打断这一轮（快捷键）：在跑 ⇒ 交一次 session-interrupt，框里有字也交；闲着 ⇒ 不交", async () => {
    const run = rig({ face: runningFace() });
    await flush();
    box(run.c).value = "draft";
    box(run.c).dispatchEvent(new Event("input"));
    run.c.stopTurn();
    await flush();
    expect(run.interrupt).toHaveBeenCalledTimes(1);
    expect(box(run.c).value, "字留着").toBe("draft");
    const idle = rig({ face: liveFace("idle", true) });
    await flush();
    idle.c.stopTurn();
    await flush();
    expect(idle.interrupt).not.toHaveBeenCalled();
  });

  it("🔴 进框：光标在末尾、草稿原样、什么都没交；按住 Enter 的自动重复不发", async () => {
    const { c, put } = rig();
    await flush();
    box(c).value = "恢复的草稿";
    box(c).dispatchEvent(new Event("input"));
    box(c).setSelectionRange(0, 0);
    c.focus();
    expect(document.activeElement).toBe(box(c));
    expect(box(c).selectionStart).toBe("恢复的草稿".length);
    box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", repeat: true, bubbles: true, cancelable: true }));
    await flush();
    expect(put).not.toHaveBeenCalled();
    expect(box(c).value).toBe("恢复的草稿");
  });

  it("🔴 Esc 不兼打断：在跑、框里按 Esc ⇒ 不交 session-interrupt（框自己不认 Esc）", async () => {
    const { c, interrupt } = rig({ face: runningFace() });
    await flush();
    c.focus();
    box(c).dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
    await flush();
    expect(interrupt).not.toHaveBeenCalled();
  });

  it("脸上 can.stop = no（闲着）⇒ 没有 ■、是［发送］", async () => {
    const face = liveFace("idle", true);
    expect(face.can.stop.can).toBe("no");
    const { c } = rig({ face });
    await flush();
    expect(shown(stopBtn(c))).toBe(false);
    expect(shown(sendBtn(c))).toBe(true);
  });

  it("说不了（can.say = no）、一轮在跑 ⇒ 框灰着、■ 照样点得了", async () => {
    const face = goldenFace("live-working-plain");
    expect(face.can.say.can).toBe("no");
    expect(face.can.stop.can).toBe("yes");
    const { c, interrupt } = rig({ face });
    await flush();
    expect(box(c).disabled).toBe(true);
    expect(shown(stopBtn(c))).toBe(true);
    stopBtn(c)!.click();
    await flush();
    expect(interrupt).toHaveBeenCalledTimes(1);
  });

  it("■ 那台拒了 ⇒ 框下写那台那一句；送不到（抛）⇒ 写那一句；送到了 ⇒ 不说", async () => {
    const refused = rig({ face: runningFace(), interrupt: async () => ({ result: "refused", note: "not-yours-note", said: "not-yours-said", screen: null, acts: [] }) });
    await flush();
    stopBtn(refused.c)!.click();
    await flush();
    expect(refused.c.el.textContent).toContain("not-yours-said");
    const gone = new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "stop-down-said");
    const thrown = rig({ face: runningFace(), interrupt: async () => Promise.reject(gone) });
    await flush();
    stopBtn(thrown.c)!.click();
    await flush();
    expect(thrown.c.el.querySelector('[class*="composerNoteError"]')).not.toBeNull();
    const ok = rig({ face: runningFace() });
    await flush();
    stopBtn(ok.c)!.click();
    await flush();
    expect(ok.c.el.querySelector('[class*="composerNoteError"]')).toBeNull();
  });

  /** 一句此刻什么样只在框上那一排说一处：说出「发送中 · 等确认」的地方（那一排之外的也算）。 */
  const confirming = (c: Composer): number => (c.el.textContent ?? "").split(copyText("beQueue.said.confirming")).length - 1;

  it("★ 送到之后那台推来的名单里已没有那一句 ⇒ 输入框上下都不再说「发送中 · 等确认」（回执那一句不写到框下）", async () => {
    const said = copyText("beQueue.said.confirming");
    const queued: QueueItem = { seq: 1, id: "x", end: "monitor", text: "继续.", state: "queued", said };
    const r = rig({ put: async () => ({ outcome: "queued", seq: 1, said }), first: list() });
    await flush();
    // 回执到了之后重问名单那一下，投递还没做完：那台名单里还排着它。
    (r.reads.read as ReturnType<typeof vi.fn>).mockImplementation(async () => list({ ...queued, id: (r.put.mock.calls[0]![1] as SessionQueuePutReq).id }));
    enter(r.c, "继续.");
    await flush();
    expect(rows(r.c).length, "回执到了、还没送到：那一排一行").toBe(1);
    // 送到 ⇒ 那台把它摘掉、推来空名单。
    r.push({ got: new Map([["s-1", list()]]), ask: [], all: false });
    await flush();
    expect(rows(r.c), "那一排撤掉").toEqual([]);
    expect(confirming(r.c), "框下也不再说「发送中 · 等确认」").toBe(0);
  });

  it("★ 送到之后的空名单先推到、回执后重问的那一份（送到之前读的）后到 ⇒ 不拿旧的盖掉新的", async () => {
    const said = copyText("beQueue.said.confirming");
    let answer: ((q: QueueList) => void) | null = null;
    const r = rig({ put: async () => ({ outcome: "queued", seq: 1, said }), first: list() });
    await flush();
    (r.reads.read as ReturnType<typeof vi.fn>).mockImplementation(() => new Promise<QueueList>((ok) => (answer = ok)));
    enter(r.c, "继续.");
    await flush();
    const id = (r.put.mock.calls[0]![1] as SessionQueuePutReq).id;
    r.push({ got: new Map([["s-1", list()]]), ask: [], all: false });
    await flush();
    answer!(list({ seq: 1, id, end: "monitor", text: "继续.", state: "queued", said }));
    await flush();
    expect(rows(r.c), "那一排照后推来的名单：没有它").toEqual([]);
  });

  it("★ 回执后重问一次（送到之前读的）· 送到后推来一格只叫重问 ⇒ 先问的答复后问的之前回来，那一排照后问的那一份", async () => {
    const said = copyText("beQueue.said.confirming");
    const answers: ((q: QueueList) => void)[] = [];
    const r = rig({ put: async () => ({ outcome: "queued", seq: 1, said }), first: list() });
    await flush();
    (r.reads.read as ReturnType<typeof vi.fn>).mockImplementation(() => new Promise<QueueList>((ok) => answers.push(ok)));
    enter(r.c, "继续.");
    await flush();
    const id = (r.put.mock.calls[0]![1] as SessionQueuePutReq).id;
    r.push({ got: new Map(), ask: ["s-1"], all: false });
    await flush();
    expect(answers.length, "回执后一问 · 推来叫重问一问").toBe(2);
    answers[0]!(list({ seq: 1, id, end: "monitor", text: "继续.", state: "queued", said }));
    await flush();
    answers[1]!(list());
    await flush();
    expect(rows(r.c), "后问的那一份（送到之后读的）算数").toEqual([]);
  });
});

describe("消息流末尾那一串（流尾巴上待发那一块）", () => {
  const withTail = (sid: string): { tab: Tab; tail: HTMLElement } => {
    const tail = document.createElement("div");
    const tab = { ...tabOf(liveFace("idle", true), sid), stream: { pendingElement: tail } } as unknown as Tab;
    return { tab, tail };
  };
  const said = (tail: HTMLElement): string[] => Array.from(tail.querySelectorAll('[data-role="pending-said-text"]')).map((e) => e.textContent ?? "");

  it("★ 发一句 ⇒ 此刻标签页流尾出那一句；切到别的会话 ⇒ 上一条那一块收空", async () => {
    const r = rig({ put: () => new Promise<QueuePut>(() => {}) });
    const a = withTail("s-1");
    const b = withTail("s-2");
    r.setTab(a.tab);
    await flush();
    enter(r.c, "看一下日志");
    await flush();
    expect(said(a.tail)).toEqual(["看一下日志"]);
    r.setTab(b.tab);
    await flush();
    expect(a.tail.childNodes).toHaveLength(0);
    expect(said(b.tail)).toEqual([]);
  });

  it("★ 回执先到、名单还没有它 ⇒ 气泡照回执那一句留着、上方那一排没有它；名单里有了 ⇒ 照名单；sent 交了它 ⇒ 没了", async () => {
    const r = rig({ put: async () => ({ outcome: "queued", seq: 3, said: "R-said" }) });
    const a = withTail("s-1");
    r.setTab(a.tab);
    await flush();
    enter(r.c, "先到的回执");
    await flush();
    const id = (r.put.mock.calls[0]![1] as SessionQueuePutReq).id;
    const states = (): string[] => Array.from(a.tail.querySelectorAll('[data-role="pending-said-state"]')).map((e) => e.textContent ?? "");
    expect(said(a.tail)).toEqual(["先到的回执"]);
    expect(states()).toEqual(["R-said"]);
    expect(r.c.el.querySelectorAll('[data-role="queue-line"]')).toHaveLength(0);
    r.push({ got: new Map([["s-1", list({ seq: 3, id, end: "monitor", text: "先到的回执", state: "queued", said: "L-said" })]]), ask: [], all: false });
    await flush();
    expect(states()).toEqual(["L-said"]);
    r.push({ got: new Map([["s-1", { items: [], sent: [id] }]]), ask: [], all: false });
    await flush();
    expect(said(a.tail)).toEqual([]);
  });

  /** 成品里那一条会话：那一排照 `rows`，结局照 `ends`。 */
  const shownWith = (sid: string, rows: OutboxShown["rows"], ends: OutboxShown["ends"] = []): OutboxShown => ({ machine: "devbox", sid, rows, landed: [], editHeld: [], editUnclear: [], ends });

  it("★ 成品说挂过寿命的那一句 ⇒ 那一行照成品那一句（beQueue.said.expired）、淡着、带［撤回］", async () => {
    const r = rig({ put: () => new Promise<QueuePut>(() => {}) });
    await flush();
    r.desk.push(shownWith("s-1", [{ id: "old", text: "很久以前", said: copyText("beQueue.said.expired"), tone: "faint", withdrawable: true }]));
    await flush();
    const line = r.c.el.querySelector<HTMLElement>('[data-role="queue-line"]')!;
    expect(line.querySelector("span")?.textContent).toBe(copyText("beQueue.said.expired"));
    expect(line.dataset.state).toBe("held");
    expect(line.querySelector("button")?.textContent).toBe(copyText("kit.act.revert"));
  });

  it("★ 结局说不清 ⇒ 框清掉；那一行照成品那一句（beQueue.said.unclear）、淡着、带［撤回］", async () => {
    const r = rig({ put: () => new Promise<QueuePut>(() => {}) });
    await flush();
    enter(r.c, "投到一半");
    await flush();
    const row = { id: "u", text: "投到一半", said: copyText("beQueue.said.unclear"), tone: "faint" as const, withdrawable: true };
    r.desk.push(shownWith("s-1", [row], [{ n: 100, id: "u", text: "投到一半", carried: false, what: { at: "unclear" } }]));
    await flush();
    const line = r.c.el.querySelector<HTMLElement>('[data-role="queue-line"]')!;
    expect(line.querySelector("span")?.textContent).toBe(copyText("beQueue.said.unclear"));
    expect(line.dataset.state).toBe("held");
    expect(box(r.c).value, "框清掉").toBe("");
  });

  it("★ 说不清的结局到时已切到别的会话 ⇒ 那条会话的草稿（还是那一句）清掉；没回执（没有结局）的那一句草稿留着", async () => {
    const r = rig({ put: () => new Promise<QueuePut>(() => {}) });
    const a = withTail("s-1");
    const b = withTail("s-2");
    const d = withTail("s-3");
    r.setTab(a.tab);
    await flush();
    enter(r.c, "投到一半");
    await flush();
    r.setTab(b.tab);
    await flush();
    enter(r.c, "没等到回话");
    await flush();
    r.setTab(d.tab);
    await flush();
    r.desk.push(shownWith("s-1", [], [{ n: 100, id: "u", text: "投到一半", carried: false, what: { at: "unclear" } }]));
    await flush();
    r.setTab(a.tab);
    await flush();
    expect(box(r.c).value, "说不清 ⇒ 草稿清掉").toBe("");
    r.setTab(b.tab);
    await flush();
    expect(box(r.c).value, "没回执 ⇒ 草稿留着").toBe("没等到回话");
  });
});

/**
 * 输入框的 shell 模式（两端同一份那 8 条）：进不进全照 `compose-hint` 回包的 `shell`。
 * 假后端：字以 `!` 开头 ⇒ 回 `shell`（标 · 占位写夹具字）；以 `/` 开头 ⇒ 出一行补全；别的收起。
 */
describe("输入框的 shell 模式", () => {
  const SHELL = { prefix: "!", mark: "标·夹具", hint: "占位·夹具" };
  const asked: string[] = [];
  const shellHint: HintFn = async (_m, _sid, text) => {
    asked.push(text);
    if (text.startsWith("!")) return { open: false, rows: [], said: null, shell: SHELL } as ComposeHint;
    if (text.startsWith("/")) return { open: true, rows: [{ name: "init", text: null, marks: [], hit: null, fill: "/init ", enter: "send" }], said: null };
    return { open: false, rows: [], said: null };
  };
  const mark = (c: Composer): HTMLElement | null => c.el.querySelector<HTMLElement>('[data-role="composer-shell-mark"]');
  const marked = (c: Composer): boolean => mark(c) !== null && mark(c)!.style.display !== "none";
  const plus = (c: Composer): HTMLButtonElement => c.el.querySelector<HTMLButtonElement>('[data-role="attach-plus"]')!;
  const hintList = (c: Composer): HTMLElement | null => c.el.querySelector<HTMLElement>('[data-role="compose-hint"]');
  const type = (c: Composer, text: string, at = text.length): void => {
    box(c).value = text;
    box(c).setSelectionRange(at, at);
    box(c).dispatchEvent(new InputEvent("input"));
  };
  const key = (c: Composer, k: string, more: KeyboardEventInit = {}): KeyboardEvent => {
    const ev = new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...more });
    box(c).dispatchEvent(ev);
    return ev;
  };
  beforeEach(() => void asked.splice(0));

  it("🔴 1 · 2 · 3：空框打 `!` ⇒ 框左头出标、框里没有 `!`、占位换那台写的那一句；模式里问出去的字带 `!`、`/` 不弹补全；框空时退格 ⇒ 出模式", async () => {
    const { c } = rig({ hint: shellHint });
    await flush();
    const before = box(c).placeholder;
    type(c, "!");
    await flush();
    expect(marked(c), "出标").toBe(true);
    expect(mark(c)!.textContent).toBe("标·夹具");
    expect(box(c).value, "`!` 不留在框里").toBe("");
    expect(box(c).placeholder).toBe("占位·夹具");
    type(c, "/usr/bin/x");
    await flush();
    expect(asked.at(-1), "问出去的字带 `!`").toBe("!/usr/bin/x");
    expect(hintList(c), "`/` 不弹补全").toBeNull();
    expect(marked(c)).toBe(true);
    type(c, "");
    await flush();
    const back = key(c, "Backspace");
    expect(back.defaultPrevented).toBe(true);
    expect(marked(c), "框空退格 ⇒ 出模式").toBe(false);
    expect(box(c).placeholder).toBe(before);
    type(c, "/");
    await flush();
    expect(hintList(c), "出了模式 `/` 照常弹").not.toBeNull();
  });

  it("🔴 10：模式里悬停提示就是那台回包的 `hint`、不说换行；框空退格出模式 ⇒ 回到按键提示", async () => {
    const { c } = rig({ hint: shellHint });
    await flush();
    expect(box(c).title).toBe(copyText("composer.input.keysHint"));
    type(c, "!");
    await flush();
    expect(box(c).title).toBe("占位·夹具");
    expect(box(c).title).not.toContain("换行");
    key(c, "Backspace");
    expect(marked(c)).toBe(false);
    expect(box(c).title).toBe(copyText("composer.input.keysHint"));
  });

  it("🔴 1：粘贴以 `!` 开头的字进空框、框里已有字在开头补 `!` ⇒ 都进模式，前缀拿掉、字留着", async () => {
    const { c } = rig({ hint: shellHint });
    await flush();
    type(c, "!ls -la");
    await flush();
    expect(marked(c)).toBe(true);
    expect(box(c).value).toBe("ls -la");
    type(c, "");
    key(c, "Backspace");
    type(c, "abc");
    await flush();
    expect(marked(c)).toBe(false);
    type(c, "!abc", 1);
    await flush();
    expect(marked(c), "开头补 `!` 也进").toBe(true);
    expect(box(c).value).toBe("abc");
  });

  it("🔴 4 · 5 · 6 · 8：Shift+Enter 不换行；［＋］灰；框空时是 ➤ 不是 ■；回车交进队的是 `!ls`，交后出模式", async () => {
    const r = rig({ hint: shellHint, face: runningFace() });
    await flush();
    type(r.c, "!");
    await flush();
    expect(shown(sendBtn(r.c)), "框空也是 ➤").toBe(true);
    expect(shown(stopBtn(r.c)), "■ 不顶替").toBe(false);
    expect(plus(r.c).getAttribute("aria-disabled"), "［＋］灰").toBe("true");
    type(r.c, "ls");
    await flush();
    expect(key(r.c, "Enter", { shiftKey: true }).defaultPrevented, "Shift+Enter 不换行").toBe(true);
    expect(box(r.c).value).toBe("ls");
    key(r.c, "Enter");
    await flush();
    expect(r.put).toHaveBeenCalledTimes(1);
    const req = r.put.mock.calls[0]![1];
    expect(req.text, "交进队的是 `!ls`").toBe("!ls");
    expect(box(r.c).value).toBe("");
    expect(marked(r.c), "交后出模式").toBe(false);
    expect(plus(r.c).getAttribute("aria-disabled")).not.toBe("true");
  });

  it("🔴 7：切会话 ⇒ 出模式；草稿 · 撤回填进框的字以 `!` 开头 ⇒ 照回包进模式；↑ 翻看先出模式", async () => {
    const first = rig({ hint: shellHint });
    await flush();
    type(first.c, "!ls");
    await flush();
    expect(marked(first.c)).toBe(true);
    first.setTab(tabOf(liveFace("idle", true), "s-2"));
    await flush();
    expect(marked(first.c), "切会话 ⇒ 出模式").toBe(false);
    expect(box(first.c).value).toBe("");
    // 重开窗口：草稿是交出去的那一句（`!ls`），回来照回包进模式。
    const again = rig({ hint: shellHint });
    await flush();
    expect(marked(again.c), "草稿 `!ls` 回来进模式").toBe(true);
    expect(box(again.c).value).toBe("ls");
    // ↑ 翻看：先出模式，再填上一句。
    const said = (id: string, text: string) => ({ id, t: "said", human: true, who: { text } });
    const fullRecord = vi.fn(async () => said("u1", "上一句"));
    again.setTab({ ...tabOf(liveFace("idle", true)), turnFold: { all: [{ uuid: "u1", line: 0 }] }, fullRecord } as unknown as Tab);
    await flush();
    type(again.c, "");
    await flush();
    expect(marked(again.c)).toBe(true);
    key(again.c, "ArrowUp");
    await flush();
    expect(marked(again.c), "翻看先出模式").toBe(false);
    expect(box(again.c).value).toBe("上一句");
    // 撤回：名单里 `!pwd` 那一条撤成了 ⇒ 回到框里，照回包进模式。
    localStorage.clear();
    const r = rig({ hint: shellHint, first: list({ ...item("a", 1), text: "!pwd" }) });
    await flush();
    (r.c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
    await flush();
    expect(marked(r.c), "撤回的 `!pwd` 进模式").toBe(true);
    expect(box(r.c).value).toBe("pwd");
  });

  it("🔴 7：↑ 翻到 `!` 开头那一句 ⇒ 进模式、还在翻看里，再 ↓ 回到原草稿（不带前缀、不进模式）", async () => {
    const said = (id: string, text: string) => ({ id, t: "said", human: true, who: { text } });
    const records: Record<string, unknown> = { u1: said("u1", "更早一句"), u2: said("u2", "!ls") };
    const fullRecord = vi.fn(async (at: { id: string }) => records[at.id] ?? null);
    const r = rig({ hint: shellHint });
    r.setTab({ ...tabOf(liveFace("idle", true)), turnFold: { all: [{ uuid: "u1", line: 0 }, { uuid: "u2", line: 10 }] }, fullRecord } as unknown as Tab);
    await flush();
    type(r.c, "hello", 0);
    await flush();
    key(r.c, "ArrowUp");
    await flush();
    expect(marked(r.c), "`!ls` 进模式").toBe(true);
    expect(box(r.c).value).toBe("ls");
    key(r.c, "ArrowUp");
    await flush();
    expect(marked(r.c), "还在翻看：再 ↑ 翻到更早那一句").toBe(false);
    expect(box(r.c).value).toBe("更早一句");
    key(r.c, "ArrowDown");
    await flush();
    key(r.c, "ArrowDown");
    await flush();
    expect(box(r.c).value, "翻到底回原草稿").toBe("hello");
    expect(marked(r.c)).toBe(false);
  });

  it("🔴 7：模式里框空时撤回 `!pwd` ⇒ 框里是 `pwd`，不多出 `!` 与空行", async () => {
    const r = rig({ hint: shellHint, first: list({ ...item("a", 1), text: "!pwd" }) });
    await flush();
    type(r.c, "!");
    await flush();
    expect(marked(r.c)).toBe(true);
    (r.c.el.querySelector('[data-role="queue-line"] button') as HTMLButtonElement).click();
    await flush();
    expect(marked(r.c)).toBe(true);
    expect(box(r.c).value).toBe("pwd");
  });
});
