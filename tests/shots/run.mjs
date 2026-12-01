/**
 * 截图工具：把 cc-monitor 的每个界面、每种状态真画出来截图，出一页图集（`index.html`）。
 *
 *   npm run shots -- [--out <目录>] [--only <正则>] [--from <文件…>] [--repeat <N>] [--no-filewin] [--no-web] [--webkit]
 *
 * `--from <文件…>`：只截这几份场景文件定义的场景（相对 `tests/shots/`，如 `scenes/acct.ts` · `filewin.mjs`）；
 *   照收 `plan.py <仓根> --shots` 印的那一行（`PLAN-SHOTS: all` ⇒ 全部 · 列表 ⇒ 那几份 · 空 ⇒ 一张不截）。截图组里没有的名字 ⇒ 说清、退 2（`from.mjs`）。
 *
 * `--webkit`：网页场景换 WebKitGTK 截（Linux 桌面版壳的那一个引擎；`webkit.mjs`），图默认落 `.build/shots-webkit/`。
 *   系统没有 python-gi WebKit2 ⇒ 照实说缺哪一样、跳过，不装。
 *
 * `--repeat N`：每个网页场景连拍 N 次（同一份代码、同一份世界），各次的画面要相同（只比可视区里的图：差 1px 的落点与抗锯齿不算，
 *   视口外占位撑出来的 scrollTop 不比，见 `same-picture.mjs`），不同 ⇒ 记进问题表（同一份输入画出两种样子 = 先后不定）。
 *   图存第一次的，画面不同的那几次另存 `<场景>.rep<N>.png`。
 *
 * - 网页那三扇窗：仓里那份 vite ＋ 无头 Chromium ＋ 页里的假适配层（`fake/`，站在壳的位置）＋ 真后端（`real/pool.mjs`：每个场景每台机器一个，
 *   读场景造的盘上原始文件 `disk/`）。场景见 `scenes/`。
 * - 文件窗口（egui）：私有 Xvfb 上起那一格截图测试（`tests/frontend/filewin/workspace_tests.rs` 末尾），
 *   一张图一个进程（winit 一个进程只许建一个事件循环）。
 * - 隔离：浏览器与 vite 的 HOME 都在 `.build/shots-sandbox/` 里；真后端各在一个 bwrap 里（家目录挂成 `/home/user`、断网）；
 *   不起 claude、不碰用户的 tmux、不连任何机器。
 *
 * 浏览器：环境变量 `CCM_SHOTS_CHROME` 指定，不给就找 Playwright 缓存里的 Chrome for Testing；HOME 换成了沙箱也找登录用户家目录里那一份，
 *   编译的工具链同样（`host-tools.mjs`）。
 * 一张网页图没截成：✗ 那一行当场印原因；那一页的世界里台架 ⇄ 无头壳的来往（带毫秒）与各台后端的诊断日志落进 `.build/shots-sandbox/trace/<场景>.*`，
 * 问题表里点名。查偶发没截成先看来往里「哪一刻起没声了」、后端日志里有没有 `stale sessions json ignored` 之类的拒绝。
 */
import { spawn } from "node:child_process";
import { closeSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync, writeSync } from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Cdp, Page, sleep } from "./cdp.mjs";
import { FILEWIN_SCENES, shootFilewin } from "./filewin.mjs";
import { FILEWIN_FILE, parseFrom, shotFiles, unknownFiles } from "./from.mjs";
import { findChrome } from "./host-tools.mjs";
import { writeIndex } from "./index-page.mjs";
import { buildBins, pinDateSource, scrubbedEnv, SHOTS_TZ } from "./real/pool.mjs";
import { picturesDiffer } from "./same-picture.mjs";
import { shootWebkit, webkitMissing } from "./webkit.mjs";

