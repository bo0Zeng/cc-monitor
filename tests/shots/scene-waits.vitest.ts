/**
 * 截图场景只按条件等：等它要的那个元素出现、那个状态到，找不着就 ✗（这一张算没截成）。
 *
 * 为什么有这一格：按钟点等（`sleep`）的那一张在机器忙时截到的是别页、是「读取中」；`querySelector(…)?.click()` 找不着就放过，
 * 截下来的是没点开的那一页，台架照样 ✓。折叠头按正文找（`byText(button, 标题)`）：头里一带摘要，就点到别的按钮或找不着。
 * 三样都让「要等的元素改了名」这件事截成一张错图还报 ✓。
 *
 * 人群：`tests/shots/scenes/*.ts` 与 `tests/shots/kit-gallery.ts`（读目录经 `production-sources`）。
 * 判法（剥了注释的源码，按行数）：
 * - 按钟点等认三种写法：`sleep(` · `setTimeout(`（含 `new Promise((r) => setTimeout(r, N))`）· `waitForTimeout(`；`scenes/helpers.ts` 里 `sleep` 自己的定义那一行不算；
 * - `scenes/settings.ts`：没有按钟点等 · 没有挂在 DOM 查找上的 `?.` · 折叠头（「这台上的 cc-monitor」·「连接设置」）不按正文找；
 * - 别的文件现存的那三样逐份登记在 `LEDGER`，实际与登记两向相等：多一处 ⇒ 红；少了不把登记改小 ⇒ 也红。登记只许减。
 * 买不到：场景等的是不是「对的」那个元素（那要真开页：`run.mjs --only <场景>`）；`go()` 自己等页露出来、页里没有在读的骨架，
 *   它怎么等住在 `scenes/settings.ts::shown`。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { filePaths } from "../test-support/production-sources";
import { REPO_ROOT } from "../test-support/repo-root";
import { stripComments } from "../test-support/strip-comments";
import { nonEmpty } from "../test-support/non-empty";
import { copyText } from "../../src/frontend/ui/copy-table";

const SETTINGS = "tests/shots/scenes/settings.ts";
const FILES = [...filePaths("tests/shots/scenes", { ext: ".ts" }), "tests/shots/kit-gallery.ts"];

const SLEEP = /\b(sleep|setTimeout|waitForTimeout)\s*\(/;
/** `scenes/helpers.ts` 里 `sleep` 自己的定义：它里面那一个 `setTimeout` 不是一处等。 */
const SLEEP_DEF = /\bexport\s+const\s+sleep\s*=/;
// `querySelector(…)?.x` · `querySelectorAll(…)[0]?.x` · `[…].find(…)?.x` · `.filter(…)[0]?.x`
const OPTIONAL_LOOKUP = [/querySelector(All)?\s*(<[^>]*>)?\s*\(.*\)\s*(\[[^\]]*\])?\s*\?\./, /\.(find|filter)\s*\(.*\)\s*(\[[^\]]*\])?\s*\?\./];

/** 设置页上那两个折叠头（按文案键写的，与把那一句原文直接写进去的，两样都算）。 */
const said = [copyText("machinePage.cc.title"), copyText("machinePage.conn.toggle")].map((t) => `"${t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}"`);
const FOLD_BY_TEXT = new RegExp(`byText\\s*\\(.*(machinePage\\.cc\\.title|machinePage\\.conn\\.toggle|${said.join("|")})`);

interface Waits {
  sleep: number;
  optional: number;
  fold: number;
}

