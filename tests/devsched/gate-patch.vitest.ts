/**
 * 发版补丁档（`gate-affected.sh --patch`）：在一个现建的临时 git 仓里照真的跑。
 * 档位（`--dry-run`）：① 末位是 0 ⇒ 升成全量；② 上一个标签一条记录都没有 ⇒ 拒（退 2）；③ 上一个标签记着 full ⇒ 基就是它；
 *   ④ 补丁版成链：上一个标签记着 patch、再往前是 full ⇒ 基是上一个标签；⑤ 从最近一次全量往后已连着 5 个补丁版 ⇒ 升成全量；
 *   ⑥ 升成全量那一版之后，下一个补丁版从它重新数。
 * 记录（PATH 上一个退 0 的假 devsched 与假私人扫描，门禁照常走完）：⑦ 补丁档绿了 ⇒ 记 `patch`、`patch-cells <基的标签> <格…>`、
 *   `win11 不要`；⑧ 影响表盖不到的路径 ⇒ 补丁档自己升成全量，记 `full` 与 `win11 要 <路径>`；⑨ 全量的计划说 Win11 要。
 */
import { spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { REPO_ROOT } from "../test-support/repo-root.ts";

const SCRIPT = resolve(REPO_ROOT, "tests/scripts/gate-affected.sh");
const NOTES = "refs/notes/ccm-gate";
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

function write(d: string, rel: string, body: string) {
  mkdirSync(dirname(join(d, rel)), { recursive: true });
  writeFileSync(join(d, rel), body);
}

const pkg = (ver: string) => `{\n  "version": "${ver}"\n}\n`;

/**
 * 一个仓：每个标签一个提交（只改版本号）、打上那个标签，`recs[标签]` 是记在它上面的记录种类；
 * 最后一个提交版本是 `ver`，另改 `extra` 那几份。第一个提交带门禁的假入口（gate.sh 只印一段）与 .gitignore。
 */
function repo(tags: string[], recs: Record<string, string>, ver: string, extra: string[] = ["src/devsched/a.rs"]): string {
  const d = mkdtempSync(join(tmpdir(), "gate-patch-"));
  dirs.push(d);
  git(d, "init", "-q");
  write(d, ".gitignore", ".build/\n");
  write(d, "tests/scripts/gate.sh", "echo 'all -- true'\n");
  for (const t of tags) {
    write(d, "package.json", pkg(t.slice(1)));
    git(d, "add", "-A");
    git(d, "commit", "-qm", t);
    git(d, "tag", t);
    if (recs[t]) git(d, "notes", `--ref=${NOTES}`, "add", "-m", `${recs[t]} AFFECTED: OK`, t);
  }
  write(d, "package.json", pkg(ver));
  for (const f of extra) write(d, f, `// ${ver}\n`);
  git(d, "add", "-A");
  git(d, "commit", "-qm", `release: v${ver}`);
  return d;
}

function run(d: string, ...args: string[]) {
  const bin = join(d, ".fake-bin");
  mkdirSync(bin, { recursive: true });
  for (const n of ["devsched", "private-scan.sh"]) {
    writeFileSync(join(bin, n), "#!/bin/sh\nexit 0\n");
    chmodSync(join(bin, n), 0o755);
  }
  // .fake-bin 与树况（.ccm-tree，门禁入口一开头写）不进树：不然门禁开跑前嫌树不干净
  write(d, ".git/info/exclude", ".fake-bin/\n.ccm-tree/\n");
  const r = spawnSync("bash", [SCRIPT, ...args], {
    cwd: d,
    encoding: "utf8",
    env: {
      ...process.env,
      PATH: `${bin}:${process.env.PATH}`,
      HOME: d,
      GIT_CONFIG_NOSYSTEM: "1",
      GIT_AUTHOR_NAME: "t",
      GIT_AUTHOR_EMAIL: "t@t",
      GIT_COMMITTER_NAME: "t",
      GIT_COMMITTER_EMAIL: "t@t",
      GATE_STATE_DIR: join(d, ".build", "state"),
      // 直接敲门禁入口的那一形：跑判据的这一趟自己可能在调度的作业里，被测脚本不该当自己也在（不然它只读树况、不写）
      DEVSCHED_JOB: "",
    },
  });
  return { code: r.status, out: `${r.stdout}${r.stderr}` };
}

const patch = (d: string) => run(d, "--patch", "--dry-run");
const record = (d: string) => git(d, "notes", `--ref=${NOTES}`, "show", "HEAD");

describe("发版补丁档：档位", () => {
  it("次版本及以上（末位是 0）⇒ 整趟全量", () => {
    const r = patch(repo(["v1.1.4"], { "v1.1.4": "full" }, "1.2.0"));
    expect(r.code, r.out).toBe(0);
    expect(r.out).toContain("PLAN-MODE: full");
  });

  it("上一个标签一条记录都没有 ⇒ 拒", () => {
    const r = patch(repo(["v1.2.0", "v1.2.1"], { "v1.2.0": "full" }, "1.2.2"));
    expect(r.code, r.out).toBe(2);
    expect(r.out).toContain("v1.2.1");
  });

  it("上一个标签记着 full ⇒ 基就是它", () => {
    const r = patch(repo(["v1.2.0", "v1.2.1"], { "v1.2.1": "full" }, "1.2.2"));
    expect(r.code, r.out).toBe(0);
    expect(r.out).toMatch(/基：v1\.2\.1 /);
  });

  it("补丁版成链：上一个标签记着 patch、再往前是 full ⇒ 基是上一个标签", () => {
    const r = patch(repo(["v1.2.0", "v1.2.1"], { "v1.2.0": "full", "v1.2.1": "patch" }, "1.2.2"));
    expect(r.code, r.out).toBe(0);
    expect(r.out).toMatch(/基：v1\.2\.1 /);
  });

  const five = ["v2.0.0", "v2.0.1", "v2.0.2", "v2.0.3", "v2.0.4", "v2.0.5"];
  const fiveRecs = Object.fromEntries(five.map((t, i) => [t, i === 0 ? "full" : "patch"]));

  it("最近一次全量往后已连着 5 个补丁版 ⇒ 整趟全量", () => {
    const r = patch(repo(five, fiveRecs, "2.0.6"));
    expect(r.code, r.out).toBe(0);
    expect(r.out).toContain("PLAN-MODE: full");
  });

  it("升成全量那一版之后，下一个补丁版从它重新数", () => {
    const r = patch(repo([...five, "v2.0.6"], { ...fiveRecs, "v2.0.6": "full" }, "2.0.7"));
    expect(r.code, r.out).toBe(0);
    expect(r.out).toMatch(/基：v2\.0\.6 /);
    expect(r.out).not.toContain("PLAN-MODE: full");
  });
});

/**
 * 真走完门禁的那两条在 Windows 上跳过：gate-affected.sh 拿门禁锁用 `flock`，git-bash 里没有；门禁本就只在 Linux 本机跑，
 * Windows 上这两条判的不是门禁会遇到的情形。只做计划（`--dry-run`）的那几条不拿锁，照跑。
 */
const runsGate = it.skipIf(process.platform === "win32");

describe("发版补丁档：记录", () => {
  runsGate("补丁档绿了 ⇒ 记 patch、基的标签与跑过的格、Win11 要不要", () => {
    const d = repo(["v1.2.0", "v1.2.1"], { "v1.2.0": "full", "v1.2.1": "patch" }, "1.2.2");
    const r = run(d, "--patch");
    expect(r.code, r.out).toBe(0);
    const rec = record(d).split("\n");
    expect(rec).toContain("patch AFFECTED: OK");
    const cells = rec.find((l) => l.startsWith("patch-cells "));
    expect(cells, rec.join("\n")).toMatch(/^patch-cells v1\.2\.1 /);
    expect(cells!.split(" ")).toContain("devsched");
    expect(rec).toContain("win11 不要");
    expect(run(d, "--recorded", "HEAD").out.trim()).toBe("patch");
  });

  it("全量那一趟的计划说 Win11 要", () => {
    const d = repo(["v1.2.0"], { "v1.2.0": "full" }, "1.3.0");
    const r = run(d, "--full", "--dry-run");
    expect(r.code, r.out).toBe(0);
    expect(r.out).toContain("PLAN-WIN11: 要 （全量）");
  });

  runsGate("影响表盖不到的路径 ⇒ 补丁档自己升成全量，记 full", () => {
    const d = repo(["v1.2.0", "v1.2.1"], { "v1.2.0": "full", "v1.2.1": "patch" }, "1.2.2", ["zz-not-mapped/x.bin"]);
    const r = run(d, "--patch");
    expect(r.code, r.out).toBe(0);
    const rec = record(d).split("\n");
    expect(rec).toContain("full AFFECTED: OK");
    expect(rec).not.toContain("patch AFFECTED: OK");
    expect(rec).toContain("win11 要 zz-not-mapped/x.bin");
  });
});
