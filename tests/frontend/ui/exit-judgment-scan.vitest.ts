/**
 * **出口零判定零格式化**的扫描判据（`src/doc/ARCHITECTURE.md` §2.9）：按意思判的两形（[`exit-rules.ts`]）——
 * 出口取的文案键只许骨架那几档且不带插值（`key`）；条件读了线上值的分支里不许取文（`branch`）。
 *
 * 扫哪几棵树：欠账名单 `tests/frontend/ui/exit-debt.json` 的 `roots`，照分层表（§2.9 的「输出适配层」那一行：
 * 界面 · 壳 · 文件窗口 · 手机端）各登一棵。三门语言共用这一份名单，各判各的格：
 * - TS（`src/frontend/ui`）在这里判；
 * - Rust（壳 · 文件窗口）在 `tests/frontend/filewin/exit_scan_tests.rs`，另多一形 `fmt`（[`RS_ONLY_RULES`]）；
 * - Kotlin（`src/mobile`）是 `src/mobile/detekt-rules` 里的 detekt 规则（`ExitCopyKey` · `ExitCopyBranch`）。
 * 名单分两处：头 `exit-debt.json`（说明 · roots · `ceiling` · 每个 kind 凭什么）与 `exit-debt/<功能>.json` 各份（格，按文件归的功能分，
 * 认不出功能的进 `common.json`）；三门语言都读各份的并。名单自身、分份与合计在这里判。存量只许删、不许加：
 * 1. TS 每一格（文件 × 形）实得 == 名单登的数：多一处 ⇒ 红；少了 ⇒ 也红（删了就把那一格改小或删掉）；名单外的文件命中一处 ⇒ 红。
 * 2. 合计 == `ceiling`；`ceiling` 不许比基线（与 main 分叉点上那一版名单）大 —— 后一半与别的存量名单一样在 guard-core 的
 *    `exit_debt_base_tests.rs` 里判（基线读法只此一份）。
 * 3. 名单自身：每格 `n > 0`、形名认得、文件在盘上、没有重复格；头里每个 `kind` 在闭集里、`why` 非空；`roots` 里每棵树都扫到了文件（反空真）。
 * 4. 对照样例：每一段两形各命中的数恰好是登的数（探测器坏了 ⇒ 先红）。
 *
 * 换成这两形那一趟（替掉三门语言各一套的写法正则）是唯一一次「加」：第一次跑看见的全登进名单（`kind: "首登"`），之后同样只许删。
 * 什么时候删：名单数到 0 ⇒ 删名单与只判名单的几条，主断言改成零命中。
 */
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

import ts from "typescript";
import { describe, expect, it } from "vitest";

import { filePaths, productionKtFiles, productionRsFiles, productionTsFiles } from "../../test-support/production-sources.ts";
import { copyTableEntries } from "../../test-support/copy-table-files.ts";
import { COMMON_PART, featureOf, registeredFeatures, registryFeatureFiles } from "../../test-support/feature-of.ts";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { RULE_IDS, SAMPLE_TABLE, TS_SAMPLES, scanTs, type CopyTable } from "./exit-rules.ts";

const DEBT_PATH = "tests/frontend/ui/exit-debt.json";
/** 名单的格按文件归的功能分在这里：`<功能>.json`，认不出功能的进 `common.json`（认法照 `feature-of.ts`）。 */
const PARTS_DIR = "tests/frontend/ui/exit-debt";

type Lang = "ts" | "rs" | "kt";
type Cell = [string, string, number];

/** 名单的头：说明 · roots · ceiling · 每个 kind 凭什么（不带格）。 */
interface Debt {
  roots: { dir: string; lang: Lang }[];
  ceiling: number;
  groups: { kind: string; why: string; cells?: Cell[] }[];
}

/** 一份：按 kind 分组，一格是 `[文件, 形, 命中数]`。 */
interface Part {
  name: string;
  groups: { kind: string; cells: Cell[] }[];
}

