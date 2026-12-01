/**
 * 截图台架的真后端池：每个场景一屋子盘上原始格式的家目录（页里交来的 `DiskWorld`），每台机器一个沙箱；本机那一台交给无头壳起，
 * 本机后端够得到的远端各台由台架自己起（`startBox`：壳照产品只起本机那一台）。本机后端前面站着壳的真代码（无头壳 `ccm-shots-shell`：`src/frontend/shell/src/shots_shell.rs`，本机那条读循环 → 会话账 → 重放缓冲 → 通道交格）。
 * 页里的帧命令与订阅经 vite 的这几个口原样交给无头壳。成品（额度行 · 时刻字 · 状态字 · 拒答的复制详情 …）一律是真后端与壳算的，台架不写。
 *
 *   POST /__ccm/world  {key, machines: {<origin>: {files: {<相对家目录的路径>: <内容>}}}}  ⇒ 造好家目录、起无头壳与各台后端、全部握上手再答
 *                      {key, diskFrom: <配方>} ⇒ 盘由伺服照配方造（`backendPool` 的 `disks`），答 `{ok, tails}`
 *   POST /__ccm/call   {key, origin, op, args, view?, leftMs?} ⇒ 壳 `chan_call` 那一跳的结局：`{ok:true, body}` / `{ok:false, fail:{err, body, detail}}`
 *   POST /__ccm/sub    {key, id, origin, kind, want} · /__ccm/want {key, id, more} · /__ccm/stop {key, id} · /__ccm/ready {key, priority_sid}
 *   POST /__ccm/watch  {key, sessions: [{origin, sessionId}]}  ⇒ 主窗口在看哪几个（同 Tauri 命令 `watch_sessions`）
 *   POST /__ccm/kept   {key, sessions: [{origin, sessionId}]}  ⇒ 主窗口手上的 tab（同 Tauri 命令 `kept_sessions`）
 *   POST /__ccm/write  {key, origin, rel, text, append?}    ⇒ 场景在开页之后改那台盘上的一份文件（相对家目录；`append` ⇒ 接在末尾写）
 *   POST /__ccm/status {key, origin, sid, status, waitingFor?} ⇒ 场景演那一家改了自己 pidfile 里的状态（答了框 ⇒ busy）
 *   POST /__ccm/paint  {key, origin, sid, text}            ⇒ 那个会话的替身往自己的窗格里再印一段（原样的终端输出）
 *   POST /__ccm/end    {key, origin}                         ⇒ 那台已结束 / 可重连的那几个这时收场（页里收到那台的清单之后发），见到裁出来的那一格才答
 *   POST /__ccm/kill   {key, origin}                         ⇒ 那台后端当场杀掉（演「断了」）
 *   POST /__ccm/primed {key}                                 ⇒ `{sids}`：本机后端已发过「读完了」（`session_primed`）的那几个会话
 *   GET  /__ccm/items?key=…                                  ⇒ 事件流（SSE）：一格一条 `{sub, items}`，同壳交给页的 `chan-items` 事件体。
 *                                                              页里和起世界那一问同时连：世界还没起好就先收着，起好了接上（攒着的格补上）
 *   POST /__ccm/trace  {scene}                               ⇒ 那个场景的世界里台架与无头壳之间的来往（最近 [`TRACE_KEEP`] 条，带毫秒）落进
 *                                                              `<沙箱>/trace/<场景>.log`，答那几份的路径（一张图没截成时 `run.mjs` 来要，问题表里点名它）
 *
 *   世界里的 `live`（活会话）：每个配一个 `sleep` 进程当 claude 的替身（缺省住在那台私有 tmux 的一个窗格里），写 `.claude/sessions/<pid>.json`
 *   （带 `procStart`，判活照真的那一套）；替身 · tmux · 后端同在一个沙箱里（见 `start`）。替身先把 `screen` 那一屏印进自己的窗格，
 *   `windows` 个终端窗口是同一台 tmux 里嵌套的客户端（真后端的终端名单 · 抓屏 · 实时画面照真的那样读）。
 *
 *   世界里的 `reach`（`/__ccm/world` 的那一格，本机后端够得到的那几台远端：`{<origin>: {refuse: [<命令>…], fake?}}`）：各台的常驻流 · 跨台合并那几条都由本机后端自己去
 *   （`--resident-attach` · `--resident-call`），台架照产品那一形让它够得到 —— 每台远端在它的沙箱里起一个常驻（同一个家 · 同一台私有 tmux；问得到了沙箱说一声 `up`）；
 *   本机沙箱里起一个只听回环的 sshd（一台远端一个口），登录壳是按口转发的假 ssh（[`forwarderSh`]：只认台架那几台、只转连常驻的那几形，
 *   `refuse` 里的命令照「那一跳断开」拒，`fake` 那一样在这一跳上真长成那样），口取自场景那张机器表（[`reachTable`]）；那张表起本机后端之前整张写进它的家（`machines.json`），
 *   问得到的那几台只换上台架那把私钥，问不到的照原样留着（那个口没人听）。本机那一台的后端就是它的常驻，交给无头壳的是接它那一条（`--resident-attach`）。
 *   机器状态 · 合并只在本机后端那一处，台架不交结论、不再写一份。
 *
 * 隔离：每台后端跑在 bwrap 里 —— 家目录挂成 `/home/user`（界面上看到的路径与机器无关）、断网（`--unshare-net`）、主机名 `shots`、
 * `/tmp` 是空的；白名单环境（PATH · HOME · LANG · TZ · TMUX_TMPDIR · XDG_RUNTIME_DIR 都指沙箱）；不起 claude、不碰用户的 tmux。
 * 后端二进制：`CCM_SHOTS_BACKEND`，不给就用本树 `.build/backend-shots/<档>/cc-monitor-backend`（带特性 `shots` 编；截图调试档、性能台架发布档）；
 * 无头壳：本树 `.build/shell/debug/examples/ccm-shots-shell`（落点只在 [`binsOf`]；两样都由 [`buildBins`] 编：`run.mjs` 起 vite 前 ·
 * `perf/serve.mjs` 起后端池前调；无头壳只在特性 `shots` 下编，发版构建里没有它）。
 */
