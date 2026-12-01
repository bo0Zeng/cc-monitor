/**
 * 登录抽屉（账号 · MCP 同一个）：每个动作交的命令 · 结果照后端的 `again` 画。
 *
 * - 开抽屉同时 `login-start`（入参 ＝ 交进来的目标 ＋ `browserHere`：本机 ⇒ 真、远端 ⇒ 假）；回包前［打开登录页］转圈。
 * - 回包：［打开登录页］用系统浏览器开 `url` ·［复制链接］进剪贴板 · `auto` 才画「登录页完成后自动结束」· 那一格名字照 `paste`。
 * - ［粘贴］从剪贴板原样填 ·［提交］`login-finish {job, pasted}`：成了 ⇒ 抽屉关、不撤；失败照 `again`：
 *   `paste` ⇒ 那一格下面那一句、作业还在 · `restart` ⇒ 红条 ＋［重新开始］（再发一次 `login-start`）、底部［关闭］· `none` ⇒ 只有那一句。
 * - ［取消］· ✕ · Esc · 点遮罩 ⇒ `login-cancel {job}`，不确认；作业已经没了 ⇒ 不发。
 * - 推来的 `changed {login, key: job}`：`done` ⇒ 抽屉自己关；`failed` ⇒ 红条 ＋［重新开始］。
 */
import { describe, it, expect, vi, beforeEach, afterAll } from "vitest";

/**
 * 这份文件起的一次性定时器（［复制链接］那一勾换回 · 焦点停够才出的提示 …）：文件跑完时还挂着的，会在环境拆掉之后才响、
 * 去碰已经没有的 `document`（慢的跑法里报成未处理错误）。记下还没响 · 没撤的，收尾时等它们走完再交环境。
 */
const pendingTimers = new Set<ReturnType<typeof setTimeout>>();
{
  const realSet = globalThis.setTimeout;
  const realClear = globalThis.clearTimeout;
  globalThis.setTimeout = ((fn: (...a: unknown[]) => void, ms?: number, ...args: unknown[]) => {
    const h: ReturnType<typeof setTimeout> = realSet(() => {
      pendingTimers.delete(h);
      fn(...args);
    }, ms);
    pendingTimers.add(h);
    return h;
  }) as typeof setTimeout;
  globalThis.clearTimeout = ((h?: ReturnType<typeof setTimeout>) => {
    if (h !== undefined) pendingTimers.delete(h);
    realClear(h);
  }) as typeof clearTimeout;
}

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { pushes } = vi.hoisted(() => ({ pushes: [] as { origin: string; onChanged: (o: string, topic: string, c: { cells: { key: string | null; rev: null; body: unknown }[]; all: boolean }) => void }[] }));
vi.mock("../../../src/frontend/ui/events", () => ({
  subscribeTopics: (origins: string[], topics: string[], on: (o: string, changes: Map<string, unknown>) => void) => {
    if (topics.includes("login"))
      for (const origin of origins) pushes.push({ origin, onChanged: (o, topic, c) => on(o, new Map([[topic, c]])) });
    return Promise.resolve(() => {});
  },
}));

import { invoke } from "@tauri-apps/api/core";
import { openLoginDrawer } from "../../../src/frontend/ui/features/accounts/login-drawer";
import { LOCAL, type Machine } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { chanArgsJson, chanReply, refusedReply, type ChanCallArgs } from "../../test-support/chan-fake";
import { UNTIL_CEILING } from "../../test-support/wall-ceiling";
import { PORTS } from "../../../src/frontend/ui/features/ports";
import { installPorts } from "../../../src/frontend/ui/feature-ports";

// 起会话框 · 恢复菜单 · 登录抽屉经各窗起步时装的口问对方功能：替身摆好之后照窗口那样装上。
installPorts(PORTS);

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;
const tick = () => new Promise((r) => setTimeout(r, 0));
const settle = async () => {
  for (let i = 0; i < 8; i++) await tick();
};

const ACCOUNT = { kind: "account" as const, account: "t1" };
const MCP = { kind: "mcp" as const, agent: "claude", account: "w1", server: "s1", projectDir: null };
const started = (over: Record<string, unknown> = {}) => ({ job: "job-1", url: "https://login.example/x?state=s", paste: "code", auto: true, opened: false, ...over });

