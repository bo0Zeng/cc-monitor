// F43：［忘记…］显隐纯逻辑。remote-section 的 DOM 主体重(拉整卡),这里只钉住
// 「库里记着这台的指纹才显示」这条判定,防未来误改成没记也显示(忘掉无意义)。
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import type { Host } from "../../../../src/frontend/ui/generated/Host";
import type { MachineState } from "../../../../src/frontend/ui/generated/MachineState";
import type { FleetLines } from "../../../../src/frontend/ui/generated/FleetLines";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
// config 写只交补丁（`fakeCfg.patches`）；机器表住本机后端，替身照金样回（`machines-fake.ts`：盘是 `fakeMachines.disk`，写完读回的那张交 `fakeMachines.written`）。
vi.mock("../../../../src/frontend/ui/config", async (orig) => (await import("../config-patch-fake")).mockedConfigModule(orig));
// S3：把整个 IPC 面 mock 成一个**会记账的 Proxy** —— 用来钉「渲染机器列表时零次
// 后端调用」。这比源码扫描强：扫描只能证明「没 import」，证明不了「渲染时没调」。
const { ipcCalls, chanOps, chanSent, ipcReplies, machinesReplyEdit } = vi.hoisted(() => ({
  ipcCalls: [] as string[],
  /** 经 `commands.chan_call` 发出去的那几问的 op（按发出顺序）。 */
  chanOps: [] as string[],
  /** 经 `commands.chan_call` 发出去的那几问：问谁 · op · 请求体（按发出顺序）。 */
  chanSent: [] as { origin: string; op: string; req: unknown }[],
  /** 按命令名设定返回值；没设的一律 resolve(undefined)。 */
  ipcReplies: new Map<string, unknown>(),
  /** 机器表那几问的回包在交出去之前再改一笔（金样里的库都是空的；演「库里有这台的指纹」那几条用）。 */
  machinesReplyEdit: { fn: undefined as undefined | ((op: string, reply: Record<string, unknown>) => unknown) },
}));
// jsdom 里没有 Tauri 宿主：真 `invoke` 一调就抛（调用点多是 `() => void …`，抛出去是一条被吞掉的 unhandled rejection）。
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));
vi.mock("../../../../src/frontend/ui/ipc/commands", () => ({
  commands: new Proxy(
    {},
    {
      get: (_t, name: string) => (...args: unknown[]) => {
        ipcCalls.push(name);
        const op = name === "chan_call" ? String((args[0] as { op?: unknown } | undefined)?.op) : "";
        if (name === "chan_call") {
          chanOps.push(op);
          const a0 = args[0] as { origin: string; payload?: number[] };
          const req: unknown = a0.payload ? JSON.parse(new TextDecoder().decode(new Uint8Array(a0.payload))) : null;
          chanSent.push({ origin: a0.origin, op, req });
        }
        // 「会打断什么」按帧命令名回：一个函数 (那台, 请求) ⇒ 那台后端的成品；没摆 ⇒ 原样 reject（问不到）。
        if (op === "machine-interrupts") {
          const answer = ipcReplies.get(op) as ((o: string, req: Record<string, unknown>) => unknown) | undefined;
          if (typeof answer !== "function") return Promise.reject(new Error("没摆"));
          const a0 = args[0] as { origin: string; payload: number[] };
          const req = JSON.parse(new TextDecoder().decode(new Uint8Array(a0.payload))) as Record<string, unknown>;
          const u = new TextEncoder().encode(JSON.stringify(answer(a0.origin, req)));
          return Promise.resolve(u.buffer.slice(u.byteOffset, u.byteOffset + u.byteLength));
        }
        // 卸后端（本机后端 `deploy-uninstall`）：摆的是那一句 ⇒ 回包 `{removed, said}`；摆的是 `Error` ⇒ 后端拒、那一句是它的字。
        if (op === "deploy-uninstall") {
          const reply = ipcReplies.get(op);
          if (reply instanceof Error) {
            const refused = { code: "unreachable", said: reply.message };
            return Promise.reject({ err: "Refused", body: [...new TextEncoder().encode(JSON.stringify(refused))], said: reply.message, detail: "" });
          }
          const u = new TextEncoder().encode(JSON.stringify({ removed: true, said: reply }));
          return Promise.resolve(u.buffer.slice(u.byteOffset, u.byteOffset + u.byteLength));
        }
        // 机器表那三条（本机后端）：照金样回录好的回包；拒 ⇒ 同 monitor 交回来的那一形（`Refused` ＋ 拒绝体 ＋ 那一句）。
        if (op.startsWith("machines-")) {
          const a0 = args[0] as { payload?: number[] };
          const req: unknown = a0.payload ? JSON.parse(new TextDecoder().decode(new Uint8Array(a0.payload))) : null;
          const edit = machinesReplyEdit.fn;
          if (!edit) return machinesChanCall(op, req);
          return machinesChanCall(op, req).then((b) => {
            const reply = JSON.parse(new TextDecoder().decode(new Uint8Array(b))) as Record<string, unknown>;
            const u = new TextEncoder().encode(JSON.stringify(edit(op, reply)));
            return u.buffer.slice(u.byteOffset, u.byteOffset + u.byteLength);
          });
        }
        // 端口转发账（本机后端 `forward-list` · `forward-stop`）：按帧命令名摆了回包 ⇒ 照它回。
        if ((op === "forward-list" || op === "forward-stop") && ipcReplies.has(op)) {
          const u = new TextEncoder().encode(JSON.stringify(ipcReplies.get(op)));
          return Promise.resolve(u.buffer.slice(u.byteOffset, u.byteOffset + u.byteLength));
        }
        const reply = ipcReplies.get(name);
        // 回一个 `Error` ⇒ 这条命令 reject（「没问到」那一形；线上是后端回 `Err`）。
        return reply instanceof Error ? Promise.reject(reply) : Promise.resolve(reply);
      },
    },
  ),
}));
// 测试连接改问本机后端（`remote-probe.ts` 经通道）⇒ 替身同一本账：记帧命令名、按名回结局那一格；
//   `remote-probe:cells` 设了 ⇒ 结局之前先逐格交 `onCell`。收进度流本身由 `tests/frontend/ui/remote-probe.vitest.ts` 钉。
vi.mock("../../../../src/frontend/ui/features/machines/remote-probe", () => ({
  probeMachine: (_m: unknown, onCell: (c: unknown) => void) => {
    ipcCalls.push("remote-probe");
    for (const c of (ipcReplies.get("remote-probe:cells") as unknown[] | undefined) ?? []) onCell(c);
    const reply = ipcReplies.get("remote-probe");
    if (reply instanceof Error) return Promise.reject(reply);
    return Promise.resolve(reply);
  },
}));
// 「从 ~/.ssh/config 导入」那一问问本机常驻后端（`ssh-config-reads.ts` 经通道）⇒ 替身同一本账：
//   记名（帧命令名）、按名回（`Error` ⇒ reject）。
vi.mock("../../../../src/frontend/ui/features/machines/ssh-config-reads", () => {
  // 没设的回那一问成品的空形（真模块只回解码过的值，不会回 `undefined`）。
  const ask = (op: string, empty: unknown) => () => {
    ipcCalls.push(op);
    const reply = ipcReplies.has(op) ? ipcReplies.get(op) : empty;
    return reply instanceof Error ? Promise.reject(reply) : Promise.resolve(reply);
  };
  return {
    importSshHosts: ask("ssh-config-import", { groups: [], partial: false }),
  };
});
import { loadConfig } from "../../../../src/frontend/ui/config";
import { fakeCfg } from "../config-patch-fake";
import { fakeMachines, machinesChanCall, recordedMachines, type MachinesDisk } from "../machines-fake";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { shortFingerprint } from "../../../../src/frontend/ui/features/machines/settings/machine-card";
import { dispatcher } from "../../../../src/frontend/ui/keybindings/registry";
import {
  shouldShowResetFingerprint,
  RemoteSection,
  LOCAL_MACHINE_PAGE_ID,
  accountsSummary,
} from "../../../../src/frontend/ui/features/machines/settings/remote-section";
// F12：数据层已抽到 src/frontend/ui/features/machines/remote-config.ts——数据函数/类型从那里 import。
import {
  parseAddressLines,
  findHostByOrigin,
  patchRemoteConfig,
  readRemoteConfig,
  sftpEligibleHosts,
} from "../../../../src/frontend/ui/features/machines/remote-config";
import type { RemoteConfig } from "../../../../src/frontend/ui/features/machines/remote-config";
import { __setHostFactsForTests } from "../../../../src/frontend/ui/features/machines/settings/host-os";
// 那条**有名字**的告知 —— 名字的家只有一个（`readiness.ts`），
// 判据与 DOM 上那个 `data-code` 断的是同一个串，不在这里另抄一份字面量。
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { stripComments } from "../../../test-support/strip-comments";


/** 菜单里写着 `label` 的那一项（菜单挂在 body 上）。 */
function menuItem(label: string): HTMLButtonElement {
  const it = [...document.querySelectorAll<HTMLButtonElement>('[role^="menuitem"]')].find((b) => (b.textContent ?? "").includes(label));
  if (!it) throw new Error(`菜单里没有「${label}」`);
  return it;
}

/** 开「添加机器」框（kit 对话框挂在 body 上）。 */
async function openAdd(sec: RemoteSection): Promise<HTMLElement> {
  sec.headActions()[0]!.click();
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  return document.querySelector<HTMLElement>('[role="dialog"]')!;
}

/** 删第 i 台远端（行的 ⋯ →「从列表删除」，没有行时点卡片自己的删除）；`commit` ⇒ 点掉撤销条（到点同一条路）。 */
async function removeAt(sec: RemoteSection, i: number, commit = true): Promise<void> {
  const rows = [...sec.element.querySelectorAll<HTMLElement>(".remote-machine-row:not(.remote-machine-local)")];
  if (rows.length > 0) {
    rows[i]!.querySelector<HTMLButtonElement>("button[aria-label]")!.click();
    menuItem(copyText("machineList.menu.remove")).click();
  } else {
    sec.element.querySelectorAll<HTMLButtonElement>(".remote-machine-remove")[i]!.click();
  }
  // 删之前先问壳那台有没有端口转发（「停止转发 n」那半句），等它答回来那一行才拿掉。
  for (let k = 0; k < 4; k++) await new Promise((r) => setTimeout(r, 0));
  if (commit) {
    const close = [...document.querySelectorAll<HTMLButtonElement>("button[aria-label]")].filter(
      (b) => b.getAttribute("aria-label") === copyText("kit.drawer.close"),
    );
    close.at(-1)?.click();
  }
}

describe("F43 shouldShowResetFingerprint", () => {
  it("库里记着 → 显示", () => {
    expect(shouldShowResetFingerprint(["SHA256:abc"])).toBe(true);
  });
  it("库里没记 → 不显示(忘掉无意义)", () => {
    expect(shouldShowResetFingerprint([])).toBe(false);
  });
});

