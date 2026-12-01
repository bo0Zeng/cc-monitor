/**
 * 门禁「负载高就串跑」的判据（`tests/scripts/gate.sh` 的 `gate_serial_by_load`）。
 *
 * 原来判定写在 `gate-affected.sh` 交给 heavy.sh 的 `bash -c '…'` 里，heavy.sh 经 systemd scope 起它，
 * systemd 先把命令行里的 `$load` · `$cores` 展开成空串 ⇒ 负载再高也从不串跑。现在判定住 gate.sh 文件里：
 * ① 把那个函数原样抠出来，在 bash 里配假的负载文件真算一遍；② gate-affected.sh 交给 heavy.sh 的那一串里，单引号里不许有 `$`。
 */
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join, resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { REPO_ROOT } from "../test-support/repo-root.ts";

const GATE = readFileSync(resolve(REPO_ROOT, "tests/scripts/gate.sh"), "utf8");
const AFFECTED = readFileSync(resolve(REPO_ROOT, "tests/scripts/gate-affected.sh"), "utf8");

/** gate.sh 里 `gate_serial_by_load() {` 到它那一行顶格的 `}`。 */
function serialFn(): string {
  const m = /^gate_serial_by_load\(\) \{\n[\s\S]*?^\}$/m.exec(GATE);
  expect(m, "gate.sh 里要有 gate_serial_by_load 函数").not.toBeNull();
  return m![0];
}

/** 配一份假负载（`/proc/loadavg` 的样子）与核数跑那个函数，回它设的 GATE_SERIAL 与说的话。 */
function judge(load: string, cores: number, preset?: string): { serial: string; said: string } {
  const d = mkdtempSync(join(tmpdir(), "gate-load-"));
  try {
    const f = join(d, "loadavg");
    writeFileSync(f, `${load} 1.00 1.00 2/300 12345\n`);
    const out = execFileSync(
      "bash",
      ["-c", `${serialFn()}\ngate_serial_by_load\nprintf '\\nSERIAL=%s\\n' "\${GATE_SERIAL-unset}"`],
      {
        encoding: "utf8",
        env: {
          PATH: process.env.PATH ?? "/usr/bin:/bin",
          GATE_LOADAVG: f,
          GATE_CORES: String(cores),
          ...(preset === undefined ? {} : { GATE_SERIAL: preset }),
        },
      },
    );
    return { serial: /SERIAL=(.*)$/m.exec(out)?.[1] ?? "", said: out };
  } finally {
    rmSync(d, { recursive: true, force: true });
  }
}

