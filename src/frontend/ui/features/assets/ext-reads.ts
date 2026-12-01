/**
 * 设置「扩展」页的几问，**全走通道**：
 *
 * | 做什么 | 问哪台 | 命令 |
 * |---|---|---|
 * | 那张表（条目 × 机器：每格的点、那台上的各处、「装到…」能装到哪几处；表里有 MCP 行 ⇒ 各台那一格 `mcp`：本机后端问到那台的 `mcp-read`） | 本机后端 | `ext-list` |
 * | 装到一台之前那张确认卡 / 装 | 本机后端（枢纽，向来源取、交被写那台写） | `ext-hub-preview` / `ext-hub-apply` |
 * | 从一台的某一处卸之前那张卡 / 卸 | 被卸的那一台 | `ext-uninstall-preview` / `ext-uninstall-apply` |
 * | 写 / 改 / 清一个条目的备注 | 本机后端（记进它的目录，随目录同步） | `ext-note-set` |
 *
 * 判定全在后端。几问都是 typed（`callTyped`：入参 · 回包的类型从后端生成，回包形状由握手指纹核过；线上形状由金样
 * `tests/__fixtures__/ext-flow.golden.json` · `mcp-read.golden.json` 钉），不比较、不推断。
 */
import type { Budget } from "../../../../comms/inward/chan";
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import { LOCAL, type Machine } from "../../ipc/origin";
import type { ExtBring } from "../../generated/assets/ExtBring";
import type { ExtKnown } from "../../generated/assets/ExtKnown";
import type { ExtCard } from "../../generated/assets/ExtCard";
import type { ExtCell } from "../../generated/assets/ExtCell";
import type { ExtDone } from "../../generated/assets/ExtDone";
import type { ExtKind } from "../../generated/assets/ExtKind";
import type { ExtList } from "../../generated/assets/ExtList";
import type { ExtLoc } from "../../generated/assets/ExtLoc";
import type { ExtMachine } from "../../generated/assets/ExtMachine";
import type { ExtPlace } from "../../generated/assets/ExtPlace";
import type { ExtRow } from "../../generated/assets/ExtRow";
import type { ExtScope } from "../../generated/assets/ExtScope";
import type { ExtSlot } from "../../generated/assets/ExtSlot";
import type { ExtTokens } from "../../generated/assets/ExtTokens";
import type { HubApplied } from "../../generated/assets/HubApplied";
import type { HubPreview } from "../../generated/assets/HubPreview";
import type { McpReadEntry } from "../../generated/assets/McpReadEntry";
import type { McpReadReply } from "../../generated/assets/McpReadReply";
import type { ExtTarget } from "../../generated/assets/ExtTarget";
import type { ExtUninstallCard } from "../../generated/assets/ExtUninstallCard";

export type { ExtBring, ExtKnown, ExtCard, ExtCell, ExtDone, ExtKind, ExtList, ExtLoc, ExtMachine, ExtPlace, ExtRow, ExtScope, ExtSlot, ExtTarget, ExtUninstallCard };

/** 读一趟：表在本机后端，远端慢时同步那一趟另走（`assets-sync-reads.ts`）。 */
const LIST_BUDGET_MS = 30_000;
/** 装 / 卸：远端那一跳要拨号、读写几个文件，给 120 秒。 */
const WRITE_BUDGET_MS = 120_000;

/** 那张表。`visit` = 这一问算「来看了一次」（页面每次变可见时的第一问）。 */
export function extList(visit: boolean): Promise<ExtList> {
  return askTyped((budget) => callTyped(LOCAL, "ext-list", { visit }, budget), LIST_BUDGET_MS);
}

/** 「装到 N 台」那一张卡（本机后端当枢纽，向各台问完并好）：落点交集 · 共用的那一处 · 并好的要填格 · 各台的卡（那台没拼成 ⇒ `card` 为 `null`、`error` 是那台说的那一句）。 */
export type ExtManyCard = HubPreview;

/** 各台各自结局。 */
export type ExtManyDone = HubApplied;

/** typed 那一对：入参 · 回包的类型从后端生成，形状由握手指纹核过；没成 ⇒ 原样抛（写的结局归统一写口 `ipc/write.ts` 判）。 */
function askTyped<T>(go: (budget: Budget) => Promise<T>, ms: number): Promise<T> {
  return go(budgetWithin(ms));
}

