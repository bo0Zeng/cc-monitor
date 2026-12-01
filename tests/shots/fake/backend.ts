/**
 * 页里的假适配层：站在壳的位置答产品代码发出的 Tauri 命令（`load_config` …）、帧命令（`chan_call` 里的 op）与订阅（`chan_subscribe`）。
 * `REAL_OPS` 那几条与 `SHELL_KINDS` 那几种订阅原样交给壳的真代码（`../real/pool.mjs` 起的无头壳，后面每台机器一个真后端，读 `world.disk` 那几份原始文件）；
 * 其余的还是场景合成的。
 * 答不上的一律记进 `unhandled`（工具最后列出来），并按真后端「不认」那一形拒绝 —— 不悄悄给空。
 */
import { Refuse, type World } from "./types";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { Failed } from "../../../src/frontend/ui/generated/Failed";
import { diskOf } from "./world";
import { Convo, type ConvoTail } from "./records";
import { WALL_CEILING_MS } from "../../test-support/wall-ceiling";
import { FakeRfb } from "./rfb";

const LOCAL = "<local>";

/**
 * 交给真后端答的帧命令（`real/pool.mjs` 每台机器起的那一个，读 `world.disk` 那几份原始文件）。场景不许再替它们写答（`world.ops` 里有就报）。
 * 其余的帧命令还是场景合成的；`tests/shots/fake/` 里不许写核心成品的字与判定（判据 `tests/shots/fake-no-core.vitest.ts`）。
 */
export const REAL_OPS = new Set([
  "accounts-list",
  "profiles-read",
  "profiles-resolve",
  "profiles-impact",
  "profiles-bases",
  "profiles-write",
  "quota-read",
  "rotation-view",
  // 会话的号那一份成品（一台一问、问几条回几份；状态栏按钮 · 号徽章照它画）：真后端照台架盘上的账本 · 额度账 · 账号库答。
  "session-account",
  "rotation-strategies",
  // 插件开关：各台开着哪几个（真后端照台架盘上的 features.json 起来时读的那一份答）· 写那一份。
  "features-matrix",
  "features-set",
  // 「开始用」那一份（每步的字与去处）：真后端照台架盘上的启动文件答，机器表台数随问带上。
  "first-run",
  // 状态栏那一行的预览（设置 · 机器页那一节）：真后端照台架盘上的配置答。
  "status-line-preview",
  // 「别名与配置文件」那一页的接入那一格（接没接上 · 同名冲突 · 谁生效）：真后端照台架盘上的 ~/.bashrc 与配置文件答。
  "aliases-read",
  // 停 · 更新一台之前会打断什么（「中断 · 保留」两行的字由答的那台写）：真本机后端照台架里那几台的会话流答。
  "machine-interrupts",
  // 轮换那几条写（改设置的意图 · 这台用哪份 · 会话进哪个池子 · 会话侧的临时动作）：真后端写台架盘上那几份文件，场景照它回的重画。
  "rotation-settings",
  "rotation-plan",
  "rotation-join",
  "rotation-temp",
  "history-page",
  "history-lines",
  // 按引用取回一张图（人贴的图画到那一格才问）：真后端读台架盘上那一行。
  "history-image",
  // 拉一段正文的代码高亮（建一段时问）：真后端照交上来的代码算。
  "prose-hl",
  // 一段 Markdown 交成树（思考展开 · 工具结果的 MD 模式 · 计划格正文）：真后端照交上来的原文解析。
  "md-doc",
  "history-index",
  "history-user-inputs",
  "history-turns",
  "history-facts",
  "history-branch",
  "history-run",
  "history-list",
  // 历史页那一列（几台并成一列、按窗要）：本机后端问各台的常驻要清单副本（`history-listing`）、并好再答。
  "history-browse",
  "history-search",
  "history-search-merge",
  "history-find",
  "exit-policy-read",
  "needs-answer",
  // 「需手动」的先后（`Ctrl+J` · 浮层开的那一下）：本机后端自己问各台（经台架那几台的常驻，`real/pool.mjs` 的 `reach`）、合一份。
  "sessions-needs",
  "sessions-needs-merge",
  // 几台的「待办」件数合成一份（状态栏 · 「文件与数据」角标）：本机后端自己问各台、相加。
  "chores-merge",
  // 那台的偏好（`prefs.json`：启动命令 · 子会话 / 分身会话进不进标签栏 …）：真后端读写台架盘上那一份，缺省只在后端。
  "prefs-read",
  "prefs-set",
  // 改注解（星标 · 改名 · 隐藏）：真后端写台架盘上那一份，它的观测那一侧照新注解重判隐藏、推 `changed/session_hidden`。
  "history-annotate",
  // 起新会话框那一份事实（最近的目录 · 有没有 tmux · 各家 · 分叉那一形的起点与时刻字）：真后端照台架盘上的记录与那台的 tmux 答。
  "session-open-facts",
  // 各台的 MCP 列表与小标：真后端读台架盘上的用户级配置、各号的「要登录」那一笔与活会话记录里的断开。
  "mcp-read",
  // 终端里敲 ccm 走到哪（别名页最上那一句）：那台后端现问终端的 PATH、判、出句子。
  "ccm-probe",
  // 终端那一族（名单 · 抓一屏 · 送字送键 · 实时画面订退与回执 · 一批会话各在哪个终端）：真后端问那台私有 tmux，
  // 替身窗格里印着那一屏（`disk/screen.ts`）、终端窗口是嵌套的客户端；只能快照 · 读不出那两形由边界上的 tmux 替身演（`MachineDisk.tmuxShim`）。
  "terminals-list",
  "terminal-preview",
  "terminal-input",
  "terminal-follow",
  "terminal-follow-ack",
  "terminal-unfollow",
  "sessions-where",
  // 「从 ~/.ssh/config 选」：真后端读台架盘上那一份、逐个 `ssh -G`（沙箱里没有系统那一份 ssh 配置）。
  "ssh-config-import",
  // 别名块预览（往一份空文件里装一次会写成什么）：真后端照那份启动文件的方言写。
  "aliases-block-render",
  // 计划那一族：真后端照常找 pb 插件、起它（台架装的是 pb 替身，吐工作区里那一份 dump，`disk/plan.ts`），数好排好写好；
  // 认可与退回记在那台盘上，退回经那台私有 tmux 送进接手的替身窗格。
  "plan-list",
  "plan-read",
  "plan-cell-view",
  "plan-command",
  "plan-ack",
  "plan-unack",
  "plan-return",
  "plan-files",
  "plan-pb-check",
  "plan-new",
  // 会话消息里的计划编号（认得的那几个画成链接）：真后端交 pb 替身的 `dump --refs` 认。
  "plan-refs",
  // 会话组（标签栏 · 手机按组分段）：本机后端问到各台、合一份。
  "groups-read",
  // 改名 · 解散组：本机后端自己问各台、发给有这组的那几片，回没送到的那几台与撤销那几问。
  "groups-write",
  // 离线那台的上次值（账号清单 · 「文件与数据」那一份）：本机后端记在台架盘上它自己那份 `last-seen.json`、读回时照回包类型核过、写好「采样于 …」。
  "last-seen-read",
  "last-seen-write",
  // 会话输入队此刻的名单（输入行底下那一行 · 排队名单）：真后端照台架盘上那份队答。
  "session-queue-read",
  // 命令面板打机器名（是不是恰好一台）：真后端读台架盘上的机器表与 `~/.ssh/config`。
  "machine-find",
  // 机器表（本机后端读台架盘上的 `machines.json`）与远端各台的状态成品：本机后端那几条常驻流经台架那份假 ssh 真去接各台（[`reachOf`] 的 `fake`），
  // 名字旁的词 · 问题行 · 修法 · 复制详情都是本机后端照它接到的样子算的。
  "machines-read",
  "machines-try",
  "machine-read",
  // 等起好的会话报到（起新会话那一下回包里的 `arrival` 原样交回）：真后端认报到、没见到就抓那个 tmux 会话那一屏写那一句。
  "session-arrive",
  // 命令面板里一台机器的那几条（打机器名之后）：真后端读台架盘上的机器表答。
  "machine-menu",
  // 网格总览那一份（各台的会话卡 · 后台任务）：本机后端问各台、合一份。
  "monitor-board",
  // 一批会话跨几台（批量结束 · 隐藏 · 固定）：本机那一组同进程做，别台经常驻问它自己那一组；`hopDown` 照这一条认那一跳断开。
  "sessions-batch",
]);

