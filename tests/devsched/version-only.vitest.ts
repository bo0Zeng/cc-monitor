/**
 * 只改了版本号那几行不算改动：`plan.py --base <提交>` 下，一份文件跟基比只差版本号那几行（减的是基上 package.json 的版本、
 * 加的是 HEAD 上的版本）⇒ 按表里 `:version` 那一行判，不按它自己的路径判。每一版都打版本号，不这样补丁档永远升成全量。
 * ① 五份只改版本号 ⇒ 不是全量、Win11 不要；② package.json 多改一行脚本 ⇒ 全量；③ 锁里一个依赖换了版本 ⇒ 全量；④ 不给 --base ⇒ 照旧全量。
 */
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { REPO_ROOT } from "../test-support/repo-root.ts";

const PLAN = resolve(REPO_ROOT, "tests/scripts/gate-affected/plan.py");
const dirs: string[] = [];
afterEach(() => {
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});

function git(cwd: string, ...args: string[]) {
  const r = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", ...args], {
    cwd,
    encoding: "utf8",
  });
  expect(r.status, `git ${args.join(" ")}：${r.stderr}`).toBe(0);
  return r.stdout.trim();
}

/** 发一版要改版本号的那几份；`dep` 是锁里那个依赖的版本，`script` 是 package.json 里一条脚本。 */
function files(ver: string, dep = "1.0.0", script = "vitest run"): Record<string, string> {
  return {
    "package.json": `{\n  "name": "x",\n  "version": "${ver}",\n  "scripts": {\n    "test": "${script}"\n  }\n}\n`,
    "package-lock.json":
      `{\n  "name": "x",\n  "version": "${ver}",\n  "packages": {\n    "": {\n      "name": "x",\n      "version": "${ver}"\n    },\n` +
      `    "node_modules/dep": {\n      "version": "${dep}",\n      "resolved": "https://r.invalid/dep-${dep}.tgz",\n      "integrity": "sha512-${dep}"\n    }\n  }\n}\n`,
    "src/frontend/shell/Cargo.toml": `[package]\nname = "monitor"\nversion = "${ver}"\nedition = "2021"\n`,
    "src/frontend/shell/Cargo.lock": `[[package]]\nname = "monitor"\nversion = "${ver}"\n`,
    "src/frontend/shell/tauri.conf.json": `{\n  "productName": "x",\n  "version": "${ver}"\n}\n`,
  };
}

function put(d: string, f: Record<string, string>) {
  for (const [p, body] of Object.entries(f)) {
    mkdirSync(dirname(join(d, p)), { recursive: true });
    writeFileSync(join(d, p), body);
  }
  git(d, "add", "-A");
  git(d, "commit", "-qm", "c");
  return git(d, "rev-parse", "HEAD");
}

/** 基上一版、HEAD 上另一版，跑 plan.py；`withBase` 控制给不给 --base。 */
function plan(next: Record<string, string>, withBase = true, first = files("5.1.4")) {
  const d = mkdtempSync(join(tmpdir(), "version-only-"));
  dirs.push(d);
  git(d, "init", "-q");
  const base = put(d, first);
  put(d, next);
  const diff = git(d, "-c", "core.quotepath=false", "diff", "--name-status", "-M", `${base}...HEAD`);
  // plan.py 的跟踪清单读树况：作业外在夹具仓里写一份（门禁入口交给 plan.py 之前那一下）
  const facts = spawnSync("bash", [resolve(REPO_ROOT, "tests/scripts/tree-facts.sh")], {
    cwd: d,
    encoding: "utf8",
    env: { ...process.env, DEVSCHED_JOB: "" },
  });
  expect(facts.status, facts.stderr).toBe(0);
  const r = spawnSync("python3", [PLAN, d, "--quiet", ...(withBase ? ["--base", base] : [])], {
    input: `${diff}\n`,
    encoding: "utf8",
  });
  expect(r.status, r.stderr).toBe(0);
  return r.stdout;
}

const mode = (out: string) => /^PLAN-MODE: (.*)$/m.exec(out)?.[1];

describe("只改了版本号那几行不算改动", () => {
  it("五份只改版本号 ⇒ 不是全量、Win11 不要", () => {
    const out = plan(files("5.1.5"));
    expect(mode(out), out).toBe("affected");
    expect(out).toMatch(/^PLAN-WIN11: 不要$/m);
  });

  it("package.json 多改一行脚本 ⇒ 全量", () => {
    expect(mode(plan(files("5.1.5", "1.0.0", "vitest run --x")))).toBe("full");
  });

  it("锁里一个依赖换了版本 ⇒ 全量", () => {
    expect(mode(plan(files("5.1.5", "1.0.1")))).toBe("full");
  });

  it("同一份里另删了一行以 `--` 起头的正文（diff 里显示成 `---…`，像文件头）⇒ 不算只改版本号", () => {
    const base = files("5.1.4");
    base["src/frontend/shell/tauri.conf.json"] += "-- x\n";
    // 照它自己的路径判（壳那一份 ⇒ 要 Win11 手测），不按 :version 判（不要）
    expect(plan(files("5.1.5"), true, base)).toMatch(/^PLAN-WIN11: 要 src\/frontend\/shell\/tauri\.conf\.json$/m);
  });

  it("不给 --base ⇒ 照旧全量", () => {
    expect(mode(plan(files("5.1.5"), false))).toBe("full");
  });
});
