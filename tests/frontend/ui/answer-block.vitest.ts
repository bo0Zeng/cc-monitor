/**
 * 答题块（`src/frontend/ui/features/sessions/asks/answer-block.ts`）：会话在等批准 / 回答 / 批计划时，消息流末尾展开的那一块。
 *
 * - 只排版：选项的字、样子（`look`）、段（`row`）、带不带每题的答（`picks`）、要不要附话、题目，全照核心那一份 `needs.ask`（跨语言金样 `needs-ask.golden.json`，Rust 造）；
 * - 分段照 `row`：批准是允许一族 · 拒绝一族两行，批计划 · 有题的提问一行；红字照 `look: danger`（今天只有「拒绝并停下」）· 幽灵样式照 `look: ghost`；
 * - 交互：点一项即答；要附话的原地换输入框（Enter 交 · Esc 回）；数字键只在焦点在块里时生效；出现不抢焦点；
 * - 别处先答了（回包 `result: "gone"`）⇒ 块淡出、留核心那一句、重读；
 * - 界面答不了（`ask: null`：只能在终端里答 · 挡着终端的那一条，后台子 agent 的或 Codex 的，写「在终端里答」）⇒ 只写核心那一句，不给答的按钮。
 * - 收起：头一行常驻 ＋［收起］；收着只记在这个块里（每个会话收着的是哪一条请求），换上来新的一条 ⇒ 展开；
 * - 多题：只展开正在答的那一题，别的收成一行；题目长了折三行 ＋［展开全文］。
 *
 * 夹具只造结构；字一律取自金样或文案表。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { AnswerBlock, type AnswerHost, type AnswerOutcome } from "../../../src/frontend/ui/features/sessions/asks/answer-block";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { Ask, Needs } from "../../../src/frontend/ui/features/sessions/session-reads";
import { liveFace } from "../../test-support/session-faces";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { fmtDur } from "../../../src/frontend/ui/duration-format";
import { nonEmpty } from "../../test-support/non-empty";
import { productionTsFiles } from "../../test-support/production-sources";
import { stripComments } from "../../test-support/strip-comments";
import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";

// Esc 只经层栈那一处（补充说明那一格开着时那一层）：起派发（同主窗口启动时）。
dispatcher.applyOverrides({});
dispatcher.start();

const ASKS = JSON.parse(readFileSync(resolve(__dirname, "../../__fixtures__/needs-ask.golden.json"), "utf8")) as Record<"approve" | "subAgent" | "plan" | "question", Ask>;
const NOW = Date.parse("2026-10-11T12:00:00Z");
/** 脸上会走的那一截从几时起（已等多久只照它）。 */
const FROM = NOW - 12_000;
const WAITED = fmtDur(12);

/** 脸上带的那一份（定格的：不带已等多久）。 */
function needs(ask: Ask | null, over: Partial<Needs> = {}): Needs {
  return { kind: "approve", tool: "Bash", call: "toolu_1", what: "w", text: "核心·等批准", head: "核心·等批准 · Bash", headCode: null, tone: "need", rank: 1, sinceMs: null, ask, manualText: ask ? null : "核心·只能在终端里答", ...over };
}

/** 在等人 ⇒ 脸带那一份 ＋ 会走的那一截；不在等 ⇒ 在跑那一张脸。会话事实里没有在等的那一份。 */
function tab(n: Needs | null, sid = "s1"): Tab {
  const face = n ? { ...liveFace("needs_you"), needs: n, clock: { text: "核心·等 · {dur}", from: FROM } } : liveFace("working");
  return { sessionId: sid, origin: LOCAL, face } as unknown as Tab;
}

/** 脸上上一条请求收场的那一格（`face.askEnd`：后端写好的那一句 · 留不留着 · 收的是哪一条请求，缺省是批准那一条）。 */
function ended(t: Tab, said: string, stays: boolean, id: string = ASKS.approve.id): Tab {
  return { ...t, face: { ...t.face!, askEnd: { id, said, stays } } } as unknown as Tab;
}

function rig(t: Tab | null, outcome: AnswerOutcome = { kind: "answered" }) {
  let cur = t;
  const answers: unknown[] = [];
  const host = {
    active: () => cur,
    answer: vi.fn(async (_t: Tab, req: unknown): Promise<AnswerOutcome> => {
      answers.push(req);
      return outcome;
    }),
    reread: vi.fn<(sid: string) => void>(),
    toast: vi.fn<(title: string, detail?: string) => void>(),
    room: vi.fn<(px: number) => void>(),
  } satisfies AnswerHost;
  const b = new AnswerBlock(host);
  document.body.append(b.el);
  b.render(NOW);
  return { b, host, answers, set: (x: Tab | null) => (cur = x) };
}

