/**
 * 截图台架起一个带远端的世界：远端各台的沙箱（它们的常驻 · 跑腿口）由台架自己起，交给无头壳的只有本机那一台。
 *
 * 为什么台架自己起：无头壳照产品那样只起本机那一台（别台的流归本机后端）。台架要是把各台的整条命令交给壳 ⇒
 * 远端各台没人起，本机沙箱开场等远端常驻问得到等满 30 秒、退出，本机后端从没起，每个带远端的场景都报「<local> 的后端 30 秒没握上手」。
 *
 * 人群：`real/pool.mjs` 的 `/__ccm/world`（造世界）与收场（`close`）。
 * 替身：无头壳只认 `machines` · `offer` 两问（照产品只起本机；本机那一台这里不起，不在这条判据里）；后端是一段 sh：
 *   常驻那一形（`CCM_RESIDENT=1 … --stream`）在它的家里落一个记号、守着，问常驻（`--resident-call`）看记号在不在。
 * 买不到：真后端 · 真无头壳 · 本机那一跳握手（截图那一趟本身判）。要真 bwrap：起不来的机器（Windows · 不许建命名空间的）这一格让开。
 */
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it, vi } from "vitest";
import { UNTIL_CEILING, WALL_CEILING_MS } from "../test-support/wall-ceiling";

const POOL = "./real/pool.mjs";
type Pool = { plugin: { configureServer: (s: { middlewares: { use: (f: Serve) => void } }) => void }; close: () => void };
type Serve = (req: unknown, res: unknown, next: () => void) => Promise<void>;
const { backendPool, settledAs, boxMounts } = (await import(POOL)) as {
  backendPool: (o: { repo: string; sandbox: string }) => Pool;
  settledAs: (frame: unknown) => { sid: string; fate: string } | null;
  boxMounts: (bins: string[]) => string[];
};

/**
 * 收场那一段（`/__ccm/end`）认的是会话流上裁出来的那一帧：离开「活」只一帧 `left`，去向在 `face.life.is`；
 * 认别的帧（如 `state`）⇒ 永远等不到，每个带收场的场景等满上限。帧照壳会话簿金样里那几条离开的会话（真线上那一形）。
 */
describe("收场认得出裁出来的那一帧", () => {
  const book = JSON.parse(readFileSync(path.join(__dirname, "../common/face-core/book.golden.json"), "utf8")) as { left: Record<string, unknown>; live: Record<string, unknown> };
  it("left 帧 ⇒ 那条会话 · 去向", () => {
    expect(Object.values(book.left).map((left) => settledAs({ left }))).toEqual([
      { sid: "b", fate: "reconnectable" },
      { sid: "c", fate: "ended" },
    ]);
  });
  it("宣告 · 别的帧不算收场", () => {
    expect(Object.values(book.live).map((added) => settledAs({ added }))).toEqual([null, null]);
  });
});

const boxWorks =
  process.platform !== "win32" &&
  spawnSync("bwrap", ["--ro-bind", "/", "/", "--dev", "/dev", "--unshare-pid", "--proc", "/proc", "--unshare-net", "--", "/bin/true"]).status === 0;

/**
 * 台架在沙箱里敲的工具（tmux · bwrap · python3）装在沙箱盖掉的目录底下（调度的根在内存盘 `/dev/shm` 上 ⇒ 环境声明装的那几样都在 `/dev` 底下，
 * 沙箱新起一份 `/dev` 就看不见了）：那一项（bin 的上一层）只读挂回同一路径，沙箱里照样敲得到；只挂那一项，不挂整个 `/dev/shm`。
 */
