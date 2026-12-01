/**
 * **功能名，与一份生产文件属哪个功能**：判据读功能名只经 [`registeredFeatures`]；按功能分份的几张名单（文案表
 * `src/shared/copy/table/<功能>.json` · 出口欠账名单 `tests/frontend/ui/exit-debt/<功能>.json`）共用 [`featureOf`]，
 * 认不出 ⇒ `undefined`（归公共那一份）：
 * - 落在整包归一个功能的包里（各功能写明的各层落点；`null` = 包里那一份是公共）；
 * - 路径在功能文件夹里：按功能分文件夹的那几层 `<层>/<f>/…`，或命令表 `registry/<f>.rs`，`f` 是某个功能名。
 * 整包表与那几层只住 `feature-packages.json` 一份，后端的功能边判据（`feature_edges_guard.rs`）读同一份。
 */
import { readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

import table from "./feature-packages.json";
import { REPO_ROOT } from "./repo-root.ts";

const PACKAGES: readonly (readonly [string, string | null])[] = table.packages.map(([prefix, f]) => [prefix as string, f]);
const FOLDERS: readonly string[] = table.folders;
const REGISTRY: string = table.registry;

/**
 * 功能名，照后端登记处 `registry/mod.rs` 里 `FEATURES` 那几行的先后（vitest 读不到编进去的常量；
 * `registry/<f>.rs` 的文件名 == `FEATURES` 由后端 `inbound_structure_guards` 钉住）。一行都读不到 ⇒ 抛。
 */
export function registeredFeatures(): string[] {
  const src = readFileSync(resolve(REPO_ROOT, `${REGISTRY}mod.rs`), "utf8");
  const body = /\bFEATURES\b[^=]*=\s*&\[([\s\S]*?)\];/.exec(src)?.[1] ?? "";
  const names = [...body.matchAll(/^\s*([a-z_]+)::FEATURE,?\s*$/gm)].map((m) => m[1]!);
  if (names.length === 0) throw new Error(`${REGISTRY}mod.rs 里读不出 FEATURES 的行 —— 读法坏了`);
  return names;
}

/**
 * 后端登记处盘上的功能文件 `registry/<f>.rs`（功能名读法的对照，不写死个数）：只拼的 `mod.rs` 不算；
 * 插件绑定在 `mod.rs` 里写私有的 `mod <f>;`，不是功能文件，也不算（功能文件写 `pub(super) mod <f>;`）。
 */
export function registryFeatureFiles(): string[] {
  const dir = resolve(REPO_ROOT, REGISTRY);
  const mod = readFileSync(resolve(dir, "mod.rs"), "utf8");
  const features = new Set([...mod.matchAll(/^pub\(super\) mod ([a-z_]+);$/gm)].map((m) => m[1]!));
  const files = readdirSync(dir).filter((f) => f.endsWith(".rs") && features.has(f.slice(0, -3)));
  return files.map((f) => `${REGISTRY}${f}`);
}

/**
 * 一份 `registry/<f>.rs` 里 `needs: &[…]` 那一格的名字：认 `"<名>"` 与 `super::<名>::FEATURE.name` 两种写法；
 * 读不到那一格、或里面有别的写法 ⇒ 抛（读法坏了不许当成「没有依赖」）。
 */
export function needsOf(src: string): string[] {
  const body = /^\s*needs:\s*&\[([^\]]*)\]/m.exec(src)?.[1];
  if (body === undefined) throw new Error("读不出 needs 那一格 —— 读法坏了");
  return body
    .split(",")
    .map((t) => t.trim())
    .filter((t) => t !== "")
    .map((t) => {
      const m = /^"([a-z_]+)"$/.exec(t) ?? /^super::([a-z_]+)::FEATURE\.name$/.exec(t);
      if (m === null) throw new Error(`needs 里认不得的写法：${t}`);
      return m[1]!;
    });
}

/** 后端登记处各功能的 `needs`，交回 `"from→to"` 的集合（每个功能读它自己那一份 `registry/<f>.rs`）。 */
export function registeredNeeds(): Set<string> {
  const out = new Set<string>();
  for (const f of registeredFeatures()) {
    for (const to of needsOf(readFileSync(resolve(REPO_ROOT, `${REGISTRY}${f}.rs`), "utf8"))) out.add(`${f}→${to}`);
  }
  return out;
}

/** 公共那一份的名字（删掉任何一个功能都还要在的住这里）。 */
export const COMMON_PART = "common";

/** 一份生产文件属哪个功能；认不出（或是公共）⇒ `undefined`。`file` 相对仓根，可以带 `:行号`。 */
export function featureOf(file: string, features: ReadonlySet<string>): string | undefined {
  const path = file.replace(/:\d+$/, "");
  for (const [prefix, f] of PACKAGES) if (path.startsWith(prefix)) return f ?? undefined;
  let name: string | undefined;
  if (path.startsWith(REGISTRY) && path.endsWith(".rs")) name = path.slice(REGISTRY.length, -".rs".length);
  for (const layer of FOLDERS) {
    if (!path.startsWith(layer)) continue;
    const segs = path.slice(layer.length).split("/");
    if (segs.length > 1) name = segs[0];
  }
  return name !== undefined && features.has(name) ? name : undefined;
}
