/**
 * 轮换第五版：会话面板（平时 · 点一行看这个号 · 临时条目 · 先不用一个号 · 停发 · 策略出错 · 策略改过了 · 不轮换 · 拖一行改本会话先后 · 按着「先不用」那一勾 · 按着策略下拉时面板重画 · 按着底栏［管理账号…］时面板重画）·
 * 设置 → 机器 → 轮换（号牌 · 点号牌出的编辑小窗）。
 *
 * 账号库 · 额度账 · 轮换账本（第三版）· 策略文件落成本机家目录里的原始文件，`rotation-strategies` · `rotation-view` 全由真后端答
 * （真跑那份策略、真推演）。策略是照编辑器那一份建的（随后端带的 `editor.rhai`，换上合成的号列表与设置）。
 * 号名 work · team · lab · personal · api 与会话都是合成的；时刻按此刻的钟现算。
 */
import type { Scene } from "./index";
import { putAccounts, putOldScript, putQuota, putRotation, putStrategy, type QuotaSpec, type RotationSessionSpec } from "../disk";
import type { World } from "../fake/types";
import { defaultWorld, LOCAL, sidOf } from "../fake/world";
import { emit } from "@tauri-apps/api/event";
import { byText, click, mainReady, openTab, sleep, until, waitFor } from "./helpers";
import { appStore } from "../../../src/frontend/ui/app-store";
import { refreshQuota, refreshSessions } from "../../../src/frontend/ui/features/accounts/acct-center";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { deferTally } from "../../../src/frontend/ui/kit/morph";
import EDITOR from "../../../src/shared/accounts/rotation/editor.rhai?raw";

const M = 60;
const now = (): number => Math.floor(Date.now() / 1000);
const NAME = "高并发";
/** 自己一份那几幕用的另一份：lab 强制切入，其余照号牌。 */
const SOLO = "只用 lab";
const SOLO_SETTINGS = { accounts: [{ id: "lab", in: "force" }, { id: "work" }, { id: "team" }], smart: false };

/** 照编辑器那一份建的策略：头换成这份设置（时区 UTC）。 */
function edited(settings: unknown): string {
  return EDITOR.replace('"format": 5,', '"format": 5,\n  "tz": "UTC",').replace('"settings": { "accounts": [], "smart": true }', `"settings": ${JSON.stringify(settings)}`);
}

/** 高并发：lab 强制切入；team 20:00–23:00 不用；api 延迟切入 ＋ 强制切出（其余合计 400%）。 */
const SETTINGS = {
  accounts: [
    { id: "work" },
    { id: "team", caps: { "5h": [{ from: 0, to: 1200, v: 90 }, { from: 1200, to: 1380, v: 0 }, { from: 1380, to: 1440, v: 90 }] } },
    { id: "lab", in: "force" },
    { id: "personal" },
    { id: "api", in: "delay", wait: 0, out: "force", outTotal: 400 },
  ],
  smart: true,
};

/** 一个号在额度账上那一条。`5h` / `7d` ＝ 用了几成 ＋ 几分钟后重置；不给 ⇒ 那一窗没开。 */
function ledger(account: string, w5?: [number, number], w7?: [number, number], refused = false): QuotaSpec {
  const t = now();
  const win = (name: string, x?: [number, number]) => (x ? [{ name, used: x[0] / 100, resetsAt: t + x[1] * M }] : []);
  return {
    account,
    seenAt: t - 60,
    status: refused ? "rejected" : "allowed",
    refused,
    ...(w5 ? { limiting: "five_hour" } : w7 ? { limiting: "seven_day" } : {}),
    ...(refused && w5 ? { resetsAt: t + w5[1] * M } : {}),
    windows: [...win("five_hour", w5), ...win("seven_day", w7)],
  };
}

/** 平时：work 5h 94%（97 分后重置）· team 58% · lab 35% · personal 没开窗 · api 按量。 */
const normal = (): QuotaSpec[] => [ledger("work", [94, 97], [40, 3 * 1440]), ledger("team", [58, 127], [30, 4 * 1440]), ledger("lab", [35, 197], [20, 3 * 1440]), ledger("personal", undefined, [20, 2 * 1440])];

