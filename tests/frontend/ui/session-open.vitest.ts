/**
 * 起会话一个家（`session-open.ts`）：照 `landed` 开不开那一行；回包带 `arrival` ⇒ 问那台等报到（`session-arrive`），界面不自己认、不计时；
 * 失败按码挑按钮、那台那一句原样上屏；开窗失败 ⇒ 那一行进剪贴板；同一条在飞再点不重发。替身：通道 · 开窗 · 剪贴板 · 提示 · 对齐重试。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { REPO_ROOT } from "../../test-support/repo-root";

const sent: { origin: string; op: string; body: Record<string, unknown> }[] = [];
let reply: unknown = null;
/** `session-arrive` 的回话。 */
let arriveReply: unknown = { kind: "arrived", sid: "s-1" };
let refusal: { code: string; said: string; data: unknown } | null = null;
/** 有值 ⇒ 那一问挂着、直到判据放行。 */
let gate: Promise<void> | null = null;

vi.mock("../../../src/comms/inward/chan", async (importOriginal) => {
  const real = await importOriginal<typeof import("../../../src/comms/inward/chan")>();
  return {
    ...real,
    chan: {
      call: async (origin: string, op: string, body: Uint8Array) => {
        sent.push({ origin, op, body: JSON.parse(new TextDecoder().decode(body)) });
        if (gate) await gate;
        if (refusal) {
          const r = refusal;
          throw new real.ChanError({ layer: "peer", why: "refused", body: new TextEncoder().encode(JSON.stringify(r)) }, r.said, "detail-x");
        }
        return new TextEncoder().encode(JSON.stringify(op === "session-arrive" ? arriveReply : reply));
      },
    },
  };
});
const term = vi.hoisted(() => ({ openTerminal: vi.fn() }));
vi.mock("../../../src/frontend/ui/features/sessions/terminals/terminal-open", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/sessions/terminals/terminal-open")>()),
  openTerminal: term.openTerminal,
}));
const clip = vi.hoisted(() => ({ writeClipboard: vi.fn() }));
vi.mock("../../../src/frontend/ui/clipboard", () => clip);
vi.mock("../../../src/frontend/ui/settings/open-settings", () => ({ openSettingsWindow: vi.fn() }));
const toasts = vi.hoisted(() => ({ toast: vi.fn(), failToast: vi.fn() }));
vi.mock("../../../src/frontend/ui/kit/toast", () => toasts);
const resync = vi.hoisted(() => ({ offerResyncRetry: vi.fn() }));
vi.mock("../../../src/frontend/ui/resync", () => resync);
const drawer = vi.hoisted(() => ({ openLoginDrawer: vi.fn() }));
vi.mock("../../../src/frontend/ui/features/accounts/login-drawer", () => drawer);

import { openSession, setLaunchSlots } from "../../../src/frontend/ui/features/sessions/launch/session-open";
import type { ArriveAsk } from "../../../src/frontend/ui/generated/sessions/ArriveAsk";
import { NoTerminalWindow } from "../../../src/frontend/ui/features/sessions/terminals/terminal-open";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { machineName } from "../../../src/frontend/ui/ipc/chan-caller";
import type { Landed } from "../../../src/frontend/ui/generated/sessions/Landed";
import type { Opened } from "../../../src/frontend/ui/generated/sessions/Opened";
import type { SessionOpenReq } from "../../../src/frontend/ui/generated/SessionOpenReq";
import { PORTS } from "../../../src/frontend/ui/features/ports";
import { installPorts } from "../../../src/frontend/ui/feature-ports";

// 起会话框 · 恢复菜单 · 登录抽屉经各窗起步时装的口问对方功能：替身摆好之后照窗口那样装上。
installPorts(PORTS);

const RESUME: SessionOpenReq = { what: { kind: "resume", sid: "s-1" }, local: false };

const ASK: ArriveAsk = { by: { kind: "sid", sid: "s-1" }, since: 4, session: "t-1", host: "tmux" };
const LANDS: Landed[] = ["window", "started", "in_place", "running", "idle"];

