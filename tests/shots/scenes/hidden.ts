/**
 * 会话隐藏的桌面那几样：隐藏组（常驻 · 排最后 · 收着 / 展开 · 组头计数）· 组的菜单（改名与解散灰着 · 关闭组里已结束的）· 窄栏 ·
 * 右键「隐藏」与撤销 toast（本机会话 · 远端会话各一次，真推帧走一遍）· 隐藏组里的行右键「取消隐藏」·
 * 会话头「已隐藏」「由 X 启动」「子会话 N」· 设置机器页两行 · 行为页没有「显示分身会话」。
 *
 * 隐藏那一格全由真后端判：台架盘上写会话血缘（三个帮手是「订单服务加重试」起的，其中一个已结束）与这台偏好（分身会话隐藏，子会话照缺省隐藏），
 * 会话宣告带着那一格经壳到界面；隐藏组（名字 · 组头计数 · 不能改名解散）是组的账（`groups-read`）给的；右键「隐藏」交真后端
 * `sessions-batch move`，会话那台写注解、重判后推 `changed/session_hidden`，界面照它挪进隐藏组。悬停那一句 · 会话头的血缘也是真后端写的。
 */
import type { Scene } from "./index";
import type { World } from "../fake/types";
import { Convo } from "../fake/records";
import { defaultWorld, LOCAL, REMOTES, session } from "../fake/world";
import { putLineage, putPrefs } from "../disk";
import { byText, click, mainReady, rightClick, sleep, until, waitFor } from "./helpers";
import { copyText } from "../../../src/frontend/ui/copy-table";

const W = 1280;
const H = 760;
const REMOTE = REMOTES[0];

interface Row {
  title: string;
  cwd: string;
  activity: "working" | "idle" | "needs_you";
  background?: boolean;
  ended?: boolean;
  origin?: string;
}

const ROWS: Row[] = [
  { title: "订单服务加重试", cwd: "/home/user/work/orders", activity: "working" },
  { title: "部署文档", cwd: "/home/user/work/docs", activity: "idle" },
  { title: "表格虚拟滚动", cwd: "/home/user/work/web-console", activity: "idle" },
  { title: "命令行补全", cwd: "/home/user/work/cli", activity: "working" },
  // 下面四个隐藏：子会话（在等批准）· 子会话 · 分身会话 · 已结束的子会话（隐藏组里留着变灰）。
  { title: "帮手：跑一遍测试", cwd: "/home/user/work/orders", activity: "needs_you" },
  { title: "帮手：查日志", cwd: "/home/user/work/orders", activity: "idle" },
  { title: "文档索引", cwd: "/home/user/work/docs", activity: "working", background: true },
  { title: "帮手：审一遍改动", cwd: "/home/user/work/orders", activity: "idle", ended: true },
  // 远端那台上的一个（右键「隐藏」走远端那一趟）。
  { title: "远端：清理旧日志", cwd: "/home/user/ops", activity: "idle", origin: REMOTE },
];
const N = ROWS.length;
const HIDDEN_AT_START = 4;
const sidAt = (i: number): string => `7ab1${(i + 1).toString(16).padStart(4, "0")}-0000-4000-8000-00000000${(i + 1).toString(16).padStart(4, "0")}`;

function hideWorld(): World {
  const w = defaultWorld();
  w.sessions = ROWS.map((r, i) => {
    const sid = sidAt(i);
    const c = new Convo(sid, r.cwd, "2026-10-14T09:00:00Z");
    c.title(r.title);
    c.user(`${r.title}：开始。`);
    c.say("好的，先看一下现状。", 20_000);
    c.endAt(Date.now() - 60_000);
    return session(200 + i, r.origin ?? LOCAL, r.cwd, c, {
      sid,
      activity: r.activity,
      background: r.background === true,
      ended: r.ended === true,
      ...(r.activity === "needs_you" ? { waitingFor: "permission prompt", waitingSinceMs: Date.now() - 90_000 } : {}),
    });
  });
  // 三个帮手都是「订单服务加重试」起的（会话血缘）；这台偏好：分身会话不进标签栏（子会话照缺省也不进）。
  putLineage(w.disk[LOCAL], { [sidAt(4)]: sidAt(0), [sidAt(5)]: sidAt(0), [sidAt(7)]: sidAt(0) }, Date.now() - 600_000);
  putPrefs(w.disk[LOCAL], { bgTab: "hide" });
  return w;
}

