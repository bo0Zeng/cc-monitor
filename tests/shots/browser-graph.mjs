/**
 * 对几个浏览器入口真跑一趟内存构建（仓里那份 `vite.config.ts`，`write: false`，不碰 `.build/`），
 * 往标准输出打一行 JSON：`{ builtins: ["<引的文件> → <内建>"…], modules: ["<进了模块图的仓里文件>"…] }`。
 *
 *   node tests/shots/browser-graph.mjs <入口（相对仓根）…>
 *
 * 由 `browser-graph.vitest.ts` 在 Node 子进程里起（那份判据落在 jsdom 那一组，jsdom 里起不了 esbuild）。
 * 只记仓里的文件引的内建；node_modules 里的包自己引的不记。
 */
import { mkdtempSync, rmSync } from "node:fs";
import { builtinModules } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const entries = process.argv.slice(2);
if (entries.length === 0) {
  console.error("要至少一个入口");
  process.exit(2);
}

const BUILTIN = new Set(builtinModules);
const isBuiltin = (id) => id.startsWith("node:") || BUILTIN.has(id) || BUILTIN.has(id.split("/")[0]);
const rel = (id) => path.relative(repo, id.split("?")[0]).split(path.sep).join("/");

const cacheDir = mkdtempSync(path.join(tmpdir(), "browser-graph-"));
const builtins = new Set();
const modules = new Set();
const spy = {
  name: "browser-graph-spy",
  enforce: "pre",
  resolveId(source, importer) {
    if (!isBuiltin(source)) return null;
    if (importer && !importer.includes("/node_modules/")) builtins.add(`${rel(importer)} → ${source}`);
    return { id: source, external: true };
  },
  moduleParsed(info) {
    if (!info.id.includes("/node_modules/") && !info.id.startsWith("\0")) modules.add(rel(info.id));
  },
};
try {
  await build({
    root: repo,
    configFile: path.join(repo, "vite.config.ts"),
    logLevel: "silent",
    // 缓存落系统临时目录：不往仓里写，也不往可能与别的工作树共用的 node_modules 里写。
    cacheDir,
    build: { write: false, rollupOptions: { input: Object.fromEntries(entries.map((e, i) => [`graph${i}`, path.join(repo, e)])) } },
    plugins: [spy],
  });
} finally {
  rmSync(cacheDir, { recursive: true, force: true });
}
console.log(JSON.stringify({ builtins: [...builtins].sort(), modules: [...modules].sort() }));