/**
 * 分份对不上的：头里带了格 · 份名不是功能名也不是 common · 某份的 kind 头里没写凭什么 · 一格不住它的文件归的那一份。
 */
export function partProblems(head: Debt, parts: readonly Part[], features: ReadonlySet<string>): string[] {
  const bad: string[] = [];
  for (const g of head.groups) if (g.cells !== undefined) bad.push(`头里「${g.kind}」带着 ${g.cells.length} 格 —— 格照文件归的功能分进 ${PARTS_DIR}/<功能>.json`);
  const kinds = new Set(head.groups.map((g) => g.kind));
  for (const p of parts) {
    if (p.name !== COMMON_PART && !features.has(p.name)) bad.push(`${p.name}.json：不是功能名，也不是 ${COMMON_PART}`);
    for (const g of p.groups) {
      if (!kinds.has(g.kind)) bad.push(`${p.name}.json：kind「${g.kind}」头里没写凭什么`);
      for (const [file, rule] of g.cells) {
        const want = featureOf(file, features) ?? COMMON_PART;
        if (want !== p.name) bad.push(`${file} · ${rule}：住 ${p.name}.json，该住 ${want}.json`);
      }
    }
  }
  return bad;
}

/** 首登 ＝ 换成两形那一趟第一次跑看见的存量，还没逐格分归哪一批；留 ＝ 不是违例（why 写凭什么）。 */
const KINDS = new Set(["首登", "留"]);

/**
 * 只 Rust 那一半判的形：`fmt`（出口调 copy-core 的格式化读口，`exit_scan_tests.rs`）。TS 不扫它（那几处调的是 jsh 登着的孪生，
 * 孪生一删调用方就编不过），Kotlin 那一半今天零处；名单里它只许登在 Rust 的树底下。
 */
const RS_ONLY_RULES: readonly string[] = ["fmt"];

const debt = JSON.parse(readFileSync(resolve(REPO_ROOT, DEBT_PATH), "utf8")) as Debt;
const parts: Part[] = (existsSync(resolve(REPO_ROOT, PARTS_DIR)) ? filePaths(PARTS_DIR, { ext: ".json", shallow: true }) : []).map((f) => ({
  name: f.slice(PARTS_DIR.length + 1, -".json".length),
  ...(JSON.parse(readFileSync(resolve(REPO_ROOT, f), "utf8")) as Omit<Part, "name">),
}));
/** 名单的格 ＝ 各份的并。 */
const entries = parts.flatMap((p) => p.groups.flatMap((g) => g.cells.map(([file, rule, n]) => ({ file, rule, n }))));
const features = new Set(registeredFeatures());
const table = copyTableEntries() as unknown as CopyTable;

function sourcesOf(dir: string, lang: Lang) {
  return { ts: productionTsFiles, rs: productionRsFiles, kt: productionKtFiles }[lang](dir);
}

