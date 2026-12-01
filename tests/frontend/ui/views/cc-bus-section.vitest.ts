// cc-bus 驾驶舱的 DOM 行为断言。守的是几条**红线级**性质，不是渲染细节：
//   ① 构造时不发远端请求（不预取、不轮询）；
//   ② 「登记」与「在线」分开呈现——读名单时**不得**顺带逐个查在线；
//   ③ 读不到要说清，不留空面板；
//   ④ 驾驶舱不起、不收会话，也不广播（起会话走「开会话」）。
// 界面经通道直接说后端的 `bus-*`（`src/frontend/ui/features/bus/cc-bus-control.ts`）；这里的替身直接答 `chan_call`，
//   通道那一跳的判据在 `tests/frontend/ui/cc-bus-control.vitest.ts`。
import { describe, it, expect, vi, beforeEach } from "vitest";
import { componentSources } from "../../../test-support/component-sources";
const mockInvoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: mockInvoke }));

import { CcBusSection } from "../../../../src/frontend/ui/features/bus/views/cc-bus-section";
import { __resetMachineContextForTests, getCurrentMachine, setCurrentMachine } from "../../../../src/frontend/ui/machine-context";
import { closeMenu } from "../../../../src/frontend/ui/kit/menu";
import { select } from "../../../../src/frontend/ui/kit/select";
import { machineName } from "../../../../src/frontend/ui/ipc/chan-caller";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { nonEmpty } from "../../../test-support/non-empty.ts";
import { chanArgsJson, chanReply, refusedReply, type ChanCallArgs } from "../../../test-support/chan-fake";

const ROSTER = {
  agents: [
    { id: "proj_cc", title: "占位标题甲", unread: 2, live: false },
    { id: "KVM_cc", title: "占位标题乙", unread: 0, live: true },
    { id: "gone_cc", title: "占位标题丙", unread: 0, live: null },
  ],
  summary: "名单那一句（夹具）",
};

/** 等微任务队列排空（section 内部是 async 通道链）。 */
const flush = async () => {
  for (let i = 0; i < 24; i++) await Promise.resolve();
};

type Answer = (op: string, body: Record<string, unknown>) => unknown;

/** 替身：本机后端各台的成品固定（`machine-read` 照 `remotes` 答）；别的 `chan_call` 交给 `answer`（抛 ⇒ 对端说「不行」，原话原样）。 */
function serve(answer: Answer, remotes: string[] = ["<local>", "devbox"]): void {
  mockInvoke.mockImplementation(async (cmd: string, a: unknown) => {
    if (cmd !== "chan_call") throw new Error(`没想到会调 ${cmd}`);
    const args = a as ChanCallArgs;
    if (args.op === "machine-read") return chanReply({ machines: Object.fromEntries(remotes.map((o) => [o, { state: "up" }])) });
    let v: unknown;
    try {
      v = answer(args.op, chanArgsJson(args) as Record<string, unknown>);
    } catch (e) {
      throw refusedReply("failed", e instanceof Error ? e.message : String(e));
    }
    return chanReply(v);
  });
}

/** 这一趟发出去的 `(origin, op, 请求体)`。 */
function chanCalls(): [string, string, Record<string, unknown>][] {
  return mockInvoke.mock.calls
    .filter(([cmd]) => cmd === "chan_call")
    .map(([, a]) => [(a as ChanCallArgs).origin, (a as ChanCallArgs).op, chanArgsJson(a as ChanCallArgs) as Record<string, unknown>]);
}

const ops = (op: string) => chanCalls().filter((c) => c[1] === op);

beforeEach(() => {
  mockInvoke.mockReset();
  __resetMachineContextForTests();
  document.body.replaceChildren();
});