/**
 * 交给无头壳的订阅（壳的 `event_replay` 交格，那几台后端推）：会话流（`session-lines` 与独立窗口的 `session-lines/<sid>`：
 * 后端读盘上的原始记录 ＋ pidfile ＋ 私有 tmux 出宣告 · 行 · 红绿灯 · 容器 · 子运行 · 已结束 / 可重连，壳的会话账攒批、重放）· 那几种 `changed/<topic>`（含待答请求 `needs` · 计划 `plan`：那台后端盯着工作区，pb 写了就推）·
 * 会话外的需手动可能变了（`manual`：那台后端盯着账号库与各号的「要登录」那一笔）· 终端实时画面（`terminal-screen/<票>`：那台后端挂一个只读客户端看替身窗格、有变化推一屏）。
 * 其余几种还是这里合成：`session-live-card`（活卡帧，台架没有真流量，场景自己推）· 其余几种 `changed/<topic>`（只交 `seen`，不推）。看不见 / 被关掉的那几台（`unseenMachines` · `closedMachines`）是连接那一跳的事，照旧这里演。
 */
export const SHELL_KINDS = new Set(["session-lines", "changed/accounts", "changed/profiles", "changed/tasks", "changed/needs", "changed/session_hidden", "changed/plan", "changed/machines", "changed/machine"]);
const shellKind = (kind: string): boolean => SHELL_KINDS.has(kind) || kind.startsWith("session-lines/") || kind.startsWith("terminal-screen/");

/**
 * 真后端够不着的那一支：只有 Linux 编出来的后端，Windows 那台的 `cfg(windows)` 分支演不出来。那几问照样交真后端答，
 * 只把 Windows 才有的那一格改过来（账号清单的 `meta.unsupported`：`platform::acct_view::unsupported_said`）。
 */
const WINDOWS_FACE: Record<string, Record<string, { meta: Record<string, unknown> }>> = {
  "win-laptop": { "accounts-list": { meta: { unsupported: copyText("beAcctWire.platform.unsupported", { os: "windows" }) } } },
};

type Emit = (event: string, payload: unknown) => unknown;

const enc = new TextEncoder();
const dec = new TextDecoder();

/** 本机后端那一排附件草稿里的一张卡（台架那一份；类别 · 类别字照那台答的）。 */
interface FakeCard {
  key: string;
  name: string;
  path: string;
  bytes: number;
  phase: { kind: string; said?: string };
  done: number;
  id: string | null;
  cls: [string, string];
}

/** 本机后端那一排（会话在哪台 · 断着没有 · 那一圈在不在跑）。 */
interface FakeDraft {
  machine: string;
  sid: string;
  cards: FakeCard[];
  offline: boolean;
  running: boolean;
}

interface Sub {
  id: number;
  origin: string;
  kind: string;
}

export class FakeBackend {
  readonly unhandled: string[] = [];
  /** 开着的「流」（`chan_stream`）：编号 ⇒ 往页里送的那一口 ＋ 那一头的假 RFB 服务（屏幕那一格的画面）。 */
  private readonly streams = new Map<number, { send: (m: unknown) => void; rfb: FakeRfb }>();
  /** 每条帧命令问过几次（性能台架数取回的问数用；真后端答的那几条也算）。 */
  readonly asked: Record<string, number> = {};
  private emit: Emit = () => undefined;
  private readonly subs = new Map<number, Sub>();
  /** 交给无头壳的那几条订阅：编号 → 哪台、哪一种。 */
  private readonly shellSubs = new Map<number, Sub>();
  /** 开页之后台架还在那几台上演的事（已结束的收场 · 断了）：截图等它们都落定（[`settled`]）。 */
  private readonly pending: Promise<unknown>[] = [];
  /** 收到过清单的那几台（每台只演一次）。 */
  private readonly listedOrigins = new Set<string>();
  /** 有一台报完清单了（[`settled`] 按它醒，不按钟点问）。 */
  private onListed: () => void = () => undefined;
  /** 无头壳已经交出宣告（`added`）那一格的会话（按 sid 去重）：等 tab 等不到时的读数（`window.__shots.sessions`）。 */
  readonly liveSent = new Set<string>();

  /** 真后端那一屋子起好了（`/__ccm/world` 答了）。 */
  private readonly ready: Promise<void>;
  private readonly key = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