// F08 Phase D 审计：别名生成器 UI 当年从这里迁到了 src/frontend/ui/features/sessions/launch/launcher-diagnostics.ts。
// 今天它住 src/frontend/ui/features/machines/settings/machine-aliases.ts（机器页「本机 → 工具 → 别名」），
// shell 文本由后端渲染；单测在 tests/frontend/ui/settings/machine-aliases.vitest.ts。

describe("F45 parseAddressLines", () => {
  it("按行 trim + 去空行", () => {
    expect(parseAddressLines("192.0.2.2\n  pi:2222 \n\n[::1]:22\n   ")).toEqual([
      "192.0.2.2",
      "pi:2222",
      "[::1]:22",
    ]);
  });
  it("空文本 → 空数组", () => {
    expect(parseAddressLines("")).toEqual([]);
    expect(parseAddressLines("   \n  ")).toEqual([]);
  });
});

describe("F54 findHostByOrigin", () => {
  const mkHost = (label: string, host: string): Host => ({
    label,
    host,
    port: 22,
    user: "u",
    keyPath: "",
    addresses: [],
    jump: "",
    connect: true,
      });
  // 那几行照后端读回的形状（名字是后端算好的那一格）。
  const hosts = [
    { name: "devbox", host: mkHost("devbox", "192.0.2.2") },
    { name: "pi.local", host: mkHost("", "pi.local") },
  ];
  it("命中 label", () => {
    expect(findHostByOrigin(hosts, "devbox")?.host.host).toBe("192.0.2.2");
  });
  it("label 空 → 回退 host 匹配", () => {
    expect(findHostByOrigin(hosts, "pi.local")?.host.host).toBe("pi.local");
  });
  it("找不到 / 空列表 → null", () => {
    expect(findHostByOrigin(hosts, "nope")).toBeNull();
    expect(findHostByOrigin([], "devbox")).toBeNull();
  });
});

describe("F56 jump write→read 往返（D-B1 回归）", () => {
  const host = (jump: string): Host => ({
    label: "devbox",
    host: "192.0.2.2",
    port: 22,
    user: "u",
    keyPath: "",
    addresses: [],
    jump,
    connect: true,
      });

  beforeEach(() => vi.resetAllMocks());

  it("jump 交给写口并读回不丢", async () => {
    await patchRemoteConfig({ upsert: [{ key: null, value: host("bastion") }] });
    // 交出去的那一台含 jump（修前此处丢字段 → undefined，测试红）
    const ins = fakeMachines.sent.mock.calls.at(-1)![1][0] as { value: { jump?: string } };
    expect(ins.value.jump).toBe("bastion");
    expect(fakeMachines.written.mock.calls.at(-1)![0][0]!.jump).toBe("bastion");
    // 读回：盘上是写口读回的那一张
    const back = await readRemoteConfig();
    expect(back.hosts[0].host.jump).toBe("bastion");
  });

  it("空 jump 往返 → 空串（直连）", async () => {
    await patchRemoteConfig({ upsert: [{ key: null, value: host("") }] });
    const back = await readRemoteConfig();
    expect(back.hosts[0].host.jump).toBe("");
  });
});

describe("F83 sftpEligibleHosts", () => {
  const mk = (over: Partial<Host>): Host => ({
    label: "",
    host: "",
    port: 22,
    user: "",
    keyPath: "",
    addresses: [],
    jump: "",
    connect: true,
    ...over,
  });
  const cfg = (hosts: Host[]): RemoteConfig => ({ hosts: hosts.map((h) => ({ name: h.label || h.host, host: h })) });

  it("空 hosts → []", () => {
    expect(sftpEligibleHosts(cfg([]))).toEqual([]);
  });
  it("缺 host 或缺 user → 排除", () => {
    const hosts = [
      mk({ host: "192.0.2.2", user: "u" }), // 全填 → 留
      mk({ host: "192.0.2.3", user: "" }), // 缺 user → 排
      mk({ host: "", user: "u" }), // 缺 host → 排
    ];
    expect(sftpEligibleHosts(cfg(hosts)).map((h) => h.host.host)).toEqual(["192.0.2.2"]);
  });
  it("纯空白 host/user → 排除（trim）", () => {
    const hosts = [mk({ host: "  ", user: "u" }), mk({ host: "h", user: "  " })];
    expect(sftpEligibleHosts(cfg(hosts))).toEqual([]);
  });
  it("多台全填 → 全留（保序）", () => {
    const hosts = [mk({ label: "a", host: "h1", user: "u" }), mk({ label: "b", host: "h2", user: "u" })];
    expect(sftpEligibleHosts(cfg(hosts)).map((h) => h.name)).toEqual(["a", "b"]);
  });
  it("不看 enabled（禁用远端也能纯浏览文件）", () => {
    const hosts = [mk({ host: "h", user: "u" })];
    expect(sftpEligibleHosts(cfg(hosts))).toHaveLength(1);
  });
});

