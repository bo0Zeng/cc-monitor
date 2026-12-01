/**
 * 截图组住门禁那一张影响表（`gate-affected/map`）：`plan.py --shots` 照它说改了这些路径要截哪几份场景文件的图。
 * ① 不进图的（开发调度）⇒ 一张不截；② 改了一份场景文件 ⇒ 只它；③ 文件窗口 ⇒ 只文件窗口；④ 界面源码 · 表不认识的 ⇒ 全部；
 * ⑤ 截图组写了不存在的场景文件 ⇒ 退 2；⑥ 门禁那一用不受截图组影响。
 */
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { REPO_ROOT } from "../test-support/repo-root.ts";

const PLAN = resolve(REPO_ROOT, "tests/scripts/gate-affected/plan.py");

function run(plan: string, paths: string[], extra: string[]) {
  return spawnSync("python3", [plan, REPO_ROOT, "--quiet", ...extra], {
    input: paths.map((p) => `M\t${p}\n`).join(""),
    encoding: "utf8",
  });
}

function shotsFor(paths: string[]): string[] | "all" {
  const r = run(PLAN, paths, ["--shots"]);
  expect(r.status, r.stderr).toBe(0);
  const line = /^PLAN-SHOTS: ?(.*)$/m.exec(r.stdout)?.[1];
  expect(line, r.stdout).toBeDefined();
  const v = line!.trim();
  return v === "all" ? "all" : v.split(/\s+/).filter(Boolean);
}

function cellsFor(plan: string, paths: string[]): string {
  const r = run(plan, paths, []);
  expect(r.status, r.stderr).toBe(0);
  return /^PLAN-CELLS: (.*)$/m.exec(r.stdout)?.[1] ?? "";
}

/** 把 plan.py 与改过的 map 放进一个临时目录（plan.py 读它旁边的 map；gate.sh 等按它往上三层找，一起摆好）。 */
function withMap(edit: (map: string) => string, f: (plan: string) => void) {
  const d = mkdtempSync(join(tmpdir(), "shots-plan-"));
  try {
    const here = join(d, "tests/scripts/gate-affected");
    mkdirSync(here, { recursive: true });
    copyFileSync(PLAN, join(here, "plan.py"));
    writeFileSync(join(here, "map"), edit(readFileSync(resolve(dirname(PLAN), "map"), "utf8")));
    const scenes = [...readFileSync(resolve(dirname(PLAN), "map"), "utf8").matchAll(/^@shot-\S+(.*)$/gm)].flatMap((m) =>
      m[1].split(/\s+/).filter(Boolean).map((f) => `tests/shots/${f}`),
    );
    for (const p of ["tests/scripts/gate.sh", ".github/workflows/ci.yml", "package.json", ...scenes]) {
      mkdirSync(dirname(join(d, p)), { recursive: true });
      copyFileSync(resolve(REPO_ROOT, p), join(d, p));
    }
    f(join(here, "plan.py"));
  } finally {
    rmSync(d, { recursive: true, force: true });
  }
}

describe("截图组住影响表", () => {
  it("只改开发调度 ⇒ 一张不截", () => {
    expect(shotsFor(["src/devsched/sched/src/lib.rs"])).toEqual([]);
  });

  it("改了一份场景文件 ⇒ 只截它", () => {
    expect(shotsFor(["tests/shots/scenes/acct.ts"])).toEqual(["scenes/acct.ts"]);
  });

  it("文件窗口 ⇒ 只截文件窗口", () => {
    expect(shotsFor(["src/frontend/filewin/src/main.rs"])).toEqual(["filewin.mjs"]);
  });

  it("界面源码 · 表不认识的路径 ⇒ 全部截", () => {
    expect(shotsFor(["src/frontend/ui/composer.ts"])).toBe("all");
    expect(shotsFor(["zz-not-mapped/anything.bin"])).toBe("all");
    expect(shotsFor(["src/devsched/x.rs", "src/frontend/ui/composer.ts"])).toBe("all");
  });

  it("截图组写了不存在的场景文件 ⇒ 退 2", () => {
    withMap(
      (m) => `${m}\n@shot-zz scenes/zz-no-such-scene.ts\n`,
      (plan) => {
        const r = run(plan, ["src/devsched/x.rs"], ["--shots"]);
        expect(r.status).toBe(2);
        expect(r.stderr).toContain("场景文件 `scenes/zz-no-such-scene.ts`");
      },
    );
  });

  it("门禁那一用不受截图组影响", () => {
    const paths = ["tests/shots/scenes/acct.ts", "src/frontend/filewin/src/main.rs", "src/devsched/x.rs"];
    const cells = cellsFor(PLAN, paths).split(/\s+/);
    expect(cells.some((c) => c.startsWith("shot-") || c.includes("/"))).toBe(false);
    withMap(
      (m) =>
        m
          .split("\n")
          .filter((l) => !l.startsWith("@shot-"))
          .map((l) => l.replace(/,shot-[a-z0-9-]+/g, "").replace(/(\s)shot-[a-z0-9-]+(,)?/g, (_, s) => `${s}-`))
          .join("\n"),
      (plan) => expect(cellsFor(plan, paths)).toBe(cellsFor(PLAN, paths)),
    );
  });
});

describe("plan.py 的标准输入输出不靠这台的默认编码", () => {
  it("非 UTF-8 的管道（Windows 上 python 的默认）：照样读进带汉字的路径、原样印出来", () => {
    const path = "docs/调度甲乙.md";
    const r = spawnSync("python3", [PLAN, REPO_ROOT], {
      input: `M\t${path}\n`,
      encoding: "utf8",
      env: { ...process.env, PYTHONIOENCODING: "ascii", PYTHONUTF8: "0", LC_ALL: "C" },
    });
    expect(r.status, r.stderr).toBe(0);
    expect(r.stdout.split("\n").some((l) => l.includes(path)), r.stdout).toBe(true);
  });
});
