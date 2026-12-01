/**
 * `run.mjs --from <文件…>` 的参数：只截这几份场景文件定义的场景（路径相对 `tests/shots/`）。
 * 照 `plan.py <仓根> --shots` 印的那一行收：`PLAN-SHOTS:` 打头照收（整行当一个参数也拆得开）· `all` ⇒ 全部 · 空 ⇒ 一张不截。
 * 网页场景归哪份文件住 `scenes/index.ts`（`SCENE_FILES`）；文件窗口那几张归 `FILEWIN_FILE`；两样合起来 == 门禁影响表的截图组（判据核）。
 * 判据：`from.vitest.ts`。
 */
import { readFileSync } from "node:fs";
import path from "node:path";

/** 文件窗口那几张场景住的文件（相对 `tests/shots/`）。 */
export const FILEWIN_FILE = "filewin.mjs";

/** `--from` 后面那几个参数 ⇒ `null`（全部）或文件列表（空 ＝ 一张不截）。 */
export function parseFrom(tokens) {
  const words = tokens.flatMap((t) => t.split(/\s+/)).filter(Boolean);
  const files = words[0] === "PLAN-SHOTS:" ? words.slice(1) : words;
  return files.includes("all") ? null : files;
}

/** 门禁影响表（`tests/scripts/gate-affected/map`）里截图组列的场景文件：`--from` 认得的就是这几份。 */
export function shotFiles(repo) {
  const map = readFileSync(path.join(repo, "tests/scripts/gate-affected/map"), "utf8");
  return [...new Set([...map.matchAll(/^@shot-\S+(.*)$/gm)].flatMap((m) => m[1].split(/\s+/).filter(Boolean)))];
}

/** 点了名、截图组里却没有的。 */
export function unknownFiles(from, known) {
  return (from ?? []).filter((f) => !known.includes(f));
}
