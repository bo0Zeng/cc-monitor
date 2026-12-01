/**
 * 「账号」面板：只管这条会话的号。头下那一条（中转没见过这个会话 · 额度账读不出）＋ 底栏［管理账号…］；「新会话默认」不在这里（只在设置窗）。
 * 轮换那一块此刻空着：这里也验它不画任何第三版的东西。数据只从 `appStore` 来。期望手写。
 * 末尾一节：策略下拉里长名字在框内截断的那几条样式。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import postcss, { type Rule } from "postcss";

const { never, viewAsks } = vi.hoisted(() => ({ never: () => new Promise(() => {}), viewAsks: [] as unknown[] }));
vi.mock("../../../src/frontend/ui/features/accounts/rotation/rotation-view-reads", () => ({
  readSessionView: vi.fn((_o: string, sid: string) => (viewAsks.push({ sid }), never())),
}));
// 面板那一块若绕过取数自己读，也记进同一本（这一问只许一处发）。
vi.mock("../../../src/frontend/ui/features/accounts/rotation/rot-reads", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/accounts/rotation/rot-reads")>()),
  readView: vi.fn((_o: string, target: unknown) => (viewAsks.push(target), never())),
}));
vi.mock("../../../src/frontend/ui/features/accounts/quota/quota-reads", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/accounts/quota/quota-reads")>()),
  readQuota: vi.fn(never),
}));

import { followActive, openAccountPanel, toggleAccountPanel, type AcctPanelHost } from "../../../src/frontend/ui/features/accounts/acct-panel.ts";
import { appStore } from "../../../src/frontend/ui/app-store.ts";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { RotationViewReply } from "../../../src/frontend/ui/generated/accounts/RotationViewReply";
import { UNTIL_CEILING } from "../../test-support/wall-ceiling";

const host: AcctPanelHost = {
  sessionTitle: () => "orders",
  openSettings: vi.fn(),
  goSession: vi.fn(),
};

const view = { now: 1, nowText: "00:00", title: null, strategy: null, board: { all: [], rows: [] }, start: "work", current: "work", lineup: [], manual: false, off: [], accounts: [], listed: 0, decision: null, log: [], hints: [] } satisfies RotationViewReply;

const panel = (): HTMLElement => document.querySelector<HTMLElement>("aside[role=dialog]")!;
const btn = (text: string): HTMLButtonElement | undefined => [...panel().querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === text);

beforeEach(() => {
  if (document.querySelector("aside[role=dialog]")) toggleAccountPanel("s1", "<local>", host);
  document.body.replaceChildren();
  appStore.quota.set(new Map());
  appStore.sessionRotation.set(new Map());
  appStore.sessionAccount.set(new Map());
});

describe("账号面板", () => {
  it("★ 开面板那一下这条会话的 rotation-view 恰问一问；之后那一格换了只重画、不再追问", async () => {
    viewAsks.length = 0;
    openAccountPanel("s9", "<local>", host);
    await Promise.resolve();
    expect(viewAsks, "开面板恰一问").toEqual([{ sid: "s9" }]);
    appStore.sessionRotation.set(new Map([["s9", { origin: "<local>", read: view }]]));
    await Promise.resolve();
    expect(viewAsks, "那一格换了不再追问").toEqual([{ sid: "s9" }]);
    toggleAccountPanel("s9", "<local>", host);
  });

  it("★ 中转没见过这个会话 ⇒ 头下一条 未实时显示（只一句、不带按钮）；去那台账号设置只底栏 管理账号… 一个入口", () => {
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: null }]]));
    openAccountPanel("s1", "<local>", host);
    const bar = panel().querySelector<HTMLElement>("[data-intent=warn]")!;
    expect(bar.textContent).toBe(copyText("acct.now.noRelay"));
    expect(bar.querySelector("button")).toBeNull();
    btn(copyText("acct.menu.manage"))!.click();
    expect(host.openSettings).toHaveBeenCalledWith("<local>");
  });

  it("★ 当前 tab 没了 ⇒ 面板跟着关（不留一个没有会话的面板）", async () => {
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: null }]]));
    openAccountPanel("s1", "<local>", host);
    expect(document.querySelector("aside[role=dialog]")).not.toBeNull();
    followActive(null, host);
    await vi.waitFor(() => expect(document.querySelector("aside[role=dialog]")).toBeNull(), UNTIL_CEILING);
  });

  it("★ 上游是自设的（session-account 带那一句）⇒ 头下照抄那一句；不说中转没见过，也不画轮换那几块", () => {
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: null }]]));
    const own = { account: "work", name: "work", when: "now" as const, from: null, accountLine: "自设那一句", fromLine: null, usage: null, stale: false, hover: [], sampled: null, differs: false, badge: null, ownUpstream: "自设那一句" };
    appStore.sessionAccount.set(new Map([["s1", { origin: "<local>", read: own }]]));
    openAccountPanel("s1", "<local>", host);
    expect(panel().textContent).toContain("自设那一句");
    expect(panel().textContent).not.toContain(copyText("acct.now.noRelay"));
    expect(panel().querySelector("[data-rot-cfg], [data-rc-row], [data-rot-switch]")).toBeNull();
    // 轮换那一格后来到了（中转账本里有它）也不画：上游是自设的，换号不适用 ⇒ 面板里只有那一条与底栏。
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    expect(panel().textContent).toContain("自设那一句");
    const body = btn(copyText("acct.menu.manage"))!.parentElement!.parentElement!;
    expect(body.children.length).toBe(2);
  });

  it("★ quota-read 整问失败 ⇒ 一条红的写出错那一层那一句 ＋ 重试；读到了、会话也见过 ⇒ 头下不出提示，也不画任何轮换的东西", () => {
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    appStore.quota.set(new Map([["<local>", { state: "failed", said: "连接层那一句", detail: "D-detail" }]]));
    openAccountPanel("s1", "<local>", host);
    expect(panel().querySelector("[role=alert]")?.textContent).toContain("连接层那一句");
    expect(btn(copyText("front.act.retry"))).toBeDefined();
    appStore.quota.set(new Map([["<local>", { state: "present", reason: null, detail: null, path: null, now: 1, accounts: [], unseen: [], candidates: [], text: null, names: { slots: {} }, verdict: null }]]));
    expect(btn(copyText("front.act.retry"))).toBeUndefined();
    expect(panel().querySelector("[data-rot-cfg], [data-rc-row], [data-rot-switch]")).toBeNull();
  });

  it("★ 推送重画面板：轮换那一块原地不动（不摘下再放回；浏览器里按着的勾一被摘下，松开就不算点）", async () => {
    const present = { state: "present" as const, reason: null, detail: null, path: null, now: 1, accounts: [], unseen: [], candidates: [], text: null, names: { slots: {} }, verdict: null };
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    appStore.quota.set(new Map([["<local>", present]]));
    openAccountPanel("s1", "<local>", host);
    const body = btn(copyText("acct.menu.manage"))!.parentElement!.parentElement!;
    // 头那一格（空着、藏起来）· 轮换那一块 · 底栏。
    const rot = body.children[1];
    const seen: Node[] = [];
    const watch = new MutationObserver((ms) => ms.forEach((m) => seen.push(...m.removedNodes)));
    watch.observe(body, { childList: true });
    appStore.quota.set(new Map([["<local>", { ...present, now: 2 }]]));
    await Promise.resolve();
    watch.disconnect();
    expect(body.children[1]).toBe(rot);
    expect(seen).not.toContain(rot);
  });

  it("★ 头上有一条（额度账整问失败）时推送重画：头那一条照新的画，轮换那一块仍原地不动", async () => {
    const failed = { state: "failed" as const, said: "连接层那一句", detail: "D-detail" };
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    appStore.quota.set(new Map([["<local>", failed]]));
    openAccountPanel("s1", "<local>", host);
    const body = btn(copyText("acct.menu.manage"))!.parentElement!.parentElement!;
    // 头那一条 · 轮换那一块 · 底栏。
    expect(body.children.length).toBe(3);
    const rot = body.children[1];
    const seen: Node[] = [];
    const watch = new MutationObserver((ms) => ms.forEach((m) => seen.push(...m.removedNodes)));
    watch.observe(body, { childList: true, subtree: true });
    appStore.quota.set(new Map([["<local>", { ...failed, said: "连接层另一句" }]]));
    await Promise.resolve();
    watch.disconnect();
    expect(panel().querySelector("[role=alert]")?.textContent).toContain("连接层另一句");
    expect(rot.isConnected).toBe(true);
    expect(seen.some((n) => n.contains(rot))).toBe(false);
  });

  it("★ 按着底栏［管理账号…］时推一次：那颗没被摘下，松开点下去照开设置窗；下一拍才照新的画", async () => {
    const present = { state: "present" as const, reason: null, detail: null, path: null, now: 1, accounts: [], unseen: [], candidates: [], text: null, names: { slots: {} }, verdict: null };
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    appStore.quota.set(new Map([["<local>", present]]));
    openAccountPanel("s1", "<local>", host);
    vi.mocked(host.openSettings).mockClear();
    const manage = btn(copyText("acct.menu.manage"))!;
    manage.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    appStore.quota.set(new Map([["<local>", { ...present, now: 2 }]]));
    await Promise.resolve();
    expect(manage.isConnected, "按着的那颗被推送换掉了：浏览器里松开就不算点").toBe(true);
    manage.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
    manage.click();
    expect(host.openSettings).toHaveBeenCalledWith("<local>");
    await new Promise((r) => setTimeout(r, 0));
    expect(manage.isConnected, "松开之后照新的那一份补画").toBe(false);
    expect(btn(copyText("acct.menu.manage"))).not.toBe(manage);
  });

  it("★ 按着头下那一条里的［重试］时推一次：那颗没被摘下", async () => {
    const failed = { state: "failed" as const, said: "连接层那一句", detail: "D-detail" };
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    appStore.quota.set(new Map([["<local>", failed]]));
    openAccountPanel("s1", "<local>", host);
    const retry = btn(copyText("front.act.retry"))!;
    retry.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    appStore.quota.set(new Map([["<local>", { ...failed, said: "连接层另一句" }]]));
    await Promise.resolve();
    expect(retry.isConnected, "按着的［重试］被推送换掉了").toBe(true);
    retry.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
    await new Promise((r) => setTimeout(r, 0));
    expect(panel().querySelector("[role=alert]")?.textContent).toContain("连接层另一句");
  });

  it("★ 头上那一条消失（额度账由读取中变读到了）：轮换那一块仍原地不动", async () => {
    const present = { state: "present" as const, reason: null, detail: null, path: null, now: 1, accounts: [], unseen: [], candidates: [], text: null, names: { slots: {} }, verdict: null };
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    // 还没问回来 ＝ 那台不在表里。
    appStore.quota.set(new Map());
    openAccountPanel("s1", "<local>", host);
    const body = btn(copyText("acct.menu.manage"))!.parentElement!.parentElement!;
    // 头那一条（读取中）· 轮换那一块 · 底栏。
    expect(panel().textContent).toContain(copyText("kit.state.reading"));
    const rot = body.children[1];
    const seen: Node[] = [];
    const watch = new MutationObserver((ms) => ms.forEach((m) => seen.push(...m.removedNodes)));
    watch.observe(panel(), { childList: true, subtree: true });
    appStore.quota.set(new Map([["<local>", present]]));
    await Promise.resolve();
    watch.disconnect();
    expect(panel().textContent).not.toContain(copyText("kit.state.reading"));
    expect(rot.isConnected).toBe(true);
    expect(seen.some((n) => n.contains(rot))).toBe(false);
  });

  it("★ 那份账那台读不出 ⇒ 头下照抄后端写好的那一句（text），面板不自己补一句", () => {
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    const unreadable = { state: "unreadable" as const, reason: "原因一句", detail: "D-detail", path: null, now: 1, accounts: [], unseen: [], candidates: [], text: "后端那一句", names: { slots: {} }, verdict: null };
    appStore.quota.set(new Map([["<local>", unreadable]]));
    openAccountPanel("s1", "<local>", host);
    expect(panel().textContent).toContain("后端那一句");
    expect(panel().textContent).not.toContain("原因一句");
    // 成品里没有那一句（违约）⇒ 不拿 reason 或自己的「读取失败」顶上。
    appStore.quota.set(new Map([["<local>", { ...unreadable, text: null }]]));
    expect(panel().textContent).not.toContain("原因一句");
    expect(panel().textContent).not.toContain(copyText("acct.text.readFail"));
  });

  it("★ 额度账还没问回来 ⇒ 不说读取失败、不出重试，头下说读取中", () => {
    appStore.sessionRotation.set(new Map([["s1", { origin: "<local>", read: view }]]));
    openAccountPanel("s1", "<local>", host);
    expect(panel().querySelector("[role=alert]")).toBeNull();
    expect(btn(copyText("front.act.retry"))).toBeUndefined();
    expect(panel().textContent).toContain(copyText("kit.state.reading"));
  });
});

/**
 * 长名字不撑破（10-19 用户：账号面板里点下拉选策略，字超出去）。门禁里没有排版引擎，这里钉住让截断成立的那几条样式；
 * 浏览器里量外接框的那一半住截图工具。
 */
