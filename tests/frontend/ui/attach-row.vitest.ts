/**
 * 消息流底下那个输入框的附件（`composer.ts`）：［＋］· 粘贴 · 拖进同一排 chip；没传完 ⇒ ➤ 灰着说为什么；带附件那一句投进输入队（编号随那一句交）、
 * 回执到了清空，那台拒了原样留着。读写换成假的（附件那几口照真的形状回）。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Composer, type ComposerReads } from "../../../src/frontend/ui/features/sessions/record/composer";
import { Outbox } from "../../../src/frontend/ui/features/sessions/record/outbox";
import type { OutboxIo, OutboxMoved } from "../../../src/frontend/ui/features/sessions/record/session-queue";
import type { OutboxEnd } from "../../../src/frontend/ui/generated/sessions/OutboxEnd";
import type { OutboxNote } from "../../../src/frontend/ui/generated/sessions/OutboxNote";
import type { OutboxSayReq } from "../../../src/frontend/ui/generated/sessions/OutboxSayReq";
import type { OutboxShown } from "../../../src/frontend/ui/generated/sessions/OutboxShown";
import type { SessionQueuePutReq } from "../../../src/frontend/ui/generated/sessions/SessionQueuePutReq";
import { PUT_NO_RECEIPT } from "../../../src/frontend/ui/generated/judgment-rules";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { refusalIn } from "../../../src/frontend/ui/ipc/chan-caller";
import { saidOf } from "../../../src/frontend/ui/kit/detail";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import { liveFace } from "../../test-support/session-faces";
import type { AttachIo } from "../../../src/frontend/ui/features/sessions/record/attach-draft";
import type { QueuePut } from "../../../src/frontend/ui/generated/sessions/QueuePut";
import { ChanError } from "../../../src/comms/inward/chan";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { AttachDraftCard } from "../../../src/frontend/ui/generated/sessions/AttachDraftCard";
import type { AttachDraftShown } from "../../../src/frontend/ui/generated/sessions/AttachDraftShown";
import type { AttachDraftShownCard } from "../../../src/frontend/ui/generated/sessions/AttachDraftShownCard";

const TAB = { origin: "devbox", sessionId: "s-1", face: liveFace("idle", true), label: "web-console", title: "web-console", background: false, forkedFromSessionId: null, stream: { pendingElement: document.createElement("div") } } as unknown as Tab;

const flush = async (): Promise<void> => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

/**
 * 假待发桌子（本机后端 `outbox_desk.rs` 的替身，照生成的类型回）：说一句照原样交给 `put`（同那台的 `session-queue-put`），
 * 那一排与结局照后端的分法推（只到这一份用得着的：回执 · 没回执 · 拒了 · 接上照原编号重交）。
 */
function deskFor(put: (o: string, r: SessionQueuePutReq) => Promise<QueuePut>) {
  let on: (m: OutboxMoved) => void = () => {};
  let n = 0;
  let minted = 0;
  const st = new Map<string, OutboxShown>();
  const get = (m: string, sid: string): OutboxShown => st.get(`${m}\u0000${sid}`) ?? { machine: m, sid, rows: [], landed: [], editHeld: [], editUnclear: [], ends: [] };
  const set = (s: OutboxShown): void => {
    st.set(`${s.machine}\u0000${s.sid}`, s);
    on({ got: new Map([[s.sid, s]]), ask: [], all: false });
  };
  const noted = (s: OutboxShown, id: string, text: string, what: OutboxNote["what"], carried: boolean): OutboxShown => ({ ...s, ends: [...s.ends, { n: ++n, id, text, carried, what }] });
  const attached = new Map<string, string[]>();
  const send = async (m: string, sid: string, id: string, text: string): Promise<OutboxEnd> => {
    const attachments = attached.get(id) ?? [];
    const carried = attachments.length > 0;
    try {
      const got = await put(m, { machine: LOCAL, sid, id, end: "monitor", text, ...(carried ? { attachments } : {}) });
      const s = get(m, sid);
      set(noted({ ...s, rows: s.rows.filter((r) => r.id !== id) }, id, text, { at: "receipt", said: got.said }, carried));
      return { at: "receipt", said: got.said };
    } catch (e) {
      const no = refusalIn(e);
      const s = get(m, sid);
      if (no === null || PUT_NO_RECEIPT.includes(no.code)) {
        set({ ...s, rows: s.rows.map((r) => (r.id === id ? { ...r, said: copyText("beQueue.said.noAnswer"), tone: "faint" as const } : r)) });
        return { at: "none", said: saidOf(e) };
      }
      set(noted({ ...s, rows: s.rows.map((r) => (r.id === id ? { ...r, said: no.said, tone: "refused" as const } : r)) }, id, text, { at: "refused", said: no.said }, carried));
      return { at: "refused", said: no.said };
    }
  };
  const io: OutboxIo = {
    say: async (r: OutboxSayReq): Promise<OutboxEnd> => {
      const s = get(r.machine, r.sid);
      const id = `monitor-${++minted}`;
      attached.set(id, r.attachments ?? []);
      set({ ...s, rows: [...s.rows, { id, text: r.text, said: copyText("beQueue.said.confirming"), tone: "plain", withdrawable: true }] });
      return send(r.machine, r.sid, id, r.text);
    },
    withdraw: async () => ({ at: "ignored" }),
    listed: async () => null,
    ack: async () => null,
    view: async (r) => get(r.machine, r.sid),
    adopt: async () => ({ took: 0, dropped: 0 }),
    watch: (f) => {
      on = f;
      return () => {};
    },
  };
  /** 那台接上：它名下没回执的那几句照原编号各交一次（同后端照机器状态重交）。 */
  const up = async (m: string): Promise<void> => {
    for (const s of [...st.values()]) if (s.machine === m) for (const r of s.rows) if (r.tone === "faint") await send(m, s.sid, r.id, r.text);
  };
  return { outbox: new Outbox(io), up };
}

