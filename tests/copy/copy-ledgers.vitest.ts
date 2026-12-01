/**
 * 两条文案判据挂进 `npm test`：**CP1 存疑带裁决台账（两向集合相等）· CP2 全仓对外字面量零条（带正控）**。
 *
 * # 为什么两条住一个文件
 *
 * 两条的人群都借普查 `tests/evidence/outward-copy-census.py`，整仓扫一遍。
 * 云端 windows runner（4 核）上几趟整仓扫挤在一起会撞期限（CI 37848630512 第一趟）
 * ⇒ 一个进程、一趟普查（`tests/evidence/CP-copy-judges.py`）出两份读数。
 * ⚠ 别拆成几个文件、也别在别的测试里另起这份量具：每多一个文件就多一趟并行的整仓扫。
 *
 * # 判得了 / 判不了
 *
 * 没有 python3 / python 的机器上**判不了**（`console.warn` 说出来，**不是绿**），只认「量具跑不起来」这一条具名理由。
 */
import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { REPO_ROOT } from "../test-support/repo-root.ts";

const EV = resolve(REPO_ROOT, "tests", "evidence");
const RUNNER = resolve(EV, "CP-copy-judges.py");
const CENSUS = resolve(EV, "outward-copy-census.py");
const CP1_METER = resolve(EV, "copy-verdicts.py");
const CP1_LEDGER = resolve(EV, "copy-verdicts.tsv");

type Cp1Report = {
  ok: boolean;
  band: number;
  ledger: number;
  missing: number;
  extra: number;
  problems: string[];
  probe_ok: boolean;
  probe_got: string[];
  missing_sample: string[];
  extra_sample: string[];
};
type Cp2Report = {
  ok: boolean;
  literals: string[];
  literal_count: number;
  via_table: number;
  is_copy_text: Record<string, boolean>;
  static_faces: string[];
  probe: string[];
  scope_files: number;
  scope_files_floor: number;
  empty: boolean;
  english_said: string[];
  english_said_extra: string[];
  english_said_gone: string[];
  english_said_probe: string[];
};
type Reports = { CP1: Cp1Report; CP2: Cp2Report };

let memo: { reports: Reports | null; why: string } | undefined;
/** 一趟普查出两份读数；本文件里每条都读这同一份。量具「不相等」退 1、空转退 3（照样吐 JSON）⇒ 非零退出码要接住。 */
function reports(): { reports: Reports | null; why: string } {
  memo ??= runOnce();
  return memo;
}

function runOnce(): { reports: Reports | null; why: string } {
  const tried: string[] = [];
  // Windows 的 runner 上常常只有 `python` 没有 `python3` ⇒ 两个名字都试。
  for (const py of ["python3", "python"]) {
    let raw: string | undefined;
    try {
      raw = execFileSync(py, [RUNNER, "--json"], {
        cwd: REPO_ROOT,
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
        // 故意给一个不是 UTF-8 的输出编码（Windows 上 python 的默认就是这一类）：量具自己钉 UTF-8，钉没钉住这里当场看得出。
        env: { ...process.env, PYTHONIOENCODING: "cp1252", PYTHONUTF8: "0" },
      });
    } catch (e) {
      const err = e as { stdout?: string; stderr?: string; code?: string; status?: number };
      if (typeof err.stdout === "string" && err.stdout.trim().startsWith("{")) raw = err.stdout;
      // 起得来、跑到半路崩了（印不出汉字也是这一形）⇒ 量具坏了，不是「这台量不了」：当场红。
      // 只认 python 自己的崩溃栈：Windows 上那个只会提示去商店装的 `python3` 替身也是非零退出，那是「没有这个名字」，接着试下一个。
      else if (/Traceback \(most recent call last\)/.test(String(err.stderr ?? ""))) throw new Error(`量具没吐 JSON（${py}）：${String(err.stderr ?? e).slice(-400)}`);
      else tried.push(`${py}: ${String(err.code ?? err.status ?? e)}`);
    }
    if (raw !== undefined) return { reports: JSON.parse(raw.trim().split("\n").pop()!) as Reports, why: "" };
  }
  return { reports: null, why: `量具跑不起来（${tried.join(" · ")}）` };
}

/** 用例上下文里本文件用到的那一样（vitest 的 `ctx.skip` 抛出、停下这条用例，记成跳过）。 */
type Skipper = { skip: (note?: string) => void };

/**
 * 判不了那一格：只认具名理由「量具跑不起来」，经 `ctx.skip` 记成**跳过**（不是通过）。→ 判得了时的读数。
 * `skip` 没停下用例（不该发生）⇒ 抛出，不往下走。
 */
export function readOrSkip(ctx: Skipper, tag: string, got: { reports: Reports | null; why: string } = reports()): Reports {
  if (got.reports !== null) return got.reports;
  expect(got.why.startsWith("量具跑不起来"), got.why).toBe(true);
  ctx.skip(`${tag}: 判不了 —— ${got.why}`);
  throw new Error(`${tag}: skip 没停下用例`);
}