/** 按钮上的字（数字键那一枚键帽不算）。 */
const label = (x: Element) => [...x.childNodes].filter((n) => n.nodeName !== "KBD").map((n) => n.textContent).join("");
const rows = (b: AnswerBlock) => [...b.el.querySelectorAll<HTMLElement>("[data-row]")].map((r) => [r.dataset.row, [...r.querySelectorAll("button")].map(label)]);
const btn = (b: AnswerBlock, text: string) => [...b.el.querySelectorAll("button")].find((x) => label(x) === text)!;
const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  document.body.innerHTML = "";
});

describe("甲1 批准一步", () => {
  it("★ 头一行是核心那一格 · 已等多久 · 命令全文不截 · 允许一族一行、拒绝一族另起一行，字一个不改", () => {
    const { b } = rig(tab(needs(ASKS.approve)));
    expect(b.el.hidden).toBe(false);
    expect(b.el.querySelector("[data-part=head]")!.textContent).toContain("核心·等批准 · Bash");
    expect(b.el.querySelector("[data-part=since]")!.textContent).toBe(copyText("askBlock.head.since", { waited: WAITED }));
    expect(b.el.querySelector("pre")!.textContent).toBe(ASKS.approve.detail);
    const c = ASKS.approve.choices.map((x) => x.text);
    expect(rows(b)).toEqual([
      ["main", [c[0], c[1], c[2]]],
      ["hold", [c[3], copyText("askBlock.choice.more", { label: c[4] }), c[5]]],
    ]);
  });

  it("★ 哪一项进哪一段照核心给的 `row`，不按选项 id 认", () => {
    const moved = { ...ASKS.approve, choices: ASKS.approve.choices.map((x) => (x.id === "always-1" ? { ...x, row: "hold" as const } : x)) };
    const { b } = rig(tab(needs(moved)));
    const c = moved.choices.map((x) => x.text);
    expect(rows(b)).toEqual([
      ["main", [c[0], c[1]]],
      ["hold", [c[2], c[3], copyText("askBlock.choice.more", { label: c[4] }), c[5]]],
    ]);
  });

  it("★ 一色一义：主选项只第一颗、红字只「拒绝并停下」那一颗；数字键标在允许那一行", () => {
    const { b } = rig(tab(needs(ASKS.approve)));
    const kinds = [...b.el.querySelectorAll<HTMLButtonElement>("button[data-choice]")].map((x) => [x.dataset.choice, x.dataset.kind, x.dataset.key ?? "", x.querySelector("kbd")?.textContent ?? ""]);
    expect(kinds).toEqual([
      ["allow", "primary", "1", "1"],
      ["always-0", "secondary", "2", "2"],
      ["always-1", "secondary", "3", "3"],
      ["deny", "secondary", "", ""],
      ["deny-note", "secondary", "", ""],
      ["deny-stop", "danger-text", "", ""],
    ]);
  });

  it("★ 每颗的样子照核心给的 `look`：不认选项 id、不按次序挑主按钮", () => {
    const look = { allow: "plain", "always-0": "main", deny: "danger", "deny-stop": "ghost" } as const;
    const swapped = { ...ASKS.approve, choices: ASKS.approve.choices.map((x) => (x.id in look ? { ...x, look: look[x.id as keyof typeof look] } : x)) };
    const { b } = rig(tab(needs(swapped)));
    const kinds = Object.fromEntries([...b.el.querySelectorAll<HTMLButtonElement>("button[data-choice]")].map((x) => [x.dataset.choice, x.dataset.kind]));
    expect([kinds["allow"], kinds["always-0"], kinds["deny"], kinds["deny-stop"]]).toEqual(["secondary", "primary", "danger-text", "ghost"]);
  });

  it("★ 点一项即答：交回核心给的 ask id 与选项 id；答出去后等重读（块还在、按钮进行中不可再点）", async () => {
    const { b, answers } = rig(tab(needs(ASKS.approve)));
    btn(b, ASKS.approve.choices[1].text).click();
    await flush();
    expect(answers).toEqual([{ ask: ASKS.approve.id, choice: "always-0" }]);
    btn(b, ASKS.approve.choices[0].text).click();
    await flush();
    expect(answers.length, "答出去了 ⇒ 不再交第二次").toBe(1);
  });

  it("★ 数字键只在焦点在块里时生效；块出现不抢焦点", async () => {
    const outside = document.createElement("button");
    document.body.append(outside);
    outside.focus();
    const { b, answers } = rig(tab(needs(ASKS.approve)));
    expect(document.activeElement, "出现不抢焦点").toBe(outside);
    outside.dispatchEvent(new KeyboardEvent("keydown", { key: "2", bubbles: true }));
    await flush();
    expect(answers).toEqual([]);
    btn(b, ASKS.approve.choices[0].text).focus();
    b.el.querySelector("button")!.dispatchEvent(new KeyboardEvent("keydown", { key: "3", bubbles: true }));
    await flush();
    expect(answers).toEqual([{ ask: ASKS.approve.id, choice: "always-1" }]);
  });

  it("★ 不在等了（没挂请求的那一种）⇒ 收起、不留痕；换成下一条 ⇒ 换上来（挂着请求的被别处答掉见甲7）", () => {
    const r = rig(tab(needs(null)));
    r.set(tab(null));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount]).toEqual([true, 0]);
    r.set(tab(needs(ASKS.plan, { kind: "plan", head: "核心·等批准计划" })));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=head]")!.textContent).toContain("核心·等批准计划");
  });
});