function rig(opts: { hold?: boolean; put?: () => Promise<QueuePut>; tab?: Tab } = {}) {
  let release: () => void = () => {};
  const held = new Promise<void>((r) => (release = r));
  // 本机后端那一排的替身：put 进来先是传输中，放行（不 hold 时当场）之后逐张落好、编号按先后；每变一次经 watch 推整排。
  let n = 0;
  const cards: AttachDraftShownCard[] = [];
  let push: (s: AttachDraftShown | null) => void = () => {};
  const shown = (draft: string): AttachDraftShown => ({ draft, cards: cards.map((c) => ({ ...c })), note: null, offline: false, ready: cards.every((c) => c.phase.kind === "landed") });
  const io: AttachIo = {
    stage: async () => "/home/u/.cc-monitor/staging/p.part",
    put: async (draft: string, _sid: string, added: AttachDraftCard[]) => {
      for (const a of added) cards.push({ key: a.key, name: a.name, phase: { kind: "moving" }, done: 0, bytes: a.bytes, id: null, line: null, remove: "x", class: a.name.endsWith(".png") ? "image" : "code", class_text: "kind-code" });
      void (async () => {
        if (opts.hold) await held;
        for (const c of cards) if (c.phase.kind === "moving") Object.assign(c, { phase: { kind: "landed" }, id: `1027-1200-000${++n}` });
        push(shown(draft));
      })();
      return shown(draft);
    },
    drop: async (draft: string) => shown(draft),
    retry: async (draft: string) => shown(draft),
    take: async () => (cards.every((c) => c.phase.kind === "landed") ? cards.map((c) => c.id ?? "") : null),
    view: async (draft: string) => shown(draft),
    watch: (_draft: string, on: (s: AttachDraftShown | null) => void) => {
      push = on;
      return () => {};
    },
  };
  const say = vi.fn(opts.put ?? (async (): Promise<QueuePut> => ({ outcome: "queued", seq: 1, said: "q-1" })));
  const reads: ComposerReads = {
    io: () => io,
    read: async () => ({ items: [], sent: [] }),
    cancel: async () => ({ cancelled: false, said: copyText("beQueue.cancel.sent"), queue: { items: [], sent: [] } }),
    watch: () => () => {},
  };
  const desk = deskFor(say);
  const outbox = desk.outbox;
  const page = new Composer({ active: () => opts.tab ?? TAB, resume: async () => true, focusStream: () => {} }, outbox, reads);
  // 主区：消息流 ＋ 底下的输入框，整块交给输入框当拖放落点（同 main.ts）。
  const zone = document.createElement("div");
  const stream = document.createElement("div");
  zone.append(stream, page.el);
  document.body.replaceChildren(zone);
  page.takeDrops(zone);
  page.render(); // 第一次画由宿主叫（构造里不画，A2-17-10-1-2）
  return { page, say, release, outbox, desk, zone, stream };
}

async function opened(opts?: Parameters<typeof rig>[0]) {
  const r = rig(opts);
  r.page.render();
  await flush();
  return r;
}

beforeEach(() => localStorage.clear());