// 等页里起好的上限：兜底的那一个数（与 `tests/test-support/wall-ceiling.ts` · Rust `guard_core::wall::CEILING_SECS` 同值，
// 判据 `wall_ceiling` 逐份核）。上限短了，机器负载高时随机漏图；等到了就走，不白等。
const WALL_CEILING_MS = 300_000;

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const args = parseArgs(process.argv.slice(2));
const out = path.resolve(args.out ?? path.join(repo, args.webkit ? ".build/shots-webkit" : ".build/shots"));
const sandbox = path.join(repo, ".build/shots-sandbox");
const only = args.only ? new RegExp(args.only) : null;
const repeat = args.repeat === undefined ? 1 : Number(args.repeat);
if (!Number.isInteger(repeat) || repeat < 1) {
  console.error(`--repeat 要一个正整数（给的是 ${args.repeat}）`);
  process.exit(2);
}
// `null` ＝ 全部；文件列表 ＝ 只那几份。
const from = args.from === undefined ? null : parseFrom(args.from);
const strays = unknownFiles(from, shotFiles(repo));
if (strays.length > 0) {
  console.error(`--from 点的这几份不是截图组里的场景文件：${strays.join(" ")}（认得的见 tests/scripts/gate-affected/map 的 @shot- 那几行）`);
  process.exit(2);
}
const webWanted = !args["no-web"] && (from === null || from.some((f) => f !== FILEWIN_FILE));
const filewinWanted = !args["no-filewin"] && (from === null || from.includes(FILEWIN_FILE));
/** 清单页：带 `from` ⇒ 只列那几份文件里的场景。 */
const manifestPath = `tests/shots/manifest.html${from === null ? "" : `?from=${encodeURIComponent(from.join(","))}`}`;

const children = [];
const cleanup = () => {
  for (const c of children.reverse()) {
    try {
      process.kill(c.pid, "SIGTERM");
    } catch {
      // 已经退了
    }
  }
};
process.on("exit", cleanup);
process.on("SIGINT", () => process.exit(130));
process.on("SIGTERM", () => process.exit(143));

holdSandbox();
rmSync(sandbox, { recursive: true, force: true });
mkdirSync(path.join(sandbox, "home"), { recursive: true });
mkdirSync(out, { recursive: true });