/** 隐藏组里此刻画着几个（收着时也在 DOM 里）。 */
const inHidden = (): number => document.querySelectorAll(".tab-hidden .tab").length;

/** 开页、等标签页都到了、等隐藏组画出来、隐藏的都进去了（隐藏那一格随会话宣告到，隐藏组随组的账到）。 */
async function ready(): Promise<void> {
  await mainReady(N);
  await waitFor(".tab-hidden");
  await until(() => (inHidden() >= HIDDEN_AT_START ? true : null));
  await sleep(500);
}

function tabOf(title: string): HTMLElement {
  for (const el of document.querySelectorAll<HTMLElement>("#tab-bar .tab")) if (el.textContent?.includes(title)) return el;
  throw new Error(`没有标签页「${title}」`);
}

async function openRow(): Promise<void> {
  await click(".tab-hidden .tab-group-head");
  await sleep(400);
}

/** 右键这一个、点「隐藏」，等真后端推帧来了它进隐藏组。 */
async function hideOne(title: string): Promise<void> {
  await rightClick(tabOf(title));
  await sleep(300);
  (await byText("[role^=menuitem]", /^隐藏/)).click();
  await until(() => (tabOf(title).closest(".tab-hidden") !== null ? true : null));
  await sleep(600);
}

function hs(id: string, title: string, desc: string, act: Scene["act"], opts: { world?: () => World; size?: [number, number]; storage?: Record<string, string> } = {}): Scene {
  const [width, height] = opts.size ?? [W, H];
  return { id, page: "index", dir: "会话隐藏", title, desc, width, height, world: opts.world ?? hideWorld, act, ...(opts.storage ? { storage: opts.storage } : {}) };
}

function settingsScene(id: string, title: string, desc: string, act: () => Promise<void>): Scene {
  return { id, page: "settings", dir: "会话隐藏", title, desc, width: 960, height: 740, world: hideWorld, act };
}

/**
 * 点导航里的一页，等那一颗选中、那一页露出来。只点一次：机器表读回不撤正在看的那一页，被弹回父页 ⇒ 等不到、这一幕没截成。
 */
async function go(...ids: string[]): Promise<void> {
  await waitFor(".settings-nav");
  for (const id of ids) {
    const tab = `#${CSS.escape(`settings-tab-${id}`)}`;
    await click(tab);
    await until(() =>
      document.querySelector(tab)?.getAttribute("aria-selected") === "true" && document.getElementById(`settings-panel-${id}`)?.checkVisibility() ? true : null,
    );
  }
  await sleep(600);
}