// ---------------------------------------------------------------------------
// S1：**section 层的删除基准**（`loadedKeys`）。
//
// 纯函数那几条钉的是「合并逻辑对」；这一组钉的是「section 把 patch 算对了」——
// 尤其是 remove 的基准取的是「本编辑器加载时见过的 key」，而不是「盘上全量」。
// 这条接线只有十几行，但它正是 S2 拆页后唯一挡在「静默删机器」前面的东西。
// ---------------------------------------------------------------------------
describe("S1 RemoteSection：保存走局部合并", () => {
  const mkH = (label: string, host: string): Host => ({
    label,
    host,
    port: 22,
    user: "u",
    keyPath: "",
    addresses: [],
    jump: "",
    connect: true,
      });

  /** S4b：一个假的分页宿主，记录开了哪些页 / 跳去了哪一页。 */
  function fakePages() {
    const added: { id: string; title: string; element: HTMLElement }[] = [];
    const addedParts: (
      | { connection: HTMLElement; components: HTMLElement; terminal: HTMLElement; uninstall?: HTMLElement }
      | undefined
    )[] = [];
    const removed: string[] = [];
    const navigated: string[] = [];
    const renamed: { id: string; title: string }[] = [];
    return {
      added,
      addedParts,
      removed,
      navigated,
      renamed,
      host: {
        addMachinePage: (
          id: string,
          title: string,
          element: HTMLElement,
          parts?: { connection: HTMLElement; components: HTMLElement; terminal: HTMLElement; uninstall?: HTMLElement },
        ) => {
          added.push({ id, title, element });
          addedParts.push(parts);
        },
        removeMachinePage: (id: string) => void removed.push(id),
        navigateToMachinePage: (id: string) => void navigated.push(id),
        renameMachinePage: (id: string, title: string) => void renamed.push({ id, title }),
      },
    };
  }

  /** 起一个 section 并等它 refresh 完（构造函数里是 `void this.refresh()`）。 */
  async function mount(
    hosts: Host[],
    pages?: ReturnType<typeof fakePages>["host"],
  ): Promise<RemoteSection> {
    vi.mocked(loadConfig).mockResolvedValue({ keepMe: 1 } as unknown as Awaited<ReturnType<typeof loadConfig>>);
    fakeMachines.disk.mockReturnValue(hosts);
    const sec = new RemoteSection({ headless: true, pages });
    // 构造里的 refresh 是 fire-and-forget，让出事件循环等它跑完。
    await new Promise((r) => setTimeout(r, 0));
    return sec;
  }

  /** 写口最近一次写完读回的那一张。 */
  function writtenHosts(): Host[] {
    return fakeMachines.written.mock.calls.at(-1)![0];
  }

  beforeEach(() => vi.resetAllMocks());
  // S9：jsdom 的 UA 是 linux。默认清掉覆盖值，用真实探测（= linux），
  // 需要别的 OS 的那条测试自己置。
  afterEach(() => __setHostFactsForTests(null));

  it("删掉一张卡 ⇒ 只有那台从盘上消失，其余原样", async () => {
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    // 点那张卡的「删除」按钮（走的是真实 onRemove → removeCard → save 路径）。
    expect(sec.element.querySelectorAll(".remote-machine-remove")).toHaveLength(2);
    await removeAt(sec, 0);
    await new Promise((r) => setTimeout(r, 0));
    expect(fakeMachines.written).toHaveBeenCalled();
    expect(writtenHosts().map((h) => h.label)).toEqual(["b"]);
  });

  it("删掉正有端口转发的那台 ⇒ 那一句带「停止转发 n」（数是本机后端答的）；没撤 ⇒ 到点停掉经它的那几条", async () => {
    const answer = (n: number) => (_o: string, req: Record<string, unknown>) => ({ relayedSessions: 0, relayedMaybe: 0, liveStreams: 0, forwards: req.machine ? n : 0 });
    ipcReplies.set("machine-interrupts", answer(2));
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    chanOps.length = 0;
    await removeAt(sec, 0, false);
    expect(document.body.textContent).toContain(copyText("machineList.remove.doneForwards", { machine: "a", n: 2 }));
    ipcReplies.set("machine-interrupts", answer(0));
    await removeAt(sec, 0, false);
    expect(document.body.textContent).toContain(copyText("machineList.remove.done", { machine: "b" }));
    ipcReplies.delete("machine-interrupts");
    // 两条撤销条都点掉（到点同一条路），不留给后面的用例。
    for (const b of [...document.querySelectorAll<HTMLButtonElement>("button[aria-label]")].filter((x) => x.getAttribute("aria-label") === copyText("kit.drawer.close"))) b.click();
    for (let k = 0; k < 4; k++) await new Promise((r) => setTimeout(r, 0));
    expect(chanOps.filter((o) => o === "forward-list"), "到点没去停经它的转发").toHaveLength(1);
  });

  it("删一台到点：只停经它的那几条转发，别台的不碰；撤销了一条都不停", async () => {
    const fwd = (id: string, origin: string) => ({ id, origin, localPort: 1, remoteHost: "localhost", remotePort: 2, state: "running", said: id });
    ipcReplies.set("machine-interrupts", (_o: string, req: Record<string, unknown>) => ({ relayedSessions: 0, relayedMaybe: 0, liveStreams: 0, forwards: req.machine === "a" ? 2 : 0 }));
    ipcReplies.set("forward-list", { forwards: [fwd("fa1", "a"), fwd("fb1", "b"), fwd("fa2", "a")] });
    ipcReplies.set("forward-stop", {});
    try {
      const stops = (): unknown[] => chanSent.filter((c) => c.op === "forward-stop").map((c) => c.req);
      // 撤销了 ⇒ 不停。
      let sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
      chanSent.length = 0;
      await removeAt(sec, 0, false);
      const undo = [...document.querySelectorAll<HTMLButtonElement>("button")].filter((b) => (b.textContent ?? "").startsWith(copyText("kit.toast.undo")));
      undo.at(-1)!.click();
      for (let k = 0; k < 8; k++) await new Promise((r) => setTimeout(r, 0));
      expect(stops(), "撤销了还去停").toEqual([]);
      // 到点 ⇒ 只停经 a 的那两条，b 的不碰。
      document.body.replaceChildren();
      sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
      chanSent.length = 0;
      await removeAt(sec, 0, true);
      for (let k = 0; k < 8; k++) await new Promise((r) => setTimeout(r, 0));
      expect(stops()).toEqual([{ id: "fa1" }, { id: "fa2" }]);
    } finally {
      for (const k of ["machine-interrupts", "forward-list", "forward-stop"]) ipcReplies.delete(k);
    }
  });

  it("★ 删机器：撤销条到点才交本机后端清掉那台的上次值；撤销了就不清", async () => {
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    const forgets = () => chanSent.filter((c) => c.op === "last-seen-write").map((c) => [c.origin, c.req]);
    chanSent.length = 0;
    await removeAt(sec, 0, false);
    expect(forgets(), "撤销条还在：不清").toEqual([]);
    const undo = [...document.querySelectorAll<HTMLButtonElement>("button")].filter((b) => (b.textContent ?? "").startsWith(copyText("kit.toast.undo")));
    undo.at(-1)!.click();
    for (let k = 0; k < 4; k++) await new Promise((r) => setTimeout(r, 0));
    expect(forgets(), "撤销了：不清").toEqual([]);
    // 这个挂法没有机器页：撤回来的卡不回 DOM，眼下能点的删除只剩 b 那张。
    await removeAt(sec, 0);
    for (let k = 0; k < 4; k++) await new Promise((r) => setTimeout(r, 0));
    expect(forgets()).toEqual([["<local>", { origin: "b", forget: true }]]);
  });

  it("★ 改机器名 ⇒ 是**改**那一条，不是新增一台 + 留下孤儿", async () => {
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    const labelInputs = sec.element.querySelectorAll<HTMLInputElement>(
      'input[type="text"]',
    );
    // 第一张卡的第一个文本框就是 label（buildTextRow 顺序：label/host/user/…）。
    const first = labelInputs[0]!;
    first.value = "a-renamed";
    first.dispatchEvent(new Event("change"));
    await new Promise((r) => setTimeout(r, 0));
    const got = writtenHosts();
    expect(got).toHaveLength(2); // ← 分裂的话这里是 3
    expect(got.map((h) => h.label)).toEqual(["a-renamed", "b"]);
  });

  it("★ 〔FIX〕加载之后别处改了一格、再在页上改另一格 ⇒ 盘上那一格不被整台盖掉", async () => {
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    // 加载之后，别处往盘上改了 a 的钥匙路径。
    const disk = structuredClone(fakeMachines.disk() as Host[]);
    disk[0]!.keyPath = "/k/disk";
    fakeMachines.disk.mockReturnValue(disk);
    const first = sec.element.querySelectorAll<HTMLInputElement>('input[type="text"]')[0]!;
    first.value = "a-renamed";
    first.dispatchEvent(new Event("change"));
    await new Promise((r) => setTimeout(r, 0));
    const got = writtenHosts();
    expect(got.map((h) => [h.label, h.keyPath])).toEqual([
      ["a-renamed", "/k/disk"],
      ["b", ""],
    ]);
  });

  it("★ 改名之后再删：列表行 / 导航项 / 盘上那条**三者一起**消失", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
    // 分页模式下编辑表单在**卡片自己那一页**上，不在列表里（`card.element` 被交给
    // `addMachinePage`）—— 所以 label 输入框要从注册进去的那个 element 上取。
    const devboxPage = p.added.find((a) => a.id === "machine:a")!;
    expect(devboxPage, "devbox 那一页要注册进来了，否则下面全是空转").toBeTruthy();
    const first = devboxPage.element.querySelectorAll<HTMLInputElement>('input[type="text"]')[0]!;
    first.value = "a-renamed";
    first.dispatchEvent(new Event("change"));
    await new Promise((r) => setTimeout(r, 0));

    // 修之前：save() 把 persistedKey 改成新 origin，而页是按旧 origin 注册的
    // ⇒ removeCard 现算出 `machine:a-renamed`（不存在）⇒ 三者全留下，盘上却真删了。
    await removeAt(sec, 0);
    await new Promise((r) => setTimeout(r, 0));

    expect(writtenHosts().map((h) => h.label), "盘上真的少一台").toEqual(["b"]);
    expect(p.removed, "那一页要被注销").toContain("machine:a");
    // 按 pageId 筛，别数总行数 —— 第一行是「本机」，它本来就在，数总数会把它算进去。
    const rowIds = [...sec.element.querySelectorAll<HTMLElement>(".remote-machine-row")]
      .map((r) => r.dataset.pageId)
      .filter((i) => i !== LOCAL_MACHINE_PAGE_ID);
    expect(rowIds, "被删那台的列表行要消失，b 那行还在").toEqual(["machine:b"]);
  });

  it("★ 卡片改了名称：左栏导航那一项跟着改（不必重开设置窗）", async () => {
    const p = fakePages();
    await mount([mkH("a", "1.1.1.1")], p.host);
    const page = p.added.find((a) => a.id === "machine:a")!;
    const label = page.element.querySelectorAll<HTMLInputElement>('input[type="text"]')[0]!;
    label.value = "lx";
    label.dispatchEvent(new Event("input"));
    label.dispatchEvent(new Event("change"));
    await new Promise((r) => setTimeout(r, 0));
    expect(p.renamed.at(-1)).toEqual({ id: "machine:a", title: "lx" });
  });

  it("★ 页 id 只许在一个地方算出来（现算公式不许再出现）", () => {
    // **为什么要这条源码扫描**：上面两条行为测试盖住了「删除」与「连点添加」，
    // 但第三个现算点 `refreshMachineRow` 只在 `onStatusChanged` 里被调，
    // 而那条路要真发一次连接测试才走得到 —— 我实测过：把它改回现算，
    // 那两条行为测试**依然全绿**（变异 Q3 exit=0）。
    //
    // 与其造一个很别扭的夹具去触发它，不如直接钉住**病根的形状**：
    // 「`MACHINE_PAGE_PREFIX` 后面直接跟一个会变的表达式」这件事本身。
    // 任何一处把公式抄回去，这条就红。
    const code = stripComments(
      readFileSync(resolve(process.cwd(), "src/frontend/ui/features/machines/settings/remote-section.ts"), "utf8"),
      "ts",
    );
    // 允许的两处：`LOCAL_MACHINE_PAGE_ID` 那个常量、以及 `assignPageId` 里的 `stem`。
    const occurrences = [...code.matchAll(/\$\{MACHINE_PAGE_PREFIX\}/g)].length;
    expect(
      occurrences,
      "MACHINE_PAGE_PREFIX 只该出现在 LOCAL_MACHINE_PAGE_ID 与 assignPageId 两处；" +
        "多出来的那处八成是又把页 id 现算了一遍（改名后会指向不存在的页）",
    ).toBe(2);
    // 反向自检：扫描器真读到了东西（路径写错会是空串，上面那条就恒 0≠2 假红，
    // 但这里显式钉一下更清楚）
    expect(code).toContain("assignPageId");
    // 病根形状本身：`persistedKey ?? hostKey(...)` 不许再出现在页 id 的位置上
    expect(code).not.toMatch(/\$\{MACHINE_PAGE_PREFIX\}\$\{card\./);
  });

  it("★ 两台机器名相同时删掉一台：不静默无效 —— 按键认不出是哪台 ⇒ 整批拒、说出来，盘上不动", async () => {
    // 删除基准若按**集合**算，这里会得出 remove=[]（另一张卡还占着同一个 key）⇒ 删除静默失效，必须挡住。
    // 增删也按键认元素：同一个 origin 两台 ⇒ `removein` 认出不止一台 ⇒ 整批拒（不猜是哪台），banner 说后端写好的那一句
    //   （不是通道那一层的开发者字样）。
    const sec = await mount([mkH("dup", "1.1.1.1"), mkH("dup", "2.2.2.2")]);
    const disk = fakeMachines.disk() as MachinesDisk;
    await removeAt(sec, 0);
    await new Promise((r) => setTimeout(r, 0));
    const sent = fakeMachines.sent.mock.calls.at(-1)!;
    expect(sent[1].map((e) => e.op)).toContain("removein");
    expect(fakeMachines.written).not.toHaveBeenCalled();
    // 那一句是写口拒的那一句（金样里录的，后端写好）。
    const got = recordedMachines(sent[0], disk, sent[1]);
    if (!("refused" in got)) throw new Error("同名两台删一台，写口没拒");
    expect(got.refused.code).toBe("element_gone");
    const banner = sec.element.querySelector(".settings-banner-show")?.textContent ?? "";
    expect(banner).toContain(got.refused.said);
    expect(banner).not.toContain("通道");
  });

  it("删一台只经机器表写口：config.json 一条补丁都不交", async () => {
    const sec = await mount([mkH("a", "1.1.1.1")]);
    await removeAt(sec, 0);
    await new Promise((r) => setTimeout(r, 0));
    expect(fakeMachines.written).toHaveBeenCalled();
    expect(fakeCfg.patches).not.toHaveBeenCalled();
  });

  // 读 `~/.ssh/config` 失败与「真没有别名」原先同形（空下拉 ＋「未找到」）。

  it("★ 渲染机器列表：一个后端请求都不发（1 台 3 台一样；状态灯绝不引入轮询）", async () => {
    // 红线。「打开设置时顺便把 N 台机器都探一遍」听起来不像轮询，
    // 但它是同一件事的另一种说法：一次 UI 动作扇出 N 次 ssh 往返，用户没要求过。
    // 机器表本身住本机后端：每次挂上恰好读它一次（`machines-read`），别的一问都没有。
    const sends = () => ipcCalls.filter((n) => n !== "chan_call").concat(chanOps.filter((o) => o !== "machines-read"));
    ipcCalls.length = 0;
    chanOps.length = 0;
    await mount([mkH("a", "1.1.1.1")]);
    expect(sends()).toEqual([]);
    expect(chanOps).toEqual(["machines-read"]);
    chanOps.length = 0;
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2"), mkH("c", "3.3.3.3")]);
    expect(sends()).toEqual([]);
    expect(chanOps, "台数多了不许多读").toEqual(["machines-read"]);
    // 正控：记账的替身真的记得到（点一次「测试连接」就有一问）——不是因为一次都没记到才「空」。
    [...sec.element.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.includes(copyText("machineCard.build.test")))!.click();
    for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
    expect(ipcCalls).toContain("remote-probe");
    ipcReplies.clear();
  });



  // `computeGaps` 不收 monitor 跑在哪个 OS（`readiness.ts::notApplicable` 头注第 3 条）；
  //   旧 `daemonless: true` 的 config 不产出告知 ⇒ 这两件都没有被测对象。

  it("★ 渲染机器列表不按台数发后端请求", async () => {
    // §1-2：状态灯绝不引入轮询。这块是「新用户第一眼看到的东西」，
    // 更不能因为它就把 N 台机器探一遍。
    localStorage.clear();
    ipcCalls.length = 0;
    await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], fakePages().host);
    const withTwo = [...ipcCalls];
    ipcCalls.length = 0;
    await mount([mkH("a", "1.1.1.1")], fakePages().host);
    expect(withTwo).toEqual([...ipcCalls]);
  });

  it("★ 页头右侧是「添加机器」＋ ⋯（端口转发 · 全部刷新）；全局开关与导入下拉都不在了", async () => {
    const sec = await mount([mkH("a", "1.1.1.1")]);
    const [add, more] = sec.headActions();
    expect(add!.textContent).toContain(copyText("mobHosts.fab.aria"));
    more!.click();
    expect(menuItem(copyText("machineList.menu.portForward"))).toBeTruthy();
    expect(menuItem(copyText("machineList.head.refreshAll"))).toBeTruthy();
    // 全局「启用远端模式」退场（每台自己的「连接这台」）；单个导入的下拉也退场了。
    expect(sec.element.textContent).not.toContain("启用远端模式");
  });

  it("★ 本机是第一行、没有删除按钮", async () => {
    const sec = await mount([mkH("a", "1.1.1.1")], fakePages().host);
    const rows = [...sec.element.querySelectorAll<HTMLElement>(".remote-machine-row")];
    expect(rows[0]!.classList.contains("remote-machine-local")).toBe(true);
    expect(rows[0]!.textContent).toContain(copyText("control.machine.unsure"));
    // 本机删不掉（§40）：它的 ⋯ 里没有「从列表删除」；真机器那行有（反向自检）。
    const labelsOf = (row: HTMLElement): string[] => sec.menuFor(row.dataset.pageId!).map((m) => m.label);
    expect(labelsOf(rows[0]!)).not.toContain(copyText("machineList.menu.remove"));
    expect(labelsOf(rows[1]!)).toContain(copyText("machineList.menu.remove"));
  });

  it("★ 本机行不进 this.cards —— 保存写出去的机器数不变（S1 的边界）", async () => {
    // this.cards 是 S1 保存路径的输入。本机混进去 = 往用户的远端机器列表里
    // 写一台叫「本机」的假机器。
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    await removeAt(sec, 0);
    await new Promise((r) => setTimeout(r, 0));
    const got = writtenHosts();
    expect(got.map((h) => h.label)).toEqual(["b"]);
    expect(got.some((h) => h.label === copyText("control.machine.unsure"))).toBe(false);
  });




  // ---- S4b：每台机器一页 ----

  it("★ 有分页宿主时：每台机器开一页，列表里只留一行（表单不在列表上）", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
    // 本机排第一（§40：本地就是机器列表里的一行），远端跟在后面。
    expect(p.added.map((x) => x.title)).toEqual([copyText("control.machine.unsure"), "a", "b"]);
    expect(p.added.slice(1).map((x) => x.id)).toEqual(["machine:a", "machine:b"]);
    // 列表里是行，不是表单：行上没有 host 输入框（那在详情页上）。
    const rows = [...sec.element.querySelectorAll<HTMLElement>(".remote-machine-row")];
    expect(rows).toHaveLength(3);
    for (const r of rows) expect(r.querySelector("input")).toBeNull();
  });

  it("★ 开设置窗那一下（构造那一趟还没读回又叫 refresh）：机器表只读一次", async () => {
    const p = fakePages();
    vi.mocked(loadConfig).mockResolvedValue({ keepMe: 1 } as unknown as Awaited<ReturnType<typeof loadConfig>>);
    fakeMachines.disk.mockReturnValue([mkH("a", "1.1.1.1")]);
    chanOps.length = 0;
    const sec = new RemoteSection({ headless: true, pages: p.host });
    await sec.refresh();
    expect(chanOps.filter((op) => op === "machines-read")).toHaveLength(1);
  });

  it("★ 机器表再读回来、没变：一页不撤、不重注册（正在看的那一页留着）", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
    const added = p.added.length;
    await sec.refresh();
    expect(p.removed).toEqual([]);
    expect(p.added).toHaveLength(added);
    expect(sec.element.querySelectorAll(".remote-machine-row")).toHaveLength(3);
  });

  it("★ 机器表再读回来、别处改了一台 · 少了一台：改的那台在原页上换新值，只撤少的那一页", async () => {
    const p = fakePages();
    // 机器表金样里录着的两张：devbox · gpu ⇒ 只剩 gpu、地址换了。
    const before = [
      { label: "devbox", host: "d.lan", port: 22, user: "u" },
      { label: "gpu", host: "g.lan", port: 22, user: "u" },
    ] as unknown as Host[];
    const sec = await mount(before, p.host);
    const pageOfGpu = p.added.find((x) => x.id === "machine:gpu")!.element;
    fakeMachines.disk.mockReturnValue([mkH("gpu", "5.5.5.5")]);
    await sec.refresh();
    expect(p.removed).toEqual(["machine:devbox"]);
    expect(p.added.filter((x) => x.id === "machine:gpu")).toHaveLength(1);
    expect([...pageOfGpu.querySelectorAll<HTMLInputElement>("input")].map((i) => i.value)).toContain("5.5.5.5");
    const rows = [...sec.element.querySelectorAll<HTMLElement>(".remote-machine-row")].map((r) => r.dataset.pageId);
    expect(rows).toEqual([LOCAL_MACHINE_PAGE_ID, "machine:gpu"]);
  });

  it("★ 机器表里两台同名（手改出来的）再读回来：还是两张卡，各认各的那一条", async () => {
    const p = fakePages();
    const sec = await mount([mkH("dup", "1.1.1.1"), mkH("dup", "2.2.2.2")], p.host);
    await sec.refresh();
    const cards = (sec as unknown as { cards: { collect(): Host }[] }).cards;
    expect(cards.map((c) => c.collect().host)).toEqual(["1.1.1.1", "2.2.2.2"]);
    expect(p.removed).toEqual([]);
  });

  it("★ 删了一台、撤销条还在时机器表读回来（盘上还有它）：不另建一张，撤销照样放回原来那张", async () => {
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    await removeAt(sec, 0, false);
    expect(sec.element.querySelectorAll(".remote-machine-remove")).toHaveLength(1);
    await sec.refresh();
    expect(sec.element.querySelectorAll(".remote-machine-remove"), "读回来又建了一张被删的").toHaveLength(1);
    const undo = [...document.querySelectorAll<HTMLButtonElement>("button")].filter((b) => (b.textContent ?? "").startsWith(copyText("kit.toast.undo")));
    undo.at(-1)!.click();
    for (let k = 0; k < 4; k++) await new Promise((r) => setTimeout(r, 0));
    const cards = (sec as unknown as { cards: { collect(): Host }[] }).cards;
    expect(cards.map((c) => c.collect().label).sort()).toEqual(["a", "b"]);
  });

  it("★ 机器表再读回来、多了一台：只加那一台，已有的不撤", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
    fakeMachines.disk.mockReturnValue([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2"), mkH("c", "3.3.3.3")]);
    await sec.refresh();
    expect(p.removed).toEqual([]);
    expect(p.added.slice(3).map((x) => x.id)).toEqual(["machine:c"]);
    const rows = [...sec.element.querySelectorAll<HTMLElement>(".remote-machine-row")].map((r) => r.dataset.pageId);
    expect(rows).toEqual([LOCAL_MACHINE_PAGE_ID, "machine:a", "machine:b", "machine:c"]);
  });

  it("★ 卡片交出「连接 / 组件」两块；恢复命令不在机器卡上（住那台后端，机器页「这台上的 cc-monitor」里那一格问那台）", async () => {
    const p = fakePages();
    await mount([mkH("a", "1.1.1.1")], p.host);
    // 直接拿 host 收到的 parts 断言（比翻 DOM 稳）；[0] 是本机页
    const got = p.addedParts[1];
    expect(got, "远端机器页必须带 parts").toBeTruthy();
    const inConn = got!.connection.textContent ?? "";
    const inComp = got!.components.textContent ?? "";
    expect(inConn).toContain(copyText("machineForm.field.host"));
    expect(inConn + inComp).not.toContain(copyText("machineCard.field.resumeCmd"));
  });

  /**
   * 🔴：**机器卡上只有三个动作**。
   *
   * 「组件」栏不许挤成一排按钮。两向钉：
   * · 「组件」栏的按钮**恰好**是 ① 部署后端（部署 · 卸载）与 ② 别名（装别名块 · 卸载别名块）那四颗；
   * · 「连接」栏的按钮**恰好**是动这条连接的那四颗（测试连接 · 推送公钥 · 文件 · 开新 Claude）
   *   ——（外加指纹那一格原有的「重置为 TOFU」）；
   * · 「ccm 助手 / ccm 启动器」这个词在两栏里一个字都不许有（用户逐字「装/卸 ccm 助手是假的」）。
   */
  it("★ MC1：组件栏只剩 ① 部署后端，② 别名在「终端」栏，连接栏是动这条连接的那几颗，「ccm 助手」一个字都不剩", async () => {
    const p = fakePages();
    await mount([mkH("a", "1.1.1.1")], p.host);
    const got = p.addedParts[1]!;
    const labels = (el: HTMLElement): string[] =>
      [...el.querySelectorAll<HTMLButtonElement>("button")]
        .filter((b) => !b.closest("details") && b.getAttribute("role") !== "switch" && b.getAttribute("aria-haspopup") !== "listbox")
        .map((b) => b.textContent ?? "");
    // 别名放「终端」栏：远端那一块与本机「终端 → 别名」同一个位置。
    // 「这台上的 cc-monitor」里归这台连接配置的：恢复命令那一行（没有按钮）＋ 底行右侧那颗「从 a 卸载…」。
    expect(labels(got.components)).toEqual([]);
    expect(got.uninstall?.textContent).toBe(copyText("machineCard.uninstall.open", { machine: "a" }));
    // ② 别名与配置文件是与本机同一个组件（`buildConfigPage`，别名那一行 `data-origin` = 这台）；接上 / 卸载在别名那一行里
    //   （卸那一颗叫「卸载 ccm」、接上之后才出现 —— 由 `machine-aliases.vitest.ts` 的远端卡那一条钉）。栏上的按钮全在那一栏里。
    expect([...got.terminal.querySelectorAll("button")].filter((b) => !b.closest(".cfg-page")).map((b) => b.textContent)).toEqual([]);
    const mgr = got.terminal.querySelector<HTMLElement>(".machine-aliases");
    expect(mgr?.dataset.origin).toBe("a");
    expect(got.terminal.textContent).toContain(copyText("newSession.label.alias"));
    expect(labels(got.connection).filter((t) => t !== copyText("machineCard.field.resetFingerprint")).map((t) => (t.startsWith(copyText("machineCard.conn.more")) ? "MORE" : t))).toEqual([
      copyText("machineCard.field.keyPick"),
      "MORE",
      copyText("machineCard.build.test"),
      copyText("mobPalette.item.key"),
    ]);
    for (const part of [got.connection, got.components, got.terminal]) {
      const txt = [part.textContent ?? "", ...[...part.querySelectorAll("[title]")].map((e) => e.getAttribute("title") ?? "")].join("\n");
      expect(txt).not.toMatch(/ccm (助手|启动器)/);
    }
  });

  it("本机页不带 parts（它没有卡片，不该被拆栏）", async () => {
    const p = fakePages();
    await mount([], p.host);
    expect(p.added[0]!.title).toBe(copyText("control.machine.unsure"));
    expect(p.addedParts[0]).toBeUndefined();
  });

  it("★ 本机那一行的标题跟着本机成品重画：建页时成品没到 ⇒ 机器不明；到了 ⇒ 成品的 name", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1")], p.host);
    const localRow = () => sec.element.querySelector<HTMLElement>(`.remote-machine-row[data-page-id="${LOCAL_MACHINE_PAGE_ID}"]`)!;
    const localName = () => localRow().querySelector<HTMLElement>(".remote-machine-open")!.textContent;
    expect(localName()).toBe(copyText("control.machine.unsure"));
    const m: MachineState = {
      name: "box-1",
      state: "up",
      dot: "up",
      linked: true,
      offline: false,
      askSummary: true,
      reason: null,
      stage: null,
      version: null,
      os: null,
      word: "",
      said: "",
      offlineSaid: "box-1 离线",
      heldSaid: "box-1 离线 · 连上后补交",
      withdrawHeld: "夹具·撤着",
      rewindHeld: "夹具·上一版撤着",
      fixes: [],
      seenHostKey: null,
      expectedHostKey: null,
      detail: null,
    };
    sec.setMachine(LOCAL_MACHINE_PAGE_ID, m);
    expect(localName()).toBe("box-1");
    expect(p.renamed).toContainEqual({ id: LOCAL_MACHINE_PAGE_ID, title: "box-1" });
    // 点的那一句也叫成品的名字（先换标题、再画点）。
    expect(localRow().querySelector(".remote-machine-dot")!.outerHTML).toContain("box-1");
    // 远端那一行的标题是机器表里的键，不跟着动。
    expect(p.renamed.some((r) => r.id === "machine:a")).toBe(false);
  });

  it("★ 问不问那台的账号摘要只照成品 `askSummary`，不照 `state` 另判", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
    const asked = (id: string) => sec.element.querySelector<HTMLElement>(`.remote-machine-row[data-page-id="${id}"]`)!.dataset.summaryAsked;
    const m = (over: Partial<MachineState>): MachineState => ({
      name: "m",
      state: "up",
      dot: "up",
      linked: true,
      offline: false,
      askSummary: true,
      reason: null,
      stage: null,
      version: null,
      os: null,
      word: "",
      said: "",
      offlineSaid: "m 离线",
      heldSaid: "m 离线 · 连上后补交",
      withdrawHeld: "夹具·撤着",
      rewindHeld: "夹具·上一版撤着",
      fixes: [],
      seenHostKey: null,
      expectedHostKey: null,
      detail: null,
      ...over,
    });
    // 连着、成品说不问 ⇒ 不问。
    sec.setMachine("machine:a", m({ askSummary: false }));
    expect(asked("machine:a")).toBeUndefined();
    // 停用、成品说问 ⇒ 照问（没连着 ⇒ 拿上次的那一问）。
    sec.setMachine("machine:b", m({ state: "disabled", dot: "off", linked: false, askSummary: true }));
    expect(asked("machine:b")).toBe("down");
  });

  it("★ 页头那一句照摆本机后端合好的计数那一句，界面不数；本机后端没起来 ⇒ 不出，等下一份", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2"), mkH("c", "3.3.3.3")], p.host);
    const count = () => sec.element.querySelector<HTMLElement>(".remote-machine-count")!.textContent;
    const fleet = (count: string): FleetLines => ({ line: "核心·首屏", hint: "核心·下一行", count, allListed: false });
    const ms = (over: Partial<MachineState>): MachineState => ({
      name: "m",
      state: "up",
      dot: "up",
      linked: true,
      offline: false,
      askSummary: true,
      reason: null,
      stage: null,
      version: null,
      os: null,
      word: "",
      said: "",
      offlineSaid: "m 离线",
      heldSaid: "m 离线 · 连上后补交",
      withdrawHeld: "夹具·撤着",
      rewindHeld: "夹具·上一版撤着",
      fixes: [],
      seenHostKey: null,
      expectedHostKey: null,
      detail: null,
      ...over,
    });
    // 各台成品到了、计数那一句还没到 ⇒ 页头不自己数。
    sec.setMachine("machine:a", ms({ state: "needs_update", word: "w", said: "s" }));
    sec.setMachine("machine:c", ms({ state: "down", dot: "failed", linked: false, offline: true, said: "s" }));
    expect(count()).toBe("");
    sec.setFleet(fleet("核心·机器 4 那一句"));
    expect(count()).toBe("核心·机器 4 那一句");
    // 再来一台的成品、连接变了 ⇒ 页头不动，等后端那一份。
    sec.setMachine("machine:b", ms({ state: "down", dot: "failed", linked: false, offline: true, said: "s" }));
    expect(count()).toBe("核心·机器 4 那一句");
    // 本机后端没起来（壳那一格）⇒ 计数那一句不出。
    sec.setLocalBackend({ state: "down", dot: "failed", tone: "fail", word: "w", said: "s", fixes: [], next: null });
    expect(count()).toBe("");
    // 本机那一台的成品又到了 ⇒ 仍等下一份计数那一句。
    sec.setMachine(LOCAL_MACHINE_PAGE_ID, ms({}));
    expect(count()).toBe("");
    sec.setFleet(fleet("核心·又一句"));
    expect(count()).toBe("核心·又一句");
  });

  it("★ 那一行的点 · 词 · 问题行只由那台成品写；没有成品 ⇒「说不清」那一形", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1")], p.host);
    const row = () => sec.element.querySelector<HTMLElement>('.remote-machine-row[data-page-id="machine:a"]')!;
    const word = () => row().querySelector(".remote-machine-word")!.textContent;
    const problem = () => row().querySelector<HTMLElement>(".machine-problem")!;
    const dotState = () => row().querySelector<HTMLElement>(".remote-machine-dot")!.dataset.state;
    const m: MachineState = {
      name: "a",
      state: "installing",
      dot: "pending",
      linked: false,
      offline: false,
      askSummary: true,
      reason: null,
      stage: null,
      version: null,
      os: null,
      word: "核心·安装中",
      said: "核心·正在装",
      offlineSaid: "核心·a 离线",
      heldSaid: "核心·a 离线 · 连上后补交",
      withdrawHeld: "夹具·撤着",
      rewindHeld: "夹具·上一版撤着",
      fixes: [],
      seenHostKey: null,
      expectedHostKey: null,
      detail: null,
      strip: { tone: "busy", progress: true },
    };
    sec.setMachine("machine:a", m);
    expect(word()).toBe("核心·安装中");
    expect(problem().hidden).toBe(false);
    expect(problem().textContent).toContain("核心·正在装");
    expect(dotState()).toBe("unknown");
    // 那台没有状态了（宿主交 `null`）⇒「说不清」那一形：没问到的点，词与问题行收起。
    sec.setMachine("machine:a", null);
    expect(word()).toBe("");
    expect(problem().hidden).toBe(true);
    expect(dotState()).toBe("unknown");
  });

  it("★ 点机器名 → 跳到它那一页", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1")], p.host);
    const opens = sec.element.querySelectorAll<HTMLButtonElement>(".remote-machine-open");
    opens[1]!.click(); // [0] 是本机
    expect(p.navigated).toEqual(["machine:a"]);
    opens[0]!.click(); // 本机也点得进去
    expect(p.navigated[1]).toBe(LOCAL_MACHINE_PAGE_ID);
  });

  it("★ 删掉一台 → 它那一页也被收掉（否则导航里留个指向已删机器的死项）", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
    await removeAt(sec, 0);
    await new Promise((r) => setTimeout(r, 0));
    expect(p.removed).toContain("machine:a");
    // 剩下：本机 + b
    expect(
      sec.element.querySelectorAll(".remote-machine-row"),
    ).toHaveLength(2);
    // 盘上也真的少了一台（S1 的保存路径没被这次改动带偏）
    expect(writtenHosts().map((h) => h.label)).toEqual(["b"]);
  });

  it("详情页上的卡片没有折叠箭头、也没有删除按钮（删除入口在列表行）", async () => {
    const p = fakePages();
    await mount([mkH("a", "1.1.1.1")], p.host);
    const pageEl = p.added[1]!.element; // [0] 是本机页
    expect(pageEl.querySelector(".remote-machine-toggle")).toBeNull();
    expect(pageEl.querySelector(".remote-machine-remove")).toBeNull();
    // 反向自检：表单本体确实在这一页上
    expect(pageEl.querySelector("input")).not.toBeNull();
  });

  it("★ 重新加载配置时盘上没了的那台收掉页（否则导航里越积越多死项）", async () => {
    // `refresh()` 每次打开设置都会跑。不收旧页的话，改一次机器名就会在导航里
    // 同时留下新旧两项，而旧那项点进去是一台已经不存在的机器。本机那一页建一次就留着。
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1")], p.host);
    expect(p.added.map((x) => x.title)).toEqual([copyText("control.machine.unsure"), "a"]);

    fakeMachines.disk.mockReturnValue([mkH("b", "2.2.2.2")]);
    await sec.refresh();

    expect(p.removed).toContain("machine:a");
    expect(p.removed).toEqual(["machine:a"]);
    expect(p.added.map((x) => x.title)).toEqual([copyText("control.machine.unsure"), "a", "b"]);
    // 列表里也只剩新的那一台（外加恒在的本机行）
    const rows = [...sec.element.querySelectorAll<HTMLElement>(".remote-machine-row")];
    expect(rows.map((r) => r.dataset.pageId)).toEqual([
      LOCAL_MACHINE_PAGE_ID,
      "machine:b",
    ]);
  });

  it("不传分页宿主 = 老形态（卡片就地展开）—— 既有宿主不受影响", async () => {
    const sec = await mount([mkH("a", "1.1.1.1")]);
    // 本机行仍是一行（它一直都在），但远端机器不再被拆成「行 + 页」。
    expect(sec.element.querySelectorAll(".remote-machine-row")).toHaveLength(1);
    // 卡片连同表单仍在列表里，删除按钮也还在卡片上
    expect(sec.element.querySelector(".remote-machine input")).not.toBeNull();
    expect(sec.element.querySelector(".remote-machine-remove")).not.toBeNull();
  });



  /**
   * 机器 ⋯「新建会话…」开的是全产品那一个起新会话框（`new-session.ts`），机器锁定在这一台；
   * 这里一个名字都不铸、一行都不渲（终端名与那一行都在点［新建］时由那台后端出）。
   */
  it("★ 新建会话… ⇒ 开起新会话框、机器锁定在这一台，界面不自己铸名", async () => {
    document.body.innerHTML = "";
    ipcCalls.length = 0;
    chanOps.length = 0;
    const sec = await mount([mkH("a", "1.1.1.1")], fakePages().host);
    sec.menuFor("machine:a").find((m) => m.label === copyText("main.cmd.newSession"))!.onClick!();
    for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
    const dlg = document.querySelector<HTMLElement>('[role="dialog"]');
    expect(dlg, "起新会话框没开出来 —— 下面的断言会零命中地绿").toBeTruthy();
    expect(dlg!.textContent).toContain(copyText("newSession.title.onMachine", { machine: "a" }));
    expect(dlg!.querySelector<HTMLButtonElement>(`button[aria-label="${copyText("detail.label.machine")}"]`)!.disabled).toBe(true);
    expect(chanOps.some((op) => /^launch-render-/.test(op))).toBe(false);
    document.body.innerHTML = "";
  });

  // 认形状 ＋ 机器页「测试连接」那一格不露 `v=… caps=[…]` 日志行；做不到的那几类点开看。
  it("★〔FIX5 续〕测试连接那一格是人话：不含「=」「[」；这台做不到的那几类在一个点开看的格里", async () => {
    localStorage.clear();
    // 每类那一行后端写好（`probe.rs`：那一句 · 不可用几项），界面原样放进那一行。
    const noTmux = "无 tmux 那一行（夹具）";
    ipcReplies.set("remote-probe", {
      said: copyText("beProbe.test.ok"),
      tone: "plain",
      segs: { resolve: "ok", connect: "ok", auth: "ok", ready: "ok" },
      end: {
        backendHello: copyText("beProbe.hello.okGaps", { build: "p5o", gaps: "3", dur: "12 ms" }),
        backendGaps: [{ code: "no_tmux", count: 3, said: "后端·a 无 tmux", row: noTmux }],
        detail: null,
      },
    });
    const sec = await mount([mkH("a", "1.1.1.1")]);
    [...sec.element.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.includes(copyText("machineCard.build.test")))!.click();
    for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
    const box = sec.element.querySelector<HTMLElement>(".remote-test-result")!;
    const text = box.textContent ?? "";
    expect(text, "测试连接那一格没画出那台后端的三格 —— 下面的「不含」会零命中地绿").toContain("p5o");
    expect(text, "机器页那一格露了日志行形").not.toMatch(/[=[]/);
    const gaps = box.querySelector("details");
    expect(gaps?.querySelector("summary")?.textContent).toBe(copyText("tabBatch.result.view"));
    expect(gaps?.textContent).toContain(noTmux);
    // 正控：同一个判法认得出旧的那一形。
    expect("后端响应正常（v=1 build=b1 caps=[\"stream\"] control=ok(3ms)）").toMatch(/[=[]/);
    ipcReplies.clear();
  });


  // 测试连接没过：那一句是人话（原因词），那台写的复制详情挂在［复制详情］上；原话不进句子。
  it("★ 测试连接没过 ⇒ 那一行是人话那一句 ＋［复制详情］，复制的是那句 ＋ 详情", async () => {
    localStorage.clear();
    ipcReplies.set("remote-probe", {
      said: "断开-甲",
      tone: "fail",
      segs: { resolve: "fail", connect: "wait", auth: "wait", ready: "wait" },
      end: { backendHello: null, backendGaps: [], detail: "命令：dial\n原话：夹具原话-乙" },
    });
    const sec = await mount([mkH("a", "1.1.1.1")]);
    [...sec.element.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.includes(copyText("machineCard.build.test")))!.click();
    for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
    const box = sec.element.querySelector<HTMLElement>(".remote-test-result")!;
    expect(box.textContent).toContain("断开-甲");
    expect(box.textContent).not.toContain("夹具原话-乙");
    expect([...box.querySelectorAll("button")].map((b) => b.textContent)).toContain(copyText("detail.act.copy"));
    ipcReplies.clear();
  });

  // 四段与那一句照后端那一格画：收到一格就换（进度那几格的那一句在尾巴上），结局那一格定四段。
  it("★ 测试连接那一行照每一格画：四段的 ✓ ✗ 与尾巴那一句都是后端写好的", async () => {
    localStorage.clear();
    const marks = (box: HTMLElement): string[] =>
      [...box.querySelectorAll<HTMLElement>(".machine-conn-seg")].map((c) => c.dataset.state ?? "");
    let seen: { marks: string[]; tail: string } | null = null;
    const watch = new MutationObserver(() => {
      const box = document.querySelector<HTMLElement>(".machine-conn-segs");
      const tail = box?.querySelector(".machine-conn-seg-tail")?.textContent ?? "";
      if (box && tail === "进度-丙") seen ??= { marks: marks(box), tail };
    });
    watch.observe(document.body, { subtree: true, childList: true, characterData: true });
    ipcReplies.set("remote-probe:cells", [
      { said: "进度-丙", tone: "now", segs: { resolve: "ok", connect: "ok", auth: "ok", ready: "wait" }, end: null },
    ]);
    ipcReplies.set("remote-probe", {
      said: "没等到-丁",
      tone: "fail",
      segs: { resolve: "ok", connect: "ok", auth: "ok", ready: "fail" },
      end: { backendHello: null, backendGaps: [], detail: null },
    });
    const sec = await mount([mkH("a", "1.1.1.1")]);
    document.body.appendChild(sec.element);
    [...sec.element.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.includes(copyText("machineCard.build.test")))!.click();
    for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
    watch.disconnect();
    expect(seen, "进度那一格没画在尾巴上").toEqual({ marks: ["ok", "ok", "ok", "wait"], tail: "进度-丙" });
    const box = sec.element.querySelector<HTMLElement>(".remote-test-result")!;
    expect(marks(box)).toEqual(["ok", "ok", "ok", "fail"]);
    expect(box.textContent).toContain("没等到-丁");
    ipcReplies.clear();
    sec.element.remove();
  });

  // ── 机器表的几条写盘缺陷：回填漏一格、重名、空白卡、端口越界、卸载失败照记成功 ──
  const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));
  const diskHosts = async (): Promise<Host[]> => fakeMachines.disk() as Host[];
  const field = (page: HTMLElement, placeholder: string): HTMLInputElement =>
    [...page.querySelectorAll<HTMLInputElement>("input")].find((i) => i.placeholder === placeholder)!;
  const pageOf = (p: ReturnType<typeof fakePages>, id: string): HTMLElement => p.added.find((a) => a.id === id)!.element;
  const banner = (sec: RemoteSection): string => sec.element.querySelector(".settings-banner")?.textContent ?? "";
  const change = async (input: HTMLInputElement, v: string): Promise<void> => {
    input.value = v;
    input.dispatchEvent(new Event("change"));
    for (let i = 0; i < 6; i++) await tick();
  };

  it("把一台改名成另一台的名字：就地拦住、不存；之后两台照常改得动", async () => {
    const p = fakePages();
    const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
    const pageB = pageOf(p, "machine:b");
    await change(pageB.querySelectorAll<HTMLInputElement>('input[type="text"]')[0]!, "a");
    expect((await diskHosts()).map((h) => h.label)).toEqual(["a", "b"]);
    expect(pageB.textContent).toContain(copyText("addMachine.err.taken", { name: "a" }));
    await change(field(pageOf(p, "machine:a"), copyText("machineCard.field.userHint")), "zz");
    expect((await diskHosts()).map((h) => [h.label, h.user])).toEqual([["a", "zz"], ["b", "u"]]);
    expect(banner(sec)).toBe(copyText("remote.save.done"));
  });


  it("端口越界：就地说、不存（盘上还是原值，不是 22）", async () => {
    const p = fakePages();
    await mount([{ ...mkH("a", "1.1.1.1"), port: 2222 }], p.host);
    const pageA = pageOf(p, "machine:a");
    await change(pageA.querySelector<HTMLInputElement>('input[type="number"]')!, "70000");
    expect((await diskHosts())[0]!.port).toBe(2222);
    expect(pageA.textContent).toContain(copyText("addMachine.err.port"));
    // 改别的格时也不许把越界那一格兜成 22 写进去
    await change(field(pageA, copyText("machineCard.field.userHint")), "root");
    expect((await diskHosts()).map((h) => [h.user, h.port])).toEqual([["root", 2222]]);
    await change(pageA.querySelector<HTMLInputElement>('input[type="number"]')!, "2200");
    expect((await diskHosts())[0]!.port).toBe(2200);
    expect(pageA.textContent).not.toContain(copyText("addMachine.err.port"));
  });

  it("地址清空了点［测试连接］⇒ 说的是机器表那一道（machines-try）回的那一句，界面不另判必填", async () => {
    const p = fakePages();
    await mount([mkH("a", "1.1.1.1")], p.host);
    const pageA = pageOf(p, "machine:a");
    await change(pageA.querySelectorAll<HTMLInputElement>('input[type="text"]')[1]!, "");
    [...pageA.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("machineCard.build.test"))!.click();
    for (let i = 0; i < 6; i++) await tick();
    expect(pageA.querySelector(".remote-test-result")?.textContent).toBe(copyText("addMachine.err.host"));
    expect(chanOps).not.toContain("remote-probe");
  });

  it("改名之后这一页讲的是新名字；那台的偏好住那台、改名不搬", async () => {
    const p = fakePages();
    vi.mocked(loadConfig).mockResolvedValue({
      accounts: { byMachine: { b: { defaultName: "w", modelByAccount: { w: "opus" } } } },
    } as unknown as Awaited<ReturnType<typeof loadConfig>>);
    fakeMachines.disk.mockReturnValue([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")]);
    const sec = new RemoteSection({ headless: true, pages: p.host });
    await tick();
    expect(sec.originOfPage("machine:b")).toBe("b");
    await change(pageOf(p, "machine:b").querySelectorAll<HTMLInputElement>('input[type="text"]')[0]!, "c");
    for (let i = 0; i < 4; i++) await tick();
    expect(sec.originOfPage("machine:b"), "页 id 不变，讲的是改名之后那台").toBe("c");
    // 那台的偏好（每号模型）住那台后端，跟名字无关 ⇒ 改名不搬、config.json 那一段不动。
    const cfg = (await vi.mocked(loadConfig)()) as unknown as { accounts: { byMachine: Record<string, unknown> } };
    expect(cfg.accounts.byMachine).toEqual({ b: { defaultName: "w", modelByAccount: { w: "opus" } } });
  });

  describe("添加机器（两栏对话框）", () => {
    const sshGroups = [
      // 「已在列表里」是后端判的（按地址 ＋ 用户 ＋ 端口）；界面照它灰，不自己比。
      { label: "a", host: "1.1.1.1", port: 22, user: "u", keyPath: null, addresses: [], jump: null, members: [{ alias: "a", host: "1.1.1.1", port: 22, proxyJump: null }], inList: true },
      { label: "gpu", host: "9.9.9.9", port: 22, user: "u", keyPath: null, addresses: ["9.9.9.8"], jump: null, members: [{ alias: "gpu", host: "9.9.9.9", port: 22, proxyJump: null }, { alias: "gpu-b", host: "9.9.9.8", port: 22, proxyJump: null }], inList: false },
    ];
    const tick = () => new Promise((r) => setTimeout(r, 0));
    const okBtn = (dlg: HTMLElement) => [...dlg.querySelectorAll<HTMLButtonElement>("button")].at(-1)!;
    beforeEach(() => {
      vi.resetAllMocks();
      document.body.replaceChildren();
    });

    it("★ 已在列表的那台灰着、勾不了；主按钮按勾上的数写「添加 1 台」；点之前一个字节都不写", async () => {
      ipcReplies.set("ssh-config-import", { groups: sshGroups, partial: false });
      const sec = await mount([mkH("a", "1.1.1.1")], fakePages().host);
      const dlg = await openAdd(sec);
      const rows = [...dlg.querySelectorAll<HTMLElement>(".add-machine-row")];
      expect(rows).toHaveLength(2);
      expect(rows[0]!.dataset.inList).toBe("true");
      expect(rows[0]!.querySelector<HTMLInputElement>('input[type="checkbox"]')!.disabled).toBe(true);
      expect(okBtn(dlg).textContent).toBe(copyText("addMachine.action.ssh", { n: "1" }));
      expect(fakeMachines.written, "框开着就写了盘").not.toHaveBeenCalled();
      ipcReplies.clear();
    });

    it("★ 撞名当场说、主按钮禁用；改掉就能加，写盘一次、框关、新那台进列表", async () => {
      ipcReplies.set("ssh-config-import", { groups: sshGroups.slice(1), partial: false });
      const p = fakePages();
      const sec = await mount([mkH("gpu", "5.5.5.5")], p.host);
      const dlg = await openAdd(sec);
      expect(okBtn(dlg).getAttribute("aria-disabled"), "撞名还能点").toBe("true");
      expect(dlg.textContent).toContain(copyText("addMachine.err.taken", { name: "gpu" }));
      const name = dlg.querySelector<HTMLInputElement>(".add-machine-row input:not([type=checkbox])")!;
      name.value = "gpu-2";
      name.dispatchEvent(new Event("input"));
      for (let i = 0; i < 5; i++) await tick();
      expect(okBtn(dlg).hasAttribute("aria-disabled")).toBe(false);
      okBtn(dlg).click();
      for (let i = 0; i < 5; i++) await tick();
      expect(document.querySelector('[role="dialog"]'), "加成了框还开着").toBeNull();
      expect(writtenHosts().map((h) => h.label)).toEqual(["gpu", "gpu-2"]);
      expect(p.added.map((a) => a.id)).toContain("machine:gpu-2");
      ipcReplies.clear();
    });

    it("★ 新加一台、存盘、写口读回带这台的指纹 ⇒ 那张卡的「主机指纹」写这一枚（不写「未记录」）", async () => {
      const fp = "SHA256:QHfm7CD7FzWxZSMLUA4iqu2RyGLyQ1F37pvqnJSiVmI";
      machinesReplyEdit.fn = (op, reply) => {
        if (op !== "machines-set") return reply;
        const m = reply.machines as Record<string, unknown>;
        return { ...reply, machines: { ...m, hostKeys: { "gpu-2": [fp] } } };
      };
      try {
        ipcReplies.set("ssh-config-import", { groups: sshGroups.slice(1), partial: false });
        const p = fakePages();
        const sec = await mount([mkH("gpu", "5.5.5.5")], p.host);
        const dlg = await openAdd(sec);
        const name = dlg.querySelector<HTMLInputElement>(".add-machine-row input:not([type=checkbox])")!;
        name.value = "gpu-2";
        name.dispatchEvent(new Event("input"));
        for (let i = 0; i < 5; i++) await tick();
        okBtn(dlg).click();
        for (let i = 0; i < 5; i++) await tick();
        const page = p.added.find((a) => a.id === "machine:gpu-2");
        expect(page, "新那台没开页").toBeDefined();
        const shown = page!.element.querySelector<HTMLElement>(".machine-fp");
        expect(shown?.textContent, "写口读回的指纹没交给卡").toBe(shortFingerprint(fp));
        expect(shown?.title).toBe(fp);
      } finally {
        machinesReplyEdit.fn = undefined;
        ipcReplies.clear();
      }
    });

    it("★ 后端说只读到一部分 ⇒ 多一行说明、读到的照列；一组都没读到也留在这一栏（不说成没有 config）；读全了不说", async () => {
      const partialNote = async (groups: typeof sshGroups, partial: boolean): Promise<HTMLElement> => {
        document.body.replaceChildren();
        ipcReplies.set("ssh-config-import", { groups, partial });
        return openAdd(await mount([], fakePages().host));
      };
      let dlg = await partialNote(sshGroups.slice(1), true);
      expect(dlg.querySelectorAll(".add-machine-row")).toHaveLength(1);
      expect(dlg.querySelector<HTMLElement>('[data-partial="true"]')?.textContent).toBe(copyText("addMachine.ssh.partial"));
      dlg = await partialNote([], true);
      expect(dlg.querySelector<HTMLElement>('[data-partial="true"]')?.textContent).toBe(copyText("addMachine.ssh.partial"));
      expect(dlg.textContent).not.toContain(copyText("addMachine.ssh.none"));
      dlg = await partialNote(sshGroups.slice(1), false);
      expect(dlg.querySelector('[data-partial="true"]'), "读全了还说只读到一部分").toBeNull();
      ipcReplies.clear();
    });

    it("★ 写失败：框不关、填的都在、框顶说没存上；卡收回去（列表里不多一台）", async () => {
      ipcReplies.set("ssh-config-import", { groups: [], partial: false });
      const p = fakePages();
      const sec = await mount([mkH("a", "1.1.1.1")], p.host);
      const dlg = await openAdd(sec);
      // 没有 ssh config ⇒ 自己填那一栏
      const inputs = [...dlg.querySelectorAll<HTMLInputElement>(".add-machine-grid input")];
      const [name, host, user] = inputs;
      name!.value = "box";
      host!.value = "7.7.7.7";
      user!.value = "root";
      for (const i of [name, host, user]) i!.dispatchEvent(new Event("input"));
      for (let i = 0; i < 5; i++) await tick(); // 等机器表那一道答回来
      // 写口没写成（盘满）：这一问照这份拒绝体拒，不查金样。
      fakeMachines.sent.mockImplementation((cmd) => (cmd === "machines-set" ? { code: "io_failed", said: "disk full" } : undefined));
      okBtn(dlg).click();
      for (let i = 0; i < 5; i++) await tick();
      expect(document.querySelector('[role="dialog"]'), "没存上框却关了").not.toBeNull();
      expect(host!.value).toBe("7.7.7.7");
      expect(dlg.textContent, "框顶说的是那一句原因（不一律说「别处改过」）").toContain("disk full");
      expect(sec.element.querySelectorAll(".remote-machine-row:not(.remote-machine-local)")).toHaveLength(1);
      ipcReplies.clear();
    });

    it("★ 自己填、端口框留空 ⇒ 交出去的那一台没有 port 键（缺省只住拨号核心）", async () => {
      ipcReplies.set("ssh-config-import", { groups: [], partial: false });
      const sec = await mount([mkH("a", "1.1.1.1")], fakePages().host);
      const dlg = await openAdd(sec);
      fakeMachines.sent.mockImplementation(() => ({ code: "io_failed", said: "x" }));
      const [name, host, user, port] = [...dlg.querySelectorAll<HTMLInputElement>(".add-machine-grid input")];
      name!.value = "box";
      host!.value = "7.7.7.7";
      user!.value = "root";
      port!.value = "";
      for (const i of [name, host, user, port]) i!.dispatchEvent(new Event("input"));
      for (let i = 0; i < 5; i++) await tick();
      const ins = fakeMachines.sent.mock.calls.at(-1)![1].find((e) => e.op === "insertin") as { value: Record<string, unknown> };
      expect(ins.value.host).toBe("7.7.7.7");
      expect("port" in ins.value, "端口框空着还交了端口").toBe(false);
      ipcReplies.clear();
    });

    it("★ 已在盘上那台把端口框清空 ⇒ 那一格交 null（回拨号核心的缺省），不是 22", async () => {
      const p = fakePages();
      await mount([{ ...mkH("a", "1.1.1.1"), port: 2222 }], p.host);
      fakeMachines.sent.mockImplementation(() => ({ code: "io_failed", said: "x" }));
      const port = pageOf(p, "machine:a").querySelector<HTMLInputElement>(".machine-conn-port input")!;
      expect(port.value).toBe("2222");
      port.value = "";
      port.dispatchEvent(new Event("change"));
      for (let i = 0; i < 6; i++) await tick();
      const set = fakeMachines.sent.mock.calls.filter(([cmd]) => cmd === "machines-set").at(-1)![1];
      expect(set).toContainEqual(expect.objectContaining({ op: "setin", field: "port", value: null }));
    });
  });

  describe("忘掉主机指纹", () => {
    const tick = () => new Promise((r) => setTimeout(r, 0));
    it("★ 点［忘记…］先出醒目的二次确认：取消 ⇒ 一问都不发；确认 ⇒ 只问一次本机后端 `host-keys-forget`，带这一台", async () => {
      const fp = "SHA256:QHfm7CD7FzWxZSMLUA4iqu2RyGLyQ1F37pvqnJSiVmI";
      machinesReplyEdit.fn = (op, reply) => (op === "machines-read" ? { ...reply, hostKeys: { a: [fp] } } : reply);
      try {
        const p = fakePages();
        await mount([mkH("a", "1.1.1.1")], p.host);
        const page = p.added.find((x) => x.id === "machine:a")!.element;
        const link = [...page.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("machineCard.field.resetFingerprint"));
        expect(link, "库里记着这台的指纹却没有［忘记…］").toBeDefined();
        expect(link!.hidden).toBe(false);
        const forgets = (): typeof chanSent => chanSent.filter((c) => c.op === "host-keys-forget");
        const before = forgets().length;
        link!.click();
        for (let i = 0; i < 4; i++) await tick();
        let dlg = document.querySelector<HTMLElement>('[role="alertdialog"]');
        expect(dlg, "没有二次确认就动手了").not.toBeNull();
        [...dlg!.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("kit.dialog.cancel"))!.click();
        for (let i = 0; i < 4; i++) await tick();
        expect(forgets().length, "取消了还去忘").toBe(before);
        link!.click();
        for (let i = 0; i < 4; i++) await tick();
        dlg = document.querySelector<HTMLElement>('[role="alertdialog"]');
        [...dlg!.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("mobSsh.forgetAll.ok"))!.click();
        for (let i = 0; i < 4; i++) await tick();
        expect(forgets().slice(before)).toEqual([{ origin: LOCAL, op: "host-keys-forget", req: { machine: "a" } }]);
      } finally {
        machinesReplyEdit.fn = undefined;
      }
    });
  });

  describe("连接这台（每台一个开关，当场生效）", () => {
    const tick = () => new Promise((r) => setTimeout(r, 0));
    it("★ 关掉 ⇒ 本机后端那张表那台记 connect:false（对齐那几条流是壳照 `changed {machines}` 做的，界面不另叫）；「已停用」只照那台状态画（空心点 ＋ 词 ＋［连接］）；点［连接］⇒ 记回 true", async () => {
      ipcCalls.length = 0;
      chanOps.length = 0;
      const p = fakePages();
      const sec = await mount([mkH("a", "1.1.1.1"), mkH("b", "2.2.2.2")], p.host);
      const page = pageOf(p, "machine:a");
      const sw = page.querySelector<HTMLButtonElement>('[role="switch"]')!;
      expect(sw.getAttribute("aria-checked")).toBe("true");
      sw.click();
      for (let i = 0; i < 6; i++) await tick();
      expect(writtenHosts().map((h) => [h.label, h.connect])).toEqual([["a", false], ["b", true]]);
      expect(chanOps.filter((o) => o === "machines-set"), "改了没交给本机后端").toHaveLength(1);
      const row = sec.element.querySelector<HTMLElement>('.remote-machine-row[data-page-id="machine:a"]')!;
      expect(row.querySelector(".remote-machine-word")!.textContent, "那台状态还没说停用，界面先照开关写了").toBe("");
      // 那台状态到了：词 · 那一句 · 修法都是那一份写好的。
      sec.setMachine("machine:a", {
        name: "a",
        state: "disabled",
        dot: "off",
        linked: false,
        offline: false,
        askSummary: false,
        reason: null,
        stage: null,
        version: null,
        os: null,
        word: "核心·已停用",
        said: "核心·连接停用了",
        offlineSaid: "核心·a 离线",
        heldSaid: "核心·a 离线 · 连上后补交",
        withdrawHeld: "夹具·撤着",
        rewindHeld: "夹具·上一版撤着",
        fixes: [{ fix: "connect", label: "核心·连接" }],
        seenHostKey: null,
        expectedHostKey: null,
        detail: null,
      });
      expect(row.querySelector(".remote-machine-word")!.textContent).toBe("核心·已停用");
      expect(row.querySelector<HTMLElement>("[data-state]")!.dataset.state).toBe("exited");
      [...row.querySelectorAll<HTMLButtonElement>(".machine-problem button")].find((b) => b.textContent === "核心·连接")!.click();
      for (let i = 0; i < 6; i++) await tick();
      expect(writtenHosts().map((h) => [h.label, h.connect])).toEqual([["a", true], ["b", true]]);
      expect(chanOps.filter((o) => o === "machines-set")).toHaveLength(2);
    });

    it("★ 那台连着 ⇒ 测试结果区不自己打四个 ✓（只有测试连接 · 推公钥 · 忘指纹那几样写它）", async () => {
      const p = fakePages();
      const sec = await mount([mkH("a", "1.1.1.1")], p.host);
      sec.setMachine("machine:a", {
        name: "a",
        state: "up",
        dot: "up",
        linked: true,
        offline: false,
        askSummary: true,
        reason: null,
        stage: null,
        version: null,
        os: null,
        word: "",
        said: "",
        offlineSaid: "核心·a 离线",
        heldSaid: "核心·a 离线 · 连上后补交",
        withdrawHeld: "夹具·撤着",
        rewindHeld: "夹具·上一版撤着",
        fixes: [],
        seenHostKey: null,
        expectedHostKey: null,
        detail: null,
      });
      const out = pageOf(p, "machine:a").querySelector<HTMLElement>(".remote-test-result")!;
      expect(out.querySelector(".machine-conn-segs"), "连着就自己画了一行 ✓").toBeNull();
    });
  });

  // Esc 一次只关最上面一层：机器页上的三个小框（批量导入预览 · 新建会话 · 端口转发）关掉自己，设置窗不跟着关。
  describe("Esc 只关最上面那个小框", () => {
    const esc = (): void => {
      (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true }));
    };
    let panelEsc = vi.fn<() => void>();
    const panel = { handleEsc: () => void panelEsc() };
    beforeEach(() => {
      dispatcher.applyOverrides({});
      dispatcher.start();
      panelEsc = vi.fn<() => void>();
      dispatcher.pushOverlay(panel); // 设置窗自己是栈底那一层
    });
    afterEach(() => dispatcher.popOverlay(panel));

    it("添加机器", async () => {
      ipcReplies.set("ssh-config-import", {
        groups: [{ label: "x", host: "h", port: 22, user: "u", keyPath: null, addresses: [], jump: null, members: [{ alias: "x", host: "h", port: 22, proxyJump: null }] }],
        partial: false,
      });
      const sec = await mount([], fakePages().host);
      document.body.appendChild(sec.element);
      sec.headActions()[0]!.click();
      await tick();
      await tick();
      expect(document.querySelector('[role="dialog"]'), "前提：添加机器框开着").toBeTruthy();
      esc();
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      expect(panelEsc).not.toHaveBeenCalled();
      esc(); // 再按一次才轮到设置窗
      expect(panelEsc).toHaveBeenCalledTimes(1);
      ipcReplies.clear();
      sec.element.remove();
    });

    it("新建会话", async () => {
      const p = fakePages();
      const sec = await mount([mkH("a", "1.1.1.1")], p.host);
      sec.menuFor("machine:a").find((m) => m.label === copyText("main.cmd.newSession"))!.onClick!();
      await tick();
      expect(document.querySelector('[role="dialog"]'), "前提：起新会话框开着").toBeTruthy();
      esc();
      expect(document.querySelector('[role="dialog"]')).toBeNull();
      expect(panelEsc).not.toHaveBeenCalled();
    });

    it("端口转发", async () => {
      const sec = await mount([], fakePages().host);
      sec.headActions()[1]!.click();
      menuItem(copyText("machineList.menu.portForward")).click();
      await tick();
      const pf = document.querySelector<HTMLElement>(".pf-overlay")!;
      expect(pf.style.display, "前提：面板开着").not.toBe("none");
      esc();
      expect(pf.style.display).toBe("none");
      expect(panelEsc).not.toHaveBeenCalled();
    });
  });

  // 结果区的成败由样式类表达（图标由代码画），字只是那句原话 —— 不在字前面拼写死的 ✓ / ✗。
  it("组件动作的结果区：成败落在样式类上，字里不拼 ✓ / ✗", async () => {
    for (const [reply, cls, text] of [
      [new Error("ssh: connect refused"), "remote-test-err", "ssh: connect refused"], // 那一句本身，不带错误类名
      ["done-ok", "remote-test-ok", "done-ok"],
    ] as const) {
      localStorage.clear();
      ipcReplies.set("deploy-uninstall", reply);
      const p = fakePages();
      await mount([mkH("a", "1.1.1.1")], p.host);
      (p.addedParts[1]!.uninstall as HTMLButtonElement).click();
      await tick();
      [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("extPage.button.uninstall"))!.click();
      for (let i = 0; i < 4; i++) await tick();
      const roots = [...p.added.map((x) => x.element), ...Object.values(p.addedParts[1] ?? {})];
      const lines = roots.flatMap((r) => [...r.querySelectorAll<HTMLElement>(`.remote-test-result .${cls}`)]);
      expect(lines.map((l) => l.textContent)).toContain(text);
      for (const r of roots) expect(r.textContent ?? "").not.toMatch(/[✓✗] /);
      ipcReplies.clear();
      document.body.replaceChildren();
    }
  });
});


