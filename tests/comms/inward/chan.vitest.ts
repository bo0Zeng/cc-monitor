/**
 * 通道在 webview 手里那一半（`src/comms/inward/chan.ts`）的判据。
 *
 * | 性质 | 判据 |
 * |---|---|
 * | 三层错误按 monitor 交回的线上形状解回 —— 与 Rust 那侧打的**同一份金标准**对拍（两侧异源：Rust 造、TS 解） | 「金标准」那一条 |
 * | 期限过了一个字节都不发（`Hop{0 write, NotSent, Overrun}`）；过线的是「还剩多少」 | 「期限」那两条 |
 * | 能力事实按三格收（op · 码 · 那一句）；`chan_call` 只带那五格 | 「NET2」那一条 · 「`chan_call` 那一跳」那一条 |
 * | 载荷两个方向逐字节原样（含非 UTF-8 字节） | 「载荷」那一条 |
 * | 解不出来的拒绝一律 `ours/Broken`，不猜 | 「解不出」那一条 |
 * | 成员本身不解释载荷：生产段零 `JSON.parse` / `JSON.stringify`（正控：调用方那一侧的同一个识别器命中） | 最后一条 |
 *
 * `subscribe` 那一半（末尾「S5」那一组）：
 *
 * | 性质 | 判据 |
 * |---|---|
 * | 每种格按 monitor 交回的线上形状解回 —— 与 Rust 那侧打的**同一份金标准**对拍 | 「S5 金标准」 |
 * | 编号本侧给、先记 sink 再登记；不认识的编号 / 撤了之后到的格一格都不交 | 「S5 编号」 |
 * | `want` / `stop` 各恰好一次 IPC（撤了之后 `want` 不再发） | 「S5 往回说」 |
 * | 解不出的一格 ⇒ 交 `closed{ours: Broken}` 并撤掉，不猜 | 「S5 解不出」 |
 * | 登记那一跳失败 ⇒ 原位 `closed{ours: Broken}`，`subscribe` 本身不抛（`§3.3.5`） | 「S5 不失败」 |
 * | 报信用那一跳失败 ⇒ 同样原位 `closed{ours: Broken}` 并撤掉（原先被吞 ⇒ 静默停流） | 「S5 信用报不上去」 |
 *
 * 买不到：真 Tauri IPC 那一跳（要一个活的 webview）—— 这里 mock 的是 `invoke`，
 * 它之后的那一跳由 Rust 侧 `tests/frontend/shell/chan/webview_tests.rs` 用合成句柄 ＋ 真 `router::settle` 量。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    onmessage: ((v: unknown) => void) | null = null;
  },
}));
// 交格事件按窗口作用域听：记下那个回调，判据往里投递。
const itemsListeners: Array<(e: { payload: unknown }) => void> = [];
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    listen: vi.fn((event: string, cb: (e: { payload: unknown }) => void) => {
      if (event === "chan-items") itemsListeners.push(cb);
      return Promise.resolve(() => {});
    }),
  }),
}));

import { invoke } from "@tauri-apps/api/core";
import { ChanError, chan, decodeFail, decodeItem, remaining, type CallError, type Item, type Piece } from "../../../src/comms/inward/chan";
import { budgetWithin } from "../../../src/frontend/ui/ipc/chan-caller";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { REPO_ROOT } from "../../test-support/repo-root";
import { stripComments } from "../../test-support/strip-comments";
import { nonEmpty } from "../../test-support/non-empty";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;

async function failOf(p: Promise<unknown>): Promise<CallError> {
  try {
    await p;
  } catch (e) {
    expect(e, "失败必须是 ChanError（分好层的那一个）").toBeInstanceOf(ChanError);
    return (e as ChanError).error;
  }
  throw new Error("期望失败，却成功了");
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("〔C4a〕webview 通道客户端", () => {
  it("★ 壳交回的失败（金标准那四种 ＋ 那一句 ＋ 详情）经 `chan_call` 一跳照样解回三层，详情原样上身", async () => {
    const golden = JSON.parse(
      readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/chan-webview-fail.golden.json"), "utf8"),
    ) as Record<string, object>;
    for (const [k, raw] of Object.entries(golden)) {
      invokeMock.mockRejectedValueOnce({ ...raw, said: `句 ${k}`, detail: `详情 ${k}` });
      const e = await chan.call("devbox", "op", new Uint8Array(), budgetWithin(5_000)).then(
        () => null,
        (x: unknown) => x,
      );
      expect(e, k).toBeInstanceOf(ChanError);
      expect((e as ChanError).error, k).toEqual(decodeFail(raw));
      expect((e as ChanError).detail, k).toBe(`详情 ${k}`);
    }
  });

  it("★★ 金标准：Rust 造的那四种失败形状，TS 逐个解回 `§3.3.1` 的三层", () => {
    const golden = JSON.parse(
      readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/chan-webview-fail.golden.json"), "utf8"),
    ) as Record<string, unknown>;
    expect(Object.keys(golden).sort(), "金标准的档数变了 —— 两侧要同拍改").toEqual(
      ["hop", "ours", "refused", "unsupported"],
    );
    expect(decodeFail(golden.hop)).toEqual({
      layer: "hop",
      at: { idx: 1, tag: "wait" },
      reach: "Unknown",
      why: "Overrun",
    });
    expect(decodeFail(golden.unsupported)).toEqual({ layer: "peer", why: "unsupported" });
    const refused = decodeFail(golden.refused);
    expect(refused.layer === "peer" && refused.why === "refused").toBe(true);
    if (refused.layer === "peer" && refused.why === "refused") {
      expect(new TextDecoder().decode(refused.body)).toBe('{"code":"no"}');
    }
    expect(decodeFail(golden.ours)).toEqual({ layer: "ours", why: "Misuse" });
  });

  it("★ 本侧在等的满了（`Full`）是传输层一格，不是形状错", () => {
    expect(decodeFail({ err: { Hop: { idx: 1, tag: "write", reach: "NotSent", why: "Full" } }, body: [] })).toEqual({
      layer: "hop",
      at: { idx: 1, tag: "write" },
      reach: "NotSent",
      why: "Full",
    });
  });

  it("★ 期限已过：照样交 monitor、`leftMs` 是 0（后端那一跳一个字节都不发由 monitor 守）；它回的那一句与详情原样上身", async () => {
    const said = copyText("rsChanSaid.hop.expired");
    invokeMock.mockRejectedValue({ err: { Hop: { idx: 0, tag: "write", reach: "NotSent", why: "Overrun" } }, body: [], said, detail: "D" });
    let thrown: unknown;
    await chan.call("devbox", "op", new Uint8Array([1]), { until: performance.now() - 1 }).catch((e: unknown) => (thrown = e));
    expect((invokeMock.mock.calls[0][1] as { leftMs: number }).leftMs).toBe(0);
    expect(thrown).toBeInstanceOf(ChanError);
    const e = thrown as ChanError;
    expect(e.error).toEqual({ layer: "hop", at: { idx: 0, tag: "write" }, reach: "NotSent", why: "Overrun" });
    expect([e.message, e.detail]).toEqual([said, "D"]);
  });

  it("★ 过线的是「还剩多少」：钟定住时 `leftMs` 恰是给的毫秒，绝对时刻不上线", async () => {
    invokeMock.mockResolvedValue(new Uint8Array([7]).buffer);
    const clock = vi.spyOn(performance, "now").mockReturnValue(1_000);
    await chan.call("<local>", "op", new Uint8Array(), budgetWithin(5_000));
    clock.mockRestore();
    const args = invokeMock.mock.calls[0][1] as { leftMs: number; origin: string; op: string };
    expect(invokeMock.mock.calls[0][0]).toBe("chan_call");
    expect(args.origin).toBe("<local>");
    expect(args.op).toBe("op");
    expect(args.leftMs).toBe(5_000);
    expect(remaining({ until: performance.now() - 10 }), "过了期限不许是负数").toBe(0);
  });

  it("★ 出口声明（view）原样搬进 `chan_call` 的那一格，不进载荷；没给 ⇒ `null`", async () => {
    invokeMock.mockResolvedValue(new Uint8Array([7]).buffer);
    const view = { omit: { record: ["blocks[type=tool_use].input"] } };
    const payload = new Uint8Array([1, 2, 3]);
    await chan.call("<local>", "op", payload, budgetWithin(5_000), view);
    await chan.call("<local>", "op", payload, budgetWithin(5_000));
    const [withView, without] = invokeMock.mock.calls.map((c) => c[1] as { view: unknown; payload: number[] });
    expect(withView.view).toEqual(view);
    expect(withView.payload, "声明不许塞进载荷").toEqual([1, 2, 3]);
    expect(without.view).toBeNull();
  });

  it("〔NET2〕那台的能力事实：做不到的每一条是「op · 码 · 那一句」三格（那一句 monitor 写好）；形状不对 ⇒ 当作没把握", async () => {
    invokeMock.mockImplementation((cmd: string, args: { origin?: string }) =>
      Promise.resolve(
        cmd !== "chan_offer"
          ? null
          : args.origin === "net2-m"
            ? { ops: ["kill", "slow"], unavailable: [["kill", "no_tmux", "net2-m 无 tmux"]] }
            : { ops: ["kill"], unavailable: [["kill", "no_tmux"]] },
      ),
    );
    const offer = await chan.offer("net2-m");
    expect(offer).toEqual({ ops: ["kill", "slow"], unavailable: [["kill", "no_tmux", "net2-m 无 tmux"]] });
    expect(chan.cachedOffer("net2-m")).toEqual(offer);
    expect(await chan.offer("net2-old"), "少了那一句的一形不收").toBeNull();
  });

  it("`chan_call` 那一跳只带地址 · 操作名 · 载荷 · 出口声明 · 还剩多少", async () => {
    invokeMock.mockResolvedValue(new Uint8Array([7]).buffer);
    await chan.call("devbox", "op", new Uint8Array([1]), budgetWithin(5_000));
    expect(Object.keys(invokeMock.mock.calls[0][1] as object).sort()).toEqual(["leftMs", "op", "origin", "payload", "view"]);
  });

  it("★ 载荷两个方向逐字节原样（含 NUL 与非 UTF-8 字节）", async () => {
    const out = new Uint8Array([0, 0xff, 0xfe, 0x80, 123]);
    const back = new Uint8Array([0xc3, 0x28, 0, 255]);
    invokeMock.mockResolvedValue(back.buffer);
    const got = await chan.call("devbox", "op", out, budgetWithin(5_000));
    expect([...got]).toEqual([...back]);
    const sent = invokeMock.mock.calls[0][1] as { payload: number[] };
    expect(sent.payload).toEqual([...out]);
  });

  it("★ 解不出来的拒绝（IPC 自己的报错串 / 认不出的形状）一律 `ours/Broken`，不猜", async () => {
    for (const raw of [
      "command chan_call not found",
      null,
      { err: "SomethingNew", body: [] },
      { err: { Hop: { idx: 1, tag: "teleport", reach: "Sent", why: "Dropped" } }, body: [] },
      { err: "Refused", body: [256] },
    ]) {
      invokeMock.mockRejectedValueOnce(raw);
      expect(await failOf(chan.call("devbox", "op", new Uint8Array(), budgetWithin(5_000))), JSON.stringify(raw)).toEqual({
        layer: "ours",
        why: "Broken",
      });
    }
  });

  it("★ 成员不解释载荷：`chan.ts` 生产段零 `JSON.parse` / `JSON.stringify`（正控：调用方那一侧命中）", () => {
    const code = (rel: string): string => stripComments(readFileSync(resolve(REPO_ROOT, rel), "utf8"), "ts");
    const jsonUses = (c: string): number => (c.match(/\bJSON\.(?:parse|stringify)\s*\(/g) ?? []).length;
    expect(
      jsonUses(code("src/frontend/ui/ipc/chan-caller.ts")) + jsonUses(code("src/frontend/ui/ipc/decode.ts")),
      "正控：调用方那一侧恰好两处（`chan-caller.ts::jsonBody` 的 stringify · `decode.ts::decodeJson` 的 parse）",
    ).toBe(2);
    expect(jsonUses(code("src/comms/inward/chan.ts")), "通道成员自己解释了载荷 ——：载荷是不透明字节").toBe(0);
  });
});

// ════════════════════════════════════════════════════════════════════════════
// `subscribe` 那一半
//
// （`Item` 五个变体；「丢必须说」「`Gap` 必须在流里的原位」）·
//  `§3.3.5`「`call` 会失败、`subscribe` 不会」。
// ════════════════════════════════════════════════════════════════════════════

/** 往交格事件里投一次（`{sub, items}`）。 */
function deliver(sub: number, items: unknown[]): void {
  nonEmpty(itemsListeners);
  for (const l of itemsListeners) l({ payload: { sub, items } });
}

