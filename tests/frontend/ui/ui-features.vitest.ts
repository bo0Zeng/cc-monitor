/**
 * **界面登记处**：一个功能在界面上挂什么，只登在它自己文件夹里的四份字面量里，
 * 汇总处照四张表拼、不点名功能。
 *
 * - `features/<f>/index.ts` ⇒ `UiFeature { name, head, actions }`（栏顶入口 · 快捷键动作；每扇窗都读）；
 * - `features/<f>/settings-hook.ts` ⇒ `UiSettings`（设置窗：机器页的块 · 「这台上的 cc-monitor」的行 · 目的地锚点）；
 * - `features/<f>/mount.ts` ⇒ `UiMount`（主窗口接线：主区那个功能登 `body`，别的登 `mount`）；
 * - `features/<f>/port.ts` ⇒ `UiPorts`（功能之间要对方的口：主窗 · 设置窗 · 查看窗起步时装上）。
 *
 * 判的三样：① 四份登记文件只有 import 与一个 `export const` 字面量（值只许字符串 · 标识符 · 标识符的数组；`name` 必须有、
 *   == 文件夹名、不许写成简写）；
 * ② 四张汇总表的名字各不重、照登记处的先后（`registeredFeatures()`）、== 盘上有那份登记文件的功能文件夹（两向），后三张 ⊆ 第一张；
 * ③ 栏顶入口清单 · 快捷键表 · 快捷键总览的先后照手写金样（搬进登记处不许改先后）；读格名 `cell` 只在 `pickCell`（照编译器解出的那一格认）。
 * 四个汇总处对功能文件零 import 在 `public-no-feature.vitest.ts` 判（汇总处是公共件）。
 */
import { readFileSync } from "node:fs";
import { relative, resolve, sep } from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { registeredFeatures } from "../../test-support/feature-of.ts";
import { filePaths } from "../../test-support/production-sources.ts";
import { REPO_ROOT } from "../../test-support/repo-root.ts";

const UI = "src/frontend/ui";
const FEATURES_DIR = `${UI}/features`;

/** 一个功能在界面上的四份登记文件 → 那张汇总表。 */
const KINDS = {
  "index.ts": { table: "index.ts", name: "UI_FEATURES" },
  "settings-hook.ts": { table: "settings-hooks.ts", name: "SETTINGS_HOOKS" },
  "mount.ts": { table: "mounts.ts", name: "MOUNTS" },
  "port.ts": { table: "ports.ts", name: "PORTS" },
} as const;
type Kind = keyof typeof KINDS;


const read = (rel: string): string => readFileSync(resolve(REPO_ROOT, rel), "utf8");

/** 一份登记文件写的不是「import ＋ 一个 export const 字面量」⇒ 说哪里不对；对 ⇒ 空表。 */
function literalFaults(src: string, folder: string): string[] {
  const sf = ts.createSourceFile("x.ts", src, ts.ScriptTarget.Latest, true);
  const out: string[] = [];
  const consts = sf.statements.filter((s) => !ts.isImportDeclaration(s));
  if (consts.length !== 1) out.push(`除 import 外应恰一条语句，有 ${consts.length} 条`);
  for (const s of consts) {
    const decl = ts.isVariableStatement(s) && s.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword) && s.declarationList.flags & ts.NodeFlags.Const ? s.declarationList.declarations : null;
    if (!decl || decl.length !== 1) {
      out.push(`不是一个 export const：${s.getText(sf).slice(0, 60)}`);
      continue;
    }
    const init = decl[0].initializer;
    if (!init || !ts.isObjectLiteralExpression(init)) {
      out.push("初值不是对象字面量");
      continue;
    }
    let named = false;
    for (const p of init.properties) {
      // 简写 `{ k }` 的值就是标识符 k；`name` 简写认不出是不是文件夹名 ⇒ 红。
      if (ts.isShorthandPropertyAssignment(p)) {
        if (p.name.text === "name") {
          named = true;
          out.push(`name 不许写成简写（认不出是不是 "${folder}"）`);
        }
        continue;
      }
      if (!ts.isPropertyAssignment(p)) {
        out.push(`属性写法不许：${p.getText(sf).slice(0, 60)}`);
        continue;
      }
      // 键只许标识符：带引号 · 计算出来的键，`holdersOf` 与人都认不准是哪个键。
      if (!ts.isIdentifier(p.name)) {
        out.push(`键只许标识符：${p.name.getText(sf).slice(0, 60)}`);
        continue;
      }
      const key = p.name.text;
      const v = p.initializer;
      if (key === "name") {
        named = true;
        if (!ts.isStringLiteral(v) || v.text !== folder) out.push(`name 应是 "${folder}"`);
        continue;
      }
      const ok = ts.isIdentifier(v) || (ts.isArrayLiteralExpression(v) && v.elements.every((e) => ts.isIdentifier(e)));
      if (!ok) out.push(`${key} 的值只许标识符或标识符的数组：${v.getText(sf).slice(0, 60)}`);
    }
    if (!named) out.push(`没写 name（应是 "${folder}"）`);
  }
  return out;
}