  /**
   * `mainWindow`：这一页是不是主窗口。主窗口等那台的会话流报完清单再演「收场」（开页时那几个还活着，看得见它们变成已结束）；
   * 别的页（独立窗口 · 设置）不订那一条，开页就让那几个收场 —— 不然它们在那几页里一直活着（已结束的画成「在跑」、规则页把它算进在用的会话）。
   */
  constructor(
    readonly world: World,
    opts: { mainWindow: boolean } = { mainWindow: true },
  ) {
    for (const op of REAL_OPS) {
      if (op in world.ops) this.miss(`场景替真后端答了 ${op}（改写 world.disk）`);
    }
    // 盘照配方由伺服造（`World.diskFrom`）⇒ 只交配方名；否则页里出盘交上去。
    const disk = world.diskFrom === undefined ? { machines: diskOf(world) } : { diskFrom: world.diskFrom };
    const reach = reachOf(world);
    this.ready = this.post("/__ccm/world", { method: "POST", body: JSON.stringify({ key: this.key, ...disk, reach, now: Date.now(), scene: new URLSearchParams(location.search).get("scene") ?? "" }) }).then(async (r) => {
      if (!r.ok) throw new Error(`真后端起不来：${await r.text()}`);
      // 伺服造的盘：每个会话接着往下写的那一截（场景开页之后再写几行时接得上盘上那一份）。
      const { tails } = (await r.json()) as { tails?: Record<string, ConvoTail> };
      for (const s of world.sessions) if (tails?.[s.sid]) s.convo = Convo.resume(tails[s.sid]);
      // 世界握上手的那一刻（性能台架拿它分「台架起世界」与「产品那一段」）。
      performance.mark("ccm-world-ready");
    });
    // 无头壳交的格（同壳交给页的 `chan-items` 事件体），原样当事件发。
    // 事件流**连上了才算起好**：别的问（帧命令 · 订阅）都排在它后面。浏览器对一个源同时只开 6 条连接，
    // 机器忙时那几问答得慢，后开的事件流排不上队 ⇒ 一格都收不到、一个 tab 都起不来（负载高时偶发的「现有 0 个 tab」就是它）。
    // 和起世界那一问同时连、不等世界起好：Chromium 在 vite 开发服务器下，起世界那一段之后新发的 GET 一律压后十几秒到两分钟才交给页
    // （伺服当场写了头、网络那一层 1 ms 就收到、页的主线程闲着；同一刻发的 POST 几毫秒就回），等世界起好再连，事件流一直没接通、tab 栏一个都没有。
    // 伺服那一侧先收下这条连接、世界起好了再往里写（`real/pool.mjs` 的 `/__ccm/items`）。
    const es = new EventSource(`/__ccm/items?key=${encodeURIComponent(this.key)}`);
    es.onmessage = (m) => {
      const d = JSON.parse(m.data as string) as { sub: number; items: { t: string; body?: string }[] };
      this.watch(d.sub, d.items);
      for (const it of d.items) {
        if (it.t !== "frame" || !it.body?.startsWith('{"added"')) continue;
        const sid = (JSON.parse(it.body) as { added?: { sid?: string } }).added?.sid;
        if (sid) this.liveSent.add(sid);
      }
      void this.emit("chan-items", d);
    };
    const open = new Promise<void>((resolve) => (es.onopen = () => resolve()));
    this.ready = Promise.all([this.ready, open]).then(() => undefined);
    if (!opts.mainWindow) {
      for (const origin of new Set(world.sessions.map((x) => x.origin))) {
        // 看不见的那几台没起后端（主窗口那一路也等不到它们的清单），收不了场。
        if (world.unseenMachines.includes(origin)) continue;
        this.listedOrigins.add(origin);
        this.pending.push(this.tell("end", { origin }));
      }
    }
  }

  /** 交给壳 `chan_call` 那一跳：成 ⇒ 原样字节；不成 ⇒ 壳交给页的那一形（`{err, body, detail}`，原样抛）。 */
  private async real(origin: string, op: string, req: Record<string, unknown>, view: unknown, leftMs?: number): Promise<ArrayBuffer> {
    await this.ready;
    return this.call(origin, op, req, view, leftMs);
  }

  /** 合成的 `ext-list` 表里有 MCP 行 ⇒ 够得着的每台那一格 `mcp` 是那台真后端答的 `mcp-read`；问不到 ⇒ 缺。 */
  private async withMcp(v: unknown): Promise<unknown> {
    const list = v as { machines: { here: boolean; key: string | null; reachable: boolean; mcp?: unknown }[]; rows: { kind: string }[] };
    if (!list.rows.some((r) => r.kind === "mcp")) return v;
    await Promise.all(
      list.machines.map(async (m) => {
        const origin = m.here ? LOCAL : m.key;
        if (!m.reachable || origin === null) return;
        try {
          m.mcp = JSON.parse(dec.decode(await this.real(origin, "mcp-read", {}, null))) as unknown;
        } catch {
          // 那台问不到 ⇒ 那一格缺（同真本机后端）
        }
      }),
    );
    return v;
  }

  /** [`real`] 那一跳本身（不等起好：起世界那一段自己也用）。 */
  private async call(origin: string, op: string, req: Record<string, unknown>, view: unknown, leftMs?: number): Promise<ArrayBuffer> {
    const r = await this.post("/__ccm/call", { method: "POST", body: JSON.stringify({ key: this.key, origin, op, args: req, view: view ?? null, leftMs }) });
    const f = (await r.json()) as { ok: boolean; body?: string; fail?: unknown };
    if (f.ok) return enc.encode(f.body ?? "null").buffer;
    throw f.fail;
  }

  /** 壳的 `diagnostics_report`：壳交的事实照场景（`load_config` · `get_log_file_info` 那两条的答）组，成品原样是本机真后端的。 */
  private async diagnostics(): Promise<unknown> {
    const cmds = this.world.commands;
    const cfg = (cmds.load_config?.({}, this.world) ?? this.world.config) as Record<string, unknown>;
    const log = cmds.get_log_file_info?.({}, this.world) as { current_file?: string | null } | undefined;
    const req = { version: "4.1.1", logFile: log?.current_file ?? undefined, configKeys: Object.keys(cfg) };
    return JSON.parse(dec.decode(await this.real(LOCAL, "diagnostics-report", req, null))) as unknown;
  }

  /** 那台真后端此刻在等人的会话（`sessions-needs`）；那台看不见 ⇒ 空。 */
  private async realNeeds(origin: string): Promise<{ sid: string; needs: { ask: unknown; manualText: unknown } }[]> {
    if (this.world.unseenMachines.includes(origin)) return [];
    try {
      const body = await this.real(origin, "sessions-needs", {}, null);
      const items = (JSON.parse(dec.decode(body)) as { items?: { kind: string; session?: unknown }[] }).items ?? [];
      return items.filter((i) => i.kind === "session").map((i) => i.session) as { sid: string; needs: { ask: unknown; manualText: unknown } }[];
    } catch {
      return [];
    }
  }

