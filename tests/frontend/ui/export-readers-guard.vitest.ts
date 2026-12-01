/**
 * 〔零读者导出〕产品代码里的每个导出，除了定义它的那一处，至少有一处**产品代码**读它；只被测试读的也算零读者 ——
 * 那是活着的死代码（测试替它续命，产品里没人用）。
 *
 * - 人群：`src/**` 下的 `.ts`（生成物 `ui/generated/` · CSS Modules 的类型 `*.d.css.ts` · `.d.ts` 除外）的全部导出。
 * - 量具：TypeScript 编译器解出每个标识符指向的声明（别名、再导出解到底），不靠文本搜 —— 注释里提到、同名的别的东西都不算。
 *   读者 ＝ `src/**` 里任何一处指向它的标识符，声明自己的名字不算；同一个文件里用到也算（那是 `export` 多余，不是死代码）。
 * - 豁免：两种。测试复位口按名字认（`__…ForTest(s)`，模块级状态要在测试之间清，产品不该调它；连测试都不用的不豁免）；
 *   别的逐条写在 [`EXEMPT`] 里，每条一句为什么。豁免里的那一条若已经有了产品读者 / 已经删了 ⇒ 红（死条要摘）。
 * - 正控：内存里造一个小程序（产品两份 ＋ 测试一份），量具必须恰好点出「只被测试读」与「谁都不读」那两个。
 * - 测试共用件（`tests/test-support/**` 的 `.ts`，`.vitest.ts` 除外）另一个人群：读者 ＝ 它自己那份与同名 `.vitest.ts` 之外的任何一处
 *   （只被自己的单测读的导出，判据里没人用）。全仓那一趟两个人群一起量、一起对豁免；正控另一条。
 *
 * ⚠ 买不到：Rust 那一侧（`deadcode` 门禁格只看 monitor crate 的 `dead_code`，后端是库、`pub` 项编译器不报）；
 *   经字符串动态取的（`import("./x")` 之后按名字取属性）认得出，按字符串拼出模块路径的认不出（今天产品里没有）。
 */
import { describe, expect, it } from "vitest";
import ts from "typescript";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { TEST_HOOK, isSupportFile, zeroReaderExports, zeroReaderSupportExports, type Found } from "../../test-support/zero-reader-exports.ts";
import { nonEmpty } from "../../test-support/non-empty.ts";

/** 量具（与正控用的同一份代码）：全仓那一趟另起一个 node 进程跑，见它的头注。 */
const METER = pathToFileURL(resolve(REPO_ROOT, "tests", "test-support", "zero-reader-exports.ts")).href;

/** 逐条豁免：`文件::导出名` → 为什么它没有产品读者也留着。 */
const EXEMPT: Readonly<Record<string, string>> = {
  "src/frontend/ui/features/sessions/record/render-stream-record.ts::enableRenderCostProbe": "渲染成本秤的探针开关（秤 1 量具）；生产默认关、不常驻",
  "src/frontend/ui/features/sessions/record/render-stream-record.ts::disableRenderCostProbe": "同上，探针开关",
  "src/frontend/ui/features/sessions/record/render-stream-record.ts::readRenderCostSamples": "同上，探针读数口",
  "src/frontend/ui/features/sessions/record/cards/index.ts::resetResultTextLedger": "内存秤（秤 6）的结果字账复位口；量具，不是产品功能",
  "src/frontend/ui/features/sessions/record/height-estimate.ts::SKEL_OUTER": "骨架外框的对拍口：产品用的是四个 `SKEL_*` 常量，这里把它们收成一处给真浏览器量的金样比",
  "tests/test-support/zero-reader-exports.ts::zeroReaderExportsOfRepo": "全仓那一趟的入口：本判据另起的 node 进程按名字取它（`m.zeroReaderExportsOfRepo()`，写在字符串里，编译器认不出这一处读）",
};

const nameOf = (key: string): string => key.slice(key.indexOf("::") + 2);

/** 内存里的一个小程序（`/v` 当仓根）。 */
function memProgram(files: Record<string, string>): ts.Program {
  const options: ts.CompilerOptions = { target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler, lib: ["lib.es5.d.ts"], types: [] };
  // 虚拟的那几份从内存读，标准库从 TypeScript 自带的读，只取 `lib.es5`（动态导入要 `Promise`，它在这一份里）。
  // ⚠ 不带 `lib.dom`：那一份两万多行，建程序时光它就占大半（带覆盖率插桩 0.8 s，门禁并跑时把这一格挤过 5 s 期限）；
  //   小程序里用 `void x` 当读者，不靠 `console`。
  const base = ts.createCompilerHost(options);
  const host: ts.CompilerHost = {
    ...base,
    fileExists: (f) => f in files || base.fileExists(f),
    readFile: (f) => files[f] ?? base.readFile(f),
    getSourceFile: (f, lang) => (f in files ? ts.createSourceFile(f, files[f], lang) : base.getSourceFile(f, lang)),
    directoryExists: (d) => Object.keys(files).some((f) => f.startsWith(`${d}/`)) || (base.directoryExists?.(d) ?? false),
    realpath: (f) => f,
    getCurrentDirectory: () => "/v",
  };
  return ts.createProgram(Object.keys(files), options, host);
}

