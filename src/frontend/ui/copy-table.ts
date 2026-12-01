/**
 * 对外文案的**唯一取文口**（「要引入一层文案表。把文本都抽出来解耦」）。
 *
 * **单一来源**：`src/shared/copy/table/` 底下按功能分的几份（各份互不相交，并起来就是那一张表）。前端经这里
 * 把目录拼成一张；Rust 侧由 `copy-core` 的构建脚本并同一个目录、编译期内嵌（决定 2：两侧各读同一份，不是两份表加一条对拍）——
 * Rust 读口是 `src/common/copy-core` 的 `copy_text`（monitor · 常驻后端 · creds-core 共用）。
 * 这里不点名功能：加一个功能只多一份 JSON。一条怎么变成一句住 `copy-fill.ts`。
 *
 * 用法：`copyText("sessionOpen.attached.body", { machine, at })`。
 * - key 必须是**字面量**：`tests/copy/copy-table.vitest.ts` 靠静态读调用点来做「表 ↔ 引用」两向相等，
 *   算出来的 key 它看不见 ⇒ 那条判据会直接报红，不会放过。
 * - 参数只递**命名**参数，与表里 `args` 相等；不在调用方拼接任何文字（决定 3）。
 */
import { fillCopy, type CopyArgs, type CopyEntry } from "./copy-fill";

export type { CopyArgs } from "./copy-fill";

/** 键对不对不靠类型：`tests/copy/copy-table.vitest.ts` 把每个调用点的字面量键与表两向对拍。 */
export type CopyKey = string;

const PARTS = import.meta.glob<Record<string, CopyEntry>>("../../shared/copy/table/*.json", { eager: true, import: "entries" });
const ENTRIES: Record<string, CopyEntry> = Object.assign({}, ...Object.values(PARTS));

/** 取一条对外文案、插好参数（规矩见 `copy-fill.ts::fillCopy`）。 */
export function copyText(key: CopyKey, args: CopyArgs = {}): string {
  return fillCopy(ENTRIES, key, args);
}
