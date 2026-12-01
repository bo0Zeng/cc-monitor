/**
 * 界面说终端管理读命令（`src/frontend/ui/features/sessions/terminals/terminal-reads.ts`）的判据：抓一屏（`terminal-preview`）· 按 tmux 名先认终端再抓。
 *
 * | 性质 | 判据 |
 * |---|---|
 * | 解码器读得懂后端真出的成品（跨语言金样 `terminals.golden.json`，后端 `terminals_tests` 对拍同一份）；空屏是合法的成功 | 「金样」 |
 * | 这边要用的格缺 / 类型不对 ⇒ 抛；多出来的格照收（那几条命令只加不改） | 「形状」 |
 * | 请求只按名单里的句柄 / 会话 ID 指，要带颜色的成品；本机照样经通道问 | 「发出去」 |
 * | 拒绝码（取自金样）逐码一句、两两不同、带名字与后端原话；认不出的码不上屏 | 「拒绝码」 |
 * | 只有 tmux 名在手 ⇒ 先问名单认出那一行、再按句柄抓；名单里没有 ⇒ 说不在名单 | 「按名字」 |
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn(), failToast: vi.fn(), undoToast: vi.fn(), recentToasts: vi.fn(() => []) }));

import { invoke } from "@tauri-apps/api/core";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { ChanError } from "../../../src/comms/inward/chan";
import { previewShot, releaseInput, rowsOf, sendToTerminal, sentOf, shotOf, takeInput } from "../../../src/frontend/ui/features/sessions/terminals/terminal-reads";
import { endRows } from "../../../src/frontend/ui/features/sessions/terminals/terminals-board-reads";
import { failToast, toast } from "../../../src/frontend/ui/kit/toast";
import type { BoardRow } from "../../../src/frontend/ui/generated/BoardRow";
import type { Preview } from "../../../src/frontend/ui/generated/sessions/Preview";
import type { Sent } from "../../../src/frontend/ui/generated/sessions/Sent";
import type { TerminalsList } from "../../../src/frontend/ui/generated/sessions/TerminalsList";
import { REPO_ROOT } from "../../test-support/repo-root";
import { chanArgsJson, chanReply, refusedReply, UNSUPPORTED, NO_CHANNEL, type ChanCallArgs } from "../../test-support/chan-fake";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { nonEmpty } from "../../test-support/non-empty";
import { WALL_CEILING_MS } from "../../test-support/wall-ceiling";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;

const golden = JSON.parse(readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/terminals.golden.json"), "utf8")) as Record<
  string,
  { reply: Record<string, unknown>; codes: string[] }
>;
const PREVIEW = golden["terminal-preview"];
const LIST = golden["terminals-list"];

beforeEach(() => {
  invokeMock.mockReset();
  vi.mocked(toast).mockClear();
  vi.mocked(failToast).mockClear();
});

function sentCalls(): [string, string, unknown][] {
  return invokeMock.mock.calls
    .filter(([cmd]) => cmd === "chan_call")
    .map(([, a]) => {
      const args = a as ChanCallArgs;
      return [args.origin, args.op, chanArgsJson(args)];
    });
}

/** 按 op 答：成品 ⇒ 字节；失败值 ⇒ 抛。 */
function answer(by: Record<string, { ok: unknown } | { fail: unknown }>): void {
  invokeMock.mockImplementation(async (cmd: string, a: ChanCallArgs) => {
    if (cmd !== "chan_call") throw new Error(`没想到会调 ${cmd}`);
    const r = by[a.op];
    if (r === undefined) throw new Error(`没想到会问 ${a.op}`);
    if ("ok" in r) return chanReply(r.ok);
    throw r.fail;
  });
}

async function failureOf(act: () => Promise<unknown>): Promise<ChanError> {
  try {
    await act();
  } catch (e) {
    expect(e, "抛的不是 ChanError —— 调用方拿不到那一句").toBeInstanceOf(ChanError);
    return e as ChanError;
  }
  throw new Error("本该失败却成功了");
}
const saidBy = async (origin: string): Promise<string> => (await failureOf(() => previewShot(origin, { sid: "sid-a" }))).message;