describe("出口零判定零格式化：按意思判的两形 ＋ 只减不增的欠账名单", () => {
  it("★ TS 每一格实得 == 名单登的数（多一处红 · 删了不改名单也红 · 名单外的命中红）", () => {
    const got = new Map<string, number>();
    for (const { dir, lang } of debt.roots) {
      if (lang !== "ts") continue;
      for (const s of sourcesOf(dir, lang)) {
        const n = scanTs(s.text, table, s.file);
        for (const r of RULE_IDS) if (n[r] > 0) got.set(`${s.file} · ${r}`, n[r]);
      }
    }
    const tsRoots = debt.roots.filter((r) => r.lang === "ts").map((r) => `${r.dir}/`);
    const want = new Map(entries.filter((e) => tsRoots.some((d) => e.file.startsWith(d))).map((e) => [`${e.file} · ${e.rule}`, e.n]));
    const wrong: string[] = [];
    for (const [k, n] of got) {
      const w = want.get(k);
      if (w === undefined) wrong.push(`${k}：命中 ${n} 处，名单里没有 —— 出口新取了描述数据的字（交核心写好那一格，出口照摆）`);
      else if (w !== n) wrong.push(`${k}：命中 ${n} 处，名单登 ${w}${n < w ? " —— 收掉了就把名单那一格改成实数" : " —— 多出来的那几处交核心写"}`);
    }
    for (const [k, w] of want) if (!got.has(k)) wrong.push(`${k}：一处都没有了，名单还登 ${w} —— 删掉那一格`);
    expect(wrong, wrong.join("\n")).toEqual([]);
  });

  it("★ 分份：头里不带格 · 份名是功能名或 common · kind 头里有凭什么 · 每格住它的文件归的那一份", () => {
    // 对照：后端登记处盘上的功能文件（`registryFeatureFiles`，插件绑定不算），不写死个数。
    const files = registryFeatureFiles();
    expect(features.size, "登记处的功能名没读全 —— 下面恒绿").toBe(files.length);
    expect(parts.length, `${PARTS_DIR} 底下一份都没有`).toBeGreaterThan(1);
    const bad = partProblems(debt, parts, features);
    expect(bad, bad.join("\n")).toEqual([]);
  });

  it("🔴 正控：头里带格 · 格住错份 · 多一份不认识的名字 · kind 头里没写凭什么，各认得出", () => {
    const fs = new Set(["files", "sessions"]);
    const head: Debt = { roots: [], ceiling: 0, groups: [{ kind: "首登", why: "x" }] };
    const ok: Part[] = [
      { name: "files", groups: [{ kind: "首登", cells: [["src/frontend/filewin/src/a.rs", "key", 1]] }] },
      { name: "common", groups: [{ kind: "首登", cells: [["src/frontend/ui/kit/a.ts", "key", 1]] }] },
    ];
    expect(partProblems(head, ok, fs)).toEqual([]);
    expect(partProblems({ ...head, groups: [{ kind: "首登", why: "x", cells: [] }] }, ok, fs)).toHaveLength(1);
    expect(partProblems(head, [{ name: "sessions", groups: [{ kind: "首登", cells: [["src/frontend/ui/kit/a.ts", "key", 1]] }] }], fs)).toHaveLength(1);
    expect(partProblems(head, [{ name: "nope", groups: [] }], fs)).toHaveLength(1);
    expect(partProblems(head, [{ name: "common", groups: [{ kind: "留", cells: [] }] }], fs)).toHaveLength(1);
  });

  it("★ 合计 == ceiling", () => {
    const sum = entries.reduce((a, e) => a + e.n, 0);
    expect(sum, "名单各格之和与 ceiling 不一致 —— 收掉几处就把 ceiling 降到现数").toBe(debt.ceiling);
  });

  it("名单自身：每棵树都扫到文件 · 每格 n > 0 · kind 在闭集里 · why 非空 · 形名认得 · 文件在盘上 · 没有重复格", () => {
    const bad: string[] = [];
    for (const { dir, lang } of debt.roots) {
      const n = sourcesOf(dir, lang).length;
      if (n <= 5) bad.push(`${dir}（${lang}）只扫到 ${n} 份生产文件 —— 遍历坏了，那一棵恒绿`);
    }
    const seen = new Set<string>();
    for (const e of entries) {
      const k = `${e.file} · ${e.rule}`;
      if (!debt.roots.some((r) => e.file.startsWith(`${r.dir}/`))) bad.push(`${k}：不在任何一棵 roots 底下`);
      if (!existsSync(resolve(REPO_ROOT, e.file))) bad.push(`${k}：文件不在了 —— 删掉那一格`);
      const rsCell = debt.roots.some((r) => r.lang === "rs" && e.file.startsWith(`${r.dir}/`));
      if (!(RULE_IDS as readonly string[]).includes(e.rule) && !(rsCell && RS_ONLY_RULES.includes(e.rule))) bad.push(`${k}：没有这一形`);
      if (seen.has(k)) bad.push(`${k}：重复`);
      seen.add(k);
      if (!(Number.isInteger(e.n) && e.n > 0)) bad.push(`${k}：n 要是正整数`);
    }
    // kind 的闭集与凭什么只看头（各份的 kind 头里有没有，由分份那一条判）。
    for (const g of debt.groups) {
      if (!KINDS.has(g.kind)) bad.push(`头里 kind「${g.kind}」不在闭集 ${[...KINDS].join(" / ")}`);
      if (g.why.trim() === "") bad.push(`头里 kind「${g.kind}」的 why 空着`);
    }
    // 手机那一半只认这份名单：detekt 的 baseline 里压着这两条，名单就被绕过去了。
    //（baseline 一个模块一份，带类型解析的变体另一份：`baseline-<模块>[-debug|-main].xml`，模块照 settings.gradle.kts 的 include）
    const modules = [...readFileSync(resolve(REPO_ROOT, "src/mobile/settings.gradle.kts"), "utf8").matchAll(/^include\(":([\w-]+)"\)/gm)].map((m) => m[1]!);
    expect(modules.length, "settings.gradle.kts 里一个模块都没读到 —— 下面恒绿").toBeGreaterThan(5);
    for (const m of modules) {
      for (const f of [`baseline-${m}.xml`, `baseline-${m}-debug.xml`, `baseline-${m}-main.xml`]) {
        const p = resolve(REPO_ROOT, "src/mobile/config/detekt", f);
        if (existsSync(p) && /ExitCopy(Key|Branch)/.test(readFileSync(p, "utf8"))) bad.push(`src/mobile/config/detekt/${f}：baseline 里压着出口扫描判据 —— 删掉那几行，照名单登`);
      }
    }
    expect(bad, bad.join("\n")).toEqual([]);
  });

  it("对照样例：每一段两形各命中的数恰好是登的数", () => {
    const bad: string[] = [];
    for (const s of TS_SAMPLES) {
      const got = scanTs(s.code, SAMPLE_TABLE);
      for (const r of RULE_IDS) if (got[r] !== s.want[r]) bad.push(`${r}：「${s.code}」命中 ${got[r]}，该是 ${s.want[r]}`);
    }
    expect(bad, bad.join("\n")).toEqual([]);
  });
});