/** 几份 mount 登记（功能文件夹 → 原文）里登了 `key`（`body` · `agents`）的功能，照给的先后。 */
function holdersOf(mounts: readonly (readonly [string, string])[], key: string): string[] {
  const has = (src: string): boolean => {
    let hit = false;
    const visit = (n: ts.Node): void => {
      if (ts.isObjectLiteralExpression(n)) hit ||= n.properties.some((p) => p.name !== undefined && ts.isIdentifier(p.name) && p.name.text === key);
      ts.forEachChild(n, visit);
    };
    visit(ts.createSourceFile("x.ts", src, ts.ScriptTarget.Latest, true));
    return hit;
  };
  return mounts.filter(([, src]) => has(src)).map(([f]) => f);
}

/** 汇总表那一份：数组里一个个标识符照 import 认回功能文件夹名（`./plan` · `./plan/mount`）。 */
function tableNames(src: string): string[] {
  const sf = ts.createSourceFile("x.ts", src, ts.ScriptTarget.Latest, true);
  const from = new Map<string, string>();
  for (const s of sf.statements) {
    if (!ts.isImportDeclaration(s) || !ts.isStringLiteral(s.moduleSpecifier)) continue;
    const folder = s.moduleSpecifier.text.replace(/^\.\//, "").split("/")[0];
    const b = s.importClause?.namedBindings;
    if (b && ts.isNamedImports(b)) for (const e of b.elements) from.set(e.name.text, folder);
  }
  const arr: string[] = [];
  const visit = (n: ts.Node): void => {
    if (ts.isArrayLiteralExpression(n)) for (const e of n.elements) if (ts.isIdentifier(e)) arr.push(from.get(e.text) ?? `?${e.text}`);
    ts.forEachChild(n, visit);
  };
  visit(sf);
  return arr;
}

/** 盘上有某种登记文件的功能文件夹：照登记处的先后，不在登记处的排在最后（汇总表登不了它 ⇒ 两边对不上、红）。 */
function foldersWith(kind: Kind): string[] {
  const order = registeredFeatures();
  const have = new Set(filePaths(FEATURES_DIR, { ext: ".ts" }).filter((f) => f.endsWith(`/${kind}`) && f.split("/").length === FEATURES_DIR.split("/").length + 2).map((f) => f.split("/").at(-2)!));
  return [...order.filter((f) => have.has(f)), ...[...have].filter((f) => !order.includes(f)).sort()];
}

describe("界面登记处", () => {
  it("★ 四份登记文件都只是 import ＋ 一个字面量（登记处只登记）", () => {
    const files = filePaths(FEATURES_DIR, { ext: ".ts" }).filter((f) => (Object.keys(KINDS) as string[]).includes(f.split("/").at(-1)!) && f.split("/").length === FEATURES_DIR.split("/").length + 2);
    expect(files.length, "一份登记文件都没有").toBeGreaterThan(0);
    const bad = files.flatMap((f) => literalFaults(read(f), f.split("/").at(-2)!).map((w) => `${f}：${w}`));
    expect(bad).toEqual([]);
  });

  it("🔴 正控：函数体 · 调用 · 名字不对都认得出", () => {
    expect(literalFaults('import { a } from "./a";\nexport const feature = { name: "plan", head: a };', "plan")).toEqual([]);
    expect(literalFaults('export const feature = { name: "plan", mount: (h) => h.go() };', "plan")).toHaveLength(1);
    expect(literalFaults('export const feature = { name: "plan", head: [mk()] };', "plan")).toHaveLength(1);
    expect(literalFaults('export const feature = { name: "bus" };', "plan")).toHaveLength(1);
    expect(literalFaults('export const feature = { name: "plan" };\nconst x = 1;', "plan")).not.toEqual([]);
  });

  it("🔴 正控：`name` 写成简写 · 没写 `name` 都认得出；别的键简写算标识符", () => {
    expect(literalFaults('import { name } from "./x";\nexport const feature = { name };', "plan")).toHaveLength(1);
    expect(literalFaults('import { head } from "./x";\nexport const feature = { head };', "plan")).toHaveLength(1);
    expect(literalFaults('import { head } from "./x";\nexport const feature = { name: "plan", head };', "plan")).toEqual([]);
    // 带引号 · 计算出来的键：「谁登了这个键」只认标识符键，这两种会绕过它 ⇒ 字面量这一关就红
    expect(literalFaults('export const mount = { name: "plan", "body": b };', "plan")).toHaveLength(1);
    expect(literalFaults('export const mount = { name: "plan", ["body"]: b };', "plan")).toHaveLength(1);
  });

  it("🔴 正控：两个功能都登 body ⇒ 认出两个", () => {
    const mounts: [string, string][] = [
      ["sessions", 'export const mount = { name: "sessions", body: a };'],
      ["plan", 'export const mount = { name: "plan", body: b };'],
      ["bus", 'export const mount = { name: "bus", mount: c };'],
    ];
    expect(holdersOf(mounts, "body")).toEqual(["sessions", "plan"]);
    expect(holdersOf(mounts, "agents")).toEqual([]);
  });

  for (const [kind, { table, name }] of Object.entries(KINDS) as [Kind, (typeof KINDS)[Kind]][]) {
    it(`★ ${name}（features/${table}）== 盘上有 ${kind} 的功能文件夹，照登记处的先后、不重`, () => {
      const got = tableNames(read(`${FEATURES_DIR}/${table}`));
      expect(got, `${name} 一行都没有`).not.toEqual([]);
      expect(got).toEqual(foldersWith(kind));
    });
  }

  it("★ 四张汇总表各导出那个名字，且与后端登记处（`registry/mod.rs`）的常量不重名（一个概念一个名字）", () => {
    const exported = (src: string): string[] => [...src.matchAll(/^export const (\w+)/gm)].map((m) => m[1]!);
    const backend = [...read("src/backend/stream/inbound/registry/mod.rs").matchAll(/^pub(?:\([\w:]+\))? (?:const|static) (\w+)/gm)].map((m) => m[1]!);
    expect(backend, "后端登记处一个常量都没读到 —— 下面恒绿").toContain("FEATURES");
    for (const { table, name } of Object.values(KINDS)) expect(exported(read(`${FEATURES_DIR}/${table}`)), table).toEqual([name]);
    expect(Object.values(KINDS).map((k) => k.name).filter((n) => backend.includes(n))).toEqual([]);
  });

  it("★ SETTINGS_HOOKS · MOUNTS · PORTS 登的功能都在 UI_FEATURES 里", () => {
    const all = new Set(tableNames(read(`${FEATURES_DIR}/index.ts`)));
    for (const t of ["settings-hooks.ts", "mounts.ts", "ports.ts"]) expect(tableNames(read(`${FEATURES_DIR}/${t}`)).filter((n) => !all.has(n))).toEqual([]);
  });

  it("★ 每个功能登的栏顶入口与快捷键动作，在栏顶入口清单 · 快捷键表里各恰出现一次（按名挑漏不了）", async () => {
    const { UI_FEATURES } = await import("../../../src/frontend/ui/features");
    const { HEAD_ENTRIES } = await import("../../../src/frontend/ui/global-dests");
    const { ACTIONS } = await import("../../../src/frontend/ui/keybindings/actions");
    const miss: string[] = [];
    for (const f of UI_FEATURES) {
      for (const h of f.head ?? []) if (HEAD_ENTRIES.filter((e) => e === h).length !== 1) miss.push(`${f.name} 栏顶 ${h.id}`);
      for (const a of f.actions ?? []) if (ACTIONS.filter((e) => e === a).length !== 1) miss.push(`${f.name} 快捷键 ${a.id}`);
    }
    expect(miss).toEqual([]);
    expect(UI_FEATURES.some((f) => (f.head ?? []).length > 0), "没有一个功能登了栏顶入口 —— 这一条在空集上绿").toBe(true);
  });

  it("★ 命令面板「打开」那一组：功能登的几条按功能名与格名接回原格，登了命令的功能一个不漏（金样手写）", () => {
    const main = read(`${UI}/main.ts`);
    const slots = [...main.matchAll(/id: "([a-z-]+)", group: "open"|commandsOf\("([a-z]+)"(?:, "([a-z]+)")?\)/g)].map((m) => m[1] ?? `<${m[2]}${m[3] ? `:${m[3]}` : ""}>`);
    // `<sessions>` 在头（会话行 · 当前会话那几条 · 新建会话 · 存好的几组 · 历史 · 终端名单）；`<sessions:views>` 是并排监控；`<accounts>` 在末（「账号…」那一组）。
    expect(slots).toEqual(["<sessions>", "<plan>", "<sessions:views>", "<bus>", "<screens>", "open-settings", "<machines>", "keys", "refresh", "<accounts>"]);
    const withCommands = filePaths(FEATURES_DIR, { ext: "-wiring.ts" }).filter((f) => /\b(?:host|shell)\.commands\(/.test(read(f))).map((f) => f.slice(FEATURES_DIR.length + 1).split("/")[0]).sort();
    expect([...new Set(slots.filter((s) => s.startsWith("<")).map((s) => s.slice(1, -1).split(":")[0]))].sort()).toEqual(withCommands);
  });

  it("★ 命令面板 sessions 那两格里「打开」的几条：登的先后与格照金样（会话那一大份在前，历史 · 终端名单跟着，并排监控在 views 格）", () => {
    const wiring = read(`${FEATURES_DIR}/sessions/sessions-wiring.ts`);
    // 源码先后：命令条目的 id（group: "open"）· 登命令那一下（`shell.commands(<名>)` 记成 `<名>`，带格名的记成 `@<格>`）。
    const seq = [...wiring.matchAll(/id: "([a-z-]+)",\s*group: "open"|shell\.commands\((\w+)\)|\], "([a-z]+)"\);/g)].map((m) => m[1] ?? (m[2] ? `<${m[2]}>` : `@${m[3]}`));
    expect(seq).toEqual(["new-session", "<buildCommands>", "open-history", "open-terminals", "open-grid", "@views"]);
  });

  it("★ 机器页「这台上的 cc-monitor」的行：登了 machineRows 的功能 == panel.ts 按名接回原格的（`rowsOf`），一个不漏", () => {
    const withRows = foldersWith("settings-hook.ts").filter((f) => /\bmachineRows:/.test(read(`${FEATURES_DIR}/${f}/settings-hook.ts`))).sort();
    const named = [...read(`${UI}/settings/panel.ts`).matchAll(/rowsOf\("([a-z]+)"\)/g)].map((m) => m[1]);
    expect(named, "先后照搬之前：计划的 pb 路径在前，状态行 · 上下文上限在后，「译成」最后").toEqual(["plan", "sessions", "translate"]);
    expect([...named].sort()).toEqual(withRows);
  });

  const diskMounts = (): [string, string][] => foldersWith("mount.ts").map((f) => [f, read(`${FEATURES_DIR}/${f}/mount.ts`)]);

  it("★ 主区恰一个功能登 body（主窗口先等它，再交各功能 mount）", () => {
    expect(holdersOf(diskMounts(), "body")).toEqual(["sessions"]);
  });

  it("★ 底部抽屉 agent 那一页恰一个功能登（主区建之前就要它）", () => {
    expect(holdersOf(diskMounts(), "agents")).toEqual(["sessions"]);
  });

  it("★ pickCell：照功能名 ＋ 格名挑，不给格名 ⇒ 无格段，同名几份登记照登的先后", async () => {
    const { pickCell } = await import("../../../src/frontend/ui/ui-feature");
    type Row = { id: number; cell?: "x" };
    const owners: { name: string; rows?: Row[] }[] = [
      { name: "a", rows: [{ id: 1 }, { id: 2, cell: "x" }] },
      { name: "b", rows: [{ id: 9 }] },
      { name: "a", rows: [{ id: 3 }, { id: 4, cell: "x" }, { id: 5, cell: undefined }] },
      { name: "c" },
    ];
    const ids = (name: string, cell?: "x"): number[] => pickCell(owners, (o) => o.rows, name, cell).map((r) => r.id);
    expect(ids("a")).toEqual([1, 3, 5]);
    expect(ids("a", "x")).toEqual([2, 4]);
    expect(ids("b", "x")).toEqual([]);
    expect(ids("c")).toEqual([]);
    expect(ids("nope")).toEqual([]);
  });

  it("★ 按「功能名 ＋ 格名」挑只一处：界面目录（连 features/）里读 `cell` 的只在 pickCell；跟格名无关的 `cell` 名单两向相等", () => {
    const files = filePaths(UI, { ext: ".ts" }).map((f) => resolve(REPO_ROOT, f));
    expect(files.length, "界面源码一份都没读到 —— 下面恒绿").toBeGreaterThan(300);
    const cfg = ts.readConfigFile(resolve(REPO_ROOT, "tsconfig.json"), ts.sys.readFile);
    const options = ts.parseJsonConfigFileContent(cfg.config, ts.sys, REPO_ROOT).options;
    const inUi = (f: string): boolean => f.startsWith(tsPath(resolve(REPO_ROOT, UI)) + "/");
    const { bad, other } = cellReads(ts.createProgram(files, options), inUi, REPO_ROOT, tsPath(resolve(REPO_ROOT, `${UI}/ui-feature.ts`)), OTHER_CELLS);
    expect(bad, "读格名写在了 pickCell 以外（或认不出读的是哪一格）").toEqual([]);
    expect([...new Set(other)].sort()).toEqual([...OTHER_CELLS].sort());
  });

  it("🔴 正控：点取 · 方括号取 · 解构 · 泛型 · 拿宽类型接住再读 · 别处同名的类型与 pickCell 都认得出；正主 pickCell 里的与名单里的放过", () => {
    const files: Record<string, string> = {
      "/probe/x.ts": `
        interface HeadEntry { id: string; cell?: "lead" }
        type NeedsCell = { label: string };
        export interface PanelPlan { cell: NeedsCell | null }
        declare const e: HeadEntry; declare const n: PanelPlan;
        export const a = e.cell;
        export const b = e["cell"];
        export const { cell: c } = e;
        export const g = <T extends { cell?: string }>(t: T) => t.cell;
        const w: { cell?: string } = e;
        export const d = w.cell;
        export const ok = n.cell;
        export function pickCell<T extends { cell?: string }>(xs: T[], cell?: string): T[] { return xs.filter((x) => x.cell === cell); }
        const k = "cell";
        export const h = [e[k], e["cell" as const], e[("cell")]];
        export const { ["cell"]: m } = e;
        let s: string | undefined; ({ cell: s } = e); ({ cell: s } = n);
        interface Spoof { cell?: string }
        const sp: Spoof = e;
        export const t = sp.cell;
      `,
      "/probe/ui-feature.ts": `export function pickCell<T extends { cell?: string }>(xs: T[], cell?: string): T[] { return xs.filter((x) => x.cell === cell); }`,
    };
    const options: ts.CompilerOptions = { target: ts.ScriptTarget.ES2020, lib: ["lib.es5.d.ts"], types: [], strict: true };
    const host = ts.createCompilerHost(options);
    const base = host.getSourceFile.bind(host);
    host.getSourceFile = (f, lang, onErr, create) => (f in files ? ts.createSourceFile(f, files[f], lang, true) : base(f, lang, onErr, create));
    const baseExists = host.fileExists.bind(host);
    host.fileExists = (f) => f in files || baseExists(f);
    const { bad, other } = cellReads(ts.createProgram(Object.keys(files), options, host), (f) => f in files, "/probe", "/probe/ui-feature.ts", ["x.ts#PanelPlan", "y.ts#Spoof"]);
    expect(bad.map((b) => b.split(" ")[0])).toEqual([
      "/probe/x.ts:6", "/probe/x.ts:7", "/probe/x.ts:8", "/probe/x.ts:9", "/probe/x.ts:11", "/probe/x.ts:13",
      "/probe/x.ts:15", "/probe/x.ts:15", "/probe/x.ts:15", "/probe/x.ts:16", "/probe/x.ts:17", "/probe/x.ts:20",
    ]);
    expect(other).toEqual(["x.ts#PanelPlan", "x.ts#PanelPlan"]);
  });

  it("★ 引到 pickCell · pickOn 的恰是登的那几处（调用 · 当值传 · 对象简写都算；拼「名:格」键自己挑的靠这一条兜，经动态 import() 拿到的认不出）", () => {
    const files = filePaths(UI, { ext: ".ts" }).map((f) => resolve(REPO_ROOT, f));
    const cfg = ts.readConfigFile(resolve(REPO_ROOT, "tsconfig.json"), ts.sys.readFile);
    const options = ts.parseJsonConfigFileContent(cfg.config, ts.sys, REPO_ROOT).options;
    const inUi = (f: string): boolean => f.startsWith(tsPath(resolve(REPO_ROOT, UI)) + "/");
    const sites = pickSites(ts.createProgram(files, options), inUi, resolve(REPO_ROOT, UI), tsPath(resolve(REPO_ROOT, `${UI}/ui-feature.ts`)));
    expect([...new Set(sites)].sort()).toEqual([...PICK_SITES].sort());
  });

  it("🔴 正控：别名引入 · 当值传 · 对象简写 · 两个名字都认得出；别处同名的 pickCell 不算", () => {
    const files: Record<string, string> = {
      "/probe/ui-feature.ts": `
        export function pickCell(xs: string[], cell?: string): string[] { return xs.filter((x) => x === cell); }
        export function pickOn(xs: string[], cell?: string): string[] { return pickCell(xs, cell); }
      `,
      "/probe/a.ts": `
        import { pickCell as pc, pickOn } from "./ui-feature";
        export const byKey = (xs: string[]) => pc(xs, "x");
        export const held = [pickOn];
        export const box = { pickOn };
        export function viaOn(xs: string[]) { return pickOn(xs); }
      `,
      "/probe/b.ts": `
        function pickCell(xs: string[]): string[] { return xs; }
        export const mine = pickCell(["a"]);
      `,
    };
    const options: ts.CompilerOptions = { target: ts.ScriptTarget.ES2020, lib: ["lib.es5.d.ts"], types: [], strict: true };
    const host = ts.createCompilerHost(options);
    const base = host.getSourceFile.bind(host);
    host.getSourceFile = (f, lang, onErr, create) => (f in files ? ts.createSourceFile(f, files[f], lang, true) : base(f, lang, onErr, create));
    const baseExists = host.fileExists.bind(host);
    host.fileExists = (f) => f in files || baseExists(f);
    const baseDir = host.directoryExists?.bind(host);
    host.directoryExists = (d) => d === "/probe" || (baseDir?.(d) ?? false);
    const sites = pickSites(ts.createProgram(Object.keys(files), options, host), (f) => f in files, "/probe", "/probe/ui-feature.ts");
    expect(sites.sort()).toEqual(["a.ts#box", "a.ts#byKey", "a.ts#held", "a.ts#viaOn", "ui-feature.ts#pickOn"]);
  });

  it("★ 栏顶入口清单 · 快捷键表的先后不因登记处改（金样手写）", async () => {
    const { HEAD_ENTRIES } = await import("../../../src/frontend/ui/global-dests");
    const { ACTIONS } = await import("../../../src/frontend/ui/keybindings/actions");
    expect(HEAD_ENTRIES.map((e) => e.id)).toEqual(["new", "sets", "history", "plan", "files", "settings", "grid", "terminals", "cc-bus", "screens"]);
    expect(ACTIONS.map((a) => a.id)).toEqual([
      "tab.next", "tab.prev", "tab.jump-1", "tab.jump-2", "tab.jump-3", "tab.jump-4", "tab.jump-5", "tab.jump-6", "tab.jump-7", "tab.jump-8", "tab.jump-9",
      "tab.close-archived", "tab.open-cwd", "tab.pop-out", "tab.context-menu", "asks.next", "manual.next", "session.find", "session.find-scope-user",
      "session.find-tools", "sessionHead.edit", "session.toggle-process", "session.prev-turn", "session.next-turn", "session.to-bottom", "composer.focus",
      "session.interrupt", "tabBar.move-up", "tabBar.move-down", "tabBar.leave-group", "tabBar.join-prev", "tabBar.rename", "tabBar.focus-cycle",
      "terminal.bring-front", "app.open-settings", "app.toggle-history", "app.toggle-plan", "app.new-session", "app.open-command-bar", "app.keys",
      "app.minimize", "app.toggle-fullscreen", "app.zoom-in", "app.zoom-out", "app.zoom-reset", "app.toggle-tab-bar", "app.open-cc-bus", "app.open-screens", "overlay.close",
      "app.undo", "behavior.toggle-auto-follow", "behavior.toggle-bring-monitor", "panel.toggle-tasks", "panel.toggle-agents", "panel.toggle-terminal",
    ]);
  });

  it("★ 快捷键总览的组与行：打开后画出来的先后照金样（功能登的行按格接回，公共的几行由总览摆）", async () => {
    const { KeysOverview } = await import("../../../src/frontend/ui/views/keys-overview");
    const { findAction } = await import("../../../src/frontend/ui/keybindings/actions");
    const { copyText } = await import("../../../src/frontend/ui/copy-table");
    // 一行写成文案键（`keys.row.*` · 组名）或动作 id（用动作名）。
    const text = (k: string): string => (k.startsWith("keys.") || k.startsWith("commandBar.") ? copyText(k) : findAction(k)!.label);
    const want: [string, string[]][] = [
      ["keys.group.between", ["keys.row.jump", "keys.row.nextPrev", "asks.next", "app.new-session", "app.open-command-bar"]],
      ["commandBar.group.current", [
        "session.find", "session.find-scope-user", "session.find-tools", "keys.row.turns", "session.to-bottom", "session.toggle-process", "keys.row.panels",
        "terminal.bring-front", "panel.toggle-terminal", "tab.open-cwd", "tab.pop-out", "tab.close-archived", "tab.context-menu",
      ]],
      ["keys.group.bar", ["tabBar.focus-cycle", "keys.row.move", "tabBar.leave-group", "tabBar.join-prev", "tabBar.rename"]],
      ["keys.group.app", ["app.toggle-history", "app.open-settings", "app.keys", "app.toggle-fullscreen", "app.minimize", "keys.row.zoom", "overlay.close", "app.undo"]],
      ["keys.group.unbound", ["behavior.toggle-auto-follow", "behavior.toggle-bring-monitor", "app.open-cc-bus", "app.open-screens", "app.toggle-tab-bar", "manual.next"]],
    ];
    const ko = new KeysOverview({ editKeys: () => {} });
    ko.open();
    try {
      const got: [string, string[]][] = [];
      const list = document.querySelector<HTMLElement>('[data-role="keys-row"]')!.parentElement!;
      for (const el of list.children) {
        if ((el as HTMLElement).dataset.role === "keys-row") got.at(-1)![1].push(el.firstElementChild!.textContent!);
        else got.push([el.textContent!, []]);
      }
      expect(got).toEqual(want.map(([g, rows]) => [text(g), rows.map(text)]));
      // 一个动作在总览里只出现一行（功能登的行与总览自己写的公共行不重）。
      const ids = [...list.querySelectorAll<HTMLElement>('[data-role="keys-row"]')].flatMap((r) => (r.dataset.actions ?? "").split(" "));
      expect(ids.length).toBeGreaterThan(30);
      expect(ids.filter((x, i) => ids.indexOf(x) !== i), "同一个动作在总览里出现了不止一行").toEqual([]);
    } finally {
      ko.toggle();
    }
  });
});