it("判不了：经 ctx.skip 记成跳过、用例不往下走；判得了：原样交读数", () => {
  const calls: string[] = [];
  const stop = new Error("停下");
  const ctx: Skipper = {
    skip: (note) => {
      calls.push(note ?? "");
      throw stop;
    },
  };
  expect(() => readOrSkip(ctx, "CP1", { reports: null, why: "量具跑不起来（python3: ENOENT）" })).toThrow(stop);
  expect(calls).toEqual(["CP1: 判不了 —— 量具跑不起来（python3: ENOENT）"]);
  const r = {} as Reports;
  expect(readOrSkip(ctx, "CP1", { reports: r, why: "" })).toBe(r);
  expect(calls.length).toBe(1);
});

// 慢：一趟普查把整仓生产源码扫一遍（两条判据共用这一趟），扫法本身是逐文件跑一串出口正则，没有便宜的近路。
//   量过：负载 3 时 4.4 s（扫 4.2 s）；带覆盖率 · 高负载时 36–58 s。不另给期限：用兜底的那一个数（`tests/test-support/wall-ceiling.ts`）。

it("量具 · 台账 · 人群的定义都在盘上", () => {
  for (const f of [RUNNER, CENSUS, CP1_METER, CP1_LEDGER]) {
    expect(existsSync(f), f).toBe(true);
  }
});

/**
 * CP1（首条）：**存疑带逐条裁决台账 == 普查今天的存疑带**，两向集合相等。
 *
 * ## 它治的病
 *
 * 普查把对外文案分成「主集」与「存疑带」（先算成变量再交出去、或装进要人读才知道语义的字段里 —— 静态扫描分不出上不上界面）。
 * 存疑带「**对账开工前必须逐条裁完**」，裁完的结果住 `copy-verdicts.tsv`（一条一行：住址 · 原文 · 裁词 · 依据）。
 * 台账是一次性裁出来的，**源码会一直长**：有人往 `src/` 加一句 `let msg = format!("…")` 再 `Err(msg)`，
 * 它就进了存疑带、却没人裁。⇒ **普查有、台账没有** 红（新文案没裁）；**台账有、普查没有** 也红（删改了文案台账没跟）。
 * 人群定义住普查脚本（本条**不抄**它的正则），相等判定住 `copy-verdicts.py`。
 *
 * ## 不判什么（诚实段）
 *
 * - **不判裁得对不对**：只判人群相等、裁词在四档里、依据以 `[不对外]/[对外]/[可达存疑]` 开头（口径住量具头注四、五段，靠人复核）。
 * - **身份键不含行号**（文件 · 原文全文 · 同文件同文第几次）：只改行号不红；同一文件里把同一句话挪个位置也不红。
 * - **主集那 2 千条不归本条管**，本条只管存疑带。
 */
describe("CP1 · 存疑带裁决台账与普查两向相等", () => {
  it(
    "台账人群 == 普查存疑带：一条不多、一条不少，每行裁词都在四档里",
    (ctx) => {
      const report = readOrSkip(ctx, "CP1").CP1;
      // 反空真：正控在量具那边（临时树里现造恰好一句存疑带样本，普查必须恰好认出它，没过即退 3）。
      // 不设条数地板：抽表抽对了存疑带本来就该变小，地板会把「抽对了」读成「尺子坏了」。
      expect(report.probe_ok, `正控没过：普查在临时树里认出的是 ${JSON.stringify(report.probe_got)} ⇒ 普查空转`).toBe(true);
      expect(report.band).toBeGreaterThan(0);
      expect(
        report.missing_sample,
        `普查里有 ${report.missing} 条存疑带文案**台账没裁**（新加的文案？）。` +
          "去 tests/evidence/copy-verdicts.tsv 补一行裁词，口径见 copy-verdicts.py 头注。",
      ).toEqual([]);
      expect(
        report.extra_sample,
        `台账里有 ${report.extra} 行**普查已经没有了**（文案删了/改了字）。去台账删掉或按新原文改。`,
      ).toEqual([]);
      expect(report.problems, report.problems.join("\n")).toEqual([]);
      expect(report.ledger).toBe(report.band);
      expect(report.ok).toBe(true);
    },
  );
});