/** 起浏览器 / vite / 文件窗口那几个子进程用：再把 HOME 换成沙箱、XDG 那几格与桌面会话总线摘掉（测试不碰用户的桌面会话），时区给死（`SHOTS_TZ`）。 */
function isolatedEnv(extra = {}) {
  const env = scrubbedEnv({ HOME: path.join(sandbox, "home"), TZ: SHOTS_TZ, ...extra });
  for (const k of ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"]) delete env[k];
  return env;
}

/**
 * 输入框里的光标不画：它按真钟一明一暗（减少动画管不到它），截下来那一帧有没有它看运气。输入框有没有焦点看焦点环。
 */
const NO_CARET = `\ndocument.addEventListener("DOMContentLoaded", () => { const s = document.createElement("style"); s.textContent = "*, *::before, *::after { caret-color: transparent !important; }"; document.head.append(s); });`;

const results = [];
const problems = [];

if (webWanted) await shootWeb();
if (filewinWanted) {
  const scenes = FILEWIN_SCENES.filter((s) => !only || only.test(s.id));
  if (scenes.length > 0) {
    const r = await shootFilewin({ repo, sandbox, out, scenes, env: isolatedEnv(), buildEnv: scrubbedEnv(), children });
    results.push(...r.results);
    problems.push(...r.problems);
  }
}

// 图集：本次没重截的、上一次留下的图也列进去（按场景清单的顺序）。
writeIndex(out, results);
console.log(`\n截了 ${results.filter((r) => r.ok).length} 张；图集：${path.join(out, "index.html")}`);
if (problems.length > 0) {
  console.log(`\n⚠ ${problems.length} 处要看：`);
  for (const p of problems) console.log(`  - ${p}`);
}
writeFileSync(path.join(out, "problems.txt"), problems.join("\n") + "\n");
cleanup();
// 问题表必须是空的：假后端答不上 · 页里报错 · 没截成 · 排版不对，哪一样都算红（不只看「截成没截成」）。
process.exit(results.some((r) => !r.ok) || problems.length > 0 ? 1 : 0);

async function shootWeb() {
  if (args.webkit) {
    const missing = webkitMissing(isolatedEnv());
    if (missing) {
      console.log(`WebKitGTK 那一份跳过：这台没有 python-gi WebKit2 4.1 · libwebkit2gtk-4.1 · libcairo（${missing}）；不装`);
      return;
    }
  }
  // 真后端与无头壳：本树那一份（增量编；编要真 HOME，别的照摘）。外面给了 `CCM_SHOTS_BACKEND` 就用那一份后端。
  const broken = buildBins({ repo });
  if (broken) {
    problems.push(broken);
    return;
  }
  const port = await freePort();
  const vite = spawn(process.execPath, [path.join(repo, "tests/shots/serve.mjs"), String(port)], {
    cwd: repo,
    env: isolatedEnv({ CCM_SHOTS_SANDBOX: sandbox }),
    stdio: ["ignore", "pipe", "inherit"],
  });
  children.push(vite);
  await new Promise((resolve, reject) => {
    let buf = "";
    vite.stdout.on("data", (d) => {
      buf += String(d);
      if (buf.includes(`READY ${port}`)) resolve();
    });
    vite.on("exit", (code) => reject(new Error(`vite 起不来（退出码 ${code}）`)));
  });
  const base = `http://127.0.0.1:${port}`;

  if (args.webkit) {
    const r = await shootWebkit({ repo, base, out, sandbox, manifestPath, only: args.only, boot: pinDateSource() + NO_CARET, env: isolatedEnv(), children, ceilingMs: WALL_CEILING_MS });
    results.push(...r.results);
    problems.push(...r.problems);
    if (r.skipped.length > 0) console.log(`\nWebKitGTK 跳过 ${r.skipped.length} 幕（要调试口那一套真输入）：\n${r.skipped.map((s) => `  - ${s}`).join("\n")}`);
    return;
  }

  const chrome = findChrome(process.env);
  const profile = path.join(sandbox, "chrome");
  const browser = spawn(
    chrome,
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--no-sandbox",
      "--disable-gpu",
      // 钥匙用浏览器自己的明文存储，不问桌面钥匙环（它的登录集合锁着时网络进程一直等，每个 http 页面都挂着）
      "--password-store=basic",
      "--force-device-scale-factor=1",
      "--force-color-profile=srgb",
      "--lang=zh-CN",
      "--window-size=1280,800",
      "about:blank",
    ],
    { env: isolatedEnv(), stdio: ["ignore", "ignore", "pipe"] },
  );
  children.push(browser);
  const wsUrl = await devtoolsUrl(browser);
  const cdp = await Cdp.connect(wsUrl);

  // 清单
  const probe = await Page.open(cdp, 800, 600, 1, { boot: pinDateSource() + NO_CARET, reducedMotion: true, hideScrollbars: true });
  await probe.goto(`${base}/${manifestPath}`);
  await probe.waitFor("window.__shotsManifest", WALL_CEILING_MS);
  const manifest = await probe.eval("window.__shotsManifest");
  await probe.close();

  const scenes = manifest.filter((s) => !only || only.test(s.id));
  console.log(`网页场景 ${scenes.length} 个`);
  // 先热一次：vite 第一次按需编译整张模块图要几秒，别算进第一张图的时限。
  const warm = await Page.open(cdp, 1280, 800, 1, { boot: pinDateSource() + NO_CARET, reducedMotion: true, hideScrollbars: true });
  await warm.goto(`${base}/index.html?scene=`);
  await pageFinished(warm).catch(() => {});
  await warm.goto(`${base}/settings.html?scene=`);
  await pageFinished(warm).catch(() => {});
  await warm.close();

  // 连拍（`--repeat`）：每个场景第一次拍的 PNG，后几次拿来比（`same-picture.mjs`）。
  const firstShot = new Map();
  shooting: for (const s of scenes) for (let rep = 0; rep < repeat; rep++) {
    const file = path.join(out, s.dir, `${s.id}.png`);
    mkdirSync(path.dirname(file), { recursive: true });
    let page;
    try {
      page = await Page.open(cdp, s.width, s.height, s.scale ?? 1, { boot: pinDateSource() + NO_CARET, reducedMotion: true, hideScrollbars: s.scrollbars !== true });
    } catch (e) {
      // 连新页都开不出：浏览器不回话了，余下的每一张都会照样等满上限 ⇒ 这一趟到此为止，说清还剩几张。
      const why = e instanceof Error ? e.message : String(e);
      const left = scenes.length - scenes.indexOf(s);
      problems.push(`${s.id}：开不出新页 —— ${why}；余下 ${left} 张没截`);
      results.push({ ...s, file: path.relative(out, file), ok: false });
      console.log(`✗ ${s.dir}/${s.id} —— 开不出新页：${why}`);
      break shooting;
    }
    let ok = true;
    let note = "";
    try {
      await page.goto(`${base}/${s.page}.html?scene=${encodeURIComponent(s.id)}${s.query ? `&${s.query}` : ""}`);
      await pageFinished(page);
      const h = await page.eval("({ state: window.__shots.state, error: window.__shots.error, unhandled: window.__shots.unhandled, layout: window.__shots.layout ?? [] })");
      const mouse = await page.eval("window.__shots.mouse ?? null");
      if (mouse) {
        // 真鼠标（页里派的指针事件不算）：按下 ·（有终点就分几步移过去）· 按着时跑场景那一段 · 松开；松开之后问场景对不对。
        // 拖：松在 `to` 横向的正中、顶边往里 3px（号牌那一排横着走；竖着的列表两者同一列）。点：原地松开。
        const x1 = mouse.x1 ?? mouse.x0;
        const y1 = mouse.y1 ?? mouse.y0;
        const steps = mouse.x1 === undefined && mouse.y1 === undefined ? 0 : 8;
        const at = (k, extra) => page.send("Input.dispatchMouseEvent", { x: mouse.x0 + (steps ? ((x1 - mouse.x0) * k) / steps : 0), y: mouse.y0 + (steps ? ((y1 - mouse.y0) * k) / steps : 0), ...extra });
        await at(0, { type: "mouseMoved" });
        await at(0, { type: "mousePressed", button: "left", buttons: 1, clickCount: 1 });
        for (let k = 1; k <= steps; k++) {
          await sleep(30);
          await at(k, { type: "mouseMoved", button: "left", buttons: 1 });
        }
        await page.eval("window.__shots.whileHeld()");
        await at(steps, { type: "mouseReleased", button: "left", buttons: 0, clickCount: 1 });
        const why = await page.eval("window.__shots.afterMouse()");
        if (why) problems.push(`${s.id}：真鼠标那一下 —— ${why}`);
      }
      const pt = await page.eval("window.__shots.pointer ?? null");
      if (pt) {
        // 真鼠标停上去（CSS :hover 只认它），等过渡落定再量排版。
        await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: pt.x, y: pt.y });
        await sleep(400);
        h.layout = await page.eval("window.__shots.remeasure()");
      }
      if (h.state === "failed") {
        ok = false;
        note = h.error;
      }
      if (h.unhandled.length > 0) problems.push(`${s.id}：假后端答不上 ${h.unhandled.join("、")}`);
      // 让最后一帧落定（过渡动画、字体）
      await sleep(350);
      const png = await page.png();
      if (rep === 0) {
        writeFileSync(file, png);
        firstShot.set(s.id, png);
      } else {
        const first = firstShot.get(s.id);
        const off = first ? picturesDiffer(first, png) : 0;
        if (off > 0) {
          // 不同的那一次也存下（`<场景>.rep<N>.png`），问题表点名它，两张摆在一起看得出差在哪。
          const other = file.replace(/\.png$/, `.rep${rep + 1}.png`);
          writeFileSync(other, png);
          problems.push(`${s.id}：连拍第 ${rep + 1} 次与第 1 次画面不同（${off === Infinity ? "尺寸不同" : `${off} 个像素对不上`}）：${path.relative(out, other)}`);
        }
      }
      // 排版量出了问题：图照存（看得见哪里不对），这一张算没过。
      if (h.layout.length > 0) {
        ok = false;
        note = `排版：${h.layout.join("；")}`;
      }
    } catch (e) {
      ok = false;
      note = e instanceof Error ? e.message : String(e);
    }
    if (!ok && !note.startsWith("排版：")) {
      // 台架与无头壳之间的来往（谁问了什么、壳交了什么、哪一刻起没声了）：查偶发没截成时第一份要看的。
      const t = await fetch(`${base}/__ccm/trace`, { method: "POST", body: JSON.stringify({ scene: s.id }), signal: AbortSignal.timeout(WALL_CEILING_MS) })
        .then((r) => r.json())
        .catch(() => null);
      if (t?.files?.length) note = `${note.split("\n")[0]}（来往：${t.files.join("、")}）`;
    }
    const errs = page.consoleLines.filter((l) => l.startsWith("[error]") || l.startsWith("[exception]"));
    if (errs.length > 0) problems.push(`${s.id}：页里报错 ${errs.slice(0, 3).join(" | ").slice(0, 400)}`);
    if (!ok) problems.push(`${s.id}：${note.startsWith("排版：") ? note : `没截成 —— ${note.split("\n")[0]}`}`);
    writeFileSync(path.join(sandbox, `${s.id}.console.txt`), page.consoleLines.join("\n"));
    await page.close().catch((e) => problems.push(`${s.id}：关页没回话 —— ${e instanceof Error ? e.message : String(e)}`));
    if (rep > 0) continue;
    results.push({ ...s, file: path.relative(out, file), ok });
    console.log(`${ok ? "✓" : "✗"} ${s.dir}/${s.id}${ok ? "" : ` —— ${note.split("\n")[0].slice(0, 300)}`}`);
  }
  cdp.close();
}

