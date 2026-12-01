/**
 * 轮换的词（产品里不出现「抢回」「兜底」「身份」这类说法）。
 *
 * # 判什么
 *
 * 1. 退役的旧词不出现在 `beRotation.*`，也不出现在轮换的 skill 里：抢回 · 兜底 · 封顶 · 单段预算 · 触发 · 无号可换 · 规则 · 身份 · 只当备用 · 例外。
 * 2. 轮换的 skill 里没有第二人称（文案表那一侧由 `copy-rules` 的 C-W19 逐条扫，这里不重判）。
 * 3. 账号额度与轮换两份 skill 的手写部分（生成段标记之外）用标准技术用语：不出现项目自造的说法（回包 · 再发无害 · 中转 · 这台 …），
 *    「号」只出现在账号 · 编号这类词里，也没有第二人称。生成段由命令登记处现打，不在这里判。
 *
 * # 不判什么
 *
 * - 句子通不通顺：读法靠审截图。
 * - 标点（完整句子用「，；。」，「 · 」只留给并列短词）：机器分不清哪一处是句子，靠审读。
 * - 策略文件自己的字（声明里的标签与说明）：后端照 `src/shared/accounts/rotation/form-words.json` 判，界面提示「说明写法不合规」。
 */
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { loadTable } from "./copy-support.ts";

const entries: Record<string, { zh: string }> = loadTable();
const be = Object.keys(entries).filter((k) => k.startsWith("beRotation."));

const RETIRED = ["抢回", "兜底", "封顶", "单段预算", "触发", "无号可换", "规则", "身份", "只当备用", "例外"];

describe("轮换的词", () => {
  it("★ 退役的旧词不出现在 beRotation.*", () => {
    const hits = be.flatMap((k) => RETIRED.filter((w) => entries[k].zh.includes(w)).map((w) => `${k}: ${w}`));
    expect(hits).toEqual([]);
  });
});

describe("轮换的 skill", () => {
  it("★ SKILL.md 里没有退役的旧词、没有第二人称", async () => {
    const { REPO_ROOT } = await import("../test-support/repo-root.ts");
    const text = readFileSync(`${REPO_ROOT}/src/shared/accounts/rotation/SKILL.md`, "utf8");
    expect(RETIRED.filter((w) => text.includes(w))).toEqual([]);
    expect(/你|您/.test(text)).toBe(false);
  });
});

/**
 * 两份 skill 的手写行文：去掉 `<!-- 名（生成物…） -->` … `<!-- /名 -->` 之间的生成段，
 * 也去掉围栏代码块（策略代码与脚本原样的输出，字照程序，不照行文改）。
 */
function handWritten(text: string): string {
  return text
    .replace(/<!-- ([^：（\s]+)[^>]*生成物[^>]*-->[\s\S]*?<!-- \/\1 -->/g, "")
    .replace(/^```[^\n]*\n[\s\S]*?^```$/gm, "");
}

/**
 * 项目自造、对外要换成标准用语的说法（照术语决定 11-29）；「停发」不算「暂停发送」里那两个字。
 * 写成一串再拆：界面那一侧还有几条恰好是这几个词，单写成字面量会被 `copy-test-literals` 当成抄了文案。
 */
const COINED: [string, RegExp][] = "回包 再发无害 目标态 中转 远端 这台 那台 此机 该机 本台 一判 额度账 分档 五档"
  .split(" ")
  .map((w): [string, RegExp] => [w, new RegExp(w)]);
COINED.push(["停发（不算暂停发送）", /(?<!暂)停发/]);

/** 「号」只许出现在这些词里（账号 · 编号 · 行号 …）；单用、指账号的「号」要写成「账号」。 */
const BARE_HAO = /(?<![账编序型符括引逗句分冒信记行])号/g;

const SKILLS = ["src/shared/accounts/quota/SKILL.md", "src/shared/accounts/rotation/SKILL.md"];

describe("账号额度与轮换的 skill 用标准用语", () => {
  it("★ 手写部分没有自造说法、没有单用的「号」、没有第二人称", async () => {
    const { REPO_ROOT } = await import("../test-support/repo-root.ts");
    const hits = SKILLS.flatMap((rel) => {
      const text = handWritten(readFileSync(`${REPO_ROOT}/${rel}`, "utf8"));
      // 剥过生成段与代码块，行号已不是原文的行号：报那一行的开头，照它在原文里找。
      return text.split("\n").flatMap((line) => {
        const at = `${rel}「${line.slice(0, 24)}」`;
        return [
          ...COINED.filter(([, re]) => re.test(line)).map(([w]) => `${at}: ${w}`),
          ...[...line.matchAll(BARE_HAO)].map(() => `${at}: 号`),
          ...(/你|您/.test(line) ? [`${at}: 第二人称`] : []),
        ];
      });
    });
    expect(hits).toEqual([]);
  });

  it("量具自检：生成段剥得掉，手写部分留着；「号」只认单用的", () => {
    const sample = "换号前\n<!-- 命令：rotation-*（生成物：照现打） -->\n回包\n<!-- /命令 -->\n回包后";
    const kept = handWritten(sample);
    expect(kept.includes("换号前")).toBe(true);
    expect(kept.includes("回包后")).toBe(true);
    expect(kept.split("回包").length - 1).toBe(1);
    expect(handWritten("前\n```text\n回包\n```\n后").includes("回包")).toBe(false);
    expect([..."账号 编号 行号 号".matchAll(BARE_HAO)].length).toBe(1);
    const stop = COINED[COINED.length - 1][1];
    expect([stop.test("暂停发送"), stop.test("旧写法：已停发。")]).toEqual([false, true]);
  });
});
