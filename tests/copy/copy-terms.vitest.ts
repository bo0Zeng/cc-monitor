/**
 * CP2a · 术语对照表的判据。表住 `src/shared/copy/terms.json`。
 *
 * # 它治的病
 *
 * R1 禁词表说**不许出现什么**，术语表说**该说什么**；「今天只有前者 ⇒
 * 判据红了之后人只能自己编一个词」。这张表要是只靠人记着维护，会和散文一起腐 ——
 * 所以它的人群**不是本文件自己定的**：表里 `census` 的集合 == 普查量具
 * `tests/evidence/outward-copy-census.py` 的 `R1_WORDS ∪ R1_CANDIDATES`（两向）——
 * 普查加了一个禁词 / 候选词，术语表没给换法就红。新的内部词一律先进普查那两张表。
 * 普查那张表不是从本表生成的 ⇒ 相等不是恒真。
 *
 * # 它**不**判什么（诚实段）
 *
 * - 不判换法好不好（`say` 写得对不对）—— 那是人工 review。
 * - `scan: null` 的条目（单字、普通词的内部义）**机器判不了**，只登记 `noScanWhy`。
 * - 本文件只判表自己；拿表去扫文案的那一条住 `copy-table.vitest.ts`。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { REPO_ROOT } from "../test-support/repo-root.ts";
import { AUDIENCES, censusAudience, censusList, limitedHits, limitedMismatches, loadTable, loadTerms, r1Hits, scannerOf, type Term } from "./copy-support.ts";
import { nonEmpty } from "../test-support/non-empty.ts";

const CENSUS = resolve(REPO_ROOT, "tests", "evidence", "outward-copy-census.py");

function diff(a: Iterable<string>, b: Set<string>): string[] {
  return [...new Set(a)].filter((x) => !b.has(x)).sort();
}

const TIERS = new Set(["正名", "限用", "禁"]);

/** 表自己的形状问题（纯函数，死值验与正控都喂它）。 */
export function shapeProblems(terms: Term[]): string[] {
  const p: string[] = [];
  // 同一个词许登两条，只要受众不相交（界面一条禁 · 技术读者一条正名）。
  const seen = new Map<string, string[]>();
  const named = new Set(terms.filter((t) => t.tier !== "禁").map((t) => t.word));
  const overlap = (a: string, b: string): boolean => a === b || a === "all" || b === "all";
  for (const t of terms) {
    const at = `「${t.word}」`;
    if (!t.word) p.push("有一条没有 word");
    if (!(AUDIENCES as readonly string[]).includes(t.audience)) p.push(`${at} 的受众「${String(t.audience)}」不在 ui · tech · all 里`);
    const before = seen.get(t.word) ?? [];
    if (before.some((a) => overlap(a, t.audience))) p.push(`${at} 重复（受众相交）`);
    seen.set(t.word, [...before, t.audience]);
    if (!TIERS.has(t.tier)) p.push(`${at} 的 tier「${t.tier}」不在三档里`);
    if (!t.source) p.push(`${at} 没写出处`);
    if (t.tier === "正名" && !t.meaning) p.push(`${at} 是正名却没写 meaning`);
    if (t.tier === "限用" && !t.context) p.push(`${at} 是限用词却没写许说的语境（R1b 第 1 条）`);
    // 限用词要有认法正则（文案表那一侧按它核 `limited`）；别的档不许带。
    if (t.tier === "限用" && !t.tally) p.push(`${at} 是限用词却没写 tally（R1b 第 3 条）`);
    if (t.tier !== "限用" && t.tally !== undefined) p.push(`${at} 不是限用词却带了 tally`);
    if (t.tier === "禁") {
      if (!t.say) p.push(`${at} 是禁词却没写换成什么（say）`);
      if (t.points !== undefined && !named.has(t.points))
        p.push(`${at} 的 points「${t.points}」不是表里的正名或限用词 —— 换法指向了一个没登记的词`);
      if (t.scan === undefined) p.push(`${at} 没写 scan（判不了就写 null 并给 noScanWhy）`);
      if (t.scan === null && !t.noScanWhy) p.push(`${at} scan 为 null 却没说为什么判不了`);
    } else {
      if (t.scan) p.push(`${at} 不是禁词却带了 scan —— R1 会把它扫红`);
      if (t.points !== undefined) p.push(`${at} 不是禁词却带了 points`);
    }
    const rx = (() => {
      try {
        return scannerOf(t);
      } catch (e) {
        p.push(`${at} 的 scan 编不过：${String(e)}`);
        return null;
      }
    })();
    if (rx) {
      for (const ex of t.examples ?? [t.word])
        if (!rx.test(ex)) p.push(`${at} 的 scan 扫不到样例「${ex}」—— 死正则`);
      for (const ce of t.counterExamples ?? [])
        if (rx.test(ce)) p.push(`${at} 的 scan 误中了反例「${ce}」`);
    }
  }
  return p;
}