describe("甲2 拒绝并说明（note: required）", () => {
  it("★ 原地换成输入框：Enter 交、带上那句话；空的不交；Esc 回到选项", async () => {
    const { b, answers } = rig(tab(needs(ASKS.approve)));
    btn(b, copyText("askBlock.choice.more", { label: ASKS.approve.choices[4].text })).click();
    const input = b.el.querySelector<HTMLInputElement>("input[data-note]")!;
    expect(input).not.toBeNull();
    expect(document.activeElement).toBe(input);
    expect(b.el.querySelector("[data-row=main]"), "选项那两行收起").toBeNull();
    expect([...b.el.querySelectorAll("[data-part=scroll] button")].map(label), "头一行那颗［收起］不算").toEqual([ASKS.approve.choices[4].text, copyText("kit.dialog.cancel")]);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    expect(answers, "必附话的空着不交").toEqual([]);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
    expect(b.el.querySelector("input[data-note]")).toBeNull();
    expect(b.el.querySelector("[data-row=main]")).not.toBeNull();
    btn(b, copyText("askBlock.choice.more", { label: ASKS.approve.choices[4].text })).click();
    const again = b.el.querySelector<HTMLInputElement>("input[data-note]")!;
    again.value = "先只删 tmp";
    again.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    expect(answers).toEqual([{ ask: ASKS.approve.id, choice: "deny-note", note: "先只删 tmp" }]);
  });
});

describe("甲3 回答提问", () => {
  const q = () => rig(tab(needs(ASKS.question, { kind: "answer", head: "核心·等回答", askHead: "核心·等回答 · 两题" })));

  it("★ 每题照原样排：题头（多选的标多选）· 题目 · 选项与说明 · 末尾一格「其他…」；头一行带几题", () => {
    const { b } = q();
    expect(b.el.querySelector("[data-part=head]")!.textContent, "照抄核心写好的抬头").toContain("核心·等回答 · 两题");
    const qs = [...b.el.querySelectorAll<HTMLElement>("[data-question]")];
    expect(qs.map((x) => x.querySelector("[data-part=qhead]")?.textContent)).toEqual(ASKS.question.questions.map((x) => x.head));
    expect(qs.map((x) => x.querySelector("[data-part=qtext]")?.textContent)).toEqual(ASKS.question.questions.map((x) => x.text));
    expect(qs[0].querySelectorAll("[data-option]").length).toBe(ASKS.question.questions[0].options.length);
    expect(qs[0].textContent).toContain("warm");
    expect(qs[0].querySelector<HTMLInputElement>("input[data-other]")!.placeholder).toBe(copyText("askBlock.question.other"));
    expect(b.el.querySelector("pre"), "提问那一种不另出全文块").toBeNull();
    expect(rows(b)).toEqual([["main", ASKS.question.choices.map((x) => x.text)]]);
  });

  it("★ 每题都答了「提交答案」才可点；单选换着点只留一项；多选可几项；自由文本算答；按题 id 交 picks", async () => {
    const { b, answers } = q();
    const submit = btn(b, ASKS.question.choices[0].text);
    expect(submit.getAttribute("aria-disabled")).toBe("true");
    const [q0, q1] = [...b.el.querySelectorAll<HTMLElement>("[data-question]")];
    const opt = (el: HTMLElement, i: number) => el.querySelectorAll<HTMLElement>("[data-option]")[i];
    opt(q0, 0).click();
    opt(q0, 1).click();
    expect([...q0.querySelectorAll("[data-option][aria-checked=true]")].length, "单选只留一项").toBe(1);
    expect(submit.getAttribute("aria-disabled")).toBe("true");
    opt(q1, 0).click();
    opt(q1, 1).click();
    expect(submit.getAttribute("aria-disabled")).toBeNull();
    submit.click();
    await flush();
    expect(answers).toEqual([{ ask: ASKS.question.id, choice: "answer", picks: { q0: { options: ["q0o1"], text: "" }, q1: { options: ["q1o0", "q1o1"], text: "" } } }]);
  });

  it("★ 带不带每题的答照核心给的 `picks`，不认 answer 这个 id", async () => {
    const swapped = { ...ASKS.question, choices: ASKS.question.choices.map((x) => ({ ...x, picks: x.id === "dismiss" })) };
    const { b, answers } = rig(tab(needs(swapped, { kind: "answer", head: "核心·等回答" })));
    expect(btn(b, swapped.choices[1].text).getAttribute("aria-disabled"), "带 picks 的那一颗才等每题都答").toBe("true");
    expect(btn(b, swapped.choices[0].text).getAttribute("aria-disabled")).toBeNull();
    btn(b, swapped.choices[0].text).click();
    await flush();
    expect(answers).toEqual([{ ask: swapped.id, choice: "answer" }]);
  });

  it("单选写了自由文本 ⇒ 不再算选了哪一项；只写自由文本也算答", async () => {
    const { b, answers } = q();
    const [q0, q1] = [...b.el.querySelectorAll<HTMLElement>("[data-question]")];
    q0.querySelectorAll<HTMLElement>("[data-option]")[0].click();
    const other = q0.querySelector<HTMLInputElement>("input[data-other]")!;
    other.value = "PURPLE";
    other.dispatchEvent(new Event("input", { bubbles: true }));
    const o1 = q1.querySelector<HTMLInputElement>("input[data-other]")!;
    o1.value = "Kiwi";
    o1.dispatchEvent(new Event("input", { bubbles: true }));
    btn(b, ASKS.question.choices[0].text).click();
    await flush();
    expect(answers).toEqual([{ ask: ASKS.question.id, choice: "answer", picks: { q0: { options: [], text: "PURPLE" }, q1: { options: [], text: "Kiwi" } } }]);
  });
});