const q = <T extends Element>(page: Composer, sel: string): T => page.el.querySelector(sel) as T;
const chips = (page: Composer): HTMLElement[] => Array.from(page.el.querySelectorAll<HTMLElement>('[data-role="attach-chip"]'));
const file = (name: string, n = 3, type = ""): File => new File([new Uint8Array(n)], name, { type });

/** 一份造好的 DataTransfer（jsdom 没有构造器）：文件 · 剪贴板里的字。 */
function transfer(files: File[], text = "", dirs: string[] = []): DataTransfer {
  return {
    files,
    types: ["Files"],
    items: files.map((f) => ({ kind: "file", getAsFile: () => f, webkitGetAsEntry: () => ({ isDirectory: dirs.includes(f.name) }) })),
    getData: (t: string) => (t === "text/plain" ? text : ""),
    dropEffect: "none",
  } as unknown as DataTransfer;
}

describe("输入框的附件", () => {
  it("★［＋］选的文件进输入框上方那一排：类别字 · 名字 · 状态；传完前［送出］灰着、悬停说附件传输中", async () => {
    const { page, release } = await opened({ hold: true });
    const picker = q<HTMLInputElement>(page, '[data-role="attach-plus"] input[type="file"]');
    expect(picker.multiple).toBe(true);
    Object.defineProperty(picker, "files", { value: [file("login.css")], configurable: true });
    picker.dispatchEvent(new Event("change"));
    await flush();
    const [c] = chips(page);
    expect(c.textContent).toContain("kind-code");
    expect(c.textContent).toContain("login.css");
    expect(c.dataset.state).toBe("sending");
    expect(c.querySelector('[data-role="attach-state"]')?.textContent, "传输中只写那个词，不拼字节").toBe(copyText("attach.chip.sending"));
    const send = q<HTMLButtonElement>(page, '[data-role="composer-send"]');
    expect(send.getAttribute("aria-disabled")).toBe("true");
    expect(send.title).toBe(copyText("attach.blocked.sending"));
    release();
    await flush();
    expect(chips(page)[0].dataset.state).toBe("done");
    expect(send.getAttribute("aria-disabled")).toBeNull();
  });

  it("输入框里粘贴只有图片的剪贴板 ⇒ 进这一排（按先后起名），不贴字；有字的剪贴板照旧贴字", async () => {
    const { page } = await opened();
    const box = q<HTMLTextAreaElement>(page, "textarea");
    const ev = new Event("paste", { cancelable: true }) as ClipboardEvent;
    Object.defineProperty(ev, "clipboardData", { value: transfer([file("image.png", 3, "image/png")]) });
    box.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    const words = new Event("paste", { cancelable: true }) as ClipboardEvent;
    Object.defineProperty(words, "clipboardData", { value: transfer([file("image.png", 3, "image/png")], "hello") });
    box.dispatchEvent(words);
    expect(words.defaultPrevented).toBe(false);
    await flush();
    expect(chips(page).map((c) => c.textContent)).toEqual([expect.stringContaining("image-1.png")]);
  });

  /** 一个带着这份 DataTransfer 的拖放事件（冒泡：从消息流那一块往上到主区）。 */
  const dragEv = (type: string, dt: DataTransfer): DragEvent => {
    const e = new Event(type, { cancelable: true, bubbles: true }) as DragEvent;
    Object.defineProperty(e, "dataTransfer", { value: dt });
    return e;
  };

  it("★ 拖到消息流上 ⇒ 整个主区画目标框，卡上写放进哪条会话 · 哪台、不写份数；松手进输入框那一排、焦点进输入框；目录照样进、由那台判", async () => {
    const { page, zone, stream } = await opened();
    const dt = transfer([file("a.css"), file("assets", 0)], "", ["assets"]);
    stream.dispatchEvent(dragEv("dragenter", dt));
    const overlay = zone.querySelector<HTMLElement>('[data-role="attach-drop"]')!;
    expect(overlay.parentElement, "框盖整个主区，不只输入框").toBe(zone);
    expect(overlay.hidden).toBe(false);
    const card = overlay.querySelector<HTMLElement>('[data-role="attach-drop-card"]')!;
    expect(Array.from(card.children, (c) => c.textContent)).toEqual([
      ["web-console", "devbox"].join(copyText("kit.text.sep")),
      copyText("attach.drop.title"),
    ]);
    expect(card.textContent, "不写几份").not.toMatch(/\d/);
    const over = dragEv("dragover", dt);
    stream.dispatchEvent(over);
    expect(over.defaultPrevented).toBe(true);
    expect(dt.dropEffect).toBe("copy");
    stream.dispatchEvent(dragEv("drop", dt));
    expect(overlay.hidden).toBe(true);
    await flush();
    expect(chips(page).length).toBe(2);
    expect(document.activeElement).toBe(q(page, "textarea"));
  });

  it("此刻说不了的会话（只读）⇒ 拖到消息流上不画框、光标禁止、松手不收", async () => {
    const ro = { ...TAB, face: { ...TAB.face, can: { ...TAB.face!.can, say: { can: "no", why: "ro-why" } } } } as unknown as Tab;
    const { page, zone, stream } = await opened({ tab: ro });
    const dt = transfer([file("a.css")]);
    stream.dispatchEvent(dragEv("dragenter", dt));
    expect(zone.querySelector<HTMLElement>('[data-role="attach-drop"]')!.hidden).toBe(true);
    stream.dispatchEvent(dragEv("dragover", dt));
    expect(dt.dropEffect).toBe("none");
    stream.dispatchEvent(dragEv("drop", dt));
    await flush();
    expect(chips(page)).toEqual([]);
  });

  it("★ 带附件那一句投进输入队（编号按先后 · 不走送字）；回执到了 ⇒ 字与 chip 一起清", async () => {
    const { page, say } = await opened();
    const picker = q<HTMLInputElement>(page, 'input[type="file"]');
    Object.defineProperty(picker, "files", { value: [file("a.css"), file("b.png")], configurable: true });
    picker.dispatchEvent(new Event("change"));
    await flush();
    const box = q<HTMLTextAreaElement>(page, "textarea");
    box.value = "看下截图";
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    await flush();
    expect(say).toHaveBeenCalledWith("devbox", expect.objectContaining({ machine: "<local>", sid: "s-1", text: "看下截图", attachments: ["1027-1200-0001", "1027-1200-0002"], end: "monitor" }));
    expect(box.value).toBe("");
    expect(chips(page)).toEqual([]);
  });

  it("那台拒了（附件已不在）⇒ 不清字、chip 留着，照那台那一句说", async () => {
    const refused = new ChanError({ layer: "peer", why: "refused", body: new TextEncoder().encode(JSON.stringify({ code: "attachment_gone", said: "gone-said" })) }, "gone-said");
    const { page } = await opened({ put: async () => Promise.reject(refused) });
    const picker = q<HTMLInputElement>(page, 'input[type="file"]');
    Object.defineProperty(picker, "files", { value: [file("a.css")], configurable: true });
    picker.dispatchEvent(new Event("change"));
    await flush();
    const box = q<HTMLTextAreaElement>(page, "textarea");
    box.value = "x";
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    await flush();
    expect(box.value).toBe("x");
    expect(chips(page).length).toBe(1);
    expect(page.el.textContent).toContain("gone-said");
  });
});

