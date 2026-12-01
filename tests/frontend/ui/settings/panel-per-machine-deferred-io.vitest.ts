/**
 * ST1「延后加载」（**子页内容只在该子页可见时才发 I/O**）。
 *
 * `panel-deferred-io.vitest.ts` 头注〔射程〕② 登记过一笔债：per-machine 那几块
 * （账号 / 终端集成（已并进「别名」）/ 当时的 cc-bus 钩子）在那边被 stub 掉了，而它们**构造期也发 I/O**
 * —— 落地页是「机器」列表，这几块住在机器子页上，打开设置时那几发是白发的。
 * 本文件**不 stub 它们**，用真分节 ＋ 两层录音机（`commands` 包装层 ＋ 直呼的 `invoke`）量：
 *
 * ① 构造面板 ⇒ 录到的命令集合 == 落地页登记表（per-machine 那几块一条都不许有）；
 * ② 点进本机子页 ⇒ **新增**的集合 == 登记的 per-machine 那一批 ∪ 足迹那一发（两向相等）；
 * ③ 回列表页再点回来 ⇒ 一发都不许多（切页不是轮询）。
 *
 * 〔射程〕盖不到：真实排版；远端机器页（本文件的 RemoteSection 只注册本机页）。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

const { ipc } = vi.hoisted(() => ({ ipc: { calls: [] as string[] } }));

vi.mock("../../../../src/frontend/ui/ipc/commands", () => ({
  commands: new Proxy(
    {},
    {
      get: (_t, name: string) => () => {
        ipc.calls.push(name);
        return Promise.reject(new Error(`[录音机] ${name} 没有真后端`));
      },
    },
  ),
}));
// 绕过包装层直呼 `invoke` 的那几处（`accounts.ts` 的本机读口等）也要录上。
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (name: string) => {
    ipc.calls.push(name);
    return Promise.reject(new Error(`[录音机] ${name} 没有真后端`));
  },
}));
vi.mock("../../../../src/frontend/ui/features/machines/settings/remote-section", () => ({
  MACHINE_PAGE_PREFIX: "machine:",
  LOCAL_MACHINE_PAGE_ID: "machine:<local>",
  RemoteSection: class {
    headActions = (): HTMLElement[] => [];
    pageIdOfMachine = (): string | null => null;
    menuFor = (): unknown[] => [];
    metaOfPage = (): string | null => null;
    setMachine = (): void => {};
    originOfPage = (): string | null => null;
    isUnconfiguredPage = (): boolean => false;
    element = document.createElement("div");
    refresh = vi.fn().mockResolvedValue(undefined);
    constructor(opts?: {
      pages?: { addMachinePage: (id: string, t: string, el: HTMLElement) => void };
    }) {
      setTimeout(() => {
        opts?.pages?.addMachinePage("machine:<local>", "本机", document.createElement("div"));
        // 第二台（远端）：量「一次打开里 per-machine 那几块只放一次」要有两个机器页。
        opts?.pages?.addMachinePage("machine:devbox", "devbox", document.createElement("div"));
      }, 0);
    }
  },
}));
vi.mock("../../../../src/frontend/ui/keybindings/editor", () => ({
  KeybindingsEditor: class { element = document.createElement("div"); },
}));
vi.mock("../../../../src/frontend/ui/keybindings/registry", () => ({
  dispatcher: {
    pushOverlay: vi.fn(),
    popOverlay: vi.fn(),
    startRecording: vi.fn(),
    cancelRecording: vi.fn(),
    exportOverrides: vi.fn().mockReturnValue({}),
    applyOverrides: vi.fn(),
  },
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(), listen: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close: vi.fn() }) }));

import { SettingsPanel } from "../../../../src/frontend/ui/settings/panel";
import { __setHostFactsForTests } from "../../../../src/frontend/ui/features/machines/settings/host-os";
import { __resetMachineContextForTests } from "../../../../src/frontend/ui/machine-context";
import { factsOn } from "../../../test-support/host-facts";
import { nonEmpty } from "../../../test-support/non-empty";

/** 落地页（机器列表）这一趟该打的命令 —— 与 `panel-deferred-io.vitest.ts` 的 LANDING_IPC 同一件事。 */
const LANDING_IPC = ["load_config", "chan_call", "backend_status", "diagnostics_report"] as const; // `chan_call` ＝ 机器清单问本机后端 `machine-read`；`diagnostics_report` ＝ 顶上那条「认不出的键」照本机后端那一格摆