describe.skipIf(!boxWorks || !existsSync("/dev/shm"))("沙箱盖掉的目录底下的工具", () => {
  it("落在内存盘上的那一项挂回原处、沙箱里敲得到；只挂它，盖掉之外的不挂", () => {
    const item = mkdtempSync("/dev/shm/shots-tool-");
    try {
      mkdirSync(path.join(item, "bin"));
      const tool = path.join(item, "bin", "probe");
      writeFileSync(tool, "#!/bin/sh\necho seen\n", { mode: 0o755 });
      const mounts = boxMounts([tool, "/bin/sh"]);
      const at = mounts.indexOf("--dev");
      expect(mounts.slice(at + 2)).toEqual(["--ro-bind", item, item]);
      const r = spawnSync("bwrap", [...mounts, "--unshare-pid", "--proc", "/proc", "--", tool], { encoding: "utf8" });
      expect([r.status, r.stdout, r.stderr]).toEqual([0, "seen\n", ""]);
      // 工具直接放在盖掉的目录下一层（bin 的上一层就是 `/dev/shm` 本身）⇒ 只挂它所在的那一层，不挂整个 `/dev/shm`
      const flat = path.join(item, "flat");
      writeFileSync(flat, "#!/bin/sh\necho flat\n", { mode: 0o755 });
      const shallow = boxMounts([flat]);
      expect(shallow.slice(shallow.indexOf("--dev") + 2)).toEqual(["--ro-bind", item, item]);
    } finally {
      rmSync(item, { recursive: true, force: true });
    }
  });
});

/** 后端替身：常驻那一形落记号并守着；问常驻 ⇒ 记号在才算问到。 */
const BACKEND = `#!/bin/sh
d=\${CCM_DATA_DIR:-$HOME/.cc-monitor}
case " $* " in
  *" --resident-call "*) cat >/dev/null; [ -e "$d/run/up" ]; exit ;;
  *" --stream "*) [ "$CCM_RESIDENT" = 1 ] || exit 1; mkdir -p "$d/run"; : > "$d/run/up"; exec sleep 3600 ;;
esac
exit 2
`;

/** 无头壳替身：记下交来的机器表，各台都答握上手。 */
const SHELL = `#!/usr/bin/python3
import json, sys
for line in sys.stdin:
    f = json.loads(line)
    if f.get("t") == "machines":
        open("machines.json", "w").write(json.dumps(f["machines"]))
    elif f.get("t") == "offer":
        print(json.dumps({"t": "offer", "n": f["n"], "up": True}), flush=True)
`;

/** 走一趟插件的口（同 vite 那一层：POST 一个 JSON 体，回状态码与回包）。 */
async function post(serve: Serve, url: string, body: unknown): Promise<{ status: number; text: string }> {
  return new Promise((resolve) => {
    const data = JSON.stringify(body);
    const req = {
      method: "POST",
      url,
      setEncoding() {},
      on(ev: string, f: (d?: string) => void) {
        if (ev === "data") queueMicrotask(() => f(data));
        if (ev === "end") setTimeout(() => f(), 0);
      },
    };
    const res = { statusCode: 200, setHeader() {}, end: (text: string) => resolve({ status: res.statusCode, text }) };
    void serve(req, res, () => resolve({ status: 404, text: "" }));
  });
}

/** 命令行里带着这个目录的进程（看收场收干净没有）。 */
function procsUnder(dir: string): string[] {
  return spawnSync("pgrep", ["-f", dir], { encoding: "utf8" }).stdout.split("\n").filter(Boolean);
}