describe("抓一屏：金样与形状", () => {
  it("★★ 金样：后端真出的成品读得出（每行 `text` 用换行接起来，颜色段原样）", () => {
    const lines = (PREVIEW.reply.lines as { text: string }[]).map((l) => l.text);
    nonEmpty(lines);
    expect(shotOf(PREVIEW.reply as unknown as Preview).text).toBe(lines.join("\n"));
    expect(shotOf(PREVIEW.reply as unknown as Preview).lines[0].spans).toEqual([{ from: 0, to: 4, fg: "red", bold: true }]);
  });

  it("★ 名单：金样读得出句柄与 tmux 名", () => {
    const rows = rowsOf(LIST.reply as unknown as TerminalsList);
    expect(rows.length).toBe((LIST.reply.terminals as unknown[]).length);
    expect(rows.every((r) => r.terminal !== "" && r.name !== "")).toBe(true);
  });

  it("★ 名单（终端页要的几格）：会话 ID · 连着几个终端窗口 · 输入在谁手里 · 能不能送（后端写好的那一句原样）", () => {
    const rows = rowsOf(LIST.reply as unknown as TerminalsList);
    expect(rows[0]).toMatchObject({ terminal: "tmux-1-1", sid: "sid-a", clients: 1, input: "shared", programExited: false, inputNo: null });
    expect(rows[1]).toMatchObject({ terminal: "tmux-3", sid: null, clients: 0, inputNo: (LIST.reply.terminals as { can: { input: { said: string } } }[])[1].can.input.said });
    expect(rows[1].inputNo).not.toBe("");
    // 有会话、前台已回到 shell 的那一行（金样第三行，`state` 是后端的码）⇒ 「程序已退出」。
    expect(rows[2]).toMatchObject({ terminal: "tmux-2-2", programExited: true });
  });

  it("★ 抓一屏连指纹与时刻；送字送键的三种回话（取自金样）都读得出", () => {
    const shot = shotOf(PREVIEW.reply as unknown as Preview);
    expect([shot.screen, shot.atText]).toEqual([PREVIEW.reply.screen, PREVIEW.reply.captured_at_text]);
    expect(shot.lines[0].spans, "抓一屏要连颜色段一起交给画面").toEqual([{ from: 0, to: 4, fg: "red", bold: true }]);
    const INPUT = golden["terminal-input"] as unknown as { replies: { note: string }[] };
    const note = INPUT.replies.map((r) => r.note);
    expect(note.every((n) => typeof n === "string" && n !== ""), "三种结局都带后端写好的整句").toBe(true);
    expect(INPUT.replies.map((r) => sentOf(r as unknown as Sent))).toEqual([
      { result: "delivered", note: note[0], acts: [] },
      { result: "refused", note: note[1], said: (INPUT.replies[1] as unknown as { said: string }).said, screen: "0000000000000000", acts: ["retry", "recapture"] },
      { result: "unsure", note: note[2], acts: ["recapture"] },
    ]);
    expect(sentOf({ result: "refused", why: "ambiguous", note: "S-整句", acts: ["retry"] }), "原因那一句缺 ⇒ 落「被拒」").toEqual({ result: "refused", note: "S-整句", said: copyText("reason.code.refused"), screen: null, acts: ["retry"] });
  });

  it("★ 送字带句柄 · 字 · 回车 · 看到的那一屏的指纹；送键只带键", async () => {
    answer({ "terminal-input": { ok: { result: "delivered" } } });
    await sendToTerminal("devbox", "tmux-1", { text: "/usage", enter: true }, "fp1");
    await sendToTerminal("devbox", "tmux-1", { key: "esc" }, null);
    expect(sentCalls()).toEqual([
      ["devbox", "terminal-input", { terminal: "tmux-1", text: "/usage", enter: true, seen_screen: "fp1" }],
      ["devbox", "terminal-input", { terminal: "tmux-1", key: "esc" }],
    ]);
  });
});

describe("抓一屏：发出去", () => {
  it("★ 按句柄 / 会话 ID 指、要带颜色的成品；本机照样经通道问", async () => {
    answer({ "terminal-preview": { ok: PREVIEW.reply } });
    await previewShot("devbox", { sid: "sid-a" });
    await previewShot(LOCAL, { terminal: "tmux-1" });
    expect(sentCalls()).toEqual([
      ["devbox", "terminal-preview", { sid: "sid-a", color: true }],
      [LOCAL, "terminal-preview", { terminal: "tmux-1", color: true }],
    ]);
  });
});