/**
 * 本机子页**第一次可见**时新增的那一批：足迹 1 发 ＋ per-machine 那几块各自的第一发。
 * 逐块登记（改哪一块的读口，这张表跟着改一行，而不是整体换个数）：
 */
const LOCAL_PAGE_IPC = [
  // 足迹 · 未识别的数据去了「文件与数据」页（那一页可见时才问），不在这一批里。
  "load_config", // 账号：先读远端清单（落地页也读它 —— 这里量的是「新增」那一段）
  // 账号（本机那一支）改走通道：`chan_call`（`accounts-list` 发给 `<local>`）—— 本表按集合比，
  //   与下面插件那一条同名，不另起一行。
  // 这里原来还有终端集成那两发（终端集成的状态那一发〔今天并进 `aliases_read`〕/ `cc_get_auto_launch`）：那块并进了「别名」
  // （一个 `<details>`，**第一次展开**才建它、才发那两发）⇒ 子页可见时不再发，往后又延了一层。
  // MCP · 资产目录 · 插件三块搬去了顶层「扩展」页（它自己那一页可见时才问），不在这一批里。
  "chan_call", // 账号本机那一支（`accounts-list` 发给 `<local>`）；轮换那一栏（`rotation-strategies` 发给 `<local>`）同名
  // cc-bus 钩子那一块拿掉了（钩子状态在扩展页 cc-bus 那一行，抽屉打开才问），它那两发随之没了。
] as const;

/**
 * 已经放过一次之后切到 devbox：只有**跟着机器走、切换即重读**的那几块（足迹 · 未识别的数据 · 账号）重读。
 * 账号那块读不到机器表（录音机下 `machines-read` 失败）就不核「认不认得这台」，跟着去问 devbox；
 * 足迹在远端页上**也去问**（按 devbox 那台，回声不对就说答不了）——
 *   它并进了 per-machine 那一批单例，切机器由它自己的订阅重读，恰好一发。
 */
const SWITCH_TO_AYA_IPC: readonly string[] = [
  "chan_call", // 账号：读机器表（本机后端 `machines-read`；每一趟都问，界面不存一份）
  "chan_call", // 账号：devbox 那一台（经通道说 `accounts-list`）
  "chan_call", // 那台这里问不到 ⇒ 问本机后端它记着的上次那一份（`last-seen-read`，跨重启的离线值）
  "chan_call", // 轮换：devbox 那一台的策略目录（`rotation-strategies`；问不到 ⇒ 不再问看哪份那一形）
  "chan_call", // 轮换：devbox 那一台的池子卡（`rotation-view {pool}`，与目录同时发）
];
/**
 * 第一次可见就是 devbox：per-machine 那一批放一次，**每一发恰好一次**。
 * 「终端集成」在「别名」里、要展开才读 ⇒ 远端页上这一批不读它。
 * 「插件」那块不再是本机专属：它问的是**当前那台**（这里就是 devbox），同样恰好一次。
 */
