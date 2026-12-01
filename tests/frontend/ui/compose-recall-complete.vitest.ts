/**
 * 输入框的 ↑ 翻自己发过的 · 打 `/` 出的补全列表（`compose-complete.ts`）：照后端成品画，组字中不问，Tab 填 · Enter 照那一行的 `enter`。
 * 读写换成假的（照真的形状回），脸取金样。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Composer, type ComposerReads } from "../../../src/frontend/ui/features/sessions/record/composer";
import { Outbox } from "../../../src/frontend/ui/features/sessions/record/outbox";
import type { QueueMoved } from "../../../src/frontend/ui/features/sessions/record/session-queue";
import type { AttachIo } from "../../../src/frontend/ui/features/sessions/record/attach-draft";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { SessionFace } from "../../../src/frontend/ui/generated/SessionFace";
import type { QueuePut } from "../../../src/frontend/ui/generated/sessions/QueuePut";
import type { QueueItem } from "../../../src/frontend/ui/generated/sessions/QueueItem";
import type { QueueList } from "../../../src/frontend/ui/generated/sessions/QueueList";
import type { SessionQueuePutReq } from "../../../src/frontend/ui/generated/sessions/SessionQueuePutReq";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { liveFace } from "../../test-support/session-faces";
import type { TerminalSent } from "../../../src/frontend/ui/features/sessions/terminals/terminal-reads";
import type { HintFn } from "../../../src/frontend/ui/features/sessions/record/compose-complete";
import type { ComposeHint } from "../../../src/frontend/ui/generated/sessions/ComposeHint";
import type { ComposeRow } from "../../../src/frontend/ui/generated/sessions/ComposeRow";
import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";
import type { OutboxIo, OutboxMoved } from "../../../src/frontend/ui/features/sessions/record/session-queue";
import type { OutboxEnd } from "../../../src/frontend/ui/generated/sessions/OutboxEnd";
import type { OutboxSayReq } from "../../../src/frontend/ui/generated/sessions/OutboxSayReq";
import type { OutboxShown } from "../../../src/frontend/ui/generated/sessions/OutboxShown";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";

/**
 * 假待发桌子（本机后端 `outbox_desk.rs` 的替身，照生成的类型回）：说一句照原样交给 `put`（同那台的 `session-queue-put`），回执到了推一条结局；
 * 这一份判据只看交没交、交的是哪一句，别的命令各回空。
 */
function deskFor(put: (o: string, r: SessionQueuePutReq) => Promise<QueuePut>) {
  let on: (m: OutboxMoved) => void = () => {};
  let n = 0;
  const shown = (m: string, sid: string, more: Partial<OutboxShown> = {}): OutboxShown => ({ machine: m, sid, rows: [], landed: [], editHeld: [], editUnclear: [], ends: [], ...more });
  const io: OutboxIo = {
    say: async (r: OutboxSayReq): Promise<OutboxEnd> => {
      const id = `monitor-${++n}`;
      const got = await put(r.machine, { machine: LOCAL, sid: r.sid, id, end: "monitor", text: r.text, ...(r.attachments !== undefined ? { attachments: r.attachments } : {}) });
      on({ got: new Map([[r.sid, shown(r.machine, r.sid, { ends: [{ n, id, text: r.text, carried: false, what: { at: "receipt", said: got.said } }] })]]), ask: [], all: false });
      return { at: "receipt", said: got.said };
    },
    withdraw: async () => ({ at: "ignored" }),
    listed: async () => null,
    ack: async () => null,
    view: async (r) => shown(r.machine, r.sid),
    adopt: async () => ({ took: 0, dropped: 0 }),
    watch: (f) => {
      on = f;
      return () => {};
    },
  };
  return new Outbox(io);
}

const flush = async (): Promise<void> => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