interface RotWorld {
  quota: QuotaSpec[];
  /** 按 tab 序号（0 起）。 */
  sessions: Record<number, Omit<RotationSessionSpec, "since"> & { since?: number }>;
  strategies: Record<string, string>;
  forNew: string;
  /** `strategies/v3/` 里没加载的旧格式（文件名 ⇒ 原文）。 */
  old?: Record<string, string>;
}

function rotWorld(build: (rw: RotWorld) => void = () => {}): () => World {
  return () => {
    const w = defaultWorld();
    const t = now();
    const rw: RotWorld = {
      quota: normal(),
      sessions: { 0: { start: "work", current: "team", strategy: NAME, log: [{ at: t - 83 * M, from: "work", to: "team", cause: { k: "order" }, why: "号牌顺序" }] } },
      strategies: { [NAME]: edited(SETTINGS) },
      forNew: NAME,
    };
    build(rw);
    const d = w.disk[LOCAL];
    putAccounts(d, [...["work", "team", "lab", "personal"].map((name, i) => ({ name, kind: "sub" as const, isDefault: i === 0 })), { name: "api", kind: "api" as const }]);
    putQuota(d, rw.quota);
    const sessions: Record<string, RotationSessionSpec> = {};
    for (const [k, s] of Object.entries(rw.sessions)) {
      const sid = w.sessions[Number(k)]?.sid ?? sidOf(Number(k) + 1);
      sessions[sid] = { ...s, since: s.since ?? t - 83 * M };
    }
    putRotation(d, { forNew: rw.forNew, sessions, strategies: rw.strategies });
    for (const [id, src] of Object.entries(rw.strategies)) putStrategy(d, id, src);
    for (const [f, src] of Object.entries(rw.old ?? {})) putOldScript(d, f, src);
    return w;
  };
}

function panelScene(id: string, title: string, desc: string, act: Scene["act"], world: () => World = rotWorld(), size: [number, number] = [1280, 1000]): Scene {
  return { id, page: "index", dir: "轮换", title, desc, width: size[0], height: size[1], world, act };
}

const PANEL = 'aside[role="dialog"]';

async function openPanel(): Promise<void> {
  await mainReady(7);
  await openTab(0);
  await sleep(600);
  await click(".status-account");
  await waitFor(`${PANEL} [data-rot-seat], ${PANEL} [data-rot-hint]`, 10_000).catch(() => null);
  // 顺序折在「更多」里：要看顺序的那几幕先点开（展开与否只归界面）。
  document.querySelector<HTMLElement>(`${PANEL} [data-rot-more] [data-fold-head][aria-expanded="false"]`)?.click();
  await sleep(900);
}

const SECTION = "[data-rot-section]";

/** 点一下（指针按下 ＋ 松开，没拖开）：会话顺序的一行 ⇒ 小窗；设置页的号牌 ⇒ 展开。 */
async function tap(sel: string, then: string): Promise<void> {
  const c = await waitFor(sel);
  c.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
  document.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, button: 0 }));
  await waitFor(then);
  await sleep(400);
}

/** 会话顺序此刻的先后。 */
const order = (): string[] => [...document.querySelectorAll<HTMLElement>(`${PANEL} [data-rot-row]`)].map((e) => e.dataset.account ?? "");

/** 设置窗跳到本机「轮换」栏。 */
async function openSettingsRot(): Promise<void> {
  await waitFor(".settings-nav");
  await sleep(1500);
  await emit("settings-target", JSON.stringify({ machine: "<local>", tab: "rot" }));
  await waitFor(`${SECTION} button[data-account]`, 10_000).catch(() => null);
  await byText(`${SECTION} span`, /设置 ·/).catch(() => null);
  await sleep(1200);
}

let dragFrom: string[] = [];

