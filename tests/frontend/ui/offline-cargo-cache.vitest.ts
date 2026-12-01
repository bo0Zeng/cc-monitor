/**
 * **断网门禁的 crate 缓存齐不齐** —— 装进 `npm test` 的那一半。
 *
 * # 它治的病
 *
 * 门禁断网跑（`.claude/devbox/gate` 默认 `--network none`）。缓存里缺一份 `.crate`，
 * `cargo` 退 **101**，终端上只剩一行 `GATE: FAIL —— cargo（退出码 101）`，
 * 而真正的话是「下不到包」—— **与代码对不对毫无关系的诊断**。
 * 本仓刚踩过同形的坑（一把尺子崩在 `substring not found`，而病在搬树）。
 * ⇒ 这条判据**先于** cargo 那一格说话，并且**点名**：谁缺了。
 *
 * # 真正的量具不在这个文件里
 *
 * 逻辑住 `tests/evidence/offline-cache-check.py`（两个人群、地板、反空真都在那边），
 * 本文件只是把它挂进 `npm test` 并把「哪种环境该判、哪种判不了」这一格写死。
 * **刻意不在 TS 里重写一遍** —— 一个性质两把尺子是本仓最贵那族病
 * （`gate.sh` 头注逐字：「一个性质一把尺子」）。
 *
 * # 🔴 「判得了 / 判不了」这一格 —— 它是本文件最要紧的一段，别读快了
 *
 * 这条判据量的是**这台机器的 cargo 缓存**，不是仓库里的文本。
 * 于是它在三种环境里含义不同，**必须显式分开**（含糊就是下一条「安静地扫错东西」）：
 *
 * | 环境 | `cache_dirs` | 本仓 672 条命中 | 判 |
 * |---|---|---|---|
 * | 宿主 / 门禁沙箱 | 有 | 全部或几乎全部 | **判**：缺一条就红并点名 |
 * | 云端 CI（`ci.yml` 的 frontend job 跑在 windows-latest） | 可能有 | **0 条** | **判不了**：这台机器从没服务过本仓的断网构建 |
 * | 没装 cargo / 没有 python3 | 无 | — | **判不了** |
 * | 开发调度编译节点的作业里（`DEVSCHED_JOB` 不以 `local:` 开头） | 那台编译机的 | 不定 | **判不了**：量的是那台编译机的缓存，不是开发机断网门禁的种子 |
 *
 * 「判不了」那几格**不是绿**：它们会把理由原样打出来（`console.warn`），
 * 且**只认上面这几条具名理由** —— 出现别的形状照样红。
 *
 * ## 诚实段：它挡不住什么
 *
 * - **整个缓存被清空** ⇒ 命中变 0 ⇒ 落进「判不了」⇒ **本条不红**。
 *   那一格由门禁的 `cargo` 格自己红（红得难看，但会红），
 *   以及 `tests/evidence/prove-offline.py` 的 stage0 兜着。
 *   **这是这条判据已知的洞，写在这里而不是藏着。**
 * - **只证 `.crate` 文件在不在**，不证编得过、不证 checksum 对。
 *   「断网真的跑得动」那一格由 `prove-offline.py`（`bwrap --unshare-net` 跑真 `cargo fetch`）买。
 * - **看的是宿主的种子缓存**，不是沙箱那个具名卷 `ccmon-cargo-registry`。
 *   卷是派生物（`.claude/devbox/gate` 从 `~/.cargo/registry` 播种），卷若比种子旧，本条看不见。
 */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { nonEmpty } from "../../test-support/non-empty";

const HERE = dirname(fileURLToPath(import.meta.url));
const METER = resolve(HERE, "../../evidence", "offline-cache-check.py");

type Report = {
  cache_dirs: string[];
  total: number;
  missing: string[];
  structural_failures: string[];
  ok: boolean;
};