/** ★ 说一句先成待发、没回执就留着：回执到之前那台断开 ⇒ 字留在框里、那一排写无应答；那台连上 ⇒ 照同一个编号再交，回执到了才清框。 */
describe("说一句：回执到了才算送出", () => {
  it("回执前那台断开 ⇒ 待发里还在；连上后重交同一个编号；回执到了清框", async () => {
    const down = new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "no-answer");
    let up = false;
    const { page, say, desk } = await opened({ put: async () => (up ? { outcome: "seen", seq: 1, said: "q-1" } : Promise.reject(down)) });
    const picker = q<HTMLInputElement>(page, 'input[type="file"]');
    Object.defineProperty(picker, "files", { value: [file("a.css")], configurable: true });
    picker.dispatchEvent(new Event("change"));
    await flush();
    const box = q<HTMLTextAreaElement>(page, "textarea");
    box.value = "接着做";
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    await flush();
    expect(box.value).toBe("接着做");
    expect(page.el.textContent, "没回执 ⇒ 那一排那一行说无应答，框下不另起一行").toContain(copyText("beQueue.said.noAnswer"));
    up = true;
    // 重交挂在本机后端那张桌子上（跟着机器状态「那台接上」），界面不另叫。
    await desk.up("devbox");
    await flush();
    const ids = say.mock.calls.map((c) => ((c as unknown[])[1] as { id: string }).id);
    expect(ids.length).toBe(2);
    expect(new Set(ids).size).toBe(1);
    expect(box.value).toBe("");
    expect(page.el.textContent, "回执那一句不写到框下（那一句此刻什么样只在那一排照名单说）").not.toContain("q-1");
  });
});
