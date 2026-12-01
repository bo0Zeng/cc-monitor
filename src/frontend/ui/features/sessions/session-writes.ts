/**
 * **删一个会话 · 归档 · 取消归档 · 换它的模型与权限档** —— 界面经通道直说那台机器的后端。
 *
 * 本机远端同一条 `chan.call(origin, …)`：`files-delete-session {sid} → {path}`（只收 sid，落点由后端按 sid 在它自己的记录树里找、必须恰是 `<sid>.jsonl`）。
 * 入参 · 回包的类型从后端生成（`generated/TypedCommands.ts`），两端形状由握手时的形状指纹核过。
 * 分叉本身随起新会话那一个请求写（`session-open {what: new}` 带 `fork`）；分叉源会话那三格是生成类型 `ForkLaunch`（`session-open-facts` 回包里带着）。
 */
import { ChanError } from "../../../../comms/inward/chan";
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import type { Machine } from "../../ipc/origin";
import { saidOf } from "../../kit/detail";

/** 一趟换（模型 · 权限档）的结局：成没成 · 读回的字 · 那台那一句（读成同一形，回包与没回来的都是）。 */
export interface Switched {
  done: boolean;
  text: string | null;
  said: string | null;
}

/** 删一份文件 ＋ 回程。 */
const DELETE_BUDGET_MS = 30_000;

/** 删 `origin` 那台机器上的会话 `sid`（回包里那一格 `path` 是删掉的那份，界面不用它）。 */
export async function deleteSession(origin: Machine, sid: string): Promise<void> {
  await callTyped(origin, "files-delete-session", { sid }, budgetWithin(DELETE_BUDGET_MS));
}

/** 归档 · 取消归档：那台照那一家的归档面跑它那一条命令（等它 ＋ 回程）。 */
const ARCHIVE_BUDGET_MS = 30_000;

/** 归档 `origin` 那台机器上的会话 `sid`（`files-archive-session`）；那台拒了 ⇒ 抛，错里是那台那一句。 */
export async function archiveSession(origin: Machine, sid: string): Promise<void> {
  await callTyped(origin, "files-archive-session", { sid }, budgetWithin(ARCHIVE_BUDGET_MS));
}

/** 取消归档 `origin` 那台机器上的会话 `sid`（`files-unarchive-session`）；同 [`archiveSession`]。 */
export async function unarchiveSession(origin: Machine, sid: string): Promise<void> {
  await callTyped(origin, "files-unarchive-session", { sid }, budgetWithin(ARCHIVE_BUDGET_MS));
}

/** 换模型 · 切权限档：送那一家的那一行 / 按切档键、从记录里读回（那台自己的期限之外留回程）。 */
const SWITCH_BUDGET_MS = 30_000;

/** 换这条会话的模型（`session-model`）：只判是不是没成（被拒 · 结果未知），别的照那台那一句（已发出那一形没有读回的字）；
 *  没回来 ⇒ 那一句（发出去了没等到回话 ⇒ 不说，界面写「结果未知」）。不抛。
 *  [effort] 是那个模型 `efforts` 里选的那一档的原值；没选 ⇒ 不带这一格（那一家照它自己的缺省）。 */
export async function switchModel(origin: Machine, sid: string, model: string, effort?: string): Promise<Switched> {
  try {
    const r = await callTyped(origin, "session-model", effort === undefined ? { sid, model } : { sid, model, effort }, budgetWithin(SWITCH_BUDGET_MS));
    const failed = r.result === "refused" || r.result === "unsure";
    return { done: !failed, text: r.model, said: r.said ?? null };
  } catch (e) {
    return { done: false, text: null, said: failedSaid(e) };
  }
}

/** 切这条会话的权限档（`session-permission`）：同 [`switchModel`]，读回的字是那一档写给人看的字。 */
export async function switchPermission(origin: Machine, sid: string, mode: string): Promise<Switched> {
  try {
    const r = await callTyped(origin, "session-permission", { sid, mode }, budgetWithin(SWITCH_BUDGET_MS));
    return { done: r.result === "done", text: r.modeText, said: r.said ?? null };
  } catch (e) {
    return { done: false, text: null, said: failedSaid(e) };
  }
}

/** 没回来的那一句（monitor 写好）；发出去了没等到回话 ⇒ `null`（结果未知）。 */
function failedSaid(e: unknown): string | null {
  if (e instanceof ChanError && e.error.layer === "hop" && e.error.reach !== "NotSent") return null;
  return saidOf(e);
}
