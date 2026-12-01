/**
 * 截图台架在浏览器里跑的那几页，模块图里没有 Node 内建（`node:fs` · `path` …）。
 *
 * 为什么有这一格：场景经测试辅助一路引到读盘的那一份（`test-support/production-sources.ts` 引 `node:fs`），
 * vite 伺服时把它换成一个空壳、只在控制台警告一声，清单页一跑就抛 —— 整个台架一张图都截不出来；快检 · 门禁都不跑台架，没人看见。
 *
 * 人群：`tests/shots/` 底下页面（`.html`）与起台架的脚本（`.mjs`）里写着的每个浏览器入口（`src="/tests/shots/….ts"`：
 * 清单页 · 假适配层 · 部件图集），新加一个入口自动进来；构建用仓里那份 `vite.config.ts`，它自己的产品入口也一并进图（假适配层插在它们前头，同一页）。
 * 做法：`browser-graph.mjs` 在 Node 子进程里真跑一趟内存构建，在解析那一步记下仓里每一处引到 Node 内建的（谁引的、引了什么）。
 * 买不到：运行时才拼出来的动态 import；node_modules 里的包自己引的。
 */
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, it, expect, beforeAll } from "vitest";
import { filePaths } from "../test-support/production-sources";
import { REPO_ROOT } from "../test-support/repo-root";
import { WALL_CEILING_MS } from "../test-support/wall-ceiling";

interface Graph {
  builtins: string[];
  modules: string[];
}

/** 浏览器入口：页面与台架脚本里 `src="/tests/shots/….ts"` 的那几份（相对仓根）。 */
function shotsEntries(): string[] {
  const out = new Set<string>();
  for (const f of filePaths("tests/shots", { ext: [".html", ".mjs"], tests: true })) {
    for (const m of readFileSync(resolve(REPO_ROOT, f), "utf8").matchAll(/src="\/(tests\/shots\/[^"?]+\.ts)"/g)) out.add(m[1]);
  }
  return [...out].sort();
}

function graphOf(entries: string[]): Graph {
  const out = execFileSync(process.execPath, [resolve(REPO_ROOT, "tests/shots/browser-graph.mjs"), ...entries], {
    cwd: REPO_ROOT,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  return JSON.parse(out.trim().split("\n").at(-1) ?? "") as Graph;
}

let ENTRIES: string[] = [];
let SHOTS: Graph;
let CONTROL: Graph;
beforeAll(() => {
  ENTRIES = shotsEntries();
  SHOTS = graphOf(ENTRIES);
  CONTROL = graphOf(["tests/test-support/production-sources.ts"]);
}, WALL_CEILING_MS);

describe("截图台架的浏览器模块图里没有 Node 内建", () => {
  it("人群：清单页 · 假适配层 · 部件图集都在", () => {
    expect(ENTRIES).toEqual(expect.arrayContaining(["tests/shots/manifest.ts", "tests/shots/fake/install.ts", "tests/shots/kit-gallery.ts"]));
  });

  it("闭包里有场景与产品入口（零命中不是因为图空了）", () => {
    expect(SHOTS.modules).toEqual(expect.arrayContaining(["tests/shots/scenes/panels.ts", "tests/shots/scenes/rotation.ts", "src/frontend/ui/entry-main.ts"]));
  });

  it("正控：读盘的那一份引到 node:fs，这个记法记得到", () => {
    expect(CONTROL.builtins).toContain("tests/test-support/production-sources.ts → node:fs");
  });

  it("★ 一处都没有", () => {
    expect(SHOTS.builtins, "这几处在浏览器里跑不了：vite 换成空壳，清单页一跑就抛，整个台架截不出图").toEqual([]);
  });
});