describe("零读者导出：产品代码里每个导出都有产品读者", () => {
  it("★ 正控：只被测试读的、谁都不读的被点出来；产品读的、同文件用的、复位口不点", () => {
    const program = memProgram({
      "/v/src/a.ts":
        "export const used = 1;\nexport const lazy = 5;\nexport const testOnly = 2;\nexport const dead = 3;\nexport const selfUsed = 4;\nexport const twice = selfUsed + 1;\nexport function __resetAForTests(): void {}\n",
      "/v/src/b.ts": 'import { used, twice } from "./a";\nexport const b = used + twice;\nvoid b;\nexport async function c(): Promise<number> {\n  const { lazy } = await import("./a");\n  return lazy + c.length;\n}\n',
      "/v/tests/a.test.ts": 'import { testOnly, __resetAForTests } from "../src/a";\nvoid [testOnly, __resetAForTests];\n',
    });
    const got = zeroReaderExports(program, "/v", (r) => r.startsWith("src/"));
    expect(got.filter((f) => !TEST_HOOK.test(nameOf(f.key)))).toEqual([
      { key: "src/a.ts::dead", testReaders: 0 },
      { key: "src/a.ts::testOnly", testReaders: 2 },
    ]);
    expect(got.map((f) => f.key)).toContain("src/a.ts::__resetAForTests");
  });

  it("★ 正控（测试共用件）：只被自己那份 `.vitest.ts` 读的、谁都不读的被点出来；别的测试读的、同文件用的不点", () => {
    const program = memProgram({
      "/v/tests/test-support/h.ts":
        "export const shared = 1;\nexport const ownTestOnly = 2;\nexport const dead = 3;\nexport const selfUsed = 4;\nexport const twice = selfUsed + 1;\n",
      "/v/tests/test-support/h.vitest.ts": 'import { ownTestOnly, shared } from "./h";\nvoid [ownTestOnly, shared];\n',
      "/v/tests/x.vitest.ts": 'import { shared, twice } from "./test-support/h";\nvoid [shared, twice];\n',
    });
    expect(zeroReaderSupportExports(program, "/v", isSupportFile)).toEqual([
      { key: "tests/test-support/h.ts::dead", testReaders: 0 },
      { key: "tests/test-support/h.ts::ownTestOnly", testReaders: 2 },
    ]);
  });

  it("★ 全仓：零读者导出 == 豁免（复位口 ＋ 逐条登记），两向相等", () => {
    const run = `const m = await import(${JSON.stringify(METER)}); process.stdout.write(JSON.stringify(m.zeroReaderExportsOfRepo()));`;
    const found = JSON.parse(
      execFileSync(process.execPath, ["--import", "tsx", "--input-type=module", "-e", run], {
        cwd: REPO_ROOT,
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
        maxBuffer: 16 * 1024 * 1024,
      }),
    ) as Found[];
    nonEmpty(found);
    // 复位口只在真有测试用它时豁免（连测试都不用的复位口一样是死代码）。
    const unexplained = found.filter((f) => !(TEST_HOOK.test(nameOf(f.key)) && f.testReaders > 0) && !(f.key in EXEMPT)).map((f) => `${f.key}（测试里 ${f.testReaders} 处）`);
    expect(unexplained, "这些导出产品里没人读：真没人用就删（连带只为它的测试与文案）；有理由留就进 EXEMPT 写一句为什么").toEqual([]);
    const stale = Object.keys(EXEMPT).filter((k) => !found.some((f) => f.key === k));
    expect(stale, "这几条豁免已经有产品读者 / 已经删了：从 EXEMPT 摘掉").toEqual([]);
  // 慢：全仓建一份 TS program（要类型检查器认读者），没有便宜的近路。量过：负载 3 时 3.5 s；带覆盖率 · 负载 89–150 时 62–81 s。
  //   不另给期限：用的是兜底的那一个数（`tests/test-support/wall-ceiling.ts`，vitest.config 的 testTimeout）。
  });
});
