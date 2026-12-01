/**
 * **测试按文案键断言，不按中文原文**：测试源码里零处与文案表某条 `zh` 逐字相同的中文字面量，
 * 例外逐条写进 `test-literal-exempt.json`（按 文件 · 那句 · 用途 认）。
 *
 * # 为什么
 *
 * 文案表改一句话，不该撞测试：断言写成 `copyText("键", {…})` / `copyPattern("键")`（TS）、
 * `copy_core::copy_text` / `copy_static!` / `copy_matches`（Rust），改表值时它们跟着变。
 * 测试里照抄的原文不会跟着变 ⇒ 改一句就红一片，还会诱人去改测试迁就文案。
 *
 * # 判什么
 *
 * 1. 人群：测试源码（`tests/` 底下的 ts · mts · rs，加手机 `src/mobile/<模块>/src/{test,androidTest}/` 底下的 .kt）里的字符串字面量，
 *    去掉首尾空白后至少 2 个汉字、且与表里某条 `zh`（去掉首尾空白）逐字相同。
 *    两种位置按形状不算（按构造不和产品输出比）：Rust 的 `.expect("…")` / `.expect_err("…")` 报错语，
 *    `it` / `test` / `describe` 的用例名。
 * 2. 人群里每一处的（文件 · 字面量）都要在豁免表 `files` 里、用途取自闭集 `USES`，或在欠账 `debt` 里；否则红 —— 改成按键断言。
 *    欠账只给手机的 Kotlin 测试（还没改成 `CopyTableForTests.shown(键)` 的那几句），只许删。
 * 3. 豁免与欠账里每一条都要在那份文件里真有一处命中（死条红）；登记的文件要存在。
 * 4. 正控：同一个扫描器对着样本数得出表里的原句，跳过上面两种位置与注释，对着不在表里的中文、多一字的句子数出 0。
 *
 * # 不判什么（诚实段）
 *
 * - 只认整条相等：`toContain("某句的一截")` 这种半句断言、带占位符的模板串不在人群里（按半句认，噪声大过信号）。
 * - 截图场景（`tests/shots/scenes/` 与同类的组件总览 `tests/shots/kit-gallery.ts`：合成数据画组件）、
 *   文案表自己的判据（`tests/copy/`）、取文口自测（`tests/common/copy-core/` 与手机的 `CopyTableForTestsTest.kt`）、
 *   手机的 detekt 规则（开发工具，测试喂的是被查的样本）不进人群。
 * - 开发调度的判据（`tests/devsched/`）不进人群：开发调度不出产品界面、没有文案表，它的字无键可取（普查同一理由排除 `src/devsched`）。
 * - 按行用正则抠字面量，不是编译器；整行注释跳过，行尾注释里的引号会被当成字面量（注释里引原文用「」）。
 */
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { REPO_ROOT } from "../test-support/repo-root.ts";
import { loadTable } from "./copy-support.ts";
import { nonEmpty } from "../test-support/non-empty.ts";

const EXEMPT_PATH = resolve(REPO_ROOT, "tests", "copy", "test-literal-exempt.json");
const OUT_OF_SCOPE = [
  /^tests\/shots\/scenes\//,
  /^tests\/shots\/kit-gallery\.ts$/,
  /^tests\/copy\//,
  /^tests\/common\/copy-core\//,
  /^tests\/devsched\//,
  // 手机那一侧同理：detekt 规则是开发工具（它的测试喂的是被查的样本）；手机取文表的自测要拿原句对。
  /^src\/mobile\/detekt-rules\//,
  /^src\/mobile\/testing\/src\/test\/kotlin\/com\/ccmonitor\/mobile\/testing\/CopyTableForTestsTest\.kt$/,
];

/** 豁免的用途闭集：这几类字面量本来就不该换成键。 */
export const USES = {
  输入: "喂给被测函数的值（标签 · 机器名 · 标题 · 搜索词），恰好与表里某条同字",
  回显: "夹具里替后端或上游说的话，断言原样带回",
  用例名: "表驱动用例的名字、等待点的标签",
  非文案: "登记表 · 守卫词表 · 说明格里的字，与表里某条同字异义",
  词义: "断言某个词在或不在（性质），不是钉某一句",
} as const;
type Use = keyof typeof USES;

interface Exempt {
  text: string;
  use: Use;
}

const HAN = /[㐀-鿿]/g;
const hanCount = (s: string): number => (s.match(HAN) ?? []).length;

function tableValues(): Set<string> {
  const entries: Record<string, { zh: string }> = loadTable();
  const out = new Set<string>();
  for (const e of Object.values(entries)) {
    const t = e.zh.trim();
    if (hanCount(t) >= 2) out.add(t);
  }
  return out;
}

const LITERAL = /"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'|`((?:\\.|[^`\\])*)`/g;
const escapeRe = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * 一份源码里与表值逐字相同的中文字面量（按出现顺序，含重复）。
 * `kotlin`：Kotlin 的用例名写在反引号函数名里，`it` 是 lambda 的隐式参数（`it.message.contains("…")`）⇒ 不按 `it(…)` 认用例名。
 */
