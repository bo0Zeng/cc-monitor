// **「Claude 在等你决定」这两张卡不许被折叠 —— 这条承诺此前零覆盖。**
//
// # 怎么发现的
//
// 按「测试从未引用过的生产模块」筛（前端 116 个生产 .ts 里有 5 个），
// `cards/interactive.ts` 排在里面，而它导出的 `isInteractiveTool` 是个**纯谓词、有判断**。
// 先核缺口：把 `agent-profile.ts` 的 `interactiveTools` **清空**（等于这两个工具重新被折进
// 过程那几步）—— `npm test` / `npx vitest run`（1277）/ `tsc` **三个门禁全绿**。
//
// 它的后果不是「样式变了」：`interactive.ts` 头注逐字写着，折叠会让
// **「用户看不出有问题在等他，误以为 LLM 还在输出」**。
//
// # 为什么这里**可以**把两个工具名写死，而上一条（bash 折叠阈值）不行
//
// 上一条钉的是**调参值**（30 行折叠 / 头部 20 行）——写死会让判据变成那个数的第二份副本，
// 合法微调就误红。**本条钉的是需求本身**：这两个工具之所以要特殊对待，是因为它们
// 「在等用户决定」，那不是可调的，是这条功能存在的理由。
// ⇒ 判据里写 `AskUserQuestion` / `ExitPlanMode` **就是需求的落点**。
//
// 〔判定只在后端〕「哪个工具算交互工具」今天住那台后端的适配层（`agents/claudecode/cards.rs`，
// 判据 `tests/backend/agents/claudecode/cards_tests.rs` 逐名钉着这两个），随 assistant 记录的 `toolCards` 带来；
// 界面这一半只剩「**照卡型办**」：卡型是 `interactive` ⇒ 整条消息走 `kind: "card"`（不进过程那几步），没有卡型 ⇒ 过程里的几步。
import { describe, it, expect } from "vitest";
import { buildInteractiveCard, settleInteractive } from "../../../../src/frontend/ui/features/sessions/record/cards/interactive";
import { renderMessage } from "../../../../src/frontend/ui/features/sessions/record/cards/index";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
import type { LineRecord } from "../../../../src/frontend/ui/generated/sessions/LineRecord";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import type { StepAsk } from "../../../../src/frontend/ui/generated/sessions/StepAsk";

describe("交互等待类工具：不许被折进过程那几步", () => {
  const ctx = () => ({
    parentPath: "/p/s.jsonl",
    origin: LOCAL,
    toolUseNames: new Map(),
    toolUseElements: new Map(),
    pendingToolResults: new Map(),
    lazy: false,
  });
  const ask = (cards: Record<string, string> | undefined, draw: "card" | "steps"): LineRecord =>
    ({
      agent: "claude",
      t: "reply",
      id: "a",
      at: "2026-01-01T00:00:00.000Z",
      blocks: [{ type: "tool_use", id: "t1", name: "AskUserQuestion", input: { questions: [{ question: "q?", options: [{ label: "x" }] }] } }],
      autoReply: false,
      draw,
      human: false,
      ...(cards ? { cards } : {}),
    }) as never;

  it("★ 后端说这是交互卡（`toolCards` 里是 `interactive`）⇒ 默认可见的一张卡，不进过程那几步", () => {
    expect(renderMessage(ask({ t1: "interactive" }, "card"), ctx() as never).kind, "问题卡被折叠 = 用户看不出有问题在等他").toBe("card");
  });

  it("★ 反向：没有卡型 ⇒ 普通的几步（界面不按工具名自己判 —— 否则上一条恒真、等于没判据）", () => {
    expect(renderMessage(ask(undefined, "steps"), ctx() as never).kind).toBe("steps");
  });
});