/** 每条帧命令怎么答（缺 ⇒ 当场答好）；记下每一发交了什么。 */
let answer: Record<string, (req: unknown) => unknown> = {};
let clip = "";
const sent = (): [string, string, unknown][] => invokeMock.mock.calls.filter(([c]) => c === "chan_call").map(([, a]) => [(a as ChanCallArgs).origin, (a as ChanCallArgs).op, chanArgsJson(a as ChanCallArgs)]);
const ops = () => sent().map(([, op]) => op);
/** 交给壳命令 `os_open` 打开过的网址（用系统浏览器开登录页那一下）。 */
const opened = (): string[] => invokeMock.mock.calls.filter(([c]) => c === "os_open").map(([, a]) => (a as { what: { url: string } }).what.url);

/** 开过的抽屉（每条判据之前关掉上一条留下的，不让它的撤单落进这一条）。 */
const handles: { close(): Promise<boolean> }[] = [];

afterAll(async () => {
  for (const h of handles.splice(0)) await h.close();
  // 等那几个一次性定时器走完（最长的是［复制链接］那一勾换回，1.5 秒）再交环境。
  await vi.waitFor(() => expect(pendingTimers.size, "文件跑完时还挂着定时器：环境拆掉之后它们才响").toBe(0), UNTIL_CEILING);
});

beforeEach(async () => {
  for (const h of handles.splice(0)) await h.close();
  document.body.innerHTML = "";
  clip = "";
  answer = { "login-start": () => started(), "login-finish": () => ({ target: ACCOUNT }), "login-cancel": () => ({ was: true }) };
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, a: ChanCallArgs & { text?: string }) => {
    if (cmd === "clipboard_read") return clip;
    if (cmd === "clipboard_write") {
      clip = a.text ?? "";
      return null;
    }
    if (cmd !== "chan_call") throw new Error(`没料到：${cmd}`);
    const f = answer[a.op];
    if (!f) throw new Error(`没料到这一问：${a.op}`);
    return chanReply(f(chanArgsJson(a)));
  });
});

const drawer = () => document.querySelector<HTMLElement>("aside[data-login-kind]");
const act = (name: string) => drawer()!.querySelector<HTMLButtonElement>(`[data-action="${name}"]`)!;
const input = () => drawer()!.querySelector<HTMLInputElement>('[data-part="paste"] input')!;

async function open(target: typeof ACCOUNT | typeof MCP = ACCOUNT, origin: Machine = LOCAL) {
  const h = openLoginDrawer({ origin, target });
  handles.push(h);
  await settle();
  invokeMock.mock.calls.splice(0, invokeMock.mock.calls.findIndex(([c, a]) => c === "chan_call" && (a as ChanCallArgs).op === "login-start"));
  return h;
}