/** 装 · 卸问的是哪一个条目：种类 · 名字 ＋ 行上的家（`agent`；默认那一家那一行没有它）＋ 行上的来源（同名插件几个来源各一行）。 */
export type ExtWhich = Pick<ExtRow, "kind" | "name" | "agent" | "source">;

/** 入参里那一格家：行上有才带（默认那一家那一行发出去与只有一家时逐字相同）。 */
function familyOf(agent: string | undefined): { agent?: string } {
  return agent === undefined ? {} : { agent };
}

/** 入参里那一格来源键：行上有才带（没有来源 · 来源不明的那几行发出去与没有这一格时逐字相同）。 */
function sourceOf(r: ExtWhich): { source?: string } {
  const key = r.source?.key;
  return key === undefined ? {} : { source: key };
}

/** 「装到 N 台」那一张卡：勾上的几台（`null` = 本机后端自己）＋ 用户选的那一处（没选 ⇒ 后端建议）。 */
export function extHubPreview(r: ExtWhich, to: (string | null)[], place: ExtLoc | null): Promise<ExtManyCard> {
  const args = { kind: r.kind, name: r.name, ...familyOf(r.agent), ...sourceOf(r), to, place };
  return askTyped((budget) => callTyped(LOCAL, "ext-hub-preview", args, budget), WRITE_BUDGET_MS);
}

/** 装到那几台：卡上那一处 ＋ 各台卡上的记号原样交回；`fill` 只填一次。 */
export function extHubApply(r: ExtWhich, card: ExtManyCard, fill: Record<string, Record<string, string>>): Promise<ExtManyDone> {
  const tokens: Record<string, ExtTokens> = {};
  for (const m of card.machines) if (m.card) tokens[m.to ?? ""] = m.card.tokens;
  const to = card.machines.map((m) => m.to);
  const args = { kind: r.kind, name: r.name, ...familyOf(r.agent), ...sourceOf(r), to, place: card.place, tokens, fill };
  return askTyped((budget) => callTyped(LOCAL, "ext-hub-apply", args, budget), WRITE_BUDGET_MS);
}

/** 卸之前那张卡（问被卸的那一台）。 */
export function extUninstallPreview(on: Machine, r: ExtWhich, at: ExtLoc): Promise<ExtUninstallCard> {
  const args = { kind: r.kind, name: r.name, ...familyOf(r.agent), ...sourceOf(r), at };
  return askTyped((budget) => callTyped(on, "ext-uninstall-preview", args, budget), WRITE_BUDGET_MS);
}

/** 卸：同一行（种类 · 名字 · 家 · 来源）＋ 卡上的记号原样交回。 */
export function extUninstallApply(on: Machine, r: ExtWhich, card: ExtUninstallCard, at: ExtLoc): Promise<ExtDone> {
  const args = { kind: r.kind, name: r.name, ...familyOf(r.agent), ...sourceOf(r), at, token: card.token };
  return askTyped((budget) => callTyped(on, "ext-uninstall-apply", args, budget), WRITE_BUDGET_MS);
}

/** 写 / 改 / 清（空串）一行的备注（记进本机后端的目录，随目录同步到别的后端；照行上的家与来源）：回现在生效的那一份（清掉了 ⇒ `null`）。 */
export async function extNoteSet(r: ExtWhich, text: string): Promise<string | null> {
  const args = { kind: r.kind, name: r.name, ...familyOf(r.agent), ...sourceOf(r), text };
  const got = await askTyped((budget) => callTyped(LOCAL, "ext-note-set", args, budget), LIST_BUDGET_MS);
  return got.note;
}

/** `ext-list` 回包里一台那一格 `mcp` 的一条（那台 `mcp-read` 的成品；金样 `tests/__fixtures__/mcp-read.golden.json` 钉线上形）。`mark` = 小标画哪一种（后端定）。 */
export type McpEntry = McpReadEntry;

/**
 * 一台那一格 `mcp`：本机后端只转交（那一层不读它，类型上是 `unknown`），线上形就是那台 `mcp-read` 的回包 ⇒ 照那个生成类型收。
 * 没问到 ⇒ `null`。
 */
export function mcpOf(m: ExtMachine): McpReadReply | null {
  return (m.mcp ?? null) as McpReadReply | null;
}