  /**
   * 场景演「那一家的答题 hook 挂上一条请求」：经真后端 `needs-ask`（与 hook 客户端 `--answer-hook` 同一条命令）挂上、不等它答完。
   * `hook` 是那一家 hook 交来的那一份（PermissionRequest 的形）。之后真后端推 `changed {needs}`，页里照常重读。
   */
  hookAsk(origin: string, hook: Record<string, unknown>): void {
    // 答完 / 撤了才回；台架只记一笔（没挂上就看得见为什么）。
    // 挂着等人答：这一跳的期限给到兜底上限（缺省 30 秒会在「无人答时自动答」到点之前把它撤掉）。
    void this.real(origin, "needs-ask", { agent: "claude", hook }, null, WALL_CEILING_MS).then(
      (b) => console.info("[shots] needs-ask 收场：", dec.decode(b)),
      (e: unknown) => console.warn("[shots] needs-ask 没成：", JSON.stringify(e)),
    );
  }

  /** 场景演「会话头菜单改了一格注解」：经真后端 `history-annotate`（同菜单交的那一条）。 */
  async annotate(origin: string, sid: string, patch: Record<string, unknown>): Promise<void> {
    await this.real(origin, "history-annotate", { sid, patch }, null);
  }

  /** 那台真后端此刻给这个会话挂着的请求 id（没有 ⇒ `null`）。 */
  async askIdOf(origin: string, sid: string): Promise<string | null> {
    const ask = (await this.realNeeds(origin)).find((r) => r.sid === sid)?.needs.ask as { id?: string } | null | undefined;
    return ask?.id ?? null;
  }

  /** 场景演「别处（终端那边）先答了」：经真后端答掉那一条。 */
  async answerElsewhere(origin: string, sid: string, choice: string): Promise<void> {
    const w = await this.realNeeds(origin);
    const ask = (w.find((r) => r.sid === sid)?.needs.ask as { id?: string } | null)?.id;
    if (!ask) throw new Error(`${sid} 没挂着请求`);
    await this.real(origin, "needs-answer", { sid, ask, choice }, null);
  }

  /** 场景演「之前退回过一次」：经真后端 `plan-return`（同退回框送出的那一条），回它的回包。 */
  async planReturn(origin: string, req: Record<string, unknown>): Promise<Record<string, unknown>> {
    return JSON.parse(dec.decode(await this.real(origin, "plan-return", req, null))) as Record<string, unknown>;
  }

  /** 场景演那一家改了自己 pidfile 里的状态（原词：busy · waiting · idle · shell）。 */
  async setStatus(origin: string, sid: string, status: string, waitingFor: string | null = null): Promise<void> {
    await this.ready;
    const r = await this.post("/__ccm/status", { method: "POST", body: JSON.stringify({ key: this.key, origin, sid, status, waitingFor }) });
    if (!r.ok) throw new Error(`改不了 ${origin} 上 ${sid} 的状态：${await r.text()}`);
  }

  /** 场景在开页之后改那台盘上的一份文件（相对家目录；例：存之前配置文件被别处改过）。 */
  async writeFile(origin: string, rel: string, text: string, append = false): Promise<void> {
    await this.ready;
    const r = await this.post("/__ccm/write", { method: "POST", body: JSON.stringify({ key: this.key, origin, rel, text, append }) });
    if (!r.ok) throw new Error(`改不了 ${origin} 上的 ${rel}：${await r.text()}`);
  }

  /** 场景在开页之后往一个会话的记录里再写几行（`from` 起的那几条；真后端的 watcher 读到、照真的那一套交格）。 */
  appendLines(origin: string, c: Convo, from: number): Promise<void> {
    return this.writeFile(origin, c.file(), c.textFrom(from), true);
  }

  /** 那个会话的替身往自己的窗格里再印一段（原样的终端输出）：真后端照常抓到、订着实时画面的照常收到新的一屏。 */
  paint(origin: string, sid: string, text: string): Promise<void> {
    return this.tell("paint", { origin, sid, text });
  }

  /** 场景演那台断了：那台后端当场杀掉（壳那一侧照真的那一套作废那台的成品、各条订阅说断了）。 */
  dropMachine(origin: string): Promise<void> {
    return this.tell("kill", { origin });
  }

  /** 订阅那几样交给无头壳。 */
  private tell(what: "sub" | "want" | "stop" | "ready" | "kill" | "end" | "watch" | "kept" | "paint", body: Record<string, unknown>): Promise<void> {
    return this.ready.then(async () => {
      const r = await this.post(`/__ccm/${what}`, { method: "POST", body: JSON.stringify({ key: this.key, ...body }) });
      if (!r.ok) throw new Error(`/__ccm/${what}：${await r.text()}`);
    });
  }

  /** 主界面发 `frontend-ready`（就绪点：壳照它重放会话流，带上次所在的 tab）。 */
  frontendReady(payload: { prioritySid?: string | null } | null): void {
    void this.tell("ready", { priority_sid: payload?.prioritySid ?? null });
  }

  /**
   * 那台的会话流报完清单了（主界面那一条）：开页之后才演的那两样这时演 —— 已结束的那几个收场（[`SessionSpec.ended`]）·
   * 断了的那几台过一会儿后端被杀（[`World.droppedMachines`]：壳那一侧照真的那一套作废那台的成品、通道说断了）。
   */
  private watch(id: number, items: { t: string; body?: string }[]): void {
    const sub = this.shellSubs.get(id);
    if (!sub || sub.kind !== "session-lines" || this.listedOrigins.has(sub.origin)) return;
    if (!items.some((it) => it.t === "frame" && it.body?.startsWith('{"listed"'))) return;
    this.listedOrigins.add(sub.origin);
    this.onListed();
    this.pending.push(this.tell("end", { origin: sub.origin }));
    if (this.world.droppedMachines?.includes(sub.origin)) this.pending.push(this.track(new Promise((r) => setTimeout(r, 1500)).then(() => this.tell("kill", { origin: sub.origin }))));
  }

