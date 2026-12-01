/**
 * 会话的号那一份成品的读口：一台上要问的几条会话并成一问，问那台的 `session-account`（本机远端同一条 `chan.call(origin, …)`）。
 * typed 命令（入参 · 回包从 Rust 类型生成），形状由握手指纹管。用哪个号 · 比不比默认号 · 写成什么字全在那台；这里只问、交出去。
 */
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import type { Machine } from "../../ipc/origin";
import type { SessionAccountOf } from "../../generated/accounts/SessionAccountOf";

/** 读账本 · 活会话表 · 账号库 · 额度账（那台一问只读一遍）＋ 回程。 */
const BUDGET_MS = 15_000;

/** 那台几条会话的号（那台写好的几份，照问的先后）。失败照抛。 */
export async function readSessionAccounts(origin: Machine, sids: readonly string[]): Promise<SessionAccountOf[]> {
  const r = await callTyped(origin, "session-account", { sids: [...sids] }, budgetWithin(BUDGET_MS));
  return r.accounts;
}