describe("甲4 批计划 · 甲5 子 agent", () => {
  it("★ 批计划：四项一行（核心给的序与字），附话可选的那一项点开输入框、空着也能交", async () => {
    const { b, answers } = rig(tab(needs(ASKS.plan, { kind: "plan", head: "核心·等批准计划" })));
    const c = ASKS.plan.choices;
    expect(rows(b)).toEqual([["main", [c[0].text, c[1].text, c[2].text, copyText("askBlock.choice.more", { label: c[3].text })]]]);
    expect(b.el.querySelector("pre")!.textContent).toBe(ASKS.plan.detail);
    btn(b, copyText("askBlock.choice.more", { label: c[3].text })).click();
    b.el.querySelector<HTMLInputElement>("input[data-note]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    expect(answers).toEqual([{ ask: ASKS.plan.id, choice: "plan-keep" }]);
  });

  it("★ 子 agent：头上标照抄核心写好的谁要批", () => {
    const { b } = rig(tab(needs({ ...ASKS.subAgent, choices: ASKS.approve.choices })));
    expect(b.el.querySelector("[data-part=tag]")!.textContent).toBe(ASKS.subAgent.run!.text);
  });

  it("标上的字一个不拼：换一句就照摆那一句", () => {
    const { b } = rig(tab(needs({ ...ASKS.subAgent, run: { id: "a1", text: "核心·谁要批" } })));
    expect(b.el.querySelector("[data-part=tag]")!.textContent).toBe("核心·谁要批");
  });
});

describe("在等的那一份只从脸上读", () => {
  it("★ 脸带那一份 ⇒ 照它画（会话事实里没有也照画）；脸换成另一份 ⇒ 当场换上来", () => {
    const r = rig(tab(needs(ASKS.approve)));
    expect(r.b.el.querySelectorAll("button[data-choice]").length).toBe(ASKS.approve.choices.length);
    r.set(tab(needs(ASKS.plan, { kind: "plan" })));
    r.b.render(NOW);
    expect(r.b.el.querySelectorAll("button[data-choice]").length).toBe(ASKS.plan.choices.length);
  });

  it("★ 脸说在等却不带那一份 ⇒ 不画（手上别处留着的旧的一份不作数）", () => {
    const stale = { sessionId: "s1", origin: LOCAL, face: liveFace("needs_you"), needs: needs(ASKS.approve) } as unknown as Tab;
    const r = rig(stale);
    expect([r.b.el.hidden, r.b.el.querySelectorAll("button").length]).toEqual([true, 0]);
  });

  it("★ 已等多久只照脸上会走的那一截的起点（那一份定格、不带已等）", () => {
    const r = rig(tab(needs(ASKS.approve)));
    r.b.render(NOW + 60_000);
    expect(r.b.el.querySelector("[data-part=since]")!.textContent).toBe(copyText("askBlock.head.since", { waited: fmtDur(72) }));
  });

  it("★ 前端生产源码里只有需手动那本账那一行读 `sinceMs`（脸这一侧的起点只住会走的那一截；注释里提到不算读）", () => {
    const hits = productionTsFiles("src/frontend/ui")
      .filter((s) => !s.file.includes("/generated/") && /\bsinceMs\b/.test(stripComments(s.text, "ts")))
      .map((s) => s.file.replace(/^.*src\/frontend\/ui\//, ""));
    expect(hits).toEqual(["features/sessions/asks/needs-panel.ts"]);
  });
});

describe("甲6 只能在终端里答 · 甲7 别处先答了", () => {
  it("★ 没挂上请求 ⇒ 只写核心那一句（为什么在这里答不了），块里一颗按钮都没有（终端只在「⋯」里当逃生口）", () => {
    const { b } = rig(tab(needs(null, { head: "核心·等批准 · 信任工作区" })));
    expect(b.el.querySelector("[data-part=manual]")!.textContent).toBe("核心·只能在终端里答");
    expect(b.el.querySelectorAll("button").length).toBe(0);
  });

  it("★ 点了才知道别处先答了 ⇒ 块淡出、按钮不可点、下面留一行核心那一句、随后重读；重读把请求收了 ⇒ 块收起、那一行还在", async () => {
    const r = rig(tab(needs(ASKS.approve)), { kind: "gone", said: "核心·已在终端答过或已关闭" });
    btn(r.b, ASKS.approve.choices[0].text).click();
    await flush();
    expect(r.b.el.dataset.gone).toBe("true");
    expect([...r.b.el.querySelectorAll("button")].every((x) => x.getAttribute("aria-disabled") === "true")).toBe(true);
    expect(r.b.el.querySelector("[data-part=gone]")!.textContent).toBe("核心·已在终端答过或已关闭");
    expect(r.host.toast, "那一句留在块里，不另弹 toast").not.toHaveBeenCalled();
    expect(r.host.reread).toHaveBeenCalledWith("s1");
    r.set(tab(null));
    r.b.render(NOW);
    expect(r.b.el.hidden).toBe(false);
    expect(r.b.el.querySelectorAll("button").length, "块收起").toBe(0);
    expect(r.b.el.querySelector("[data-part=gone]")!.textContent).toBe("核心·已在终端答过或已关闭");
  });

  it("★ 没点、请求在别处被答掉（重读里没了它）⇒ 块收起、留一行会话事实里后端写好的那一句；下一条请求来了 ⇒ 换上来；切走 ⇒ 不留", () => {
    const r = rig(tab(needs(ASKS.approve)));
    r.set(ended(tab(null), "核心·已在终端答过或已关闭", false));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.querySelectorAll("button").length]).toEqual([false, 0]);
    expect(r.b.el.querySelector("[data-part=gone]")!.textContent, "照后端那一句，不在这里兜底").toBe("核心·已在终端答过或已关闭");
    r.b.render(NOW + 5_000);
    expect(r.b.el.querySelector("[data-part=gone]"), "一直留着").not.toBeNull();
    r.set(tab(needs(ASKS.plan, { kind: "plan" })));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")).toBeNull();
    expect(r.b.el.querySelectorAll("button[data-choice]").length).toBe(ASKS.plan.choices.length);
    r.set(tab(null));
    r.b.render(NOW);
    r.set(tab(null, "s2"));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount], "切到别的会话 ⇒ 不留").toEqual([true, 0]);
  });

  it("★ 脸先说不在等、收场那份事实还在路上（手上还是上一条的那一句）⇒ 不拿上一条的；这一条的那一句到了 ⇒ 留那一行", () => {
    // 上一条请求早收过场：手上那份事实里那一格是上一条的那一句。
    const prev = { said: "核心·上一条那一句", stays: false, id: "ask-prev" };
    const r = rig(ended(tab(needs(ASKS.approve)), prev.said, prev.stays, prev.id));
    // 终端那边答了、那一家马上转忙：脸那一帧先到，重读的事实还在路上。
    r.set(ended(tab(null), prev.said, prev.stays, prev.id));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount], "块照脸收起、不拿上一条的那一句").toEqual([true, 0]);
    r.set(ended(tab(null), "核心·已有人答过", false));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")?.textContent).toBe("核心·已有人答过");
  });

  it("★ 收场那一格照它收的是哪一条认：跟上一条一字不差、中间没见过空的，是这一条的就照留", () => {
    const said = "核心·已有人答过";
    const r = rig(ended(tab(needs(ASKS.approve)), said, false, "ask-prev"));
    r.set(tab(null));
    r.b.render(NOW);
    expect(r.b.el.hidden, "那一句还在路上 ⇒ 先不画").toBe(true);
    r.set(ended(tab(null), said, false));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")?.textContent).toBe(said);
  });

  it("★ 画上这一条时事实里还没有收场那一格，之后读到的是上一条的（id 不是这一条）⇒ 不拿它当这一条的", () => {
    const r = rig(tab(needs(ASKS.approve)));
    r.set(ended(tab(null), "核心·上一条那一句", false, "ask-prev"));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount], "上一条的那一句不画").toEqual([true, 0]);
    r.set(ended(tab(null), "核心·已有人答过", false));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")?.textContent).toBe("核心·已有人答过");
  });

  it("★ 等收场那份事实的当口下一条请求先来了 ⇒ 照常换上来；它再被别处答掉 ⇒ 留它的那一句", () => {
    const r = rig(tab(needs(ASKS.approve)));
    r.set(tab(null));
    r.b.render(NOW);
    r.set(tab(needs(ASKS.plan, { kind: "plan" })));
    r.b.render(NOW);
    expect(r.b.el.querySelectorAll("button[data-choice]").length).toBe(ASKS.plan.choices.length);
    r.set(ended(tab(null), "核心·计划那一条已有人答过", false, ASKS.plan.id));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")?.textContent).toBe("核心·计划那一条已有人答过");
  });

  it("★ 没人答、那台替人答了 ⇒ 留的那一行是核心那一句（不是「已在别处答过」）；切走再回来还在；下一条请求来了才换掉", () => {
    const said = "核心·10m 无人答 · 已自动答：继续";
    const auto = (n: Needs | null, sid = "s1"): Tab => (n ? tab(n, sid) : ended(tab(n, sid), said, true, ASKS.question.id));
    const r = rig(auto(needs(ASKS.question, { kind: "answer" })));
    r.set(auto(null));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.querySelectorAll("button").length]).toEqual([false, 0]);
    expect(r.b.el.querySelector("[data-part=gone]")!.textContent).toBe(said);
    r.set(tab(null, "s2"));
    r.b.render(NOW);
    expect(r.b.el.hidden).toBe(true);
    r.set(auto(null));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")!.textContent, "切回来照会话事实那一格画").toBe(said);
    r.set(auto(needs(ASKS.plan, { kind: "plan" })));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")).toBeNull();
  });

  it("★ 替人答了的那一行只照脸上那一格：这一端没画过那条请求也照画；挂上 B 那一下脸上那一格清掉、B 在这里答掉 ⇒ 不画 A 那一句", async () => {
    const said = "核心·10m 无人答 · 已自动答：继续";
    const r = rig(ended(tab(null), said, true, ASKS.question.id));
    expect(r.b.el.querySelector("[data-part=gone]")?.textContent, "A 那一句留着（这一端没画过 A 也照画）").toBe(said);
    // 挂上 B：那台挂上那一下清掉收场那一格，脸上不带。
    r.set(tab(needs(ASKS.approve)));
    r.b.render(NOW);
    btn(r.b, ASKS.approve.choices[0].text).click();
    await flush();
    r.set(ended(tab(null), "核心·已有人答过", false));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount], "B 是这里答掉的，不拿 A 的那一句").toEqual([true, 0]);
  });

  it("★ 自己答出去的那一条被收了 ⇒ 块收起、不留那一行（会话事实里那一句是给别的出口的，不留着）", async () => {
    const r = rig(tab(needs(ASKS.approve)));
    btn(r.b, ASKS.approve.choices[0].text).click();
    await flush();
    r.set(ended(tab(null), "核心·已有人答过", false));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount]).toEqual([true, 0]);
  });

  it("★ 后端没说那条请求怎么收的场 ⇒ 块收起、什么都不留（不自己补一句）", () => {
    const r = rig(tab(needs(ASKS.approve)));
    r.set(tab(null));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount]).toEqual([true, 0]);
  });

  it("★ 不留着的那一句只在画着的那条没了的那一下说：切走再回来不再画", () => {
    const r = rig(tab(needs(ASKS.approve)));
    r.set(ended(tab(null), "核心·已有人答过", false));
    r.b.render(NOW);
    expect(r.b.el.querySelector("[data-part=gone]")!.textContent).toBe("核心·已有人答过");
    r.set(tab(null, "s2"));
    r.b.render(NOW);
    r.set(ended(tab(null), "核心·已有人答过", false));
    r.b.render(NOW);
    expect([r.b.el.hidden, r.b.el.childElementCount]).toEqual([true, 0]);
  });

  it("没答成（别的原因）⇒ 块照旧可答、说一声", async () => {
    const { b, host, answers } = rig(tab(needs(ASKS.approve)), { kind: "failed", said: "核心·该项不可选", detail: "d" });
    btn(b, ASKS.approve.choices[0].text).click();
    await flush();
    expect(host.toast).toHaveBeenCalledWith("核心·该项不可选", "d");
    expect(b.el.dataset.gone).toBeUndefined();
    btn(b, ASKS.approve.choices[0].text).click();
    await flush();
    expect(answers.length).toBe(2);
  });
});