describe("CP2a · 术语对照表", () => {
  const terms = loadTerms();
  const py = readFileSync(CENSUS, "utf8");

  it("表的形状：三档 · 禁词有换法且换法指向登记过的词 · 扫描正则不死、不误中反例", () => {
    nonEmpty(terms);
    expect(shapeProblems(terms)).toEqual([]);
  });

  it("★ 换法里不夹禁词：每条的 say 照它自己说的去写，就不能又写出别的禁档词", () => {
    const terms = loadTerms();
    const p: string[] = [];
    for (const t of terms) {
      const said = (t.say ?? "").replace(/\{[^}]*\}/g, "");
      const hits = r1Hits(said, terms).filter((w) => w !== t.word);
      if (hits.length) p.push(`${t.word} 的换法里夹着禁词 ${hits.join(" · ")}`);
    }
    expect(p).toEqual([]);
  });

  it("三档都有人（任何一档被清空，R1 / R1b 那一侧就空转）", () => {
    const tiers = new Set(terms.map((t) => t.tier));
    expect([...tiers].sort()).toEqual(["正名", "禁", "限用"].sort());
  });

  it("★ 表里 census 的集合 == 普查的 R1 禁词表 ∪ R1 候选（两向），且 R1 禁词表里的每一个都在禁档", () => {
    const r1 = censusList(py, "R1_WORDS");
    const cand = censusList(py, "R1_CANDIDATES");
    // 正控：抽取器真的读到了两张表（锚两个一定在的名字）。
    expect(r1, "没从普查里抽出 R1_WORDS —— 抽取器坏了，下面的相等会变成空集对空集").toContain("daemon");
    expect(cand, "没从普查里抽出 R1_CANDIDATES").toContain("tmux");
    const ours = terms.filter((t) => t.census !== undefined).map((t) => t.census as string);
    const theirs = new Set([...r1, ...cand]);
    expect(diff(theirs, new Set(ours)), "普查有、术语表没给处置").toEqual([]);
    expect(diff(ours, theirs), "术语表写了 census 名，普查里没有（改名了？）").toEqual([]);
    const byCensus = new Map(terms.map((t) => [t.census, t]));
    const notBanned = r1.filter((w) => byCensus.get(w)?.tier !== "禁");
    expect(notBanned, "R1 禁词表里的词在术语表里不是禁档").toEqual([]);
  });

  it("★ 普查的 R1_AUDIENCE == 术语表 census 那几条的受众（两向：名字集合相等 · 每个名字的受众相等）", () => {
    const aud = censusAudience(py);
    expect(aud.get("daemon"), "没从普查里抽出 R1_AUDIENCE —— 下面的相等会变成空集对空集").toBeDefined();
    const names = new Set([...censusList(py, "R1_WORDS"), ...censusList(py, "R1_CANDIDATES")]);
    expect(diff(names, new Set(aud.keys())), "R1 两张表里有、R1_AUDIENCE 没登受众").toEqual([]);
    expect(diff(aud.keys(), names), "R1_AUDIENCE 登了、R1 两张表里没有").toEqual([]);
    const off = terms
      .filter((t) => t.census !== undefined && aud.get(t.census) !== t.audience)
      .map((t) => `${t.census}：普查 ${aud.get(t.census!)} · 术语表 ${t.audience}`);
    expect(off).toEqual([]);
  });

  it("CP1 判不了的两条都有了答案（ccm · in-place 都是限用，并写明语境）", () => {
    const ccm = terms.find((t) => t.word === "ccm");
    const inPlace = terms.find((t) => t.word === "in-place");
    expect(ccm?.tier).toBe("限用");
    expect(inPlace?.tier).toBe("限用");
    expect(ccm?.context && inPlace?.context).toBeTruthy();
    // 〔「继续叫卸载ccm」〕那条 ask 结案了，不许再挂着。
    expect(ccm?.ask, "ccm 条的 ask 已结案，删掉").toBeUndefined();
  });

  /**
   * **限用词逐条声明**（「限用不是放行」· `§5.7` 第 4 步）：文案表里每一条用到限用词的，
   * 自己在 `limited` 里写明用了哪几个 —— 写的人当场对着 context 看一眼语境。
   * 两向：用了没写红、写了没用也红；两侧异源（声明是人写的，命中是 `tally` 正则扫的）。
   */
  it("★ 限用词逐条声明：每条文案的 tally 命中集合 == 它自己的 limited", () => {
    const table = loadTable();
    const limited = terms.filter((t) => t.tier === "限用");
    nonEmpty(limited);
    expect(
      Object.values(table).some((e) => (e.limited ?? []).length > 0),
      "文案表里一条声明了限用词的都没有 —— 下面的两向相等零命中地绿",
    ).toBe(true);
    expect(limitedMismatches(terms, table), "限用词声明与文案对不上：用了就想想这句话该不该这么说（R1b），确认后写进那一条的 limited").toEqual([]);
  });
});

