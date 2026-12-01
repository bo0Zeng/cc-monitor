/**
 * `pack-index` 自己的测试：TS `packIndex` 对后端 `pack_index` 打的编码侧金样（`tests/__fixtures__/pack-index.golden.json`，
 * 后端判据 `the_index_packing_golden_is_what_pack_index_makes` 写的）逐组逐格相等 —— 替身与后端一份口径，不各算各的。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { packIndex } from "./pack-index";
import { REPO_ROOT } from "./repo-root";
import { nonEmpty } from "./non-empty";

interface Case {
  case: string;
  from: number;
  end: number;
  rows: Record<string, unknown>[];
  packed: Record<string, unknown>;
}

const CASES = JSON.parse(readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/pack-index.golden.json"), "utf8")) as Case[];

describe("pack-index 对后端的编码侧金样", () => {
  it("★ 每一组逐行 ⇒ 帧面与后端 pack_index 打的逐格相等", () => {
    nonEmpty(CASES);
    for (const c of CASES) {
      nonEmpty(Object.keys(c.packed));
      expect(packIndex(c.from, c.end, c.rows), c.case).toEqual(c.packed);
    }
  });
});
