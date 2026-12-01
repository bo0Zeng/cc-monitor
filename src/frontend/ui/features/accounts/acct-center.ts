/**
 * 额度 · 轮换 · 会话的号的**取数**：什么时候问哪台、问回来放进 `appStore` 哪一格。画的那几处（状态栏按钮 · 悬停卡 · 标签页 · 会话面板）
 * 只订 `appStore.quota` / `sessionRotation` / `sessionAccount`，不自己问。
 *
 * - 要问的会话 ＝ 此刻有 tab、没结束的那几个（`ended` 是 sessions 交的快照照脸判好的；`syncSessions` 每次照整份 tab 集合重算：tab 关了 · 会话结束了就摘掉，又出现 ⇒ 当新的问一次）。
 * - 问的时机全是事件：要问的会话新进来（它那台的 `rotation-view` 与 `session-account`；那台第一次出现 ⇒ 额度账也问一次）· 那台推 `changed {quota | rotation | rotation_strategies}`
 *   （额度账 ⇒ 帧里带了成品就收、没带才重读 `quota-read`，那台要问的会话的号重问（用量在那一份里），那台的账号清单读过就重读（每号的额度格在那一行里）；某个 sid ⇒ 重问那一个的 `rotation-view` 与 `session-account`；
 *   策略目录 · 哪个会话用哪份变了 ⇒ 那台要问的会话 `rotation-view` 全部重问）· 那台账号清单变了 ⇒ 那台要问的会话的号重问（与默认号比在那一份里）·
 *   又接上了 / 丢了格 ⇒ 那台全部重问。零定时器。
 * - `rotation-view` 同一（台 · 会话）一次只在飞一问，在飞时再要只记回来补一趟（`ipc/one-in-flight.ts`）；额度帧推来时那台账号清单的重读同样一台一次只在飞一问。
 * - `session-account` 一台一问：要问的 sid 先攒进那台那一格，那台没在飞 ⇒ 攒下的（还要问的那几条）并成一问发出去；在飞 ⇒ 接着攒，
 *   回来至多补一趟。那台答得慢、推得密，那台这一问在飞也 ≤ 1。额度帧带了成品也照样重问这一问：会话那一份的用量是那台现拼的，
 *   一声推送只换来那台一问。
 * - 判定全在后端；这里不判「能不能换 / 该不该换 / 是哪个号 / 跟默认号一不一样」。
 */
import { appStore, putIn } from "../../app-store";
import { fetchAccounts } from "./account-reads";
import type { Machine } from "../../ipc/origin";
import { OneInFlight } from "../../ipc/one-in-flight";
import { detailOf, saidOf } from "../../kit/detail";
import { readQuota, tookQuota } from "./quota/quota-reads";
import { readSessionView } from "./rotation/rotation-view-reads";
import { readSessionAccounts } from "./session-account-reads";
import { pushedProducts, type Changed } from "../../changed-stream";

/** 每台此刻要问的会话（`syncSessions` 每次整份换掉）。 */
let wanted = new Map<Machine, Set<string>>();
/** 问过额度账的台：第一次出现问一次，之后靠推送。 */
const quotaAsked = new Set<Machine>();
/** `rotation-view` 同一（台 · 会话）一次只在飞一问 · `session-account` 一台一次只在飞一问；补那一趟之前还得有要问的。 */
const flight = new OneInFlight();
const stillWanted = (origin: Machine, sid: string) => (): boolean => wanted.get(origin)?.has(sid) ?? false;
/** 每台攒着、还没问出去的 `session-account` 那几个 sid。 */
const accountsDue = new Map<Machine, Set<string>>();
/** 那台攒着的里头还要问的（tab 关了 · 会话结束了的不问）。 */
const dueOf = (origin: Machine): string[] => [...(accountsDue.get(origin) ?? [])].filter((s) => wanted.get(origin)?.has(s) ?? false);

/** 问一次那台的额度账。整问失败 ⇒ 那一格记下出错那一层写好的那一句与复制详情（界面照它说，不自己补一句）。 */
export async function refreshQuota(origin: Machine): Promise<void> {
  try {
    putIn(appStore.quota, origin, await readQuota(origin));
  } catch (e) {
    quotaFailed(origin, e);
  }
}

/** 那台的额度账这一份没收成（问失败 · 推来的读不出）⇒ 那一格记下出错那一层写好的那一句与复制详情。 */
function quotaFailed(origin: Machine, e: unknown): void {
  console.warn(`[acct] quota-read [${origin}] 失败：`, e);
  putIn(appStore.quota, origin, { state: "failed", said: saidOf(e), detail: detailOf(e) });
}

/** 等着那一问回来的（账号面板的重读）：键同在飞那一格；那一趟回来交读没读出（`null` ＝ 读出了，否则是那个错）。 */
const rotationWaiters = new Map<string, ((err: unknown) => void)[]>();

/** 一条会话 `rotation-view` 那一问的键：在飞那一格与等着的那几位同用这一把。 */
const rotationKey = (origin: Machine, sid: string): string => `rotation-view\0${origin}\0${sid}`;

/** 问一次那条会话的 `rotation-view`，回来放进 store（失败 ⇒ 那一格照旧，交给等着的那几位）。 */
function askRotation(origin: Machine, sid: string): void {
  const key = rotationKey(origin, sid);
  flight.ask(
    key,
    async () => {
      const waiting = rotationWaiters.get(key) ?? [];
      rotationWaiters.delete(key);
      let err: unknown = null;
      try {
        putIn(appStore.sessionRotation, sid, { origin, read: await readSessionView(origin, sid) });
      } catch (e) {
        err = e;
        console.warn(`[acct] rotation-view [${origin}] ${sid} 失败：`, e);
      }
      for (const w of waiting) w(err);
    },
    () => stillWanted(origin, sid)() || rotationWaiters.has(key),
  );
}

