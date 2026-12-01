// 标签页的判据（vitest + jsdom，真 TabManager）：恢复交那台（`session-open`）· 右键 attach 反查 · 已结束的 tab 右键「恢复 ▸」。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { describe, it, expect, vi, beforeEach } from "vitest";

// 把重 / IPC 协作者换成空壳（替身住 `tabs-rig-mocks.ts`，几份标签页判据共用同一份）。
vi.mock("@tauri-apps/api/core", async () => (await import("./tabs-rig-mocks")).tauriCore());
vi.mock("@tauri-apps/plugin-opener", async () => (await import("./tabs-rig-mocks")).opener());
vi.mock("../../../src/frontend/ui/features/sessions/record/stream", async () => (await import("./tabs-rig-mocks")).stream());
vi.mock("../../../src/frontend/ui/features/sessions/record/record-timeline", async () => (await import("./tabs-rig-mocks")).recordTimeline());
vi.mock("../../../src/frontend/ui/features/sessions/record/branch-fold", async () => (await import("./tabs-rig-mocks")).branchFold());
vi.mock("../../../src/frontend/ui/features/sessions/record/render-stream-record", async () => (await import("./tabs-rig-mocks")).renderStreamRecord());
vi.mock("../../../src/frontend/ui/features/sessions/startup-perf", async () => (await import("./tabs-rig-mocks")).startupPerf());
vi.mock("../../../src/frontend/ui/features/sessions/record/cards", async () => (await import("./tabs-rig-mocks")).cards());
vi.mock("../../../src/frontend/ui/features/sessions/record/cards/subagent", async () => (await import("./tabs-rig-mocks")).subagent());
vi.mock("../../../src/frontend/ui/features/sessions/record/tasks-panel", async () => (await import("./tabs-rig-mocks")).tasksPanel());
vi.mock("../../../src/frontend/ui/kit/toast", async () => (await import("./tabs-rig-mocks")).toast());
vi.mock("../../../src/frontend/ui/features/sessions/launch/session-open", async (orig) => (await import("./tabs-rig-mocks")).sessionOpen(await orig<object>()));
vi.mock("../../../src/frontend/ui/features/sessions/launch/tab-batch-run", async (orig) => (await import("./tabs-rig-mocks")).tabBatchRun(await orig<object>()));
vi.mock("../../../src/frontend/ui/features/machines/backend-deploy", async () => (await import("./tabs-rig-mocks")).backendDeploy());
vi.mock("../../../src/frontend/ui/behavior", async () => (await import("./tabs-rig-mocks")).behavior());

import { invoke } from "@tauri-apps/api/core";
import { historyCalls, sessionReadCalls, withAccountReads, withHistoryReads } from "../../test-support/chan-fake";
import { toast as showActionFailureToast } from "../../../src/frontend/ui/kit/toast";
import { openSession } from "../../../src/frontend/ui/features/sessions/launch/session-open";
import { pickAsk } from "../../../src/frontend/ui/features/sessions/launch/resume-menu";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { noteMachine } from "../../../src/frontend/ui/ipc/chan-caller";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { copyPattern } from "../../test-support/copy-pattern";
import { home, opens, makeTM, flushMicro } from "./tabs-rig";


describe("恢复交那台：恰好一问 session-open（本机 / 远端 × 不用 tmux / tmux 里 / 照这台）", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
  });

  it("★ 六格各恢复一次 ⇒ 每格恰好一问、恢复那一形；放在哪没动过 ⇒ 不带 run；界面不问记录、不铸名、不记 pin", async () => {
    for (const origin of [LOCAL, "devbox"]) {
      for (const run of ["direct", "tmux", null] as const) {
        vi.mocked(openSession).mockClear();
        const sid = `${origin === LOCAL ? "l" : "r"}-${run ?? "m"}`;
        tm.ensureTab(sid, "/home/pi/proj", `/p/${sid}.jsonl`, origin);
        tm.onFace(sid, goldenFace("ended"));
        await home(tm).actions.resume(sid, pickAsk({ run, account: undefined, useBase: false }));
        expect(opens(), `${origin} · ${run}`).toEqual([[origin, { what: { kind: "resume", sid }, ...(run ? { run } : {}), local: origin === LOCAL }]]);
      }
    }
    expect(sessionReadCalls(vi.mocked(invoke).mock.calls, "probe_session_record")).toEqual([]);
    expect(historyCalls(vi.mocked(invoke).mock.calls, "update_history_metadata")).toHaveLength(0);
  });

  it("还不知道是哪一家也照交（哪一家那台从记录里读）；说不清那台在不在跑 ⇒ 不交", async () => {
    (globalThis as { __keepAgentUnknown?: boolean }).__keepAgentUnknown = true;
    try {
      tm.ensureTab("u1", "/home/pi/proj", "/p/u1.jsonl", "devbox");
    } finally {
      (globalThis as { __keepAgentUnknown?: boolean }).__keepAgentUnknown = false;
    }
    tm.onFace("u1", goldenFace("ended"));
    await home(tm).actions.resume("u1");
    expect(opens()).toEqual([["devbox", { what: { kind: "resume", sid: "u1" }, local: false }]]);
  });
});



