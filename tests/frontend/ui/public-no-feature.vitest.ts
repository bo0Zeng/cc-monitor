/**
 * **公共部分不点名功能**（界面那半）：界面根上的公共件（`features/` · `generated/` 以外的，逐份登在 `test-support/ui-public.ts` 的公共表）
 * 不引任何功能文件夹底下的文件 —— 静态 · 类型 · 动态 import 都算（照语法树认，注释里的不算）。`features/` 根上的四张汇总表不是功能，许引。
 * 功能的入口（`features/<f>` 本身，即它的 `index.ts`）也算。公共件要问功能的，经宿主问：功能在登记处登口，公共件只问宿主（R6）。
 *
 * 四个汇总处（[`AGGREGATORS`]）是公共件，对功能文件零 import 只在这一份判：它们在人群里，不许进欠账表。
 * 汇总处也不写功能登的栏顶 id · 快捷键动作 id（[`featureIdHits`]：语法树里的字符串字面量，值里与类型里都算；类型写着 `HeadId` · `ActionId`
 * 的对象字面量的键也算；拼出来的串 · 没写类型的 id 键表认不出）；按功能名挑的那几个调用（[`PICKS`]）头一个参数是功能名，不算。功能分几段的照格名挑（`cell`），格名不是 id。
 * 同一条零容忍也管另几份照功能登记拼、按功能登的名字认的公共件（[`NO_FEATURE_IDS`]：快捷键总览 · 浮层路由 · 「那台变了」那一种流）。
 *
 * 还没收的存量登在 [`PUBLIC_DEBT`]（每份写为什么 · 哪一步收，两栏都不许空）：与量到的两向相等，条数 == [`PUBLIC_DEBT_CAP`]（删一行就得降上限）；
 * 上限对着与 main 的分叉点只许变小，判在 `tests/common/guard-core/exit_debt_base_tests.rs`（与后端那张同一张上限表）。
 * 功能名经 `feature-of.ts::registeredFeatures()`，「引到的属哪个功能」经 `ui-imports.ts::targetFeature`（底下是 `featureOf`）。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { registeredFeatures, registryFeatureFiles } from "../../test-support/feature-of.ts";
import { blankReasons } from "../../test-support/non-empty.ts";
import { filePaths } from "../../test-support/production-sources.ts";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { importsOf, targetFeature } from "../../test-support/ui-imports.ts";
import { NOT_ROOT } from "../../test-support/ui-public.ts";

const UI = "src/frontend/ui";

/** 还引着功能的公共件（相对 `src/frontend/ui/` → 为什么还没收 · 哪一步收；同后端 `feature_edges_guard.rs` 那张的两栏，都不许空）。 */
const PUBLIC_DEBT: Readonly<Record<string, { readonly why: string; readonly when: string }>> = {
  "app-store.ts": { why: "主窗口 store 的形状里带账号那一格的类型", when: "主窗口 store 按功能拆份那一步" },
  "entry-common.ts": { why: "几个窗口入口起步时标宿主系统，那一件住 machines", when: "标宿主系统那一件挪进入口公共件那一步" },
  "entry-terminal.ts": { why: "终端窗入口直接建 sessions 的终端页", when: "窗口入口改照登记处起页那一步" },
  "entry-viewer.ts": { why: "查看器窗入口整块是 sessions 的件", when: "窗口入口改照登记处起页那一步" },
  "events.ts": { why: "主窗口事件调度直接读 sessions 的会话面与启动计时", when: "事件调度改照各功能登的处理那一步" },
  "local-backend-face.ts": { why: "本机后端那一格用 machines 的状态面类型", when: "状态面类型挪进公共生成物那一步" },
  "main-drawer.ts": { why: "底部抽屉的框引 sessions · assets 那几页的类型", when: "底部抽屉各页改经登记处登那一步" },
  "main-empty.ts": { why: "空态那一块直接建 sessions 的「开始用」卡、读 machines 的就绪类型", when: "空态那一块改经登记处登那一步" },
  "settings/config-page.ts": { why: "设置页骨架里直接摆着 accounts · assets · machines · sessions 的几块", when: "设置页各块改经 settings-hook 登那一步" },
  "settings/diagnostics-section.ts": { why: "日志页「打开日志文件」直接调 files 的文件窗口", when: "开文件窗口改经功能口那一步" },
  "ui-feature.ts": {
    why: "登记处的形状里 `SessionsSurface` · `ShellHost` 引 sessions · assets 的类型，`AccountsPort` 引 accounts 的账号状态那一形",
    when: "登记处形状里的类型挪进公共格那一步",
  },
  "views/command-bar.ts": { why: "命令面板直接读 sessions 的需手动列 · 动态引 machines 的命令", when: "命令面板各段改经登记处登那一步" },
};
const PUBLIC_DEBT_CAP = 12;