export const HIDDEN_SCENES: Scene[] = [
  hs("hide-00-row", "隐藏组（收着，排最后）", "9 个会话里 4 个在隐藏组（两个子会话、一个分身、一个已结束的子会话）：栏的最后一组，名字前一颗「隐藏」图标、组员数 4，收着时组头汇总后端数好的需手动；「需手动 1」照样数隐藏的那个", async () => {
    await ready();
  }),
  hs("hide-01-row-open", "隐藏组展开", "点组头：列隐藏组的组员，行与标签页同形、缩进一格；已结束的那个留着变灰", async () => {
    await ready();
    await openRow();
  }),
  hs("hide-02-menu-hide", "右键「隐藏」", "右键「部署文档」：固定 · 分组之后一项「隐藏」（「分组 ▸」里没有隐藏组）", async () => {
    await ready();
    await rightClick(tabOf("部署文档"));
    await sleep(400);
  }),
  hs("hide-03-toast", "隐藏之后的撤销 toast（本机会话）", "点了「隐藏」：真后端写注解、推帧来了「部署文档」挪进隐藏组（4 → 5）；toast「已隐藏「部署文档」」［撤销］", async () => {
    await ready();
    await hideOne("部署文档");
    if (inHidden() !== HIDDEN_AT_START + 1) throw new Error(`隐藏组里该有 ${HIDDEN_AT_START + 1} 个，画着 ${inHidden()} 个`);
  }),
  hs("hide-04-menu-unhide", "隐藏组里右键「取消隐藏」", "展开隐藏组、右键「文档索引」（分身会话）：只有「取消隐藏」，不固定、不分组", async () => {
    await ready();
    await openRow();
    await rightClick(tabOf("文档索引"));
    await sleep(400);
  }),
  hs("hide-05-head-child", "子会话的会话头", "切到「帮手：跑一遍测试」：会话头「已隐藏」「由「订单服务加重试」启动」；隐藏组自己展开、选中它", async () => {
    await ready();
    await openRow();
    tabOf("帮手：跑一遍测试").click();
    await sleep(900);
  }),
  hs("hide-06-head-children", "主会话的「子会话 3」", "「订单服务加重试」的会话头点「子会话 3」：列三个子会话（状态点 · 名字 · 已隐藏）", async () => {
    await ready();
    tabOf("订单服务加重试").click();
    await sleep(600);
    await click("#session-head [data-head=children]");
    await sleep(400);
  }),
  hs(
    "hide-07-folded",
    "窄栏：「隐藏」图标 ＋ 计数",
    "栏收成 44px：隐藏组只剩图标与 4，点开是一列组员的菜单",
    async () => {
      await ready();
      await click(".tab-hidden .tab-group-head");
      await sleep(400);
    },
    { size: [1100, H], storage: { "cc-monitor.tab-bar-w": "260", "cc-monitor.cmdk-hint.seen": "1", "cc-monitor.tab-bar.folded": "1" } },
  ),
  settingsScene("hide-08-settings-machine", "设置 · 本机 · 子会话 · 分身会话", "「该机的 cc-monitor」里怎么起会话那几行：子会话 ［显示｜隐藏］· 分身会话 ［显示｜隐藏］（名字短，说明在悬停）", async () => {
    await go("machine:<local>");
    await click(await byText(".settings-page:not([hidden]) button", copyText("machinePage.cc.title")));
    await sleep(800);
    document.querySelector<HTMLElement>(".settings-page:not([hidden]) [data-role=child-tab]")?.scrollIntoView({ block: "center" });
    await sleep(400);
  }),
  settingsScene("hide-09-settings-behavior", "设置 · 通用 · 行为（没有「显示分身会话」）", "行为那一组：自动跟随 · 同时提到前台 · 两个通知；「显示分身会话」整条删了（分身进不进标签栏改在机器页）", async () => {
    await go("general");
  }),
  hs("hide-10-group-menu", "隐藏组的菜单", "右键隐藏组的组头：改名 · 解散灰着（第二行是后端那一句「隐藏组不能改名或解散」）；关闭组里已结束的（1）可点", async () => {
    await ready();
    const head = document.querySelector<HTMLElement>(".tab-hidden .tab-group-head")!;
    head.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 120, clientY: head.getBoundingClientRect().top + 8 }));
    await byText("[role^=menuitem]", copyText("sessionState.closeEnded.inGroup", { n: 1 }));
    await sleep(400);
  }),
  hs("hide-11-close-ended", "隐藏组里关闭已结束的", "隐藏组菜单点「关闭组里已结束的（1）」：已结束的那个帮手关掉，toast「已关闭 1 个」［撤销］；隐藏组剩 3 个", async () => {
    await ready();
    await openRow();
    const head = document.querySelector<HTMLElement>(".tab-hidden .tab-group-head")!;
    head.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 120, clientY: head.getBoundingClientRect().top + 8 }));
    (await byText("[role^=menuitem]", copyText("sessionState.closeEnded.inGroup", { n: 1 }))).click();
    await until(() => (inHidden() === HIDDEN_AT_START - 1 ? true : null));
    await sleep(600);
  }),
  hs("hide-12-remote", "远端会话右键「隐藏」", "右键远端那台的「远端：清理旧日志」点「隐藏」：本机后端问那一台写注解，那台推帧来了它挪进隐藏组（4 → 5）", async () => {
    await ready();
    await hideOne("远端：清理旧日志");
    await openRow();
    if (inHidden() !== HIDDEN_AT_START + 1) throw new Error(`隐藏组里该有 ${HIDDEN_AT_START + 1} 个，画着 ${inHidden()} 个`);
  }),
];