const FIRST_VISIT_AYA_IPC: readonly string[] = [
  "chan_call", // 账号：读机器表（本机后端 `machines-read`，订那几台的账号 / 额度推送）
  "chan_call", // 账号：读机器表（本机后端 `machines-read`，核这台在不在表里；每一趟都问，界面不存一份）
  "chan_call", // 账号：devbox 那一台（经通道说 `accounts-list`）
  "chan_call", // 那台这里问不到 ⇒ 问本机后端它记着的上次那一份（`last-seen-read`）
  "chan_call", // 轮换：devbox 那一台的策略目录（`rotation-strategies`；问不到 ⇒ 不再问看哪份那一形）
  "chan_call", // 轮换：devbox 那一台的池子卡（`rotation-view {pool}`，与目录同时发）
  "chan_call", // 轮换：读机器表（本机后端 `machines-read`，订那几台的策略目录推送）
];

const tick = () => new Promise((r) => setTimeout(r, 0));
const uniq = (xs: readonly string[]) => [...new Set(xs)].sort();

describe("ST1 延后加载：per-machine 那几块只在机器子页可见时才发 I/O", () => {
  beforeEach(() => {
    ipc.calls = [];
    document.body.replaceChildren();
    __resetMachineContextForTests();
    __setHostFactsForTests(factsOn("windows"));
  });

  it("① 构造面板：录到的 == 落地页那几条（per-machine 那几块一条都不许有）", async () => {
    new SettingsPanel({ windowMode: true });
    await tick();
    await tick();
    nonEmpty(ipc.calls);
    expect(uniq(ipc.calls)).toEqual(uniq(LANDING_IPC));
  });

  it("② 点进本机子页：新增的 == 足迹 ∪ per-machine 那一批（两向相等）", async () => {
    new SettingsPanel({ windowMode: true });
    await tick();
    await tick();
    const mark = ipc.calls.length;
    document.querySelector<HTMLButtonElement>('[id="settings-tab-machine:<local>"]')!.click();
    for (let i = 0; i < 4; i++) await tick();
    expect(uniq(ipc.calls.slice(mark))).toEqual(uniq(LOCAL_PAGE_IPC));
  });

  it("③ 回列表页再点回来：一发都不许多（切页不是轮询）", async () => {
    new SettingsPanel({ windowMode: true });
    await tick();
    await tick();
    const local = () =>
      document.querySelector<HTMLButtonElement>('[id="settings-tab-machine:<local>"]')!;
    local().click();
    for (let i = 0; i < 4; i++) await tick();
    const mark = ipc.calls.length;
    document.querySelector<HTMLButtonElement>("#settings-tab-machines")!.click();
    local().click();
    for (let i = 0; i < 4; i++) await tick();
    expect(ipc.calls.slice(mark)).toEqual([]);
  });

  it("④ 先进本机、再进 devbox：per-machine 那一批**不再放第二遍**（它们是单例，切机器由各块自己的订阅重读）", async () => {
    new SettingsPanel({ windowMode: true });
    await tick();
    await tick();
    document.querySelector<HTMLButtonElement>('[id="settings-tab-machine:<local>"]')!.click();
    for (let i = 0; i < 4; i++) await tick();
    const mark = ipc.calls.length;
    document.querySelector<HTMLButtonElement>("#settings-tab-machine\\:devbox")!.click();
    for (let i = 0; i < 4; i++) await tick();
    // 逐条（带重数）相等：多放一遍的那几发会以「同名第二次」的形状出现，去重就看不见了。
    expect([...ipc.calls.slice(mark)].sort()).toEqual([...SWITCH_TO_AYA_IPC].sort());
  });

  it("⑤ 直接进 devbox（第一次可见就是远端页）：每一发**恰好一次**（订阅那一路与首次加载那一路不许叠）", async () => {
    new SettingsPanel({ windowMode: true });
    await tick();
    await tick();
    const mark = ipc.calls.length;
    document.querySelector<HTMLButtonElement>("#settings-tab-machine\\:devbox")!.click();
    for (let i = 0; i < 4; i++) await tick();
    expect([...ipc.calls.slice(mark)].sort()).toEqual([...FIRST_VISIT_AYA_IPC].sort());
  });
});