  /** 开页之后台架在演的那几样都落定了（截图在这之后量、截）。 */
  async settled(): Promise<void> {
    await this.ready;
    // 主界面订了会话流的那几台都报完清单（收场 · 断了那几样是收到清单才排上的）：按「又一台报完了」醒，不按钟点问；
    // 到兜底上限还有没报完的 ⇒ 抛、说是哪几台（不到点就往下走的话，机器忙时清单晚到，截到的是收场之前那一刻）。
    // 界面订了、世界里却没起那台后端的 ⇒ 清单不会来，当场抛（不白等到上限）。
    const unlisted = (): string[] => this.unlisted();
    const t0 = Date.now();
    while (unlisted().length > 0) {
      const never = unlisted().filter((o) => !this.world.machines.includes(o));
      if (never.length > 0) throw new Error(`界面订了这几台的会话流，世界里没起那台后端（清单不会来）：${never.join("、")}`);
      const left = WALL_CEILING_MS - (Date.now() - t0);
      if (left <= 0) throw new Error(`等到上限，这几台的会话流还没报完清单：${unlisted().join("、")}`);
      await new Promise<void>((r) => {
        const t = setTimeout(r, left);
        this.onListed = () => {
          clearTimeout(t);
          r();
        };
      });
    }
    for (let n = 0; n < this.pending.length; n = this.pending.length) await Promise.all(this.pending.slice(n));
  }

  /**
   * 跨台合并那几条（[`ASKS_EACH`]）的回包里，没问到的每一台都得是场景演的那一种（看不见 · 会话流被关 · 断了 · 那一问那一跳断开）；
   * 别的没问到 ⇒ 记进问题表（台架让本机后端问不到别的台，截出来的「离线 · 未计入」就是台架的错，不是那一幕）。
   */
  private judgeAsked(op: string, body: ArrayBuffer): void {
    const inner = ASKS_EACH[op];
    if (!inner) return;
    const w = this.world;
    const meant = (o: string): boolean =>
      w.unseenMachines.includes(o) || w.closedMachines.includes(o) || (w.droppedMachines?.includes(o) ?? false) || (w.hopDown?.[o]?.includes(inner) ?? false);
    for (const [o, said] of downOf(op, JSON.parse(dec.decode(body)))) {
      if (!meant(o)) this.miss(`${op} 没问到 ${o}：${said}`);
    }
  }

  attachEmitter(emit: Emit): void {
    this.emit = emit;
  }

  private miss(what: string): void {
    if (!this.unhandled.includes(what)) this.unhandled.push(what);
    console.warn(`[shots] 假后端答不上：${what}`);
  }

  /** 页里问出去、还没答的那几条（[`busy`] 读）。 */
  private inFlight = 0;

  /** 页里的一问：答是个还没兑现的 Promise ⇒ 记在途，兑现（成败都算）才销。 */
  invoke(cmd: string, args: Record<string, unknown>): unknown {
    const r = this.answer(cmd, args);
    if (!(r instanceof Promise)) return r;
    return this.track(r);
  }

  /** 一件还没落定的事：兑现（成败都算）之前记在途（[`busy`] 读）。 */
  private track<T>(p: Promise<T>): Promise<T> {
    this.inFlight += 1;
    return p.finally(() => {
      this.inFlight -= 1;
    });
  }

  /** 台架往伺服那一侧的每一问（起世界 · 转给真后端 · 交给无头壳 · 写盘 · 改状态）都经这里，记在途。 */
  private post(url: string, init: RequestInit): Promise<Response> {
    return this.track(fetch(url, init));
  }

  /**
   * 还有没落定的事 ⇒ 说是哪样：页里的问 · 台架往伺服那一侧的问 · 排着的收场 · 附件那一圈 · 订了、还没报完清单的会话流
   * （世界里起了那台的；没起的那几台不会来，[`settled`] 当场判）；都落定了 ⇒ `null`（这之后页里不会再因为台架来的东西变样）。
   */
  busy(): string | null {
    if (this.inFlight > 0) return `${this.inFlight} 问在途`;
    const coming = this.unlisted().filter((o) => this.world.machines.includes(o));
    return coming.length > 0 ? `${coming.join("、")} 的会话流还没报完清单` : null;
  }

  /**
   * 世界里这几个会话的记录都读完了（本机后端为每个都发过「读完了」那一帧，台架抄下来的，`real/pool.mjs` 的 `/__ccm/primed`）。
   * 等的是确定会来的事（宣告之后后台预读必读完）；到兜底上限还没齐 ⇒ 抛、点名还差哪几个。性能台架动手之前等它：不等的话量到的是开机冷扫。
   */
  async primed(sids: readonly string[], ms = WALL_CEILING_MS): Promise<void> {
    await this.ready;
    const t0 = Date.now();
    for (;;) {
      const r = await this.post("/__ccm/primed", { method: "POST", body: JSON.stringify({ key: this.key }) });
      if (!r.ok) throw new Error(`/__ccm/primed：${await r.text()}`);
      const got =new Set(((await r.json()) as { sids?: string[] }).sids ?? []);
      const left = sids.filter((s) => !got.has(s));
      if (left.length === 0) return;
      if (Date.now() - t0 > ms) throw new Error(`等到上限，这几个会话的记录还没读完：${left.join("、")}`);
      await new Promise((r) => setTimeout(r, 200));
    }
  }

  /** 订了会话流、还没报完清单的那几台。 */
  private unlisted(): string[] {
    return [...this.shellSubs.values()].filter((s) => s.kind === "session-lines" && !this.listedOrigins.has(s.origin)).map((s) => s.origin);
  }

  private answer(cmd: string, args: Record<string, unknown>): unknown {
    switch (cmd) {
      case "chan_call":
        return this.chanCall(args);
      case "chan_offer":
        return { ops: Object.keys(this.world.ops), unavailable: [] };
      case "watch_sessions":
        // 主窗口报在看哪几个（整份换）：转给无头壳，它照产品那一条合每台的名单、经 `stream-watch` 报给那台后端（没在看的会话，行不上流）。
        // 交给无头壳的这几条一律等它收下了才回（同产品：Tauri 命令登记完才返回）—— 主界面 `await` 完订阅才发 `frontend-ready`，
        // 当场回的话就绪点可能抢在订阅前面到无头壳，那条订阅就永远过不了就绪点（判据 `tests/shots/fake-order.vitest.ts`）。
        return this.tell("watch", { sessions: args.sessions ?? [] }).then(() => null);
      case "kept_sessions":
        // 主窗口手上的 tab（整份换）：同上转给无头壳，它随名单报给那台后端（那台不在说的答已结束）。
        return this.tell("kept", { sessions: args.sessions ?? [] }).then(() => null);
      case "chan_subscribe":
        return this.subscribe(args);
      case "chan_want":
        if (this.shellSubs.has(Number(args.id))) return this.tell("want", { id: Number(args.id), more: Number(args.more) }).then(() => null);
        return null;
      case "chan_stop":
        if (this.shellSubs.delete(Number(args.id))) return this.tell("stop", { id: Number(args.id) }).then(() => null);
        return null;
      case "attach_stage":
        return this.attachStage(args as unknown as Uint8Array);
      case "chan_stream":
        return this.openStream(args);
      case "chan_stream_bytes": {
        const s = this.streams.get(Number(args.id));
        if (s) for (const out of s.rfb.feed(Uint8Array.from(args.body as number[]))) s.send(out.slice().buffer);
        return null;
      }
      case "chan_stream_credit":
        return null;
      case "chan_stream_shut":
        this.streams.delete(Number(args.id));
        return null;
      case "diagnostics_report":
        // 「复制诊断信息」：同壳那一条，只交壳自己的三样事实（版本号 · 日志文件 · config 顶层键），整段由本机真后端 `diagnostics-report` 出。
        return this.diagnostics();
    }
    const own = this.world.commands[cmd];
    if (own) return own(args, this.world);
    if (cmd.startsWith("plugin:")) return pluginDefault(cmd, args);
    this.miss(`命令 ${cmd}`);
    return Promise.reject(`shots: 没有这条命令 ${cmd}`);
  }

