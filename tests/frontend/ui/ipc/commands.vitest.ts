/**
 * 命令名钉死：Rust 侧 `#[tauri::command]` 集 ↔ `invoke_handler` 注册表 ↔
 * 包装层（键名 **与** 它传给 `invoke` 的字面量）↔ 全仓 TS 字面量调用点，两向相等。
 *
 * 名字错了是运行时必错（`invoke` 直接 reject），与有没有人用返回值无关 ⇒ 每个命令都钉。
 * 返回类型只在 TS 侧真消费字段时才生成 ⇒ 按需。
 *
 * 裸 `invoke` 只在包装层（文件末尾〔C4a〕那一组）；动态命令名不许有（`DYNAMIC_ONLY` 恒空）。
 */
import { describe, it, expect, vi, beforeEach, beforeAll } from "vitest";
import { owned } from "../../../test-support/owned-tab-manager.ts";
import { announced, goldenFace } from "../../../test-support/session-faces";
import { readFileSync } from "node:fs";
import { resolve, sep } from "node:path";
import ts from "typescript";

// ── 文件末尾那一组是**行为**判据，要驱动真的 `views/history.ts`。
//    mock 骨架照 `views/history-actions.vitest.ts`（路径多一层 `../`）。
//    ⚠ 这几条 mock 是**文件级**的，但本文件其余判据全是「读源码文本 + 数命令名」，
//      一条都不经过被 mock 的那几个模块 ⇒ 它们的读数一格不动（入场/交回各打过一次全量）。
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    onmessage: ((v: unknown) => void) | null = null;
  },
}));
vi.mock("../../../../src/frontend/ui/features/sessions/record/views/session-viewer", () => ({
  SessionViewer: class {
    element = document.createElement("div");
    constructor(_c: () => void) {}
    load(): void {}
    dispose(): void {}
  },
}));
vi.mock("../../../../src/frontend/ui/keybindings/registry", () => ({
  dispatcher: { pushOverlay: vi.fn(), popOverlay: vi.fn() },
}));
vi.mock("../../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn() }));

// ── 文件末尾再有一组行为判据，驱动**真的 `TabManager`**。
//    `tabs.ts` 的模块图很重（stream / cards / 渲染族），这几条 mock 是**为了让它能在
//    jsdom 里实例化**，形状照 `tests/frontend/ui/tabs-rig-mocks.ts`（那边路径少一层 `../`）。
//    ⚠ 与上面那组同一条纪律：本文件其余判据一条都不经过被 mock 的这几个模块
//      （它们全是「读源码文本 + 数命令名」），入场/交回各打一次全量核过读数。
vi.mock("../../../../src/frontend/ui/features/sessions/record/stream", () => ({
  MessageStream: class {
    contentElement = document.createElement("div");
    park(): void {}
    constructor(_root: HTMLElement) {}
    insertNode(): void {}
    batchInsert(fn: () => void): void {
      fn();
    }
    scrollToBottom(): void {}
    dispose(): void {}
  },
}));
vi.mock("../../../../src/frontend/ui/features/sessions/record/record-timeline", () => ({
  RecordTimeline: class {
    constructor(_s: unknown) {}
    insert(): void {}
    removeByElement(): void {}
    dispose(): void {}
    get size(): number {
      return 0;
    }
    get maxSeq(): number {
      return Number.NEGATIVE_INFINITY;
    }
  },
}));
vi.mock("../../../../src/frontend/ui/features/sessions/record/render-stream-record", () => ({
  routeMeta: vi.fn(() => "content"),
  markCardId: vi.fn(),
  renderContentRecord: vi.fn(),
}));
vi.mock("../../../../src/frontend/ui/features/sessions/record/cards", () => ({
  reconcilePendingToolResults: vi.fn(() => []),
}));
vi.mock("../../../../src/frontend/ui/features/sessions/record/cards/subagent", () => ({ isAgentTool: () => false }));
vi.mock("../../../../src/frontend/ui/features/sessions/record/tasks-panel", () => ({ fetchSessionTasks: vi.fn().mockResolvedValue([]) }));
vi.mock("../../../../src/frontend/ui/behavior", () => ({
  getBehavior: () => ({ resumeCommand: "" }),
}));

import { REPO_ROOT } from "../../../test-support/repo-root";
import { stripComments } from "../../../test-support/strip-comments";
import { filePaths } from "../../../test-support/production-sources";
import { commands } from "../../../../src/frontend/ui/ipc/commands";
import { invoke } from "@tauri-apps/api/core";
import { HistoryView } from "../../../../src/frontend/ui/features/sessions/history/views/history";
import { TabManager } from "../../../../src/frontend/ui/features/sessions/tabs";
import type { TabSessionActions } from "../../../../src/frontend/ui/features/sessions/tab-session-actions";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
import { chanArgsJson, historyCalls, isChanCall, launchRenderShim, withAccountReads, withHistoryReads } from "../../../test-support/chan-fake";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { nonEmpty } from "../../../test-support/non-empty.ts";

/**
 * Rust 有、但 TS 侧**静态**看不见的命令：空集，每个命令都静态可见。
 *
 * 留着这个空数组钉「不许出现动态命名调用」：哪天有人写了 `invoke(someVar, …)`，`rustOnly` 会非空、这条红。
 */
const DYNAMIC_ONLY: string[] = [];

const WRAPPER_FILE = "src/frontend/ui/ipc/commands.ts";

// 命令名不再钉条数：Rust 侧「声明 == 注册」、包装层「键 == Rust 集」、TS 字面量「== Rust 集」都是两向集合相等，
// 加/删一条命令时三处跟着现打，不用回来改数（原先三个手抄的数，每路合并都要对一次）。

/**
 * `dir`（仓根相对）下某种后缀的文件，连生成物一起：绝对路径、分隔符一律 `/`（下游拿正斜杠字面量认路，
 * 也拿 `f.slice(REPO_ROOT.length + 1)` 取仓根相对路径 —— `split(sep).join("/")` 长度不变）。
 */
function walk(dir: string, ext: string): string[] {
  return filePaths(dir, { ext, generated: true }).map((f) => resolve(REPO_ROOT, f).split(sep).join("/"));
}

/**
 * Rust 侧命令集：**递归全仓 + 剥注释**后，取每个 `#[tauri::command…]` 之后的第一个 `fn` 名。
 *
 * - 属性写成带参形式 `#[tauri::command(rename_all = "snake_case")]`（Tauri 2 的正式功能）
 *   也要认——Phase D 审计变异 M4 实测：只认裸形式时守卫**假红**，且诊断说反了
 *   （报「注册了却找不到声明」，其实声明就在那儿）。
 * - 窗口从 400 收到 **120**：实测属性到 fn 名的最大真实距离是 **65**，
 *   给「孤儿属性抓到下一个 fn 名」留了空间。120 仍有近 2 倍余量。
 */
function rustCommands(): Set<string> {
  const out = new Set<string>();
  // monitor 链的通信层 crate 住 `src/comms/inward/`。
  for (const f of [
    ...walk("src/frontend/shell/src", ".rs"),
    ...walk("src/comms/inward", ".rs"),
  ]) {
    const code = stripComments(readFileSync(f, "utf8"), "rust");
    for (const m of code.matchAll(/#\[tauri::command\b[^\]]*\]/g)) {
      const tail = code.slice(m.index, m.index + 120);
      const fn = /\bfn\s+([a-z_0-9]+)/.exec(tail);
      if (fn) out.add(fn[1]);
    }
  }
  return out;
}

/**
 * `invoke_handler(tauri::generate_handler![…])` 里注册的名字（去 module 前缀）。
 *
 * **不许用行锚**：Phase D 审计变异 M3/M3b 实测，两个注册项写在同一行、或最后一项漏尾逗号，
 * `cargo fmt --check` 都是 **rc=0**（rustfmt **不进** `generate_handler!` 的内容，
 * 我专门跑了 `cargo fmt` 看 diff——一字未动），而带行锚的守卫会**假红**并报
 * 「声明了却没注册」。注释已剥 ⇒ body 里只剩注册项，按逗号切就够。
 */
function registeredCommands(): Set<string> {
  const code = stripComments(readFileSync(resolve(REPO_ROOT, "src/frontend/shell/src/lib.rs"), "utf8"), "rust");
  const handlers = [...code.matchAll(/generate_handler!\[/g)];
  expect(handlers, "`generate_handler![` 不是恰好一处——守卫只会守住其中一半").toHaveLength(1);
  const start = handlers[0].index;
  const end = code.indexOf("])", start);
  expect(end, "找不到 generate_handler! 的收尾 `])`").toBeGreaterThan(start);
  const body = code.slice(start + "generate_handler![".length, end);
  return new Set(
    [...body.matchAll(/([a-z_0-9:]+)\s*,?/g)]
      .map((m) => m[1].split("::").pop() as string)
      .filter((s) => s.length > 0),
  );
}

/**
 * TS 侧**字面量**命令名（剥注释后）。动态名看不见，由 `DYNAMIC_ONLY` 恒空兜住。
 *
 * `(?<![A-Za-z0-9_$])` 防的是 `myinvoke("x")` / `this.invoke("x")` 被误当 Tauri 的 `invoke`
 * （本仓的 `mockInvoke` 等靠大写 I 逃过，但那是运气）。泛型参数放宽成 `[\s\S]{0,200}?`，
 * 因为 `invoke<Array<{ f: (x: number) => void }>>("x")` 这种含 `(` 的泛型会让旧正则整条漏掉
 * ——方向是**假绿**（本仓今天 0 处，但别把免疫建立在「今天没人这么写」上）。
 */
function tsLiteralCommands(): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const f of walk("src", ".ts")) {
    if (f.includes(".test.") || f.includes(".vitest.")) continue;
    const code = stripComments(readFileSync(f, "utf8"), "ts");
    for (const m of code.matchAll(
      /(?<![A-Za-z0-9_$])invoke\s*(?:<[\s\S]{0,200}?>)?\s*\(\s*["'`]([A-Za-z_][A-Za-z0-9_]*)["'`]/g,
    )) {
      const arr = out.get(m[1]) ?? [];
      arr.push(f.slice(REPO_ROOT.length + 1));
      out.set(m[1], arr);
    }
  }
  return out;
}

/**
 * 把包装层拆成「键名 → 该条目的源码文本」。
 *
 * 按**行首的键**切分而不是按逗号，因为 C04d 的带参条目会被 prettier 折成多行
 * （`invoke<Record<string, number>>` 里也有逗号）。
 */
function wrapperEntries(): Map<string, string> {
  const src = stripComments(readFileSync(resolve(REPO_ROOT, WRAPPER_FILE), "utf8"), "ts");
  const objStart = src.indexOf("export const commands = {");
  expect(objStart, "包装层里找不到 `export const commands = {`——守卫失效了").toBeGreaterThan(-1);
  const objEnd = src.indexOf("} as const;", objStart);
  expect(objEnd, "包装层里找不到 `} as const;`").toBeGreaterThan(objStart);
  const body = src.slice(objStart, objEnd);

  const keys = [...body.matchAll(/^\s{2}([a-z_0-9]+)\s*:/gm)];
  const out = new Map<string, string>();
  keys.forEach((m, idx) => {
    const from = m.index as number;
    const to = idx + 1 < keys.length ? (keys[idx + 1].index as number) : body.length;
    out.set(m[1], body.slice(from, to));
  });
  return out;
}

describe("C04a 命令名钉死", () => {
  it("Rust 侧「声明 = 注册」（两向集合相等）", () => {
    const declared = rustCommands();
    const registered = registeredCommands();

    // 反向自检：真扫到了东西（不是空集在空转）
    nonEmpty(declared);
    nonEmpty(registered);

    const onlyDeclared = [...declared].filter((c) => !registered.has(c)).sort();
    const onlyRegistered = [...registered].filter((c) => !declared.has(c)).sort();
    expect(onlyDeclared, "这些命令声明了却没注册 ⇒ 前端调不到").toEqual([]);
    expect(onlyRegistered, "这些注册了却找不到声明 ⇒ 注册表里有死名字").toEqual([]);
  });

  it("包装层：键名 ⊆ Rust 集，**且每个条目的键名 == 它传给 invoke 的字面量**", () => {
    const rust = rustCommands();
    const entries = wrapperEntries();
    const keys = Object.keys(commands);

    // 反向自检：包装层非空，且文本解析出来的条目与运行时的键**逐个一致**
    nonEmpty(keys);
    expect([...entries.keys()].sort(), "文本解析出的条目与运行时的键不一致——解析器坏了").toEqual(
      [...keys].sort(),
    );

    const bogus = keys.filter((c) => !rust.has(c));
    expect(bogus, "包装层里这些键名 Rust 侧不存在 ⇒ 运行时必错").toEqual([]);

    // **本条是 Phase D 审计的阻塞项**：键不动、只把字面量抄成另一个真实存在的命令时，
    // `tsc` 0 错、其余守卫全绿，而运行时会调错命令（实测反例：字面量抄成另一条返回 `()` 的命令，
    // 它返回 `Result<(), String>` ⇒ 设置面板拿到 null 后 render 直接崩）。
    for (const [key, text] of entries) {
      const literals = [
        ...text.matchAll(
          /(?<![A-Za-z0-9_$])invoke\s*(?:<[\s\S]{0,200}?>)?\s*\(\s*["'`]([A-Za-z_][A-Za-z0-9_]*)["'`]/g,
        ),
      ].map((m) => m[1]);
      expect(literals, `包装层条目 ${key} 应当恰好调一个字面量命令名`).toEqual([key]);
    }

    // 反向：每一条 Rust 命令都有包装层条目（迁移已收口；新加的命令不进包装层 ⇒ 红）。
    const unwrapped = [...rust].filter((c) => !keys.includes(c)).sort();
    expect(unwrapped, "这些 Rust 命令在包装层里没有条目 ⇒ 界面只能裸 invoke 它们").toEqual([]);
  });

  it("★ 数据位置那几行由本机后端 `data-report` 答：壳没有 `get_data_paths`，包装层也没有", () => {
    expect(rustCommands().has("get_data_paths")).toBe(false);
    expect(Object.keys(commands)).not.toContain("get_data_paths");
  });

  it("TS 侧字面量命令名 ⊆ Rust 集，动态名盲区逐字钉死（合起来就是两向相等）", () => {
    const rust = rustCommands();
    const used = tsLiteralCommands();

    const bogus = [...used.entries()]
      .filter(([c]) => !rust.has(c))
      .map(([c, files]) => `${c} @ ${files.join(", ")}`);
    expect(bogus, "这些命令名 Rust 侧不存在 ⇒ invoke 会被 reject").toEqual([]);

    // 命令全部静态可见（`DYNAMIC_ONLY` 为空）⇒ 上面「⊆ Rust」与下面「Rust 里看不见的 == DYNAMIC_ONLY」合起来就是两向相等；
    // 扫描面缩了（walk 少扫几个目录）⇒ 下面那条当场红。
    nonEmpty(used);

    // **不断言反向**（Rust ⊆ TS），但把盲区本身钉死：动态名集变了必须红一次。
    const rustOnly = [...rust].filter((c) => !used.has(c)).sort();
    expect(rustOnly, "TS 静态看不见的命令集变了——要么新增了动态名调用，要么扫描器瞎了").toEqual(
      [...DYNAMIC_ONLY].sort(),
    );
  });
});

// ═════════════════════════════════════════════════════════════════════════════
// 本机恢复的主路把「要哪个号」「放在哪」都交给本机后端（行为，驱动真的 `HistoryView` / `TabManager`）
// ═════════════════════════════════════════════════════════════════════════════
//
// 判号 · 放在哪住本机后端（跟随 ＝ 这条会话上次的号 → 这台的默认号；放在哪照这台的设置）；人没动过菜单 ⇒ 请求里不带那两格，界面不记 pin。
describe("本机恢复的主路：人没动过 ⇒ 不带号 · 不带放在哪，界面一条 pin 都不写（驱动真的 HistoryView / TabManager）", () => {
  const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;

  /** 历史页的一行（`history-list` 成品那一形，本机、已结束、能恢复）。 */
  function row(): Record<string, unknown> {
    return {
      agent: "claude", agentTag: null, sessionId: "s1", origin: "<local>", projectDir: "pd", projectPath: "/p", projectName: "P", group: "claude:/p",
      aiTitle: "T", firstUserExcerpt: "x", title: "T", label: "T", untitled: false, startedAt: 1, updatedAt: 1, at: 1,
      jsonlPath: "/p/s1.jsonl", messageCountApprox: 1, isBg: false, starred: false, customTitle: null, hidden: null,
      can: { resume: "yes", accounts: true, fork: true, delete: "yes" }, reveal: true, deleteAsk: "核心·删除正文",
    };
  }

  /** 开一行的 ⋯ 菜单、点 `label` 那一条，然后把异步链排空。 */
  async function clickRowAction(label: string): Promise<void> {
    const view = new HistoryView();
    (view as unknown as { menu(r: unknown, at: { x: number; y: number }): void }).menu(row(), { x: 5, y: 5 });
    const items = [...document.querySelectorAll<HTMLButtonElement>("[role^=menuitem]")];
    const btn = items.find((b) => b.textContent === label);
    expect(btn, `菜单里没有「${label}」—— 实得 ${JSON.stringify(items.map((b) => b.textContent))}`).toBeTruthy();
    btn!.click();
    await new Promise((r) => setTimeout(r, 0));
    await new Promise((r) => setTimeout(r, 0));
  }

  /** 建一个本机归档 tab，然后走 tab 栏那条 resume 主路。 */
  async function resumeLocalTab(sid: string): Promise<void> {
    document.body.replaceChildren();
    const bar = document.createElement("div");
    const root = document.createElement("div");
    document.body.append(bar, root);
    const tm = owned(announced(new TabManager(bar, root)));
    const t = tm.ensureTab(sid, "/home/u/p", `/p/${sid}.jsonl`, LOCAL);
    t.agent = "claude"; // 会话事实到了（是哪一家由后端说）
    tm.onFace(sid, goldenFace("ended"));
    await (tm as unknown as { actions: TabSessionActions }).actions.resume(sid);
    await new Promise((r) => setTimeout(r, 0));
  }

  /** 发出去的每一问 `session-open`（请求体）。 */
  function opens(): Array<Record<string, unknown>> {
    return invokeMock.mock.calls.filter(([cmd, args]) => isChanCall(cmd, args, "session-open")).map(([, args]) => chanArgsJson(args) as Record<string, unknown>);
  }

  /** 往历史注解里写「上次用的号」的那一发（今天一发都不该有）。 */
  function pinWrites(): Array<Record<string, unknown>> {
    return historyCalls(invokeMock.mock.calls, "update_history_metadata").filter(
      (a) => (a.patch as Record<string, unknown> | undefined)?.lastAccount !== undefined,
    );
  }

  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(withHistoryReads(withAccountReads(launchRenderShim(() => Promise.resolve(undefined)))));
    document.body.replaceChildren();
    document.querySelectorAll("[role=menu]").forEach((n) => n.remove());
  });

  // 起新会话不在这里：它走 `session-open {what: new}` 那一个请求（框里的号是点名的那一个，见 `new-session.vitest.ts`）。
  it("★ 历史页恢复 · tab 栏恢复：各恰好一问 `session-open`，不带号、不带放在哪，界面一条 pin 都不写", async () => {
    await clickRowAction(copyText("history.row.resume"));
    await resumeLocalTab("t1");
    expect(opens()).toEqual([
      { what: { kind: "resume", sid: "s1" }, local: true },
      { what: { kind: "resume", sid: "t1" }, local: true },
    ]);
    expect(pinWrites(), "界面又在替那台记「上次用的号」—— 那台看见会话起来时自己记").toEqual([]);
  });
});

// ══════════════════════════════════════════════════════════════════════════
// **`origin` 去 `null` 化 —— 入方向那一半的机检形态**
//
// `§8` 给步 2 的独立验证逐字是「**`tsc` 就能验**」。这一节把那句话从「今天跑了一趟
// `tsc` 没红」变成一条**站着的判据** —— 两者的差别是：`tsc` 只在有人真写下 `null`
// 那一刻才响，而下面这两条在**类型本身重新装得下 `null`** 的那一刻就响。
//
// 🔴 **两条，而且刻意异源** —— 少任何一条，另一条都能被静默绕过：
//
// | 条 | 人群从哪来 | 谁写的 | 它一个人守不住什么 |
// |---|---|---|---|
// | ① 参数面 | `src/frontend/ui/ipc/commands.ts` 里每一处 `origin` 参数的**类型文本** | 加命令的那个人 | 有人往 Rust `cmd_wire::Machine` 里加回 `Unspecified` 变体 ⇒ 生成物变回 `null \| string` ⇒ 那 8 处写着 `Machine` 的参数**一个字不改**就又装得下 `null`，而本条照绿 |
// | ② 生成物面 | `src/frontend/ui/generated/Machine.ts` 的**正文** | `ts-rs` 从 Rust 的 `cmd_wire::Machine` 生成 | 有人手写一处 `origin: string \| null` ⇒ 生成物一个字不动，而本条照绿 |
//
// ⚠ **它们买不到**：① 换个名字传同一件事（`host: string | null`）——
//   词是 `origin`，改名就出人群；② **出方向**那一半（`JsonlRecord` 一族仍是可缺省的 `origin`，缺省 = 本机）——
//   那几份住 `src/frontend/shell/src/{ui_contract,history,search}.rs` 与 `lib.rs`，
//   当时没改。**别把这一节读成「全仓没有 `null` 了」。**
// ══════════════════════════════════════════════════════════════════════════


/**
 * 从一段包装层文本里摘出每一处 `origin` 参数：`{ optional, type }`。
 *
 * ⚠ 刻意只认 `origin` 这个**完整的词**（`\b`）：`originLabel` 不算。
 * ⚠ 类型文本取到第一个 `;` / `,` / `)` / `}` / 换行 为止 —— 跨行的类型它看不见，
 *   而那一档由下面那条阳性对照兜着（它证明识别器认得出三种「装得下 null」的写法）。
 */
function originParamsIn(chunk: string): Array<{ optional: boolean; type: string }> {
  const out: Array<{ optional: boolean; type: string }> = [];
  for (const m of chunk.matchAll(/\borigin(\??)\s*:\s*([^;,)\n}]+)/g)) {
    out.push({ optional: m[1] === "?", type: m[2].trim() });
  }
  return out;
}

/** 这一处 `origin` 参数**装得下**「没说」吗（`null` / `undefined` / 可选）。 */
function admitsNothingSaid(p: { optional: boolean; type: string }): boolean {
  return p.optional || /\b(null|undefined)\b/.test(p.type);
}

describe("：origin 去 null 化（入方向）", () => {
  it("★★ ① 参数面：包装层里的 origin 参数**零处**装得下「没说」", () => {
    const entries = wrapperEntries();
    const found: Array<{ cmd: string; optional: boolean; type: string }> = [];
    for (const [cmd, chunk] of entries) {
      for (const p of originParamsIn(chunk)) found.push({ cmd, ...p });
    }
    // 反空真①：正控 —— 已知带 origin 的那条命令必须被认出来。塌成 0（切分器坏了 / 包装层搬家）
    // 与「全都合规」在终端上一模一样；条数不钉（原先钉的那个数每加一条带 origin 的命令就要回来改）。
    expect(
      found.some((f) => f.cmd === "backend_status"),
      `\`backend_status\` 的 origin 参数没被认出来（现打 ${found.length} 处）—— \`wrapperEntries()\` 的切分口径变了，下面那条会拿空集比出绿`,
    ).toBe(true);
    // ★ 有牙的那条。
    const offenders = found.filter(admitsNothingSaid);
    expect(
      offenders.map((o) => `${o.cmd}: origin${o.optional ? "?" : ""}: ${o.type}`),
      "这几处 origin 参数**在类型上装得下「没说」**：\n" +
        "「`origin` 去 `null` 化 —— 本机也带 origin」\n" +
        '⇒ 本机是一个**具名**的 origin（逐字 `LOCAL` = `"<local>"`），\n' +
        "   `INVARIANTS §40` 逐字「本地 ＝ 不走 ssh 的远端」。\n" +
        "⇒ 出路是把那一处改成 `Machine`（生成物），调用点送那台的机器名（本机送 `LOCAL`），\n" +
        "   **不是**把这条判据放宽。`§8` 还逐字警告过「2 在 5 之前（否则 `call` 的\n" +
        "   第一个参数还得容忍 `null`）」—— 放宽这一条就是把那件事又还回去。",
    ).toEqual([]);
  });

  it("★ ① 的阳性对照：识别器认得出三种「装得下没说」的写法，也认得出两种干净写法", () => {
    // 人群为零违例的日子里，这一条才是上面那格真正跑过的东西。
    for (const bad of [
      "  x: (args: { origin: string | null }) => 0,",
      "  y: (args: { origin?: string }) => 0,",
      "  z: (args: { origin: string | undefined }) => 0,",
    ]) {
      const ps = originParamsIn(bad);
      expect(ps.length, `识别器在 ${bad} 里一处 origin 参数都没摘到`).toBe(1);
      expect(ps.some(admitsNothingSaid), `识别器没认出 ${bad} 装得下「没说」`).toBe(true);
    }
    for (const good of [
      "  a: (args: { origin: Machine }) => 0,",
      "  b: (args: { origin: string; kill: boolean }) => 0,",
    ]) {
      const ps = originParamsIn(good);
      expect(ps.length, `识别器在 ${good} 里一处 origin 参数都没摘到`).toBe(1);
      expect(ps.some(admitsNothingSaid), `干净写法 ${good} 被判成违例 —— 假红比不查更坏`).toBe(
        false,
      );
    }
    // 匹配单位不许比事实小：`originLabel` 不是 `origin`。
    expect(originParamsIn("  c: (args: { originLabel: string | null }) => 0,")).toEqual([]);
  });

  it("★★ ② 生成物面：`Machine.ts` 的正文是 `string`，**装不下** `null`", () => {
    const gen = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/generated/Machine.ts"), "utf8");
    // 抽取器自检：真读到了那份生成物（不是空文件、不是指错了地方）。
    expect(gen, "读进来的不是 ts-rs 的生成物 —— 路径指错了地方").toContain(
      "generated by [ts-rs]",
    );
    const code = stripComments(gen, "ts");
    const decl = code.match(/export type Machine\s*=\s*([^;]+);/);
    expect(
      decl,
      "`Machine.ts` 里找不到 `export type Machine = …;` —— 生成物的形状变了",
    ).not.toBeNull();
    // ★ 有牙的那条：**恒等**，不是「不含 null」。
    //   写成 `.not.toContain("null")` 的话，`string | undefined` 或
    //   `string | Record<string, never>` 之类照样过 —— 那正是本仓治的「判据比事实松」。
    expect(
      (decl as RegExpMatchArray)[1].trim(),
      "`Machine` 的生成物正文不是 `string`。\n" +
        "🔴 带 `null` 的形状是 `Unspecified(())` 那个变体的线上形状，\n" +
        " 那个变体已**退役**（处置与理由逐条写在\n" +
        "   `src/common/cmd-wire/src/machine.rs` 头注里）。\n" +
        "⇒ 这一行变回带 `null` 的形状，只有一个原因：**Rust 那侧把变体加回去了**。\n" +
        "   那时全仓 8 处写着 `origin: Machine` 的参数会**一个字不改**地又装得下 `null`，\n" +
        "   而上面那条参数面判据照绿 —— 本条就是为这一形立的。",
    ).toBe("string");
  });

  it("界面接口：`ipc/origin` 转出生成物的 `Machine` 与 `LOCAL`", () => {
    // 值：本机那台逐字 `"<local>"`（线上字面量写死，不从代码里取）。
    expect(LOCAL, "`ipc/origin` 转出的 `LOCAL` 不是本机那台的机器键").toBe("<local>");
    // 家：类型与值都从生成物来（Rust `cmd_wire::machine` 一处生成），界面不另抄。
    const src = stripComments(
      readFileSync(resolve(REPO_ROOT, "src/frontend/ui/ipc/origin.ts"), "utf8"),
      "ts",
    );
    expect(src, "`Machine` 不是从生成物 `generated/Machine` 取的").toMatch(
      /import type \{ Machine \} from "\.\.\/generated\/Machine";/,
    );
    expect(src, "`LOCAL` 不是从生成物 `generated/judgment-rules` 取的").toMatch(
      /import \{ LOCAL \} from "\.\.\/generated\/judgment-rules";/,
    );
    expect(src, "`ipc/origin.ts` 里又手写了一份 `\"<local>\"`").not.toContain('"<local>"');
  });
});

// ══════════════════════════════════════════════════════════════════════════
/**
 * 〔的 TS 那一半〕**TS 侧没有一处 origin 装得下 `null`。**
 *
 * # 它治什么
 *
 * 步 2 之前 TS 侧「本机」有两种写法在同一张类型里并存：`null`（tab / 设置共用 store / 分叉流…）
 * 与 `"<local>"`（今天的 `LOCAL`）。两者之间靠散在各处的「缺省补本机」/
 * `origin === null` / `origin ? … : …` 互相翻译 —— 基线上现打 **37 处** `origin…: … null`
 * （手写 36 ＋ 生成物 1）。`§8` 逐字「⚠ 2 在 5 之前（否则 `call` 的第一个参数还得容忍 `null`）」。
 *
 * `commands.vitest.ts` 那一节（「origin 去 null 化（入方向）」）只管**包装层的参数**；本条管**全部 TS**
 * （含 `src/frontend/ui/generated/`）：字段 · 参数 · 变量 · 函数返回 · `new Set<…>` / `new Map<…>` 的元素类型。
 *
 * # 口径：量的是**声明**，不是文本
 *
 * 用 TypeScript 自己的解析器（`ts.createSourceFile`）走语法树，不用正则：`{ origin: x }`（对象字面量的值）
 * 与 `{ origin: string | null }`（类型）在文本上长得一样，只有语法树分得开。
 * 人群 = 名字里带 `origin`（大小写不敏感，`original…` 除外）、**带类型标注**的声明；
 * 违例 = 那段类型里出现 `null` 字面量类型。
 *
 * # 判据（零命中带正控）
 *
 * 1. 违例集合 == [`PENDING`]（两向）—— 待办表今天为空（生成物那一处已改 `string`）；
 * 2. 识别器阳性对照五形 ＋ 阴性对照三形（`originalType` 不算、值不算、干净类型不算）；
 * 3. 真语料锚点：`Tab.origin`（`tab-model.ts`）与 `isLocalOrigin` 的返回（`ipc/origin.ts`）
 *    必须在人群里 —— 证明扫的是真树。
 *
 * # 买不到（写死，别读宽）
 *
 * - `origin?: string`（可选 = 缺省）**不在违例里**：线上那几形（`HistoryRow` / `JsonlLinePayload` / `MergedRow` …）
 *   今天 origin 一律必填（本机逐字 `<local>`），可选那一形由生成物与 tsc 管，
 *   不归本条。
 * - 换个名字装同一件事（`host: string | null`）—— 词是 `origin`，改名就出人群。
 * - 账号面的缓存键 `"__local__"` 已退役（C4b 按裁「合」），判据住本文件下一节（「本机只有一个表示」）。
 */

/**
 * 还装得下 `null` 的那几处 —— `(仓相对路径 → 为什么今天还在、什么时候能摘)`。**不是豁免清单**：
 * 它与盘上的违例两向相等，修好了不摘 ⇒ 红；新长一处 ⇒ 红。
 */
const PENDING: Record<string, string> = {
  // 空表 —— 判据照旧两向相等：新长一处装得下 null 的 origin ⇒ 红。
};


interface Decl {
  /** `文件::宿主.名字`（宿主 = 外层接口 / 类 / 类型别名 / 函数名；顶层是 `<top>`）。 */
  key: string;
  /** 类型标注的原文。 */
  type: string;
  /** 类型里有没有 `null` 字面量类型。 */
  nullable: boolean;
}

const isOriginName = (name: string): boolean => /origin/i.test(name) && !/^original/i.test(name);

function containsNull(node: ts.Node): boolean {
  if (node.kind === ts.SyntaxKind.NullKeyword) return true;
  if (ts.isLiteralTypeNode(node) && node.literal.kind === ts.SyntaxKind.NullKeyword) return true;
  return ts.forEachChild(node, (c) => (containsNull(c) ? true : undefined)) ?? false;
}

function nameOf(n: ts.Node | undefined): string | null {
  if (!n) return null;
  if (ts.isIdentifier(n) || ts.isPrivateIdentifier(n) || ts.isStringLiteral(n)) return n.text;
  return null;
}

/**
 * 外层宿主的名字（给键用，免得同名字段在不同接口里撞成一个）：最近一层**有名字的**接口 / 类 / 类型别名 / 函数 / 方法。
 * 不沿父指针往上找，而是 [`originDecls`] 往下走时随身带着（建树不挂父指针：挂父指针的建树慢两倍多，
 * 全前端 TS 这样建一遍在负载 70 以上带覆盖率撞过 30 s）。`host` 是**这个节点之外**最近的那一层，与原先从 `node.parent` 起找同义。
 */
function hostAfter(node: ts.Node, host: string): string {
  if (
    ts.isInterfaceDeclaration(node) ||
    ts.isClassDeclaration(node) ||
    ts.isTypeAliasDeclaration(node) ||
    ts.isFunctionDeclaration(node) ||
    ts.isMethodDeclaration(node) ||
    ts.isMethodSignature(node)
  ) {
    return nameOf(node.name) ?? host;
  }
  return host;
}

/** 一份 TS 源码里「名字带 origin、带类型标注」的全部声明。 */
function originDecls(rel: string, src: string): Decl[] {
  // 不解析 JSDoc：下面只经 `forEachChild` 往下走，它本来就不进 JSDoc 节点 ⇒ 读数不变；这个仓注释很重，跳过它建树省两三成。
  const sf = ts.createSourceFile(
    rel,
    src,
    { languageVersion: ts.ScriptTarget.Latest, jsDocParsingMode: ts.JSDocParsingMode.ParseNone },
    false,
    ts.ScriptKind.TS,
  );
  const out: Decl[] = [];
  let host = "<top>";
  const push = (name: string, type: ts.Node): void => {
    out.push({
      key: `${rel}::${host}.${name}`,
      type: type.getText(sf),
      nullable: containsNull(type),
    });
  };
  const visit = (node: ts.Node): void => {
    // 字段 / 参数 / 变量 / 类属性：名字带 origin 且有类型标注。
    if (
      (ts.isPropertySignature(node) ||
        ts.isPropertyDeclaration(node) ||
        ts.isParameter(node) ||
        ts.isVariableDeclaration(node)) &&
      node.type
    ) {
      const name = nameOf(node.name);
      if (name && isOriginName(name)) push(name, node.type);
    }
    // 函数 / 方法的返回类型：函数名**以 origin 收尾**（`isLocalOrigin`）才是「回一个 origin」；
    // `findHostByOrigin` / `resolveRemoteConfigByOrigin` 是「按 origin 找别的东西」，回的不是 origin。
    if (
      (ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isMethodSignature(node)) &&
      node.type
    ) {
      const name = nameOf(node.name);
      if (name && /origins?$/i.test(name) && !/byorigins?$/i.test(name)) push(`${name}()`, node.type);
    }
    // 函数类型别名 `type X = (origin: …) => …` 的参数已由 isParameter 覆盖。
    // `const origins = new Set<…>()` / `new Map<…>()`：元素类型写在类型实参上，不在标注里。
    if (ts.isVariableDeclaration(node) && !node.type && node.initializer) {
      const name = nameOf(node.name);
      const init = node.initializer;
      if (name && isOriginName(name) && ts.isNewExpression(init) && init.typeArguments) {
        for (const ta of init.typeArguments) push(`${name}<>`, ta);
      }
    }
    const outer = host;
    host = hostAfter(node, outer);
    ts.forEachChild(node, visit);
    host = outer;
  };
  visit(sf);
  return out;
}

/** 全部前端 TS（含生成物）。复用本文件的 `walk`（**不另起一个遍历**：`scanning-guard-registry` 的棘轮数着
 *  「做目录遍历的测试文件」，另起一份就多一个）；两个 Rust 工程住 `src/` 下，里面没有前端 TS，照样排掉。 */
let originCorpusMemo: Decl[] | null = null;
function originCorpus(): Decl[] {
  // 解析全树要几秒；本节四条共用一份（每条各解析一遍在负载高时会撞 vitest 的 5 秒上限）。
  if (originCorpusMemo) return originCorpusMemo;
  const all: Decl[] = [];
  for (const f of walk("src", ".ts")) {
    const rel = f.slice(REPO_ROOT.length + 1);
    if (rel.startsWith("src/frontend/shell/") || rel.startsWith("src/backend/")) continue;
    // 名字不带 origin 的声明不进人群 ⇒ 正文里一个 `origin` 都没有的文件不必解析（负载下全树解析会超时）。
    const src = readFileSync(f, "utf8");
    if (!/origin/i.test(src)) continue;
    all.push(...originDecls(rel, src));
  }
  originCorpusMemo = all;
  return all;
}

describe("〔C4a〕TS 侧 origin 去 null（全 TS ＋ 生成物）", () => {
  // 全前端 TS 建一遍树是本组唯一的重活：在这里做一次（原先落在第一条用例里，负载 70 带覆盖率时那一条读过 27 s）。
  beforeAll(() => {
    originCorpus();
  });

  it("★★ 装得下 `null` 的 origin 声明 == 登记的待办（两向；〔C4b〕待办表今天为空）", () => {
    const found = originCorpus()
      .filter((d) => d.nullable)
      .map((d) => d.key)
      .sort();
    expect(
      found,
      "这几处 origin 在类型上装得下 `null`：\n" +
        "本机是一个**具名**的 origin（`LOCAL` = `\"<local>\"`，只住 `cmd-wire`，界面从生成物拿）；\n" +
        "「是不是本机」只经 `src/frontend/ui/ipc/origin.ts` 判（`isLocalOrigin` / `isRemoteOrigin`），\n" +
        "⇒ 出路是把那一处改成 `Machine`，**不是**把它登记进 PENDING。",
    ).toEqual(Object.keys(PENDING).sort());
  });

  it("★ 真语料锚点：两处已知声明在人群里，而且都不装 null", () => {
    const all = originCorpus();
    const tab = all.find((d) => d.key === "src/frontend/ui/features/sessions/tab-model.ts::Tab.origin");
    expect(tab, "`Tab.origin` 不在人群里 —— 识别器没扫到真树").toBeDefined();
    expect(tab?.nullable).toBe(false);
    const cur = all.find((d) => d.key === "src/frontend/ui/ipc/origin.ts::<top>.isLocalOrigin()");
    expect(cur, "`isLocalOrigin()` 的返回类型不在人群里 —— 返回类型那一支在空转").toBeDefined();
    expect(cur?.nullable).toBe(false);
  });

  it("★ 识别器阳性对照五形 ＋ 阴性对照三形", () => {
    // 反例：「按 origin 找别的东西」回 `X | null` 是合法的（找不到），不是 origin 装 null。
    expect(
      originDecls("probe.ts", "function findHostByOrigin(o: Machine): Host | null { return null; }").filter(
        (d) => d.nullable,
      ),
      "`…ByOrigin()` 回的不是 origin，被当成 origin 判了",
    ).toEqual([]);
    const bad = [
      "interface A { origin: string | null }",
      "function f(origin: string | null): void {}",
      "class C { private wantedOrigin: string | null = null; }",
      "export function pickRemoteOrigin(): string | null { return null; }",
      "const origins = new Set<string | null>();",
    ];
    for (const src of bad) {
      const ds = originDecls("probe.ts", src);
      nonEmpty(ds);
      expect(ds.some((d) => d.nullable), `识别器没认出 ${src} 装得下 null`).toBe(true);
    }
    const good = [
      "interface B { originalType: string | null }", // 不是 origin
      "const x = { origin: null };", // 值，不是类型
      "interface D { origin: Machine; remote: string | null }", // 干净；`remote` 不在人群
    ];
    for (const src of good) {
      expect(
        originDecls("probe.ts", src).filter((d) => d.nullable),
        `干净写法 ${src} 被判成违例 —— 假红比不查更坏`,
      ).toEqual([]);
    }
  });
});

// ══════════════════════════════════════════════════════════════════════════
// **本机只有一个表示** —— `"__local__"` 零命中带正控
//
// TS 侧本机只有 `LOCAL`（`"<local>"`，出自 `cmd-wire` 的生成物 `generated/judgment-rules.ts`，经 `ipc/origin.ts` 转出）。C4a 那时唯一的例外是
// `accounts.ts` 自己那个同名的 `"__local__"`（账号缓存键 ＋ 本机 `AccountsState.origin`）。它的来历：
// 账号面本机 / 远端各走一条命令，本机那条的结果需要一个缓存键，而那时本机还没有具名的 origin。
// （账号面本机与远端同一条路、一个 Machine 类型）之下它装的就是「哪台机器」本身 ⇒ 合。
// 钉的是「合并之前别顺手改」—— 合并就是它要等的那一次设计变更，它随之改成下面这两条的 Rust 那一侧。
//
// 判据（按 TS 语法树认**字符串字面量**，注释与模板里的字不算 —— 注释里讲历史是正当的）：
// 1. `"__local__"` 字面量在全部前端 TS（含生成物）里**零命中**；
// 2. `"<local>"` 字面量所在的文件 == `{ src/frontend/ui/generated/judgment-rules.ts }`（**正控 ＋ 唯一家**：同一识别器在真树上认得出本机那个值，
//    而且它只有一个家 —— 哪个调用点自己再写一遍 `"<local>"` 也红）；
// 3. 识别器阳性 / 阴性对照。
// ══════════════════════════════════════════════════════════════════════════

/** 一段 TS 里值恰为 `want` 的字符串字面量（`"…"` / `'…'` / 无插值模板）处数 —— 按语法树认，注释不算。 */
function stringLiteralHits(rel: string, src: string, want: string): number {
  const sf = ts.createSourceFile(rel, src, ts.ScriptTarget.Latest, false, ts.ScriptKind.TS);
  let n = 0;
  const visit = (node: ts.Node): void => {
    if ((ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) && node.text === want) n += 1;
    ts.forEachChild(node, visit);
  };
  visit(sf);
  return n;
}

/** 全部前端 TS（含生成物）里，值恰为 `want` 的字符串字面量落在哪几份文件。复用本文件的 `walk`。 */
function filesWithLiteral(want: string): string[] {
  const out: string[] = [];
  for (const f of walk("src", ".ts")) {
    const rel = f.slice(REPO_ROOT.length + 1);
    if (rel.startsWith("src/frontend/shell/") || rel.startsWith("src/backend/")) continue;
    const src = readFileSync(f, "utf8");
    // 字面量命中必含这个子串：先按子串筛，只对含它的那几份做词法扫描（负载下整树词法扫描会超时）。
    if (!src.includes(want)) continue;
    if (stringLiteralHits(rel, src, want) > 0) out.push(rel);
  }
  return out.sort();
}

describe("〔C4b〕本机只有一个表示（`\"__local__\"` 退役）", () => {
  it("★★ `\"__local__\"` 字面量零命中；`\"<local>\"` 字面量恰好住一个家（正控）", () => {
    expect(
      filesWithLiteral("__local__"),
      "本机的第二种写法又长出来了 —— 本机只有 `LOCAL`（经 `ipc/origin.ts` 导），账号缓存键也用它",
    ).toEqual([]);
    expect(
      filesWithLiteral(LOCAL),
      "本机 origin 的字面量不止一个家（或识别器在真树上瞎了）—— 调用点一律导 `LOCAL`，不许再写一遍",
    ).toEqual(["src/frontend/ui/generated/judgment-rules.ts"]);
  });

  it("★ 识别器阳性三形 ＋ 阴性两形", () => {
    for (const src of ['const a = "__local__";', "const a = '__local__';", "const a = `__local__`;"]) {
      expect(stringLiteralHits("probe.ts", src, "__local__"), `认不出 ${src}`).toBe(1);
    }
    for (const src of ['// 旧写法 "__local__"', 'const a = "__local__x";']) {
      expect(stringLiteralHits("probe.ts", src, "__local__"), `误认 ${src}`).toBe(0);
    }
  });
});

// ══════════════════════════════════════════════════════════════════════════
// **裸 `invoke` 只在包装层** —— 零命中带正控
//
// 基线 `d7fcd6d8` 现打：`commands.ts` 之外还有 **16 处**裸 `invoke`（`tab-session-actions.ts` 11 ·
// `accounts.ts` 5），它们调的命令里有 10 条根本不在包装层 ⇒ 名字 / 实参形状 / 返回类型三样都没人钉。
// 已把它们收进来，本节钉住「不许再长出来」。与 `generated-boundary-guard.vitest.ts` 那条
// 「直接 import invoke 的生产文件恰好 1 个」**异源**：那条量 `import` 语句，本条量**调用点**
// （命名空间导入 `import * as core` 之后 `core.invoke(` 那一形 import 那条看不见，本条的第三格补上）。
// ══════════════════════════════════════════════════════════════════════════

/** 一段（已剥注释的）TS 里直呼 `invoke(` 的处数。前面是标识符字符或 `.` 的不算（`myinvoke(` / `this.invoke(`）。 */
function bareInvokeSites(code: string): number {
  return [...code.matchAll(/(?<![A-Za-z0-9_$.])invoke\s*(?:<[\s\S]{0,200}?>)?\s*\(/g)].length;
}

describe("〔C4a〕裸 invoke 只在包装层", () => {
  it("★★ 全仓生产 TS 里直呼 invoke 的文件 == { 包装层 }，且包装层里的处数 == 条目数（正控）", () => {
    const perFile = new Map<string, number>();
    for (const f of walk("src", ".ts")) {
      if (f.includes(".test.") || f.includes(".vitest.")) continue;
      const n = bareInvokeSites(stripComments(readFileSync(f, "utf8"), "ts"));
      if (n > 0) perFile.set(f.slice(REPO_ROOT.length + 1), n);
    }
    expect(
      [...perFile.keys()].sort(),
      "包装层之外又有人直呼 `invoke` 了 —— 那等于两条路并存：名字 / 实参 / 返回类型三样没人钉。\n" +
        "出路：在 `src/frontend/ui/ipc/commands.ts` 加一个条目（键名 == 命令名 == 字面量），调用点改 `commands.x(…)`。",
    ).toEqual([WRAPPER_FILE]);
    // 正控：同一个识别器在包装层上数得出每个条目那一处（塌成 0 ⇒ 上面那条是拿空集比出的绿）。
    expect(perFile.get(WRAPPER_FILE), "识别器在包装层上数出的处数 != 条目数").toBe(
      Object.keys(commands).length,
    );
  });

  it("★ 没有绕开 `invoke` 这个名字的第二条路（命名空间导入 / 全局注入对象）", () => {
    const offenders: string[] = [];
    for (const f of walk("src", ".ts")) {
      if (f.includes(".test.") || f.includes(".vitest.")) continue;
      const code = stripComments(readFileSync(f, "utf8"), "ts");
      if (/import\s*\*\s*as\s+\w+\s+from\s*["']@tauri-apps\/api\/core["']/.test(code)) offenders.push(`${f} · import *`);
      if (/__TAURI(?:_INTERNALS)?__/.test(code)) offenders.push(`${f} · __TAURI__`);
    }
    expect(offenders).toEqual([]);
  });

  it("★ 识别器阳性三形 ＋ 阴性三形", () => {
    expect(bareInvokeSites('await invoke("x");')).toBe(1);
    expect(bareInvokeSites('invoke<Record<string, number>>("x", a);')).toBe(1);
    expect(bareInvokeSites("invoke(cmd, args);"), "动态命令名也是直呼").toBe(1);
    expect(bareInvokeSites("invokeLaunchOrCopyFallback(origin, cmd);")).toBe(0);
    expect(bareInvokeSites("this.invoke(x); myinvoke(y);")).toBe(0);
    expect(bareInvokeSites("commands.invoke_thing();")).toBe(0);
  });
});

/** 一段（已剥注释的）TS 里引的 Tauri 插件与 `api/path`（`import … from` · `export … from` · `import("…")` · `require("…")` 都算）。 */
function tauriPluginImports(code: string): string[] {
  return [
    ...code.matchAll(/(?:\bfrom\s*|\b(?:import|require)\s*\(\s*)["'](@tauri-apps\/(?:plugin-[\w-]+|api\/path))["']/g),
  ].map((m) => m[1]);
}

describe("Tauri 插件与 api/path 只在包装层", () => {
  it("★★ 全仓生产 TS 里引 `@tauri-apps/plugin-*` · `@tauri-apps/api/path` 的文件 == { 包装层 }，且不引 opener", () => {
    const perFile = new Map<string, string[]>();
    for (const f of walk("src", ".ts")) {
      if (f.includes(".test.") || f.includes(".vitest.")) continue;
      const hits = tauriPluginImports(stripComments(readFileSync(f, "utf8"), "ts"));
      if (hits.length > 0) perFile.set(f.slice(REPO_ROOT.length + 1), hits);
    }
    expect(
      [...perFile.keys()].sort(),
      "包装层之外又有人直接引 Tauri 插件了 —— 这台电脑上的系统窗口与路径只经 `ipc/commands.ts` 转出；\n" +
        "用系统程序打开 / 在文件夹中显示走壳命令 `commands.os_open`（`reveal-in-folder.ts`）；看那台上的文件走文件窗口（`file-window.ts::openFileWindow`）。",
    ).toEqual([WRAPPER_FILE]);
    expect(perFile.get(WRAPPER_FILE)?.sort()).toEqual(["@tauri-apps/api/path", "@tauri-apps/plugin-dialog"]);
  });

  it("★ 识别器阳性五形 ＋ 阴性两形", () => {
    expect(tauriPluginImports('const m = await import("@tauri-apps/plugin-opener");')).toEqual(["@tauri-apps/plugin-opener"]);
    expect(tauriPluginImports("const p = require('@tauri-apps/api/path');")).toEqual(["@tauri-apps/api/path"]);
    expect(tauriPluginImports('import { open } from "@tauri-apps/plugin-dialog";')).toEqual(["@tauri-apps/plugin-dialog"]);
    expect(tauriPluginImports("export { homeDir } from '@tauri-apps/api/path';")).toEqual(["@tauri-apps/api/path"]);
    expect(tauriPluginImports('import { openUrl } from "@tauri-apps/plugin-opener";')).toEqual(["@tauri-apps/plugin-opener"]);
    expect(tauriPluginImports('import { invoke } from "@tauri-apps/api/core";')).toEqual([]);
    expect(tauriPluginImports('const s = "@tauri-apps/plugin-opener";')).toEqual([]);
  });
});