/** 取最近一次 `chan_subscribe` 用的编号（本侧给的）。 */
function lastSubId(): number {
  const calls = invokeMock.mock.calls.filter((c) => c[0] === "chan_subscribe");
  nonEmpty(calls);
  return (calls[calls.length - 1][1] as { id: number }).id;
}

describe("〔CF2〕webview 通道客户端 · subscribe", () => {
  it("★★ S5 金标准：Rust 造的那八种格，TS 逐个解回 `§3.3.4` 的 `Item`", () => {
    const golden = JSON.parse(
      readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/chan-webview-items.golden.json"), "utf8"),
    ) as { sub: number; items: unknown[] };
    expect(golden.items.length, "金标准的格数变了 —— 两侧要同拍改").toBe(8);
    const want: Item[] = [
      { t: "frame", seq: 7, body: '{"line":{"x":1}}' },
      { t: "gap", fromSeq: 8, toSeq: 12 },
      { t: "gap", fromSeq: 13, toSeq: null }, // 知道丢了、不知道丢到哪
      { t: "unseen", at: { idx: 1, tag: "open" }, why: "Unreachable" },
      { t: "seen", from: null },
      { t: "seen", from: Uint8Array.from([1, 2]) },
      { t: "closed", by: { peer: '{"code":"no-such-stream"}' } },
      { t: "closed", by: { ours: "Broken" } },
    ];
    expect(golden.items.map(decodeItem)).toEqual(want);
    // 解不出的：认不出的标签 · 缺字段 · 倒着的 gap · 越界字节
    for (const bad of [
      { t: "frame", seq: 1 },
      { t: "frame", seq: -1, body: "" },
      { t: "gap", from_seq: 5, to_seq: 3 },
      { t: "unseen", idx: 1, tag: "sleep", why: "Dropped" },
      { t: "seen", from: [256] },
      { t: "closed_by_ours", why: "Tired" },
      { t: "nope" },
      null,
    ]) {
      expect(decodeItem(bad), JSON.stringify(bad)).toBeNull();
    }
  });

  it("★ S5 编号 · 往回说：先记 sink 再登记；本编号的格交给它、别的编号不交；want / stop 各恰好一次 IPC", async () => {
    invokeMock.mockResolvedValue(undefined);
    const got: Item[][] = [];
    const sub = await chan.subscribe("<local>", "session-lines", null, 5, (items) => got.push(items));
    const id = lastSubId();
    expect(invokeMock.mock.calls.filter((c) => c[0] === "chan_subscribe")[0][1]).toEqual({
      origin: "<local>",
      kind: "session-lines",
      from: null,
      want: 5,
      id,
    });
    deliver(id, [{ t: "frame", seq: 0, body: "x" }]);
    deliver(id + 1000, [{ t: "frame", seq: 0, body: "别人的" }]);
    expect(got).toEqual([[{ t: "frame", seq: 0, body: "x" }]]);
    sub.want(3);
    expect(invokeMock.mock.calls.filter((c) => c[0] === "chan_want")).toEqual([
      ["chan_want", { id, more: 3 }],
    ]);
    sub.stop();
    sub.stop();
    sub.want(9);
    expect(invokeMock.mock.calls.filter((c) => c[0] === "chan_stop")).toEqual([["chan_stop", { id }]]);
    expect(invokeMock.mock.calls.filter((c) => c[0] === "chan_want").length, "撤了之后还在报 credit").toBe(1);
    deliver(id, [{ t: "frame", seq: 1, body: "y" }]);
    expect(got.length, "撤了之后还在交格（本地撤单是立即的）").toBe(1);
  });

  it("★ S5 解不出：一格解不出 ⇒ 前面解得出的照交、末尾补 `closed{ours: Broken}`，并撤掉这条", async () => {
    invokeMock.mockResolvedValue(undefined);
    const got: Item[][] = [];
    await chan.subscribe("box", "session-lines", null, 5, (items) => got.push(items));
    const id = lastSubId();
    deliver(id, [{ t: "frame", seq: 0, body: "a" }, { t: "what" }, { t: "frame", seq: 1, body: "b" }]);
    expect(got).toEqual([[{ t: "frame", seq: 0, body: "a" }, { t: "closed", by: { ours: "Broken" } }]]);
    expect(invokeMock.mock.calls.filter((c) => c[0] === "chan_stop")).toEqual([["chan_stop", { id }]]);
    deliver(id, [{ t: "frame", seq: 2, body: "c" }]);
    expect(got.length).toBe(1);
  });

  it("★ S5 信用报不上去：`chan_want` 抛了 ⇒ 原位交一格 `closed{ours: Broken}`、撤单、之后的格不再交", async () => {
    // 〔`chan_want` 失败被吞 ⇒ 订阅拿不到信用，静默停流〕
    // 要求：「`subscribe` 不会失败」—— 说不了的在流里原位说。
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "chan_want") throw new Error("ipc down");
      return undefined;
    });
    const got: Item[][] = [];
    const sub = await chan.subscribe("<local>", "session-lines", null, 5, (items) => got.push(items));
    const id = lastSubId();
    deliver(id, [{ t: "frame", seq: 0, body: "a" }]);
    sub.want(1);
    await new Promise((r) => setTimeout(r, 0));
    expect(got).toEqual([[{ t: "frame", seq: 0, body: "a" }], [{ t: "closed", by: { ours: "Broken" } }]]);
    expect(invokeMock.mock.calls.filter((c) => c[0] === "chan_stop")).toEqual([["chan_stop", { id }]]);
    deliver(id, [{ t: "frame", seq: 1, body: "b" }]);
    sub.want(1);
    await new Promise((r) => setTimeout(r, 0));
    expect(got.length, "撤了之后还在交格 / 又说了一遍").toBe(2);
    expect(invokeMock.mock.calls.filter((c) => c[0] === "chan_want").length, "撤了之后还在报 credit").toBe(1);
  });

  it("★ S5 不失败：登记那一跳抛了 ⇒ 原位交 `closed{ours: Broken}`，`subscribe` 本身照常返回", async () => {
    invokeMock.mockRejectedValue(new Error("ipc down"));
    const got: Item[][] = [];
    const sub = await chan.subscribe("<local>", "session-lines", null, 5, (items) => got.push(items));
    expect(got).toEqual([[{ t: "closed", by: { ours: "Broken" } }]]);
    expect(typeof sub.want).toBe("function");
  });
});