/**
 * 界面里跟格名无关、也叫 `cell` 的那几格，按声明它的那一处记（`<相对仓根的文件>#<接口 · 类 · 类型别名名>`）：
 * 需手动的格 · 计划页的格子 · 远端屏幕那一格 · 并排监控的格子 · DOM 的 `dataset.cell`（点取的写也算一处）。
 */
const OTHER_CELLS = [
  "node_modules/typescript/lib/lib.dom.d.ts#DOMStringMap",
  "src/frontend/ui/features/plan/views/plan-model.ts#OutlineRow",
  "src/frontend/ui/features/screens/screens-view.ts#ScreensView",
  "src/frontend/ui/features/sessions/asks/needs-book.ts#PlanNeedItem",
  "src/frontend/ui/features/sessions/asks/needs-panel.ts#PanelPlan",
  "src/frontend/ui/features/sessions/views/grid-monitor.ts#CellRefs",
  "src/frontend/ui/generated/plan/PlanNeed.ts#PlanNeed",
  "src/frontend/ui/generated/plan/PlanSessionBlock.ts#PlanSessionBlock",
  "src/frontend/ui/generated/sessions/NeedsItem.ts#NeedsItem",
];

/**
 * 引到 `pickCell` · `pickOn` 的那几处（`<相对界面目录的文件>#<所在的具名函数或变量>`）：直接调 `pickCell` 的栏顶 · 快捷键，
 * 经 `pickOn` 的总览 · 命令面板，与 `pickOn` 自己。名单的出处是图上 pickCell 那个模块的正文。
 */