export function copyLiterals(src: string, values: ReadonlySet<string>, kotlin = false): string[] {
  const out: string[] = [];
  for (const line of src.split("\n")) {
    if (/^\s*(\/\/|\*|\/\*)/.test(line)) continue;
    for (const m of line.matchAll(LITERAL)) {
      const lit = (m[1] ?? m[2] ?? m[3] ?? "").trim();
      if (hanCount(lit) < 2 || !values.has(lit)) continue;
      const q = escapeRe(m[0]);
      if (new RegExp(`\\.expect(?:_err)?\\(\\s*${q}\\s*\\)`).test(line)) continue;
      if (!kotlin && new RegExp(`\\b(?:it|test|describe)(?:\\.\\w+)*\\(\\s*${q}`).test(line)) continue;
      out.push(lit);
    }
  }
  return out;
}

/** 手机的测试树：`src/mobile/<模块>/src/{test,androidTest}/` 底下的 `.kt`。 */
const MOBILE_TEST = /^src\/mobile\/[^/]+\/src\/(?:test|androidTest)\/.+\.kt$/;

/** 一份路径在不在人群里（射程见头注）。 */
export function inPopulation(f: string): boolean {
  const inTests = f.startsWith("tests/") && /\.(ts|mts|rs)$/.test(f) && !f.endsWith(".d.ts");
  return (inTests || MOBILE_TEST.test(f)) && !OUT_OF_SCOPE.some((re) => re.test(f));
}

/** 欠账（只许 `.kt`）：文件 → 那份里还照抄着表值、没改成按键断言的那几句。 */
type Debt = Record<string, string[]>;

/** 欠账本身的形状问题：不是 `.kt` · 没排序或有重复 · 同一句又在豁免里。 */
export function debtProblems(debt: Debt, exempt: Record<string, Exempt[]>): string[] {
  const out: string[] = [];
  for (const [f, list] of Object.entries(debt)) {
    if (!f.endsWith(".kt")) out.push(`${f}：欠账只给手机的 Kotlin 测试，别的改成按键断言或登进豁免`);
    if (list.join("\n") !== [...new Set(list)].sort().join("\n")) out.push(`${f}：欠账没排序或有重复`);
    const ex = new Set((exempt[f] ?? []).map((e) => e.text));
    for (const t of list) if (ex.has(t)) out.push(`${f} · ${t}：又在欠账里又在豁免里 —— 二选一`);
  }
  return out;
}

function testSources(): string[] {
  // 人群 = 树况 `.ccm-tree/files`（跟踪的 ＋ 没跟踪又没忽略的，NUL 分隔）里落在射程里的那几份。
  // 编译机上没有 `.git`，不问 git；树况由本机 `tests/scripts/tree-facts.sh` 写好随源码送来。读不到 ⇒ 报错，不当零命中。
  const facts = resolve(REPO_ROOT, ".ccm-tree/files");
  if (!existsSync(facts)) {
    throw new Error(`读不到树况 ${facts} —— 先在本机跑 tests/scripts/tree-facts.sh（快检 · 门禁会跑）`);
  }
  return readFileSync(facts, "utf8").split("\0").filter(inPopulation);
}

