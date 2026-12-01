/**
 * **计划读面**（pb 工作区 · 仓库 · 节点）的界面口：`plan-list` · `plan-read` · `plan-cell-view` 与代敲 · 认可 · 送话那几条（计划住哪台就问哪台）。
 *
 * 判定全在后端（`src/backend/plan/`）：状态、原因、负责人对到哪个会话、边与文件倒过来的索引都是成品。
 * 入参 · 回包按生成类型问（`callTyped`，形状由握手指纹管）；没成原样抛（那一句 ＋ 详情是出错那一端写的）。
 */
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import { ControlError } from "../../control-said";
import type { Machine } from "../../ipc/origin";
import type { Doc } from "../../generated/sessions/Doc";
import type { PlanAckReply } from "../../generated/plan/PlanAckReply";
import type { PlanAsk } from "../../generated/plan/PlanAsk";
import type { PlanReturnReply } from "../../generated/plan/PlanReturnReply";
import type { PlanAudit } from "../../generated/plan/PlanAudit";
import type { PlanBlock } from "../../generated/plan/PlanBlock";
import type { PlanCell } from "../../generated/plan/PlanCell";
import type { PlanCheck } from "../../generated/plan/PlanCheck";
import type { PlanCmdReply } from "../../generated/plan/PlanCmdReply";
import type { PlanEdgeWords } from "../../generated/plan/PlanEdgeWords";
import type { PlanEdges } from "../../generated/plan/PlanEdges";
import type { PlanFile } from "../../generated/plan/PlanFile";
import type { PlanKind } from "../../generated/plan/PlanKind";
import type { PlanList } from "../../generated/plan/PlanList";
import type { PlanListSlice } from "../../generated/plan/PlanListSlice";
import type { PlanListWorkspace } from "../../generated/plan/PlanListWorkspace";
import type { PlanNeed } from "../../generated/plan/PlanNeed";
import type { PlanPb } from "../../generated/plan/PlanPb";
import type { PlanProgress } from "../../generated/plan/PlanProgress";
import type { PlanRead } from "../../generated/plan/PlanRead";
import type { PlanRed } from "../../generated/plan/PlanRed";
import type { PlanNewForm } from "../../generated/plan/PlanNewForm";
import type { PlanRef } from "../../generated/plan/PlanRef";
import type { PlanRefs } from "../../generated/plan/PlanRefs";
import type { PlanReturned } from "../../generated/plan/PlanReturned";
import type { PlanReturnedChild } from "../../generated/plan/PlanReturnedChild";
import type { PlanSessionBlock } from "../../generated/plan/PlanSessionBlock";
import type { PlanState } from "../../generated/plan/PlanState";
import type { PlanPendingSet } from "../../generated/plan/PlanPendingSet";
import type { PlanReadError } from "../../generated/plan/PlanReadError";
import type { PlanMsgRefs } from "../../generated/plan/PlanMsgRefs";
import type { PlanSlice } from "../../generated/plan/PlanSlice";
import type { PlanStale } from "../../generated/plan/PlanStale";
import type { PlanWho } from "../../generated/plan/PlanWho";

/** 起一次 pb（研究盘 252 格 1.1 秒；后端给 pb 的期限 20 秒）＋ 回程；远端再加一段。 */
const READ_BUDGET_MS = 25_000;

// 线上形状由契约 `cmd_wire::plan` 经 ts-rs 生成（不手写），原样交给画的那几处。
export type {
  PlanAckReply,
  PlanAsk,
  PlanReturnReply,
  PlanAudit,
  PlanBlock,
  PlanCell,
  PlanCheck,
  PlanCmdReply,
  PlanEdgeWords,
  PlanEdges,
  PlanFile,
  PlanKind,
  PlanList,
  PlanListSlice,
  PlanListWorkspace,
  PlanNeed,
  PlanNewForm,
  PlanPb,
  PlanProgress,
  PlanRead,
  PlanRed,
  PlanRef,
  PlanRefs,
  PlanReturned,
  PlanReturnedChild,
  PlanSessionBlock,
  PlanState,
  PlanPendingSet,
  PlanReadError,
  PlanSlice,
  PlanStale,
  PlanWho,
};

/** 四种边的名字（`PlanEdges` 的键，界面按这个次序排）。 */
export type PlanEdgeKind = keyof PlanEdges;
export const PLAN_EDGE_KINDS: readonly PlanEdgeKind[] = ["to", "with", "after", "replaces"];

/** 那台的工作区与仓库（`fresh` ＝ 认过的目录也重问 pb）。问哪些目录是那台定的（活会话的工作目录 ∪ 那台偏好里手加的）。 */
export async function fetchPlanList(origin: Machine, fresh: boolean): Promise<PlanList> {
  return callTyped(origin, "plan-list", { fresh }, budgetWithin(READ_BUDGET_MS));
}

