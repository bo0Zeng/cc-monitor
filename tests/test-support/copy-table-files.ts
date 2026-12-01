/**
 * 文案表在盘上的样子：`src/shared/copy/table/` 底下按功能分的几份（`<功能>.json` ＋ `common.json`），各份互不相交，并起来就是那一张表。
 *
 * 测试里读盘只经这里（读目录只在 `tests/test-support/`）；要在浏览器里跑的 `copyPattern`（`copy-pattern.ts`）不读盘，
 * 在编译时并同一个目录。要一份份的（文案小份判据）用 [`copyTableParts`]，
 * 要整张的（按键取原文的各条判据）用 [`copyTableEntries`]。生产那一侧的并在 `src/frontend/ui/copy-table.ts` 与 `copy-core` 的构建脚本，
 * 这里另读一遍盘，不借生产读口（判据与被判的不同源）。
 */
import { sourceFiles } from "./production-sources.ts";

/** 表所在的目录（相对仓根）。 */
export const COPY_TABLE_DIR = "src/shared/copy/table";

/** 一份：名字（文件名去掉 `.json`）· 相对仓根的路径 · 原文 · 它的条目（条目的形状由调用方给）。 */
export interface CopyTablePart<E> {
  name: string;
  file: string;
  text: string;
  entries: Record<string, E>;
}

/** 目录底下每一份，照文件名排。一份都没有 ⇒ 抛（空人群上的判据恒真）。 */
export function copyTableParts<E = { zh: string }>(): CopyTablePart<E>[] {
  return sourceFiles(COPY_TABLE_DIR, { ext: ".json", shallow: true }).map((f) => ({
    name: f.file.slice(COPY_TABLE_DIR.length + 1, -".json".length),
    file: f.file,
    text: f.text,
    entries: (JSON.parse(f.text) as { entries?: Record<string, E> }).entries ?? {},
  }));
}

/** 各份的并（同一个键在两份里 ⇒ 后一份盖前一份；不相交由文案小份判据管）。 */
export function copyTableEntries<E = { zh: string }>(): Record<string, E> {
  return Object.assign({}, ...copyTableParts<E>().map((p) => p.entries)) as Record<string, E>;
}