/** 跑量具；它在「缺包」时退 1（照样吐 JSON），所以非零退出码要接住而不是炸掉。 */
function runMeter(): { report: Report | null; why: string } {
  let raw: string;
  try {
    raw = execFileSync("python3", [METER, "--json"], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  } catch (e) {
    const err = e as { stdout?: string; code?: string };
    if (typeof err.stdout === "string" && err.stdout.trim().startsWith("{")) raw = err.stdout;
    else return { report: null, why: `量具跑不起来（python3 缺席或脚本炸了）：${String(err.code ?? e)}` };
  }
  return { report: JSON.parse(raw) as Report, why: "" };
}

describe("断网门禁的 crate 缓存", () => {
  // 云端 CI（windows runner）上 python 的 stdout 默认 cp1252：量具在「本机没有缓存」那一形里要印汉字（structural_failures），
  // 量具得自己把 stdout 定成 UTF-8，否则当场 UnicodeEncodeError 退出 ⇒ 每一趟都落进「量具跑不起来」，说的理由是假的。
  // 这里把那一形在本机现造出来：CARGO_HOME 指一个空目录 ＋ stdout 强制 cp1252。
  it("stdout 不是 UTF-8 时（windows runner 的默认）量具照样吐得出 JSON，落进「本机没有缓存」那一形", () => {
    const empty = mkdtempSync(join(tmpdir(), "s27-nocache-"));
    try {
      let raw: string;
      try {
        raw = execFileSync("python3", [METER, "--json"], {
          encoding: "utf8",
          stdio: ["ignore", "pipe", "pipe"],
          env: { ...process.env, CARGO_HOME: empty, PYTHONIOENCODING: "cp1252", PYTHONUTF8: "0" },
        });
      } catch (e) {
        const err = e as { stdout?: string; stderr?: string; code?: string };
        if (err.code === "ENOENT") return; // 这台机器没有 python3：下面那条会说「判不了」
        raw = typeof err.stdout === "string" ? err.stdout : "";
        expect(raw.trim().startsWith("{"), `量具没吐 JSON：${String(err.stderr ?? e).slice(-400)}`).toBe(true);
      }
      const report = JSON.parse(raw) as Report;
      expect(report.cache_dirs).toEqual([]);
      expect(report.structural_failures.join(" / ")).toContain("cargo registry 缓存目录");
    } finally {
      rmSync(empty, { recursive: true, force: true });
    }
  });

  it("量具本身在盘上（它是本条判据的全部内容，丢了就等于判据没了）", () => {
    expect(existsSync(METER)).toBe(true);
  });

  it("本机缓存里，今天那几份 lock 要的 .crate 一条都不缺", () => {
    // ── 判不了 · 理由零：跑在开发调度的编译节点上（作业环境的 DEVSCHED_JOB 不以 `local:` 开头）────
    const job = process.env.DEVSCHED_JOB;
    if (job && !job.startsWith("local:")) {
      console.warn(
        "断网缓存: 判不了 —— 跑在编译节点上，量的是那台编译机的 cargo 缓存，不是开发机断网门禁的种子。**这不是绿**。",
      );
      return;
    }

    const { report, why } = runMeter();

    // ── 判不了 · 理由一：这台机器上没有 python3 / 量具跑不起来 ──────────
    if (report === null) {
      console.warn(`断网缓存: 判不了 —— ${why}。**这不是绿**，只是这台机器上量不了。`);
      nonEmpty(why);
      return;
    }

    // ── 判不了 · 理由二：这台机器从没服务过本仓的断网构建 ────────────────
    const noCache = report.cache_dirs.length === 0;
    const foreign = report.total > 0 && report.missing.length === report.total;
    if (noCache || foreign) {
      console.warn(
        `断网缓存: 判不了 —— ${noCache ? "本机没有 cargo registry 缓存目录" : `本仓 ${report.total} 条一条都不在本机缓存里（云端 CI 就是这一形）`}。` +
          "**这不是绿**；门禁沙箱与宿主上这一格是要判的。",
      );
      return;
    }

    // ── 判得了：从这里起，缺一条就红，并且点名 ────────────────────────────
    //
    // 🔴 反空真：人群自己先立住。量具那边有地板（≥ 500 条），
    //    立不住会落进 `structural_failures`，这里原样炸出来。
    expect(report.structural_failures, report.structural_failures.join(" / ")).toEqual([]);

    expect(
      report.missing,
      `断网门禁今天就喂不饱：本机缓存缺这几份 .crate ⇒ ${report.missing.join(" · ")}\n` +
        "补法：在有网的地方对缺包那棵树跑一次 `cargo fetch`（不带 --target），再跑 tests/evidence/prove-offline.py 断网验一次",
    ).toEqual([]);
  });
});