describe("F51 tab 右键 attach 反查（异步就绪 + 跨 tab 竞态守卫 R-1）", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    tm = makeTM();
  });

  const btnOf = (sid: string): HTMLElement =>
    home(tm).bar.tabButtons.get(sid)!.root;
  const rightClick = (sid: string): void => {
    btnOf(sid).dispatchEvent(
      new MouseEvent("contextmenu", { bubbles: true, clientX: 5, clientY: 5 }),
    );
  };
  /** 菜单里字是 `label` 的那一项（只认字那一格，不连右侧键位 / 第二行）。 */
  const itemLabeled = (label: string): HTMLButtonElement | null => {
    const menu = document.body.querySelector("[role=menu]");
    const items = [...(menu?.querySelectorAll<HTMLButtonElement>("[role^=menuitem]") ?? [])];
    return items.find((b) => b.querySelector("[data-part=label]")?.textContent === label) ?? null;
  };
  const whyOf = (b: HTMLElement | null): string | undefined => b?.querySelector("[data-part=why]")?.textContent ?? undefined;
  const killBtn = (): HTMLButtonElement | null => itemLabeled(copyText("tabMenu.kill.label"));
  /** 点「结束会话…」⇒ 确认框里写的字（读完按取消关掉）。 */
  const killConfirmText = async (): Promise<string> => {
    killBtn()?.click();
    await flush();
    const dlg = document.body.querySelector<HTMLElement>("[role=alertdialog]");
    const text = dlg?.textContent ?? "";
    [...(dlg?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent === copyText("kit.dialog.cancel"))?.click();
    return text;
  };
  const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

  // ★★ P3 刀 2 的 UI 半：**本机 tab 也有「杀死会话」**。
  //
  // 三格各钉一条，因为它们**失败方式完全不同**：
  // ① 通道不在（`null`）⇒ 不许留一个能点的破坏性菜单项 —— `null` 是「不知道」，
  //    留着它等于让用户点一个必失败的 kill。
  // ② 命中恰好一个 ⇒ 按 `@ccm_sid` 认，**不按名字前缀猜**（下面那条埋了名字诱饵）。
  // ③ 命中 ≥2 个 ⇒ 拒绝，不折叠成第一个（`INVARIANTS §30` 同款分级：破坏性动作代价不可逆）。
  // 〔「改. 重新读取对所有tab生效」·「右键菜单那一项删（一个入口）」〕右键菜单里零处「重新读取」；
  // 正控：同一张菜单开出来了（有「在新窗口打开」）。栏顶也不再有那颗（推送断了由栏底机器条说），只在命令面板里。
  it("〔REREAD〕tab 右键菜单里没有「重新读取」，栏顶也没有", () => {
    tm.ensureTab("k1abcdef", "/home/u/p", "/p/k1.jsonl", LOCAL);
    rightClick("k1abcdef");
    const labels = [...(document.body.querySelector("[role=menu]")?.querySelectorAll("[role^=menuitem]") ?? [])].map((b) => b.querySelector("[data-part=label]")?.textContent);
    expect(labels).toContain(copyText("history.menu.openWindow"));
    expect(labels.filter((l) => l?.includes(copyText("accountChip.menu.refresh")) || l === copyText("accountChip.menu.refresh"))).toEqual([]);
    expect(document.body.querySelector(".tab-bar-reread"), "栏顶不再有刷新").toBeNull();
  });

  // 栏顶一按 ⇒ 有打开 tab 的每台**恰好一次**整机 `resync`（不带 sid），台数 == 机器数（两向：多一台少一台都红）；
  // 各台并行（全部发出去之后才有一台回来）；在飞时再按不重入；做完按台说一句，没问到的说原因。
  it("〔REREAD〕命令面板「刷新各台机器上的会话」⇒ 每台恰好一次整机 resync，并行、按台汇总", async () => {
    // 按台那一句称呼那台照它成品的名字（本机后端写的就是本机那一词）。
    noteMachine(LOCAL, { name: copyText("detail.label.local"), offlineSaid: "" });
    const asked: [string, unknown][] = [];
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    vi.mocked(invoke).mockImplementation(withHistoryReads(async (cmd: string, args?: unknown) => {
      const a = args as { origin?: string; op?: string; payload?: number[] } | undefined;
      if (cmd === "chan_call" && a?.op === "resync") {
        asked.push([a.origin ?? "", JSON.parse(new TextDecoder().decode(Uint8Array.from(a.payload ?? [])))]);
        await gate;
        if (a.origin === "box") throw new Error(copyText("beServer.words.cantConnect"));
        const u = new TextEncoder().encode(
          JSON.stringify({ added: 0, removed: 0, said: `对齐那一句（夹具 ${a.origin}）`, unavailable: [] }),
        );
        return u.buffer.slice(u.byteOffset, u.byteOffset + u.byteLength);
      }
      return undefined;
    }));
    tm.ensureTab("k1abcdef", "/home/u/p", "/p/k1.jsonl", LOCAL);
    tm.ensureTab("k2abcdef", "/home/u/q", "/p/k2.jsonl", LOCAL);
    tm.ensureTab("g1abcdef", "/home/g", "/p/g1.jsonl", "laptop");
    tm.ensureTab("b1abcdef", "/home/b", "/p/b1.jsonl", "box");
    tm.onFace("b1abcdef", goldenFace("ended")); // 已结束的也在栏上 ⇒ 那台也算
    tm.refreshAll();
    await flush();
    expect(asked.map(([o]) => o).sort()).toEqual([LOCAL, "box", "laptop"].sort());
    expect(asked.every(([, p]) => JSON.stringify(p) === "{}")).toBe(true);
    release();
    for (let i = 0; i < 5; i++) await flush();
    const last = vi.mocked(showActionFailureToast).mock.calls.at(-1)!;
    expect(last[0]).toBe(copyText("resync.machines.titlePartial"));
    const lines = last[1].split("\n");
    expect(lines).toHaveLength(3);
    expect(lines).toEqual(
      expect.arrayContaining([
        copyText("kit.text.machineSaid", { machine: copyText("detail.label.local"), said: "对齐那一句（夹具 <local>）" }),
        copyText("kit.text.machineSaid", { machine: "laptop", said: "对齐那一句（夹具 laptop）" }),
        expect.stringMatching(copyPattern("resync.machines.failed", { machine: "box" }, { whole: true })),
      ]),
    );
  });

  // 「结束会话…」能不能只照脸上的 `can.end`：不等问那台在哪个终端里（命中几个 · 不在终端里交了由那台判、那台说）。
  it("★ 结束项照 can.end：能 ⇒ 菜单一开就可点（问那台还没回）；不能 ⇒ 灰着、第二行是那一格的 why", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(() => new Promise(() => {})));
    tm.ensureTab("k1abcdef", "/home/u/p", "/p/k1.jsonl", LOCAL);
    tm.onFace("k1abcdef", goldenFace("live-needs-you-tmux"));
    rightClick("k1abcdef");
    expect(killBtn()?.disabled).toBe(false);
    expect(await killConfirmText()).toContain(copyText("tabBatch.menu.stop", { n: 1 }));
    tm.ensureTab("k2abcdef", "/home/u/p", "/p/k2.jsonl", "hostA");
    tm.onFace("k2abcdef", goldenFace("live-working-plain"));
    rightClick("k2abcdef");
    expect(killBtn()?.disabled).toBe(true);
    expect(whyOf(killBtn())).toBe(copyText("terminal.empty.notOurs"));
  });

  // 本机**空 tmux**（claude 已退、只剩交互 shell）：恢复只在「恢复 ▸」里（运行于 tmux 那一项），
  // 菜单顶层不另出一项「在 tmux 会话里恢复」—— 那是同一个动作的重复（本机远端同一份菜单）。
  const menuLabels = (): string[] =>
    [...(document.body.querySelector("[role=menu]")?.querySelectorAll("[role^=menuitem] [data-part=label]") ?? [])].map((n) => n.textContent ?? "");

  it("本机空 tmux（Claude 已退出）→ 菜单顶层没有「在 tmux 会话里恢复」", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads((cmd: string) =>
      cmd === "list_local_tmux"
        ? Promise.resolve([
            // command 不是 claude ⇒ 空壳（claude 已退、只剩交互 shell）。
            { name: "i1-cc", path: "/p", command: "bash", attached: false, windows: 1, sid: "k1abcdef", agent: false },
          ])
        : Promise.resolve(undefined),
    ));
    tm.ensureTab("k1abcdef", "/home/u/p", "/p/k1.jsonl", LOCAL);
    rightClick("k1abcdef");
    await flush();
    expect(menuLabels()).not.toContain("在 tmux 会话里恢复");
  });

  // 右键 /「⋯」里终端那三样各自一项（拉前 · 在终端里打开 · 看它的终端），各照脸上各自那一格；本机远端同一道。
  const frontItem = (): HTMLButtonElement | null => itemLabeled(copyText("terminal.head.front"));
  const attachItem = (): HTMLButtonElement | null => itemLabeled(copyText("sessionHead.act.openTerm"));
  const viewItem = (): HTMLButtonElement | null => itemLabeled(copyText("sessionHead.act.terminal"));

  it("★ 右键菜单里终端三样各一项：拉前 · 在终端里打开 · 看它的终端，不再并成一颗「终端」", async () => {
    tm.ensureTab("A", "/a", "p", "hostA");
    tm.onFace("A", goldenFace("reconnectable"));
    rightClick("A");
    await flush();
    const labels = menuLabels();
    for (const k of ["terminal.head.front", "sessionHead.act.openTerm", "sessionHead.act.terminal"] as const) expect(labels.filter((l) => l === copyText(k)), k).toHaveLength(1);
    expect(labels).not.toContain(copyText("mobDrawer.item.terminal"));
  });

  it("★ 远端在 tmux 里 ⇒「在终端里打开」交那台另开外部终端窗口接进去；「看它的终端」开底部抽屉的终端页", async () => {
    const opened: string[] = [];
    tm.onOpenHere = (sid) => opened.push(sid);
    tm.ensureTab("A", "/a", "p", "hostA");
    tm.onFace("A", liveFace("working", true));
    rightClick("A");
    await flush();
    vi.mocked(openSession).mockClear();
    expect(attachItem()?.disabled).toBe(false);
    attachItem()!.click();
    await flush();
    expect(opens(), "交那台接回、这边开终端窗口").toEqual([["hostA", { what: { kind: "look", sid: "A" }, local: false }]]);
    expect(opened).toEqual([]);
    rightClick("A");
    await flush();
    viewItem()!.click();
    await flush();
    expect(opened).toEqual(["A"]);
  });

  it("★ 远端在 tmux 里 ⇒「拉前」点得了，点了问本机后端它在这台的哪个窗口（本机远端同一条）", async () => {
    tm.ensureTab("A", "/a", "p", "hostA");
    tm.onFace("A", liveFace("working", true));
    rightClick("A");
    await flush();
    expect(frontItem()?.disabled).toBe(false);
  });

  it("★ 远端不在任何宿主里 ⇒「在终端里打开」「看它的终端」灰着、第二行是那台写好的那一句；拉前照旧", async () => {
    const opened: string[] = [];
    tm.onOpenHere = (sid) => opened.push(sid);
    tm.ensureTab("A", "/a", "p", "hostA");
    const bare = liveFace("working", false);
    tm.onFace("A", bare);
    rightClick("A");
    await flush();
    expect(frontItem()?.disabled).toBe(false);
    expect(attachItem()?.disabled).toBe(true);
    expect(whyOf(attachItem())).toBe(bare.can.attach.can === "no" ? bare.can.attach.why : "量具自检：夹具该是不能");
    expect(viewItem()?.disabled).toBe(true);
    vi.mocked(openSession).mockClear();
    attachItem()!.click();
    viewItem()!.click();
    expect(opened).toEqual([]);
    expect(opens()).toEqual([]);
  });
});