/** 一个工作区的成品。 */
export async function fetchPlanRead(origin: Machine, workspace: string): Promise<PlanRead> {
  return callTyped(origin, "plan-read", { workspace }, budgetWithin(READ_BUDGET_MS));
}

/**
 * 一个会话的几段人说的话 · 几块回复正文（后端交过的树）里提到的格：`refs[i]` 对 `texts[i]`；`docs[i]` 对 `docs[i]`，
 * 有引用 ⇒ 标好引用节点的树，没有 ⇒ `null`；认不出片 ⇒ 全空。
 */
export async function fetchMsgRefs(origin: Machine, sid: string, texts: readonly string[], docs: readonly Doc[]): Promise<PlanMsgRefs> {
  return callTyped(origin, "plan-refs", { sid, texts: [...texts], docs: [...docs] }, budgetWithin(READ_BUDGET_MS));
}

/** 一个节点的 agent 视角（pb 原样那一段）。 */
export async function fetchCellView(origin: Machine, workspace: string, slice: string, id: string): Promise<string> {
  return (await callTyped(origin, "plan-cell-view", { workspace, slice, id }, budgetWithin(READ_BUDGET_MS))).view;
}

/** 以人的身份代敲的几条（`adopt` 另走 [`adoptRepo`]：要带仓库名）。 */
export type PlanCmd = "continue" | "pause" | "render";

/** 代敲一条用户命令（pb 拒 ⇒ 后端回拒绝，那一句是 pb 那一句）。 */
export async function planCommand(origin: Machine, workspace: string, cmd: PlanCmd): Promise<PlanCmdReply> {
  return callTyped(origin, "plan-command", { workspace, cmd }, budgetWithin(READ_BUDGET_MS));
}

/** 接过一个仓库（pb 的 `adopt`；不是当前仓库后端先切过去）。回包的 `adopted` 说接过来的是哪一个；没说 ⇒ 不当成了。 */
export async function adoptRepo(origin: Machine, workspace: string, slice: string): Promise<PlanCmdReply & { adopted: NonNullable<PlanCmdReply["adopted"]> }> {
  const r = await callTyped(origin, "plan-command", { workspace, cmd: "adopt", slice }, budgetWithin(READ_BUDGET_MS));
  if (r.adopted === null) throw new ControlError(r.said ?? "");
  return { ...r, adopted: r.adopted };
}

/** 新计划框问的那一份：那个目录能选的领域 · 落在哪 · 撞没撞上已有的一片 · 要敲的那一行（后端判、后端写）。 */
export async function fetchPlanNew(origin: Machine, dir: string, path: string, domain: string | null): Promise<PlanNewForm> {
  const req = domain === null ? { dir, path } : { dir, path, domain };
  return callTyped(origin, "plan-new", req, budgetWithin(READ_BUDGET_MS));
}

/** 在 `dir` 那个目录登记 `path` 那一片（pb 的 `repo`；撞上已有的一片 ⇒ 后端只带名字切过去）。pb 拒 ⇒ 抛 pb 那一句。 */
export async function registerRepo(origin: Machine, dir: string, path: string, domain: string | null): Promise<PlanCmdReply> {
  const req = domain === null ? { workspace: dir, cmd: "repo" as const, path } : { workspace: dir, cmd: "repo" as const, path, domain };
  return callTyped(origin, "plan-command", req, budgetWithin(READ_BUDGET_MS));
}

/** 认可一条 / 撤掉认可（只记在 cc-monitor，不写计划仓）。 */
export async function ackNeed(origin: Machine, workspace: string, slice: string, key: string, on: boolean): Promise<PlanAckReply> {
  const req = { workspace, slice, key };
  const budget = budgetWithin(READ_BUDGET_MS);
  return on ? callTyped(origin, "plan-ack", req, budget) : callTyped(origin, "plan-unack", req, budget);
}

/**
 * 问图开框前那一问：开口那句由那台拼（别名的那句 ＋ 这一格），别名预选那台记着的问图用的那条。
 * 给了 `alias` ⇒ 那台把它记成问图用的、照它拼。
 */
export async function askPlan(origin: Machine, a: { workspace: string; slice: string; id: string; alias?: string }): Promise<PlanAsk> {
  return callTyped(origin, "plan-ask", a, budgetWithin(READ_BUDGET_MS));
}

/** 把人的话送给负责那一格的会话（后端拼那一行、判能不能送）。`key` 是开框时铸的编号，同一个框再交照原样带（后端认出是同一条）。 */
export async function returnCell(
  origin: Machine,
  a: { workspace: string; slice: string; id: string; text: string; to: "owner" | "signer"; key: string; resume?: boolean },
): Promise<PlanReturnReply> {
  return callTyped(origin, "plan-return", a, budgetWithin(READ_BUDGET_MS));
}
