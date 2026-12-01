/**
 * 「那台的计划动了」（`changed/plan` 那一条流）在计划这一侧读成什么：哪个工作区变成了哪一份、那一刻要看几条。
 * 流本身怎么读（格 · 整份重问 · 带体的成品）在公共的 `changed-stream.ts`，这里只读计划那一臂的体。
 */
import { pushedProducts, type Changed } from "../../changed-stream";

/** 一个 pb 工作区变成了哪一份（`rev`）、那一刻要看几条（`changed {plan}` 的 `body.needs`；没给 ⇒ `null`）。 */
export interface PlanMoved {
  workspace: string;
  rev: string;
  needs: number | null;
}

/** `changed/plan` 那一批 ⇒ 变了的工作区（没 `key` / `rev` 的格当整台重问，已在 `all` 里）。 */
export function planMoves(c: Changed): PlanMoved[] {
  const { got } = pushedProducts(c, "plan");
  return c.cells.flatMap((x) => {
    if (x.key === null || x.key === "" || x.rev === null) return [];
    return [{ workspace: x.key, rev: x.rev, needs: got.get(x.key)?.needs ?? null }];
  });
}
