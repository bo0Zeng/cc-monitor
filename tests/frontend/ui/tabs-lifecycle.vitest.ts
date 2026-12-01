// 标签页的判据（vitest + jsdom，真 TabManager）：TabManager 生命周期：建 · 关 · 切 · 脸 · 未读 · 补缺口；「tab 集合变了」那一格。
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

import { owned } from "../../test-support/owned-tab-manager.ts";
import { stateLine } from "../../../src/frontend/ui/features/sessions/session-face";
import { invoke } from "@tauri-apps/api/core";
import { withSessionReads, recordReadCalls } from "../../test-support/chan-fake";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { announced, goldenFace, liveFace } from "../../test-support/session-faces";
import { closesFromMenu } from "../../../src/frontend/ui/features/sessions/face-can";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { UNTIL_CEILING } from "../../test-support/wall-ceiling";
import { pinClock, home, makeTM, cardOf } from "./tabs-rig";
import { f15 } from "./tabs-rig-mocks";

/** 等一帧：推来的脸只把栏排到帧末合批刷一次（`TabBarView.scheduleRefresh`），看栏之前先放过这一帧。 */
const frame = (): Promise<unknown> => new Promise((r) => requestAnimationFrame(() => r(null)));

describe("TabManager 生命周期", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
  });

  it("ensureTab 默认建 live 本地 Tab（origin = `LOCAL`）", () => {
    const tab = tm.ensureTab("s1", "/home/u", "p", LOCAL);
    expect(tab.face?.dot).toBe("running");
    expect(tab.origin).toBe(LOCAL);
    expect(home(tm).store.tabs.has("s1")).toBe(true);
  });

  it("ensureTab 远端 Tab（origin!==null）也建成 live", () => {
    const tab = tm.ensureTab("s2", "/home", "p", "pi");
    expect(tab.face?.dot).toBe("running");
    expect(tab.origin).toBe("pi");
  });

  // === 骨架 Tab ===

  it("createSkeletonTab 建骨架；首行到达不重建、parentPath 回填", () => {
    tm.createSkeletonTab("sk1", "/root/proj", LOCAL);
    const skeleton = home(tm).store.tabs.get("sk1")!;
    expect(skeleton.face?.dot).toBe("running");
    expect(skeleton.parentPath).toBe("");
    expect(skeleton.projectDir).toBe("/root/proj");

    // 首条真实行：同一 Tab 实例（不重建），parentPath 回填；行不带项目目录 ⇒ 不动它
    const after = tm.ensureTab("sk1", null, "/fake/sk1.jsonl", LOCAL);
    expect(after).toBe(skeleton);
    expect(after.parentPath).toBe("/fake/sk1.jsonl");
    expect(after.projectDir).toBe("/root/proj");
  });

  it("骨架 tab 先建、行后到：展开取回全文按回填的那份记录路径问（不是建骨架时那个空串）", async () => {
    const asked: string[] = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      const a = args as { op?: string; payload?: number[] } | undefined;
      if (cmd === "chan_call" && a?.op === "history-page") asked.push((JSON.parse(new TextDecoder().decode(Uint8Array.from(a.payload ?? []))) as { path: string }).path);
      return undefined;
    });
    tm.createSkeletonTab("sk2", "/root/proj", LOCAL);
    const tab = tm.ensureTab("sk2", null, "/fake/sk2.jsonl", LOCAL);
    tab.skeleton = { ledger: { factsOf: () => ({ o: 0, n: 10 }) }, dispose: () => {} } as unknown as typeof tab.skeleton;
    await tab.fullRecord({ id: "r1", seq: 0 }).catch(() => null);
    expect(asked).toEqual(["/fake/sk2.jsonl"]);
  });

  // 会话里 shell 进了子目录：之后的记录 cwd 都是子目录，而界面只读尾巴 ⇒ 流里「见过的最早那条」是近期的一条。
  // 标题只认后端宣告的项目目录；后端不给（老后端）⇒ 退到 sid，不从行里猜。
  it("★ 项目目录只认宣告那一格：只读尾巴的流接上之后仍是宣告的那一个，不漂成子目录（标题不读它：名字是核心给的）", () => {
    const tail = (sid: string, seq: number) =>
      tm.onLine({
        session_id: sid,
        cwd: "/a/proj/sub",
        path: `/p/${sid}.jsonl`,
        seq,
        record: { t: "reply", id: `${sid}-${seq}` } as never,
      } as never);
    tm.createSkeletonTab("proj-sid", "/a/proj", LOCAL);
    for (let seq = 40; seq < 45; seq++) tail("proj-sid", seq);
    const t = home(tm).store.tabs.get("proj-sid")!;
    expect(t.projectDir).toBe("/a/proj");
    expect(t.title, "核心还没报名字 ⇒ 空着等它（界面不拿会话号顶名字）").toBe("");

    // 后端重宣告给了不同的项目目录（固定 tab 存的那份旧了）⇒ 对齐它。
    tm.createSkeletonTab("proj-sid", "/b/other", LOCAL);
    expect(t.projectDir).toBe("/b/other");
  });

  it("远端骨架（无项目目录）标题照抄核心那一行，重复宣告幂等", () => {
    tm.createSkeletonTab("deadbeef-1234", null, "pi");
    const t = home(tm).store.tabs.get("deadbeef-1234")!;
    expect(t.origin).toBe("pi");
    expect(t.projectDir).toBeNull();
    tm.updateName("deadbeef-1234", "deadbeef", "deadbeef"); // 记录没读到 ⇒ 核心给会话号头 8 位
    expect(t.title).toBe("deadbeef");
    const before = home(tm).store.tabs.size;
    tm.createSkeletonTab("deadbeef-1234", null, "pi"); // 重连重发 session_added
    expect(home(tm).store.tabs.size).toBe(before);
    expect(home(tm).store.tabs.get("deadbeef-1234")).toBe(t);
  });

  it("已结束的脸早于骨架到：骨架建出来就是已结束", () => {
    tm.onFace("sk-late", goldenFace("ended"));
    tm.createSkeletonTab("sk-late", null, "pi");
    expect(home(tm).store.tabs.get("sk-late")!.face?.dot).toBe("ended");
  });

  // === `INVARIANTS §26`：bg 会话 ⚙ 标题（〔「删掉树」〕不再挂宿主排成树：落位 / 拖拽 / 集合
  //     与普通 tab 相同那一组在本文件末尾「〔BG1〕」describe.each 里，两种 tab 各跑一遍） ===

  it("bg tab 平铺：顺序 == 到达序（不挂到同 cwd 交互 tab 之后），标题照抄核心写好的整行（⚙ 也是核心写的）", () => {
    tm.createSkeletonTab("host-a", "/proj/a", LOCAL, false);
    tm.createSkeletonTab("other", "/proj/b", LOCAL, false);
    tm.createSkeletonTab("bg-a1", "/proj/a", LOCAL, true);
    const order = home(tm).store.orderedIds;
    expect(order).toEqual(["host-a", "other", "bg-a1"]);
    tm.updateName("bg-a1", "评估任务", "a ⚙ 评估任务");
    const bg = home(tm).store.tabs.get("bg-a1")!;
    expect(bg.title).toBe("a ⚙ 评估任务");
  });

  it("远端 bg 标题也照抄：那台机器不进标题（栏上另画那台的标签）", () => {
    tm.createSkeletonTab("h-local", "/p", LOCAL, false);
    tm.createSkeletonTab("bg-remote", "/p", "pi", true);
    expect(home(tm).store.orderedIds).toEqual(["h-local", "bg-remote"]);
    tm.updateName("bg-remote", "远端任务", "p ⚙ 远端任务");
    expect(home(tm).store.tabs.get("bg-remote")!.title).toBe("p ⚙ 远端任务");
  });

  // === (sid,seq) 去重（快照/tail 重叠区缝合的前端锚点） ===

  it("同 (tab, seq) 的行第二次到达被 seenSeqs 吞掉（快照与 tail 重叠区）", async () => {
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    spy.mockClear();
    const mkPayload = (seq: number, uuid: string) => ({
      session_id: "dup-sid",
      cwd: "/p",
      path: "/p/dup-sid.jsonl",
      seq,
      record: { t: "reply", id: uuid } as never,
    });
    tm.onLine(mkPayload(7, "u-1") as never);
    const after1 = spy.mock.calls.length;
    tm.onLine(mkPayload(7, "u-1") as never); // 同 (sid,seq) 重复 → 去重
    expect(spy.mock.calls.length).toBe(after1);
    tm.onLine(mkPayload(8, "u-2") as never); // 新 seq → 放行
    expect(spy.mock.calls.length).toBe(after1 + 1);
  });

  // === issue #63①：fork 血缘徽标 ===
  // 分叉血缘改由后端出成品（`history-facts`），这一组搬进文件末尾「会话事实」那组（后端给了什么 ⇒ tab 上是什么）；
  //   「首条锁定 · 只认 user/assistant」那两条口径住后端 `tests/backend/observe/recognize/facts_tests.rs`。

  // === last-active 写回 ===

  it("switchTo 写回 last-active；persistLastActive=false（viewer）不写", () => {
    localStorage.removeItem("cc-monitor.last-active-sid");
    tm.ensureTab("s-a", "/a", "p", LOCAL);
    tm.ensureTab("s-b", "/b", "p", LOCAL);
    tm.switchTo("s-b");
    expect(localStorage.getItem("cc-monitor.last-active-sid")).toBe("s-b");

    // viewer 模式：禁写（防独立窗口污染主窗口记忆，审计 R1）
    tm.persistLastActive = false;
    tm.switchTo("s-a");
    expect(localStorage.getItem("cc-monitor.last-active-sid")).toBe("s-b");
    localStorage.removeItem("cc-monitor.last-active-sid"); // 防同文件后续测试顺序耦合
  });

  it("手动 switchTo 触发 onManualSwitch（迟到宣告不抢焦点的清 pending 钩子）", () => {
    tm.ensureTab("m-a", "/a", "p", LOCAL);
    tm.ensureTab("m-b", "/b", "p", LOCAL);
    let fired = 0;
    tm.onManualSwitch = () => fired++;
    tm.switchTo("m-b"); // 默认 manual
    expect(fired).toBe(1);
    tm.ensureTab("m-c", "/c", "p", LOCAL); // 非首个 tab，不切换
    tm.switchTo("m-a", "auto"); // auto 不触发
    expect(fired).toBe(1);
    localStorage.removeItem("cc-monitor.last-active-sid");
  });

  it("★ 那台的脸早于 Tab 到 ⇒ 建出来就是那张脸；同一 sid 后到的覆盖先到的（建之前 · 建之后都是）", () => {
    tm.onFace("early", liveFace("idle"));
    tm.onFace("early", goldenFace("ended"));
    const tab = tm.ensureTab("early", null, "p", LOCAL);
    expect(tab.face).toEqual(goldenFace("ended"));
    expect(home(tm).store.pendingFace.has("early"), "落实了就不留").toBe(false);
    tm.onFace("early", goldenFace("reconnectable"));
    expect(tab.face).toEqual(goldenFace("reconnectable"));
    tm.onFace("early", liveFace("needs_you"));
    expect(tab.face?.dot).toBe("needs-you");
  });

  it("★ 没收到过脸（固定条复活 · 行先到）⇒ 不画点（界面不替那台拼一张）、只在菜单里关得掉；又见行 · 重宣告不替那台改脸", () => {
    document.body.innerHTML = "";
    const bar = document.createElement("div");
    const root = document.createElement("div");
    document.body.append(bar, root);
    const t = owned(new TabManager(bar, root));
    const tab = t.ensureTab("nf", "/x", "p", "pi");
    expect(tab.face, "一张脸都还没收到").toBeNull();
    expect(bar.querySelector<HTMLElement>(".tab [data-state]")?.dataset.state, "不画点").toBe("none");
    expect(closesFromMenu(tab.face), "一个标签页总能关").toBe(true);
    t.onFace("nf", goldenFace("ended"));
    t.ensureTab("nf", "/x", "p", "pi");
    expect(tab.face?.dot, "见行不翻活：活不活由那台的帧说").toBe("ended");
  });

  it("已结束的脸：点 · 类照它，监控板的序照脸上那一格", async () => {
    const tab = tm.ensureTab("s3", "/home", "p", LOCAL);
    const btn = () => document.querySelector<HTMLElement>(".tab")!;
    const order = (sid: string) => tm.snapshotSessions().find((x) => x.sessionId === sid)?.face.order;
    tm.onFace("s3", liveFace("needs_you"));
    expect(order("s3")).toBe(goldenFace("live-needs-you-tmux").order);
    tm.onFace("s3", goldenFace("reconnectable"));
    await frame();
    expect([tab.face?.dot, btn().hasAttribute("data-reconnectable"), btn().classList.contains("ended"), order("s3")]).toEqual(["exited", true, false, goldenFace("reconnectable").order]);
    tm.onFace("s3", goldenFace("ended"));
    await frame();
    expect([tab.face?.dot, btn().hasAttribute("data-reconnectable"), btn().classList.contains("ended"), order("s3")]).toEqual(["ended", false, true, goldenFace("ended").order]);
  });

  it("灯那一档按点：在等 ⇒ waiting · 空闲 ⇒ idle · 在跑 ⇒ 不挂（换了就清旧的）", async () => {
    tm.ensureTab("lt", "/x", "p", LOCAL);
    const light = () => document.querySelector<HTMLElement>(".tab")!.dataset.light;
    tm.onFace("lt", liveFace("needs_you"));
    await frame();
    expect(light()).toBe("waiting");
    tm.onFace("lt", liveFace("idle"));
    await frame();
    expect(light()).toBe("idle");
    tm.onFace("lt", liveFace("working"));
    await frame();
    expect(light()).toBeUndefined();
  });

  it("★ 能不能换模型 · 权限档照脸上那两格", () => {
    const tab = tm.ensureTab("sw", "/x", "p", LOCAL);
    tm.onFace("sw", liveFace("working"));
    expect(tab.face?.can.model).toEqual(goldenFace("live-working-plain").can.model);
    tm.onFace("sw", goldenFace("ended"));
    expect(tab.face?.can.model).toEqual(goldenFace("ended").can.model);
  });

  it("〔U4〕悬停卡标题之后那一行照脸上那一句（会话事实没到 ⇒ 不猜种类）", () => {
    const t = tm.ensureTab("tt1", "/x", "p", "pi");
    const said = () => {
      const c = cardOf(tm, "tt1")!;
      expect(c.firstElementChild?.textContent).toBe(t.title);
      return c.querySelector(".tab-hover-state")?.textContent;
    };
    tm.onFace("tt1", liveFace("needs_you"));
    expect(said()).toBe(goldenFace("live-needs-you-tmux").line);
    tm.onFace("tt1", goldenFace("reconnectable"));
    expect(said()).toBe(goldenFace("reconnectable").line);
    tm.onFace("tt1", goldenFace("ended"));
    expect(said()).toBe(goldenFace("ended").line);
  });

  it("★ 那台看不见 ⇒ 本机后端逐条说的说不清照画（它只说活的 · 可重连的）、已结束 · 记录已不在照旧；那台的帧回来 ⇒ 各回各的脸", () => {
    for (const sid of ["u1", "u2", "u3", "u4"]) tm.ensureTab(sid, "/x", "p", "gpu-01");
    tm.ensureTab("o1", "/x", "p", "other");
    tm.onFace("u2", goldenFace("reconnectable"));
    tm.onFace("u3", goldenFace("ended"));
    tm.onFace("u4", goldenFace("gone"));
    const tab = (sid: string) => home(tm).store.tabs.get(sid)!;
    for (const sid of ["u1", "u2"]) tm.onFace(sid, goldenFace("unseen")); // 本机后端断线那一刻逐条发的 `left`
    expect(["u1", "u2", "u3", "u4", "o1"].map((sid) => tab(sid).face?.dot)).toEqual(["unknown", "unknown", "ended", "gone", "running"]);
    expect(stateLine(tab("u1"), Date.now()).text, "那一句照后端交来的那张脸").toBe(goldenFace("unseen").line);
    tm.onFace("u1", liveFace("idle"));
    tm.onFace("u2", goldenFace("reconnectable"));
    expect(["u1", "u2"].map((sid) => tab(sid).face?.dot)).toEqual(["idle", "exited"]);
  });

  it("〔U4 · S6〕e2e 探针真吐的行 ↔ graylight-suite.sh 的两条 grep（shell 语料 vs 运行输出，两向）", () => {
    // 套件里那两条模式（ERE）原样取出来：`GRAY="$(wait_log "$MARK" "<模式>" …` / `ARCH=…`。
    const suite = readFileSync(resolve(REPO_ROOT, "tests/e2e/graylight-suite.sh"), "utf8");
    const pat = (name: string): string => {
      const m = new RegExp(`^${name}="\\$\\(wait_log "\\$MARK" "([^"]+)"`, "m").exec(suite);
      expect(m, `套件里找不到 ${name} 那条 wait_log —— 抽取器或套件变了`).not.toBeNull();
      return m![1];
    };
    const sid = "0123abcd-e2e0-4000-8000-000000000000";
    // shell 双引号里 `\[` 原样留着反斜杠、`$SID8` 展开成前 8 位 ⇒ 这就是 grep -E 真拿到的模式。
    const ere = (name: string): RegExp => new RegExp(pat(name).replace("$SID8", sid.slice(0, 8)));
    const lines: string[] = [];
    const spy = vi.spyOn(console, "info").mockImplementation((l: unknown) => {
      if (typeof l === "string" && l.startsWith("[e2e] tab-state")) lines.push(l);
    });
    try {
      tm.ensureTab(sid, "/x", "p", "pi"); // 活（建 tab 不打探针）
      tm.onFace(sid, goldenFace("reconnectable")); // → 可重连
      tm.onFace(sid, goldenFace("ended")); // → 已结束
    } finally {
      spy.mockRestore();
    }
    expect(lines, "两次转移各打一行").toHaveLength(2);
    const [toIdle, toEnded] = lines;
    const gray = ere("GRAY");
    const arch = ere("ARCH");
    // 两向：各自只认自己那一行。
    expect([gray.test(toIdle), gray.test(toEnded)]).toEqual([true, false]);
    expect([arch.test(toIdle), arch.test(toEnded)]).toEqual([false, true]);
  });

  it("closeTab 拒关 live Tab（守卫：仅 archived 可关）", () => {
    tm.ensureTab("s7", "/x", "p", LOCAL);
    tm.closeTab("s7");
    expect(home(tm).store.tabs.has("s7")).toBe(true);
  });

  it("closeTab 关 archived Tab：移出 map + 摘 DOM", () => {
    const tab = tm.ensureTab("s8", "/x", "p", LOCAL);
    const streamEl = tab.streamEl;
    expect(streamEl.parentElement).not.toBeNull();
    tm.onFace("s8", goldenFace("ended"));
    tm.closeTab("s8");
    expect(home(tm).store.tabs.has("s8")).toBe(false);
    expect(streamEl.parentElement).toBeNull();
  });

  it("closeTab 通知后端 forget_session（archived 才关）", () => {
    tm.ensureTab("s9", "/x", "p", LOCAL);
    tm.onFace("s9", goldenFace("ended"));
    tm.closeTab("s9");
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("forget_session", {
      sessionId: "s9",
    });
  });

  it("switchTo：切 active + 加 .active 类", () => {
    tm.ensureTab("s10", "/x", "p", LOCAL); // 首个 → 自动 active
    const tab2 = tm.ensureTab("s11", "/y", "p", LOCAL);
    expect(home(tm).store.activeId).toBe("s10");
    tm.switchTo("s11");
    expect(home(tm).store.activeId).toBe("s11");
    expect(tab2.streamEl.classList.contains("active")).toBe(true);
  });

  it("★ 未读照后端写好的字摆：前端不数、切过去不自己清（后端照在看名单清了再给一格）；别台同名 sid 不认", () => {
    tm.ensureTab("u1", "/x", "p", LOCAL); // 首个 → 在看
    const bg = tm.ensureTab("u2", "/y", "p", LOCAL);
    expect(bg.unreadSaid).toBeNull();
    tm.onSessionUnread(LOCAL, "u2", "99+");
    expect(bg.unreadSaid).toBe("99+");
    tm.onSessionUnread("pi", "u2", "3");
    expect(bg.unreadSaid, "别台的那一格落到了本机这个 tab 上").toBe("99+");
    tm.switchTo("u2");
    expect(bg.unreadSaid, "切过去前端自己清了（该等后端那一格）").toBe("99+");
    tm.onSessionUnread(LOCAL, "u2", null);
    expect(bg.unreadSaid).toBeNull();
  });

  // === 尾部优先门控 / 物化 ===
  //
  // 🔴 **它服务哪条业务要求：`INVARIANTS.md` §21 第 3 项**〔`P21` 2026-09-22 现打补写〕。
  //    §21（启动重放滚动稳定性·贴底不抖）第 3 项逐字：「重放期「视口上方」旧内容不建 DOM
  //    —— `TabManager.onLine` 按 seq 门控，`seq < tab.window.floorSeq` 的旧记录只进
  //    `TailWindow` 账本，**根本不建卡不挂 DOM**；后台 virgin tab 只进账本，`switchTo` 时同步物化视口那一截」
  //    〔后台空闲物化已删〕——**下面这一组（门控矩阵 → fill）就是它。**
  // 把 §21 记成「全树零命中」并推出「所以它没人守」：读数对
  //    （没人在散文里点出条号），推论错（第 3 项这一组等值断言一直在守）。
  //    ⚠ §21 的第 1/2 项（守卫式 `snap()` · 不手动补偿 scrollTop）**不在这里** ——
  //    那是 `MessageStream` 的性质，本文件把它整个 mock 掉了（见文件抬头）。
  //    住址：`tests/frontend/ui/invariants-frontend-guard.vitest.ts` 的 ④⑤ 两格。

  const mkContent = (sid: string, seq: number, uuid: string) =>
    ({
      session_id: sid,
      cwd: "/p",
      path: `/p/${sid}.jsonl`,
      seq,
      record: { t: "reply", id: uuid } as never,
    }) as never;

  async function spyRender() {
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    return renderContentRecord as unknown as ReturnType<typeof vi.fn>;
  }

  it("F40a 门控矩阵：批期 active 首条钉 floor 直渲；后台恒收纳", async () => {
    const spy = await spyRender();
    spy.mockClear();
    tm.onLine(mkContent("act", 100, "a-1")); // 首个 tab → auto active
    tm.onBatchStart();
    tm.onLine(mkContent("act", 101, "a-2")); // active 批期直渲
    const actCalls = spy.mock.calls.length;
    expect(actCalls).toBe(2);
    expect(home(tm).store.tabs.get("act")!.window.floorSeq).toBe(100);

    tm.onLine(mkContent("bg", 50, "b-1")); // 后台 virgin：收纳
    tm.onLine(mkContent("bg", 51, "b-2"));
    const bg = home(tm).store.tabs.get("bg")!;
    expect(spy.mock.calls.length).toBe(actCalls); // 没为后台建卡
    expect(bg.window.floorSeq).toBeNull();
    expect(bg.window.pendingCount).toBe(2);
  });

  it("F40a 门控：批后 seq<floor 收纳、seq≥floor 渲染", async () => {
    const spy = await spyRender();
    tm.onLine(mkContent("gate", 100, "g-1")); // !inBatch → 直渲并钉 floor=100
    const t = home(tm).store.tabs.get("gate")!;
    expect(t.window.floorSeq).toBe(100);
    spy.mockClear();
    tm.onLine(mkContent("gate", 5, "g-old")); // 回填/迟到旧块 → 收纳
    expect(spy.mock.calls.length).toBe(0);
    expect(t.window.pendingCount).toBe(1);
    tm.onLine(mkContent("gate", 101, "g-2")); // live 追加 → 渲染
    expect(spy.mock.calls.length).toBe(1);
  });

  it("F40a C-1 竞态：近 virgin tab 的首条 live 行先物化账本再渲染（历史不滞留）", async () => {
    const spy = await spyRender();
    tm.onLine(mkContent("act2", 1, "x-1")); // active
    tm.onBatchStart();
    for (let s = 10; s < 15; s++) tm.onLine(mkContent("vg", s, `v-${s}`)); // 后台收纳 5 条
    tm.onBatchEnd();
    const vg = home(tm).store.tabs.get("vg")!;
    expect(vg.window.pendingCount).toBe(5); // 后台 tab 只进账本
    spy.mockClear();
    tm.onLine(mkContent("vg", 99, "v-live")); // 真 live 行先到
    expect(vg.window.pendingCount).toBe(0); // 先物化（takeTail 钉 floor=10）
    expect(vg.window.floorSeq).toBe(10);
    expect(spy.mock.calls.length).toBe(6); // 5 条物化 + 1 条 live
  });

  it("F40a 物化顺序：unwrapAll → 渲染 → reconcile → rebuildNow", async () => {
    const spy = await spyRender();
    const { reconcilePendingToolResults } = await import("../../../src/frontend/ui/features/sessions/record/cards");
    tm.onLine(mkContent("act3", 1, "y-1")); // active
    tm.onBatchStart();
    tm.onLine(mkContent("mat", 20, "m-1"));
    tm.onLine(mkContent("mat", 21, "m-2"));
    const mat = home(tm).store.tabs.get("mat")!;
    const order: string[] = [];
    vi.spyOn(mat.branchFolder, "unwrapAll").mockImplementation(() => {
      order.push("unwrap");
    });
    vi.spyOn(mat.branchFolder, "rebuildNow").mockImplementation(() => {
      order.push("rebuild");
    });
    spy.mockImplementation(() => {
      order.push("render");
    });
    vi.mocked(reconcilePendingToolResults).mockImplementation(() => {
      order.push("reconcile");
      return [];
    });
    tm.onBatchEnd();
    tm.switchTo("mat"); // virgin → 同步物化
    expect(order.join(",")).toContain("unwrap,render,render,reconcile,rebuild");
    spy.mockImplementation(f15.insertingRender); // ★ 不是 `() => {}`：见 `f15.insertingRender` 头注
    vi.mocked(reconcilePendingToolResults).mockImplementation(() => []);
  });

  // === 缓冲 / 上翻补批 / 哨兵 ===

  it("F40b R-1：批期窗口内中部插入缓冲不渲,onBatchEnd 排序一次挂载;后台照计 unread", async () => {
    const spy = await spyRender();
    tm.onLine(mkContent("r1a", 1, "ra-1")); // active,floor=1
    tm.onLine(mkContent("r1b", 100, "rb-1")); // 后台?否——第二个 tab 不自动切,live 直渲钉 floor=100
    const bg = home(tm).store.tabs.get("r1b")!;
    expect(home(tm).store.activeId).toBe("r1a");
    (bg.timeline as unknown as { _maxSeq: number })._maxSeq = 500; // 已渲染到 seq 500
    tm.onBatchStart();
    spy.mockClear();
    tm.onLine(mkContent("r1b", 300, "rb-mid1")); // ≥floor 且 <maxSeq → 缓冲
    tm.onLine(mkContent("r1b", 200, "rb-mid2"));
    expect(spy.mock.calls.length).toBe(0);
    expect(bg.midBatchBuffer.map((p) => p.seq)).toEqual([300, 200]);
    tm.onLine(mkContent("r1b", 600, "rb-tail")); // >maxSeq…但 mock maxSeq 恒 500 → 600≥500?
    // 600 > maxSeq(500) → 不缓冲,直渲
    expect(spy.mock.calls.length).toBe(1);
    tm.onBatchEnd(); // flush:排序后一次挂载
    const seqs = spy.mock.calls.slice(1).map((c) => (c[0] as { seq: number }).seq);
    expect(seqs).toEqual([200, 300]);
    expect(bg.midBatchBuffer.length).toBe(0);
  });

  it("F40b fill：R-2 切入踢链 + 选区守卫 + 非 active 不触发", async () => {
    const spy = await spyRender();
    tm.onLine(mkContent("fillA", 1, "fa-1")); // active
    tm.onBatchStart();
    for (let s = 100; s < 800; s++) tm.onLine(mkContent("fills", s, `fs-${s}`)); // 后台收纳 700 条
    tm.onBatchEnd();
    const t = home(tm).store.tabs.get("fills")!;
    expect(t.window.pendingCount).toBe(700);

    // 选区进行中切入:virgin 物化照走(jsdom 恒不满一屏 ⇒ 一次同步调用建满 8 截 × 20 = 160,物化不看选区);
    // R-2 踢链(不可滚+账余 540)被选区守卫挡 → 账保 540
    const selSpy = vi
      .spyOn(document, "getSelection")
      .mockReturnValue({ isCollapsed: false } as unknown as Selection);
    tm.switchTo("fills");
    expect(t.window.pendingCount).toBe(540);
    // 选区仍在:scroll 也被挡
    t.streamEl.dispatchEvent(new Event("scroll"));
    expect(t.window.pendingCount).toBe(540);
    // 选区收起:scroll → 补一批 200,之后 rAF 自链接着补到弹尽
    selSpy.mockReturnValue({ isCollapsed: true } as unknown as Selection);
    t.streamEl.dispatchEvent(new Event("scroll"));
    expect(t.window.pendingCount).toBe(340);
    await vi.waitFor(() => expect(t.window.pendingCount).toBe(0), UNTIL_CEILING);
    selSpy.mockRestore();

    // 非 active:先切走,再给 fills(后台,floor 已钉)造残账——onBatchEnd 的
    // 「active 不足一屏补物化」只作用于 active(fillA,无账),后台账保留
    tm.switchTo("fillA");
    tm.onBatchStart();
    tm.onLine(mkContent("fills", 50, "fs-old")); // seq<floor → 收纳
    tm.onBatchEnd();
    expect(t.window.pendingCount).toBe(1);
    spy.mockClear();
    t.streamEl.dispatchEvent(new Event("scroll"));
    expect(t.window.pendingCount).toBe(1); // 非 active,未补
    expect(spy.mock.calls.length).toBe(0);
  });

  it("F40b fill：renderingFill 防重入——补批渲染中同步再触发 scroll 不嵌套", async () => {
    const spy = await spyRender();
    tm.onLine(mkContent("reA", 1, "re-1")); // active
    tm.onBatchStart();
    for (let s = 1000; s < 1300; s++) tm.onLine(mkContent("reB", s, `re-${s}`)); // 后台 300
    tm.onBatchEnd();
    const t = home(tm).store.tabs.get("reB")!;
    tm.switchTo("reB"); // virgin:同步建一截截(jsdom 恒不满一屏),余下的 rAF 自链补完,floor=1000
    await vi.waitFor(() => expect(t.window.pendingCount).toBe(0), UNTIL_CEILING);

    tm.switchTo("reA");
    tm.onBatchStart();
    for (let s = 100; s < 400; s++) tm.onLine(mkContent("reB", s, `re-old-${s}`)); // <floor 收纳 300
    tm.onBatchEnd();
    expect(t.window.pendingCount).toBe(300);

    // 选区挡住切入时的 R-2 踢链,保住账本
    const selSpy = vi
      .spyOn(document, "getSelection")
      .mockReturnValue({ isCollapsed: false } as unknown as Selection);
    tm.switchTo("reB");
    expect(t.window.pendingCount).toBe(300);
    selSpy.mockReturnValue({ isCollapsed: true } as unknown as Selection);
    spy.mockImplementation(() => {
      t.streamEl.dispatchEvent(new Event("scroll")); // 渲染中同步重入
    });
    t.streamEl.dispatchEvent(new Event("scroll"));
    // 只弹一批 200(嵌套触发被 renderingFill 挡;若守卫失效会连弹到 0)
    expect(t.window.pendingCount).toBe(100);
    spy.mockImplementation(f15.insertingRender); // ★ 不是 `() => {}`：见 `f15.insertingRender` 头注
    selSpy.mockRestore();
  });

  /**
   * 切 tab 的同步段（点下去到处理函数返回）不读排版几何：热 tab 账本有余时「够不够一屏」那一问挪到下一帧。
   * 同步段里一读 `scrollHeight` / `getBoundingClientRect`，浏览器就得当场把刚翻出来的那个 tab 整棵样式与布局算完
   * —— 点击处理被拖长、这一帧画出来更晚（性能台架 WebKitGTK 热切同步段的大头就是这一读）。挪到下一帧：先画出来，再补。
   */
  it("热切：同步段一次排版读都没有；账本有余的那一脚补批在下一帧", async () => {
    await spyRender();
    tm.onLine(mkContent("geoA", 1, "geo-1")); // active
    tm.onBatchStart();
    for (let s = 1000; s < 1300; s++) tm.onLine(mkContent("geoB", s, `geo-${s}`));
    tm.onBatchEnd();
    const t = home(tm).store.tabs.get("geoB")!;
    tm.switchTo("geoB"); // virgin：同步建一截截、余下的 rAF 自链补完，floor 钉住
    await vi.waitFor(() => expect(t.window.pendingCount).toBe(0), UNTIL_CEILING);
    tm.switchTo("geoA");
    tm.onBatchStart();
    for (let s = 100; s < 400; s++) tm.onLine(mkContent("geoB", s, `geo-old-${s}`)); // < floor ⇒ 收纳 300
    tm.onBatchEnd();
    expect(t.window.pendingCount).toBe(300);

    const rect = vi.spyOn(Element.prototype, "getBoundingClientRect");
    const sh = vi.spyOn(Element.prototype, "scrollHeight", "get");
    const ch = vi.spyOn(Element.prototype, "clientHeight", "get");
    tm.switchTo("geoB"); // 热切
    const reads = rect.mock.calls.length + sh.mock.calls.length + ch.mock.calls.length;
    rect.mockRestore();
    sh.mockRestore();
    ch.mockRestore();
    expect(reads, "同步段读几何 ⇒ 浏览器当场排刚翻出来的整个 tab").toBe(0);
    expect(t.window.pendingCount, "同步段里不补（补要量够不够一屏）").toBe(300);
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    expect(t.window.pendingCount, "下一帧那一脚照补（jsdom 无布局 ⇒ 判成没满一屏）").toBeLessThan(300);
  });

  /**
   * 贴着底看的长会话：最后一张卡的下沿离容器下沿还差底部内边距那一截（48px ＋ 卡的外边距，真浏览器量到 76px）——
   * 那不是「没满一屏」。以前照「最后一张卡够没够到容器下沿」判 ⇒ 贴底的 tab 每切进来一次都判成没满、补一批 200 条
   * （按住「下一个 tab」时每一下都在建卡，台架轨迹里补批占了一大半）。「够到」要把卡的下外边距与容器的下内边距算进去。
   */
  it("贴底看的 tab：最后一张卡下面只剩底部留白 ⇒ 算满一屏，切进来不补批", async () => {
    await spyRender();
    tm.onLine(mkContent("padA", 1, "pad-1")); // active
    tm.onBatchStart();
    for (let s = 1000; s < 1300; s++) tm.onLine(mkContent("padB", s, `pad-${s}`));
    tm.onBatchEnd();
    const t = home(tm).store.tabs.get("padB")!;
    tm.switchTo("padB");
    await vi.waitFor(() => expect(t.window.pendingCount).toBe(0), UNTIL_CEILING); // 冷开那一截之后 rAF 自链补完
    tm.switchTo("padA");
    tm.onBatchStart();
    for (let s = 100; s < 400; s++) tm.onLine(mkContent("padB", s, `pad-old-${s}`)); // 账本有余 300
    tm.onBatchEnd();
    // 真浏览器里量到的那一形：贴底（scrollTop 4284 = scrollHeight 5018 − clientHeight 734），最后一张卡下沿 698、容器下沿 774
    Object.defineProperty(t.streamEl, "scrollHeight", { value: 5018, configurable: true });
    Object.defineProperty(t.streamEl, "clientHeight", { value: 734, configurable: true });
    Object.defineProperty(t.streamEl, "scrollTop", { value: 4284, configurable: true, writable: true });
    t.streamEl.getBoundingClientRect = () => ({ top: 40, bottom: 774, height: 734, left: 0, right: 900, width: 900 }) as DOMRect;
    t.streamEl.style.paddingBottom = "48px"; // `.stream` 的下内边距
    const last = document.createElement("div");
    last.style.marginBottom = "28px"; // 卡的下外边距
    last.getBoundingClientRect = () => ({ top: 245, bottom: 698, height: 453, left: 0, right: 780, width: 780 }) as DOMRect;
    t.stream.contentElement.appendChild(last);
    tm.switchTo("padB");
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    expect(t.window.pendingCount, "贴底的 tab 被判成没满一屏 ⇒ 每切进来一次补一批").toBe(300);
  });

  it("F40b：物化/补批 sink 不接 onRealUserInput(历史 user 卡不自动切 tab)", async () => {
    const spy = await spyRender();
    tm.onLine(mkContent("uaA", 1, "ua-1")); // active
    tm.onBatchStart();
    for (let s = 10; s < 13; s++) tm.onLine(mkContent("uaB", s, `ub-${s}`));
    tm.onBatchEnd();
    spy.mockClear();
    tm.switchTo("uaB"); // 物化 3 条
    const materializeCalls = spy.mock.calls.filter((c) => (c[0] as { seq: number }).seq >= 10);
    expect(materializeCalls.length).toBe(3);
    for (const c of materializeCalls) {
      expect((c[2] as { onRealUserInput?: unknown }).onRealUserInput).toBeUndefined();
    }
    // 对照:live 路径的 sink 带 onRealUserInput
    tm.onLine(mkContent("uaB", 99, "ub-live"));
    const liveCall = spy.mock.calls[spy.mock.calls.length - 1];
    expect((liveCall[2] as { onRealUserInput?: unknown }).onRealUserInput).toBeTypeOf("function");
  });

  it("F40b 哨兵：账本非空显示剩余条数,补尽之后〔CF2〕按行号问一次更早的、问到顶才消失", async () => {
    pinClock();
    await spyRender();
    // 按行号取回：答一个空页（from 原样、next = from）。
    // 原先答的是「[from, until) 一条可显示的都没有」—— 答了之后那一段整段记成见过（`seenSeqs.addRange`），
    //   下面「再造残账」那几条 seq 10–14 就成了自相矛盾的夹具（同一段号既说没有、又来了可显示的行）⇒ 改成空页。
    vi.mocked(invoke).mockImplementation(withSessionReads((cmd: string, args?: Record<string, unknown>) =>
      Promise.resolve(
        cmd === "read_session_lines"
          ? { from: args!.from, next: args!.from, eof: false, payloads: [] }
          : undefined,
      )) as never);
    tm.onLine(mkContent("sentA", 1, "sa-1")); // active
    tm.onBatchStart();
    for (let s = 100; s < 300; s++) tm.onLine(mkContent("sentB", s, `sb-${s}`));
    tm.onBatchEnd();
    tm.switchTo("sentB"); // 冷开：同步建 8 截 × 20 = 160（jsdom 恒不满一屏），余 40 下一帧接着补
    const t = home(tm).store.tabs.get("sentB")!;
    expect(t.window.pendingCount).toBe(40);
    await new Promise((r) => requestAnimationFrame(() => r(null))); // 下一帧补尽
    expect(t.window.pendingCount).toBe(0);
    await new Promise((r) => requestAnimationFrame(() => r(null))); // 再下一帧：账尽 ⇒ 按行号往下问
    // 渲染窗口最老那一条是第 100 行（> 0）⇒ 下面可能还有：jsdom 恒不可滚 ⇒ 切入的 R-2 踢链（下一帧）问 [0, 100)
    // 只数这个 tab 的（等那一帧时，前面几格留下的切入那一脚也会在同一帧里跑，问的是它们自己的 tab）
    expect(recordReadCalls(vi.mocked(invoke).mock.calls, "read_session_lines").filter((a) => (a as { jsonlPath: string }).jsonlPath === "/p/sentB.jsonl")).toEqual([
      // `leftMs`：往上翻是一件一问，交这一问的整份期限（`TabStreamView.BELOW_BUDGET_MS`）
      { origin: "<local>", jsonlPath: "/p/sentB.jsonl", from: 0, until: 100, leftMs: 60_000 },
    ]);
    expect(t.stream.contentElement.querySelector(".stream-more-above")?.textContent).toContain(copyText("tabStreamView.sentinel.loading"));
    await new Promise((r) => setTimeout(r, 0));
    // 问的是从第 0 行起 ⇒ 到顶了 ⇒ 哨兵退场，之后不再问
    expect(t.stream.contentElement.querySelector(".stream-more-above")).toBeNull();
    vi.mocked(invoke).mockResolvedValue(undefined as never);

    // 再造残账(先切走,防 onBatchEnd 的 active 补物化清账):哨兵文本准确
    tm.switchTo("sentA");
    tm.onBatchStart();
    for (let s = 10; s < 15; s++) tm.onLine(mkContent("sentB", s, `sb-old-${s}`)); // <floor 收纳
    tm.onBatchEnd();
    // 直接刷哨兵验证文本(不切入——jsdom 恒不可滚,切入会走 R-2 踢链清账)
    home(tm).view.updateSentinel(t);
    const sentinel = t.stream.contentElement.querySelector(".stream-more-above");
    expect(sentinel?.textContent).toBe(copyText("tabStreamView.sentinel.moreCount", { n: 5 }));
    // 切入:R-2 踢链(不可滚+账本有余)→ 补批到账尽 → 哨兵消失
    tm.switchTo("sentB");
    await new Promise((r) => requestAnimationFrame(() => r(null))); // 切进来那一脚补批在下一帧（同步段不读几何）
    expect(t.window.pendingCount).toBe(0);
    expect(t.stream.contentElement.querySelector(".stream-more-above")).toBeNull();
  });

  /**
   * ★ 步 3：**「够不够一屏」读的是真实布局，不是 `scrollHeight`。**
   *
   * # 这一格为什么能红
   *
   * 造的正是用户报的那一屏：**`scrollHeight` 说"滚得动"，而屏幕上是半屏空的**。
   * 成因：没建卡的行是骨架占位，占位高是估值（`height-estimate.ts`），按**估值**计入 `scrollHeight`。
   * 旧判据 `scrollHeight - clientHeight > 1` 在第 1 截就成立 ⇒ 补批当场停手（只补 20 条）；
   * 新判据问的是「最后一张卡的底边到没到容器下沿」⇒ 一次同步调用的 8 截补满（160 条）。
   *
   * # 量的是条数，不是像素
   *
   * jsdom 没有布局引擎 ⇒ 这里的 rect 与 `scrollHeight` 全是**显式桩**。
   * 所以这一格断的是「判据读了哪一个数」，**不是**「真机上到底满没满屏」——
   * 后者要真渲染，登记在报告里那条诚实边界上。
   */
  it("★ 步 3：scrollHeight 说滚得动、但最后一张卡没够到下沿 ⇒ 照样补批", async () => {
    await spyRender();
    tm.onLine(mkContent("fillHead", 1, "fh-1")); // 首个 tab → active
    tm.onBatchStart();
    for (let s = 100; s < 800; s++) tm.onLine(mkContent("fillBody", s, `fb-${s}`)); // 后台收纳 700
    tm.onBatchEnd();
    const t = home(tm).store.tabs.get("fillBody")!;
    expect(t.window.pendingCount).toBe(700);

    // ① 视口：高 600，下沿在 600。
    t.streamEl.getBoundingClientRect = () =>
      ({ top: 0, bottom: 600, height: 600, left: 0, right: 900, width: 900 }) as DOMRect;
    // ② `scrollHeight` 被估值撑到 2000 ⇒ **旧判据在这里恒说"滚得动"**。
    Object.defineProperty(t.streamEl, "scrollHeight", { value: 2000, configurable: true });
    Object.defineProperty(t.streamEl, "clientHeight", { value: 600, configurable: true });
    // ③ 真实布局：最后一张卡的底边只到 120 —— 屏幕下面 480px 是空的。
    const card = document.createElement("div");
    card.getBoundingClientRect = () =>
      ({ top: 80, bottom: 120, height: 40, left: 0, right: 780, width: 780 }) as DOMRect;
    t.stream.contentElement.appendChild(card);

    tm.switchTo("fillBody"); // virgin ⇒ 同步物化，停手条件就是本格的被测对象
    expect(
      t.window.pendingCount,
      "读 scrollHeight 的话第 1 截就停手（余 680）；读真实布局才会补满一次同步调用的 8 截 × 20（余 540）",
    ).toBe(540);
  });

  /**
   * ★ 步 3 下半：**视口自己变大 ⇒ 重新补批。**
   *
   * `fillAbove` 挂在 scroll 事件上，而不可滚的元素**不产生 scroll 事件**
   * ⇒ 把窗口从半屏拉到全屏时，多出来那块空白之前没有任何入口去补。
   * 这一格量的是消费端那三道门（active / 账本非空 / 还没满屏）与「真会补」。
   * 观察端（RO 到底有没有观察 `scrollEl`）在 `stream-viewport-resize.vitest.ts`
   * —— 本文件把 `MessageStream` 整个 mock 掉了，**盖不住那一形**。
   */
  it("★ 步 3：视口变大 ⇒ 重新补批；非 active / 已满屏都不补", async () => {
    await spyRender();
    tm.onLine(mkContent("rzHead", 1, "rh-1")); // active
    tm.onBatchStart();
    for (let s = 100; s < 500; s++) tm.onLine(mkContent("rzBody", s, `rb-${s}`)); // 后台 400
    tm.onBatchEnd();
    const t = home(tm).store.tabs.get("rzBody")!;
    const fire = (): void => t.stream.onViewportResize?.();
    expect(t.stream.onViewportResize, "宿主必须挂上这个消费端，否则观察了也没人管").toBeTypeOf(
      "function",
    );

    // ① 非 active ⇒ 一条都不补（后台 tab 的 0×0 → 真实尺寸那一跳不是"用户拉窗口"）。
    const before = t.window.pendingCount;
    expect(before, "前置：要有账才谈得上补").toBe(400);
    fire();
    expect(t.window.pendingCount, "非 active 不许补").toBe(before);

    // ⚠ 直接置活跃，**不走 `switchTo`** —— 那条路自带 virgin 物化 + R-2 踢链，
    //   会把账先清空，剩下的两格就都成了空真。
    home(tm).store.activeId = "rzBody";
    const pending = t.window.pendingCount;

    // ② 已经满屏（最后一张卡的底边到了下沿）⇒ 不补。
    t.streamEl.getBoundingClientRect = () =>
      ({ top: 0, bottom: 600, height: 600, left: 0, right: 900, width: 900 }) as DOMRect;
    const card = document.createElement("div");
    let cardBottom = 600;
    card.getBoundingClientRect = () =>
      ({ top: 0, bottom: cardBottom, height: cardBottom, left: 0, right: 780, width: 780 }) as DOMRect;
    t.stream.contentElement.appendChild(card);
    fire();
    expect(t.window.pendingCount, "已满屏还补 = 每次 RO 都白干一轮").toBe(pending);

    // ③ 窗口拉高（卡还是那么高，下面空出来一块）⇒ 补。
    cardBottom = 120;
    fire();
    expect(t.window.pendingCount, "视口变大之后没有任何东西去补那块空白").toBeLessThan(pending);
  });

  // === v2.22.2:同 sid kind 冲突消解(bg-spare 谎报父 sid) ===

  it("kind 升格:bg 骨架先到,interactive 宣告后到 → 升格,位置不动(标题里的 ⚙ 由那台随名字一起改)", () => {
    // 场景还原(用户截图):bg-spare 的宣告先到,父会话被建成后台;interactive 宣告后到必须升格纠正。
    // 原先升格还会把它摘下来按宿主重新挂树;树删了 ⇒ 位置与 kind 无关、不动。
    tm.createSkeletonTab("excel", "/proj/research", LOCAL, false);
    tm.createSkeletonTab("parent", "/proj/research", LOCAL, true); // 谎报形态先到
    tm.createSkeletonTab("fork-empty", "/proj/research", LOCAL, true); // 空克隆
    expect(home(tm).store.orderedIds).toEqual(["excel", "parent", "fork-empty"]);
    expect(home(tm).store.tabs.get("parent")!.background).toBe(true);

    tm.createSkeletonTab("parent", "/proj/research", LOCAL, false); // 真身宣告后到
    const p = home(tm).store.tabs.get("parent")!;
    expect(p.background).toBe(false);
    expect(home(tm).store.orderedIds).toEqual(["excel", "parent", "fork-empty"]);
  });

  it("kind 不降格:interactive tab 后到 bg 宣告(spare 谎报)保持交互形态", () => {
    tm.createSkeletonTab("host2", "/proj/x", LOCAL, false);
    tm.createSkeletonTab("host2", "/proj/x", LOCAL, true);
    const t = home(tm).store.tabs.get("host2")!;
    expect(t.background).toBe(false);
    expect(t.title).not.toContain("⚙");
  });

  it("F40a meta 记录批期被消费不进账本", () => {
    tm.onLine(mkContent("act5", 1, "w-1")); // active
    tm.onBatchStart();
    tm.onLine({
      session_id: "meta-bg",
      cwd: "/p",
      path: "/p/meta-bg.jsonl",
      seq: 60,
      record: { t: "title", text: "标题" } as never,
    } as never);
    const t = home(tm).store.tabs.get("meta-bg")!;
    expect(t.window.pendingCount).toBe(0); // consumed,不收纳
    expect(t.window.floorSeq).toBeNull();
  });
});


describe("「tab 集合变了」那一格也跟着状态变（会话头 · 终端页 · 需手动订它）", () => {
  it("★ 当前会话 运行中 → 空闲（数量没变、用量没变）⇒ 订阅者照样收到一次（推来的脸帧末合批）；同一状态再来不收", async () => {
    document.body.innerHTML = "";
    const barEl = document.createElement("div");
    const streamRootEl = document.createElement("div");
    document.body.append(barEl, streamRootEl);
    const seen: number[] = [];
    const tm = owned(announced(new TabManager(barEl, streamRootEl, (s) => seen.push(s.total))));
    tm.ensureTab("st1", "/home/u", "p", LOCAL);
    tm.ensureTab("st2", "/home/u", "p", LOCAL);
    tm.onFace("st1", liveFace("working"));
    await frame();
    const before = seen.length;
    tm.onFace("st1", liveFace("idle"));
    await frame();
    expect(seen.length, "运行中 → 空闲，订阅者没收到（会话头停在「运行中」）").toBe(before + 1);
    tm.onFace("st1", liveFace("idle"));
    await frame();
    expect(seen.length, "同一状态再来不该通知").toBe(before + 1);
  });
});
