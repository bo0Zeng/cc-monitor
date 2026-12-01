/**
 * Win11 手测要不要，照改到的路径说：`plan.py` 照 `gate-affected/map` 的标注组 `@win11` 印 `PLAN-WIN11: 要 <路径>` / `PLAN-WIN11: 不要`。
 * ① 只改开发调度 ⇒ 不要；② 改壳 · 会话流渲染那一份 ⇒ 要；③ 表不认识的路径 ⇒ 要；④ `win11` 是标注、不是门禁格，不进 `PLAN-CELLS`。
 */
import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { REPO_ROOT } from "../test-support/repo-root.ts";

const PLAN = resolve(REPO_ROOT, "tests/scripts/gate-affected/plan.py");

function plan(paths: string[]): string {
  const r = spawnSync("python3", [PLAN, REPO_ROOT, "--quiet"], {
    input: paths.map((p) => `M\t${p}\n`).join(""),
    encoding: "utf8",
  });
  expect(r.status, r.stderr).toBe(0);
  return r.stdout;
}

function win11(paths: string[]): string | undefined {
  return /^PLAN-WIN11: (.*)$/m.exec(plan(paths))?.[1];
}

describe("Win11 手测照改到的说要不要", () => {
  it("只改开发调度 ⇒ 不要", () => {
    expect(win11(["src/devsched/sched/src/lib.rs"])).toBe("不要");
  });

  it("改壳 · 会话流渲染 ⇒ 要，点名那条路径", () => {
    expect(win11(["src/devsched/sched/src/lib.rs", "src/frontend/shell/src/main.rs"])).toBe(
      "要 src/frontend/shell/src/main.rs",
    );
    expect(win11(["src/frontend/ui/features/sessions/record/render.ts"])).toBe(
      "要 src/frontend/ui/features/sessions/record/render.ts",
    );
  });

  it("表不认识的路径 ⇒ 要", () => {
    expect(win11(["zz-not-mapped/anything.bin"])).toBe("要 zz-not-mapped/anything.bin");
  });

  it("win11 不是门禁格", () => {
    const cells = /^PLAN-CELLS: (.*)$/m.exec(plan(["src/frontend/shell/src/main.rs"]))?.[1] ?? "";
    expect(cells.split(/\s+/)).not.toContain("win11");
  });
});