describe("入口：跳到等批准的会话 ⇒ 焦点进块", () => {
  it("★ focusFor：块已画 ⇒ 焦点落在第一颗；还没到（会话事实在路上）⇒ 画出来那一刻再落", () => {
    const r = rig(tab(null));
    r.b.focusFor("s1");
    expect(document.activeElement).toBe(document.body);
    r.set(tab(needs(ASKS.approve)));
    r.b.render(NOW);
    expect(document.activeElement).toBe(btn(r.b, ASKS.approve.choices[0].text));
    // 之后再画不再抢。
    const outside = document.createElement("button");
    document.body.append(outside);
    outside.focus();
    r.set(tab(needs(ASKS.plan, { kind: "plan" })));
    r.b.render(NOW);
    expect(document.activeElement).toBe(outside);
  });
});

describe("每一种需手动都有地方出（钉条删了以后）", () => {
  it("★ 核心能出的每一种 needs.kind（读 Rust 那份枚举）在桌面都画成块：头一行 ＋ 那一句（没有按钮）", () => {
    const src = readFileSync(resolve(__dirname, "../../../src/common/cmd-wire/src/sessions/asks/needs.rs"), "utf8");
    const body = src.slice(src.indexOf("pub enum NeedsKind {"));
    const variants = [...body.slice(0, body.indexOf("}")).matchAll(/^\s*([A-Z][A-Za-z]*),/gm)].map((m) => m[1][0].toLowerCase() + m[1].slice(1));
    nonEmpty(variants);
    for (const kind of variants) {
      document.body.innerHTML = "";
      const { b } = rig(tab(needs(null, { kind: kind as Needs["kind"], head: `核心·${kind}`, manualText: `核心·${kind}·那一句` })));
      expect(b.el.hidden, kind).toBe(false);
      expect(b.el.querySelector("[data-part=head]")!.textContent, kind).toContain(`核心·${kind}`);
      expect(b.el.querySelector("[data-part=manual]")!.textContent, kind).toBe(`核心·${kind}·那一句`);
      expect(b.el.querySelectorAll("button").length, kind).toBe(0);
    }
  });

  it("★ 能不能去终端都一样：远端在 tmux 里 · 本机拉得了窗 · 都不行 ⇒ 块里都不放终端那颗（去终端只有会话头「终端」那一颗）", () => {
    const inTmux = (t: Tab): Tab => ({ ...t, face: { ...t.face!, can: liveFace("needs_you", true).can } }) as Tab;
    const remote = { ...inTmux(tab(needs(null))), origin: "devbox" } as unknown as Tab;
    const drawn = rig(remote).b;
    expect([drawn.el.hidden, drawn.el.querySelectorAll("button").length]).toEqual([false, 0]);
    document.body.innerHTML = "";
    expect(rig(inTmux(tab(needs(null)))).b.el.querySelectorAll("button").length).toBe(0);
  });
});