/**
 * 等这一页的场景落定（`window.__shots.finished`：做完 / 没做成，按事件等）。场景里每一处等都有兜底上限、到了就说在等什么（`state: failed` ＋ 原话），
 * 所以这里不另起一个同样长的钟：两边一样长的话，这边先到就只剩一句「还在 booting」，真正卡在哪一步的那句被盖掉。
 * 只兜「页里连那一步都没走到」（假适配层没装上 · 场景里有一处不带上限的等）：两倍上限还没落定 ⇒ 抛。
 */
async function pageFinished(page) {
  let timer;
  const cap = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(`等了 ${(2 * WALL_CEILING_MS) / 1000} 秒，场景既没做完也没报错（页里有一处不带上限的等？）`)), 2 * WALL_CEILING_MS);
  });
  try {
    await Promise.race([page.eval("window.__shots ? window.__shots.finished : Promise.reject(new Error('页里没有 window.__shots：假适配层没装上'))", 2 * WALL_CEILING_MS), cap]);
  } finally {
    clearTimeout(timer);
  }
}

/**
 * 同一棵树里同时只许跑一趟：沙箱（`.build/shots-sandbox`）是这棵树固定的一处，后起的那趟一开头就把它整个删掉重建，
 * 先起的那趟的各台后端、来往、浏览器档一起没了（10-12 撞过：同一棵树起了两趟，先起的那趟的图全乱）。
 * 占位文件 `<沙箱>.pid` 记着占着的那趟的 pid（`wx` 建，建不了就看它还在不在）；它还在 ⇒ 说清楚、退出码 2；不在了（上一趟崩了）⇒ 接过来。
 */
