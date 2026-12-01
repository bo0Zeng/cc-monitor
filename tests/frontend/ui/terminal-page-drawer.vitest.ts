/**
 * 底部抽屉的终端页（L1：快照 ＋ 一行输入 ＋ 常用键）：按会话认出那一行、抓一屏 · 送字照后端那一句 · 实时订上与断开。
 * 夹具只造结构（sid · 路径 · 占位工具名），不采会话正文。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

import { noteMachine } from "../../../src/frontend/ui/ipc/chan-caller";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { TerminalPage, type TerminalReads } from "../../../src/frontend/ui/features/sessions/terminals/terminal-page";
import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";
import type { TerminalSend, TerminalSent, TerminalShot } from "../../../src/frontend/ui/features/sessions/terminals/terminal-reads";
import type { FollowEvents } from "../../../src/frontend/ui/features/sessions/terminals/terminal-follow";
import { copyText } from "../../../src/frontend/ui/copy-table";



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
    needs: null,
    autoAnswer: null,
    autoAnswerChoices: [],
    askEnd: null,
    backgroundWork: null,
    pending: [],
    lastSay: null,
    ...over,
  } as unknown as Tab;
}


/** 本机那台的成品（`machine-read` 那一份里的名字）：界面上「这台叫什么」照它。 */
const LOCAL_NAME = "workstation";
/** 送到了那一句：后端写好的整句（`note`），界面照摆、不另拼。 */
const DELIVERED = "S-那台写的整句 · 送到了";

beforeEach(() => {
  document.body.innerHTML = "";
  noteMachine(LOCAL, { name: LOCAL_NAME, offlineSaid: "" });
});


