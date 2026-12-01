// 工具结果那一行的首行预览是核心出的一格（`results[id].preview`，截法只在核心一处：`agents/claudecode/steps.rs::preview_of`）。
// 出口省掉 `blocks[type=tool_result].content`（`omit` 声明）之后，结果那一行照样写「输出 · 预览」；界面自己不从正文里截。
// 标题打头那一格取文案表（不写英文字面量），后面接后端写好的几格，用 `kit.text.sep` 连。
import { describe, it, expect } from "vitest";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { renderMessage } from "../../../../src/frontend/ui/features/sessions/record/cards/index";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
import type { LineRecord } from "../../../../src/frontend/ui/generated/sessions/LineRecord";

const ctx = () => ({
  parentPath: "/p/s.jsonl",
  origin: LOCAL,
  toolUseNames: new Map(),
  toolUseElements: new Map(),
  pendingToolResults: new Map(),
  lazy: false,
});
const use = {
  agent: "claude",
  t: "reply",
  id: "a1",
  at: "2026-01-01T00:00:00.000Z",
  blocks: [{ type: "tool_use", id: "t1", name: "Bash" }],
  steps: { t1: { tool: "Bash", arg: "ls", known: true } },
  autoReply: false,
  draw: "steps",
  human: false,
} as unknown as LineRecord;
const result = (content: unknown, preview?: string): LineRecord =>
  ({
    agent: "claude",
    t: "said",
    id: "r1",
    at: "2026-01-01T00:00:01.000Z",
    who: { speaker: { kind: "toolResult" }, text: "" },
    blocks: [{ type: "tool_result", for: "t1", isError: false, ...(content === undefined ? {} : { content }) }],
    results: { t1: { ok: true, ...(preview === undefined ? {} : { preview }) } },
    draw: "steps",
    human: false,
  }) as unknown as LineRecord;

function summaryOf(res: LineRecord): string {
  const c = ctx();
  renderMessage(use, c as never);
  renderMessage(res, c as never);
  const host = c.toolUseElements.get("t1") as HTMLElement | undefined;
  expect(host, "台子没建出那一步的卡 —— 下面恒空").toBeDefined();
  return host!.querySelector(".block-tool-result-inline > .block-summary")?.textContent ?? "";
}

const SEP = copyText("kit.text.sep");
const titled = (...parts: string[]): string => parts.join(SEP);

/** 结果那一条（出错 · 尾巴 · 大小可调）。 */
const resultOf = (o: { preview?: string; error?: string; isError?: boolean; bytes?: number; sizeText?: string }): LineRecord =>
  ({
    agent: "claude",
    t: "said",
    id: "r1",
    at: "2026-01-01T00:00:01.000Z",
    who: { speaker: { kind: "toolResult" }, text: "" },
    blocks: [{ type: "tool_result", for: "t1", isError: o.isError ?? false, bytes: o.bytes ?? 0, sizeText: o.sizeText ?? "" }],
    results: { t1: { ok: !o.isError, ...(o.preview === undefined ? {} : { preview: o.preview }), ...(o.error === undefined ? {} : { error: o.error }) } },
    draw: "steps",
    human: false,
  }) as unknown as LineRecord;

/** 找不到调用（这一份里没读到 tool_use）那一条独立条的标题；`name` ⇒ 这一份记录里认得那次调用的名字。 */
function loneSummaryOf(res: LineRecord, name?: string): string {
  const c = ctx();
  if (name !== undefined) c.toolUseNames.set("t1", { name });
  const r = renderMessage(res, c as never) as { kind: string; element?: HTMLElement; units?: HTMLElement[] };
  const els = r.kind === "card" ? [r.element!] : r.kind === "steps" ? r.units! : [];
  const host = document.createElement("div");
  host.append(...els);
  const s = host.querySelector(".block-tool-result > .block-summary");
  expect(s, "台子没建出独立条 —— 下面恒空").not.toBeNull();
  return s!.textContent ?? "";
}

describe("结果那一行的首行预览", () => {
  it("★ 正文被出口省掉了 ⇒ 预览照样来自核心那一格", () => {
    expect(summaryOf(result(undefined, "第一行"))).toBe(titled(copyText("stream.result.output"), "第一行"));
  });

  it("★ 标题打头那一格照文案表、几格用 kit.text.sep 连：出错带尾巴 ⇒ 尾巴；只有大小 ⇒ 大小；什么都没有 ⇒ 只那一格", () => {
    expect(summaryOf(resultOf({ isError: true, error: "核心·退出码 2", preview: "核心·第一行" })), "出错带尾巴").toBe(titled("核心·退出码 2", "核心·第一行"));
    expect(summaryOf(resultOf({ isError: true })), "出错没尾巴").toBe(copyText("stream.result.error"));
    expect(summaryOf(resultOf({ bytes: 2048, sizeText: "核心·2 KB" })), "只有大小").toBe(titled(copyText("stream.result.output"), "核心·2 KB"));
    expect(summaryOf(resultOf({})), "什么都没有").toBe(copyText("stream.result.output"));
  });

  it("★ 独立条（找不到调用）：认得那次调用 ⇒ 工具名打头；认不得 ⇒ 文案表那一条；不写英文字面量", () => {
    expect(loneSummaryOf(resultOf({ preview: "核心·第一行" }), "Bash")).toBe(titled("Bash", "核心·第一行"));
    expect(loneSummaryOf(resultOf({ isError: true, error: "核心·出错", preview: "核心·第一行" }))).toBe(
      titled(copyText("stream.result.tool"), "核心·出错", "核心·第一行"),
    );
  });

  it("★ 界面不自己截：正文在、核心没给预览（结果是空的）⇒ 不从正文里截出一行", () => {
    expect(summaryOf(result([{ type: "text", text: "不该出现" }]))).not.toContain("不该出现");
  });
});
