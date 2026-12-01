// 真壳那一条的探针（`tests/scripts/win-shell-ipc.sh` 送进 Win11 虚拟机、在那里跑）：经 WebView2 的远程调试口进主窗口那一页，
// 照界面那一处（`commands.attach_stage`）的样子把几个字节原样交 `invoke("attach_stage", Uint8Array)`，再读回壳写的那一份比字节。
// 两样都过才绿：① 回的是暂存区里一份 `.part`、字节与交的一致；② 页里没有 Tauri 那句「IPC custom protocol failed」——
// 有它就是 IPC 退到了 postMessage（原样字节在那条路上被写成 JSON 数组）。
//   用法：node win-shell-ipc.mjs <调试口> <等页起来的秒数>
import { readFileSync, rmSync } from "node:fs";

const [port, waitS] = process.argv.slice(2).map(Number);
const red = (why) => {
  console.log(`probe: 红 · ${why}`);
  process.exit(1);
};

async function page() {
  const until = Date.now() + waitS * 1000;
  for (;;) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const p = list.find((t) => t.type === "page" && t.url.startsWith("http://tauri.localhost/"));
      if (p) return p;
    } catch {
      // 调试口还没起来
    }
    if (Date.now() > until) red(`${waitS} 秒里调试口 ${port} 上没有 http://tauri.localhost/ 那一页（壳没起来，或没照发版那一形内嵌前端）`);
    await new Promise((r) => setTimeout(r, 500));
  }
}

const target = await page();
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r, j) => {
  ws.addEventListener("open", r);
  ws.addEventListener("error", () => j(new Error("调试口的 WebSocket 连接失败")));
});
let n = 0;
const pending = new Map();
const said = [];
ws.addEventListener("message", (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id !== undefined && pending.has(m.id)) {
    pending.get(m.id)(m);
    pending.delete(m.id);
  } else if (m.method === "Runtime.consoleAPICalled") {
    said.push(m.params.args.map((a) => a.value ?? a.description ?? "").join(" "));
  } else if (m.method === "Log.entryAdded") {
    said.push(m.params.entry.text);
  }
});
const send = (method, params = {}) =>
  new Promise((r) => {
    const id = ++n;
    pending.set(id, r);
    ws.send(JSON.stringify({ id, method, params }));
  });

// 页起来时的那几问早就发过了：Runtime / Log 一开，之前攒下的控制台与日志条目会补交过来。
await send("Runtime.enable");
await send("Log.enable");

// 交的字节：0..255 全有（JSON 化成数组、按 UTF-8 解都会走样），再拼长一点。
const bytes = Array.from({ length: 4096 + 7 }, (_, i) => (i * 37 + 11) % 256);
const r = await send("Runtime.evaluate", {
  expression: `(async () => {
    try {
      return { ok: await window.__TAURI_INTERNALS__.invoke("attach_stage", new Uint8Array(${JSON.stringify(bytes)})) };
    } catch (e) {
      return { fail: typeof e === "string" ? e : JSON.stringify(e) };
    }
  })()`,
  awaitPromise: true,
  returnByValue: true,
});
await new Promise((res) => setTimeout(res, 300));
ws.close();

const fellBack = said.filter((s) => s.includes("IPC custom protocol failed") || s.includes("ipc.localhost"));
const v = r.result?.result?.value;
if (!v) red(`页里那一问没回值：${JSON.stringify(r.result ?? r.error)}`);
if (v.fail !== undefined) {
  red(`attach_stage 没成：${v.fail}${fellBack.length ? `；页里：${fellBack.join(" | ")}` : ""}`);
}
const at = v.ok;
if (typeof at !== "string" || !at.endsWith(".part") || !at.replaceAll("\\", "/").includes("/.cc-monitor/staging/")) {
  red(`attach_stage 回的不是暂存区里的一份：${JSON.stringify(at)}`);
}
let got;
try {
  got = readFileSync(at);
} catch (e) {
  red(`读不回壳写的那一份 ${at}：${e.message}`);
}
rmSync(at, { force: true });
if (got.length !== bytes.length || got.some((b, i) => b !== bytes[i])) {
  red(`壳写的那一份与交的字节不一致（交 ${bytes.length} 个，写了 ${got.length} 个）`);
}
if (fellBack.length) red(`字节对上了，但页里有 IPC 退路告警：${fellBack.join(" | ")}`);
console.log(`probe: 绿 · ${bytes.length} 个字节原样进了 ${at}，页里没有 IPC 退路告警`);