describe("底部抽屉的终端页（L1：快照 ＋ 一行输入 ＋ 常用键）", () => {
  type Row = Awaited<ReturnType<TerminalReads["list"]>>[number];
  const row = (sid: string, over: Partial<Row> = {}): Row => ({ terminal: `tmux-${sid}`, name: `${sid}-cc`, sid, clients: 0, input: "shared", programExited: false, inputNo: null, ...over });
  const flush = async (): Promise<void> => {
    for (let i = 0; i < 6; i++) await Promise.resolve();
  };
  /** 实时那一格怎么答：缺省「那台只能快照」（下面 L1 那几条照旧量快照的样子）；`live` ⇒ 判据手里拿着推帧 / 停的口。 */
  type FollowRig = { terminal: string; events: FollowEvents; stopped: boolean };
  function rig(rows: Row[], cur: { t: Tab | null }, mode: "snapOnly" | "live" = "snapOnly") {
    let shots = 0;
    const sent: { what: TerminalSend; seen: string | null }[] = [];
    let reply: () => Promise<TerminalSent> = async () => ({ result: "delivered", note: DELIVERED, acts: [] });
    let shotFails: Error | null = null;
    const follows: FollowRig[] = [];
    const reads: TerminalReads = {
      follow: vi.fn((_o, terminal, events) => {
        const f: FollowRig = { terminal, events, stopped: false };
        follows.push(f);
        if (mode === "snapOnly") events.stop({ kind: "snapshotOnly", said: "tmux 3.1 不支持实时画面 · 需要 3.2 以上" });
        return { stop: () => void (f.stopped = true) };
      }),
      list: vi.fn(async () => rows),
      shot: vi.fn(async () => {
        if (shotFails) throw shotFails;
        shots++;
        return { lines: [{ text: `屏 ${shots}`, spans: [] }], text: `屏 ${shots}`, screen: `fp${shots}`, atText: "22:13:20" };
      }),
      send: vi.fn(async (_o, _t, what, seen) => {
        sent.push({ what, seen });
        return reply();
      }),
    };
    const host = { active: () => (cur.t ? { kind: "tab" as const, tab: cur.t } : null), front: vi.fn(), focusStream: vi.fn() };
    const page = new TerminalPage(host, reads);
    document.body.appendChild(page.el);
    page.sessionChanged();
    return { page, reads, host, sent, follows, shotCount: () => shots, setReply: (r: () => Promise<TerminalSent>) => (reply = r), failShots: (e: Error | null) => (shotFails = e) };
  }
  const box = (p: TerminalPage): HTMLTextAreaElement => p.el.querySelector("textarea")!;
  const key = (el: HTMLElement, k: string, o: KeyboardEventInit = {}): void => void el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...o }));

  it("★ 开到这一页：按会话认出那一行、抓一屏；后台那一行写「后台 · 输入直达」；开着不轮询", async () => {
    vi.useFakeTimers();
    try {
      const r = rig([row("x"), row("a")], { t: tab("a") });
      r.page.setVisible(true);
      await flush();
      expect(r.page.el.querySelector("pre")?.textContent).toBe("屏 1");
      expect(r.page.el.textContent).toContain(copyText("terminal.tag.tmux", { name: "a-cc" }));
      expect(r.page.el.textContent).toContain(copyText("terminal.input.nobody"));
      expect(r.page.el.textContent).toContain(copyText("terminal.input.to", { title: "a", machine: LOCAL_NAME }));
      vi.advanceTimersByTime(60_000);
      await flush();
      expect([vi.mocked(r.reads.list).mock.calls.length, r.shotCount()]).toEqual([1, 1]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("★ 有终端窗口连着（tmux）⇒「另有终端窗口 ×1 · 输入会混在一起」；名单里没有：活着 ⇒ 非 cc-monitor 启动，已结束 ⇒ 已结束 · 无终端", async () => {
    const a = rig([row("a", { clients: 1 })], { t: tab("a") });
    a.page.setVisible(true);
    await flush();
    expect(a.page.el.textContent).toContain(copyText("terminal.input.shared", { n: 1 }));
    expect(a.page.el.textContent).toContain(copyText("terminal.tag.windows", { n: 1 }));
    const b = rig([], { t: tab("b") });
    b.page.setVisible(true);
    await flush();
    expect(b.page.el.textContent).toContain(copyText("terminal.empty.notOurs"));
    expect(vi.mocked(b.reads.shot)).not.toHaveBeenCalled();
    const c = rig([], { t: tab("c", { face: goldenFace("ended") }) });
    c.page.setVisible(true);
    await flush();
    expect(c.page.el.textContent).toContain(copyText("terminal.empty.ended", { state: copyText("sessionState.ended.name") }));
  });

  it("★ 活着、名单里没有：脸上「看它的终端」做不了 ⇒ 照那台写好的那一句；说得了却认不出 ⇒「非 cc-monitor 起的」；页里不另放去终端的按钮", async () => {
    const plain = liveFace("working", false);
    const why = plain.can.view.can === "no" ? plain.can.view.why : "";
    expect(why, "不在宿主里的那张脸：看它的终端做不了、带原因").not.toBe("");
    const d = rig([], { t: tab("d", { face: plain }) });
    d.page.setVisible(true);
    await flush();
    expect(d.page.el.textContent).toContain(why);
    expect(d.page.el.textContent).not.toContain(copyText("terminal.empty.notOurs"));
    const f = rig([], { t: tab("f", { face: liveFace("working", true) }) });
    f.page.setVisible(true);
    await flush();
    expect(f.page.el.textContent, "在终端里、名单却认不出").toContain(copyText("terminal.empty.notOurs"));
  });

  it("★ 输入行只敲进终端（说一句在消息流底下）：回车连字带回车送、送到了清框、0.5 · 1.5 · 3 秒各再抓一次；Ctrl+回车只送字、带上看到的那一屏的指纹、送到了写「已送达」；Shift+回车与组字不送", async () => {
    vi.useFakeTimers();
    try {
      const r = rig([row("a")], { t: tab("a") });
      r.page.setVisible(true);
      await flush();
      const b = box(r.page);
      b.value = "/usage";
      key(b, "Enter", { shiftKey: true });
      key(b, "Enter", { isComposing: true });
      await flush();
      expect(r.sent).toEqual([]);
      key(b, "Enter");
      await flush();
      expect(r.sent, "回车敲进终端、补回车").toEqual([{ what: { text: "/usage", enter: true }, seen: "fp1" }]);
      expect(b.value).toBe("");
      expect(r.page.el.textContent).toContain(DELIVERED);
      for (const ms of [500, 1000, 1500]) {
        vi.advanceTimersByTime(ms);
        await flush();
      }
      expect(r.shotCount()).toBe(4);
      b.value = "y";
      key(b, "Enter", { ctrlKey: true });
      await flush();
      expect(r.sent.at(-1)).toEqual({ what: { text: "y", enter: false }, seen: "fp4" });
      expect(b.value).toBe("");
      expect(r.page.el.textContent).toContain(DELIVERED);
      b.value = "字".repeat(2001);
      b.dispatchEvent(new Event("input"));
      const send = [...r.page.el.querySelectorAll("button")].find((x) => x.textContent?.startsWith(copyText("terminal.input.send")))!;
      expect(send.textContent).toBe(copyText("terminal.input.send"));
    } finally {
      vi.useRealTimers();
    }
  });

  it("★ 后端说重抓 ⇒ 不送、字留着、重抓一次；不知道送没送到 ⇒ 照实说、不重发；没送到 ⇒ 字留着、给［重试］", async () => {
    const r = rig([row("a")], { t: tab("a") });
    r.page.setVisible(true);
    await flush();
    const b = box(r.page);
    b.value = "1";
    r.setReply(async () => ({ result: "refused", note: "S-那台写的整句 · 画面", said: "S-原因", screen: "fp9", acts: ["recapture"] }));
    key(b, "Enter", { ctrlKey: true });
    await flush();
    expect([b.value, r.shotCount()]).toEqual(["1", 2]);
    expect(r.page.el.textContent).toContain("S-那台写的整句 · 画面");
    r.setReply(async () => ({ result: "unsure", note: "S-那台写的整句 · 未知", acts: [] }));
    key(b, "Enter", { ctrlKey: true });
    await flush();
    expect(r.page.el.textContent, "送达未知那一句照后端那一句摆，界面不再拼机器名").toContain("S-那台写的整句 · 未知");
    expect([r.sent.length, b.value]).toEqual([2, "1"]);
    r.setReply(async () => {
      throw new Error(copyText("beServer.words.cantConnect"));
    });
    key(b, "Enter", { ctrlKey: true });
    await flush();
    expect(b.value).toBe("1");
    const retry = [...r.page.el.querySelectorAll("button")].find((x) => x.textContent === copyText("front.act.retry"));
    expect(retry).toBeDefined();
  });

  it("★ 送字被拒 ⇒ 后端写好的整句照摆；后端说重读 ⇒ 重找；［重试］只在后端给了 retry 时出", async () => {
    const r = rig([row("a")], { t: tab("a") });
    r.page.setVisible(true);
    await flush();
    const b = box(r.page);
    b.value = "1";
    const retryButton = () => [...r.page.el.querySelectorAll("button")].find((x) => x.textContent === copyText("front.act.retry"));
    r.setReply(async () => ({ result: "refused", note: "S-那台写的整句 · 不在", said: "S-原因", screen: null, acts: ["relist"] }));
    const lists = vi.mocked(r.reads.list).mock.calls.length;
    key(b, "Enter", { ctrlKey: true });
    await flush();
    expect(r.page.el.textContent).toContain("S-那台写的整句 · 不在");
    expect(b.value).toBe("1");
    expect(vi.mocked(r.reads.list).mock.calls.length, "后端说重读 ⇒ 重问名单").toBe(lists + 1);
    expect(retryButton(), "没给 retry ⇒ 不出［重试］").toBeUndefined();
    r.setReply(async () => ({ result: "refused", note: "S-那台写的整句 · 认不出", said: "S-原因", screen: null, acts: ["retry"] }));
    key(b, "Enter", { ctrlKey: true });
    await flush();
    expect(retryButton(), "给了 retry ⇒ 出［重试］").toBeDefined();
  });

  it("★ 没送到、那一端写了详情 ⇒ 红字是人话那一句（原话不进句子）＋［重试］＋［复制详情］，复制的是那句 ＋ 详情", async () => {
    const r = rig([row("a")], { t: tab("a") });
    r.page.setVisible(true);
    await flush();
    const b = box(r.page);
    b.value = "1";
    r.setReply(async () => {
      throw Object.assign(new Error("送不出去-甲"), { detail: "码：timeout\n原话：夹具原话-乙" });
    });
    key(b, "Enter", { ctrlKey: true });
    await flush();
    const note = r.page.el.textContent ?? "";
    expect(note).toContain("送不出去-甲");
    expect(note).not.toContain("夹具原话-乙");
    const labels = [...r.page.el.querySelectorAll("button")].map((x) => x.textContent);
    expect(labels).toContain(copyText("front.act.retry"));
    expect(labels).toContain(copyText("detail.act.copy"));
  });

  it("★ 后端说送不了（别的前端的会话）⇒ 框与键都灰、写为什么，点了也不送", async () => {
    const r = rig([row("a", { inputNo: "那台写的一句 · 不归这边" })], { t: tab("a") });
    r.page.setVisible(true);
    await flush();
    expect(box(r.page).disabled).toBe(true);
    expect(box(r.page).placeholder, "后端那一句原样排进去").toBe(copyText("terminal.input.readOnly", { why: "那台写的一句 · 不归这边" }));
    const esc = [...r.page.el.querySelectorAll("button")].find((x) => x.textContent === "Esc")!;
    expect(esc.getAttribute("aria-disabled")).toBe("true");
    expect(await r.page.send({ key: "esc" })).toBe(false);
    expect(vi.mocked(r.reads.send)).not.toHaveBeenCalled();
  });

  it("★ 没送的字按会话各记一份；切走时慢回来的名单不落到新会话上", async () => {
    const cur: { t: Tab | null } = { t: tab("a") };
    let release!: (v: Row[]) => void;
    const r = rig([row("a"), row("b")], cur);
    r.page.setVisible(true);
    await flush();
    const b = box(r.page);
    b.value = "半句话";
    vi.mocked(r.reads.list).mockImplementationOnce(() => new Promise((res) => (release = res)));
    cur.t = tab("b");
    r.page.sessionChanged();
    expect(b.value).toBe("");
    cur.t = tab("a");
    r.page.sessionChanged();
    await flush();
    expect(box(r.page).value).toBe("半句话");
    release([row("a", { clients: 3 }), row("b", { clients: 3 })]);
    await flush();
    r.page.sessionChanged(); // 同一个会话：只重画
    expect(r.page.el.textContent).not.toContain(copyText("terminal.input.shared", { n: 3 }));
  });

  const liveShot = (text: string, at = "22:14:00"): TerminalShot => ({ lines: [{ text, spans: [{ from: 0, to: 2, fg: "green" }] }], text, screen: `fp-${text}`, atText: at });
  const visibleText = (el: HTMLElement): string =>
    [...el.querySelectorAll<HTMLElement>("*")].filter((e) => e.children.length === 0 && !e.closest("[hidden]")).map((e) => e.textContent ?? "").join("|");

  it("★★ 实时：开到这一页 ⇒ 订那一行的终端；第一帧到 ⇒ 头上「实时」、不再写「画面几点」与「重新看」，画面带颜色换成那一帧", async () => {
    const r = rig([row("a")], { t: tab("a") }, "live");
    r.page.setVisible(true);
    await flush();
    expect(r.follows.map((f) => f.terminal)).toEqual(["tmux-a"]);
    expect(visibleText(r.page.el)).toContain(copyText("terminal.head.joining"));
    r.follows[0].events.screen(liveShot("ok live"));
    const shown = visibleText(r.page.el);
    expect(shown).toContain(copyText("terminal.head.live"));
    expect(shown).not.toContain(copyText("terminal.head.recapture"));
    expect(shown).not.toContain(copyText("terminal.head.snapAt", { time: "22:14:00" }));
    expect(r.page.el.querySelector("pre")?.textContent).toBe("ok live");
    expect(r.page.el.querySelector("pre span")?.getAttribute("data-fg")).toBe("green");
  });

  it("★★ 实时中送字 ⇒ 写「已送达」、不再排 0.5 · 1.5 · 3 秒重抓；收起抽屉 · 切标签页 ⇒ 退订", async () => {
    vi.useFakeTimers();
    try {
      const cur = { t: tab("a") as Tab | null };
      const r = rig([row("a"), row("b")], cur, "live");
      r.page.setVisible(true);
      await flush();
      r.follows[0].events.screen(liveShot("ok live"));
      const before = r.shotCount();
      box(r.page).value = "1";
      key(box(r.page), "Enter", { ctrlKey: true });
      await flush();
      expect(r.page.el.textContent).toContain(DELIVERED);
      vi.advanceTimersByTime(5000);
      await flush();
      expect(r.shotCount(), "实时中还在送完重抓").toBe(before);
      r.page.setVisible(false);
      expect(r.follows[0].stopped, "收起抽屉没退订").toBe(true);
      r.page.setVisible(true);
      await flush();
      expect(r.follows).toHaveLength(2);
      cur.t = tab("b");
      r.page.sessionChanged();
      expect(r.follows[1].stopped, "切标签页没退订").toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("★★ 实时断了（那台断开）⇒ 头下条「实时已停 · 那台断开」＋［重新接上］、画面变淡、输入灰；点了再订；不自己重连", async () => {
    const r = rig([row("a")], { t: tab("a", { origin: "devbox" }) }, "live");
    r.page.setVisible(true);
    await flush();
    r.follows[0].events.screen(liveShot("ok live", "22:15:07"));
    r.follows[0].events.stop({ kind: "stopped", said: "devbox 断开", offline: true });
    const said = copyText("terminal.bar.liveStopped", { why: "devbox 断开" });
    expect(r.page.el.textContent).toContain(said);
    expect(visibleText(r.page.el)).toContain(copyText("terminal.head.snapAt", { time: "22:15:07" }));
    expect(r.page.el.querySelector("[data-stale]")?.getAttribute("data-stale")).toBe("true");
    expect(box(r.page).disabled).toBe(true);
    expect(r.follows).toHaveLength(1);
    [...r.page.el.querySelectorAll("button")].find((b) => b.textContent?.includes(copyText("terminal.bar.liveRetry")))!.click();
    expect(r.follows).toHaveLength(2);
  });

  it("★★ 实时停在「那台断开」、那台自己重连回来（机器状态推「已连上」）⇒ 自动重新订上、输入框恢复；别的机器回来不动", async () => {
    const r = rig([row("a")], { t: tab("a", { origin: "devbox" }) }, "live");
    r.page.setVisible(true);
    await flush();
    r.follows[0].events.screen(liveShot("ok live"));
    r.follows[0].events.stop({ kind: "stopped", said: "devbox 断开", offline: true });
    expect(box(r.page).disabled).toBe(true);
    r.page.machineUp("gpu-01");
    await flush();
    expect(r.follows, "别的机器回来不该重订").toHaveLength(1);
    r.page.machineUp("devbox");
    await flush();
    expect(r.follows.map((f) => f.terminal), "那台回来 ⇒ 重新订上").toEqual(["tmux-a", "tmux-a"]);
    expect(box(r.page).disabled, "输入框恢复").toBe(false);
    expect(r.page.el.textContent).not.toContain(copyText("terminal.bar.liveStopped", { why: "devbox 断开" }));
    r.follows[1].events.screen(liveShot("back"));
    expect(visibleText(r.page.el)).toContain(copyText("terminal.head.live"));
    r.page.machineUp("devbox");
    await flush();
    expect(r.follows, "实时中再来一帧「已连上」不重订").toHaveLength(2);
  });

  it("★ 输入框的读屏名是头上「送往 …」那一行（提示句只当占位，读屏不把同一句念成名字又念成说明）", async () => {
    const r = rig([row("a")], { t: tab("a", { origin: "devbox" }) });
    r.page.setVisible(true);
    await flush();
    const by = box(r.page).getAttribute("aria-labelledby") ?? "";
    const named = by.split(/\s+/).map((id) => r.page.el.querySelector(`[id="${id}"]`)?.textContent ?? "").join(" ").trim();
    expect(named).toBe(copyText("terminal.input.to", { title: tab("a", { origin: "devbox" }).title, machine: "devbox" }));
    expect(named).not.toBe(box(r.page).placeholder);
  });

  it("★ 输入框占位只写「敲进终端…」；快捷键那句挪进悬停（文案表那一句）；送不了时不挂（键不起作用）", async () => {
    const r = rig([row("a")], { t: tab("a") });
    r.page.setVisible(true);
    await flush();
    const tip = (b: HTMLTextAreaElement): string => b.getAttribute("title") ?? b.dataset.kitTitle ?? "";
    expect(box(r.page).placeholder).toBe(copyText("terminal.input.placeholder"));
    expect(tip(box(r.page))).toBe(copyText("terminal.input.keysHint"));
    const no = rig([row("a", { inputNo: "那台写的一句 · 不归这边" })], { t: tab("a") });
    no.page.setVisible(true);
    await flush();
    expect(tip(box(no.page))).toBe("");
  });

  it("★ 抓屏失败 ⇒ 只出那一条错误条、不去订实时；点［刷新］抓到了 ⇒ 照常订上", async () => {
    const r = rig([row("a")], { t: tab("a") }, "live");
    r.failShots(new Error("no tmux server"));
    r.page.setVisible(true);
    await flush();
    expect(r.follows, "抓屏都失败了还去订实时（订也会被拒，叠出第二条警告）").toHaveLength(0);
    expect(r.page.el.textContent).not.toContain(copyText("terminal.bar.liveRetry"));
    r.failShots(null);
    [...r.page.el.querySelectorAll("button")].find((b) => b.textContent === copyText("accountChip.menu.refresh"))!.click();
    await flush();
    expect(r.follows.map((f) => f.terminal)).toEqual(["tmux-a"]);
  });

  it("★ 那台只能快照 ⇒「仅快照」，悬停说为什么；照旧有「画面几点 ＋ 重新看」、送完照旧重抓", async () => {
    vi.useFakeTimers();
    try {
      const r = rig([row("a")], { t: tab("a", { origin: "devbox" }) });
      r.page.setVisible(true);
      await flush();
      const shown = visibleText(r.page.el);
      expect(shown).toContain(copyText("terminal.head.snapshotOnly"));
      expect(shown).toContain(copyText("terminal.head.recapture"));
      expect(shown).not.toContain(copyText("terminal.head.live"));
      const tag = [...r.page.el.querySelectorAll<HTMLElement>("span")].find((e) => e.textContent === copyText("terminal.head.snapshotOnly"))!;
      expect(tag.title, "悬停是那一句原样").toBe("tmux 3.1 不支持实时画面 · 需要 3.2 以上");
      const before = r.shotCount();
      box(r.page).value = "1";
      key(box(r.page), "Enter", { ctrlKey: true });
      await flush();
      vi.advanceTimersByTime(3000);
      await flush();
      expect(r.shotCount()).toBe(before + 3);
    } finally {
      vi.useRealTimers();
    }
  });

  it("输入框里 Esc 只把焦点还给消息流；页头不另放「切到终端」", async () => {
    const r = rig([row("a")], { t: tab("a") });
    r.page.setVisible(true);
    await flush();
    const b = box(r.page);
    b.getClientRects = () => [new DOMRect(0, 0, 10, 10)] as unknown as DOMRectList;
    dispatcher.applyOverrides({});
    dispatcher.start();
    try {
      b.focus();
      key(b, "Escape", { code: "Escape" });
      expect(document.activeElement).toBe(b);
      expect(r.host.focusStream).toHaveBeenCalled();
    } finally {
      dispatcher.stop();
    }
  });
});

