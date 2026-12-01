/**
 * **组的账**：组是后端的数据（`history/groups.rs`），是跨机器的集合——没有哪一台是它的主人，跟着组员走：
 * 每台只存自己有组员的那一片（名字带「几时起的」抄进每一片），组员与固定是会话注解（住会话那一台）。
 *
 * - 读：只问本机后端 `groups-read {}`，它照自己的机器表问到各台、合一次（名字 · 组员 · 组头计数 · 哪台上次所知全在后端），这里只交出合好的那一份。
 * - 写：建组只向本机要一个 id（不写盘，回整份记录）· 进出组交本机 `sessions-batch move`（带那一组的记录，后端问组员那一台、进组时抄进那一片）·
 *   改名 · 解散交本机 `groups-write`、只带组 id（本机问各台、发给有这组的那几片，回没送到的那几台；解散另回撤销那几问，[`replay`] 原样交回）·
 *   栏上拖动 · 关掉 · 嵌套交本机 `groups-write`（`bar_move` · `dismiss` · `nest`：只交意图，落点算术与按台下都在后端）·
 *   固定问会话那一台的 `history-annotate`。
 *   写完不改这里的那一份：那台推 `changed {groups}`，再问一次（[`GroupBook.poke`]）。
 * - 什么时候问：起来 · 那台接上 · 机器表加了台 · 那台推 `changed {groups}`（连着来的合成一问）。读失败 ⇒ 留着上一份。
 */
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import { LOCAL, type Machine } from "../../ipc/origin";
import type { TypedCommands } from "../../generated/TypedCommands";
import type { GroupsRead } from "../../generated/sessions/GroupsRead";
import type { GroupsWritten } from "../../generated/sessions/GroupsWritten";
import type { HereGroup } from "../../generated/sessions/HereGroup";
import type { SessionsBatchReq } from "../../generated/files/SessionsBatchReq";
import type { SessionItem } from "../../generated/files/SessionItem";
import type { BarTo } from "../../generated/sessions/BarTo";
import type { BarWhat } from "../../generated/sessions/BarWhat";
import type { GroupMissed } from "../../generated/sessions/GroupMissed";
import type { GroupsWriteReq } from "../../generated/sessions/GroupsWriteReq";

/** 没写成 · 说不清的那几台各一句（后端写好的那台那一句：点那台的名字，说不清的自带「结果未知」）。 */
const missedSaid = (missed: readonly GroupMissed[]): string => missed.map((m) => `${m.origin} (${m.why})`).join(", ");

/** 本机后端问到各台再合：等这么久（同「需手动」那一问）。 */
const READ_BUDGET_MS = 20_000;
/** 写一份小文件（会话那台的注解 · 那一片的组）：等这么久（同注解那几问）。 */
const WRITE_BUDGET_MS = 10_000;
/** 推送连着来时合成一次重问。 */
const POKE_MS = 300;

type GroupCmd = "groups-read" | "groups-write" | "history-annotate" | "sessions-batch";

/** 问一台一条组那几条命令（生产 ＝ `callTyped`；判据换成替身）。 */
export type GroupCall = <K extends GroupCmd>(origin: Machine, cmd: K, req: TypedCommands[K]["req"]) => Promise<TypedCommands[K]["reply"]>;

const callGroups: GroupCall = (async (origin: Machine, cmd: GroupCmd, req: unknown) => {
  // 每条命令名照字面写（交通道的那一处认得出说的是哪条）。
  switch (cmd) {
    case "groups-read":
      return callTyped(origin, "groups-read", req as TypedCommands["groups-read"]["req"], budgetWithin(READ_BUDGET_MS));
    case "groups-write":
      // 改名 · 解散：本机先问各台再发给有这组的那几片，同读那一问等那么久。
      return callTyped(origin, "groups-write", req as TypedCommands["groups-write"]["req"], budgetWithin(READ_BUDGET_MS));
    case "history-annotate":
      return callTyped(origin, "history-annotate", req as TypedCommands["history-annotate"]["req"], budgetWithin(WRITE_BUDGET_MS));
    case "sessions-batch":
      return callTyped(origin, "sessions-batch", req as TypedCommands["sessions-batch"]["req"], budgetWithin(WRITE_BUDGET_MS));
  }
}) as GroupCall;

export class GroupBook {
  private readonly listeners = new Set<() => void>();
  private timer: ReturnType<typeof setTimeout> | null = null;
  private seq = 0;
  private last: GroupsRead | null = null;

  constructor(
    private readonly call: GroupCall = callGroups,
    private readonly pokeMs: number = POKE_MS,
  ) {}

  /** 合好的最近一份（还没读到过 ⇒ `null`）。 */
  read(): GroupsRead | null {
    return this.last;
  }

  /** 读回来一份新的 ⇒ 叫一声。回退订。 */
  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  /** 再问一次（起来 · 机器表变了 · 写没交成之后回到真相）。 */
  again(): Promise<void> {
    return this.ask();
  }