const PICK_SITES = [
  "global-dests.ts#featureHead",
  "keybindings/actions.ts#featureActions",
  "views/keys-overview.ts#featureKeys",
  "main.ts#commandsOf",
  "ui-feature.ts#pickOn",
];

/** 换成编译器写 `sf.fileName` 的样子（正斜杠）再比：Windows 上 `resolve` 出来的是反斜杠，比不上就一处都不算在界面里。 */
function tsPath(p: string): string {
  return p.split(sep).join("/");
}

/**
 * 界面里引到 `pickHome` 顶层那两个函数（`pickCell` · `pickOn`）的每一处，照编译器解出的符号认（经别名引入的折回原符号；调用 · 当值传 · 对象简写都算，
 * 引入 · 转出那一行与声明本身不算），按所在的那个具名函数或变量记成 `<相对 root 的文件>#<名>`（不在任何具名的里 ⇒ 名字那一截空着）。
 * 认不出的：经动态 `import()` 拿到再取的。
 */
function pickSites(program: ts.Program, inScope: (file: string) => boolean, root: string, pickHome: string): string[] {
  const checker = program.getTypeChecker();
  const home = program.getSourceFile(pickHome);
  const targets = new Set<ts.Symbol>();
  home?.statements.forEach((s) => {
    if (ts.isFunctionDeclaration(s) && s.name && (s.name.text === "pickCell" || s.name.text === "pickOn")) {
      const sym = checker.getSymbolAtLocation(s.name);
      if (sym) targets.add(sym);
    }
  });
  if (targets.size !== 2) throw new Error(`${pickHome} 顶层的 pickCell · pickOn 没找齐（找到 ${targets.size} 个）—— 这一条判不出东西`);
  const out: string[] = [];
  for (const sf of program.getSourceFiles()) {
    if (!inScope(sf.fileName) || sf.isDeclarationFile) continue;
    const rel = relative(root, sf.fileName).split(sep).join("/");
    const visit = (n: ts.Node): void => {
      if (ts.isIdentifier(n) && !ts.isImportSpecifier(n.parent) && !ts.isExportSpecifier(n.parent) && !(ts.isFunctionDeclaration(n.parent) && n.parent.name === n)) {
        // 对象简写 `{ pickOn }`：名字处解出的是属性那个符号，取它的值那一个。
        let sym = ts.isShorthandPropertyAssignment(n.parent) && n.parent.name === n ? checker.getShorthandAssignmentValueSymbol(n.parent) : checker.getSymbolAtLocation(n);
        if (sym && sym.flags & ts.SymbolFlags.Alias) sym = checker.getAliasedSymbol(sym);
        if (sym && targets.has(sym)) {
          let name = "";
          for (let p: ts.Node | undefined = n.parent; p && !name; p = p.parent) {
            if ((ts.isVariableDeclaration(p) || ts.isFunctionDeclaration(p)) && p.name && ts.isIdentifier(p.name)) name = p.name.text;
          }
          out.push(`${rel}#${name}`);
        }
      }
      ts.forEachChild(n, visit);
    };
    visit(sf);
  }
  return out;
}