/** 现存的按钟点等（`sleep(` · `setTimeout(` · `waitForTimeout(`）· 查找上的 `?.` · 折叠头按正文找（按行数）。只许减：改了场景少了几处，就把这里一起改小；到 0 就删那一格 / 那一行。 */
const LEDGER: Readonly<Record<string, Partial<Waits>>> = {
  "tests/shots/kit-gallery.ts": { sleep: 11, optional: 3 },
  "tests/shots/scenes/acct.ts": { sleep: 5 },
  "tests/shots/scenes/agent.ts": { sleep: 1 },
  "tests/shots/scenes/answer.ts": { sleep: 9 },
  "tests/shots/scenes/bgwork.ts": { sleep: 7 },
  "tests/shots/scenes/compose.ts": { sleep: 25 },
  "tests/shots/scenes/drawer.ts": { sleep: 20, optional: 3 },
  "tests/shots/scenes/foldall.ts": { sleep: 18, optional: 2 },
  "tests/shots/scenes/helpers.ts": { sleep: 11 },
  "tests/shots/scenes/hidden.ts": { sleep: 15, optional: 2, fold: 1 },
  "tests/shots/scenes/history.ts": { sleep: 41, optional: 4 },
  "tests/shots/scenes/login.ts": { sleep: 19, optional: 2 },
  "tests/shots/scenes/main.ts": { sleep: 43, optional: 4 },
  "tests/shots/scenes/panels.ts": { sleep: 87, optional: 1 },
  "tests/shots/scenes/plan.ts": { sleep: 32, optional: 1 },
  "tests/shots/scenes/reading.ts": { sleep: 3, optional: 1 },
  "tests/shots/scenes/rotation.ts": { sleep: 9, optional: 2 },
  "tests/shots/scenes/said-edit.ts": { sleep: 3 },
  "tests/shots/scenes/screens.ts": { sleep: 3 },
  "tests/shots/scenes/switch.ts": { sleep: 11, optional: 2 },
  "tests/shots/scenes/tabgroup.ts": { sleep: 43 },
  "tests/shots/scenes/translate.ts": { sleep: 4 },
};

function lines(file: string): { n: number; text: string }[] {
  return stripComments(readFileSync(resolve(REPO_ROOT, file), "utf8"), "ts")
    .split("\n")
    .map((text, i) => ({ n: i + 1, text }));
}

const hits = (file: string, test: (line: string) => boolean): string[] =>
  lines(file)
    .filter((l) => test(l.text))
    .map((l) => `${file}:${l.n}  ${l.text.trim()}`);

const isSleep = (l: string): boolean => SLEEP.test(l) && !SLEEP_DEF.test(l);
const isOptionalLookup = (l: string): boolean => OPTIONAL_LOOKUP.some((re) => re.test(l));

describe("截图场景只按条件等", () => {
  it("人群里有设置那一份与别的场景", () => {
    nonEmpty(FILES);
    expect(FILES).toContain(SETTINGS);
    expect(FILES.length).toBeGreaterThan(2);
  });

  it("按钟点等认 sleep · setTimeout · waitForTimeout 三种写法，sleep 自己的定义不算", () => {
    for (const l of ["await sleep(50);", "await new Promise((r) => setTimeout(r, 50));", "await new Promise(r=>setTimeout(r,5))", "await page.waitForTimeout(300);"])
      expect(isSleep(l), l).toBe(true);
    for (const l of ["export const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));", "await waitFor(sel);", "const sleepy = 1;"])
      expect(isSleep(l), l).toBe(false);
  });

  it("设置那一份不按钟点等（没有 sleep · setTimeout · waitForTimeout）", () => {
    expect(hits(SETTINGS, isSleep)).toEqual([]);
  });

  it("设置那一份 DOM 查找找不着不放过（查找上不挂 ?.）", () => {
    expect(hits(SETTINGS, isOptionalLookup)).toEqual([]);
  });

  it("设置那一份折叠头按结构找，不按正文", () => {
    expect(hits(SETTINGS, (l) => FOLD_BY_TEXT.test(l))).toEqual([]);
  });

  it("别的场景现存的 sleep · 查找上的 ?. · 折叠头按正文找 == 登记（多一处红；少了不改登记也红）", () => {
    const got: Record<string, Partial<Waits>> = {};
    for (const f of FILES) {
      if (f === SETTINGS) continue;
      const c: Partial<Waits> = {};
      const n = { sleep: hits(f, isSleep).length, optional: hits(f, isOptionalLookup).length, fold: hits(f, (l) => FOLD_BY_TEXT.test(l)).length };
      for (const k of ["sleep", "optional", "fold"] as const) if (n[k] > 0) c[k] = n[k];
      if (Object.keys(c).length > 0) got[f] = c;
    }
    expect(got, "改小了就把 LEDGER 一起改小；多出来的那几处改成按条件等（`scenes/helpers.ts`）").toEqual(LEDGER);
  });
});