  /**
   * 开一条「流」（壳 `chan_stream`）：只认看屏那一种（`screen-view`），那一头是页里的假 RFB 服务（`rfb.ts`），不连真屏；
   * 消息照壳那一形交进那条 Channel：先给额度、再给服务先说的那一句。别的流名 ⇒ 记进没答上的、按「不认」拒。
   */
  private openStream(args: Record<string, unknown>): unknown {
    if (args.op !== "screen-view") {
      this.miss(`流 ${String(args.op)}`);
      return Promise.reject(`shots: 没有这种流 ${String(args.op)}`);
    }
    const on = args.on as { onmessage?: (m: unknown) => void } | undefined;
    const send = (m: unknown): void => on?.onmessage?.(m);
    const rfb = new FakeRfb(960, 600, "shots");
    this.streams.set(Number(args.id), { send, rfb });
    setTimeout(() => {
      send({ credit: 1 << 20 });
      send(rfb.hello().slice().buffer);
    }, 0);
    return null;
  }

  /** 壳放进本机暂存区的那几份（路径 ⇒ 字节）。 */
  private readonly staged = new Map<string, Uint8Array>();

  /** 本机后端那几排附件草稿（草稿号 ⇒ 那一排）。 */
  private readonly drafts = new Map<string, FakeDraft>();

  /** 壳的 `attach_stage`：字节放进本机暂存区、回那条路径（台架里记在内存）。 */
  attachStage(bytes: Uint8Array): string {
    const key = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
    const path = `/home/user/.cc-monitor/staging/${key}.part`;
    this.staged.set(path, bytes);
    return path;
  }

  /**
   * 本机后端的 `attach-draft-*`（产品里是 `control/sessions/record/attach_upload.rs` 照 `chunk_core::attach` 编排）：台架里照同一个次序问场景里那台的
   * `session-attachment-check` → `files-stage-chunk`（逐块）→ `session-attachment-commit`，经 [`chanCall`]（那台断开 · 说不行照场景演），
   * 每变一次推 `changed/attach`。
   */
  private attachDraft(op: string, req: Record<string, unknown>): unknown {
    const draft = String(req.draft);
    const d = this.drafts.get(draft);
    if (op === "attach-draft-put") {
      const row = d ?? { machine: String(req.machine), sid: String(req.sid), cards: [], offline: false, running: false };
      this.drafts.set(draft, row);
      for (const c of req.cards as { key: string; name: string; path: string; bytes: number }[]) {
        row.cards.push({ key: c.key, name: c.name, path: c.path, bytes: c.bytes, phase: { kind: "queued" }, done: 0, id: null, cls: ["other", ""] });
      }
      void this.track(this.pumpDraft(draft, row));
      return this.shownOf(draft, row);
    }
    if (!d) return op === "attach-draft-take" ? { ids: [] } : this.shownOf(draft, null);
    if (op === "attach-draft-drop") d.cards = d.cards.filter((c) => c.key !== String(req.key));
    if (op === "attach-draft-retry") {
      for (const c of d.cards) if (c.phase.kind === "failed" || c.phase.kind === "lost") c.phase = { kind: "queued" };
      d.offline = false;
      void this.track(this.pumpDraft(draft, d));
    }
    if (op === "attach-draft-take") {
      if (!d.cards.every((c) => c.phase.kind === "landed")) return { ids: null };
      const ids = d.cards.map((c) => c.id ?? "");
      d.cards = [];
      return { ids };
    }
    return this.shownOf(draft, d);
  }

  private shownOf(draft: string, d: FakeDraft | null): unknown {
    const cards = d?.cards ?? [];
    return {
      draft,
      cards: cards.map((c) => ({ key: c.key, name: c.name, phase: c.phase, done: c.done, bytes: c.bytes, id: c.id, line: null, remove: copyText("attach.chip.remove"), class: c.cls[0], class_text: c.cls[1] })),
      note: null,
      offline: d?.offline === true && cards.some((c) => c.phase.kind === "queued"),
      ready: cards.every((c) => c.phase.kind === "landed"),
    };
  }

  private pushDraft(draft: string, d: FakeDraft): void {
    const body = JSON.stringify({ key: draft, body: this.shownOf(draft, d) });
    for (const sub of this.subs.values()) if (sub.origin === LOCAL && sub.kind === "changed/attach") this.send(sub, [{ t: "frame", seq: 0, body }]);
  }