// 要求：「不为旧配置留兼容」
// 「认不出就不显示那台、在机器页顶上一句『远端配置认不出：…』」。
describe("remote 段认不出 ⇒ 机器列表顶上说一句、一台都不显示", () => {
  beforeEach(() => vi.resetAllMocks());

  it("★ 旧的单台写法：那一句常驻显示，机器卡片零张；认得出的那份不显示它", async () => {
    const old: MachinesDisk = { text: JSON.stringify({ enabled: true, host: "pi.local", user: "pi", backendPath: "/x" }) };
    fakeMachines.disk.mockReturnValue(old);
    let sec = new RemoteSection({ headless: true });
    await new Promise((r) => setTimeout(r, 0));
    let note = sec.element.querySelector<HTMLElement>(".remote-config-unrecognized");
    expect(note, "找不到那一句的元素 —— 下面全是空真").toBeTruthy();
    // 本机后端写好的那一句（金样里录的读口那一答）。
    const said = (recordedMachines("machines-read", old) as { reply: { state: string; reason: string } }).reply;
    expect(said.state).toBe("unreadable");
    expect(note!.textContent).toBe(said.reason);
    expect(note!.classList.contains("settings-banner-show"), "那一句没显示出来").toBe(true);
    expect(
      sec.element.querySelectorAll(".remote-machine:not(.remote-machine-local)").length,
      "认不出还显示了机器 —— 那是在猜",
    ).toBe(0);

    fakeMachines.disk.mockReturnValue([]);
    sec = new RemoteSection({ headless: true });
    await new Promise((r) => setTimeout(r, 0));
    note = sec.element.querySelector<HTMLElement>(".remote-config-unrecognized");
    expect(note!.classList.contains("settings-banner-show")).toBe(false);
    expect(note!.textContent).toBe("");
  });
});


describe("列表那一行右侧那一句照那台写好的 meta.summary", () => {
  it("★ 问到 ⇒ 恰是那一句（界面不数号、不按没启用 · 做不了挑字）；没问到 ⇒ 上次那一份的；都没有 ⇒ 空", () => {
    // 那一句是后端写好的：故意写成跟号数 · 默认号都对不上的字，界面一自己拼就红。
    const meta = { enabled: false, unsupported: null, effectiveDefault: "work", summary: "夹具·那台写好的那一句" } as never;
    const acct = (name: string) => ({ name, isDefault: false }) as never;
    const up = { origin: "gpu-01", available: true, error: null, oldBackend: false, meta, accounts: [acct("a"), acct("b")], notice: null };
    expect(accountsSummary(up)).toBe("夹具·那台写好的那一句");
    const down = { ...up, available: false, meta: null, accounts: [] };
    const last = { enabled: true, unsupported: "做不了", effectiveDefault: null, summary: "夹具·上次那一句" } as never;
    expect(accountsSummary({ ...down, last: { meta: last, accounts: [], seen: { atMs: 1, said: "s" } } })).toBe("夹具·上次那一句");
    expect(accountsSummary({ ...down, last: null })).toBe("");
  });
});
