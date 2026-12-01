/**
 * 反空真：人群 / 金样 / 抽出来的那一份是空的 ⇒ 当场抛。紧跟着的相等或零命中判据就不会对着空集绿。
 * 删除条件：TS 的扫描判据有了统一入口、由入口自己在人群为空时红。
 */
export function nonEmpty<T extends { readonly length: number } | { readonly size: number }>(xs: T): T {
  if (((xs as { readonly length?: number }).length ?? (xs as { readonly size: number }).size) === 0) throw new Error("空的：后面的判据会零命中地绿");
  return xs;
}

/**
 * 登记表（键 → 理由）里理由去空白后为空的那几行的键。TS 判据里「每行带理由」只经它判（界面公共表 · shared 公共表 · 界面边表 · 界面欠账表）。
 */
export function blankReasons(table: Readonly<Record<string, string>>): string[] {
  return Object.entries(table).filter(([, why]) => why.trim() === "").map(([k]) => k);
}