/** 一格声明在哪：`<相对 root 的文件>#<接口 · 类 · 类型别名名>`；匿名的（泛型约束 · 就地写的宽类型）⇒ 名字那一截空着。 */
function ownerOf(d: ts.Declaration, root: string): string {
  const file = relative(root, d.getSourceFile().fileName).split(sep).join("/");
  const p = d.parent;
  if ((ts.isInterfaceDeclaration(p) || ts.isClassDeclaration(p)) && p.name) return `${file}#${p.name.text}`;
  if (!ts.isTypeLiteralNode(p)) return `${file}#`;
  // 联合 · 交叉 · 括号里的那一份字面量也算那个别名的（生成的 `type NeedsItem = { kind: "session" … } | { kind: "plan" … }`）。
  let up: ts.Node = p.parent;
  while (ts.isUnionTypeNode(up) || ts.isIntersectionTypeNode(up) || ts.isParenthesizedTypeNode(up)) up = up.parent;
  return `${file}#${ts.isTypeAliasDeclaration(up) ? up.name.text : ""}`;
}

/**
 * 界面里碰属性 `cell` 的每一处，照编译器解出的那一格认：点取（读写都算）· 方括号取（键的类型是字面量 `"cell"`：`"cell"` · `("cell")` ·
 * `"cell" as const` · `const k = "cell"` 都算）· 声明里的解构（`{ cell }` · `{ cell: c }` · `{ ["cell"]: c }`）· 赋值的解构（`({ cell } = e)`，只认最外一层）。
 * 那一格声明在 `others`（[`OTHER_CELLS`]）的 ⇒ 记进 `other`；在 `pickHome` 那份文件顶层那个 `function pickCell` 里的放过；
 * 别的（连泛型 · 拿宽类型接住再读 · 别处同名的 `pickCell` · 解不出那一格的）⇒ `bad`。
 * 认不出的：整个对象一起取的（`Object.values` · `JSON.stringify` · 展开进别的对象再整体取）、赋值解构里套在里层的 `cell`、键的类型只是 `string` 的方括号取。
 * 格名改成别的挑法（不再是一格 `cell`）的那一天删这一组。
 */