  /** 哪台的组那一片变了（推 `changed {groups}` · 这里刚写过）：连着来的合成一问。 */
  poke(): void {
    if (this.timer !== null) return;
    // 调度：合批 —— 那台连着推来的几帧 `changed {groups}` 合成一问
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.ask();
    }, this.pokeMs);
  }

  /** 给这几条起一个新组：本机起 id 与时刻、照合好的那一份起名（后端那一处），不写盘；回的那一份随组员的 [`move`] 抄进它那一台。 */
  async makeFor(items: readonly SessionItem[]): Promise<HereGroup> {
    const r = await this.call(LOCAL, "groups-write", { op: "make_for", items: [...items] });
    if (r.is !== "made") throw new Error(`groups-write make_for replied ${r.is}`);
    return { id: r.id, name: r.name, made: r.made, named: r.named };
  }

  /** 进出组（交本机后端 `sessions-batch move`，它问组员那一台）：出 `leave` 那一组、进 `join` 那一组（带整份记录）。没成 ⇒ 抛那一句。 */
  async move(origin: Machine, sid: string, join: HereGroup | null, leave: string | null): Promise<void> {
    const r = await this.call(LOCAL, "sessions-batch", { op: { move: { join, leave } }, items: [{ machine: origin, sid }] });
    this.poke();
    if (r.failed) throw new Error(r.said);
  }

  /** 改名：交本机，它问各台、发给有这组的那几片；有没写成或说不清的 ⇒ 抛出，照那几台各自那一句。 */
  async rename(id: string, name: string): Promise<void> {
    this.sent(await this.call(LOCAL, "groups-write", { op: "rename", id, name }));
  }

  /** 解散：交本机，它问各台、发给有这组的那几片（各片摘掉那一组，会话一条不动）；有没写成或说不清的 ⇒ 抛出，照那几台各自那一句。回撤销那几问（后端分好的）。 */
  async dissolve(id: string): Promise<SessionsBatchReq[]> {
    return this.sent(await this.call(LOCAL, "groups-write", { op: "dissolve", id }));
  }

  /** 撤销：后端给的那几问原样交回本机 `sessions-batch`（用原记录进回去，同一个 id）。有没成的 ⇒ 抛那一句。 */
  async replay(undo: readonly SessionsBatchReq[]): Promise<void> {
    const got = await Promise.all(undo.map((q) => this.call(LOCAL, "sessions-batch", q)));
    this.poke();
    const bad = got.find((r) => r.failed);
    if (bad) throw new Error(bad.said);
  }

  /**
   * 栏上拖动（交本机 `groups-write bar_move`：本机照合好的栏算各条要写的那一笔、按台下）：只交意图，回起的新组（没起 ⇒ `null`）。
   * 有没送到的台 ⇒ 抛那几台（后端已记欠、回头补发）。拖不成（后端 `bad_args`）⇒ 抛那一句。
   */
  async barMove(what: BarWhat, to: BarTo): Promise<HereGroup | null> {
    const r = await this.call(LOCAL, "groups-write", { op: "bar_move", what, to });
    this.poke();
    if (r.is !== "placed") throw new Error(`groups-write replied ${r.is}`);
    if (r.missed.length > 0) throw new Error(missedSaid(r.missed));
    return r.made ?? null;
  }

  /** 关掉（交本机 `groups-write dismiss`，按台下：记关掉那一刻 · 取消固定 · 摘 rank）。有没送到的台 ⇒ 抛那几台。 */
  async dismiss(items: readonly SessionItem[]): Promise<void> {
    const r = await this.call(LOCAL, "groups-write", { op: "dismiss", items: [...items] });
    this.poke();
    if (r.is !== "placed") throw new Error(`groups-write replied ${r.is}`);
    if (r.missed.length > 0) throw new Error(missedSaid(r.missed));
  }

  /** 嵌进另一组 · 移到顶层（`into` 缺）：交本机，它发给有这组的那几片。回撤销要再交回本机 `groups-write` 的那几问；有没送到的台 ⇒ 抛。 */
  async nest(id: string, into: string | null): Promise<GroupsWriteReq[]> {
    const r = await this.call(LOCAL, "groups-write", into === null ? { op: "nest", id } : { op: "nest", id, into });
    this.sent(r);
    return r.is === "sent" ? (r.regroup ?? []) : [];
  }

  /** 撤销嵌套：后端给的那几问原样交回本机 `groups-write`。 */
  async regroup(reqs: readonly GroupsWriteReq[]): Promise<void> {
    for (const q of reqs) this.sent(await this.call(LOCAL, "groups-write", q));
  }

  /** 固定 · 取消固定（问会话那一台的注解）。 */
  async pin(origin: Machine, sid: string, pinned: boolean): Promise<void> {
    await this.call(origin, "history-annotate", { sid, patch: { pinned } });
    this.poke();
  }

  private sent(r: GroupsWritten): SessionsBatchReq[] {
    this.poke();
    if (r.is !== "sent") throw new Error(`groups-write replied ${r.is}`);
    // 没写成 · 说不清各一句（后端写好的那台那一句：点那台的名字，说不清的自带「结果未知」）：两样后端都已记欠、回头补发；照摆，不说成没送到。
    if (r.missed.length > 0) throw new Error(missedSaid(r.missed));
    return r.undo;
  }

  private async ask(): Promise<void> {
    const n = ++this.seq;
    let got: GroupsRead;
    try {
      got = await this.call(LOCAL, "groups-read", {});
    } catch (e) {
      console.warn("[组] 本机没答 groups-read（留着上一份）：", e);
      return;
    }
    if (n !== this.seq) return;
    this.last = got;
    for (const fn of this.listeners) fn();
  }
}
