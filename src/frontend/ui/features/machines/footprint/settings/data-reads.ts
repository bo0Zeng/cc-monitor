/**
 * 「文件与数据」那一份成品（那台后端的 `data-report`，typed：形状由握手指纹核过）：按机器问。
 * 本机那一栏先问 monitor 一次它自己进程的那几条事实（`footprint_client_facts`），原样带给本机后端（同足迹那一问）。
 * 几台一起（「文件与数据」页 · 状态栏「待办 N」）：本机后端 `chores-merge` 自己问到各台的 `data-report`、件数合成一份再答（[`readChores`]），
 * 界面不逐台问、不另数。各台自家文件写了多少另问那台的 `own-io`（[`readOwnIo`]）。
 */
import { budgetWithin, callTyped, isOldBackend } from "../../../../ipc/chan-caller";
import type { OwnIoRow } from "../../../../generated/machines/OwnIoRow";
import { copyText } from "../../../../copy-table";
import { failSaid } from "../../../../kit/detail";
import type { ChoresMerged } from "../../../../generated/machines/ChoresMerged";
import type { ChoresMarkReq } from "../../../../generated/machines/ChoresMarkReq";
import type { DataReport } from "../../../../generated/machines/DataReport";
import type { FootprintClient } from "../../../../generated/machines/FootprintClient";
import type { SeenAt } from "../../../../generated/SeenAt";
import { commands } from "../../../../ipc/commands";
import { isLocalOrigin, LOCAL, type Machine } from "../../../../ipc/origin";
import { recallSeen, rememberSeen } from "../last-seen";

export type { DataReport } from "../../../../generated/machines/DataReport";
export type { Chore } from "../../../../generated/machines/Chore";
export type { ChoreKind } from "../../../../generated/machines/ChoreKind";
export type { ChoreState } from "../../../../generated/machines/ChoreState";
export type { ChoreCounts } from "../../../../generated/machines/ChoreCounts";
export type { OwnItem } from "../../../../generated/machines/OwnItem";
export type { OwnIoRow } from "../../../../generated/machines/OwnIoRow";

/** 一次 stat 一批、读几份小文件：给 30 秒。 */
const DATA_BUDGET_MS = 30_000;
/** 记一个选择：读—改—写一份小文件，10 秒。 */
const MARK_BUDGET_MS = 10_000;
/** 读那台后端内存里的计量表：10 秒。 */
const IO_BUDGET_MS = 10_000;

/** 「文件与数据」每行写盘那两格怎么填：那台 `own-io` 的行（按 `id` 对上那一行）· 置灰（带原因那一句）。 */
export type IoFill = { rows: readonly OwnIoRow[] } | { grey: string };

/**
 * 问那台后端自家文件写了多少（`own-io`，那台内存里的计量表），交成两格怎么填：读成 ⇒ 那几行；
 * 那台后端没有这条命令（比这一版老）⇒ 置灰带 `data.io.oldBackend`；别的失败 ⇒ 置灰带通道写好的那一句。不抛。
 */
export async function readOwnIo(origin: Machine): Promise<IoFill> {
  try {
    return { rows: (await callTyped(isLocalOrigin(origin) ? LOCAL : origin, "own-io", {}, budgetWithin(IO_BUDGET_MS))).rows };
  } catch (e) {
    return { grey: isOldBackend(e) ? copyText("data.io.oldBackend") : failSaid(copyText("acct.val.unreadable"), e) };
  }
}

/** 记下「待办」里的一个选择（那台后端写它自己的 `~/.cc-monitor/chores.json`）。失败抛一句人话。 */
export async function markChore(origin: Machine, args: ChoresMarkReq): Promise<void> {
  const target = isLocalOrigin(origin) ? LOCAL : origin;
  await callTyped(target, "chores-mark", args, budgetWithin(MARK_BUDGET_MS));
}

/** 问那台（本机带 monitor 那几条事实）。问不到 / 形状不对 ⇒ 抛一句人话。 */
export async function readDataReport(origin: Machine): Promise<DataReport> {
  const local = isLocalOrigin(origin);
  // monitor 那几条事实原样带过去（壳与后端照 cmd-wire 同一份 `FootprintClient` 交、收，多一格就 bad_args）。
  const req = local ? { client: await commands.footprint_client_facts() } : {};
  const report = await callTyped(local ? LOCAL : origin, "data-report", req, budgetWithin(DATA_BUDGET_MS));
  void rememberSeen(origin, "data", report);
  return report;
}

/**
 * 那台上次读成的那一份（本机后端记着的，跨重启还在；后端按回包类型核过）＋ 上次读数那一格（本机后端写好的「采样于 …」）；
 * 没有 / 存档不是这一版 ⇒ `null`。
 */
export async function recallDataReport(origin: Machine): Promise<{ report: DataReport; seen: SeenAt } | null> {
  const seen = await recallSeen(origin, "data");
  if (seen === null) return null;
  if (seen.state === "unreadable") {
    console.warn(`[data] ${origin} 记下的上次值不是这一版，读不懂`);
    return null;
  }
  return { report: seen.value, seen: seen.seen };
}

/**
 * 问本机后端：它照自己的机器表问到各台的 `data-report`（本机那一台带 monitor 那几条事实，别的台经它的连接问那台的常驻）、件数合成一份；
 * 每台读成的那一份记成那台「上次的」。没问到的那台带那一句（`said`）。本机后端问不到 ⇒ 抛一句人话。
 * 期限：各台同时问，一台一次 stat 一批、读几份小文件 ＋ 回程，30 秒。
 */
export async function readChores(): Promise<ChoresMerged> {
  const client: FootprintClient = await commands.footprint_client_facts();
  const got = await callTyped(LOCAL, "chores-merge", { client }, budgetWithin(DATA_BUDGET_MS));
  for (const m of got.machines) if (m.report) void rememberSeen(m.origin, "data", m.report);
  return got;
}