describe("开抽屉 ＝ 起登录", () => {
  it("★ 开的那一下发 login-start（交进来的目标 ＋ browserHere：本机真、远端假）；回包前［打开登录页］转圈、没有粘贴那一格", async () => {
    let release: (v: unknown) => void = () => {};
    answer["login-start"] = () => new Promise((r) => (release = r));
    invokeMock.mockImplementation(async (cmd: string, a: ChanCallArgs) => (cmd === "chan_call" && a.op === "login-start" ? chanReply(await (answer["login-start"](null) as Promise<unknown>)) : null));
    handles.push(openLoginDrawer({ origin: LOCAL, target: ACCOUNT }));
    await settle();
    expect(sent()).toEqual([[LOCAL, "login-start", { ...ACCOUNT, browserHere: true }]]);
    expect(act("login-open").dataset.busy).toBe("true");
    expect(drawer()!.querySelector('[data-part="paste"]')).toBeNull();
    release(started());
    await settle();
    expect(act("login-open").dataset.busy).toBeUndefined();
    expect(drawer()!.querySelector('[data-part="paste"]')).not.toBeNull();
  });

  it("远端那台 ⇒ browserHere 假；标题照目标（账号 · MCP），目标行只摆名字", async () => {
    await open(MCP, "gpu-01" as Machine);
    expect(sent()[0]).toEqual(["gpu-01", "login-start", { ...MCP, browserHere: false }]);
    expect(drawer()!.getAttribute("aria-label")).toBe(copyText("login.sheet.mcp"));
    expect(drawer()!.querySelector('[data-part="who"]')!.textContent).toContain("s1");
    expect(drawer()!.querySelector('[data-part="who"]')!.textContent).toContain("gpu-01");
    await open(ACCOUNT);
    expect(drawer()!.getAttribute("aria-label")).toBe(copyText("login.sheet.account"));
  });

  it("★ auto 真 ⇒「登录页完成后自动结束」那一行；假 ⇒ 没有；那一格名字照 paste（code ⇒ 授权码 · redirectUrl ⇒ 回跳地址）", async () => {
    await open();
    expect(drawer()!.querySelector('[data-part="auto"]')?.textContent).toBe(copyText("login.sheet.auto"));
    expect(drawer()!.querySelector('[data-part="paste"] label')?.textContent).toBe(copyText("login.paste.code"));
    answer["login-start"] = () => started({ auto: false, paste: "redirectUrl" });
    await open(MCP, "gpu-01" as Machine);
    expect(drawer()!.querySelector('[data-part="auto"]')).toBeNull();
    expect(drawer()!.querySelector('[data-part="paste"] label')?.textContent).toBe(copyText("login.paste.redirectUrl"));
  });

  it("★ paste: showCode ⇒ 链接下面摆那段码 ＋［复制码］、不出粘贴那一格；推来 done ⇒ 抽屉自己关", async () => {
    answer["login-start"] = () => started({ paste: "showCode", code: "ABCD-1234", auto: true });
    await open(ACCOUNT, "gpu-01" as Machine);
    expect(drawer()!.querySelector('[data-part="code-text"]')?.textContent).toBe("ABCD-1234");
    expect(drawer()!.querySelector('[data-part="paste"]'), "显示码不粘回").toBeNull();
    expect(act("login-submit"), "没有［提交］").toBeNull();
    act("login-copy-code").click();
    await settle();
    expect(clip).toBe("ABCD-1234");
    const feed = pushes.find((p) => p.origin === "gpu-01");
    feed!.onChanged("gpu-01", "login", { cells: [{ key: "job-1", rev: null, body: { state: "done" } }], all: false });
    await settle();
    expect(drawer()).toBeNull();
  });

  it("★ paste: noPaste ⇒ 不出粘贴那一格；auto 真 ⇒「登录页完成后自动结束」；后端给了 elsewhere ⇒ 照摆那一句", async () => {
    answer["login-start"] = () => started({ paste: "noPaste", auto: true });
    await open();
    expect(drawer()!.querySelector('[data-part="paste"]')).toBeNull();
    expect(drawer()!.querySelector('[data-part="auto"]')).not.toBeNull();
    expect(drawer()!.querySelector('[data-part="elsewhere"]')).toBeNull();
    answer["login-start"] = () => started({ paste: "noPaste", auto: false, elsewhere: "后端·需在那一台完成" });
    await open(ACCOUNT, "gpu-01" as Machine);
    expect(drawer()!.querySelector('[data-part="paste"]')).toBeNull();
    expect(drawer()!.querySelector('[data-part="auto"]')).toBeNull();
    expect(drawer()!.querySelector('[data-part="elsewhere"]')?.textContent, "照摆后端那一句").toBe("后端·需在那一台完成");
  });

  it("★ opened 真（那一家自己在这台开了登录页）⇒ 那一颗成了［再打开一次］、不当主动作，点了才开第二页", async () => {
    answer["login-start"] = () => started({ opened: true });
    await open();
    expect(act("login-open").textContent).toContain(copyText("login.act.reopen"));
    expect(opened()).toEqual([]);
    act("login-open").click();
    await settle();
    expect(opened()).toEqual([started().url]);
  });

  it("［打开登录页］用系统浏览器开 url（不发命令）·［复制链接］进剪贴板", async () => {
    await open();
    const before = ops().length;
    act("login-open").click();
    act("login-copy").click();
    await settle();
    expect(opened()).toEqual([started().url]);
    expect(clip).toBe(started().url);
    expect(ops().length, "这两样不发命令").toBe(before);
  });
});