/** 四个汇总处（相对 `src/frontend/ui/`）：只照 `features/` 根上的汇总表拼。 */
const AGGREGATORS = ["main.ts", "settings/panel.ts", "global-dests.ts", "keybindings/actions.ts"];

/** 不许写功能登的 id 的公共件（相对 `src/frontend/ui/`）：四个汇总处，加上照功能登记拼、按功能登的名字认的那几份。 */
const NO_FEATURE_IDS = [...AGGREGATORS, "views/keys-overview.ts", "overlay-router.ts", "changed-stream.ts"];

const read = (rel: string): string => readFileSync(resolve(REPO_ROOT, rel), "utf8");

const registered = registeredFeatures;

/** 引到某个功能（照 `targetFeature` 认，`features/<f>` 本身也算）的那几处。 */
export function featureHits(rel: string, src: string, features: ReadonlySet<string>): string[] {
  return importsOf(rel, src).filter((t) => targetFeature(t, features) !== undefined);
}

/** 按功能名挑的调用：头一个参数是功能名（许写），不是 id。 */
const PICKS = new Set(["featureHead", "featureActions", "featureKeys", "commandsOf", "rowsOf"]);

/**
 * 一份汇总处里写着功能登的 id 的那几处：字符串字面量（值 · 类型 · 模板里不带 `${}` 的），与按 id 当键的表里的键 —— 类型写着
 * `HeadId` · `ActionId` 的对象字面量（变量的类型注解 · `as` · `satisfies`），如 `const run: Record<HeadId, …> = { grid: … }`。
 * 别的对象键不算（`plan:` 这类别处的字段名与 id 撞名）。[`PICKS`] 的头一个参数是登记处的功能名时不算；import 路径 · 注释不算。
 * 拼出来的串（`"app." + x`）· 没写类型的 id 键表认不出。
 */
export function featureIdHits(rel: string, src: string, ids: ReadonlySet<string>, features: ReadonlySet<string>): string[] {
  const sf = ts.createSourceFile(rel, src, ts.ScriptTarget.Latest, true);
  const out: string[] = [];
  const idTyped = (t: ts.TypeNode | undefined): boolean => t !== undefined && /\b(?:HeadId|ActionId)\b/.test(t.getText(sf));
  const idTable = (o: ts.ObjectLiteralExpression): boolean => {
    const p = o.parent;
    return (
      ((ts.isVariableDeclaration(p) || ts.isPropertyDeclaration(p)) && idTyped(p.type)) ||
      ((ts.isAsExpression(p) || ts.isSatisfiesExpression(p)) && idTyped(p.type))
    );
  };
  const visit = (n: ts.Node): void => {
    if (ts.isObjectLiteralExpression(n) && idTable(n))
      for (const p of n.properties) if (p.name && ts.isIdentifier(p.name) && ids.has(p.name.text)) out.push(p.name.text);
    if (ts.isImportDeclaration(n) || ts.isExportDeclaration(n)) return;
    if (ts.isCallExpression(n) && ts.isIdentifier(n.expression) && PICKS.has(n.expression.text)) {
      const [first, ...rest] = n.arguments;
      if (first && ts.isStringLiteral(first) && features.has(first.text)) {
        rest.forEach(visit);
        return;
      }
    }
    if ((ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) && ids.has(n.text)) out.push(n.text);
    ts.forEachChild(n, visit);
  };
  visit(sf);
  return out;
}