/**
 * 「流」那一半（`chan.stream`）：一条流一条 Channel（`chan_stream` 的 `on`）。往这边来的：字节原样（`ArrayBuffer`）· 额度 `{credit}` ·
 * 结束 `{end: null | Fail}`（`chan/webview.rs` 那一段）；往那边说的三条命令各恰好一次。
 */
describe("〔A111-2〕webview 通道客户端 · stream", () => {
  /** 最近一次 `chan_stream` 交出去的那一格（带 `on` 那条 Channel）。 */
  function opened(): { id: number; on: { onmessage: ((v: unknown) => void) | null } } {
    const call = invokeMock.mock.calls.filter((c) => c[0] === "chan_stream").at(-1);
    if (call === undefined) throw new Error("没开流");
    return call[1] as { id: number; on: { onmessage: ((v: unknown) => void) | null } };
  }
  function push(v: unknown): void {
    const on = opened().on.onmessage;
    if (on === null) throw new Error("Channel 没人听");
    on(v);
  }
  const bytesOf = (s: string): ArrayBuffer => new TextEncoder().encode(s).buffer as ArrayBuffer;
  const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
  const tick = () => new Promise((r) => setTimeout(r, 0));

  it("★ 开：`chan_stream` 带入参 · 期限 · 一开始能收多少 · 编号与那条 Channel", async () => {
    invokeMock.mockResolvedValue(undefined);
    await chan.stream("devbox", "screen-view", new TextEncoder().encode('{"screen":"s1"}'), budgetWithin(5000), () => {});
    const a = opened() as unknown as Record<string, unknown>;
    expect(a.origin).toBe("devbox");
    expect(a.op).toBe("screen-view");
    expect(a.payload).toEqual(Array.from(new TextEncoder().encode('{"screen":"s1"}')));
    expect(typeof a.leftMs).toBe("number");
    expect(a.credit).toBeGreaterThan(0);
  });

  it("★ 收：字节原样交给调用方、当场还同样多的额度；好好关了 ⇒ 恰好一次结束", async () => {
    invokeMock.mockResolvedValue(undefined);
    const got: Piece[] = [];
    await chan.stream("<local>", "screen-view", new Uint8Array(), budgetWithin(5000), (p) => got.push(p));
    const { id } = opened();
    push(bytesOf("RFB"));
    push({ end: null });
    push(bytesOf("late"));
    push({ end: null });
    expect(got).toEqual([
      { t: "bytes", bytes: new TextEncoder().encode("RFB") },
      { t: "end", error: null, said: "", detail: "" },
    ]);
    expect(calls("chan_stream_credit")).toEqual([{ id, more: 3 }]);
  });

  it("★ 写：额度用完就等，来了额度才接着发；一段超了额度切开发", async () => {
    invokeMock.mockResolvedValue(undefined);
    const s = await chan.stream("<local>", "screen-view", new Uint8Array(), budgetWithin(5000), () => {});
    const { id } = opened();
    const sent = s.send(new TextEncoder().encode("abcdef"));
    await tick();
    expect(calls("chan_stream_bytes"), "还没额度一个字节都不发").toEqual([]);
    push({ credit: 4 });
    await tick();
    expect(calls("chan_stream_bytes")).toEqual([{ id, body: Array.from(new TextEncoder().encode("abcd")) }]);
    push({ credit: 10 });
    await sent;
    expect(calls("chan_stream_bytes")).toEqual([
      { id, body: Array.from(new TextEncoder().encode("abcd")) },
      { id, body: Array.from(new TextEncoder().encode("ef")) },
    ]);
  });

  it("★ 几次 `send` 同时：排成一条、字节不交错；都在等额度时都叫得醒", async () => {
    invokeMock.mockResolvedValue(undefined);
    const s = await chan.stream("<local>", "screen-view", new Uint8Array(), budgetWithin(5000), () => {});
    const { id } = opened();
    const a = s.send(new TextEncoder().encode("aaaa"));
    const b = s.send(new TextEncoder().encode("bb"));
    await tick();
    push({ credit: 3 });
    await tick();
    push({ credit: 3 });
    await Promise.all([a, b]);
    expect(calls("chan_stream_bytes")).toEqual([
      { id, body: Array.from(new TextEncoder().encode("aaa")) },
      { id, body: Array.from(new TextEncoder().encode("a")) },
      { id, body: Array.from(new TextEncoder().encode("bb")) },
    ]);
    const c = s.send(new Uint8Array([1]));
    const d = s.send(new Uint8Array([2]));
    s.close();
    await expect(c).rejects.toBeInstanceOf(ChanError);
    await expect(d).rejects.toBeInstanceOf(ChanError);
  });

  it("★ 带原因关：解回三层，带那一句与复制详情；关之后 `send` 抛", async () => {
    invokeMock.mockResolvedValue(undefined);
    const got: Piece[] = [];
    const s = await chan.stream("<local>", "screen-view", new Uint8Array(), budgetWithin(5000), (p) => got.push(p));
    push({ end: { err: { Ours: "Broken" }, body: [], said: "坏了", detail: "d" } });
    expect(got).toEqual([{ t: "end", error: { layer: "ours", why: "Broken" }, said: "坏了", detail: "d" }]);
    await expect(s.send(new Uint8Array([1]))).rejects.toBeInstanceOf(ChanError);
  });

  it("★ 本端关：`chan_stream_shut` 恰好一次；认不出的一条 ⇒ 当坏了收、告诉那边", async () => {
    invokeMock.mockResolvedValue(undefined);
    const s = await chan.stream("<local>", "screen-view", new Uint8Array(), budgetWithin(5000), () => {});
    const { id } = opened();
    s.close();
    s.close();
    expect(calls("chan_stream_shut")).toEqual([{ id, ok: true }]);

    const got: Piece[] = [];
    await chan.stream("<local>", "screen-view", new Uint8Array(), budgetWithin(5000), (p) => got.push(p));
    const second = opened().id;
    push({ what: 1 });
    expect(got).toEqual([{ t: "end", error: { layer: "ours", why: "Broken" }, said: "", detail: "" }]);
    expect(calls("chan_stream_shut").at(-1)).toEqual({ id: second, ok: false });
  });

  it("★ 开不成：抛 `ChanError`（三层 · 那一句），同 `call`", async () => {
    invokeMock.mockRejectedValue({ err: "Refused", body: [123, 125], said: "屏不在", detail: "" });
    const e = await chan.stream("<local>", "screen-view", new Uint8Array(), budgetWithin(5000), () => {}).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ChanError);
    expect((e as ChanError).error).toEqual({ layer: "peer", why: "refused", body: new Uint8Array([123, 125]) });
    expect((e as ChanError).message).toBe("屏不在");
  });
});