describe("交互卡：按核心那一格（`steps[id].ask`）建，不认入参；没有那一格一律 throw，由调用方回退通用折叠卡", () => {
  // **双层防御的外层是 throw** —— 若它改成「静默渲染一张空卡」，用户会看到一张什么都没有的卡而不是通用工具卡。
  // 入参形状不对时核心不出那一格（`tests/backend/agents/claudecode/steps_tests.rs::questions_and_plans_come_out_as_their_own_cell`）。
  const opts = { lazy: false };
  const asked = (question: string, labels: string[]): StepAsk => ({
    kind: "questions",
    questions: [{ question, multi: false, options: labels.map((label) => ({ label })) }],
  });

  it("没有那一格 → throw（调用方据此走通用路径）", () => {
    expect(() => buildInteractiveCard(undefined, opts)).toThrow(/no ask cell/);
  });

  it("★ 正路要真渲染出来（否则上面全是 throw，等于只测了失败路径）", () => {
    const el = buildInteractiveCard(asked("选哪个方案", ["甲案", "乙案"]), opts);
    const text = el.textContent ?? "";
    expect(text).toContain("选哪个方案");
    expect(text).toContain("甲案");
    expect(text).toContain("乙案");
    // 「在等你」这件事必须是**看得见的**，不只是结构上分了一类。
    expect(text).toContain(copyText("beSession.needs.answer"));
  });

  it("★ 出口省掉 `tool_use.input` 之后（`omit` 声明）：交互卡照样建成提问卡，不退成通用工具卡", () => {
    const rec = {
      agent: "claude",
      t: "reply",
      id: "a",
      at: "2026-01-01T00:00:00.000Z",
      blocks: [{ type: "tool_use", id: "t1", name: "AskUserQuestion" }],
      cards: { t1: "interactive" },
      steps: { t1: { tool: "AskUserQuestion", known: true, ask: asked("改哪一处", ["甲"]) } },
      autoReply: false,
      draw: "card",
      human: false,
    } as unknown as LineRecord;
    const ctx = { parentPath: "/p/s.jsonl", origin: LOCAL, toolUseNames: new Map(), toolUseElements: new Map(), pendingToolResults: new Map(), lazy: false };
    const r = renderMessage(rec, ctx as never);
    expect(r.kind).toBe("card");
    const el = (r as { element: HTMLElement }).element;
    expect(el.querySelector(".block-ask")?.textContent).toContain("改哪一处");
  });

  // 计划正文是后端解析好的树（`md_core::parse`），卡照树排、与回复正文卡同一套（`md-view`）。
  const M = { w: 900, h: 700, d: 0, items: [{ t: "g" as const, f: "Math-Italic", u: 0x61, x: 0, y: 700, s: 1000 }] };
  const PLAN_DOC = { blocks: [{ t: "h" as const, level: 2, k: ["甲的步骤"] }, { t: "p" as const, k: ["甲 ", { t: "m" as const, tex: "a", m: M }] }], segs: [] };
  it("★ 计划卡照后端交的树排：标题 · 段落 · 行内公式都在，不再有原文", () => {
    const el = buildInteractiveCard({ kind: "plan", doc: PLAN_DOC, title: { waiting: "w", approved: "a", kept: "k" } }, opts);
    const body = el.querySelector(".block-plan-body")!;
    expect(body.querySelector("h2")?.textContent).toBe("甲的步骤");
    expect(body.querySelector("[data-math=inline] svg text")?.textContent).toBe("a");
    expect(body.textContent).toContain("甲");
  });

  const plan = () => {
    const el = buildInteractiveCard({ kind: "plan", doc: PLAN_DOC, title: { waiting: "w", approved: "a", kept: "k" } }, opts);
    settleInteractive(el, { ok: true, answer: { kind: "approved" }, text: "" });
    return el;
  };
  it("★ 答了之后（B7）：提问卡标题换「提问」、底行写后端读出的结果（已选「…」· 已批准 · 未批准），被选项高亮；不印英文原句", () => {
    const ask = buildInteractiveCard(asked("选哪个方案", ["甲案", "乙案"]), opts);
    settleInteractive(ask, { ok: true, answer: { kind: "picked", options: ["乙案"] }, text: copyText("interactive.done.picked", { option: "乙案" }) });
    expect(ask.querySelector(".block-ask-title")?.textContent).toBe(copyText("interactive.ask.done"));
    expect(ask.querySelector(".block-interactive-done")?.textContent).toBe(copyText("interactive.done.picked", { option: "乙案" }));
    expect([...ask.querySelectorAll(".ask-option.is-chosen")].map((li) => (li as HTMLElement).dataset.optionLabel)).toEqual(["乙案"]);
    expect(plan().textContent).not.toMatch(/User has/);
  });

  it("★ 拒了 · 没成 ⇒ 底行就是核心写的那一句（`StepResult.text`，同过程那一步），卡上不另有一套字", () => {
    const no = buildInteractiveCard(asked("选哪个方案", ["甲案", "乙案"]), opts);
    settleInteractive(no, { ok: false, rejected: true, text: "核心·拒了那一句" });
    expect(no.querySelector(".block-interactive-done")?.textContent).toBe("核心·拒了那一句");
    const bad = buildInteractiveCard(asked("选哪个方案", ["甲案", "乙案"]), opts);
    settleInteractive(bad, { ok: false, text: "核心·没成那一句" });
    expect(bad.querySelector(".block-interactive-done")?.textContent).toBe("核心·没成那一句");
  });

  it("★ 计划卡的标题照核心写的那一句（状态格打头）：等批准 ⇒ 批了换「已批准」那一句 · 没批换「继续规划」那一句；界面不写一个字", () => {
    const title = { waiting: "核心·等批准 · 计划", approved: "核心·已批准 · 计划", kept: "核心·未批准 · 继续规划" };
    const card = () => buildInteractiveCard({ kind: "plan", doc: PLAN_DOC, title }, opts);
    const t = (el: HTMLElement) => el.querySelector(".block-plan-title")?.textContent;
    const a = card();
    expect(t(a), "还没答").toBe(title.waiting);
    settleInteractive(a, { ok: true, answer: { kind: "approved" }, text: copyText("interactive.done.approved") });
    expect(t(a), "批了").toBe(title.approved);
    expect(a.querySelector(".block-interactive-done"), "标题已经说了，不另起底行").toBeNull();
    const k = card();
    settleInteractive(k, { ok: false, rejected: true, text: "" });
    expect(t(k), "没批 ⇒ 继续规划").toBe(title.kept);
    expect(k.querySelector(".block-interactive-done")).toBeNull();
  });
});