/** 登记处各功能登的栏顶 id 与快捷键动作 id。 */
async function registeredIds(): Promise<Set<string>> {
  const { UI_FEATURES } = await import("../../../src/frontend/ui/features");
  return new Set(UI_FEATURES.flatMap((f) => [...(f.head ?? []).map((h) => h.id), ...(f.actions ?? []).map((a) => a.id)]));
}

/** 界面根上的公共件（相对 `src/frontend/ui/`）。 */
const publicFiles = (): string[] =>
  filePaths(UI, { ext: ".ts" })
    .map((f) => f.slice(UI.length + 1))
    .filter((r) => !NOT_ROOT.some((p) => r.startsWith(p)));

describe("公共部分不点名功能（界面那半）", () => {
  it("人群没坏：登记处的功能名读全了 · 公共件读得到", () => {
    // 对照：后端登记处盘上的功能文件（`registryFeatureFiles`，插件绑定不算），不写死个数。
    const files = registryFeatureFiles();
    expect(registered().length).toBe(files.length);
    expect(publicFiles().length).toBeGreaterThan(50);
  });

  it("★ 公共件引功能的 == 欠账表（两向）", () => {
    const features = new Set(registered());
    const got = new Map<string, string[]>();
    for (const rel of publicFiles()) {
      const hits = featureHits(rel, read(`${UI}/${rel}`), features);
      if (hits.length > 0) got.set(rel, hits);
    }
    const extra = [...got].filter(([f]) => !(f in PUBLIC_DEBT)).map(([f, h]) => `${f} → ${h.join(" · ")}`);
    const gone = Object.keys(PUBLIC_DEBT).filter((f) => !got.has(f));
    expect(extra, "公共件伸手进了功能：挪进那个功能，或由功能在登记处登口、公共件经宿主问").toEqual([]);
    expect(gone, "欠账表里这几份已经不引功能了：删掉那一行、PUBLIC_DEBT_CAP 跟着降").toEqual([]);
  });

  it("★ 四个汇总处在公共件人群里、不在欠账表（零 import 由上一条判）", () => {
    const pub = new Set(publicFiles());
    expect(AGGREGATORS.filter((a) => !pub.has(a)), "汇总处不在人群里 —— 上一条管不到它").toEqual([]);
    expect(AGGREGATORS.filter((a) => a in PUBLIC_DEBT), "汇总处不许欠账").toEqual([]);
  });

  it("★ 汇总处与照登记拼的公共件不写功能登的栏顶 id · 动作 id（值 · 类型都算）", async () => {
    const ids = await registeredIds();
    expect(ids.size, "登记处一个 id 都没读到 —— 这一条在空集上绿").toBeGreaterThan(0);
    const pub = new Set(publicFiles());
    expect(NO_FEATURE_IDS.filter((a) => !pub.has(a)), "名单里有不在公共件人群里的 —— 读不到就判不到").toEqual([]);
    const features = new Set(registered());
    const hits = NO_FEATURE_IDS.flatMap((a) => featureIdHits(a, read(`${UI}/${a}`), ids, features).map((id) => `${a} → "${id}"`));
    expect(hits, "汇总处按 id 写了功能的东西：挪进那个功能的登记，汇总处按功能名（与格名）挑").toEqual([]);
  });

  it("🔴 正控：值 · 类型 · 模板 · 对象键里的 id 认得出；按功能名挑的头一个参数 · import 路径 · 注释不算", () => {
    const ids = new Set(["grid", "plan", "app.toggle-plan"]);
    const fs = new Set(["plan", "sessions"]);
    expect(featureIdHits("x.ts", 'const a = ["new", "grid"];', ids, fs)).toEqual(["grid"]);
    expect(featureIdHits("x.ts", 'type H = "settings" | "plan";', ids, fs)).toEqual(["plan"]);
    expect(featureIdHits("x.ts", "const a = `app.toggle-plan`;", ids, fs)).toEqual(["app.toggle-plan"]);
    expect(featureIdHits("x.ts", "const r: Partial<Record<HeadId, F>> = { settings: f, grid: () => 1 };", ids, fs)).toEqual(["grid"]);
    expect(featureIdHits("x.ts", "const r = { grid: g } satisfies Record<ActionId, F>;", ids, fs)).toEqual(["grid"]);
    expect(featureIdHits("x.ts", "const m = { plan: (o) => o, grid: 1 };", ids, fs), "别的对象键与 id 撞名不算").toEqual([]);
    expect(featureIdHits("x.ts", 'const a = [...featureHead("plan"), ...featureActions("plan", "grid")];', ids, fs)).toEqual(["grid"]);
    expect(featureIdHits("x.ts", 'const a = featureHead("grid");', ids, fs), "头一个参数不是功能名 ⇒ 照算").toEqual(["grid"]);
    expect(featureIdHits("x.ts", 'const r = [...featureKeys("plan", "app"), { ids: ["app.toggle-plan"] }];', ids, fs), "总览按功能名挑的不算、手写的 id 照算").toEqual(["app.toggle-plan"]);
    expect(featureIdHits("x.ts", 'import { a } from "plan";\n// "grid"', ids, fs)).toEqual([]);
  });

  it("★ 欠账条数 == 上限（删一行就得降上限），每条写了为什么 · 哪一步收（两栏都不许空，同后端那张）", () => {
    expect(Object.keys(PUBLIC_DEBT).length).toBe(PUBLIC_DEBT_CAP);
    const col = (k: "why" | "when"): Record<string, string> => Object.fromEntries(Object.entries(PUBLIC_DEBT).map(([f, r]) => [f, r[k]]));
    expect(blankReasons(col("why")), "没写为什么").toEqual([]);
    expect(blankReasons(col("when")), "没写哪一步收").toEqual([]);
  });

  it("🔴 正控：静态 · 类型 · 动态引功能都认得出；引汇总表 · 注释里的不算", () => {
    const fs = new Set(["sessions", "machines", "plan"]);
    expect(featureHits("settings/x.ts", 'import { a } from "../features/sessions/asks/settings/interrupts";', fs)).toEqual(["features/sessions/asks/settings/interrupts"]);
    expect(featureHits("x.ts", 'import type { M } from "./features/machines/m";', fs)).toEqual(["features/machines/m"]);
    expect(featureHits("views/x.ts", 'const m = await import("../features/machines/machine-commands");', fs)).toEqual(["features/machines/machine-commands"]);
    expect(featureHits("x.ts", 'let t: import("./features/plan/p").P;', fs)).toEqual(["features/plan/p"]);
    expect(featureHits("x.ts", 'export { y } from "./features/plan/y";', fs)).toEqual(["features/plan/y"]);
    expect(featureHits("settings/x.ts", 'import { feature } from "../features/sessions";', fs)).toEqual(["features/sessions"]);
    expect(featureHits("main.ts", 'import { MOUNTS } from "./features/mounts";', fs)).toEqual([]);
    expect(featureHits("settings/panel.ts", 'import { SETTINGS_HOOKS } from "../features/settings-hooks";', fs)).toEqual([]);
    expect(featureHits("x.ts", '// import { a } from "./features/plan/a";\nconst s = "./features/plan/b";', fs)).toEqual([]);
  });
});
