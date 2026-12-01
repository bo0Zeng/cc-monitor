/**
 * **会话隐藏：交给那台的几条命令**（改单个那一格 · 这台偏好那两格）。形状住 `session-hidden.ts`（后端生成的类型）。
 * 同一条注解命令顺带「无人答时自动答」那一格（会话头菜单交的）。
 */
import { annotate } from "./history/history-reads";
import type { Machine } from "../../ipc/origin";
import { setPrefs } from "../../machine-prefs";
import { hiddenMove, placesOf, type TabPlace, type TabPlaces } from "./session-hidden";
import { askSessions } from "./launch/tab-batch-run";
import type { SessionsBatchReply } from "../../generated/files/SessionsBatchReply";
import type { HereGroup } from "../../generated/sessions/HereGroup";

/**
 * 一条会话进 · 出隐藏组（`group` ＝ 组的账里那一份记录；交本机后端 `sessions-batch move`，它问会话所在那台）。成不成都由推帧那一格说了算：界面不先挪。
 * 回合好的回包：撤销照回包里那几问原样交回（[`askSessions`]）。
 */
export function moveHidden(group: HereGroup, origin: Machine, sid: string, into: boolean): Promise<SessionsBatchReply> {
  return askSessions(hiddenMove(group, into), [{ machine: origin, sid }]);
}

/** 改那台的一格，回写完读回的两格。 */
export async function setPlace(origin: Machine, which: keyof TabPlaces, to: TabPlace): Promise<TabPlaces> {
  const r = await setPrefs(origin, { [which]: to });
  return placesOf(r.prefs);
}

/** 「无人答时自动答」那一格（`0` ＝ 关；那一句不动）。改完那台推 `changed {needs}`，会话事实跟着重读。 */
export async function setAutoAnswer(origin: Machine, sid: string, min: number): Promise<void> {
  await annotate(origin, sid, { autoAnswer: { afterMin: min } });
}