/** 块的高：收着 40、展开 300（jsdom 不排版，量高打桩）。 */
function stubHeight(b: AnswerBlock): void {
  Object.defineProperty(b.el, "offsetHeight", { configurable: true, get: () => (b.el.dataset.folded === "true" ? 40 : 300) });
}
const folded = (b: AnswerBlock) => b.el.dataset.folded === "true";
const foldBtn = (b: AnswerBlock) => b.el.querySelector<HTMLButtonElement>("[data-part=head] button[data-fold]")!;

describe("甲8 收起：头一行常驻", () => {
  it("★ 挂着请求 ⇒ 头一行末尾一颗［收起］；点了块只剩头一行、消息流让出的高跟着报成收起后的高", () => {
    const r = rig(tab(needs(ASKS.approve)));
    stubHeight(r.b);
    expect(label(foldBtn(r.b))).toBe(copyText("kit.dock.close"));
    foldBtn(r.b).click();
    expect(folded(r.b)).toBe(true);
    expect(label(foldBtn(r.b))).toBe(copyText("askBlock.fold.expand"));
    expect(r.b.el.querySelector("[data-part=head]")!.textContent, "头一行仍是核心那一句 ＋ 已等").toContain("核心·等批准 · Bash");
    expect(r.b.el.querySelector("[data-part=since]")!.textContent).toBe(copyText("askBlock.head.since", { waited: WAITED }));
    expect(r.host.room).toHaveBeenLastCalledWith(40);
    foldBtn(r.b).click();
    expect(folded(r.b)).toBe(false);
    expect(r.host.room).toHaveBeenLastCalledWith(300);
  });

  it("★ 收着时点头一行任一处 ⇒ 展开", () => {
    const r = rig(tab(needs(ASKS.question, { kind: "answer" })));
    foldBtn(r.b).click();
    r.b.el.querySelector<HTMLElement>("[data-part=head]")!.click();
    expect(folded(r.b)).toBe(false);
  });

  it("★ 同一条请求：切走再回来仍收着；重画（已等多久变了）不展开", () => {
    const r = rig(tab(needs(ASKS.question, { kind: "answer" })));
    foldBtn(r.b).click();
    r.b.render(NOW + 5_000);
    expect(folded(r.b)).toBe(true);
    r.set(tab(needs(ASKS.approve), "s2"));
    r.b.render(NOW);
    expect(folded(r.b), "别的会话的请求照常展开").toBe(false);
    r.set(tab(needs(ASKS.question, { kind: "answer" })));
    r.b.render(NOW);
    expect(folded(r.b)).toBe(true);
  });

  it("★ 那个会话换上来新的一条请求 ⇒ 展开一次（之后收不收由人）", () => {
    const r = rig(tab(needs(ASKS.question, { kind: "answer" })));
    foldBtn(r.b).click();
    r.set(tab(needs(ASKS.approve)));
    r.b.render(NOW);
    expect(folded(r.b)).toBe(false);
    foldBtn(r.b).click();
    r.b.render(NOW + 1_000);
    expect(folded(r.b)).toBe(true);
  });

  it("★ 从「需手动」入口跳过来（focusFor）⇒ 收着的展开，焦点落在第一颗选项（不是［收起］）", () => {
    const r = rig(tab(needs(ASKS.approve)));
    foldBtn(r.b).click();
    r.b.focusFor("s1");
    expect(folded(r.b)).toBe(false);
    expect(document.activeElement).toBe(btn(r.b, ASKS.approve.choices[0].text));
  });

  it("★ 收着时数字键不答（选项看不见，不许盲点）", async () => {
    const r = rig(tab(needs(ASKS.approve)));
    foldBtn(r.b).click();
    foldBtn(r.b).focus();
    foldBtn(r.b).dispatchEvent(new KeyboardEvent("keydown", { key: "1", bubbles: true }));
    await flush();
    expect(r.answers).toEqual([]);
  });

  it("没挂上请求（只能在终端里答那一句）没有［收起］：只一行，不用收", () => {
    const r = rig(tab(needs(null)));
    expect(r.b.el.querySelector("button[data-fold]")).toBeNull();
  });
});