/** 机器下拉（kit 的下拉，不是系统原生那一个：原生的不跟主题）里列的那几台（照面板里的字）。 */
function originLabels(s: CcBusSection): string[] {
  const sel = s.element.querySelector<HTMLElement>(".cc-bus-origin");
  expect(sel?.tagName).toBe("BUTTON");
  expect(sel?.getAttribute("aria-haspopup")).toBe("listbox");
  sel!.click();
  const got = [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role^="menuitem"]')].map((b) => b.textContent ?? "");
  closeMenu();
  return got;
}

/** 起面板、点一次「读取」。 */
async function readOnce(answer: Answer = () => ROSTER): Promise<CcBusSection> {
  serve(answer);
  const s = new CcBusSection();
  document.body.appendChild(s.element);
  await flush();
  (s.element.querySelector(".cc-bus-read") as HTMLButtonElement).click();
  await flush();
  return s;
}

describe("cc-bus 驾驶舱：不预取、不轮询", () => {
  it("构造时只列一次远端清单，不发任何通道往返；驾驶舱里没有装 cc-bus 的按钮（装在扩展页）", async () => {
    serve(() => {
      throw new Error("不该在构造时问后端");
    });
    const s = new CcBusSection();
    document.body.appendChild(s.element);
    await flush();
    expect(chanCalls().map((c) => c[1])).toEqual(["machine-read"]);
    expect(s.element.querySelector(".cc-bus-status")?.textContent).toContain(copyText("ccBus.build.notRead"));
    expect(s.element.querySelector(".cc-bus-deploy")).toBeNull();
  });

  it("★ 列哪几台远端照本机后端各台的成品（`machine-read`）：「连接这台」关着的那台不列，本机在末尾", async () => {
    mockInvoke.mockImplementation(async (cmd: string, a: unknown) => {
      if (cmd !== "chan_call") throw new Error(`没想到会调 ${cmd}`);
      if ((a as ChanCallArgs).op !== "machine-read") throw new Error("构造时只问各台的成品");
      return chanReply({ machines: { "<local>": { state: "up" }, devbox: { state: "down" }, off: { state: "disabled" } } });
    });
    const s = new CcBusSection();
    document.body.appendChild(s.element);
    await flush();
    expect(originLabels(s)).toEqual(["devbox", machineName("<local>")]);
  });

  it("★ 下拉换一台 ⇒ 写进共用的「当前机器」，点「读取」问的是那一台；共用的换了 ⇒ 下拉跟着换", async () => {
    serve(() => ROSTER, ["<local>", "devbox", "gpu-01"]);
    const s = new CcBusSection();
    document.body.appendChild(s.element);
    await flush();
    s.element.querySelector<HTMLElement>(".cc-bus-origin")!.click();
    const pick = [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role^="menuitem"]')].find((b) => b.textContent === "gpu-01");
    pick!.click();
    expect(getCurrentMachine()).toBe("gpu-01");
    (s.element.querySelector(".cc-bus-read") as HTMLButtonElement).click();
    await flush();
    expect(ops("bus-list").map((c) => c[0])).toEqual(["gpu-01"]);
    setCurrentMachine("<local>");
    expect((s.element.querySelector(".cc-bus-origin") as HTMLElement).dataset.value).toBe("<local>");
  });

  it("★ 机器下拉的宽照 kit 下拉的定宽那一项（宽只住 kit 一处，这里不另写）", () => {
    serve(() => ROSTER);
    const s = new CcBusSection();
    const el = s.element.querySelector<HTMLElement>(".cc-bus-origin")!;
    const fixed = select({ label: "x", options: [], fixed: true }).el;
    expect([el.style.flex, el.style.width]).toEqual([fixed.style.flex, fixed.style.width]);
    const code = componentSources("features/bus/views", "cc-bus-section").map((f) => f.code).join("\n");
    expect(code).not.toMatch(/style\.width\s*=/);
  });

  it("点「读取」才问一次那台的 `bus-list`", async () => {
    await readOnce();
    expect(ops("bus-list")).toEqual([["devbox", "bus-list", {}]]);
  });

  it("源码里没有定时器（红线：不新增轮询）", () => {
    const files = componentSources("features/bus/views", "cc-bus-section");
    nonEmpty(files);
    const code = files.map((f) => f.code).join("\n");
    expect(code).not.toMatch(/setInterval|requestAnimationFrame/);
    expect(code).not.toMatch(/setTimeout\s*\(/);
  });

  it("★ 驾驶舱不起、不收会话，不广播，也不发信：按钮只有读取 · 检查 · 收件箱（另有选机器的下拉），没有输入框", async () => {
    const s = await readOnce();
    // 按钮的样子归 kit/button；这里只认各自那一个 `cc-bus-*` 钩子。选机器的下拉不是动作。
    const acts = [...s.element.querySelectorAll("button")].filter((b) => !b.classList.contains("cc-bus-origin"));
    const buttons = new Set(acts.flatMap((b) => [...b.classList].filter((c) => c.startsWith("cc-bus-"))));
    expect([...buttons].sort()).toEqual(["cc-bus-check", "cc-bus-inbox", "cc-bus-read"]);
    expect(s.element.querySelectorAll("input")).toHaveLength(0);
  });
});

describe("登记 ≠ 在线", () => {
  it("在线那一格照名单里那一条的 `live` 画（不在线 · 在线 · 判不了 ⇒ 未知），读名单不逐行另问", async () => {
    const s = await readOnce();
    expect(ops("bus-list")).toHaveLength(1);
    const cells = [...s.element.querySelectorAll<HTMLElement>(".cc-bus-online")];
    expect(cells.map((e) => e.textContent)).toEqual([
      copyText("machinePage.state.down"),
      copyText("ccBus.check.online"),
      copyText("ccBus.row.onlineUnknown"),
    ]);
    expect(cells.map((e) => e.dataset.state)).toEqual(["no", "yes", "unknown"]);
    // 名单上方那一句由后端写好（登记几个 · 登记的不一定在线），界面照抄。
    expect(s.element.querySelector(".cc-bus-status")?.textContent).toBe("名单那一句（夹具）");
  });

  it("点某一行的「检查」只改那一行", async () => {
    const s = await readOnce();
    const rows = [...s.element.querySelectorAll<HTMLElement>(".cc-bus-row")];
    (rows[1].querySelector(".cc-bus-check") as HTMLButtonElement).click();
    await flush();
    expect(ops("bus-list")).toHaveLength(2);
    expect(rows[1].querySelector(".cc-bus-online")?.textContent).toBe(copyText("ccBus.check.online"));
    expect(rows[0].querySelector(".cc-bus-online")?.textContent, "别的行照名单画、不跟着变").toBe(copyText("machinePage.state.down"));
  });

  it("查失败 ≠ 不在线（不能把网络抖动报成 agent 死了）", async () => {
    const s = await readOnce();
    serve(() => {
      throw new Error("connection reset");
    });
    const row = s.element.querySelector<HTMLElement>(".cc-bus-row")!;
    (row.querySelector(".cc-bus-check") as HTMLButtonElement).click();
    await flush();
    const el = row.querySelector<HTMLElement>(".cc-bus-online")!;
    expect(el.textContent).toContain("connection reset");
    expect(el.textContent).not.toBe(copyText("machinePage.state.down"));
    expect(el.dataset.state).toBe("error");
  });
});

describe("如实呈现", () => {
  it("读取失败要说清，不能留空面板让人以为「没有 agent」", async () => {
    const s = await readOnce(() => {
      throw new Error("ssh timeout");
    });
    expect(s.element.querySelector(".cc-bus-status")?.textContent ?? "").toContain("ssh timeout");
    expect(s.element.querySelectorAll(".cc-bus-row")).toHaveLength(0);
  });

  it("名单是空的 ⇒ 说「没有」，不留空白", async () => {
    const s = await readOnce(() => ({ agents: [] }));
    expect(s.element.querySelector(".cc-bus-list")?.textContent).toBe(copyText("ccBus.render.empty"));
  });

  it("★ 无远端时**仍能读本机**，只是说清没有远端", async () => {
    serve(() => ROSTER, []);
    const s = new CcBusSection();
    document.body.appendChild(s.element);
    await flush();
    expect((s.element.querySelector(".cc-bus-read") as HTMLButtonElement).disabled).toBe(false);
    expect(s.element.querySelector(".cc-bus-status")?.textContent).toContain(copyText("ccBus.machine.noRemote"));
    expect(originLabels(s)).toEqual([machineName("<local>")]);
  });

  it("每一行摆后端给的标题，会话 id 另一格照摆", async () => {
    const s = await readOnce();
    const metas = [...s.element.querySelectorAll(".cc-bus-meta")].map((e) => e.textContent);
    expect(metas).toEqual(["proj_cc", "KVM_cc", "gone_cc"]);
    const titles = [...s.element.querySelectorAll(".cc-bus-id")].map((e) => e.textContent);
    expect(titles).toEqual(["占位标题甲", "占位标题乙", "占位标题丙"]);
  });
});

/** 收件箱的一封信（规范信封的形状；占位值）。 */
function env(over: Record<string, unknown>): Record<string, unknown> {
  return {
    id: "m19a1b2c3d4e0001",
    ts: "2026-07-26T12:06:19Z",
    from: "peer-a",
    to: "proj-b",
    tier: 2,
    act: "inform",
    act_said: "SAID-inform",
    title: "占位标题",
    re: null,
    refs: [],
    text: "",
    ...over,
  };
}

describe("收件箱", () => {
  it("收件箱按需读，一次一个 agent", async () => {
    const s = await readOnce((op) =>
      op === "bus-inbox"
        ? { messages: [env({ from: "KVM-cc", title: "A 好了", line: "KVM-cc · A 好了（夹具）" })], skipped: 0, truncated: false }
        : ROSTER,
    );
    const row = s.element.querySelector<HTMLElement>(".cc-bus-row")!;
    (row.querySelector(".cc-bus-inbox") as HTMLButtonElement).click();
    await flush();
    expect(ops("bus-inbox")).toEqual([["devbox", "bus-inbox", { id: "proj_cc" }]]);
    expect(row.querySelector(".cc-bus-detail")?.textContent).toContain("KVM-cc");
    expect(row.querySelector(".cc-bus-detail")?.textContent).toContain("A 好了");
  });

  it("收件箱一行照抄后端写好的那一行（时刻 · 发信方 · 动作 · 标题 · 正文由后端拼）", async () => {
    const s = await readOnce((op) =>
      op === "bus-inbox"
        ? {
            messages: [env({ act: "ask", act_said: "SAID-ask", title: "要不要合", text: "hello", line: "第一行（夹具）" }), env({ from: "", ts: "", title: "只有标题", line: "第二行（夹具）" })],
            skipped: 0,
            truncated: false,
          }
        : ROSTER,
    );
    const row = s.element.querySelector<HTMLElement>(".cc-bus-row")!;
    (row.querySelector(".cc-bus-inbox") as HTMLButtonElement).click();
    await flush();
    const lines = [...row.querySelectorAll(".cc-bus-msg-line")].map((l) => l.textContent);
    expect(lines).toEqual(["第一行（夹具）", "第二行（夹具）"]);
  });

  it("空收件箱要说「空」，不能留个空白让人以为坏了", async () => {
    const s = await readOnce((op) => (op === "bus-inbox" ? { messages: [], skipped: 0, truncated: false } : ROSTER));
    const row = s.element.querySelector<HTMLElement>(".cc-bus-row")!;
    (row.querySelector(".cc-bus-inbox") as HTMLButtonElement).click();
    await flush();
    expect(row.querySelector(".cc-bus-detail")?.textContent).toBe(copyText("ccBus.inbox.empty"));
  });
});