import { spawn, spawnSync } from "node:child_process";
import { appendFileSync, chmodSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, realpathSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import path from "node:path";
import { createInterface } from "node:readline";
import { toolchainEnv } from "../host-tools.mjs";

/**
 * 摘掉会把东西引向真环境的那几族：从 cc-monitor 起的 shell 里跑时，环境里带着常驻后端的监听口、钥匙、
 * 日志与几份真文件的位置（`CCM_*`），还有 claude / Anthropic / tmux 的那几样。工具自己的 `CCM_SHOTS_*` 留着。
 * 工具链的家钉死（`toolchainEnv`）：编译那几步照它找 cargo / rustup，HOME 换没换都一样。
 */
export function scrubbedEnv(extra = {}) {
  const env = { ...process.env, ...toolchainEnv(process.env), ...extra };
  for (const k of Object.keys(env)) {
    if (k.startsWith("CCM_SHOTS_")) continue;
    if (/^(CCM_|CLAUDE_|ANTHROPIC_|TMUX)/.test(k)) delete env[k];
  }
  return env;
}

/** 同时留着的世界数（截图是一页一页串着截的；多留几份给预热页与下一页交接）。 */
/** 等一件事落定的上限：兜底的那一个数（与 `run.mjs` · `tests/test-support/wall-ceiling.ts` 同值）；等的是条件，到了就走。 */
export const WALL_CEILING_MS = 300_000;

const KEEP = 4;

/** 本机那一台「读完了」那几帧（`session_primed`）抄进的文件（那台沙箱的 `run/` 底下）。 */
const PRIMED_LOG = "primed.log";

/** 每个世界在内存里留最近几条来往（台架 ⇄ 无头壳：收发的每一行、页里交来的每一问），没截成时落盘。 */
const TRACE_KEEP = 4000;

/**
 * 截图里每一台的时区（IANA 名）：各台后端 · 无头壳 · 浏览器（`run.mjs` 起它时同样给）一律按它，不随跑截图那台机器的设置走。
 */
export const SHOTS_TZ = "Asia/Shanghai";

/**
 * 本机那一台接常驻的 attach 行：照壳那一处（`resident_client::attach::folded_attach_line`）写，不手抄。
 * 那一行由 Rust 判据写成金样（`tests/__fixtures__/attach-line.golden.json`：`tz` 那一格是占位，`line` 是带着占位拼出的原样；
 * 判据 `tests/comms/resident-client/attach_tests.rs` 只比不写，重打照别的金样走 `bless-golden.sh`），这里只把 JSON 编码的占位整个换成 [`SHOTS_TZ`]、去掉行尾换行。
 */
export function attachLine() {
  const golden = JSON.parse(readFileSync(new URL("../../__fixtures__/attach-line.golden.json", import.meta.url), "utf8"));
  const slot = JSON.stringify(golden.tz);
  if (!golden.line.includes(slot)) throw new Error(`attach 行金样里找不到时区占位 ${slot}：${golden.line}`);
  return golden.line.replace(slot, JSON.stringify(SHOTS_TZ)).trimEnd();
}

/**
 * 预读演成一直没读完（`MachineDisk.primeHeld`）：本机那条流往壳那一跳的一段管道（逐行读、逐行冲）。这几个会话宣告之后的格不往壳那一跳交
 * （后端预读没完成时压着的就是这几种，另加「读完了」那一帧本身）。壳收的是折好的成品（attach 行要了 `folded`：每帧会话帧之后紧跟一帧
 * `session_seats`，壳那一格照它换）⇒ 那条会话的 `session_seats` 只放头一格（宣告那一格），之后的也压住：每个会话一段 `sed -u`，
 * 保持空间记「放过了」。判据：`tests/shots/prime-hold.vitest.ts`。
 */
export function primeHoldSh(held) {
  const q = (v) => `'${String(v).replace(/'/g, `'\\''`)}'`;
  for (const sid of held) if (!/^[0-9a-f-]+$/.test(sid)) throw new Error(`primeHeld 里的 sid 形状不对：${sid}`);
  const kinds = "session_primed|session_status|line|session_runs|session_branch";
  const pat = `"kind":"(${kinds})","(sid|session_id)":"(${held.join("|")})"`;
  const seats = held.map((sid) => `sed -u -e ${q(`/"kind":"session_seats","seats":\\[{"sid":"${sid}"/{x;/passed/{x;d};s/.*/passed/;x}`)}`);
  return [`grep --line-buffered -v -E ${q(pat)}`, ...seats].join(" | ");
}

/**
 * 截图里的「现在」：每一页开头拨到这一刻（[`pinDateSource`]，经调试口在页里任何脚本之前装上），之后照真钟接着走；
 * 页里起世界时把它那一刻的 `Date.now()` 交来（`/__ccm/world` 的 `now`），各台后端从同一刻接着走
 * （带特性 `shots` 编的后端认 `CCM_SHOTS_NOW_MS`：`src/backend/common/time.rs::shots_clock`），盘上写的文件修改时刻也落在这一刻。
 * 取整分（14:30:00）：一张图从开页到截下来不到一分钟，钟面那一格不会跨分。
 */
export const SHOTS_NOW_MS = Date.parse("2026-10-08T14:30:00+08:00");

/** 页里拨钟的那一段（装在每一页的开头）：`Date.now()` 与无参的 `new Date()` 从 `now` 起照真钟接着走，别的照旧。 */
export function pinDateSource(now = SHOTS_NOW_MS) {
  return `(() => {
  const Real = Date;
  const shift = ${now} - Real.now();
  function D(...a) {
    if (!new.target) return new Real(Real.now() + shift).toString();
    return a.length === 0 ? new Real(Real.now() + shift) : new Real(...a);
  }
  D.prototype = Real.prototype;
  D.now = () => Real.now() + shift;
  D.parse = Real.parse;
  D.UTC = Real.UTC;
  Object.setPrototypeOf(D, Real);
  globalThis.Date = D;
})();`;
}

/**
 * 沙箱开场那段 shell 里取「进程起始时刻」（`/proc/<pid>/stat` 第 22 格，pidfile 的 `procStart`，后端判活照它认是不是同一个进程）的那一句。
 * `stat` 是那份文件的路径（shell 表达式）。按最后一个 `) ` 切掉进程名再数（第 22 格 ＝ 切剩的第 20 格）：替身是 tmux 窗格里的进程，
 * 台架读它那一刻它可能还没 exec、进程名还是 `tmux: server`（带空格）⇒ 按空格从头数会数错一格，后端判它不是写 pidfile 的那个、不宣告（判据 `tests/shots/proc-start.vitest.ts`）。
 */
export function procStartSh(stat) {
  return `sed 's/.*) //' ${stat} | awk '{print $20}'`;
}

/** 替身窗格的尺寸（列 × 行；替身印的那一屏照它排，`tests/shots/disk/screen.ts`）。 */
export const PANE_COLS = 120;
export const PANE_ROWS = 32;

/**
 * 真 tmux · bwrap · python3 在哪（沙箱里 `/` 只读挂着，同一个路径）：台架自己敲的那几下不经边界上的替身；沙箱照作业装的那一版 bwrap 起
 * （系统自带的可能太旧、不认 `--clearenv`）。
 * 用到时才找、各找一次：照作业的 PATH 找（编译机上环境声明装的那一份排在前面，跟判据比的是同一个），导入池子不起进程（判据的 Windows 那一格也导入它，那里没有 sh）；找不到退回给定的那一个。
 */
const binFound = new Map();
function binOf(name, fallback) {
  if (!binFound.has(name)) {
    binFound.set(name, spawnSync("sh", ["-c", `command -v ${name}`], { encoding: "utf8", env: { PATH: process.env.PATH ?? "/usr/bin:/bin" } }).stdout?.trim() || fallback);
  }
  return binFound.get(name);
}
const tmuxBin = () => binOf("tmux", "/usr/bin/tmux");
const bwrapBin = () => binOf("bwrap", "bwrap");
const pythonBin = () => binOf("python3", "/usr/bin/python3");

/** 沙箱盖掉的那几个目录（换成空的 · `/dev` 新起一份），照这个先后。 */
const BOX_COVERS = [["--tmpfs", "/home"], ["--tmpfs", "/tmp"], ["--tmpfs", "/etc/ssh"], ["--dev", "/dev"]];

/**
 * 沙箱的底：`/` 只读挂着，盖掉 [`BOX_COVERS`]，再把 `bins` 里落在盖掉的目录底下的那几项（bin 的上一层，连同它的库）只读挂回同一路径
 * （同一项只挂一次）：调度的根在家目录（编译机）或内存盘（`/dev/shm`）上时，环境声明装的 tmux · bwrap · python3 都在那底下。
 * 只挂那几项，不挂整个 `/home` · `/dev/shm`。挂回的排在所有盖之后（排在前面的会被后盖的那一层遮住）。
 */
export function boxMounts(bins) {
  const items = new Set();
  for (const bin of bins) {
    let real;
    try { real = realpathSync(bin); } catch { continue; }
    const cover = BOX_COVERS.map(([, dir]) => dir).find((dir) => real.startsWith(`${dir}/`));
    if (cover === undefined) continue;
    // bin 的上一层离盖掉的目录不到两层（`/dev/shm` · `/home` 这种大家共用的一层）⇒ 只挂工具所在的那一层
    const up = path.dirname(path.dirname(real));
    items.add(path.relative(cover, up).split(path.sep).filter(Boolean).length < 2 ? path.dirname(real) : up);
  }
  return ["--ro-bind", "/", "/", ...BOX_COVERS.flat(), ...[...items].flatMap((item) => ["--ro-bind", item, item])];
}

/**
 * 各活会话那个 tmux 会话的名字：照起会话那一处铸名的样子（`<目录名>-cc`，重名往后加 `-2` · `-3`），先让开不住 claude 的那几个（`bareTmux`）。
 * 回 `live` 下标 ⇒ 名字（不住 tmux 的没有）。
 */
export function tmuxNames(m) {
  const taken = new Set((m.bareTmux ?? []).map((b) => b.name));
  const out = new Map();
  (m.live ?? []).forEach((l, k) => {
    if (l.tmux === false) return;
    const base = `${l.cwd.split("/").filter(Boolean).pop() ?? "session"}-cc`;
    let name = base;
    for (let n = 2; taken.has(name); n++) name = `${base}-${n}`;
    taken.add(name);
    out.set(k, name);
  });
  return out;
}

/**
 * 边界上的 tmux 替身（一段 sh）：参数里有 `#{version}` 那一问 ⇒ 答给定的版本；子命令在 `noServer` 里 ⇒ 照真 tmux 没有 server 时那一句失败；
 * 其余原样交真 tmux。
 */
export function tmuxShim(shim, sock) {
  const lines = ["#!/bin/sh"];
  if (shim.version) lines.push(`for a in "$@"; do [ "$a" = '#{version}' ] && { echo ${JSON.stringify(shim.version)}; exit 0; }; done`);
  for (const sub of shim.noServer ?? []) {
    if (!/^[a-z-]+$/.test(sub)) throw new Error(`tmuxShim.noServer 里的子命令形状不对：${sub}`);
    lines.push(`for a in "$@"; do [ "$a" = ${sub} ] && { echo "no server running on ${sock}" >&2; exit 1; }; done`);
  }
  lines.push(`exec ${tmuxBin()} "$@"`);
  return lines.join("\n") + "\n";
}

/**
 * 会话流上的一帧是不是那条会话离开「活」的那一帧（`left`，同 `cmd_wire::SessionLeft`；去向是 `face.life.is`：`reconnectable` · `ended` · `gone`）：
 * 是 ⇒ `{sid, fate}`，别的帧 ⇒ `null`。收场那一段（`endOne`）照它等裁出来的那一格。
 */
export function settledAs(f) {
  const sid = f?.left?.sid;
  const fate = f?.left?.face?.life?.is;
  return typeof sid === "string" && typeof fate === "string" ? { sid, fate } : null;
}

/** 本机那一台的名字（同 `fake/world.ts::LOCAL`）。 */
const LOCAL = "<local>";


/** 沙箱里够那几样的位置：sshd 的钥匙（只读挂进本机沙箱）· 第 k 台远端那个常驻的套接字目录（挂成 `<PEERS>/<k>/run`，即 `CCM_DATA_DIR=<PEERS>/<k>` 的 `run/`）。 */
const SSH_DIR = "/tmp/shots-ssh";
const PEERS = "/tmp/shots-peers";
const BACKEND_IN_BOX = "/tmp/ccm-shots/cc-monitor-backend";

/** 正在装的那台 SFTP 那一头（沙箱里的路径，[`SLOW_SFTP_PY`]）：照常答，第一回开文件写就再也不往下交（装的那一步拖住）。 */
const SLOW_SFTP_IN_BOX = "/home/user/.shots-setup/slow-sftp";

/**
 * 正在装的那台的 SFTP：真 `sftp-server`（在那台自己的一个空目录里，落点上什么都没有 ⇒ 部署计划照真的那样判「放上这一版」），
 * 前面挡一层：请求照包原样交，见到第一个带写标志的「开文件」（`SSH_FXP_OPEN` · `SSH_FXF_WRITE`）就不再往下交 —— 放字节那一步一直在做。
 */
const SLOW_SFTP_PY = `#!/usr/bin/python3
import os, subprocess, sys, time
os.makedirs(sys.argv[1], exist_ok=True)
os.chdir(sys.argv[1])
srv = subprocess.Popen(["/usr/lib/openssh/sftp-server"], stdin=subprocess.PIPE)
buf = b""
while True:
    got = os.read(0, 65536)
    if not got:
        break
    buf += got
    while len(buf) >= 5 and len(buf) >= 4 + int.from_bytes(buf[:4], "big"):
        n = 4 + int.from_bytes(buf[:4], "big")
        pkt, buf = buf[:n], buf[n:]
        if pkt[4] == 3:
            name = int.from_bytes(pkt[9:13], "big")
            if int.from_bytes(pkt[13 + name:17 + name], "big") & 2:
                while True:
                    time.sleep(3600)
        srv.stdin.write(pkt)
        srv.stdin.flush()
srv.stdin.close()
srv.wait()
`;

/** 远端各台沙箱里的跑腿（[`doerPy`]）：脚本的位置（每台沙箱同一处）· 它听的套接字（在那台常驻的套接字目录里，本机沙箱挂成 `<PEERS>/<k>/run`）。 */
const DOER_IN_BOX = "/home/user/.shots-setup/shots-do";
const DOER_SOCK = "shots-do.sock";
/** 那台断了的记号：放在那台常驻的套接字目录里（本机沙箱挂得着），假 ssh 见到它就照断网拒（[`forwarderSh`]）。 */
const CUT_MARK = "shots-cut";

/**
 * 远端那台的跑腿：确保常驻那一问要在那台自己的沙箱里跑（ensure 认在听的那一位要它的 pid，跨进程命名空间认不出），
 * 本机沙箱里的假 ssh 只够得着那台的套接字目录 ⇒ 那台起一个只认这一问的口。
 * - `serve <套接字> <后端>`（那台沙箱里）：一条连接一问，一行 JSON 参数（只许 `--resident-ensure [--replace]`），照那台自己的环境跑后端，回 `{rc, out, err}`。
 * - `ask <套接字> <参数…>`（假 ssh 里）：问一次，stdout · stderr · 退出码照那台回的交给 ssh 那一跳。
 * 解释器是作业 PATH 上的 python3（`python`；编译机上环境声明装的新版，系统那一份可能太老），沙箱里经 [`boxMounts`] 看得见。
 */
export const doerPy = (python = pythonBin()) => `#!${python}
import json, os, socket, subprocess, sys
if sys.argv[1] == "serve":
    path, backend = sys.argv[2], sys.argv[3]
    if os.path.exists(path):
        os.unlink(path)
    s = socket.socket(socket.AF_UNIX)
    s.bind(path)
    s.listen(8)
    while True:
        c, _ = s.accept()
        with c, c.makefile("rwb") as f:
            args = json.loads(f.readline() or "[]")
            if args not in (["--resident-ensure"], ["--resident-ensure", "--replace"]):
                r = {"rc": 127, "out": "", "err": "shots-do: 只跑确保常驻\\n"}
            else:
                p = subprocess.run([backend, "--", *args], stdin=subprocess.DEVNULL, capture_output=True, text=True)
                r = {"rc": p.returncode, "out": p.stdout, "err": p.stderr}
            print(json.dumps({"args": args, **r}, ensure_ascii=False), file=sys.stderr, flush=True)
            f.write((json.dumps(r) + "\\n").encode())
            f.flush()
else:
    c = socket.socket(socket.AF_UNIX)
    c.connect(sys.argv[2])
    f = c.makefile("rwb")
    f.write((json.dumps(sys.argv[3:]) + "\\n").encode())
    f.flush()
    r = json.loads(f.readline())
    sys.stdout.write(r["out"])
    sys.stderr.write(r["err"])
    sys.exit(r["rc"])
`;

/** 场景里「那一跳慢」（世界的 `hopSlow`）慢几秒：够截图台点开页、截到那一刻，又不拖长一幕太多。 */
export const SLOW_HOP_SECS = 4;

/**
 * 本机沙箱里 sshd 的登录壳（`ForceCommand`）：按连进来的那个口认是哪一台（`peers`：`[{port, k, refuse, slow?, fake?}]`），只转产品连常驻的那几形：
 * - 问常驻（`"$HOME"/.cc-monitor/bin/ccm -- '--resident-call' …`）—— 换成那台常驻的套接字目录（`CCM_DATA_DIR`）跑同一个后端的
 *   `--resident-call`（`backend` ＝ 沙箱里那份后端；判据换成替身）；那台 `refuse` 里的命令（stdin 那一行的 `cmd`）⇒ 一个字不回、退 255（同 ssh 那一跳断开）；`slow` 里的 ⇒ 停 [`SLOW_HOP_SECS`] 秒再交。
 * - 接常驻（`… -- --resident-attach`，本机后端那条常驻流）：同样换成那台的目录原样交。
 * - 确保常驻（`--resident-ensure [--replace]`）：交那台沙箱里的跑腿口（[`doerPy`]），在那台自己那里跑。
 * 那台在场景里是哪一样（`fake`）就在这一跳上真长成那样：`older` ⇒ attach 回话里的新旧换成 `older`（那台比这一版旧）；
 * `hang` ⇒ 接常驻那一跳拖住不回（正在连）；`install` ⇒ 回话说旧了、问系统（`uname -s -m`）照实答、SFTP 交 [`SLOW_SFTP_PY`]（正在装）。
 * 别的口 · 别的形一律拒。
 */
export function forwarderSh(peers, backend = BACKEND_IN_BOX, slowSftp = SLOW_SFTP_IN_BOX, doer = DOER_IN_BOX) {
  const q =(v) => `'${String(v).replace(/'/g, `'\\''`)}'`;
  const lines = ["#!/bin/sh", "set -- $SSH_CONNECTION", 'case "$4" in'];
  for (const p of peers) {
    if (!Number.isInteger(p.port) || !Number.isInteger(p.k)) throw new Error(`转发表里的口 / 序号不是整数：${JSON.stringify(p)}`);
    for (const c of p.refuse ?? []) if (!/^[a-z-]+$/.test(c)) throw new Error(`refuse 里的命令形状不对：${c}`);
    for (const c of p.slow ?? []) if (!/^[a-z-]+$/.test(c)) throw new Error(`slow 里的命令形状不对：${c}`);
    if (p.fake !== undefined && !["older", "hang", "install"].includes(p.fake)) throw new Error(`fake 不是台架演得了的那几样：${p.fake}`);
    lines.push(`  ${p.port}) k=${p.k}; refuse=${q((p.refuse ?? []).join(" "))}; slow=${q((p.slow ?? []).join(" "))}; fake=${p.fake ?? ""} ;;`);
  }
  lines.push(`  *) echo "shots: 口 $4 不是台架里的哪一台" >&2; exit 255 ;;`, "esac");
  // 那台断了（[`CUT_MARK`]，`/__ccm/kill` 放下）：从这一刻起每一跳都同 ssh 断网那样，一个字不回、退 255。
  lines.push(`[ -e ${PEERS}/$k/run/${CUT_MARK} ] && exit 255`);
  const land = `"$HOME"/.cc-monitor/bin/ccm -- `;
  const peer = `CCM_DATA_DIR=${PEERS}/$k`;
  lines.push(
    'case "$SSH_ORIGINAL_COMMAND" in',
    `  ${q(`${land}--resident-attach`)})`,
    `    case "$fake" in`,
    `      hang) exec sleep 3600 ;;`,
    // 只动头两行（hello · attach 回话）里的新旧那一格，回话后面带的格（`deflate`）照留；之后那条流可能是压过的字节、不一定有换行 ⇒ 原样对拷，不按行过。
    `      older|install) ${peer} ${backend} -- --resident-attach | { for _ in 1 2; do IFS= read -r l || exit; printf '%s\\n' "$l" | sed 's/^{"attach":"ok","relation":"same"/{"attach":"ok","relation":"older"/'; done; exec cat; }; exit ;;`,
    `      *) ${peer} exec ${backend} -- --resident-attach ;;`,
    "    esac ;;",
    // 确保常驻要认在听的那一位（`SO_PEERCRED` 的 pid，跨进程命名空间是 0）⇒ 在那台自己的沙箱里跑：交它那个跑腿口（[`doerPy`]），换不换由那台照真的判
    // （旧了的那台在跑的与落点上的是同一份字节 ⇒ `--replace` 回没换，本机这一端照接、记那台旧）。
    `  ${q(`${land}--resident-ensure`)}) exec ${doer} ask ${PEERS}/$k/run/${DOER_SOCK} --resident-ensure ;;`,
    `  ${q(`${land}--resident-ensure --replace`)}) exec ${doer} ask ${PEERS}/$k/run/${DOER_SOCK} --resident-ensure --replace ;;`,
    `  'uname -s -m') [ "$fake" = install ] && exec uname -s -m ;;`,
    `  shots-sftp) [ "$fake" = install ] && exec ${slowSftp} /tmp/shots-install/$k ;;`,
    // 资产目录拉 · 推（`assets/asset_sync.rs` 的两条一次性子命令）：交那台的后端照真的答，推那一趟的载荷经 stdin 原样过去。
    `  ${q(`${land}'--assets-catalog'`)}) ${peer} exec ${backend} -- --assets-catalog ;;`,
    `  ${q(`${land}'--assets-catalog-merge' '--stdin-line'`)}) ${peer} exec ${backend} -- --assets-catalog-merge --stdin-line ;;`,
    "esac",
    `pre=${q(`${land}'--resident-call' `)}`,
    'case "$SSH_ORIGINAL_COMMAND" in "$pre"*) ;; *) echo "shots: 只转连常驻的那几形：$SSH_ORIGINAL_COMMAND" >&2; exit 127 ;; esac',
    "IFS= read -r line || exit 255",
    `for c in $refuse; do case "$line" in *'"cmd":"'"$c"'"'*) exit 255 ;; esac; done`,
    `for c in $slow; do case "$line" in *'"cmd":"'"$c"'"'*) sleep ${SLOW_HOP_SECS} ;; esac; done`,
    // 剩下那几格是产品逐格单引号过的（`shell_quote_core::posix_quote`），交 shell 重新切开。
    'eval "set -- ${SSH_ORIGINAL_COMMAND#"$pre"}"',
    `printf '%s\\n' "$line" | CCM_DATA_DIR=${PEERS}/$k exec ${backend} -- --resident-call "$@"`,
  );
  return lines.join("\n") + "\n";
}

/** 本机沙箱里那个 sshd 的配置：只听回环、一台远端一个口、只认台架那把登录钥匙、登录壳是 [`forwarderSh`]。 */
function sshdConfig(peers, forwarder) {
  return [
    ...peers.map((p) => `Port ${p.port}`),
    "ListenAddress 127.0.0.1",
    `HostKey ${SSH_DIR}/host`,
    "PidFile none",
    `AuthorizedKeysFile ${SSH_DIR}/authorized_keys`,
    "AllowUsers user",
    "PasswordAuthentication no",
    "KbdInteractiveAuthentication no",
    "PubkeyAuthentication yes",
    "UsePAM no",
    "StrictModes no",
    "PermitUserEnvironment no",
    `ForceCommand ${forwarder}`,
    // SFTP 也经登录壳（它见到的原命令就是这个名字）：只有正在装的那台接它。
    "Subsystem sftp shots-sftp",
    "LogLevel VERBOSE",
    "",
  ].join("\n");
}

/** 台架那一对 ssh 钥匙（host key ＋ 登录钥匙，每个池子造一次，在沙箱目录里）。 */
function sshKeys(sandbox) {
  const dir = path.join(sandbox, "shots-ssh");
  if (!existsSync(path.join(dir, "authorized_keys"))) {
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true, mode: 0o700 });
    for (const k of ["host", "client"]) {
      const r = spawnSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-C", `shots-${k}`, "-f", path.join(dir, k)], { stdio: ["ignore", "ignore", "pipe"], encoding: "utf8" });
      if (r.status !== 0) throw new Error(`ssh-keygen 没造出钥匙：${r.stderr}`);
    }
    writeFileSync(path.join(dir, "authorized_keys"), readFileSync(path.join(dir, "client.pub")));
  }
  return dir;
}

/**
 * 交本机后端的那张机器表与假 ssh 听的那几个口。场景那张表（本机盘上的 `.cc-monitor/machines.json`，`fake/world.ts` 写）是地址的来处：
 * 问得到的那几台（`reach`：`[[台名, {refuse}]…]`）各是表里那一行，口取自那一行（得是回环上的一个口），只把私钥换成台架那一把；
 * 问不到的那几台（从没见过 · 会话流被关）照原样留在表里 —— 那个口没人听，一拨就被拒。回 `{hosts, peers: [{origin, k, port, refuse}]}`。
 */
export function reachTable(table, reach) {
  const hosts = table === undefined ? [] : JSON.parse(table).hosts;
  const peers = reach.map(([origin, r], k) => {
    const row = hosts.find((h) => h.label === origin);
    if (!row) throw new Error(`问得到的 ${origin} 在场景那张机器表里没有那一行`);
    if (row.host !== "127.0.0.1" || !Number.isInteger(row.port)) throw new Error(`${origin} 在场景表里不是回环上的一个口：${row.host}:${row.port}`);
    return { origin, k, port: row.port, refuse: r.refuse ?? [], ...(r.slow?.length ? { slow: r.slow } : {}), ...(r.fake ? { fake: r.fake } : {}), ...(r.handshake === false ? { handshake: false } : {}) };
  });
  return { hosts: hosts.map((h) => (peers.some((p) => p.origin === h.label) ? { ...h, keyPath: `${SSH_DIR}/client` } : h)), peers };
}

/** 台架那一份后端的构建目录（带特性 `shots`）。 */
const BACKEND_TARGET = (repo) => path.join(repo, ".build/backend-shots");

/** 无头壳那一份：壳的包里一个只在特性 `shots` 下编的例子（判据 `tests/frontend/shell/shots_feature_guard_tests.rs`）。 */
const SHELL_EXAMPLE = "ccm-shots-shell";

/**
 * 台架那两样二进制落在哪（编法与落点只这一处定，[`buildBins`] 编、[`backendPool`] 用）。`backend`：后端那一档 ——
 * `"debug"`（截图）· `"release"`（性能台架：调试档的后端慢出几倍，量出来的数不是用户手上那一份的快慢）。无头壳只转发，恒用调试档。
 */
export function binsOf(repo, backend = "debug") {
  return {
    backend: process.env.CCM_SHOTS_BACKEND ?? path.join(BACKEND_TARGET(repo), backend, "cc-monitor-backend"),
    shell: path.join(repo, ".build/shell/debug/examples", SHELL_EXAMPLE),
  };
}

/**
 * 编真后端与无头壳（增量编）。回失败的那一句，成了回 `null`。外面给了 `CCM_SHOTS_BACKEND` 就不编后端。
 * 截图入口（`run.mjs` 起 vite 前）与性能台架（`perf/serve.mjs` 起后端池前）都经这一处编：树里留着的旧二进制不会被悄悄拿来用
 * （新后端配旧壳握不上手，那一页白等到上限）。`backend` 是后端那一档（[`binsOf`]）：截图用调试档，性能台架用发布档。
 */
export function buildBins({ repo, env = scrubbedEnv(), backend = "debug" }) {
  const jobs = { ...env, CARGO_BUILD_JOBS: env.CARGO_BUILD_JOBS ?? "4" };
  if (!process.env.CCM_SHOTS_BACKEND) {
    // 带特性 `shots`（拨钟那一段只在这一档里编），另落一个目录：不和判据 / e2e 用的那份默认构建互相覆盖。
    const release = backend === "release" ? ["--release"] : [];
    const b = spawnSync("cargo", ["build", "--quiet", ...release, "--features", "shots", "--target-dir", BACKEND_TARGET(repo)], { cwd: path.join(repo, "src/backend"), env: jobs, stdio: ["ignore", "inherit", "inherit"] });
    if (b.status !== 0) return `真后端没编出来（cargo 退出码 ${b.status}）`;
  }
  const s = spawnSync("cargo", ["build", "--quiet", "--features", "shots", "--example", SHELL_EXAMPLE], { cwd: path.join(repo, "src/frontend/shell"), env: jobs, stdio: ["ignore", "inherit", "inherit"] });
  if (s.status !== 0) return `无头壳没编出来（cargo 退出码 ${s.status}）`;
  return null;
}

/**
 * 沙箱外够那一台私有 tmux 的手（server 起在那台后端的沙箱里，见 `start`）：socket 在 `<dir>/tmux/tmux-<uid>/default`
 * （沙箱里挂成 `$TMUX_TMPDIR`，后端照常 `tmux` 就连到它，碰不到用户的 tmux）。每条命令显式 `-S` ＋ 摘掉 `TMUX` / `TMUX_PANE`、不读配置文件。
 */
function tmuxOf(dir) {
  const sock = path.join(dir, "tmux", `tmux-${process.getuid()}`, "default");
  return (args) => spawnSync("env", ["-u", "TMUX", "-u", "TMUX_PANE", "tmux", "-S", sock, "-f", "/dev/null", ...args], { stdio: "ignore", env: { PATH: "/usr/bin:/bin", LANG: "C.UTF-8" } }).status === 0;
}

/**
 * `disks`：照配方造盘的那一手（`/__ccm/world` 带 `diskFrom` 时用，性能台架 `perf/serve.mjs` 给）：配方 ⇒ `{machines, tails}`，
 * `machines` 同页里交来的那一格，`tails` 原样答回页里（会话接着往下写的那一截）。没给 ⇒ 只认页里交来的盘。
 */
export function backendPool({ repo, sandbox, disks = null, backend = "debug" }) {
  const { backend: bin, shell: shellBin } = binsOf(repo, backend);
  const worlds = new Map();
  /** 世界还没起好就先连上的事件流（按世界的钥匙）：`makeWorld` 起好那一刻接上。 */
  const early = new Map();

  /**
   * 装到远端的那一份后端字节：`bin` 去掉调试段（`objcopy --strip-debug`，能照常跑），一趟只做一次、落在台架沙箱里。
   * shots 那一档是 debug 构建，带着调试段整份超过后端整份读的上限（`control/sessions/launch/place_self.rs::BACKEND_BYTES_CAP`）。
   */
  let slotCopy = null;
  function slotBytes() {
    if (slotCopy) return slotCopy;
    const dest = path.join(sandbox, "backend-slot");
    const r = spawnSync("objcopy", ["--strip-debug", bin, dest], { stdio: ["ignore", "ignore", "pipe"], encoding: "utf8" });
    if (r.status !== 0) throw new Error(`装到远端的那一份后端字节没做出来（objcopy --strip-debug 退出码 ${r.status}）：${(r.stderr ?? r.error?.message ?? "").trim()}`);
    slotCopy = dest;
    return dest;
  }

  function kill(key) {
    const w = worlds.get(key);
    if (!w) return;
    worlds.delete(key);
    w.trace("世界收掉了（无头壳 · 远端各台的沙箱整组杀）");
    for (const pid of [w.shell, ...w.boxes].filter(Boolean).map((c) => -c.pid)) {
      try {
        process.kill(pid, "SIGKILL");
      } catch {
        // 已经退了
      }
    }
    for (const res of w.listeners) res.end();
    rmSync(w.dir, { recursive: true, force: true });
  }

  function start(dir, origin, m, now) {
    const home = path.join(dir, "home");
    mkdirSync(home, { recursive: true });
    for (const [rel, text] of Object.entries(m.files ?? {})) {
      if (rel.startsWith("/") || rel.split("/").includes("..")) throw new Error(`世界里的路径要相对家目录：${rel}`);
      const p = path.join(home, rel);
      mkdirSync(path.dirname(p), { recursive: true });
      writeFileSync(p, text);
      if (m.modes?.[rel] !== undefined) chmodSync(p, m.modes[rel]);
      const at = m.mtimes?.[rel] ?? now;
      utimesSync(p, at / 1000, at / 1000);
    }
    // 替身进程（活会话的 claude）与这台的私有 tmux 都起在后端那一个沙箱里（同一个用户 / 进程命名空间）：
    // 后端要读替身的 `/proc/<pid>/environ` 取 `TMUX_PANE`（打标 `@ccm_sid`、报容器），沙箱外的进程它读不到；pid 也只在这一个命名空间里算数。
    // 沙箱里先跑一段起替身、写 pidfile 的开场（`.shots-setup/run.sh`），再 exec 后端。判活照真的那一套：pid 在不在 ＋ 进程起始时刻（`procStart`，/proc/<pid>/stat 第 22 格）。
    const H = "/home/user";
    const setup = path.join(home, ".shots-setup");
    mkdirSync(setup, { recursive: true });
    mkdirSync(path.join(home, ".claude", "sessions"), { recursive: true });
    mkdirSync(path.join(dir, "tmux", `tmux-${process.getuid()}`), { recursive: true, mode: 0o700 });
    mkdirSync(path.join(dir, "run"), { recursive: true, mode: 0o700 });
    const q = (v) => `'${String(v).replace(/'/g, `'\\''`)}'`;
    const sock = `${H}/.shots-tmux/tmux-${process.getuid()}/default`;
    // 台架自己敲的 tmux 一律是真的那一个（边界上的替身只挡后端那几问，见下面 `tmuxShim`）。
    const sh = ["set -e", `T() { env -u TMUX -u TMUX_PANE ${tmuxBin()} -S ${sock} -f /dev/null "$@"; }`];
    sh.push(`ln -s "$(readlink -f /bin/sh)" ${H}/.shots-setup/claude`);
    /**
     * 开页之后才收场的那几个（台架见到那台的清单之后收）：已结束 ⇒ 关掉它那个 tmux 会话（替身跟着没了）；
     * 可重连 ⇒ 只杀替身（claude 退了），窗格接着跑一个 shell、后端打过的标签还挂着。
     */
    const doomed = [];
    /** 替身窗格往后再印的那一口（sid ⇒ 沙箱外那一份命名管道；替身读它、原样印进窗格）。 */
    const paints = new Map();
    const names = tmuxNames(m);
    let first = true;
    const newSession = (name, cmd, fmt, env = "") => {
      const line = `T new-session -d -s ${q(name)} -x ${PANE_COLS} -y ${PANE_ROWS}${env ? ` -e ${env}` : ""}${fmt ? ` -P -F '${fmt}'` : ""} ${q(cmd)}`;
      // 头一个会话把 server 起起来：状态栏关掉（窗格与连上来的终端窗口同高，嵌套的客户端不把窗口挤矮一行）。
      const after = first ? ` \\; set -g status off` : "";
      first = false;
      return line + after;
    };
    const viewers = [];
    (m.live ?? []).forEach((l, k) => {
      if (l.tmux === false && l.fate) throw new Error(`${origin} 上 ${l.sid}：不住 tmux 的替身演不了收场（台架从沙箱外够不着它）`);
      if (l.tmux === false && (l.screen || l.windows)) throw new Error(`${origin} 上 ${l.sid}：不住 tmux 的替身没有窗格，印不了那一屏、也连不了终端窗口`);
      const name = names.get(k);
      // 替身跑在哪个号下：环境里的配置目录（后端读替身的 environ 判，同真的 claude）。
      const cfg = l.account ? `CLAUDE_CONFIG_DIR=${q(`${H}/.cc-monitor/accounts/${l.account}`)}` : "";
      // 替身先把那一屏印进自己的窗格（真后端抓屏读的就是它）。
      writeFileSync(path.join(setup, `${k}.screen`), l.screen ?? "");
      const paint = `cat ${H}/.shots-setup/${k}.screen; `;
      if (l.tmux === false) sh.push(`${cfg ? `${cfg} ` : ""}sleep 3600 & pid=$!`);
      else if (l.fate === "reconnectable") {
        // 替身是窗格里那个 shell 的子进程：它被杀之后窗格还在（shell 接着睡）。
        const pf = `${H}/.shots-setup/${k}.pid`;
        sh.push(`${newSession(name, `${paint}sleep 3600 & echo $! > ${pf}; wait; exec sleep 3600`, "#{pane_id}", cfg)} >/dev/null`, `while [ ! -s ${pf} ]; do sleep 0.02; done`, `pid=$(cat ${pf})`);
        doomed.push({ sid: l.sid, fate: "reconnectable", act: ["run-shell", `kill $(cat ${pf})`] });
      } else {
        // 替身印完那一屏就读一个命名管道、读到的原样印进窗格（台架往后再印一屏走它：`/__ccm/paint`）；pid 经 exec 不变。
        // 它以 `claude` 的名字跑（指向 sh 的链接，读管道的 cat 是它的子进程）：后端按前台程序名认「agent 在跑」（`agents::is_agent_process`）。
        // 不把 cat 本身改名：有的发行版 cat 是按自己名字分派的多合一程序，改了名就不是 cat 了。
        const fifo = `${H}/.shots-setup/${k}.paint`;
        sh.push(`mkfifo ${fifo}`, `pid=$(${newSession(name, `${paint}exec ${H}/.shots-setup/claude -c ${q(`cat 0<> ${fifo}; exit`)}`, "#{pane_pid}", cfg)})`);
        paints.set(l.sid, path.join(setup, `${k}.paint`));
      }
      if (l.fate === "ended") doomed.push({ sid: l.sid, fate: "ended", act: ["kill-session", "-t", `=${name}`] });
      for (let j = 0; j < (l.windows ?? 0); j++) viewers.push(name);
      const body = { pid: "__PID__", sessionId: l.sid, cwd: l.cwd, startedAt: l.startedAt ?? now, kind: l.kind ?? "interactive", procStart: "__PS__", ...(l.name ? { name: l.name } : {}), ...(l.status ? { status: l.status } : {}), ...(l.waitingFor ? { waitingFor: l.waitingFor } : {}), ...(l.statusUpdatedAt ? { statusUpdatedAt: l.statusUpdatedAt } : {}) };
      writeFileSync(path.join(setup, `${k}.json`), JSON.stringify(body).replace('"__PID__"', "__PID__"));
      sh.push(`ps=$(${procStartSh("/proc/$pid/stat")})`, `sed "s/__PID__/$pid/; s/__PS__/$ps/" ${H}/.shots-setup/${k}.json > ${H}/.claude/sessions/$pid.json`);
    });
    // 不住 claude 的 tmux 会话：印完那一屏落回一个 shell（前台是 shell ⇒ 后端照真的那样判它闲着）。
    (m.bareTmux ?? []).forEach((b, k) => {
      writeFileSync(path.join(setup, `bare${k}.screen`), b.screen);
      sh.push(`${newSession(b.name, `cat ${H}/.shots-setup/bare${k}.screen; exec sh`)}`);
    });
    // 终端窗口：同一台私有 tmux 里另起一个会话，窗格里跑一个嵌套的客户端 attach 到它那个会话上（后端 `list-clients` 照真的那样数到它）。
    viewers.forEach((name, j) => sh.push(newSession(`window-${j}`, `exec env -u TMUX -u TMUX_PANE ${tmuxBin()} -S ${sock} -f /dev/null attach -t ${q(`=${name}`)}`)));
    // 「开着即活」那一家的替身：开着那份记录写（追加方式打开、一个字不写），后端照真的那一套认写者。
    for (const rel of m.writers ?? []) {
      if (rel.startsWith("/") || rel.split("/").includes("..")) throw new Error(`替身开着写的记录要相对家目录：${rel}`);
      sh.push(`sleep 3600 3>>${q(`${H}/${rel}`)} &`);
    }
    // 看的那一台的时区（同壳 attach 行带的 `tz`）：推来的钟面（记录的时刻字 · 子运行的起始字）按它写。
    const backend = `${BACKEND_IN_BOX} -- --stream --tz ${SHOTS_TZ}`;
    /** 问这一台（`data` ＝ 那台常驻的目录，缺 ⇒ 这台自己的）的常驻问到了没有：30 秒上限。 */
    const askable = (data) =>
      `n=0; until printf '%s\\n' '{"cmd":"prefs-read","args":{}}' | ${data ? `CCM_DATA_DIR=${data} ` : ""}${BACKEND_IN_BOX} -- --resident-call --stdin-line --within-ms 5000 >/dev/null 2>&1; do n=$((n+1)); [ $n -lt 1500 ] || { echo "常驻${data ?? ""} 30 秒还问不到" >&2; exit 1; }; sleep 0.02; done`;
    if (m.peers?.length) {
      // 本机接远端那一跳的另一头：只听回环的 sshd（`--unshare-net`：这个沙箱自己的回环），它自己转进后台。
      const fwd = `${H}/.shots-setup/forward.sh`;
      writeFileSync(path.join(setup, "forward.sh"), forwarderSh(m.peers), { mode: 0o755 });
      writeFileSync(path.join(setup, "slow-sftp"), SLOW_SFTP_PY, { mode: 0o755 });
      // 假 ssh 问远端那几台的跑腿口用同一份（`ask` 那一形）。
      writeFileSync(path.join(setup, "shots-do"), doerPy(), { mode: 0o755 });
      writeFileSync(path.join(setup, "sshd_config"), sshdConfig(m.peers, fwd));
      sh.push(`/usr/sbin/sshd -f ${H}/.shots-setup/sshd_config -E ${H}/.shots-run/sshd.log`);
      // 远端各台的常驻与跑腿口都在了才起本机常驻（它一起来就去接各台；先到的那一下照真的那样会去 ensure）。
      for (const p of m.peers) {
        sh.push(askable(`${PEERS}/${p.k}`));
        sh.push(`n=0; until [ -S ${PEERS}/${p.k}/run/${DOER_SOCK} ]; do n=$((n+1)); [ $n -lt 1500 ] || { echo "第 ${p.k} 台的跑腿口 30 秒还没起" >&2; exit 1; }; sleep 0.02; done`);
      }
      // 正在装的那台：本机 monitor 带着这一版的后端字节（`~/.cc-monitor/bin/slots/<系统>-<架构>`，后端装的时候现读）。
      // 放的是去掉调试段的那一份（[`slotBytes`]）：shots 那一档是 debug 构建，原样超过后端整份读的上限（`BACKEND_BYTES_CAP`），会被当成没带。
      if (m.peers.some((p) => p.fake === "install")) {
        const slots = path.join(home, ".cc-monitor", "bin", "slots");
        mkdirSync(slots, { recursive: true });
        copyFileSync(slotBytes(), path.join(slots, "linux-x86_64"));
      }
    }
    if (m.resident) {
      // 这台的常驻：同一个家、同一台私有 tmux（钩子按槽位各占一格），日志另一份。远端各台的常驻由本机后端经 `--resident-call` 问、经 `--resident-attach` 接；
      // 本机那一台的常驻就是本机后端（各台的常驻流归它，`control/feeds.rs`）。
      // 问得到了才往下起 stdio 那一头：常驻起来那一下补的号色 · 接的共用目录在读盘之前就落定，截到的不随先后变。
      sh.push(`CCM_RESIDENT=1 CCM_BACKEND_STDERR_LOG=${H}/.shots-run/resident.log ${backend} </dev/null >/dev/null 2>&1 &`, askable());
      // 远端那几台：确保常驻那一问在这里跑（[`doerPy`]），口开在常驻的套接字目录里（本机沙箱挂得着的只有它）。
      if (!m.local) {
        writeFileSync(path.join(setup, "shots-do"), doerPy(), { mode: 0o755 });
        sh.push(`${DOER_IN_BOX} serve ${H}/.cc-monitor/run/${DOER_SOCK} ${BACKEND_IN_BOX} </dev/null >>${H}/.shots-run/doer.log 2>&1 &`);
      }
    }
    // 远端那几台：台架自己起它的沙箱（`makeWorld`），常驻问得到了说一声 `up`，之后只守着常驻（它的流归本机后端去接，没人读这台的标准输出）。
    // 本机那一台交给无头壳：接它的常驻（产品本机那一形：常驻先给 hello，attach 行进、回话那一行收掉，往后就是流 —— 壳那条读循环见到的是 hello 打头的流）。
    const stream = `{ printf '%s\\n' ${q(attachLine())}; exec cat; } | ${BACKEND_IN_BOX} -- --resident-attach | { IFS= read -r h && printf '%s\\n' "$h" && IFS= read -r _ && exec cat; }`;
    const held = m.primeHeld ?? [];
    // 往壳那一跳交的每一帧原样过（`sed -u`：逐行读、逐行冲，壳那一头照常按行读）；「读完了」那一帧（`session_primed`）另抄一行进
    // [`PRIMED_LOG`]：台架等「那份记录已读完」照它（[`primedOf`]）。不用 awk：mawk 读管道攒满缓冲才处理，会把 hello 那一行压住。
    const tap = `sed -u -e '/session_primed/w ${H}/.shots-run/${PRIMED_LOG}'`;
    if (!m.local) {
      if (held.length > 0) throw new Error(`${origin}：primeHeld 只演本机那一台（远端的流不经台架）`);
      sh.push("echo up", "wait");
    } else if (held.length === 0) sh.push(`${stream} | ${tap}`);
    else sh.push(`${stream} | ${primeHoldSh(held)} | ${tap}`);
    writeFileSync(path.join(setup, "run.sh"), sh.join("\n") + "\n");
    // tmux 在边界上的替身（`tmuxShim`）：放在沙箱 PATH 最前，后端照常敲 `tmux` 先碰到它；没给 ⇒ 那一格目录是空的。
    mkdirSync(path.join(home, ".shots-bin"), { recursive: true });
    if (m.tmuxShim) writeFileSync(path.join(home, ".shots-bin", "tmux"), tmuxShim(m.tmuxShim, sock), { mode: 0o755 });
    const env = {
      PATH: `${H}/.shots-bin:/usr/bin:/bin`,
      HOME: H,
      LANG: "C.UTF-8",
      TMUX_TMPDIR: `${H}/.shots-tmux`,
      XDG_RUNTIME_DIR: `${H}/.shots-run`,
      // 各台后端的诊断日志落在这台沙箱目录里、家目录外（`run/`，沙箱里挂成 `$XDG_RUNTIME_DIR`）：没截成时连同来往一起落盘（[`dumpTrace`]）。
      CCM_BACKEND_STDERR_LOG: `${H}/.shots-run/stderr.log`,
      TZ: SHOTS_TZ,
      CCM_SHOTS_NOW_MS: String(Math.round(now)),
    };
    const passwd = path.join(dir, "passwd");
    writeFileSync(passwd, `root:x:0:0:root:/root:/bin/sh\nuser:x:${process.getuid()}:${process.getgid()}:user:${H}:/bin/sh\n`);
    const box = [
      // `/tmp` 是空的；系统那一份 ssh 配置不进来（`/etc/ssh` 盖空）；账号表只有沙箱里这一个用户（`ssh -G` 照账号表找家目录与缺省用户名：
      // 读的是台架盘上的 `~/.ssh/config`、缺省用户名是 `user`，不随跑截图那台机器变、不带出它的登录名）。
      // 台架在沙箱里敲的工具落在盖掉的目录底下（调度的根在家目录 · 内存盘上）⇒ 那一项挂回原处（[`boxMounts`]）。
      ...boxMounts([tmuxBin(), bwrapBin(), pythonBin()]),
      "--bind", home, H,
      "--bind", path.join(dir, "tmux"), `${H}/.shots-tmux`,
      "--bind", path.join(dir, "run"), `${H}/.shots-run`,
      "--ro-bind", passwd, "/etc/passwd",
      "--ro-bind", bin, BACKEND_IN_BOX,
      // 本机那一台：sshd 的钥匙 · 各台远端常驻的套接字目录（问那台的常驻就连它）。
      ...(m.peers?.length ? ["--ro-bind", m.sshKeys, SSH_DIR, ...m.peers.flatMap((p) => ["--bind", p.run, `${PEERS}/${p.k}/run`])] : []),
      // 自成一个进程命名空间：沙箱的头一个进程一退（壳杀那一台 · 台架收场），替身与 tmux 跟着全没。
      "--unshare-pid", "--proc", "/proc",
      "--unshare-net", "--unshare-uts", "--hostname", "shots", "--die-with-parent",
      "--chdir", H,
      "--clearenv",
      ...Object.entries(env).flatMap(([k, v]) => ["--setenv", k, v]),
      "/bin/sh", `${H}/.shots-setup/run.sh`,
    ];
    // 每台一条整命令（沙箱 ＋ 后端），交给无头壳去起（它拿着各台的标准输入输出，就像壳拿着本机后端那一条）。
    return { argv: [bwrapBin(), ...box], doomed, paints, tmux: tmuxOf(dir), primed: m.local ? path.join(dir, "run", PRIMED_LOG) : null };
  }

  /** 无头壳：一行一个 JSON 进出（`shots_shell.rs` 头注）。 */
  function startShell(dir, w) {
    // 自成一个进程组：收场时整组杀（各台后端是它的子进程）。
    const child = spawn(shellBin, [], {
      detached: true,
      cwd: dir,
      env: { PATH: "/usr/bin:/bin", HOME: path.join(dir, "shell-home"), LANG: "C.UTF-8", TZ: SHOTS_TZ },
      stdio: ["pipe", "pipe", process.env.CCM_SHOTS_DEBUG ? "inherit" : "ignore"],
    });
    // 世界被收掉（`kill`）之后还有晚到的一格要回一句（如收场那一订的 `stop`）⇒ 往已经没了的壳写会 EPIPE：
    // 壳没了由下面 `exit` 那一支照实说（在等的问一律答「无头壳退了」），这里不让它变成整个 vite 进程的未处理异常。
    child.stdin.on("error", (e) => w.trace(`无头壳的标准输入写不进去：${e.message}`));
    const replies = new Map();
    let n = 0;
    let gone = null;
    const exited = new Promise((resolve) => {
      child.on("error", (e) => resolve((gone = e)));
      child.on("exit", (code) => {
        resolve((gone = new Error(`无头壳退了（${code}）`)));
        for (const r of replies.values()) r({ ok: false, fail: { err: { Ours: "Broken" }, body: [], detail: `无头壳退了（${code}）` } });
        replies.clear();
      });
      createInterface({ input: child.stdout, crlfDelay: Infinity }).on("line", (line) => {
        let f;
        try {
          f = JSON.parse(line);
        } catch {
          return;
        }
        if (f.t === "items") w.trace(`< sub=${f.sub} ${f.items.map((it) => (it.t === "frame" ? String(it.body ?? "").slice(0, 60) : it.t)).join(" | ").slice(0, 600)}`);
        else if (f.t !== "offer") w.trace(`< ${line.slice(0, 240)}`);
        if ((f.t === "reply" || f.t === "offer") && replies.has(f.n)) {
          const r = replies.get(f.n);
          replies.delete(f.n);
          r(f);
        } else if (f.t === "items" && w.inner.has(f.sub)) {
          w.inner.get(f.sub)(f.items);
        } else if (f.t === "items") {
          const msg = `data: ${JSON.stringify({ sub: f.sub, items: f.items })}\n\n`;
          if (w.listeners.length === 0) w.backlog.push(msg);
          for (const res of w.listeners) res.write(msg);
        }
      });
    });
    const send = (cmd) => {
      if (cmd.t !== "offer") w.trace(`> ${JSON.stringify(cmd).slice(0, 240)}`);
      child.stdin.write(JSON.stringify(cmd) + "\n");
    };
    const ask = (cmd) =>
      new Promise((resolve) => {
        const id = ++n;
        replies.set(id, resolve);
        send({ ...cmd, n: id });
      });
    /** `leftMs` ＝ 这一跳的期限（缺 ⇒ 30 秒；挂着等人答的那种由场景给长一些）。 */
    const call = (origin, op, args, view, leftMs = 30_000) => ask({ t: "call", origin, op, payload: JSON.stringify(args ?? {}), view: view ?? null, left_ms: leftMs });
    /** 各台都握上手（壳那一侧的入方向通道登记了）：隔一会儿问一次，30 秒上限。 */
    const up = async (origins) => {
      const until = Date.now() + 30_000;
      for (const origin of origins) {
        for (;;) {
          if (gone) throw gone;
          if ((await Promise.race([ask({ t: "offer", origin }), exited])).up === true) {
            w.trace(`${origin} 握上手了`);
            break;
          }
          if (Date.now() > until) throw new Error(`${origin} 的后端 30 秒没握上手`);
          await new Promise((r) => setTimeout(r, 20));
        }
      }
    };
    return { child, up, send, call };
  }

  /**
   * 起远端那一台的沙箱（整条命令同 `start` 交回的那一形）：自成一个进程组（收世界时整组杀）。开场说 `up` ⇒ 那台的常驻问得到了；
   * 没说就退了 ⇒ 带着它标准错误的末尾几行失败（不拖到本机那一跳 30 秒没握上手才露出来）。
   */
  function startBox(m, w) {
    const [prog, ...args] = m.argv;
    const child = spawn(prog, args, { detached: true, env: { PATH: "/usr/bin:/bin" }, stdio: ["ignore", "pipe", "pipe"] });
    w.boxes.push(child);
    w.boxOf.set(m.origin, child);
    let err = "";
    child.stderr.on("data", (d) => (err = (err + d).slice(-2000)));
    return new Promise((resolve, reject) => {
      child.on("error", (e) => reject(new Error(`${m.origin} 的沙箱起不来：${e.message}`)));
      child.on("exit", (code) => reject(new Error(`${m.origin} 的沙箱退了（${code}）：${err.trim().split("\n").slice(-5).join(" | ")}`)));
      createInterface({ input: child.stdout, crlfDelay: Infinity }).on("line", (line) => {
        w.trace(`${m.origin} 的沙箱 < ${line}`);
        if (line === "up") resolve();
      });
    });
  }

  /** 台架自己订的那几条（编号从这里往上，页里的订阅编号小得多）。 */
  let innerId = 1 << 30;

  /**
   * 收场的那几个（`/__ccm/end {origin}`：页里收到那台的清单之后发）：开页时它们还活着，这时才收场 ⇒ 后端照真的那一套裁「已结束」/「可重连」
   * （会话账本：摘除 ＋ 之后那一份 tmux 观测里挂不挂它），页上那张卡照真的那样变。台架自己订一条只看它的会话流（`session-lines/<sid>`，订上当场重放）：
   * 见到宣告才收场（关它那个 tmux 会话 / 只杀替身），见到裁出来的那一格才答。
   */
  async function endAll(body) {
    const w = worlds.get(body.key);
    if (!w) return;
    const mine = w.doomed.filter((d) => d.origin === body.origin);
    w.doomed = w.doomed.filter((d) => d.origin !== body.origin);
    await Promise.all(mine.map((d) => endOne(w, d)));
  }

  /** 一个收场的会话：等它的宣告 ⇒ 收场 ⇒ 等裁出来的那一格（上限是兜底的那个数）。 */
  function endOne(w, d) {
    const id = innerId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`${d.origin} 上 ${d.sid} 等到上限还没收场`)), WALL_CEILING_MS);
      let killed = false;
      w.inner.set(id, (items) => {
        for (const it of items) {
          if (it.t !== "frame") continue;
          const f = JSON.parse(it.body);
          // 宣告是那台的 `added` 帧；裁出来的去向是离开「活」的那一帧（[`settledAs`]）。
          const left = settledAs(f);
          if (!killed && f.added?.sid === d.sid) {
            killed = true;
            if (!d.act()) reject(new Error(`${d.origin} 上 ${d.sid} 的替身关不掉`));
          } else if (killed && left?.sid === d.sid && left.fate === d.fate) {
            clearTimeout(timer);
            w.inner.delete(id);
            w.sh.send({ t: "stop", id });
            resolve();
          }
        }
      });
      w.sh.send({ t: "sub", id, origin: d.origin, kind: `session-lines/${d.sid}`, want: 1 << 20 });
    });
  }

  async function makeWorld(body) {
    if (!existsSync(bin)) throw new Error(`真后端二进制不在：${bin}（先 cd src/backend && cargo build）`);
    if (!existsSync(shellBin)) throw new Error(`无头壳不在：${shellBin}（先 cd src/frontend/shell && cargo build --features shots --example ${SHELL_EXAMPLE}）`);
    const { key } = body;
    // 盘照配方由伺服造（性能台架），否则是页里交来的。
    if (body.diskFrom !== undefined && !disks) throw new Error("这个伺服不认照配方造盘（diskFrom）");
    const made = body.diskFrom !== undefined ? await disks(String(body.diskFrom)) : { machines: body.machines, tails: undefined };
    const { machines } = made;
    // 页里那一刻（页开头拨过钟）；没给 ⇒ 台架那一刻。
    const now = Number.isFinite(body.now) ? body.now : SHOTS_NOW_MS;
    kill(key);
    const dir = path.join(sandbox, "worlds", key.replace(/[^A-Za-z0-9_.-]/g, "_"));
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(path.join(dir, "shell-home"), { recursive: true });
    // 这屋子的钟比台架这一侧快多少（开页之后改的文件，修改时刻照这屋子的钟落）。
    const t0 = Date.now();
    const lines = [];
    const trace = (t) => {
      lines.push(`${String(Date.now() - t0).padStart(7)} ${t}`);
      if (lines.length > TRACE_KEEP) lines.splice(0, lines.length - TRACE_KEEP);
    };
    const w = { dir, homes: new Map(), paints: new Map(), doomed: [], inner: new Map(), listeners: [], backlog: [], shell: null, boxes: [], boxOf: new Map(), runOf: new Map(), shift: now - Date.now(), scene: String(body.scene ?? ""), lines, trace };
    worlds.set(key, w);
    for (const res of early.get(key) ?? []) attach(w, res);
    early.delete(key);
    // 本机后端问得到的那几台（`reach`）：各起一个常驻；本机那一台起 sshd、挂上它们的套接字目录（先建好，0700 同常驻自己建的那一形）。
    const order = Object.keys(machines);
    const reach = Object.entries(body.reach ?? {}).filter(([o]) => o !== LOCAL && o in machines);
    if (reach.length > 0 && !(LOCAL in machines)) throw new Error("世界里有 reach 却没有本机那一台");
    // 场景那张机器表是地址的来处：假 ssh 照表里那几台的口听（[`reachTable`]）。
    const table = reachTable(machines[LOCAL]?.files?.[".cc-monitor/machines.json"], reach);
    const peers = table.peers.map((p) => {
      const run = path.join(dir, `m${order.indexOf(p.origin)}`, "home", ".cc-monitor", "run");
      mkdirSync(run, { recursive: true, mode: 0o700 });
      w.runOf.set(p.origin, run);
      return { ...p, run };
    });
    const list = Object.entries(machines).map(([origin, m0], i) => {
      w.homes.set(origin, path.join(dir, `m${i}`, "home"));
      const m = {
        ...m0,
        // 本机那一台的常驻就是本机后端（各台的常驻流归它）；远端问得到的那几台也各起一个。
        local: origin === LOCAL,
        resident: origin === LOCAL || peers.some((p) => p.origin === origin),
        ...(origin === LOCAL && peers.length > 0
          ? {
              peers,
              sshKeys: sshKeys(sandbox),
              // 问得到的那几台换上台架那把私钥（本机后端一起来就照这张表去接各台）；整张照场景写：问不到的那几台照原样在表里（设置页列表照它画）。
              files: { ...m0.files, ".cc-monitor/machines.json": JSON.stringify({ version: 1, hosts: table.hosts }, null, 2) + "\n" },
            }
          : {}),
      };
      const { argv, doomed, paints, tmux, primed } = start(path.join(dir, `m${i}`), origin, m, now);
      if (primed) w.primedLog = primed;
      // 只有会话流到得了本机后端的那几台收得了场：问不到的那台没人起常驻、握不上手的那台（指纹变了）本机后端拒，它们的会话等不到宣告。
      if (m.resident && !peers.some((p) => p.origin === origin && p.handshake === false)) w.doomed.push(...doomed.map((d) => ({ ...d, origin, act: () => tmux(d.act) })));
      for (const [sid, fifo] of paints) w.paints.set(`${origin}\0${sid}`, fifo);
      return { origin, argv };
    });
    // 远端问得到的那几台：沙箱由台架起（无头壳照产品只起本机那一台），各台的常驻问得到了才往下（本机沙箱开场也等它们）。
    await Promise.all(list.filter((m) => peers.some((p) => p.origin === m.origin)).map((m) => startBox(m, w)));
    const sh = startShell(dir, w);
    w.shell = sh.child;
    w.sh = sh;
    sh.send({ t: "machines", machines: list.filter((m) => m.origin === LOCAL) });
    // 握上手：本机那一台，和本机后端照常接得上的那几台（演旧了 · 拖住 · 正在装 · 指纹变了的那几台由场景自己等它那一态）。
    await sh.up(list.filter((m) => m.origin === LOCAL || peers.some((p) => p.origin === m.origin && !p.fake && p.handshake !== false)).map((m) => m.origin));
    while (worlds.size > KEEP) kill(worlds.keys().next().value);
    w.trace("世界起好了，答页里");
    return made.tails === undefined ? { ok: true } : { ok: true, tails: made.tails };
  }

  /** 那个场景还留着的世界：各自的来往落盘（同一场景几个世界 ⇒ 几份，按起的先后编号）。 */
  function dumpTrace(scene) {
    const mine = [...worlds.values()].filter((w) => w.scene === scene);
    const dir = path.join(sandbox, "trace");
    mkdirSync(dir, { recursive: true });
    return mine.flatMap((w, i) => {
      const stem = path.join(dir, `${scene.replace(/[^A-Za-z0-9_.-]/g, "_")}${mine.length > 1 ? `.${i}` : ""}`);
      writeFileSync(`${stem}.log`, w.lines.join("\n") + "\n");
      // 各台后端自己的诊断日志（一台一份，按台名）。
      // 另有常驻那一份（`resident.log`）· 本机 sshd 那一份（`sshd.log`）· 远端跑腿口那一份（`doer.log`）：有就一并落。
      const backends = [...w.homes.keys()].flatMap((origin, m) =>
        ["stderr", "resident", "sshd", "doer"].flatMap((name) => {
          const log = path.join(w.dir, `m${m}`, "run", `${name}.log`);
          if (!existsSync(log)) return [];
          const to = `${stem}.${origin.replace(/[^A-Za-z0-9_.-]/g, "_")}.${name}.log`;
          writeFileSync(to, readFileSync(log));
          return [to];
        }),
      );
      return [`${stem}.log`, ...backends];
    });
  }

  async function call(body) {
    const w = worlds.get(body.key);
    if (!w) return { ok: false, fail: { err: { Ours: "Misuse" }, body: [], detail: `没有这个世界：${body.key}` } };
    return w.sh.call(body.origin, body.op, body.args, body.view, body.leftMs);
  }

  /**
   * 那台断了（`/__ccm/kill`）：本机那一台 ⇒ 无头壳杀它的后端。远端那一台两跳都断，同真断网：先放下断了的记号（假 ssh 从这一刻起
   * 每一跳都退 255，本机后端问 · 接 · 确保常驻都够不着），再整组杀它的沙箱（本机后端接着的那条常驻流当场断）。
   */
  function cut(w, origin) {
    const run = w.runOf.get(origin);
    const box = w.boxOf.get(origin);
    if (run === undefined || box === undefined) {
      w.sh.send({ t: "kill", origin });
      return;
    }
    writeFileSync(path.join(run, CUT_MARK), "");
    w.trace(`${origin} 断了（假 ssh 拒它 · 它的沙箱整组杀）`);
    try {
      process.kill(-box.pid, "SIGKILL");
    } catch {
      // 已经退了
    }
  }

  /** 本机后端已发过「读完了」（`session_primed`）的那几个会话（[`PRIMED_LOG`] 里抄下的；世界不在 · 还没有一帧 ⇒ 空）。 */
  function primedOf(w) {
    if (!w?.primedLog || !existsSync(w.primedLog)) return [];
    return readFileSync(w.primedLog, "utf8")
      .split("\n")
      // 远端那几台的帧经本机后端转来时包了一层（`relayed`），sid 照「读完了」那一帧自己那一格取。
      .flatMap((l) => {
        const m = /session_primed\\?",\\?"sid\\?":\\?"([^"\\]+)/.exec(l);
        return m ? [m[1]] : [];
      });
  }

  /** 页里的订阅那几样原样交给无头壳（窗口只有一扇）。 */
  function tell(url, body) {
    const w = worlds.get(body.key);
    if (!w) return;
    w.trace(`http ${url}`);
    if (url === "/__ccm/sub") w.sh.send({ t: "sub", id: body.id, origin: body.origin, kind: body.kind, want: body.want });
    else if (url === "/__ccm/want") w.sh.send({ t: "want", id: body.id, more: body.more });
    else if (url === "/__ccm/stop") w.sh.send({ t: "stop", id: body.id });
    else if (url === "/__ccm/ready") w.sh.send({ t: "ready", priority_sid: body.priority_sid ?? null });
    else if (url === "/__ccm/kill") cut(w, String(body.origin));
    else if (url === "/__ccm/watch") w.sh.send({ t: "watch", sessions: body.sessions });
    else if (url === "/__ccm/kept") w.sh.send({ t: "kept", sessions: body.sessions });
    else if (url === "/__ccm/status") {
      // 那一家改了自己 pidfile 里的状态（答了框 ⇒ 接着跑）：找到那个会话的那一份，改状态那几格（原词）。
      const dir = path.join(w.homes.get(body.origin) ?? "", ".claude", "sessions");
      for (const f of existsSync(dir) ? readdirSync(dir) : []) {
        const p = path.join(dir, f);
        const v = JSON.parse(readFileSync(p, "utf8"));
        if (v.sessionId !== body.sid) continue;
        v.status = String(body.status);
        if (body.waitingFor) v.waitingFor = String(body.waitingFor);
        else delete v.waitingFor;
        v.statusUpdatedAt = Date.now() + w.shift;
        writeFileSync(p, JSON.stringify(v));
      }
    } else if (url === "/__ccm/paint") {
      // 那个会话的替身往自己的窗格里再印一段（原样的终端输出）：写进它读的那个命名管道。
      const fifo = w.paints.get(`${body.origin}\0${body.sid}`);
      if (!fifo) throw new Error(`${body.origin} 上 ${body.sid} 没有住在窗格里的替身`);
      appendFileSync(fifo, String(body.text));
    } else if (url === "/__ccm/write") {
      const home = w.homes.get(body.origin);
      const rel = String(body.rel);
      if (!home || rel.startsWith("/") || rel.split("/").includes("..")) throw new Error(`改不了：${body.origin} · ${rel}`);
      mkdirSync(path.dirname(path.join(home, rel)), { recursive: true });
      // 记录文件往后长（会话又写了几行）⇒ 接在末尾写，不截断重写（watcher 读到的是一份变短又变长的文件，会从头再读）。
      if (body.append) appendFileSync(path.join(home, rel), String(body.text));
      else writeFileSync(path.join(home, rel), String(body.text));
      const at = (Date.now() + w.shift) / 1000;
      utimesSync(path.join(home, rel), at, at);
    }
  }

  const readBody = (req) =>
    new Promise((resolve, reject) => {
      let s = "";
      req.setEncoding("utf8");
      req.on("data", (d) => (s += d));
      req.on("end", () => resolve(s));
      req.on("error", reject);
    });

  const TELL = new Set(["/__ccm/sub", "/__ccm/want", "/__ccm/stop", "/__ccm/ready", "/__ccm/kill", "/__ccm/watch", "/__ccm/kept", "/__ccm/write", "/__ccm/status", "/__ccm/paint"]);

  /** 事件流接在那个世界上：攒着的格先补上，之后来一格写一格。 */
  function attach(w, res) {
    w.trace(`http /__ccm/items 接上（积着 ${w.backlog.length} 格）`);
    for (const msg of w.backlog.splice(0)) res.write(msg);
    w.listeners.push(res);
    res.on("close", () => (w.listeners = w.listeners.filter((x) => x !== res)));
  }

  async function serve(req, res, next) {
    if (req.method === "GET" && req.url?.startsWith("/__ccm/items?")) {
      // 页里和起世界那一问同时连（`fake/backend.ts`）：头当场写，世界还没起好就先收着，起好了再接上（`makeWorld`）。
      const key = new URL(req.url, "http://x").searchParams.get("key");
      res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache", connection: "keep-alive" });
      res.write(":\n\n");
      const w = worlds.get(key);
      if (w) return attach(w, res);
      early.set(key, [...(early.get(key) ?? []), res]);
      res.on("close", () => {
        const left = (early.get(key) ?? []).filter((x) => x !== res);
        if (left.length > 0) early.set(key, left);
        else early.delete(key);
      });
      return;
    }
    if (req.method !== "POST" || !(req.url === "/__ccm/world" || req.url === "/__ccm/call" || req.url === "/__ccm/end" || req.url === "/__ccm/trace" || req.url === "/__ccm/primed" || TELL.has(req.url))) return next();
    try {
      const body = JSON.parse(await readBody(req));
      let out = { ok: true };
      if (req.url === "/__ccm/world") out = await makeWorld(body);
      else if (req.url === "/__ccm/call") out = await call(body);
      else if (req.url === "/__ccm/end") {
        worlds.get(body.key)?.trace(`http /__ccm/end ${body.origin}`);
        await endAll(body);
        worlds.get(body.key)?.trace(`http /__ccm/end ${body.origin} 收完了`);
      } else if (req.url === "/__ccm/trace") out = { files: dumpTrace(String(body.scene ?? "")) };
      else if (req.url === "/__ccm/primed") out = { sids: primedOf(worlds.get(body.key)) };
      else tell(req.url, body);
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify(out));
    } catch (e) {
      res.statusCode = 500;
      res.end(JSON.stringify({ error: e instanceof Error ? e.message : String(e) }));
    }
  }

  return {
    /** vite 插件：两个口挂在开发服务器与预览服务器上（截图工具用前者，性能台架用后者）。 */
    plugin: {
      name: "ccm-shots-real-backend",
      configureServer(server) {
        server.middlewares.use(serve);
      },
      configurePreviewServer(server) {
        server.middlewares.use(serve);
      },
    },
    close() {
      for (const k of [...worlds.keys()]) kill(k);
    },
  };
}