const list = (...items: QueueItem[]): QueueList => ({ items, sent: [] });
const tabOf = (face: SessionFace, sid = "s-1"): Tab => ({ origin: "devbox", sessionId: sid, face, label: "t", labelProject: null, background: false, forkedFromSessionId: null, stream: { pendingElement: document.createElement("div") } }) as unknown as Tab;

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
  const outbox = deskFor(put);
  const hint = vi.fn(opts.hint ?? (async (): Promise<ComposeHint> => ({ open: false, rows: [], said: null })));
  const confirm = vi.fn(opts.confirm ?? (async () => true));
  const c = new Composer({ active: () => tab, resume, focusStream: () => {} }, outbox, reads, interrupt, hint, confirm);
  document.body.replaceChildren(c.el);
  c.render(); // 第一次画由宿主叫（构造里不画）
  return {
    c,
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

beforeEach(() => localStorage.clear());

describe("↑ 翻与补全列表", () => {
  it("🔴 ↑ 翻自己发过的：框空 ⇒ 上一句原文、再 ↑ 更早（不是人说的那一轮跳过）、↓ 回来，翻到底回原草稿；一改字就脱离", async () => {
    const said = (id: string, text: string, human = true) => ({ id, t: "said", human, who: { text } });
    const records: Record<string, unknown> = { u1: said("u1", "第一句\n两行"), u2: said("u2", "", false), u3: said("u3", "第三句") };
    const fullRecord = vi.fn(async (at: { id: string }) => records[at.id] ?? null);
    const turns = ["u1", "u2", "u3"].map((uuid, i) => ({ uuid, line: i * 10 }));
    const r = rig();
    r.setTab({ ...tabOf(liveFace("idle", true)), turnFold: { all: turns }, fullRecord } as unknown as Tab);
    await flush();
    const key = (k: string, at = box(r.c)): void => void at.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
    key("ArrowUp");
    await flush();
    expect(box(r.c).value).toBe("第三句");
    key("ArrowUp");
    await flush();
    expect(box(r.c).value, "u2 不是人说的，跳过").toBe("第一句\n两行");
    key("ArrowUp");
    await flush();
    expect(box(r.c).value, "到头停住").toBe("第一句\n两行");
    key("ArrowDown");
    await flush();
    expect(box(r.c).value).toBe("第三句");
    key("ArrowDown");
    await flush();
    expect(box(r.c).value, "翻到底回原草稿（空）").toBe("");
    // 有草稿、光标不在开头 ⇒ ↑ 归框（不翻）；光标在开头 ⇒ 翻，↓ 到底回这份草稿。
    box(r.c).value = "草稿";
    box(r.c).dispatchEvent(new Event("input"));
    box(r.c).setSelectionRange(2, 2);
    key("ArrowUp");
    await flush();
    expect(box(r.c).value).toBe("草稿");
    box(r.c).setSelectionRange(0, 0);
    key("ArrowUp");
    await flush();
    expect(box(r.c).value).toBe("第三句");
    key("ArrowDown");
    await flush();
    expect(box(r.c).value).toBe("草稿");
    // 翻出来以后改了字 ⇒ 脱离：↓ 不再翻、字不动。
    box(r.c).setSelectionRange(0, 0);
    key("ArrowUp");
    await flush();
    box(r.c).value = "第三句 改";
    box(r.c).dispatchEvent(new Event("input"));
    key("ArrowDown");
    await flush();
    expect(box(r.c).value).toBe("第三句 改");
    expect(r.put).not.toHaveBeenCalled();
  });

  it("🔴 打 `/` ⇒ 框上方出补全列表（照后端成品画）；↓ 再 Tab ⇒ 填 `/init `；Esc 收列表、字留着，再一下离开框；组字中不问", async () => {
    const row = (name: string, enter: ComposeRow["enter"]): ComposeRow => ({ name, text: `简介·${name}`, marks: [], hit: [0, 0], fill: `/${name} `, enter });
    const asks: boolean[] = [];
    const r = rig({
      hint: async (_m, _sid, text, _cur, fresh) => {
        asks.push(fresh);
        return text.startsWith("/") && !text.includes(" ") ? { open: true, rows: [row("clear", "confirm"), row("init", "send")], said: null } : { open: false, rows: [], said: null };
      },
    });
    dispatcher.applyOverrides({});
    dispatcher.start();
    const left = vi.fn();
    dispatcher.homeInput(box(r.c), left);
    await flush();
    r.c.focus();
    const hintList = (): HTMLElement | null => r.c.el.querySelector<HTMLElement>('[data-role="compose-hint"]');
    const type = (text: string, composing = false): void => {
      box(r.c).value = text;
      box(r.c).setSelectionRange(text.length, text.length);
      box(r.c).dispatchEvent(new InputEvent("input", { isComposing: composing }));
    };
    type("/", true);
    await flush();
    expect(asks, "组字中不问").toEqual([]);
    type("/");
    await flush();
    type("/i");
    await flush();
    expect(asks, "列表刚打开那一问重拉，之后不拉").toEqual([true, false]);
    expect(hintList()).not.toBeNull();
    expect([...hintList()!.querySelectorAll('[data-role="compose-hint-row"]')].map((e) => e.textContent?.startsWith("/clear"))).toEqual([true, false]);
    const key = (k: string, code = k): void => void box(r.c).dispatchEvent(new KeyboardEvent("keydown", { key: k, code, bubbles: true, cancelable: true }));
    key("ArrowDown");
    key("Tab");
    expect(box(r.c).value).toBe("/init ");
    expect(hintList()).toBeNull();
    type("/");
    await flush();
    key("Escape");
    expect(hintList(), "Esc 收列表").toBeNull();
    expect(box(r.c).value, "字留着").toBe("/");
    expect(left).not.toHaveBeenCalled();
    key("Escape");
    expect(left, "再一下离开框").toHaveBeenCalledTimes(1);
    dispatcher.stop();
  });

  it("🔴 补全列表上按 Enter：照那一行的 enter ⇒ 填了就发 · 先确认（不确认不发）· 要参数的只填", async () => {
    const row = (name: string, enter: ComposeRow["enter"]): ComposeRow => ({ name, text: null, marks: [], hit: null, fill: `/${name} `, enter });
    let confirmed = false;
    const r = rig({
      hint: async () => ({ open: true, rows: [row("clear", "confirm"), row("init", "send"), row("model", "fill")], said: null }),
      confirm: async () => confirmed,
    });
    await flush();
    const open = async (): Promise<void> => {
      box(r.c).value = "/";
      box(r.c).setSelectionRange(1, 1);
      box(r.c).dispatchEvent(new InputEvent("input"));
      await flush();
    };
    const key = (k: string): void => void box(r.c).dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
    await open();
    key("Enter");
    await flush();
    expect(r.confirm).toHaveBeenCalledTimes(1);
    expect(r.put, "没确认不发").not.toHaveBeenCalled();
    expect(box(r.c).value).toBe("/clear ");
    await open();
    key("ArrowDown");
    key("ArrowDown");
    key("Enter");
    await flush();
    expect(box(r.c).value, "要参数的只填、停住").toBe("/model ");
    expect(r.put).not.toHaveBeenCalled();
    await open();
    key("ArrowDown");
    key("Enter");
    await flush();
    expect(r.put).toHaveBeenCalledTimes(1);
    expect(r.put.mock.calls[0][1].text).toBe("/init ");
    confirmed = true;
  });
});