const UI = resolve(__dirname, "../../../src/frontend/ui");

/** 一份 CSS 里，选择器恰好是 `sel` 的规则里各声明的最后取值。 */
function declsOf(file: string, sel: string): Map<string, string> {
  const out = new Map<string, string>();
  postcss.parse(readFileSync(resolve(UI, file), "utf8")).walkRules((r: Rule) => {
    if (!r.selectors.map((x) => x.trim()).includes(sel)) return;
    r.walkDecls((d) => void out.set(d.prop, d.value));
  });
  return out;
}

/**
 * 能在框内截断：单行省略（那个类 composes 全局的 one-line，三件套只住那一处）· 能缩（flex 第二个数不是 0、不是 none）·
 * 能缩到比字窄（min-width 不是 auto）。`sel` 是排版那条规则；省略号挂在它最后那个类上。
 */
function clips(file: string, sel: string): void {
  const cls = sel.split(/\s|>/).filter(Boolean).at(-1) ?? sel;
  expect(declsOf(file, cls).get("composes"), `${cls} composes`).toBe("one-line from global");
  const d = declsOf(file, sel);
  const flex = d.get("flex") ?? "";
  expect(flex !== "none" && !/^\S+ 0( |$)/.test(flex), `${sel} 的 flex = ${flex}`).toBe(true);
  expect(d.get("min-width") ?? "auto", `${sel} min-width`).not.toBe("auto");
}

describe("长名字在框内截断", () => {
  it("★ 策略下拉面板的一项：名字 · 灰字 · 右侧摘要三段都能截断，项本身不让字伸出去", () => {
    expect(declsOf("kit/menu.module.css", ".menuItem").get("white-space")).toBe("nowrap");
    expect(declsOf("kit/menu.module.css", ".menuItem").get("overflow")).toBe("hidden");
    for (const sel of [".menuLabel", ".menuNote", ".menuDetail"]) clips("kit/menu.module.css", sel);
  });

  it("★ 策略下拉框上：名字与灰字都能截断", () => {
    for (const sel of [".selectText", ".selectNote"]) clips("kit/select.module.css", sel);
  });
});
