/**
 * 会话头照那台的脸画：标题全名 · 机器 · 目录 · 状态一句；按状态多一颗只剩已结束［恢复］；拉前 · 看它的终端一直在。
 * 夹具只造结构（sid · 路径 · 占位工具名），不采会话正文。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

import { noteMachine } from "../../../src/frontend/ui/ipc/chan-caller";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { Needs } from "../../../src/frontend/ui/features/sessions/session-reads";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { SessionHead } from "../../../src/frontend/ui/features/sessions/session-head";
import { copyText } from "../../../src/frontend/ui/copy-table";


const NOW = Date.parse("2026-10-05T12:00:00Z");
/** 会话头那两颗（换模型 · 切权限档）要的宿主：这里不换，清单问不到。 */
const NO_SWITCHING = { active: () => null, facts: () => new Promise<never>(() => {}), send: vi.fn(), unavailable: () => null, reread: vi.fn(), toast: vi.fn() };

function tab(sid: string, over: Partial<Tab> = {}): Tab {
  return {
    sessionId: sid,
    title: sid,
    background: false,
    bgName: null,
    label: null,
    projectDir: `/w/${sid}`,
    face: liveFace("working", true),
    pinned: false,
    group: null,
    origin: LOCAL,
    forkedLine: null,
    writers: [],
    unreadSaid: null,
    autoAnswer: null,
    autoAnswerChoices: [],
    askEnd: null,
    backgroundWork: null,
    pending: [],
    lastSay: null,
    ...over,
  } as unknown as Tab;
}

/** 在等的那一份：从 `sinceMs` 起等（那台的钟）。 */
const approve = (sinceMs: number | null = NOW - 120_000): Needs => {
  return { kind: "approve", tool: "Bash", call: "toolu_b", what: "rm -rf build/", text: copyText("beSession.needs.approve"), head: "核心·等批准 · Bash", headCode: "rm -rf build/", tone: "need", rank: 1, sinceMs, ask: null, manualText: "核心·只能在终端里答" };
};

/** 本机那台的成品（`machine-read` 那一份里的名字）：会话头不照它写（机器那一格只看脸），判据拿它证明不出。 */
const LOCAL_NAME = "workstation";

beforeEach(() => {
  document.body.innerHTML = "";
  noteMachine(LOCAL, { name: LOCAL_NAME, offlineSaid: "" });
});


describe("会话头", () => {
  const head = (t: Tab | null) => {
    const host = { active: () => t, openCwd: vi.fn(), front: vi.fn(), view: vi.fn(), find: vi.fn(), more: vi.fn(), resume: vi.fn(), reconnect: vi.fn(), planMark: () => null, menuItem: () => null, displayItems: () => [], tabOf: () => null, switchTo: vi.fn(), switching: NO_SWITCHING };
    const h = new SessionHead(host);
    document.body.appendChild(h.el);
    h.render(NOW);
    return { h, host };
  };
  // 右边那一排（换模型 · 切权限档那两颗另有判据：`session-switch.vitest.ts`）。
  const labels = (el: HTMLElement): string[] => [...el.querySelectorAll("button:not([data-switch])")].map((b) => b.getAttribute("aria-label") ?? b.textContent ?? "");

  it("★ 标题全名 · 机器（脸上那一枚；本机的脸不带 ⇒ 不写）· 目录 · 状态一句；在等你时状态那一句琥珀；右边：拉前 · 看它的终端 · 查找 · 更多", () => {
    const { h, host } = head(tab("a", { label: "加重试", title: "orders 加重试", projectDir: "/w/orders", cwdShown: "~/orders", face: { ...liveFace("needs_you"), needs: approve() } }));
    expect(h.el.textContent).toContain("orders 加重试");
    expect(h.el.textContent, "本机的脸不带机器那一枚 ⇒ 不写这台的名字").not.toContain(LOCAL_NAME);
    expect(h.el.textContent, "目录照那台写好的显示形").toContain("~/orders");
    // 默认那一排（ui3 · `session-head-buttons.vitest.ts`）；这台宿主不给「⋯」里的项 ⇒ 借那份菜单的几颗（在新窗口打开 · 账号）不出。
    expect(labels(h.el)).toEqual([copyText("terminal.head.front"), copyText("sessionHead.act.terminal"), copyText("sessionHead.act.find"), copyText("history.row.more")]);
    const btns = h.el.querySelectorAll<HTMLButtonElement>("button:not([data-switch])");
    btns[0].click();
    expect(host.front).toHaveBeenCalledWith("a");
    btns[2].click();
    expect(host.find).toHaveBeenCalled();
  });

  it("★ 按状态多一颗只剩已结束［恢复］：可重连（远端本机都一样）· 状态不明 · 活着都不多；拉前 · 看它的终端各一颗，一直在", () => {
    expect(labels(head(tab("a", { face: goldenFace("ended") })).h.el)).toContain(copyText("history.row.resume"));
    for (const [what, t] of [
      ["远端可重连", tab("b", { origin: "devbox" as never, face: goldenFace("reconnectable") })],
      ["本机可重连", tab("b2", { face: goldenFace("reconnectable") })],
      ["那台看不见", tab("c", { origin: "gpu-01" as never, face: goldenFace("unseen") })],
      ["活着", tab("d")],
    ] as const) {
      const got = labels(head(t).h.el);
      expect(got, what).not.toContain(copyText("history.row.resume"));
      for (const k of ["terminal.head.front", "sessionHead.act.terminal"] as const) expect(got.filter((l) => l === copyText(k)), `${what} ${k}`).toHaveLength(1);
    }
  });

  it("没有当前会话 ⇒ 不显示", () => {
    expect(head(null).h.el.style.display).toBe("none");
  });
});