/** 落到画面上的属性（赋值的左边）· 对象里落到画面上的那几格。 */
const SHOWN_PROPS: ReadonlySet<string> = new Set(["textContent", "innerText", "title", "placeholder", "ariaLabel"]);
const SHOWN_KEYS: ReadonlySet<string> = new Set(["label", "text", "hint", "title", "said"]);
/** 字落到画面上的那几个出口函数（按名字认）⇒ 第几个参数是那一句：卡里的折叠条 · kit 的提示条。 */
const SHOWN_ARG: ReadonlyMap<string, number> = new Map([
  ["makeCollapsible", 1],
  ["banner", 1],
]);
/** 英文词：连着两个以上拉丁字母。 */
const ENGLISH_WORD = /[A-Za-z]{2,}/;

/**
 * 一份 TS 里「出口模板串的静态几段有英文词」的那几处（每处 `行号: 那一段`）。只看落到画面上的那一格取的值里有模板串的
 * （只有字面量的那一格归文案表的判据）；那个值里模板串的静态几段 · 条件两头 · `||` `??` `+` 两边的字面量 · 经本文件 `const` 转一手的都扫。
 */
export function englishInShownTemplates(code: string, file = "x.ts"): string[] {
  const sf = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true);
  const consts = new Map<string, ts.Expression>();
  const collect = (n: ts.Node): void => {
    if (ts.isVariableDeclaration(n) && ts.isIdentifier(n.name) && n.initializer && ts.isVariableDeclarationList(n.parent) && (n.parent.flags & ts.NodeFlags.Const) !== 0) {
      consts.set(n.name.text, n.initializer);
    }
    ts.forEachChild(n, collect);
  };
  collect(sf);
  type Piece = { text: string; at: ts.Node; template: boolean };
  const pieces = (e: ts.Expression, seen: Set<string>, out: Piece[]): Piece[] => {
    if (ts.isParenthesizedExpression(e) || ts.isAsExpression(e) || ts.isNonNullExpression(e)) return pieces(e.expression, seen, out);
    if (ts.isTemplateExpression(e)) {
      out.push({ text: e.head.text, at: e, template: true });
      for (const sp of e.templateSpans) {
        out.push({ text: sp.literal.text, at: e, template: true });
        pieces(sp.expression, seen, out);
      }
    } else if (ts.isCallExpression(e) && ts.isPropertyAccessExpression(e.expression) && e.expression.name.text === "join" && ts.isArrayLiteralExpression(e.expression.expression)) {
      // `[a, b, ...rest].join(sep)`：拼出来的一句，与模板串同样算（各元素 · 展开的那一份都扫）。
      out.push({ text: "", at: e, template: true });
      for (const el of e.expression.expression.elements) pieces(ts.isSpreadElement(el) ? el.expression : el, seen, out);
    } else if (ts.isArrayLiteralExpression(e)) {
      for (const el of e.elements) pieces(ts.isSpreadElement(el) ? el.expression : el, seen, out);
    } else if (ts.isConditionalExpression(e)) {
      pieces(e.whenTrue, seen, out);
      pieces(e.whenFalse, seen, out);
    } else if (
      ts.isBinaryExpression(e) &&
      [ts.SyntaxKind.BarBarToken, ts.SyntaxKind.QuestionQuestionToken, ts.SyntaxKind.PlusToken].includes(e.operatorToken.kind)
    ) {
      pieces(e.left, seen, out);
      pieces(e.right, seen, out);
    } else if (ts.isStringLiteral(e) || ts.isNoSubstitutionTemplateLiteral(e)) {
      out.push({ text: e.text, at: e, template: false });
    } else if (ts.isIdentifier(e) && consts.has(e.text) && !seen.has(e.text)) {
      seen.add(e.text);
      pieces(consts.get(e.text)!, seen, out);
    }
    return out;
  };
  const hits: string[] = [];
  const visit = (n: ts.Node): void => {
    let shown: ts.Expression | undefined;
    if (ts.isBinaryExpression(n) && n.operatorToken.kind === ts.SyntaxKind.EqualsToken && ts.isPropertyAccessExpression(n.left) && SHOWN_PROPS.has(n.left.name.text)) shown = n.right;
    else if (ts.isPropertyAssignment(n) && ts.isIdentifier(n.name) && SHOWN_KEYS.has(n.name.text)) shown = n.initializer;
    else if (ts.isCallExpression(n) && ts.isPropertyAccessExpression(n.expression) && n.expression.name.text === "createTextNode") shown = n.arguments[0];
    else if (ts.isCallExpression(n) && ts.isIdentifier(n.expression) && SHOWN_ARG.has(n.expression.text)) shown = n.arguments[SHOWN_ARG.get(n.expression.text)!];
    if (shown) {
      const ps = pieces(shown, new Set(), []);
      if (ps.some((p) => p.template)) {
        for (const p of ps) if (ENGLISH_WORD.test(p.text)) hits.push(`${sf.getLineAndCharacterOfPosition(p.at.getStart()).line + 1}: ${JSON.stringify(p.text)}`);
      }
    }
    ts.forEachChild(n, visit);
  };
  visit(sf);
  return hits;
}