describe("粘贴 · 提交 · 结果照 again", () => {
  it("★［粘贴］从剪贴板原样填；［提交］发 login-finish {job, pasted}；成了 ⇒ 抽屉关、不撤", async () => {
    await open();
    clip = "  任意-xyz  ";
    act("login-paste").click();
    await settle();
    expect(input().value).toBe("  任意-xyz  ");
    act("login-submit").click();
    await settle();
    expect(sent().at(-1)).toEqual([LOCAL, "login-finish", { job: "job-1", pasted: "  任意-xyz  " }]);
    expect(drawer()).toBeNull();
    expect(ops()).not.toContain("login-cancel");
  });

  it("★ again: paste ⇒ 那一格下面那一句（照回包 message）、作业还在、底部仍是［取消］", async () => {
    answer["login-finish"] = () => {
      throw refusedReply("bad_paste", "核心·粘的对不上", { again: "paste" });
    };
    invokeMock.mockImplementation(async (cmd: string, a: ChanCallArgs) => {
      if (cmd !== "chan_call") return null;
      return chanReply(answer[a.op](chanArgsJson(a)));
    });
    await open();
    input().value = "x";
    input().dispatchEvent(new Event("input"));
    act("login-submit").click();
    await settle();
    expect(drawer()!.querySelector('[data-part="paste"]')!.textContent).toContain("核心·粘的对不上");
    expect(drawer()!.querySelector("[data-again]")).toBeNull();
    expect(act("login-bottom").textContent).toBe(copyText("kit.dialog.cancel"));
    act("login-bottom").click();
    await settle();
    expect(sent().at(-1)).toEqual([LOCAL, "login-cancel", { job: "job-1" }]);
  });

  it("★ again: restart ⇒ 粘贴区收起、红条那一句 ＋［重新开始］（再发一次同一份 login-start）、底部［关闭］、关时不撤", async () => {
    answer["login-finish"] = () => {
      throw refusedReply("refused", "核心·登录没成", { again: "restart" });
    };
    invokeMock.mockImplementation(async (cmd: string, a: ChanCallArgs) => (cmd === "chan_call" ? chanReply(answer[a.op](chanArgsJson(a))) : null));
    await open();
    input().value = "x";
    input().dispatchEvent(new Event("input"));
    act("login-submit").click();
    await settle();
    const bar = drawer()!.querySelector<HTMLElement>('[data-again="restart"]')!;
    expect(bar.textContent).toContain("核心·登录没成");
    expect(drawer()!.querySelector('[data-part="paste"]')).toBeNull();
    expect(act("login-bottom").textContent).toBe(copyText("kit.drawer.close"));
    [...bar.querySelectorAll("button")].find((b) => b.textContent === copyText("login.act.restart"))!.click();
    await settle();
    expect(sent().filter(([, op]) => op === "login-start").map(([, , a]) => a)).toEqual([{ ...ACCOUNT, browserHere: true }, { ...ACCOUNT, browserHere: true }]);
    expect(drawer()!.querySelector('[data-part="paste"]'), "回到起好那一步").not.toBeNull();
  });

  it("★ again: none ⇒ 只有那一句、不给重来、底部［关闭］；起都没起成时也照它", async () => {
    answer["login-start"] = () => {
      throw refusedReply("unsupported", "核心·不支持在 app 里登录", { again: "none" });
    };
    invokeMock.mockImplementation(async (cmd: string, a: ChanCallArgs) => (cmd === "chan_call" ? chanReply(answer[a.op](chanArgsJson(a))) : null));
    await open();
    const bar = drawer()!.querySelector<HTMLElement>('[data-again="none"]')!;
    expect(bar.textContent).toContain("核心·不支持在 app 里登录");
    expect([...bar.querySelectorAll("button")].some((b) => b.textContent === copyText("login.act.restart"))).toBe(false);
    expect(act("login-bottom").textContent).toBe(copyText("kit.drawer.close"));
    act("login-bottom").click();
    await settle();
    expect(ops()).not.toContain("login-cancel");
  });

  it("★ 起不来、后端说终端窗口那条路在（terminal 真）⇒ 红条上多［在终端窗口里登录］：问那台登录那一行、开终端窗口跑它、抽屉关；假 ⇒ 没有那一颗", async () => {
    const terms: string[] = [];
    const answerAll = async (cmd: string, a: ChanCallArgs & { command?: string }) => {
      if (cmd === "open_terminal_window") {
        terms.push(a.command ?? "");
        return { outcome: "opened" };
      }
      return cmd === "chan_call" ? chanReply(answer[a.op](chanArgsJson(a))) : null;
    };
    answer["accounts-login-cmd"] = () => ({ cmd: "claude-login t1" });
    // 本机那一行也由本机后端 `terminal-ssh` 答（这里原样回交进来的那串）。
    answer["terminal-ssh"] = (a) => ({ window: (a as { command: string }).command, line: (a as { command: string }).command });
    answer["login-start"] = () => {
      throw refusedReply("failed", "核心·起不来", { again: "restart", terminal: false });
    };
    invokeMock.mockImplementation(answerAll);
    await open();
    const named = () => [...drawer()!.querySelectorAll<HTMLButtonElement>('[data-again] button')].map((b) => b.textContent);
    expect(named()).toContain(copyText("login.act.restart"));
    expect(named()).not.toContain(copyText("login.act.terminal"));

    answer["login-start"] = () => {
      throw refusedReply("failed", "核心·起不来", { again: "restart", terminal: true });
    };
    await open();
    expect(named().filter((n) => n === copyText("login.act.restart") || n === copyText("login.act.terminal"))).toEqual([copyText("login.act.restart"), copyText("login.act.terminal")]);
    [...drawer()!.querySelectorAll<HTMLButtonElement>('[data-again] button')].find((b) => b.textContent === copyText("login.act.terminal"))!.click();
    await settle();
    expect(sent().filter(([, op]) => op === "accounts-login-cmd").map(([, , a]) => a)).toEqual([{ name: "t1" }]);
    expect(terms).toEqual(["claude-login t1"]);
    expect(drawer(), "开了终端窗口 ⇒ 抽屉关").toBeNull();
  });
});