/**
 * 按着时推一次：面板订着额度账与这个会话那一格（`acct-panel.ts`）：各问一次，等额度账换过值、这个会话那一格换过值（面板照 store
 * 那一格重画、自己不再读；按着的那一块由 kit 等松手再换），才松开。松开之前记下 kit 推后过没有
 * （`deferTally`）：推送真让面板重画、又真被推后了，[`landedAfterPush`] 才往下判。
 */
async function pushWhileHeld(): Promise<void> {
  const sid = sidOf(1);
  const was = appStore.sessionRotation.get().get(sid);
  let quota = 0;
  const d0 = deferTally.deferred;
  const off = appStore.quota.subscribe(() => quota++);
  try {
    await refreshQuota(LOCAL);
    refreshSessions(LOCAL, [sid]);
    await until(() => (quota > 0 && appStore.sessionRotation.get().get(sid) !== was ? true : null));
    pushed = { deferred: deferTally.deferred > d0, caughtFrom: deferTally.caughtUp };
  } finally {
    off();
  }
}

/** 按着时那一次推送：kit 推后过没有 · 那时补画过几次（松手后要比它多）。 */
let pushed: { deferred: boolean; caughtFrom: number } | null = null;

/**
 * 按着时推过一次的那几幕松开之后：推送真被推后过（按着期间没换上）、松手后推后的那一份真补画了，再等 `ok`。
 * 推送根本没让面板重画 · 当场就换了 · 松手后没补上 ⇒ 各回一句（进问题表）。
 */
async function landedAfterPush(ok: () => boolean, why: string | (() => string)): Promise<string | null> {
  const p = pushed;
  pushed = null;
  if (!p) return "按着时那一次推送没跑完";
  if (!p.deferred) return "按着时来的推送没被推后：面板没因它重画，或当场就把按着的那一块换掉了";
  const caught = await landed(() => deferTally.caughtUp > p.caughtFrom, "松开之后，按着时推后的那一份没补画上去");
  return caught ?? landed(ok, why);
}

/** 设置窗那一条（`open_settings_window`）到了几次（`acct-foot-press` 判松开算不算点）。 */
let settingsOpened = 0;

/** 真鼠标那一下之后的判：等到 `ok`（等法同 `helpers.ts::until`）⇒ `null`；等不到 ⇒ 那一句（进问题表）。 */
async function landed(ok: () => boolean, why: string | (() => string)): Promise<string | null> {
  try {
    await until(() => (ok() ? true : null));
    return null;
  } catch {
    return typeof why === "string" ? why : why();
  }
}