  /** 那一圈：整排问一次收不收 → 排在最前的那一份逐块送 → 提交；断了停下（那一排标断着）。 */
  private async pumpDraft(draft: string, d: FakeDraft): Promise<void> {
    if (d.running) return;
    d.running = true;
    const ask = (op: string, body: unknown): Promise<unknown> =>
      Promise.resolve(this.chanCall({ origin: d.machine, op, payload: Array.from(enc.encode(JSON.stringify(body))), view: null })).then((b) => JSON.parse(dec.decode(b as ArrayBuffer)) as unknown);
    const cut = (e: unknown): boolean => typeof e === "object" && e !== null && typeof (e as { err?: unknown }).err === "object";
    const said = (e: unknown): string => {
      const body = (e as { body?: number[] }).body;
      try {
        return String((JSON.parse(dec.decode(Uint8Array.from(body ?? []))) as { said?: string }).said ?? "");
      } catch {
        return "";
      }
    };
    try {
      for (;;) {
        const c = d.cards.find((x) => x.phase.kind === "queued");
        if (!c || d.offline) return;
        try {
          const v = (await ask("session-attachment-check", { sid: d.sid, items: [{ name: c.name, bytes: c.bytes }] })) as { items: { ok: boolean; class: string; class_text: string; said?: string }[] };
          const it = v.items[0];
          c.cls = [it.class, it.class_text];
          if (!it.ok) {
            c.phase = { kind: "refused", said: it.said ?? "" };
            this.pushDraft(draft, d);
            continue;
          }
          c.phase = { kind: "moving" };
          this.pushDraft(draft, d);
          const bytes = this.staged.get(c.path) ?? new Uint8Array(c.bytes);
          const key = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
          /** 一块多少字节（台架里的替身，同产品 `chunk_core::CHUNK`）。 */
          const chunk = 256 * 1024;
          let seq = 0;
          for (let at = 0; at < Math.max(bytes.length, 1); at += chunk) {
            const part = bytes.subarray(at, Math.min(bytes.length, at + chunk));
            // 那一块在产品里是命令那一行后面跟着的原样体（不进 JSON）；台架只演进度，不搬字节。
            await ask("files-stage-chunk", { key, seq: seq++ });
            c.done = at + part.length;
            this.pushDraft(draft, d);
          }
          const got = (await ask("session-attachment-commit", { sid: d.sid, key, name: c.name, bytes: bytes.length, chunks: seq, expect: { sha256: "0".repeat(64) } })) as { id: string };
          c.phase = { kind: "landed" };
          c.id = got.id;
          c.done = 0;
        } catch (e) {
          if (cut(e)) {
            c.phase = { kind: "queued" };
            d.offline = true;
          } else c.phase = { kind: "failed", said: said(e) };
          c.done = 0;
        }
        this.pushDraft(draft, d);
      }
    } finally {
      d.running = false;
    }
  }

  private chanCall(args: Record<string, unknown>): unknown {
    const origin = String(args.origin);
    const op = String(args.op);
    this.asked[op] = (this.asked[op] ?? 0) + 1;
    const raw = args.payload as number[];
    const req = raw.length > 0 ? (JSON.parse(dec.decode(Uint8Array.from(raw))) as Record<string, unknown>) : {};
    // 不带声明的那一问（展开那一下按记录 id 取回全文）另有一档延时，让「读取中」那一形截得到。声明本身原样交给真后端，这里不读它。
    const delay = (args.view == null ? this.world.fullFetchDelayMs?.[op] : undefined) ?? this.world.opDelayMs?.[op] ?? 0;
    // 那台后端比界面老、不认这一条（照真壳交的「不认」那一形）· 到那台那一跳断开（照壳的跳失败那一形）。
    if (this.world.older?.[origin]?.includes(op)) return Promise.reject({ err: "Unsupported", body: [] });
    if (this.world.hopDown?.[origin]?.includes(op)) return Promise.reject({ err: { Hop: { idx: 0, tag: "open", reach: "NotSent", why: "Unreachable" } }, body: [] });
    if (REAL_OPS.has(op)) {
      const face = WINDOWS_FACE[origin]?.[op];
      return new Promise((r) => setTimeout(r, delay))
        // 这一跳的期限照页里给的交（同壳 `chan_call`）：等报到那一问按它等、到了答「没见到」。
        .then(() => this.real(origin, op, req, args.view, typeof args.leftMs === "number" ? args.leftMs : undefined))
        .then((b) => {
          this.judgeAsked(op, b);
          return b;
        })
        .then((b) => {
          if (!face) return b;
          const v = JSON.parse(dec.decode(b)) as { meta?: object };
          return enc.encode(JSON.stringify({ ...v, meta: { ...v.meta, ...face.meta } })).buffer;
        });
    }
    if (origin === LOCAL && op.startsWith("attach-draft-")) {
      try {
        return Promise.resolve(enc.encode(JSON.stringify(this.attachDraft(op, req))).buffer);
      } catch (e) {
        return Promise.reject(refusal(e, op));
      }
    }
    const handler = this.world.ops[op];
    if (!handler) {
      if (!this.world.quiet?.includes(op)) this.miss(`帧命令 ${op}`);
      return Promise.reject({ err: "Unsupported", body: [] });
    }
    try {
      // `ext-list` 那张表是场景合成的；各台那一格 `mcp` 照真本机后端的做法填（问那台真后端的 `mcp-read`，`ext_list_face::with_mcp`）。
      const v = op === "ext-list" ? this.withMcp(handler(origin, req, this.world)) : handler(origin, req, this.world);
      const later = delay > 0 ? new Promise((r) => setTimeout(() => r(v), delay)) : Promise.resolve(v);
      return later.then(
        // 照真壳交原始字节（`tauri::ipc::Response` ⇒ 页里拿到 ArrayBuffer），不交数字数组：
        // 长会话整份读那一问有几 MB，数字数组那一形光假后端自己造就占掉页里几百 ms（性能台架量的是产品）
        (value) => enc.encode(JSON.stringify(value)).buffer,
        (e: unknown) => Promise.reject(refusal(e, op)),
      );
    } catch (e) {
      return Promise.reject(refusal(e, op));
    }
  }

  private subscribe(args: Record<string, unknown>): Promise<null> | null {
    const sub: Sub = { id: Number(args.id), origin: String(args.origin), kind: String(args.kind) };
    if (shellKind(sub.kind) && !this.world.unseenMachines.includes(sub.origin) && !this.world.closedMachines.includes(sub.origin)) {
      this.shellSubs.set(sub.id, sub);
      // 叫醒 `settled` 那一圈：新订的这一台若世界里没起，它当场判「不会来」。
      this.onListed();
      return this.tell("sub", { id: sub.id, origin: sub.origin, kind: sub.kind, want: Number(args.want ?? 0) }).then(() => null);
    }
    this.subs.set(sub.id, sub);
    // 订阅登记好之后才交格（与真句柄一样：返回之后格才可能到）。
    setTimeout(() => this.deliver(sub), 0);
    return null;
  }

  private deliver(sub: Sub): void {
    if (this.world.unseenMachines.includes(sub.origin)) {
      this.send(sub, [{ t: "unseen", idx: 1, tag: "open", why: "Unreachable" }]);
      return;
    }
    if (this.world.closedMachines.includes(sub.origin) && sub.kind.startsWith("session-lines")) {
      this.send(sub, [{ t: "closed_by_peer", body: JSON.stringify({ code: "busy", said: "这台机器上的会话太多，先关掉几个再连", detail: "" } satisfies Failed) }]);
      return;
    }
    if (sub.kind === "session-live-card" || sub.kind.startsWith("changed/")) {
      this.send(sub, [{ t: "seen", from: null }]);
    } else {
      this.miss(`订阅 ${sub.kind}`);
    }
  }

