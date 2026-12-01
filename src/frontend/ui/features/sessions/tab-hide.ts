/**
 * **标签页栏上进 · 出隐藏组那几件**：帧上那一格落到 tab 上 · 右键 / 批量「隐藏」「取消隐藏」交的命令 · 撤销。
 *
 * 隐藏是组的账里 `kind = hidden` 那一组。隐藏不隐藏只照后端那一格（`Tab.hidden`，会话宣告与推帧主题「会话隐藏」带来）：
 * 点了「隐藏」只交本机后端一条（`sessions-batch move`，组记录取组的账里那一份；按台扇出 · 取消固定 · 合那一句都在后端），
 * 照回包出那一条（成了的带撤销：撤销交的那几问也是回包写好的），栏上那一格等推帧来了才挪（界面不先挪、不判、不数）：
 * 画在哪一组 · 排第几照组的账那一份 `bar`（`TabBarPrefs.stamp`）。隐藏组里的会话结束了留着（同普通组）。零 DOM：toast 与命令经宿主（判据换替身）。
 */
import type { Tab } from "./tab-model";
import type { TabStore } from "./tab-store";
import type { TabBarPrefs } from "./tab-bar-prefs";
import { hiddenMove, sameHidden, type SessionHidden } from "./session-hidden";
import { copyText } from "../../copy-table";
import type { SessionsBatchReply } from "../../generated/files/SessionsBatchReply";
import type { SessionsOp } from "../../generated/files/SessionsOp";
import type { SessionItem } from "../../generated/files/SessionItem";

/** 隐藏那几件要宿主做的：交命令 · 出 toast · 重画。 */
export interface TabHideHost {
  /** 交本机后端一批（`sessions-batch`：进 · 出隐藏组 · 撤销那几问），回合好的回包；问不到本机后端 ⇒ 抛。 */
  send(op: SessionsOp, items: readonly SessionItem[]): Promise<SessionsBatchReply>;
  /** 照回包出那一条（`end-confirm.ts::sayReply`）；`undo` 给了 ⇒ 同一条上［撤销］（`Ctrl Z` 同样）。 */
  say(reply: SessionsBatchReply, undo?: { run: () => void; settle: () => void }): void;
  /** 本机后端问不到那一句。 */
  failed(title: string, e: unknown): void;
  refreshTabBar(): void;
}

/** 这里用到的那几样（组的账里隐藏组那一份 · 照 `bar` 归组）。 */
type Prefs = Pick<TabBarPrefs, "hiddenGroup" | "stamp">;

const itemOf = (t: Tab): SessionItem => ({ machine: t.origin, sid: t.sessionId });

/** 本机后端问不到时那一条的标题：一个 ⇒ 点名那一个；几个 ⇒ 那一项。`on` ＝ 交的是不是「隐藏」。 */
function missedTitle(on: boolean, tabs: readonly Tab[]): string {
  if (tabs.length > 1) return on ? copyText("tabBatch.menu.hide", { n: tabs.length }) : copyText("tabBatch.menu.unhide", { n: tabs.length });
  const title = tabs[0].title;
  return on ? copyText("tabBar.hide.failed", { title }) : copyText("tabBar.unhide.failed", { title });
}

export class TabHide {
  constructor(
    private readonly store: TabStore,
    private readonly prefs: Prefs,
    private readonly host: TabHideHost,
  ) {}

  /**
   * 后端那一格到了（宣告 · 推帧）：换上、照最近一份 `bar` 归组，变了才动栏（挪到哪儿等组的账推来的那一份）。回「变没变」。
   */
  land(sid: string, hidden: SessionHidden | null): boolean {
    const tab = this.store.tabs.get(sid);
    if (!tab) return false;
    const was = tab.hidden ?? null;
    if (sameHidden(was, hidden)) return false;
    tab.hidden = hidden;
    this.prefs.stamp(tab);
    this.host.refreshTabBar();
    return true;
  }

  /**
   * 右键 / 批量「隐藏」：交本机后端一条；照回包说（成了的那几个带撤销，撤销交回包写好的那几问；一个都没成 ⇒ 只那一句）。
   * 不弹确认；已经隐藏的不交；组的账还没到（不知道隐藏组）⇒ 不交。
   */
  hide(sids: readonly string[]): void {
    const group = this.prefs.hiddenGroup();
    const tabs = sids.map((s) => this.store.tabs.get(s)).filter((t): t is Tab => t !== undefined && (t.hidden ?? null) === null);
    if (tabs.length === 0 || group === null) return;
    void this.host.send(hiddenMove(group, true), tabs.map(itemOf)).then(
      (reply) => {
        if (reply.undo.length === 0) {
          this.host.say(reply);
          return;
        }
        const undo = {
          // 撤销回到隐藏之前：后端照各自改之前那一格分好的那几问（连固定），原样交回。
          run: () => void Promise.all(reply.undo.map((q) => this.host.send(q.op, q.items))).then((rs) => rs.filter((r) => r.failed).forEach((r) => this.host.say(r)), (e: unknown) => this.host.failed(missedTitle(false, tabs), e)),
          settle: () => {},
        };
        this.host.say(reply, undo);
      },
      (e: unknown) => {
        this.host.failed(missedTitle(true, tabs), e);
      },
    );
  }

  /**
   * 隐藏组里的 · 批量「取消隐藏」：交出隐藏组（写哪一格后端定）。推帧到了才挪；
   * 都成了不另出声，有没成的照回包说。
   */
  unhide(sids: readonly string[]): void {
    const group = this.prefs.hiddenGroup();
    const tabs = sids.map((s) => this.store.tabs.get(s)).filter((t): t is Tab => t !== undefined && (t.hidden ?? null) !== null);
    if (tabs.length === 0 || group === null) return;
    void this.host.send(hiddenMove(group, false), tabs.map(itemOf)).then(
      (reply) => {
        if (reply.failed) this.host.say(reply);
      },
      (e: unknown) => this.host.failed(missedTitle(false, tabs), e),
    );
  }
}