describe("门禁负载高就串跑", () => {
  it("负载过了核数的 0.6 ⇒ 串跑并说一句；没过 ⇒ 不设", () => {
    const hi = judge("13.50", 16);
    expect(hi.serial).toBe("1");
    expect(hi.said).toContain("13.50");
    expect(judge("9.00", 16).serial).toBe("unset");
  });

  it("调用方设了 GATE_SERIAL 就不动它", () => {
    expect(judge("99.0", 4, "0").serial).toBe("0");
  });

  it("GATE_SKIP 点到的格跳过、记进跳过的那一份（裁决因此 PARTIAL）；别的格照跑；逗号与空格都认", () => {
    const m = /^gate_wants\(\) \{\n[\s\S]*?^\}$/m.exec(GATE);
    expect(m, "gate.sh 里要有 gate_wants").not.toBeNull();
    // 逗号归一用 gate.sh 里那两行本身（不在这里另抄一遍）
    const norm = ["GATE_ONLY", "GATE_SKIP"].map((v) => {
      const l = new RegExp(`^${v}="\\$\\{${v}:-\\}"; ${v}=.*$`, "m").exec(GATE);
      expect(l, `gate.sh 里要有 ${v} 的归一那一行`).not.toBeNull();
      return l![0];
    });
    const run = (skip: string) =>
      execFileSync(
        "bash",
        [
          "-c",
          `${norm.join("\n")}\nGATE_DECLARED=()\nGATE_GROUPS=()\nGATE_SKIPPED=()\n${m![0]}\n` +
            `for c in npm mobile winchk cargo; do if gate_wants "$c"; then echo "run $c"; fi; done\necho "skipped=\${GATE_SKIPPED[*]}"`,
        ],
        { encoding: "utf8", env: { PATH: process.env.PATH ?? "/usr/bin:/bin", GATE_SKIP: skip } },
      );
    const out = run("mobile,winchk");
    expect(out).toContain("run npm");
    expect(out).toContain("run cargo");
    expect(out).not.toContain("run mobile");
    expect(out).toContain("skipped=mobile winchk\n");
    expect(run("")).toContain("skipped=\n");
  });

  it("gate.sh --segs 印开发调度的两段：far 带 GATE_SKIP=<编译机上不跑的格>，near 只本机、GATE_ONLY=<那几格>（外面给了 GATE_ONLY 取交集）", () => {
    const segs = (only?: string) =>
      execFileSync("bash", [resolve(REPO_ROOT, "tests/scripts/gate.sh"), "--segs"], {
        encoding: "utf8",
        env: { PATH: process.env.PATH ?? "/usr/bin:/bin", ...(only === undefined ? {} : { GATE_ONLY: only }) },
      });
    const cells = (/^GATE_REMOTE_SKIP="(.*)"$/m.exec(GATE)?.[1] ?? "").split(" ").join(",");
    expect(cells).toContain("mobile");
    expect(segs()).toBe(
      `far cpus=16 mem=16 need=cargo,nodejs,tmuxnew,gui,bwrap,python311 -- env GATE_SKIP=${cells} bash tests/scripts/gate.sh\n` +
        `near own cpus=8 mem=8 need=android,jdk,kvm,wingnu,gui,zigbuild,winlink,nodejs,python311,docker -- env GATE_ONLY=${cells} GRADLE_OPTS=-Dorg.gradle.workers.max=8 bash tests/scripts/gate.sh\n`,
    );
    expect(segs("npm mobile")).toBe(
      `far cpus=16 mem=16 need=cargo,nodejs,tmuxnew,gui,bwrap,python311 -- env GATE_ONLY=npm,mobile GATE_SKIP=${cells} bash tests/scripts/gate.sh\n` +
        "near own cpus=8 mem=8 need=android,jdk,kvm,wingnu,gui,zigbuild,winlink,nodejs,python311,docker -- env GATE_ONLY=mobile GRADLE_OPTS=-Dorg.gradle.workers.max=8 bash tests/scripts/gate.sh\n",
    );
    expect(segs("npm")).not.toContain("near");
  });

  it("shellcheck 那一格并几路照调度给的申请核数（DEVSCHED_CPUS），不在作业里才照整台核数", () => {
    const fn = /^gate_shellcheck\(\) \{\n[\s\S]*?^\}$/m.exec(GATE);
    expect(fn, "gate.sh 里要有 gate_shellcheck").not.toBeNull();
    const d = mkdtempSync(join(tmpdir(), "gate-sc-"));
    try {
      mkdirSync(join(d, "bin"));
      mkdirSync(join(d, "tests/scripts"), { recursive: true });
      writeFileSync(join(d, "tests/scripts/gate.sh"), "");
      // 假 xargs 记下自己收到的参数；假 shellcheck 只是让「有没有 shellcheck」那一道过
      // 写进 sh 的路径用正斜杠（Windows 上 git-bash 认 `C:/…`）
      writeFileSync(join(d, "bin/xargs"), `#!/bin/sh\nprintf '%s\\n' "$@" > "${d.split("\\").join("/")}/xargs.args"\ncat > /dev/null\n`, {
        mode: 0o755,
      });
      writeFileSync(join(d, "bin/shellcheck"), "#!/bin/sh\nexit 0\n", { mode: 0o755 });
      // 家目录里一份把系统目录排到 PATH 最前的 `.bashrc`（编译机上真有这样的）：标准输入是套接字时 bash 当自己是 ssh 起的、
      // 先读它，假 xargs 就让给了系统那一份 ⇒ 标准输入不给（`ignore`），bash 不读家目录的配置
      writeFileSync(join(d, ".bashrc"), "PATH=/usr/bin:/bin:$PATH\n");
      // PATH 照这台的分隔符拼（Windows 上是 `;`，git-bash 起来时自己换成 `:`）
      const path = `${join(d, "bin")}${delimiter}${process.env.PATH ?? "/usr/bin:/bin"}`;
      const lanes = (cpus?: string): string => {
        // 假的那两样在 bash 里再排一次最前：Windows 上 git-bash 起来时把自己的 /usr/bin 排到 PATH 最前，真 xargs 会先被找到
        execFileSync("bash", ["-c", `PATH="$PWD/bin:$PATH"\nGATE_SHELLCHECK_GLOBS='tests/scripts/*.sh'\n${fn![0]}\ngate_shellcheck`], {
          cwd: d,
          encoding: "utf8",
          stdio: ["ignore", "pipe", "pipe"],
          env: { PATH: path, HOME: d, ...(cpus === undefined ? {} : { DEVSCHED_CPUS: cpus }) },
        });
        const args = readFileSync(join(d, "xargs.args"), "utf8").split("\n");
        return args[args.indexOf("-P") + 1];
      };
      expect(lanes("2")).toBe("2");
      // nproc 经 bash 问：Windows 上它在 git-bash 自己的 /usr/bin 里，不在这台的 PATH 上
      expect(lanes()).toBe(execFileSync("bash", ["-c", "nproc"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { PATH: path, HOME: d } }).trim());
    } finally {
      rmSync(d, { recursive: true, force: true });
    }
  });

  it("gate-affected.sh 交给 heavy.sh 的命令串里，单引号里没有 $（systemd 会先把它展开成空串）", () => {
    const head = 'bash "$HERE/heavy.sh"';
    const i = AFFECTED.indexOf(head);
    expect(i).toBeGreaterThan(0);
    const cmd: string[] = [];
    for (const l of AFFECTED.slice(i + head.length).split("\n")) {
      cmd.push(l);
      if (!/\\\s*$/.test(l)) break;
    }
    const tail = cmd.join("\n");
    const quoted = [...tail.matchAll(/'[^']*'/g)].map((m) => m[0]);
    expect(quoted.filter((s) => s.includes("$")), tail).toEqual([]);
  });
});