describe("取消 · 推来的结局", () => {
  it("★ ✕ · 点遮罩 ⇒ login-cancel {job}，不确认", async () => {
    await open();
    drawer()!.querySelector<HTMLButtonElement>(`button[aria-label="${copyText("kit.drawer.close")}"]`)!.click();
    await settle();
    expect(sent().at(-1)).toEqual([LOCAL, "login-cancel", { job: "job-1" }]);
    expect(drawer()).toBeNull();
    await open();
    const scrim = drawer()!.previousElementSibling as HTMLElement;
    scrim.click();
    await settle();
    expect(sent().filter(([, op]) => op === "login-cancel").length).toBe(2);
    expect(drawer()).toBeNull();
  });

  it("★ 推来 changed {login, key: job} done ⇒ 抽屉自己关、不撤；failed ⇒ 红条 ＋［重新开始］；别的作业号不认", async () => {
    await open();
    const feed = pushes.find((p) => p.origin === LOCAL);
    expect(feed, "起登录之前订好那台的登录推送（一台订一次）").toBeDefined();
    expect(pushes.filter((p) => p.origin === LOCAL).length).toBe(1);
    const push = (key: string, body: unknown) => feed!.onChanged(LOCAL, "login", { cells: [{ key, rev: null, body }], all: false });
    push("job-other", { state: "done" });
    expect(drawer()).not.toBeNull();
    push("job-1", { state: "failed", said: "核心·登录程序退了", detail: "登录程序退出时的输出", again: "restart" });
    expect(drawer()!.querySelector('[data-again="restart"]')!.textContent).toContain("核心·登录程序退了");
    await open();
    push("job-1", { state: "done" });
    await settle();
    expect(drawer()).toBeNull();
    expect(ops()).not.toContain("login-cancel");
  });
});