/** 出错那份策略的代码：头之后第 7 行起，第 12 行除以 0。 */
const NIGHT_BROKEN = `fn decide(ctx) {
  let night = ctx.clock >= 22 * 60 || ctx.clock < 7 * 60;
  let order = if night { ["lab", "team"] } else { ["team", "lab"] };
  let spare = ctx.accounts.len();
  let share = 100;
  let x = share / (spare - spare);
  #{ order: order }
}
`;
export const ROTATION_SCENES: Scene[] = [
  panelScene("rot-panel", "面板 · 平时", "高并发（照编辑器建的那一份）：「轮换」开着 · 在哪个号 · 理由那一句（后端照文案表写好）；「更多」点开是顺序（第一格在用的 team 加高绿边；每行把手 · 序号 · 号名＋记号 · 两条量 · 右格后端写的此刻怎样 · 行尾的勾；此刻用不了 · 先不用各成一组），没有模拟", openPanel),
  panelScene("rot-open", "面板 · 点一行看这个号", "点顺序里 lab 那一行：小窗贴着那一行，只看 —— 此刻怎样 · 用量与重置 · 它在这份策略里的规则 · 立即用 lab · 编辑策略", async () => {
    await openPanel();
    await tap(`${PANEL} [data-rot-row][data-account="lab"]`, "[data-rot-pop]");
  }),
  panelScene(
    "rot-seat",
    "面板 · 同池几条",
    "这台两条会话都在池子里：「轮换」开着 · 在哪个号 · 理由那一句 · 「同池」一行写另一条的标题（点了跳那条会话）与它分到的号牌；顺序折在「号的先后」里、默认折着",
    async () => {
      await mainReady(7);
      await openTab(0);
      await sleep(600);
      await click(".status-account");
      await waitFor(`${PANEL} [data-rot-mates]`, 10_000).catch(() => null);
      await sleep(900);
    },
    rotWorld((rw) => {
      rw.sessions[1] = { start: "work", current: "work", strategy: NAME };
    }),
  ),
  panelScene(
    "rot-off",
    "面板 · 本会话先不用一个号",
    "personal 那一行的勾去掉：落进「先不用」那一组、没有把手，右格写「先不用」；策略不变",
    openPanel,
    rotWorld((rw) => {
      rw.sessions[0] = { ...rw.sessions[0], off: ["personal"] };
    }),
  ),
  {
    id: "rot-edit",
    page: "settings",
    dir: "轮换",
    title: "设置 · 点一个号：在这里改",
    desc: "设置页点号牌 team：编辑小窗贴着号牌出来 —— 用量上限一段一行（20:00–23:00 · 0%）、上面那条只画；7 天［同 5 小时 · 另设］；切入 · 切出；底行「改的是策略「高并发」· 改了就存成新版」·［移出这份策略］",
    width: 1280,
    height: 1000,
    world: rotWorld(),
    act: async () => {
      await openSettingsRot();
      await tap(`${SECTION} button[data-account="team"]`, `${SECTION} [data-rot-editor]`);
    },
  },
  panelScene(
    "rot-temp",
    "面板 · 手动排过",
    "会话拖过「接下来 lab → personal」：顺序照拖出来的排，标题右边「手动排过 ·［照策略排］」",
    openPanel,
    rotWorld((rw) => {
      rw.sessions[0] = { ...rw.sessions[0], temp: ["team", "lab", "personal"] };
    }),
  ),
  panelScene(
    "rot-hold",
    "面板 · 一个号都用不了 · 已停发",
    "四个订阅号都被拒、按量的 api 本会话先不用：顶上琥珀一条照后端那一句（几点谁恢复 · 还有多久），「轮换」开关旁写「停到几点」；在用的 team 照旧排第一，另三个订阅号落进「此刻用不了」那一组、右格写各自几点恢复，api 在「先不用」那一组",
    openPanel,
    rotWorld((rw) => {
      rw.quota = [ledger("work", [100, 97], [60, 3 * 1440], true), ledger("team", [100, 127], [40, 4 * 1440], true), ledger("lab", [100, 47], [30, 3 * 1440], true), ledger("personal", [100, 200], [100, 2 * 1440], true)];
      rw.sessions[0] = { ...rw.sessions[0], off: ["api"] };
    }),
  ),
  panelScene(
    "rot-error",
    "面板 · 策略出错",
    "夜里省着用（第 12 行除数为 0）：红条照后端那一句（第几行 · 哪一种错 · 改按默认优先级，Rhai 原话进［复制详情］），这一判照号牌先后",
    openPanel,
    rotWorld((rw) => {
      rw.strategies["夜里省着用"] = `// 夜里只用 lab 和 team（示意：decide 里有一处写错了）\n\n/*--- rotation\n{ "format": 5, "tz": "UTC", "settings": { "accounts": [{ "id": "team" }, { "id": "lab" }] }, "form": [] }\n---*/\n\n${NIGHT_BROKEN}`;
      rw.sessions[0] = { start: "work", current: "team", strategy: "夜里省着用" };
    }),
  ),
  {
    ...panelScene(
      "rot-hints",
      "面板 · 提示带按钮",
      "策略出错（第 12 行，除数为 0；原话进［复制详情］）⇒［看代码］（照「在文件窗口打开」那一路开那份文件）· 时区不明 ⇒［设时区］（悬停写设成哪一个）· 旧格式没加载 ⇒［看是哪几份］，点开列出 strategies/v3/ 里的文件名",
      async () => {
        await openPanel();
        const which = await byText(`${PANEL} button`, /看是哪几份/);
        which.click();
        await sleep(600);
      },
      rotWorld((rw) => {
        rw.strategies["夜里省着用"] = `// 夜里只用 lab 和 team（示意：decide 里有一处写错了，头里也没写时区）\n\n/*--- rotation\n{ "format": 5, "settings": { "accounts": [{ "id": "team" }, { "id": "lab" }] }, "form": [] }\n---*/\n\n${NIGHT_BROKEN}`;
        rw.sessions[0] = { start: "work", current: "team", strategy: "夜里省着用" };
        rw.old = { "旧的按顺序.rhai": "fn score(ctx) { 0 }\n", "旧的夜里.rhai": "fn score(ctx) { 1 }\n" };
      }),
    ),
  },
  panelScene(
    "rot-newer",
    "面板 · 策略改过了",
    "设置页里改过这份策略（存成新版）、这台还在用载入的那一版：蓝条「策略「高并发」改过了 · 本机还在用旧版」［载入新版］（交 rotation-plan 同一份）",
    openPanel,
    rotWorld((rw) => {
      rw.sessions[0] = {
        ...rw.sessions[0],
        stale: {
          rev: "h:000000000000",
          settings: { ...SETTINGS, accounts: SETTINGS.accounts.map((a) => (a.id === "api" ? { ...a, wait: 30 } : a)) },
        },
      };
    }),
  ),
  panelScene(
    "rot-none",
    "面板 · 不轮换",
    "会话不在池子里：「轮换」那一格写「不轮换」，右边「只用」work；「更多」里号照后端排、不可拖，号牌 · 设置 · 模拟都不出",
    openPanel,
    rotWorld((rw) => {
      rw.sessions[0] = { start: "work", current: "work" };
    }),
  ),
  panelScene(
    "rot-own",
    "面板 · 自己一份",
    "这条会话选了自己一份（「只用 lab」那份的副本，单人池，不占本机池的号份额）：「轮换」那一格写「自己一份 · 只用 lab」，右边分到 lab、理由一句；同池那一行不出（另一条在本机池）",
    openPanel,
    rotWorld((rw) => {
      rw.strategies[SOLO] = edited(SOLO_SETTINGS);
      rw.sessions[0] = { start: "work", current: "work", strategy: SOLO };
      rw.sessions[1] = { start: "work", current: "work", strategy: NAME };
    }),
  ),
  panelScene(
    "rot-join-open",
    "面板 · 点开「轮换」那一格",
    "下拉三选一：不轮换 · 本机池（写着本机用哪份）· 「自己一份」组名底下目录里每一份；当前那一项打勾",
    async () => {
      await openPanel();
      await click(`${PANEL} [data-rot-seat] [data-rot-join]`);
      await waitFor('body > [role="menu"]');
      await sleep(400);
    },
    rotWorld((rw) => {
      rw.strategies[SOLO] = edited(SOLO_SETTINGS);
    }),
  ),
  {
    ...panelScene("rot-drag", "面板 · 拖一行改本会话先后", "真鼠标拖顺序第 3 行松在第 2 行上：跟手 · 别的行让位，松手交一次 move，回包之后顺序照后端排", async () => {
      await openPanel();
      dragFrom = order();
    }),
    mouse: () => {
      const want = [...dragFrom];
      const [moved] = want.splice(2, 1);
      want.splice(1, 0, moved);
      return {
        from: document.querySelector<HTMLElement>(`${PANEL} [data-rot-row][data-account="${dragFrom[2]}"]`)!,
        to: document.querySelector<HTMLElement>(`${PANEL} [data-rot-row][data-account="${dragFrom[1]}"]`)!,
        check: () => landed(() => order().join() === want.join(), () => `顺序没排成 ${want.join(" · ")}：此刻 ${order().join(" · ")}`),
      };
    },
  },
  {
    ...panelScene(
      "rot-tick-press",
      "面板 · 按着「先不用」那一勾时面板重画",
      "真鼠标在 personal 那一行的勾上按下；按着时额度账与这个会话的号各推来一次、面板重画；松开这一下照样算点：personal 落进「先不用」那一组、勾去掉",
      openPanel,
    ),
    mouse: () => ({
      from: document.querySelector<HTMLElement>(`${PANEL} [data-rot-row][data-account="personal"] input[type=checkbox]`)!,
      held: () => pushWhileHeld(),
      check: () =>
        landedAfterPush(() => {
          const row = document.querySelector<HTMLElement>(`${PANEL} [data-rot-row][data-account="personal"]`);
          return row?.dataset.group === "off" && row.querySelector<HTMLInputElement>("input[type=checkbox]")?.checked !== true;
        }, "松开之后 personal 没落进「先不用」那一组：按着时面板一重画，这一下就不算点了"),
    }),
  },
  {
    ...panelScene(
      "rot-join-press",
      "面板 · 按着「轮换」那一格时面板重画",
      "真鼠标在「轮换」那一格上按下；按着时额度账与这个会话的号各推来一次、面板重画；松开这一下照样算点：下拉开着",
      openPanel,
    ),
    mouse: () => ({
      from: document.querySelector<HTMLElement>(`${PANEL} [data-rot-seat] [data-rot-join]`)!,
      held: () => pushWhileHeld(),
      check: () =>
        landedAfterPush(
          () => document.querySelector('body > [role="menu"]') !== null,
          "松开之后下拉没开：按着时面板一重画，这一下就不算点了",
        ),
    }),
  },
  {
    ...panelScene(
      "acct-foot-press",
      "面板 · 按着底栏［管理账号…］时面板重画",
      "真鼠标在底栏［管理账号…］上按下；按着时额度账与这个会话的号各推来一次、面板重画（底栏每次新做一份）；松开这一下照样算点：开设置窗那一条到了",
      openPanel,
      () => {
        const w = rotWorld()();
        w.commands.open_settings_window = () => {
          settingsOpened++;
          return null;
        };
        return w;
      },
    ),
    mouse: () => ({
      from: [...document.querySelectorAll<HTMLElement>(`${PANEL} button`)].find((b) => b.textContent === copyText("acct.menu.manage"))!,
      held: () => pushWhileHeld(),
      check: () => landedAfterPush(() => settingsOpened > 0, "松开之后没去开设置窗：按着时面板一重画、底栏换了一份，这一下就不算点了"),
    }),
  },
  {
    id: "rot-settings-reading",
    page: "settings",
    dir: "轮换",
    title: "设置 · 机器 · 轮换 · 头一趟回来之前",
    desc: "策略目录与池子卡那两问都晚几秒才答：整栏只出 kit 那一条「读取中」，不画「本机用」、不画号牌（还没读到不当成不轮换）",
    world: () => ({ ...rotWorld()(), opDelayMs: { "rotation-strategies": 8000, "rotation-view": 8000 } }),
    width: 1280,
    height: 1000,
    act: async () => {
      await waitFor(".settings-nav");
      await emit("settings-target", JSON.stringify({ machine: "<local>", tab: "rot" }));
      await byText(SECTION, copyText("kit.state.reading"));
      // 「本机用」那一行与号牌都是可点的：读取中那一刻整栏一个可点的都没有。
      if (document.querySelector(`${SECTION} button, ${SECTION} select`)) throw new Error("头一趟回来之前就画了「本机用」或号牌");
    },
  },
  {
    id: "rot-settings",
    page: "settings",
    dir: "轮换",
    title: "设置 · 机器 · 轮换",
    desc: "本机的「轮换」栏：最上面「本机用」高并发 · 池子卡（卡头写哪一家 · 几条会话；每号一行：上面哪几条 · 照这样用到几点满 · 几点重置，两格的字都是后端写的）；下面看哪份的下拉 ＋ ⋯，右边写「设置 · 本机」；号牌（lab ↺ · api 虚线框 ⇥）· 总体只一个「智能切换」· 模拟",
    world: rotWorld((rw) => {
      rw.sessions[1] = { start: "work", current: "work", strategy: NAME };
    }),
    width: 1280,
    height: 1000,
    act: openSettingsRot,
  },
];
