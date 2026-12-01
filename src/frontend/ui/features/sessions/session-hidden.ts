/**
 * **会话隐藏 · 血缘：界面这一侧读的那几格与交的那几条命令**（叶子模块）。
 *
 * 判谁隐藏、为什么隐藏全在后端（`history/session_hidden.rs`，六档顺序：单个点的 → 起会话时的 `--tab` → 一次性会话 → 分身按这台偏好 →
 * 有主会话按这台偏好「子会话」→ 不隐藏）。界面只照帧上那一格画，形状全是后端生成的类型：
 * - 会话宣告（`live`，壳把 `session_added.hidden` 原样转来）· 历史清单每行 · 需手动每行 · 会话事实的血缘各带一格 `hidden: Hidden | null`；
 * - 推帧主题 `session_hidden`：`key` ＝ 会话，`body` ＝ `{hidden}`（不隐藏了 ⇒ `null`）；
 * - 会话事实（`history-facts`）的 `startedBy`（由谁启动）· `children`（它起的子会话），都是 `Kin`。
 * 隐藏是组的账里 `kind = hidden` 那一组（常驻）：进出它交 `sessions-batch {op: {move: …}}`（[`hiddenMove`]，组记录取组的账里那一份），写哪一格 · 撤销交什么都是后端定的。
 * 这台偏好两格：`prefs.json` 的 `childTab` · `bgTab`（`show | hide`）；缺省只住后端，界面只画 `prefs-read` 读回的那一份。
 *
 * 交命令的那一半住 `session-hidden-cmds.ts`（这里零 IPC，`tab-session-facts.ts` 等纯模块也读）。
 */
import { pushedProducts, type Changed } from "../../changed-stream";
import type { Hidden } from "../../generated/sessions/Hidden";
import type { Kin } from "../../generated/sessions/Kin";
import type { SessionsOp } from "../../generated/files/SessionsOp";
import type { HereGroup } from "../../generated/sessions/HereGroup";
import type { Prefs } from "../../generated/Prefs";
import type { SessionFacts } from "../../generated/sessions/SessionFacts";
import type { Tab } from "../../generated/sessions/Tab";

/** 隐藏那一格：哪一档（`self` · `alias` · `launch` · `child` · `bg`）＋ 后端写好的那一句（悬停里照抄）。 */
export type SessionHidden = Hidden;

/** 两格比一比（变了才重画）。 */
export function sameHidden(a: SessionHidden | null, b: SessionHidden | null): boolean {
  return a === b || (a !== null && b !== null && a.by === b.by && a.said === b.said);
}

/** 推帧主题「会话隐藏」（`changed/session_hidden`）一批 ⇒ 会话 ⇒ 那一格（`body {hidden}`；`null` ＝ 不隐藏了）。没 `key` · 没 `body` 的那一格不收（等那台重宣告）。 */
export function hiddenPushed(c: Changed): Map<string, SessionHidden | null> {
  const got = new Map<string, SessionHidden | null>();
  for (const [sid, body] of pushedProducts(c, "session_hidden").got) if (sid !== null) got.set(sid, body.hidden);
  return got;
}

/** 会话事实里血缘那两格，连同后端写好的那两句（「由「X」启动」·「子会话 N」）。 */
export interface SessionLineage {
  startedBy: Kin | null;
  children: Kin[];
  startedByText: string | null;
  childrenText: string | null;
}

export const NO_LINEAGE: SessionLineage = { startedBy: null, children: [], startedByText: null, childrenText: null };

/** 会话事实（`history-facts` 那一份）⇒ 血缘两格与那两句。 */
export function lineageOf(facts: Pick<SessionFacts, "startedBy" | "children" | "startedByText" | "childrenText">): SessionLineage {
  return facts.startedBy === null && facts.children.length === 0
    ? NO_LINEAGE
    : { startedBy: facts.startedBy, children: facts.children, startedByText: facts.startedByText ?? null, childrenText: facts.childrenText ?? null };
}

/** 两份血缘比一比。 */
export function sameLineage(a: SessionLineage, b: SessionLineage): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * 进 · 出隐藏组那一问（`sessions-batch move`）：`group` 是组的账里 `kind = hidden` 那一组的记录（`TabBarPrefs.hiddenGroup`）。
 * 后端只写单条那一格里最少的那一下，撤销那几问写在回包里。进隐藏组不出原来那一组。
 */
export function hiddenMove(group: HereGroup, into: boolean): SessionsOp {
  return into ? { move: { join: group, leave: null } } : { move: { join: null, leave: group.id } };
}

/** 这台偏好里的两格：子会话 · 分身会话默认进不进标签栏。 */
export type TabPlace = Tab;
export type TabPlaces = Pick<Prefs, "childTab" | "bgTab">;

/** 读回的那份偏好 ⇒ 两格（后端总回这两格的实际值）。 */
export function placesOf(prefs: Prefs): TabPlaces {
  return { childTab: prefs.childTab, bgTab: prefs.bgTab };
}
