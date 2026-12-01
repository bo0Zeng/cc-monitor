/**
 * 判据 / 截图台架的假后端交骨架索引用：逐行 ⇒ 帧面那一形（按列排）。口径照后端 `observe/query/index.rs::pack_index`
 * （那边的判据 `the_index_is_packed_by_column_with_offsets_as_differences` 钉形状，跨语言金样钉界面读法）。
 * TS 这边由编码侧金样逐格对拍：后端 `the_index_packing_golden_is_what_pack_index_makes` 把几组逐行经 `pack_index` 打成
 * `tests/__fixtures__/pack-index.golden.json`，`pack-index.vitest.ts` 判 `packIndex` 交出的整张帧面（连 `next`）与它逐格相等。
 * 每行的 `u` 不上帧面，只有用户输入那几行（带 `x`）在 `inputs` 小表里带着。交的是单独一页：`next` 恒 `null`。
 */
import type { HistoryIndex } from "../../src/frontend/ui/generated/sessions/HistoryIndex";

type Row = Record<string, unknown>;

export function packIndex(from: number, end: number, rows: readonly Row[]): Record<string, unknown> {
  const num = (r: Row, k: string): number => (typeof r[k] === "number" ? (r[k] as number) : 0);
  const classes: string[] = [];
  const draws: string[] = [];
  const [o, n, t, dr, fd, hu]: unknown[][] = [[], [], [], [], [], []];
  let lastHu = -1;
  const table = (keys: string[]) => {
    const tb: Record<string, unknown[]> = { at: [] };
    for (const k of keys) tb[k] = [];
    let last = -1;
    return {
      tb,
      push(i: number, vals: unknown[]): void {
        tb.at.push(i - last - 1);
        last = i;
        keys.forEach((k, j) => tb[k].push(vals[j]));
      },
    };
  };
  const BODY = ["ch", "cj", "pl", "cb", "cl"];
  const [body, inputs] = [table(BODY), table(["u", "x", "ts"])];
  let prev = from;
  rows.forEach((r, i) => {
    o.push(num(r, "o") - prev);
    n.push(num(r, "n"));
    prev = num(r, "o") + num(r, "n");
    if (typeof r.t === "string") {
      if (!classes.includes(r.t)) classes.push(r.t);
      t.push(classes.indexOf(r.t) + 1);
    } else t.push(0);
    if (typeof r.dr === "string") {
      if (!draws.includes(r.dr)) draws.push(r.dr);
      dr.push(draws.indexOf(r.dr) + 1);
    } else dr.push(0);
    fd.push(num(r, "fd"));
    if (r.hu === true) {
      hu.push(i - lastHu - 1);
      lastHu = i;
    }
    if (BODY.some((k) => num(r, k) !== 0)) body.push(i, BODY.map((k) => num(r, k)));
    if (typeof r.x === "string") inputs.push(i, [typeof r.u === "string" ? r.u : "", r.x, typeof r.ts === "string" ? r.ts : ""]);
  });
  return { from, end, count: rows.length, classes, draws, o, n, t, dr, fd, body: body.tb, hu, inputs: inputs.tb, next: null };
}

/** 逐行（判据写的骨架料）⇒ 骨架账本收的那几页（一页，从第一行的起点到最后一行的末尾）。 */
export function indexPages(facts: ReadonlyArray<object>): HistoryIndex[] {
  const rows = facts as readonly Row[];
  const num = (r: Row | undefined, k: string): number => (r && typeof r[k] === "number" ? (r[k] as number) : 0);
  const from = num(rows[0], "o");
  const last = rows[rows.length - 1];
  return [packIndex(from, num(last, "o") + num(last, "n"), rows) as unknown as HistoryIndex];
}