describe("测试按文案键断言（与表值逐字相同的中文字面量）", () => {
  const values = tableValues();

  it("正控：表里的原句数得出来；报错语 · 用例名 · 注释 · 不在表里的中文 · 多一字的都不算", () => {
    const one = [...values].filter((v) => !/[\n"\\]/.test(v)).sort((a, b) => b.length - a.length)[0];
    const q = JSON.stringify(one);
    expect(copyLiterals(`expect(x).toBe(${q});`, values)).toEqual([one]);
    expect(copyLiterals(`assert_eq!(s, ${q});`, values)).toEqual([one]);
    expect(copyLiterals(`let v = parse(&a).expect(${q});`, values)).toEqual([]);
    expect(copyLiterals(`it(${q}, () => {});`, values)).toEqual([]);
    expect(copyLiterals(`// expect(x).toBe(${q})`, values)).toEqual([]);
    expect(copyLiterals('const t = "蒹葭苍苍白露为霜";', values)).toEqual([]);
    expect(copyLiterals(`expect(x).toBe(${JSON.stringify(one + "啊")});`, values)).toEqual([]);
    // Kotlin：`it` 是 lambda 的隐式参数，不是用例名 ⇒ `it.message.contains("…")` 照数。
    expect(copyLiterals(`events.any { it.message.contains(${q}) }`, values, true)).toEqual([one]);
    expect(copyLiterals(`events.any { it.message.contains(${q}) }`, values)).toEqual([]);
  });

  it("射程：tests/ 的 ts · mts · rs 与手机两棵测试树的 .kt 在；开发调度 · 文案判据自己 · detekt 规则 · 手机取文表自测不在", () => {
    expect(inPopulation("tests/backend/wire/stamp_tests.rs")).toBe(true);
    expect(inPopulation("tests/frontend/ui/a.vitest.ts")).toBe(true);
    expect(inPopulation("src/mobile/app/src/test/kotlin/com/x/ATest.kt")).toBe(true);
    expect(inPopulation("src/mobile/app/src/androidTest/kotlin/com/x/AShotTest.kt")).toBe(true);
    expect(inPopulation("src/mobile/app/src/main/kotlin/com/x/A.kt"), "生产 Kotlin 归 mobile-literal-exempt.json 那一条").toBe(false);
    expect(inPopulation("src/mobile/detekt-rules/src/test/kotlin/com/x/ExitScanTest.kt")).toBe(false);
    expect(inPopulation("src/mobile/testing/src/test/kotlin/com/ccmonitor/mobile/testing/CopyTableForTestsTest.kt")).toBe(false);
    expect(inPopulation("tests/devsched/a.rs")).toBe(false);
    expect(inPopulation("tests/copy/x.ts")).toBe(false);
    const files = testSources();
    expect(files.some((f) => f.endsWith(".kt")), "树况里一份手机测试都没进人群 —— 射程没接上").toBe(true);
    expect(files.some((f) => f.endsWith(".rs")), "树况里一份 Rust 测试都没进人群").toBe(true);
  });

  it("欠账的形状：只许 .kt · 排好序不重复 · 不与豁免同登", () => {
    expect(debtProblems({ "tests/a.rs": ["取消"] }, {}).join()).toMatch(/只给手机/);
    expect(debtProblems({ "src/mobile/a/src/test/A.kt": ["确定", "取消"] }, {}).join()).toMatch(/没排序/);
    expect(debtProblems({ "src/mobile/a/src/test/A.kt": ["取消"] }, { "src/mobile/a/src/test/A.kt": [{ text: "取消", use: "输入" }] }).join()).toMatch(/二选一/);
    expect(debtProblems({ "src/mobile/a/src/test/A.kt": ["取消", "确定"] }, {})).toEqual([]);
    const doc = JSON.parse(readFileSync(EXEMPT_PATH, "utf8")) as { files: Record<string, Exempt[]>; debt?: Debt };
    expect(debtProblems(doc.debt ?? {}, doc.files)).toEqual([]);
  });

  it("★ 测试里零处与表值逐字相同的中文字面量（豁免与欠账里的除外）· 豁免与欠账都无死条", () => {
    const doc = JSON.parse(readFileSync(EXEMPT_PATH, "utf8")) as { files: Record<string, Exempt[]>; debt?: Debt };
    const exempt = doc.files;
    const debt = doc.debt ?? {};
    const files = testSources();
    nonEmpty(files);
    const bad = new Set<string>();
    const used = new Set<string>();
    let population = 0;
    for (const f of files) {
      const lits = copyLiterals(readFileSync(resolve(REPO_ROOT, f), "utf8"), values, f.endsWith(".kt"));
      population += lits.length;
      const mine = new Set([...(exempt[f] ?? []).map((e) => e.text), ...(debt[f] ?? [])]);
      for (const lit of lits) {
        if (mine.has(lit)) used.add(`${f}\u0000${lit}`);
        else bad.add(`${f} · ${lit}`);
      }
    }
    expect(population, "人群为 0 —— 扫描器没接上（豁免表里明明有登记）").toBeGreaterThan(0);
    expect(
      [...bad],
      "这几处按中文原文写 —— 断言改成按文案键（copyText / copyPattern / copy_text / copy_matches；手机 CopyTableForTests.shown）；喂进去的输入 · 夹具回显 · 用例名才进 test-literal-exempt.json",
    ).toEqual([]);
    const deadDebt = Object.entries(debt).flatMap(([f, list]) => list.filter((t) => !used.has(`${f}\u0000${t}`)).map((t) => `${f} · ${t}`));
    expect(deadDebt, "欠账里这几句那份文件里已经没有了（改成按键断言了？）—— 从 test-literal-exempt.json 的 debt 删掉").toEqual([]);
    const dead: string[] = [];
    const badUse: string[] = [];
    for (const [f, list] of Object.entries(exempt)) {
      if (!existsSync(resolve(REPO_ROOT, f))) dead.push(`${f}（文件不在）`);
      for (const e of list) {
        if (!(e.use in USES)) badUse.push(`${f} · ${e.text} · ${e.use}`);
        if (!used.has(`${f}\u0000${e.text}`)) dead.push(`${f} · ${e.text}`);
      }
    }
    expect(badUse, `用途不在闭集里（${Object.keys(USES).join(" · ")}）`).toEqual([]);
    expect(dead, "死豁免：那份文件里已没有这句（或表值变了）—— 从豁免表删掉").toEqual([]);
  });
});