/**
 * 存量（这一句头一回扫出来的）：全局报错条那两处（`entry-common.ts` 的 `ERR: ` · `REJ: `）。只许减：收掉了就删掉那一格。
 */
const ENGLISH_DEBT: ReadonlyMap<string, number> = new Map([["src/frontend/ui/entry-common.ts", 2]]);

describe("出口模板串的静态几段不许有英文词（工具结果折叠条那一类：Error · Output · tool 在出口拼）", () => {
  it("★ 界面出口每份的命中数 == 存量登的数（多一处红 · 收掉了不改存量也红）", () => {
    const got = new Map<string, string[]>();
    const files = productionTsFiles("src/frontend/ui").filter((s) => !s.file.includes("/generated/") && !s.file.endsWith(".d.css.ts"));
    expect(files.length, "界面一份生产文件都没扫到 —— 下面恒绿").toBeGreaterThan(100);
    for (const s of files) {
      const h = englishInShownTemplates(s.text, s.file);
      if (h.length > 0) got.set(s.file, h);
    }
    const wrong: string[] = [];
    for (const [f, h] of got) {
      const w = ENGLISH_DEBT.get(f) ?? 0;
      if (h.length !== w) wrong.push(`${f}：命中 ${h.length} 处（存量 ${w}）—— 写给人看的字交核心写好或进文案表：\n  ${h.join("\n  ")}`);
    }
    for (const [f, w] of ENGLISH_DEBT) if (!got.has(f)) wrong.push(`${f}：一处都没有了，存量还登 ${w} —— 删掉那一格`);
    expect(wrong, wrong.join("\n")).toEqual([]);
  });

  it("🔴 正控：模板串里的英文 · 经 const 转一手的条件两头 · ?? 右边各认得出；纯中文 · 只有字面量的那一格 · 不落画面的不报", () => {
    expect(englishInShownTemplates("el.textContent = `Error · ${x}`;")).toHaveLength(1);
    expect(englishInShownTemplates('const p = a ? `出错 · ${f}` : "Output";\nel.textContent = `${p} · ${q}`;')).toEqual(['1: "Output"']);
    expect(englishInShownTemplates('const n = seen?.name ?? "tool";\nconst t = `${n} · ${q}`;\nmake({ label: t });')).toEqual(['1: "tool"']);
    expect(englishInShownTemplates("el.textContent = `出错 · ${x}`;")).toEqual([]);
    expect(englishInShownTemplates('el.textContent = "Output";'), "只有字面量的归文案表的判据").toEqual([]);
    expect(englishInShownTemplates("el.className = `block-${x}`;"), "不落画面的不扫").toEqual([]);
    expect(englishInShownTemplates('el.textContent = [a ? "Error" : "Output", ...rest].join(SEP);'), "数组拼的一句也扫").toHaveLength(2);
    expect(englishInShownTemplates("el.textContent = [copyText(\"x\"), ...rest].join(SEP);"), "数组拼的、没有英文的不报").toEqual([]);
    // 改前 `cards/index.ts` 的原样两处：内嵌条（经 const 转一手）· 独立条（字作 `makeCollapsible` 的参数）。
    const before =
      'const toolName = seen?.name ?? "tool";\nconst errTag = failed ? ` · ${failed}` : "";\n' +
      'const labelPrefix = block.isError ? (failed ? `Error · ${failed}` : "Error") : "Output";\n' +
      "summary.textContent = preview ? `${labelPrefix} · ${preview}` : `${labelPrefix}${sizeOrNothing()}`;\n" +
      "const summaryText = preview ? `${toolName}${errTag} · ${preview}` : `${toolName}${errTag}${sizeOrNothing()}`;\n" +
      "const fallback = makeCollapsible(cls, summaryText, () => document.createElement(\"div\"));";
    const hits = englishInShownTemplates(before);
    expect(hits.filter((x) => x.startsWith("3:")).length, "内嵌条 Error · / Error / Output").toBeGreaterThanOrEqual(3);
    expect(hits.some((x) => x.startsWith("1:")), "独立条的 tool（经 makeCollapsible 的参数）").toBe(true);
  });
});
