/**
 * CI 照改到的路径起 job：`plan.py --ci-jobs` 照 `gate-affected/map` 那一张影响表挑 job，`ci.yml` 的各 job 只照它起。
 * ① 只改手机那棵 ⇒ 起 mobile、不起 e2e · weak-net；② 表不认识的路径 ⇒ 全部 job；
 * ③ ci.yml 里除 changes 外每个 job 都 `needs: changes`、`if:` 只照自己的名字读那份输出（名字两向对上，漏一个就永远不起或永远起）。
 */
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { REPO_ROOT } from "../test-support/repo-root.ts";

const PLAN = resolve(REPO_ROOT, "tests/scripts/gate-affected/plan.py");
const CI = readFileSync(resolve(REPO_ROOT, ".github/workflows/ci.yml"), "utf8");

function jobsFor(paths: string[]): string[] {
  const r = spawnSync("python3", [PLAN, REPO_ROOT, "--quiet", "--ci-jobs"], {
    input: paths.map((p) => `M\t${p}\n`).join(""),
    encoding: "utf8",
  });
  expect(r.status, r.stderr).toBe(0);
  const line = /^PLAN-CI-JOBS: (.*)$/m.exec(r.stdout)?.[1];
  expect(line, r.stdout).toBeDefined();
  return line!.trim().split(/\s+/).filter(Boolean);
}

/** ci.yml 的 job 名（`jobs:` 底下两格缩进的键）。 */
function ciJobs(): string[] {
  const body = CI.slice(CI.indexOf("\njobs:\n"));
  return [...body.matchAll(/^ {2}([a-z][a-z0-9-]*):\s*$/gm)].map((m) => m[1]);
}

describe("CI 照改到的路径起 job", () => {
  it("只改手机那棵 ⇒ 起 mobile，不起 e2e · weak-net", () => {
    const j = jobsFor(["src/mobile/app/build.gradle.kts"]);
    expect(j).toContain("mobile");
    expect(j).not.toContain("e2e");
    expect(j).not.toContain("weak-net");
  });

  it("表不认识的路径 ⇒ 全部 job（changes 自己除外）", () => {
    const all = ciJobs().filter((j) => j !== "changes");
    expect(jobsFor(["zz-not-mapped/anything.bin"]).sort()).toEqual([...all].sort());
  });

  it("changes 把基交给 plan.py（只改了版本号那几份不把全部 job 都起）", () => {
    const start = CI.indexOf("\n  changes:\n");
    const body = CI.slice(start, CI.indexOf("\n  rust:\n"));
    expect(body).toMatch(/base=\$\(git merge-base HEAD origin\/main\)/);
    expect(body).toMatch(/plan\.py \. --quiet --base "\$base" --ci-jobs/);
  });

  it("除 changes 外每个 job 都等 changes、只照自己的名字起", () => {
    for (const job of ciJobs().filter((j) => j !== "changes")) {
      const start = CI.indexOf(`\n  ${job}:\n`);
      const head = CI.slice(start, start + 400);
      expect(head, job).toContain("    needs: changes\n");
      expect(head, job).toContain(`    if: contains(needs.changes.outputs.jobs, ' ${job} ')\n`);
    }
  });
});