describe("已结束的 tab 右键「恢复 ▸」：与历史页「恢复 ▾」同一个组件（恢复 · 账号 · 运行于 · 在此目录新建会话）", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    tm = makeTM();
  });

  const rightClick = (sid: string): void => {
    home(tm).bar.tabButtons
      .get(sid)!
      .root.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, clientX: 5, clientY: 5 }),
      );
  };
  // querySelectorAll 连带找到嵌套 flyout 里的项（jsdom 不管 CSS 的显隐）：不用先模拟悬停展开就能点到同一个按钮。
  const labelOf = (b: Element): string => b.querySelector('[data-part="label"]')?.textContent ?? b.textContent ?? "";
  const menuLabels = (): string[] =>
    [...(document.body.querySelector("[role=menu]")?.querySelectorAll("[role^=menuitem]") ?? [])].map(labelOf);
  // 同名时取最里层那一个（一级项「恢复 ▸」与 flyout 里的「恢复」可以同字）。
  const item = (label: string): HTMLButtonElement | undefined =>
    [...(document.body.querySelector("[role=menu]")?.querySelectorAll<HTMLButtonElement>("[role^=menuitem]") ?? [])].filter((b) => labelOf(b) === label).pop();
  const flyout = (): HTMLElement => {
    const wrap = [...document.body.querySelectorAll("[role=none]")].find((w) => labelOf(w.children[0]) === copyText("history.row.resume"));
    expect(wrap, "找不到「恢复 ▸」那一项").toBeTruthy();
    return wrap!.querySelector<HTMLElement>(":scope > [role=menu]")!;
  };
  const settle = async (): Promise<void> => {
    for (let i = 0; i < 12; i++) await flushMicro();
  };
  const RESUME = copyText("history.row.resume");
  const TMUX = copyText("resumeMenu.run.tmux");
  const DIRECT = copyText("resumeMenu.run.direct");
  const BASE = copyText("sessionOpen.account.useBase");

  const accounts = (...names: string[]) =>
    vi.mocked(invoke).mockImplementation(withHistoryReads(withAccountReads((cmd: string) =>
      cmd === "list_remote_accounts"
        ? Promise.resolve({
            available: true,
            error: null,
            meta: { enabled: true, acctsDir: "/h", manifestPath: "/h/accounts.json", updatedAt: null, sharedStore: null, count: names.length, error: null },
            accounts: names.map((name, i) => ({ name, email: `${name}@x`, configDir: `/h/${name}`, isDefault: i === 0, mode: "isolated", exists: true, loggedIn: true, authKind: "subscription", authReady: true })),
          })
        : cmd === "list_remote_tmux"
          ? Promise.resolve([])
          : cmd === "tmux_name_mint"
            ? Promise.resolve("proj-cc")
            : Promise.resolve(undefined),
    )));

  const openArchived = async (sid = "r1", origin: string = "devbox"): Promise<void> => {
    tm.ensureTab(sid, "/home/pi/proj", "p", origin);
    tm.onFace(sid, goldenFace("ended"));
    rightClick(sid);
    await settle();
  };


  it("活会话右键「账号…」：面板接上了才给，点了开这个会话的面板", async () => {
    tm.ensureTab("r2", "/home/pi/proj", "p", "devbox");
    rightClick("r2");
    await settle();
    expect(menuLabels(), "面板没接上不给").not.toContain(copyText("acct.menu.open"));
    document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    const open = vi.fn();
    tm.onOpenAccountPanel = open;
    rightClick("r2");
    await settle();
    item(copyText("acct.menu.open"))!.click();
    expect(open).toHaveBeenCalledWith("r2", "devbox");
  });
  it("★ 远端：一级项 ＋ flyout（最上面「恢复」· 运行于三项单选 · 在此目录新建会话）；勾画在那台答的默认上；没动过 ⇒ 不带 run，挪过 ⇒ 带", async () => {
    // 替身那台答的默认放在哪是「不用 tmux」（`chan-fake.ts::standingProduct`）。
    vi.mocked(invoke).mockImplementation(withHistoryReads((cmd: string) => (cmd === "list_remote_tmux" ? Promise.resolve([]) : Promise.resolve(undefined))));
    await openArchived();
    const fly = flyout();
    expect([...fly.children].map((c) => (c.getAttribute("role") === "presentation" ? `[${c.textContent}]` : c.getAttribute("role") === "separator" ? "—" : labelOf(c)))).toEqual([
      RESUME, "—", `[${copyText("resumeMenu.group.run")}]`, copyText("resumeMenu.run.managed"), TMUX, DIRECT, "—", copyText("history.menu.newInDir"),
    ]);
    expect(item(DIRECT)!.getAttribute("aria-checked"), "勾画在那台答的默认上").toBe("true");
    expect(item(RESUME)!.textContent, "「恢复」右侧灰字是勾着的方式").toContain(DIRECT);
    item(RESUME)!.click();
    await settle();
    expect(opens(), "人没动过 ⇒ 不带 run（那台照自己的设置）").toEqual([["devbox", { what: { kind: "resume", sid: "r1" }, local: false }]]);
    // 点「在 tmux 里」：只挪勾、菜单不关、什么都不起；勾在这个 tab 上记着
    rightClick("r1");
    await settle();
    vi.mocked(openSession).mockClear();
    item(TMUX)!.click();
    await settle();
    expect(document.body.querySelector("[role=menu]"), "点单选菜单不关").not.toBeNull();
    expect(item(TMUX)!.getAttribute("aria-checked")).toBe("true");
    expect(openSession).not.toHaveBeenCalled();
    item(RESUME)!.click();
    await settle();
    rightClick("r1");
    await settle();
    expect(item(TMUX)!.getAttribute("aria-checked"), "勾在这个 tab 上记着").toBe("true");
    expect(opens()).toEqual([["devbox", { what: { kind: "resume", sid: "r1" }, run: "tmux", local: false }]]);
  });

  it("本机：同一个组件（不再是单独一项）；在 tmux 里 ⇒ 同一问、带 run", async () => {
    await openArchived("l1", LOCAL);
    expect(menuLabels()).toEqual(expect.arrayContaining([RESUME, TMUX, DIRECT]));
    item(TMUX)!.click();
    item(RESUME)!.click();
    await settle();
    expect(opens()).toEqual([[LOCAL, { what: { kind: "resume", sid: "l1" }, run: "tmux", local: true }]]);
  });

  it("那台只有一个可选号：账号组照出（那个号 ＋ 基座）；勾基座再「恢复」⇒ 账号 0（#75 逃生口不退化）", async () => {
    accounts("z");
    await openArchived();
    expect(menuLabels()).toEqual(expect.arrayContaining(["z", BASE]));
    expect(item("z")!.getAttribute("role")).toBe("menuitemradio");
    item(BASE)!.click();
    expect(openSession).not.toHaveBeenCalled();
    item(RESUME)!.click();
    await settle();
    expect(opens()).toEqual([["devbox", { what: { kind: "resume", sid: "r1" }, account: { kind: "base" }, local: false }]]);
  });

  it("两个号：勾 b ⇒ 真的用 b 起（不是跟随）；勾 z ＋ 在 tmux 里 ⇒ 带 z 与 tmux（账号 × 方式两组正交）", async () => {
    accounts("z", "b");
    await openArchived();
    item("b")!.click();
    item(RESUME)!.click();
    await settle();
    rightClick("r1");
    await settle();
    item("z")!.click();
    item(TMUX)!.click();
    item(RESUME)!.click();
    await settle();
    expect(opens().map((c) => c[1])).toEqual([
      { what: { kind: "resume", sid: "r1" }, account: { kind: "named", name: "b" }, local: false },
      { what: { kind: "resume", sid: "r1" }, account: { kind: "named", name: "z" }, run: "tmux", local: false },
    ]);
  });

  // 账号名允许 `__base__`（账号也能在 app 之外写进账号库）：它是一个号，不是基座 —— 基座在类型上是另一支（`name: null`）。
  it("真实账号恰好叫 __base__ ⇒ 当成账号而非基座", async () => {
    accounts("z", "__base__");
    await openArchived();
    item("__base__")!.click();
    item(RESUME)!.click();
    await settle();
    expect(opens().map((c) => (c[1] as { account?: unknown }).account)).toEqual([{ kind: "named", name: "__base__" }]);
  });

  it("那台没开多账号 ⇒ 账号组不出", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withAccountReads((cmd: string) =>
      cmd === "list_remote_accounts" ? Promise.resolve({ available: false, error: null, meta: null, accounts: [] }) : Promise.resolve(undefined),
    )));
    await openArchived();
    const heads = [...flyout().querySelectorAll('[role="presentation"]')].map((e) => e.textContent);
    expect(heads).toEqual([copyText("resumeMenu.group.run")]);
  });

  // 用户手快：号还没到就已悬停展开了「恢复 ▸」；号一到整项换掉，flyout 不许无故收起。
  it("号到达前已悬停展开 flyout ⇒ 号到了之后 flyout 仍展开", async () => {
    vi.useFakeTimers();
    try {
      let resolveAccounts!: (v: unknown) => void;
      const pending = new Promise((r) => (resolveAccounts = r));
      vi.mocked(invoke).mockImplementation(withHistoryReads(withAccountReads((cmd: string) =>
        cmd === "list_remote_accounts" ? pending : Promise.resolve(undefined),
      )));
      tm.ensureTab("r1", "/home/pi/proj", "p", "devbox");
      tm.onFace("r1", goldenFace("ended"));
      rightClick("r1");
      const resumeWrap = document.body.querySelector<HTMLElement>("[role=menu] > [role=none]");
      expect(resumeWrap).not.toBeNull();
      resumeWrap!.dispatchEvent(new MouseEvent("mouseenter", { bubbles: false }));
      await vi.advanceTimersByTimeAsync(150); // 展开延迟
      expect(resumeWrap!.dataset.subOpen).toBe("true");
      resolveAccounts({
        available: true,
        error: null,
        meta: { enabled: true, acctsDir: "/h", manifestPath: "/h/accounts.json", updatedAt: null, sharedStore: null, count: 1, error: null },
        accounts: [{ name: "z", email: "z@x", configDir: "/h/z", isDefault: true, mode: "isolated", exists: true, loggedIn: true, authKind: "subscription", authReady: true }],
      });
      for (let i = 0; i < 12; i++) await vi.advanceTimersByTimeAsync(0);
      const newWrap = document.body.querySelector<HTMLElement>("[role=menu] > [role=none]");
      expect(newWrap).not.toBe(resumeWrap);
      expect(newWrap!.dataset.subOpen).toBe("true"); // 没有无故收起
    } finally {
      vi.useRealTimers();
    }
  });

  // tab 栏可拖到 340px 宽，窄窗下 flyout 会溢出右边界：右侧放不下 ⇒ 往左翻。
  it("右侧空间不够时 flyout 往左翻，够用时不翻", async () => {
    const origInnerWidth = window.innerWidth;
    const origGBCR = HTMLElement.prototype.getBoundingClientRect;
    try {
      Object.defineProperty(window, "innerWidth", { value: 400, configurable: true });
      tm.ensureTab("r1", "/home/pi/proj", "p", "devbox");
      tm.onFace("r1", goldenFace("ended"));
      rightClick("r1");
      const resumeWrap = document.body.querySelector<HTMLElement>("[role=menu] > [role=none]");
      const resumeBtn = resumeWrap!.querySelector<HTMLButtonElement>(":scope > button")!;
      const fly = resumeWrap!.querySelector<HTMLElement>("[role=menu][data-sub]")!;
      HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
        if (this === resumeWrap) return { left: 200, right: 380, top: 100, bottom: 128 } as DOMRect;
        if (this === fly) return { width: 0 } as DOMRect; // 未展开时宽度未知，兜底成 160
        return origGBCR.call(this);
      };
      resumeBtn.click();
      // 右边 380 + 160 > 400 − 8 ⇒ 翻到那一项左侧：视口里 200 − 160 = 40（子菜单是 fixed，写视口坐标）。
      expect(fly.style.left).toBe("40px");
      resumeBtn.click();
      HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
        if (this === resumeWrap) return { left: 10, right: 50, top: 100, bottom: 128 } as DOMRect;
        if (this === fly) return { width: 0 } as DOMRect;
        return origGBCR.call(this);
      };
      resumeBtn.click();
      expect(fly.style.left).toBe("50px");
    } finally {
      HTMLElement.prototype.getBoundingClientRect = origGBCR;
      Object.defineProperty(window, "innerWidth", { value: origInnerWidth, configurable: true });
    }
  });
});