describe("甲9 多题：只展开正在答的那一题", () => {
  const q = () => rig(tab(needs(ASKS.question, { kind: "answer", head: "核心·等回答", askHead: "核心·等回答 · 两题" })));
  const boxes = (b: AnswerBlock) => [...b.el.querySelectorAll<HTMLElement>("[data-question]")];
  const open = (b: AnswerBlock) => boxes(b).map((x) => x.dataset.answering === "true");
  const line = (x: HTMLElement) => x.querySelector<HTMLElement>("[data-part=qline]")!;
  const sep = copyText("kit.text.sep");
  const [Q0, Q1] = ASKS.question.questions;
  const q1head = Q1.head!;

  it("★ 开头展开第一道；没轮到的收成一行：题头 ＋ 题目", () => {
    const { b } = q();
    expect(open(b)).toEqual([true, false]);
    expect(line(boxes(b)[1]).textContent).toBe([q1head, Q1.text].join(sep));
  });

  it("★ 单选点了 ⇒ 这一题收成一行（题头 ＋ 选了什么），跳到下一道没答的；多选点了不跳", () => {
    const { b } = q();
    boxes(b)[0].querySelectorAll<HTMLElement>("[data-option]")[0].click();
    expect(open(b)).toEqual([false, true]);
    expect(line(boxes(b)[0]).textContent).toBe([Q0.head, Q0.options[0].text].join(sep));
    boxes(b)[1].querySelectorAll<HTMLElement>("[data-option]")[1].click();
    expect(open(b)).toEqual([false, true]);
  });

  it("★ 点收着的那一行 ⇒ 它成了正在答的那一题（可改），别的收起；选了什么照旧", () => {
    const { b } = q();
    boxes(b)[0].querySelectorAll<HTMLElement>("[data-option]")[0].click();
    line(boxes(b)[0]).click();
    expect(open(b)).toEqual([true, false]);
    expect(boxes(b)[0].querySelectorAll("[data-option][aria-checked=true]").length).toBe(1);
  });

  it("★ 收行里自由文本也写上（多选连选项一起）", () => {
    const { b } = q();
    line(boxes(b)[1]).click();
    boxes(b)[1].querySelectorAll<HTMLElement>("[data-option]")[0].click();
    const other = boxes(b)[1].querySelector<HTMLInputElement>("input[data-other]")!;
    other.value = "Kiwi";
    other.dispatchEvent(new Event("input", { bubbles: true }));
    line(boxes(b)[0]).click();
    expect(line(boxes(b)[1]).textContent).toBe([q1head, Q1.options[0].text, "Kiwi"].join(sep));
  });

  it("★ 题目排出来超过三行 ⇒ 折着、有［展开全文］，点了全显、那颗没了；没超 ⇒ 没有那颗", () => {
    const proto = HTMLElement.prototype;
    const sh = Object.getOwnPropertyDescriptor(proto, "scrollHeight");
    const ch = Object.getOwnPropertyDescriptor(proto, "clientHeight");
    Object.defineProperty(proto, "scrollHeight", {
      configurable: true,
      get(this: HTMLElement) {
        return this.dataset.part === "qtext" && this.closest("[data-question=q0]") ? 400 : 0;
      },
    });
    Object.defineProperty(proto, "clientHeight", {
      configurable: true,
      get(this: HTMLElement) {
        return this.dataset.part === "qtext" ? 60 : 0;
      },
    });
    try {
      const { b } = q();
      const text = boxes(b)[0].querySelector<HTMLElement>("[data-part=qtext]")!;
      expect(text.dataset.clamped).toBe("true");
      const full = boxes(b)[0].querySelector<HTMLButtonElement>("button[data-part=qfull]")!;
      expect(label(full)).toBe(copyText("agentWindow.brief.more"));
      full.click();
      expect(text.dataset.clamped).toBeUndefined();
      expect(boxes(b)[0].querySelector("button[data-part=qfull]")).toBeNull();
      line(boxes(b)[1]).click();
      expect(boxes(b)[1].querySelector("button[data-part=qfull]"), "没超三行的不出那颗").toBeNull();
    } finally {
      if (sh) Object.defineProperty(proto, "scrollHeight", sh);
      if (ch) Object.defineProperty(proto, "clientHeight", ch);
    }
  });
});