/** 起一个池子（后端 · 无头壳都换成替身），交 `body` 跑完收掉。 */
async function withPool(body: (o: { serve: Serve; sandbox: string; pool: { current: Pool | null } }) => Promise<void>): Promise<void> {
  const repo = mkdtempSync(path.join(os.tmpdir(), "shots-boxes-"));
  const saved = process.env.CCM_SHOTS_BACKEND;
  const pool: { current: Pool | null } = { current: null };
  try {
    const backend = path.join(repo, "backend");
    writeFileSync(backend, BACKEND);
    chmodSync(backend, 0o755);
    const shellDir = path.join(repo, ".build/shell/debug/examples");
    mkdirSync(shellDir, { recursive: true });
    writeFileSync(path.join(shellDir, "ccm-shots-shell"), SHELL);
    chmodSync(path.join(shellDir, "ccm-shots-shell"), 0o755);
    process.env.CCM_SHOTS_BACKEND = backend;
    const sandbox = path.join(repo, "sandbox");
    pool.current = backendPool({ repo, sandbox });
    let serve: Serve | null = null;
    pool.current.plugin.configureServer({ middlewares: { use: (f) => (serve = f) } });
    await body({ serve: serve!, sandbox, pool });
  } finally {
    pool.current?.close();
    if (saved === undefined) delete process.env.CCM_SHOTS_BACKEND;
    else process.env.CCM_SHOTS_BACKEND = saved;
    rmSync(repo, { recursive: true, force: true });
  }
}

const hosts = ["devbox", "gpu-01"].map((label, k) => ({ label, host: "127.0.0.1", port: 2201 + k, user: "user", keyPath: "/x", connect: true }));
const localFiles = { ".cc-monitor/machines.json": JSON.stringify({ version: 1, hosts }) };

describe.skipIf(!boxWorks)("截图台架起带远端的世界", () => {
  it(
    "远端各台的常驻由台架起，收场整组收掉",
    () =>
      withPool(async ({ serve, sandbox, pool }) => {
        const machines = { "<local>": { files: localFiles }, devbox: { files: {} }, "gpu-01": { files: {} } };
        const got = await post(serve, "/__ccm/world", { key: "boxes", machines, reach: { devbox: { refuse: [] }, "gpu-01": { refuse: [] } }, scene: "boxes" });
        expect(got.status, got.text).toBe(200);
        const world = path.join(sandbox, "worlds", "boxes");
        // 远端两台：常驻都起过（记号落在各自的家里）。
        expect(["m1", "m2"].filter((m) => !existsSync(path.join(world, m, "home/.cc-monitor/run/up")))).toEqual([]);
        // 交给无头壳的只有本机那一台。
        await vi.waitFor(() => expect(existsSync(path.join(world, "machines.json"))).toBe(true), UNTIL_CEILING);
        const handed = JSON.parse(readFileSync(path.join(world, "machines.json"), "utf8")) as { origin: string }[];
        expect(handed.map((m) => m.origin)).toEqual(["<local>"]);
        // 收场：远端各台的沙箱连同里面的常驻一起没了。
        pool.current?.close();
        pool.current = null;
        await vi.waitFor(() => expect(procsUnder(world)).toEqual([]), UNTIL_CEILING);
      }),
    WALL_CEILING_MS,
  );

  // gpu-01 的会话流到不了本机后端：那条会话永远等不到宣告。
  //   看不见 ⇒ 不在 reach 里，沙箱没人起；指纹变了 ⇒ 起了常驻，本机后端见钥匙对不上就拒。
  for (const [what, reach] of [
    ["问不到的那台（没起常驻）", { devbox: { refuse: [] } }],
    ["握不上手的那台（指纹变了）", { devbox: { refuse: [] }, "gpu-01": { refuse: [], handshake: false } }],
  ] as const) {
    it(
      `${what}盘上已结束的会话不记成要收场的：它那一问当场答完`,
      () =>
        withPool(async ({ serve }) => {
          const ended = { sid: "5e550006-0000-4000-8000-000000000006", cwd: "/home/user/proj", fate: "ended" };
          const machines = { "<local>": { files: localFiles }, devbox: { files: {} }, "gpu-01": { files: {}, live: [ended] } };
          const got = await post(serve, "/__ccm/world", { key: "gone", machines, reach, scene: "gone" });
          expect(got.status, got.text).toBe(200);
          const end = await post(serve, "/__ccm/end", { key: "gone", origin: "gpu-01" });
          expect(end, end.text).toEqual({ status: 200, text: '{"ok":true}' });
        }),
      WALL_CEILING_MS,
    );
  }
});