function cellReads(program: ts.Program, inScope: (file: string) => boolean, root: string, pickHome: string, others: readonly string[]): { bad: string[]; other: string[] } {
  const checker = program.getTypeChecker();
  const bad: string[] = [];
  const other: string[] = [];
  const isCellKey = (e: ts.Expression): boolean => {
    const t = checker.getTypeAtLocation(e);
    return t.isStringLiteral() && t.value === "cell";
  };
  for (const sf of program.getSourceFiles()) {
    if (!inScope(sf.fileName) || sf.isDeclarationFile) continue;
    const at = (n: ts.Node): string => `${sf.fileName}:${sf.getLineAndCharacterOfPosition(n.getStart(sf)).line + 1}`;
    const inPick = (n: ts.Node): boolean => {
      if (sf.fileName !== pickHome) return false;
      for (let p: ts.Node | undefined = n; p; p = p.parent) if (ts.isFunctionDeclaration(p) && p.name?.text === "pickCell" && ts.isSourceFile(p.parent)) return true;
      return false;
    };
    const judge = (n: ts.Node, sym: ts.Symbol | undefined): void => {
      const owners = (sym?.declarations ?? []).map((d) => ownerOf(d, root));
      if (owners.length > 0 && owners.every((o) => others.includes(o))) other.push(...owners);
      else if (!inPick(n)) bad.push(`${at(n)} ${n.getText(sf).slice(0, 60)}`);
    };
    const keyIsCell = (key: ts.PropertyName): boolean =>
      ts.isComputedPropertyName(key) ? isCellKey(key.expression) : (ts.isIdentifier(key) || ts.isStringLiteralLike(key)) && key.text === "cell";
    const visit = (n: ts.Node): void => {
      if (ts.isPropertyAccessExpression(n) && n.name.text === "cell") judge(n, checker.getSymbolAtLocation(n.name));
      if (ts.isElementAccessExpression(n) && isCellKey(n.argumentExpression))
        judge(n, checker.getTypeAtLocation(n.expression).getNonNullableType().getProperty("cell"));
      if (ts.isBindingElement(n) && ts.isObjectBindingPattern(n.parent)) {
        const key = n.propertyName ?? n.name;
        if (!ts.isObjectBindingPattern(key) && !ts.isArrayBindingPattern(key) && keyIsCell(key)) judge(n, checker.getTypeAtLocation(n.parent).getProperty("cell"));
      }
      if (ts.isObjectLiteralExpression(n) && ts.isBinaryExpression(n.parent) && n.parent.left === n && n.parent.operatorToken.kind === ts.SyntaxKind.EqualsToken) {
        const from = checker.getTypeAtLocation(n.parent.right);
        for (const p of n.properties) if ((ts.isShorthandPropertyAssignment(p) || ts.isPropertyAssignment(p)) && keyIsCell(p.name)) judge(p, from.getProperty("cell"));
      }
      ts.forEachChild(n, visit);
    };
    visit(sf);
  }
  return { bad, other };
}