  private send(sub: Sub, items: unknown[]): void {
    void this.emit("chan-items", { sub: sub.id, items });
  }

  pushLiveCard(origin: string, payloads: unknown[]): void {
    for (const sub of this.subs.values()) {
      if (sub.origin === origin && sub.kind === "session-live-card") {
        this.send(
          sub,
          payloads.map((p, seq) => ({ t: "frame", seq, body: JSON.stringify(p) })),
        );
      }
    }
  }
}

/** 本机后端自己扇出问各台的那几条 ⇒ 它问每台的那一条（`hopDown` 照这一条认那一跳断开：`real/pool.mjs` 的转发照它拒）。 */
export const ASKS_EACH: Record<string, string> = {
  "sessions-needs-merge": "sessions-needs",
  "history-search-merge": "history-search",
  "chores-merge": "data-report",
  "history-browse": "history-listing",
};

/** 那一份回包里没问到的那几台：`[台名, 那一句]`。 */
export function downOf(
  op: string,
  v: { down?: { origin: string; said: string }[]; machines?: { origin?: string; said?: string; read?: { is: string; why?: string } }[]; head?: { info?: { machines?: { origin?: string; read?: { is: string; why?: string } }[] } } | null },
): [string, string][] {
  if (op === "chores-merge") return (v.machines ?? []).flatMap((m) => (m.said === undefined ? [] : [[m.origin ?? LOCAL, m.said] as [string, string]]));
  // 历史页那一列（头变了才带）：读不到（`failed`）· 照上次的副本（`stale`）的那几台。
  if (op === "history-browse") return (v.head?.info?.machines ?? []).flatMap((m) => (m.read?.is === "failed" || m.read?.is === "stale" ? [[m.origin ?? LOCAL, m.read.why ?? m.read.is] as [string, string]] : []));
  return (v.down ?? []).map((d) => [d.origin, d.said]);
}

/**
 * 本机后端问得到的那几台（交 `real/pool.mjs` 的 `reach`：那几台各起一个常驻、登记进本机后端的可达表）：看不见的 · 会话流被关掉的不登记
 * （壳只在远端流握手那一刻登记，这两种握不上手）；`hopDown` 里那几条 ⇒ 那一台转发时照「那一跳断开」拒；`hopSlow` 里那几条 ⇒ 晚几秒才转。
 * 本机后端那条常驻流接那几台时，场景要的那一样由假 ssh 在那一跳上真长成那样（`fake`，`real/pool.mjs::forwarderSh`）：
 * 旧了 ⇒ `older` · 正在连 ⇒ `hang` · 正在装 ⇒ `install`。
 * 指纹变了的那几台（`hostKeyChanged`）照样问得到，但本机后端见钥匙对不上就拒、握不上手 ⇒ `handshake: false`（造世界不等它）。
 */
export function reachOf(w: World): Record<string, { refuse: string[]; slow?: string[]; fake?: "older" | "hang" | "install"; handshake?: false }> {
  const fake = (m: string) =>
    w.installingMachines?.includes(m) ? "install" : w.connectingMachines?.includes(m) ? "hang" : w.staleMachines.includes(m) ? "older" : undefined;
  return Object.fromEntries(
    w.machines
      .filter((m) => m !== LOCAL && !w.unseenMachines.includes(m) && !w.closedMachines.includes(m))
      .map((m) => {
        const f = fake(m);
        return [m, { refuse: w.hopDown?.[m] ?? [], ...(w.hopSlow?.[m] ? { slow: w.hopSlow[m] } : {}), ...(f ? { fake: f } : {}), ...(w.hostKeyChanged?.includes(m) ? { handshake: false as const } : {}) }];
      }),
  );
}

/** 替身那一份复制详情（那台后端写、monitor 转交的那几行）：钟停在夹具那一刻，机器与版本是合成的。 */
function detailOf(op: string, e: Refuse): string {
  const l = (k: Parameters<typeof copyText>[0]): string => copyText(k);
  return [
    `${l("detail.label.at")}：2026-10-08 14:35:50 +08:00`,
    `${l("detail.label.machine")}：Linux x86_64 · ${copyText("detail.value.backend", { build: "p9k-shots" })}`,
    `${l("detail.label.command")}：${op}`,
    `${l("detail.label.code")}：${e.code}`,
    ...(e.raw !== undefined ? [`${l("detail.label.raw")}：${e.raw}`] : []),
  ].join("\n");
}

/**
 * 对端拒了 ⇒ 照真壳交给页里的那一形：`{err: "Refused", body, said, detail}` —— 体是线上类型 `Failed`（`{code, said, detail, data?}`），
 * 外层的 `said` · `detail` 是 monitor 写好交回的那一句与复制详情（`chan/said.rs::refused` 原样取体里的 `said`）。
 */
function refusal(e: unknown, op = ""): { err: unknown; body: number[]; said?: string; detail?: string } {
  // 场景要演通道那一跳的失败（够不着 · 期限到）：直接抛线上形状 `{err, body}`，原样交回。
  if (e !== null && typeof e === "object" && "err" in e && "body" in e) return e as { err: unknown; body: number[] };
  const failed: Failed = e instanceof Refuse ? { code: e.code, said: e.said, detail: detailOf(op, e), ...(e.data === undefined ? {} : { data: e.data }) } : { code: "shots", said: String(e), detail: "" };
  return { err: "Refused", body: Array.from(enc.encode(JSON.stringify(failed))), said: failed.said, detail: failed.detail };
}

/** 窗口 / 路径 / 对话框这几个插件：截图里不真开窗、不真选文件，给一个不出错的答。 */
function pluginDefault(cmd: string, args: Record<string, unknown>): unknown {
  if (cmd === "plugin:path|resolve_directory") return "/home/user";
  if (cmd === "plugin:path|join") return (args.paths as string[]).join("/");
  if (cmd === "plugin:window|scale_factor") return 1;
  if (cmd === "plugin:window|inner_size" || cmd === "plugin:window|outer_size") {
    return { width: window.innerWidth, height: window.innerHeight };
  }
  if (cmd.startsWith("plugin:window|is_")) return false;
  if (cmd === "plugin:dialog|open" || cmd === "plugin:dialog|save") return null;
  return null;
}