/** 一批会话各问一次 `rotation-view`（逐个；一个失败不挡别的，那一格照旧）。 */
function refreshRotations(origin: Machine, sids: readonly string[]): void {
  for (const sid of sids) askRotation(origin, sid);
}

/**
 * 账号面板要重读那条会话的轮换：同一（台 · 会话）照在飞那一格（在飞 ⇒ 等它回来后补的那一趟）；读回来放进 store，面板照 store 画。
 * 交回这一问读没读出（`null` ＝ 读出了，否则是那个错，面板照它出红条）。
 */
export function rereadRotation(origin: Machine, sid: string): Promise<unknown> {
  const key = rotationKey(origin, sid);
  return new Promise((done) => {
    rotationWaiters.set(key, [...(rotationWaiters.get(key) ?? []), done]);
    askRotation(origin, sid);
  });
}

/** 那台这几条会话的号要问：攒进那台那一格，一台一问（失败 ⇒ 那几格照旧）。账号面板开那一下也经它问那一条。 */
export function refreshAccounts(origin: Machine, sids: readonly string[]): void {
  if (sids.length === 0) return;
  let due = accountsDue.get(origin);
  if (!due) accountsDue.set(origin, (due = new Set()));
  for (const s of sids) due.add(s);
  flight.ask(
    `session-account\0${origin}`,
    async () => {
      const ask = dueOf(origin);
      accountsDue.delete(origin);
      if (ask.length === 0) return;
      try {
        for (const one of await readSessionAccounts(origin, ask)) putIn(appStore.sessionAccount, one.sid, { origin, read: one.product });
      } catch (e) {
        console.warn(`[acct] session-account [${origin}] ${ask.join(" ")} 失败：`, e);
      }
    },
    () => dueOf(origin).length > 0,
  );
}

/** 一批会话的轮换与号各问一次。 */
export function refreshSessions(origin: Machine, sids: readonly string[]): void {
  refreshRotations(origin, sids);
  refreshAccounts(origin, sids);
}

/**
 * tab 集合变了（整份，每条带结束了没有）⇒ 重算每台要问的会话：新进来的问一次，摘掉的之后不再问，已经在的不重问（之后靠推送）；那台第一次出现 ⇒ 额度账也问一次。
 */
export function syncSessions(tabs: readonly { sessionId: string; origin: Machine; ended: boolean }[]): void {
  const next = new Map<Machine, Set<string>>();
  for (const t of tabs) {
    if (!quotaAsked.has(t.origin)) {
      quotaAsked.add(t.origin);
      void refreshQuota(t.origin);
    }
    if (t.ended) continue;
    let set = next.get(t.origin);
    if (!set) next.set(t.origin, (set = new Set()));
    set.add(t.sessionId);
  }
  const before = wanted;
  wanted = next;
  for (const [origin, sids] of next) {
    const had = before.get(origin);
    const fresh = [...sids].filter((s) => !(had?.has(s) ?? false));
    if (fresh.length > 0) refreshSessions(origin, fresh);
  }
}

/** 那台的账号清单重读一次（`accounts-list`，落 store 在读口那一处）：那台一次只在飞一问，在飞时再要 ⇒ 回来至多补一趟。 */
function rereadAccountsList(origin: Machine): void {
  flight.ask(`accounts-list\0${origin}`, async () => {
    try {
      await fetchAccounts(origin);
    } catch (e) {
      console.warn(`[acct] accounts-list [${origin}] 失败：`, e);
    }
  });
}

/** 那台要问的会话的号全部重问；不给 ⇒ 各台。 */
function reaskAccounts(origin?: Machine): void {
  for (const [o, sids] of wanted) if (origin === undefined || o === origin) refreshAccounts(o, [...sids]);
}

/**
 * 那台推来额度 / 会话轮换 / 策略目录变了（`events.ts` 的 `onChanged`，主题 `quota` · `rotation` · `rotation_strategies`）。
 * 额度帧里带了成品（同一条命令的回包，形状由指纹核过）⇒ 直接放进 store；轮换那两种不带成品 ⇒ 重问。`all`（期间可能漏了）⇒ 那台全部重问。
 */
export function onQuotaChanged(origin: Machine, topic: "quota" | "rotation" | "rotation_strategies", change: Changed): void {
  if (topic === "quota") {
    const p = pushedProducts(change, "quota");
    const q = p.got.get(null);
    if (q !== undefined) {
      try {
        putIn(appStore.quota, origin, tookQuota(origin, q));
      } catch (e) {
        quotaFailed(origin, e); // 推来的那一份两端契约对不上（`tookQuota`）
      }
    }
    if (p.all || (q === undefined && p.ask.length > 0)) void refreshQuota(origin);
    reaskAccounts(origin);
    // 每号的额度格在那台账号清单那一行里（`slots`）⇒ 那台的清单读过就重读一次，画号的那几处跟着新；那台一次只在飞一问。
    if (appStore.accounts.get().has(origin)) rereadAccountsList(origin);
    return;
  }
  const keys = change.cells.map((c) => c.key);
  const mine = wanted.get(origin);
  const every = topic === "rotation_strategies" || change.all || keys.includes(null);
  const sids = every ? [...(mine ?? [])] : keys.filter((s): s is string => s !== null && (mine?.has(s) ?? false));
  if (topic === "rotation_strategies") refreshRotations(origin, sids);
  else refreshSessions(origin, sids);
}

/** 那台账号清单变了（连上 · 默认号换了 · 清单动了；`changed/accounts`）⇒ 那台要问的会话的号重问；不给 ⇒ 各台。 */
export function onAccountsChanged(origin?: Machine): void {
  reaskAccounts(origin);
}