/** 那台的成品：起了一家的（window · started · in_place）带等报到那一问，接上已有的不带（那台定，见 `session_open_tests.rs`）。 */
function opened(landed: Landed, over: Partial<Opened> = {}): Opened {
  const starts = landed === "window" || landed === "started" || landed === "in_place";
  return { landed, session: "t-1", line: `line:${landed}`, sid: "s-1", agent: "claude", cwd: "/p", account: null, note: null, prompt: null, arrival: starts ? ASK : null, ...over };
}

const arrives = (): Record<string, unknown>[] => sent.filter((s) => s.op === "session-arrive").map((s) => s.body);

/** 那台码表（生成的命令表里 `session-open` 那一行的 `code`）。 */
function openCodes(): string[] {
  const src = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/generated/sessions/TypedCommands.ts"), "utf8");
  const row = src.split("\n").find((l) => l.includes('"session-open": {'));
  if (!row) throw new Error("生成的命令表里没有 session-open");
  const code = row.slice(row.indexOf("code:"));
  return [...code.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
}

const flush = async (): Promise<void> => {
  for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
};

beforeEach(() => {
  vi.clearAllMocks();
  setLaunchSlots(null);
  sent.length = 0;
  reply = null;
  arriveReply = { kind: "arrived", sid: "s-1" };
  refusal = null;
  gate = null;
  term.openTerminal.mockResolvedValue(undefined);
  clip.writeClipboard.mockResolvedValue(undefined);
});

describe("照 landed 开不开 · 报到交那台等", () => {
  it("★ 恢复同新起落后台（A3-3-32-15）：只有 window（不跑就没起）开那一行；带等报到那一问的原样交 `session-arrive`；已经在跑的不开窗、不抢输入", async () => {
    const got: Record<string, { opened: boolean; asked: boolean; said: boolean }> = {};
    for (const landed of LANDS) {
      vi.clearAllMocks();
      sent.length = 0;
      reply = opened(landed);
      expect(await openSession("devbox", RESUME)).toBe(true);
      await flush();
      got[landed] = {
        opened: term.openTerminal.mock.calls.length === 1 && term.openTerminal.mock.calls[0][1] === `line:${landed}`,
        asked: JSON.stringify(arrives()) === JSON.stringify([ASK]),
        said: toasts.toast.mock.calls.length === 1,
      };
    }
    expect(got).toEqual({
      window: { opened: true, asked: true, said: true },
      started: { opened: false, asked: true, said: true },
      in_place: { opened: false, asked: true, said: true },
      running: { opened: false, asked: false, said: false },
      idle: { opened: false, asked: false, said: false },
    });
  });

  it("★ 接回（［在终端里打开］）：每一种都开那一行；接上已有的当场说接上", async () => {
    const got: Record<string, { opened: boolean; said: boolean }> = {};
    for (const landed of LANDS) {
      vi.clearAllMocks();
      reply = opened(landed);
      expect(await openSession("devbox", { what: { kind: "look", session: "demo" }, local: false })).toBe(true);
      await flush();
      got[landed] = { opened: term.openTerminal.mock.calls.length === 1, said: toasts.toast.mock.calls.length === 1 };
    }
    expect(got).toEqual({
      window: { opened: true, said: true },
      started: { opened: true, said: true },
      in_place: { opened: true, said: true },
      running: { opened: true, said: true },
      idle: { opened: true, said: true },
    });
  });

  it("★ 接上已有的那句：那台照宿主写好的那一截照摆（界面不按宿主挑字）", async () => {
    reply = opened("running", { session: "w8demo-cc", at: "托管终端「w8demo-cc」" });
    await openSession("<local>", { what: { kind: "look", session: "w8demo-cc" }, local: true });
    await flush();
    const body = String(toasts.toast.mock.calls.at(-1)?.[1]);
    expect(body).toBe(copyText("sessionOpen.attached.body", { machine: machineName("<local>"), at: "托管终端「w8demo-cc」" }));
    expect(body).not.toContain("tmux");
  });

  it("★ 后台起的（新起）：只有 window 开", async () => {
    const opens: Record<string, boolean> = {};
    for (const landed of LANDS) {
      vi.clearAllMocks();
      reply = opened(landed);
      await openSession("devbox", { what: { kind: "new", agent: "claude", cwd: "/p" }, local: false });
      opens[landed] = term.openTerminal.mock.calls.length === 1;
    }
    expect(opens).toEqual({ window: true, started: false, in_place: false, running: false, idle: false });
  });

  it("★ 那台说没见到 ⇒ 照格上屏（标题 · 那一句 · 末几行进复制详情）；界面不认、不计时：起了之后零个定时器", async () => {
    vi.useFakeTimers();
    try {
      arriveReply = { kind: "missed", title: "命令已发出", said: "已等 45s 未报到 · 末几行", words: "Error: x", terminal: "h-1" };
      reply = opened("started");
      const done = openSession("devbox", RESUME);
      await vi.advanceTimersByTimeAsync(0);
      await done;
      expect(vi.getTimerCount()).toBe(0);
      await vi.advanceTimersByTimeAsync(0);
      const t = toasts.toast.mock.calls.at(-1)!;
      expect([t[0], t[1], t[2]?.level, t[2]?.detail]).toEqual(["命令已发出", "已等 45s 未报到 · 末几行", "error", "Error: x"]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("报到了 ⇒ 说已启动；发起方要自己说的交它那个 sid", async () => {
    reply = opened("started");
    await openSession("devbox", RESUME);
    await flush();
    expect(toasts.toast.mock.calls.at(-1)?.[0]).toBe(copyText("sessionOpen.arrived.title"));
    vi.clearAllMocks();
    const onArrived = vi.fn();
    arriveReply = { kind: "arrived", sid: "s-9" };
    await openSession("devbox", RESUME, { onArrived });
    await flush();
    expect(onArrived.mock.calls[0][0]).toBe("s-9");
    expect(toasts.toast).not.toHaveBeenCalled();
  });

  it("主窗口里起的（长得出占位标签页）⇒ 交它（起在哪个目录 · 那一问原样），这里不问；本机开窗带起始目录", async () => {
    const slot = vi.fn(() => true);
    setLaunchSlots(slot);
    reply = opened("window");
    await openSession("<local>", { ...RESUME, local: true });
    await flush();
    expect(term.openTerminal).toHaveBeenCalledWith("<local>", "line:window", "s-1", "/p");
    expect(slot.mock.calls[0]).toEqual([{ origin: "<local>", cwd: "/p", tmuxName: "t-1", arrival: ASK }]);
    expect(arrives()).toEqual([]);
  });

  it("恢复成了 ⇒ 那台附带的一句照说", async () => {
    reply = opened("running", { note: "附带的一句" });
    await openSession("devbox", RESUME);
    expect(toasts.toast.mock.calls.map((c) => c[0])).toContain("附带的一句");
  });
});

describe("失败按码挑按钮，那一句是那台的原话", () => {
  it("★ 每个码：只有选不了号 · 对齐重试两种带按钮；那一句原样上屏（标题 ＋ 正文 ＝ 那一句）", async () => {
    const withButton = new Set<string>();
    for (const code of openCodes()) {
      vi.clearAllMocks();
      refusal = { code, said: `第一行 ${code}\n第二行`, data: { field: null, unavailable: code === "account_unavailable" ? { requested: "z", pinned: false, listKnown: true, alternative: "b" } : null } };
      expect(await openSession("devbox", RESUME)).toBe(false);
      expect(term.openTerminal).not.toHaveBeenCalled();
      const t = toasts.toast.mock.calls[0] ?? resync.offerResyncRetry.mock.calls[0]?.slice(2);
      if (code === "wrong_owner") {
        withButton.add(code);
        const [, sid, head, said] = resync.offerResyncRetry.mock.calls[0];
        expect([sid, `${head}\n${said}`]).toEqual(["s-1", `第一行 ${code}\n第二行`]);
        continue;
      }
      expect(`${t[0]}\n${t[1]}`).toBe(`第一行 ${code}\n第二行`);
      if (t[2]?.action) withButton.add(code);
    }
    expect(withButton).toEqual(new Set(["account_unavailable", "wrong_owner"]));
  });

  it("选不了号：点按钮 ⇒ 点名替代号再问一次；没有替代 / 清单读不出 ⇒ 按账号 0 再问", async () => {
    for (const [u, want] of [
      [{ requested: "z", pinned: true, listKnown: true, alternative: "b" }, { kind: "named", name: "b" }],
      [{ requested: "z", pinned: true, listKnown: true, alternative: null }, { kind: "base" }],
      [{ requested: "z", pinned: false, listKnown: false, alternative: "b" }, { kind: "base" }],
    ] as const) {
      vi.clearAllMocks();
      sent.length = 0;
      refusal = { code: "account_unavailable", said: "选不了", data: { field: null, unavailable: u } };
      await openSession("devbox", RESUME);
      reply = opened("started");
      toasts.toast.mock.calls[0][2].action[0].run();
      await flush();
      expect(sent.map((s) => s.body.account)).toEqual([undefined, want]);
    }
  });

  it("★ 选不了号、那台说给登录 ⇒ 那一条上另有［登录…］：开那台那个号的登录抽屉（同新建会话框那一颗，A2-17-11-1）", async () => {
    refusal = { code: "account_unavailable", said: "z 需登录", data: { field: null, unavailable: { requested: "z", pinned: true, listKnown: true, alternative: "b", login: true } } };
    await openSession("devbox", RESUME);
    const acts = toasts.toast.mock.calls[0][2].action as { label: string; run: () => void }[];
    expect(acts.map((a) => a.label)).toEqual([copyText("newSession.account.useAlt", { alt: "b" }), copyText("newSession.account.login")]);
    acts[1].run();
    expect(drawer.openLoginDrawer).toHaveBeenCalledWith(expect.objectContaining({ origin: "devbox", target: { kind: "account", account: "z" } }));
  });

  it("★ 选不了号、那台说不给登录（别家的号 · 登不了）⇒ 只有［改用 {替代}］、没有［登录…］", async () => {
    refusal = { code: "account_unavailable", said: "z 选不了", data: { field: null, unavailable: { requested: "z", pinned: false, listKnown: true, alternative: "b", login: false } } };
    await openSession("devbox", RESUME);
    const acts = toasts.toast.mock.calls[0][2].action as { label: string; run: () => void }[];
    expect(acts.map((a) => a.label)).toEqual([copyText("newSession.account.useAlt", { alt: "b" })]);
  });

  it("记录已不在 ⇒ 零次开窗（标签页的「记录已不在」由那台账本重发一帧脸）", async () => {
    refusal = { code: "record_gone", said: "不在", data: { field: null, unavailable: null } };
    await openSession("devbox", RESUME);
    expect(term.openTerminal).not.toHaveBeenCalled();
  });

  it("★ 转过去那一跳回 unsure（写出去之后断了）⇒ 不当拒：警示档说那一句、不带按钮（R35）", async () => {
    refusal = { code: "unsure", said: "与 devbox 的链路中途中断 · 结果未知", data: null };
    expect(await openSession("devbox", RESUME)).toBe(false);
    expect(toasts.toast).toHaveBeenCalledTimes(1);
    const [title, , opts] = toasts.toast.mock.calls[0];
    expect(title).toBe("与 devbox 的链路中途中断 · 结果未知");
    expect(opts.level).toBe("warn");
    expect(opts.action).toBeUndefined();
  });

  it("★ 那台回 fork_unsure（叉了没等到回话）⇒ 警示档、不带按钮、不再发请求", async () => {
    refusal = { code: "fork_unsure", said: "分叉结果未知 · 新会话可能已建成", data: { field: null, unavailable: null } };
    const fork = { what: { kind: "new", agent: "codex", cwd: "/p", fork: { sid: "s-1", uuid: "u-1" } }, local: false } as unknown as SessionOpenReq;
    expect(await openSession("devbox", fork)).toBe(false);
    expect(sent.filter((s) => s.op === "session-open")).toHaveLength(1);
    const [title, , opts] = toasts.toast.mock.calls[0];
    expect(title).toBe("分叉结果未知 · 新会话可能已建成");
    expect(opts.level).toBe("warn");
    expect(opts.action).toBeUndefined();
  });
});

describe("开窗失败 · 在飞", () => {
  it("★ 开窗失败 ⇒「终端未打开」＋ 在哪跑 ＋ 那一行 ＋［复制命令］，不自动写剪贴板；点了剪贴板里是那一行（A2-17-8-2）", async () => {
    reply = opened("window");
    term.openTerminal.mockRejectedValue(new Error("拉不起"));
    expect(await openSession("devbox", RESUME)).toBe(false);
    expect(clip.writeClipboard, "不许自动写剪贴板").not.toHaveBeenCalled();
    const [title, body, opts] = toasts.toast.mock.calls[0] as [string, string, { action?: { label: string; run: () => void } | { label: string; run: () => void }[] }];
    expect(title).toBe(copyText("sessionOpen.terminal.notOpened"));
    expect(body).toBe(`${copyText("sessionOpen.copy.runRemote", { machine: "devbox" })}\nline:window`);
    const acts = [opts.action ?? []].flat();
    expect(acts.map((a) => a.label)).toEqual([copyText("terminalOpen.noTerminal.copy")]);
    acts[0].run();
    expect(clip.writeClipboard).toHaveBeenCalledWith("line:window");
    expect(arrives()).toEqual([]);
  });

  it("这台找不到终端（按壳回的结局判）⇒ 照实说 ＋［设置］［复制命令］，不自动写剪贴板；只是话里带着那一句的真失败 ⇒ 也只给［复制命令］", async () => {
    reply = opened("window");
    term.openTerminal.mockRejectedValueOnce(new NoTerminalWindow("line:window", { said: "壳·一句", title: "壳·标题", detail: "壳·说明" }));
    await openSession("<local>", { ...RESUME, local: true });
    expect(clip.writeClipboard, "不许自动写剪贴板").not.toHaveBeenCalled();
    const [title, detail, opts] = toasts.toast.mock.calls[0] as [string, string, { action?: { label: string; run: () => void }[] }];
    expect([title, detail], "壳写好的那两句照摆").toEqual(["壳·标题", "壳·说明"]);
    expect((opts.action ?? []).map((x) => x.label)).toEqual([copyText("mobDrawer.settings.aria"), copyText("terminalOpen.noTerminal.copy")]);
    vi.clearAllMocks();
    clip.writeClipboard.mockResolvedValue(undefined);
    term.openTerminal.mockRejectedValueOnce(new Error(copyText("rsLaunch.posix.noTerminalWindow")));
    await openSession("<local>", { ...RESUME, local: true });
    expect(clip.writeClipboard).not.toHaveBeenCalled();
    expect(toasts.toast.mock.calls[0][0]).toBe(copyText("sessionOpen.terminal.notOpened"));
    expect(toasts.toast.mock.calls[0][1]).toBe(`${copyText("sessionOpen.copy.runLocal")}\nline:window`);
  });

  it("★ 同一条在飞再点 ⇒ 零次第二问；别的那台同一个 sid 照问", async () => {
    let open: () => void = () => {};
    gate = new Promise<void>((r) => (open = r));
    reply = opened("started");
    const first = openSession("devbox", RESUME);
    const again = openSession("devbox", RESUME);
    const other = openSession("lab", RESUME);
    await flush();
    open();
    expect(await again).toBe(false);
    await Promise.all([first, other]);
    expect(sent.filter((s) => s.op === "session-open").map((s) => s.origin)).toEqual(["devbox", "lab"]);
  });
});