describe("CP2a · 术语表判据自己会不会死（正控）", () => {
  const base: Term = { word: "daemon", tier: "禁", audience: "ui", say: "后端。", scan: { re: "daemon", flags: "i" }, source: "x" };

  it("禁词不给换法 / 换法指向没登记的词 / 死正则 / 误中反例 —— 各红一次", () => {
    expect(shapeProblems([{ ...base, say: undefined }]).join()).toMatch(/没写换成什么/);
    expect(shapeProblems([{ ...base, points: "不存在的词" }]).join()).toMatch(/不是表里的正名或限用词/);
    expect(shapeProblems([{ ...base, scan: { re: "daem0n", flags: "" } }]).join()).toMatch(/死正则/);
    expect(shapeProblems([{ ...base, counterExamples: ["daemon"] }]).join()).toMatch(/误中了反例/);
    expect(shapeProblems([{ word: "tmux", tier: "限用", audience: "all", source: "x" }]).join()).toMatch(/许说的语境/);
    expect(shapeProblems([{ word: "tmux", tier: "限用", audience: "all", source: "x", context: "y" }]).join()).toMatch(/tally/);
    expect(shapeProblems([{ ...base, tally: { re: "x", flags: "" } }]).join()).toMatch(/不是限用词却带了/);
  });

  it("受众：缺了 · 不在三档里 · 同词两条受众相交 —— 各红一次；ui 与 tech 各一条放过", () => {
    expect(shapeProblems([{ ...base, audience: undefined as never }]).join()).toMatch(/受众/);
    expect(shapeProblems([{ ...base, audience: "dev" as never }]).join()).toMatch(/受众/);
    const tech: Term = { word: "daemon", tier: "正名", audience: "tech", meaning: "守护进程", source: "x" };
    expect(shapeProblems([base, tech])).toEqual([]);
    expect(shapeProblems([base, { ...tech, audience: "all" }]).join()).toMatch(/重复/);
    expect(shapeProblems([base, { ...tech, audience: "ui" }]).join()).toMatch(/重复/);
  });

  it("禁档只扫它的受众：ui 的只扫界面 · tech 的只扫技术读者 · all 两边都扫；不给受众（核换法）全扫", () => {
    const tech: Term = { ...base, word: "回话", audience: "tech", scan: { re: "回话", flags: "" } };
    const all: Term = { ...base, word: "回包", audience: "all", scan: { re: "回包", flags: "" } };
    const t = [base, tech, all];
    expect(r1Hits("daemon 回话 回包", t, "ui")).toEqual(["daemon", "回包"]);
    expect(r1Hits("daemon 回话 回包", t, "tech")).toEqual(["回话", "回包"]);
    expect(r1Hits("daemon 回话 回包", t)).toEqual(["daemon", "回话", "回包"]);
  });

  it("限用词声明真在核：漏写 · 多写 · 写了非限用词各红一次，占位符名不算", () => {
    const t: Term = { word: "tmux", tier: "限用", audience: "all", source: "x", tally: { re: "\\btmux\\b", flags: "i" } };
    expect(limitedHits([t], "在 Tmux 里")).toEqual(["tmux"]);
    expect(limitedHits([t], "{tmux} 会话")).toEqual([]);
    const ok = { "a.b.c": { kind: "body", zh: "tmux 会话", args: [], limited: ["tmux"] } };
    expect(limitedMismatches([t], ok)).toEqual([]);
    expect(limitedMismatches([t], { "a.b.c": { kind: "body", zh: "tmux 会话", args: [] } }).join()).toMatch(/没写/);
    expect(limitedMismatches([t], { "a.b.c": { kind: "body", zh: "会话", args: [], limited: ["tmux"] } }).join()).toMatch(/其实没有/);
    expect(limitedMismatches([t], { "a.b.c": { kind: "body", zh: "会话", args: [], limited: ["daemon"] } }).join()).toMatch(/不是限用词/);
  });

  it("普查抽取器在合成语料上抽得出东西", () => {
    const py = 'X = 1\nR1_WORDS = [\n    ("daemon", re.compile(r"daemon")),\n]\n';
    expect(censusList(py, "R1_WORDS")).toEqual(["daemon"]);
    const aud = 'X = 1\nR1_AUDIENCE = {\n    "daemon": "ui",\n    "回包": "all",\n}\n';
    expect([...censusAudience(aud)]).toEqual([
      ["daemon", "ui"],
      ["回包", "all"],
    ]);
  });
});