function holdSandbox() {
  const lock = `${sandbox}.pid`;
  mkdirSync(path.dirname(lock), { recursive: true });
  for (;;) {
    try {
      const fd = openSync(lock, "wx");
      writeSync(fd, String(process.pid));
      closeSync(fd);
      process.on("exit", () => {
        if (readFileSync(lock, "utf8").trim() === String(process.pid)) rmSync(lock, { force: true });
      });
      return;
    } catch (e) {
      if (e?.code !== "EEXIST") throw e;
    }
    const other = Number(readFileSync(lock, "utf8").trim());
    let alive = false;
    try {
      alive = Number.isInteger(other) && other > 0 && readFileSync(`/proc/${other}/cmdline`, "utf8").includes("tests/shots/run.mjs");
    } catch {
      // 那个进程不在了
    }
    if (alive) {
      console.error(`这棵树里已经有一趟截图在跑（pid ${other}，沙箱 ${sandbox}）：等它跑完再起，或换一棵树`);
      process.exit(2);
    }
    rmSync(lock, { force: true });
  }
}

/**
 * 浏览器报出的调试口：等它在标准错误上打的那一行（`DevTools listening on ws://…`），或者等它退出（退出码 ＋ 最后几行原话）。
 * 按事件等，不按轮数：机器忙时起浏览器要多久说不准，而它真起不来的时候会退出、会说为什么。
 * 两样都没等到才算超时（2 分钟，只为不永远挂着），超时那一句说清楚在等哪两样。
 */
function devtoolsUrl(browser) {
  return new Promise((resolve, reject) => {
    let tail = "";
    const done = (f) => {
      clearTimeout(timer);
      browser.stderr.off("data", onData);
      browser.off("exit", onExit);
      // 之后它照样往标准错误写：接着放掉，别让管子写满把浏览器卡住。
      browser.stderr.resume();
      f();
    };
    const onData = (d) => {
      tail = (tail + String(d)).slice(-4000);
      const m = /DevTools listening on (ws:\/\/\S+)/.exec(tail);
      if (m) done(() => resolve(m[1]));
    };
    const onExit = (code, sig) => done(() => reject(new Error(`浏览器没报出调试口就退了（退出码 ${code}${sig ? ` · 信号 ${sig}` : ""}）：\n${tail.trim().split("\n").slice(-8).join("\n")}`)));
    const timer = setTimeout(() => done(() => reject(new Error(`等了 120 秒：浏览器既没在标准错误上报出调试口那一行，也没退出`))), 120_000);
    browser.stderr.on("data", onData);
    browser.on("exit", onExit);
  });
}

function freePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, "127.0.0.1", () => {
      const { port } = srv.address();
      srv.close(() => resolve(port));
    });
    srv.on("error", reject);
  });
}

function parseArgs(argv) {
  const o = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (!a.startsWith("--")) continue;
    const k = a.slice(2);
    if (["out", "only", "repeat"].includes(k)) o[k] = argv[++i];
    else if (k === "from") {
      // 收到下一个 `--` 打头的为止（文件可以一个都没有：`PLAN-SHOTS:` 后面是空的 ⇒ 一张不截）。
      o.from = [];
      while (i + 1 < argv.length && !argv[i + 1].startsWith("--")) o.from.push(argv[++i]);
    } else o[k] = true;
  }
  return o;
}