describe("抓一屏：失败怎么说", () => {
  it("★★ 通道没成（不在 · 后端旧 · 无应答 · 撤了）：那一句都是 monitor 写的、原样上屏，界面不按层另写（怎么说归 `chan/said.rs`）", async () => {
    for (const fail of [
      NO_CHANNEL,
      UNSUPPORTED,
      { err: { Hop: { idx: 1, tag: "wait", reach: "Unknown", why: "Overrun" } }, body: [], said: "壳·无应答", detail: "" },
      { err: { Ours: "Cancelled" }, body: [], said: "壳·已取消", detail: "" },
    ]) {
      answer({ "terminal-preview": { fail } });
      expect(await saidBy(LOCAL)).toBe(fail.said);
    }
  });

  it("★ 结果未知那一句带［刷新］：点了问那台对齐一次（`resync`）；别的几层不带", async () => {
    type Fixable = ChanError & { action?: { label: string; run: () => void } };
    answer({ "terminal-preview": { fail: { err: { Hop: { idx: 1, tag: "wait", reach: "Unknown", why: "Overrun" } }, body: [] } } });
    const e: Fixable = await failureOf(() => previewShot("devbox", { sid: "sid-a" }));
    expect(e.action?.label).toBe(copyText("accountChip.menu.refresh"));
    const asked: string[] = [];
    invokeMock.mockImplementation(async (_cmd: string, a: ChanCallArgs) => {
      asked.push(`${a.origin}:${a.op}`);
      return chanReply({ added: 0, removed: 0, retagged: 0, caught_up: 0, watchers: 1 });
    });
    e.action!.run();
    await vi.waitFor(() => expect(asked).toEqual(["devbox:resync"]), { timeout: WALL_CEILING_MS });
    answer({ "terminal-preview": { fail: UNSUPPORTED } });
    expect(((await failureOf(() => previewShot("devbox", { sid: "sid-a" }))) as Fixable).action).toBeUndefined();
  });

  it("★★ 拒绝码（取自金样）：那台写好的那一句原样上屏、复制详情带码（逐码一句由后端判：`said_tests.rs`）", async () => {
    nonEmpty(PREVIEW.codes);
    for (const code of PREVIEW.codes) {
      answer({ "terminal-preview": { fail: refusedReply(code, `S-${code}`) } });
      const e = await failureOf(() => previewShot("devbox", { sid: "sid-a" }));
      expect(e.message).toBe(`S-${code}`);
      expect(e.detail, "复制详情里没有码").toContain(code);
    }
  });

});

describe("结束 · 接管 · 交还：都按名单里的句柄说那台", () => {
  it("★★ 结束所选两台各一行 ⇒ 只发一发、发给本机（`terminals-end`，照选中的先后交句柄）；那一句照回包摆", async () => {
    const reply = { results: [], said: "S-合好的那一句", failed: true, lines: ["S-行"], copyDetail: "S-详情" };
    answer({ "terminals-end": { ok: reply } });
    const pick = (origin: string, terminal: string, title: string) => ({ origin, row: { terminal, title } as BoardRow });
    await endRows([pick("devbox", "m-7f3a", "甲"), pick(LOCAL, "tmux-1", "乙")], async () => true);
    expect(sentCalls()).toEqual([
      [LOCAL, "terminals-end", { items: [{ machine: "devbox", terminal: "m-7f3a" }, { machine: LOCAL, terminal: "tmux-1" }] }],
    ]);
    expect(vi.mocked(failToast)).not.toHaveBeenCalled();
    expect(vi.mocked(toast).mock.calls.at(-1)?.[0]).toBe("S-合好的那一句");
    expect(vi.mocked(toast).mock.calls.at(-1)?.[2]).toMatchObject({ level: "error", more: ["S-行"], detail: "S-详情" });
  });

  it("★ 不确认 ⇒ 一发都不发；问不到本机后端 ⇒ 说一句、不抛", async () => {
    const pick = { origin: "devbox", row: { terminal: "m-1", title: "甲" } as BoardRow };
    await endRows([pick], async () => false);
    expect(sentCalls()).toEqual([]);
    answer({ "terminals-end": { fail: refusedReply("bad_args", "S-bad_args") } });
    await endRows([pick], async () => true);
    expect(sentCalls()).toHaveLength(1);
    const [title, e] = vi.mocked(failToast).mock.calls.at(-1) ?? [];
    expect(title).toBe(copyText("terminalsView.select.end"));
    expect((e as Error).message).toBe("S-bad_args");
  });

  it("★ 接管 · 交还交句柄，回那一行此刻的输入那一格；送字不再带 `take`（「接管再送」那一支删了）", async () => {
    const held = { kind: "held", holder: { mine: true } };
    answer({ "terminal-take-input": { ok: { input: held } }, "terminal-release-input": { ok: { input: { kind: "held", holder: { mine: false } } } } });
    expect(await takeInput("devbox", "m-1")).toEqual(held);
    expect((await releaseInput("devbox", "m-1")).kind).toBe("held");
    answer({ "terminal-input": { ok: { result: "delivered" } } });
    await sendToTerminal("devbox", "m-1", { text: "hi", enter: false }, null);
    expect(sentCalls()).toEqual([
      ["devbox", "terminal-take-input", { terminal: "m-1" }],
      ["devbox", "terminal-release-input", { terminal: "m-1" }],
      ["devbox", "terminal-input", { terminal: "m-1", text: "hi", enter: false }],
    ]);
  });
});