/**
 * CP2 · 全量抽表的终态：**全仓对外字面量零条**。
 *
 * ## 要求住址
 *
 * - 「**所有对外文案与报错都从一张表来**（结构化的 key → 文本，插值点留在表里）」；
 * - 决定 2「**一份文件，两侧各读，零转换**」—— 前端 · 后端 · 子 crate 都读同一张表（`src/shared/copy/table/` 底下各份的并）。
 *
 * ## 它治的病
 *
 * 抽完的文件悄悄长回一句中文字面量（别的路照老习惯写）。「表 ↔ 引用两向相等」（`copy-table.vitest.ts`）看不见它 —— 那条只管已经进表的。
 * 人群借普查（主集里 `via=literal` 的）与 CP1 台账（存疑带里不是 `[不对外]` 的），口径住 `CP-copy-judges.py` 头注。
 *
 * ## 不判什么（诚实段）
 *
 * - 登记例外（console / tracing / panic / 预备队 / cc-bus 注入 / 台账 `[不对外]`）不在人群里 —— 该不该是例外，归普查与台账的口径。
 * - 契约错的英文诊断（`common/contract.rs::malformed_said`）不在人群里 —— 它们该不该是英文靠人复核。
 * - 零条当不了反空真 ⇒ 正控在下面几条：取文口调用认得出、纯符号串认得出、CSS / 入口 HTML 认得出、临时树里现造的那一句恰好认得出、射程文件数过地板。
 */
describe("CP2 · 全仓对外字面量零条", () => {
  it("★ 零条：一句对外字面量都没有（要说的话从文案表取）", (ctx) => {
    const report = readOrSkip(ctx, "CP2").CP2;
    expect(report.empty, "正控没过（取文口调用 0 条 / 射程文件数不到地板 / 探针没认对）—— 普查空转").toBe(false);
    expect(
      report.literals,
      `源码里有 ${report.literal_count} 句对外字面量：改成 copyText(key) / copy_text(key) 取文（src/shared/copy/table/ 底下取它的那个功能那一份）；` +
        "调用方是我们自己代码的契约错走 common::contract::malformed_said(英文诊断)。逐条见 CP-copy-judges.py --list。",
    ).toEqual([]);
    expect(report.ok).toBe(true);
  });

  it("正控：普查认得纯符号串（「符号也进表」）、也读得出出口里的取文口调用（普查读表）", (ctx) => {
    const r = readOrSkip(ctx, "CP2");
    expect(r.CP2.is_copy_text).toEqual({
      "✕": true,
      "↗": true,
      " · ": true,
      "—": true,
      关闭: true,
      "{…}：{…}": false, // 只有标点与插值的排版模板不算（登记的缺口）
      x: false,
    });
    expect(r.CP2.via_table, "出口里一条 copyText / copy_text 都没认出来 —— 普查读表那一格瞎了").toBeGreaterThan(0);
  });

  it("正控：普查认得 CSS 的 content:（解 CSS 转义）与入口 HTML 的静态文本；注释 · 脚本 · var(--x) 不算", (ctx) => {
    const r = readOrSkip(ctx, "CP2");
    expect(r.CP2.static_faces).toEqual([
      "css.content:body:▸ ",
      "css.content:body:✓",
      "html.text:body:正文",
      "html.text:title:某窗口",
    ]);
  });

  it("正控：同一套人群定义在一棵现造的临时树里恰好认出那一条字面量（经表取文的那一句不算）；射程文件数过地板", (ctx) => {
    const r = readOrSkip(ctx, "CP2");
    expect(r.CP2.probe).toEqual(["探针：这一句是对外字面量 {}"]);
    expect(r.CP2.scope_files).toBeGreaterThanOrEqual(r.CP2.scope_files_floor);
  });
});

/**
 * CP2 · 英文 said：后端 `Said::new("码", format!("…"))` 且格式串不含汉字 —— 给人的那一句是英文、不从文案表来，
 * 上面「零条」看不见它（普查只数带汉字的）。量具另数这一格（`english_said`），欠账住 `CP-copy-judges.py` 的 `ENGLISH_SAID_DEBT`。
 *
 * ## 不判什么（诚实段）
 *
 * - 只认 `Said::new(码, format!(…))` 这一形：先把英文串赋给变量再交 · 经 `said(&format!(…))` 一类转一手的看不见。
 * - 按（文件 · 格式串）认，不按次数：同一份文件里同一句多一处不红。
 * - 契约错（`malformed_said`，调用方是我们自己的代码）本来就是英文诊断，不是这一形。
 */
describe("CP2 · 英文 said 只许是欠账里的那几处", () => {
  it("★ 欠账外一处都不多 · 欠账里的每一处都还在（改好了就删那一行）", (ctx) => {
    const r = readOrSkip(ctx, "CP2").CP2;
    expect(r.english_said_extra, "这几处给人的那一句是英文：改成从文案表取（copy_text + Said::with_raw 把原话进详情）；是契约错的走 malformed_said").toEqual([]);
    expect(r.english_said_gone, "欠账里这几处已经不在了 —— 从 CP-copy-judges.py 的 ENGLISH_SAID_DEBT 删掉").toEqual([]);
  });

  it("正控：临时树里现造的一句英文 said 恰好认得出（带汉字的 · 经 malformed_said 的 · 经表取文的不算）", (ctx) => {
    const r = readOrSkip(ctx, "CP2").CP2;
    expect(r.english_said_probe).toEqual(["src/backend/probe.rs\tprobe failed: {e}"]);
    expect(r.english_said.length, "真树里一处都没认出来 —— 欠账非空时这一格不该是空的").toBeGreaterThan(0);
  });
});
