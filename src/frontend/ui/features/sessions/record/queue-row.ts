/**
 * **输入框上方那一排输入队**：会话那台那份名单 ＋ 这一端还没回执的那几句，每条一行：那一句此刻的样子 · 那一句开头 ·［撤回］。
 * 不写第几（先后就是上下顺序）、不写哪一端。名单那几条的那一句是会话那台写好的（`said`）；待发那几句的那一句由宿主交来
 * （本机后端那张待发桌子的成品行：那一句 · 淡着 · 错误色同名单里没送进会话那一条，都是它写好的）。这里不各自记、不按线上值挑字。
 * 只摆撤得回的：名单里已送进（`handed`）的那几条撤不回，不进这一排，只在消息流末尾那一串（`pending-tail.ts`）。名单与待发并成一串只在 [queueLines]，
 * 末尾那一串照同一串画。
 * 最多露三行、多的框里滚（排版，不数条数）。那台离线 ⇒ 照手上那一份画、淡着，排头单独一行「名单为上次所知」（是哪台、为什么看机器条）。
 */
import { copyText } from "../../../copy-table";
import { firstLineOf } from "../../../format";
import { el } from "../../../kit/el";
import { button } from "../../../kit/button";
import type { QueueItem } from "../../../generated/sessions/QueueItem";
import type { QueueList } from "../../../generated/sessions/QueueList";
import s from "./queue-row.module.css";

export interface QueueRowHost {
  /** 撤名单里那一条（照编号请会话那台撤；`recall` 是撤成了回到输入框的字，编辑已发的那一句没有：它的字留在编辑框）。 */
  cancel(id: string, recall: string | null): void;
  /** 撤这一端还没回执的那一句（交那一句的编号）。 */
  withdraw(id: string): void;
}

/** 待发里的一行：编号 · 那一句 · 此刻那一句样子（宿主写好的）· 交了没回执（淡着）· 那台拒了（错误色）。 */
export interface PendingLine {
  id: string;
  text: string;
  said: string;
  held: boolean;
  refused: boolean;
  /** 给不给［撤回］（待发成品那一行写好的；不在 ⇒ 给）。 */
  withdrawable?: boolean;
}

/**
 * 名单与待发并成的一串里的一条：编号 · 那一句 · 此刻那一句样子 · 哪一态（名单那几条照 `state`；待发：在飞 `sending` · 没回执 `held` · 拒了同没送进会话 `undelivered`）·
 * 撤它问谁（名单那一条请那台撤，`recall` 是撤成了回框的字，编辑已发的那一句没有；待发那一句交待发去撤）。
 */
export interface QueueLine {
  id: string;
  text: string;
  said: string;
  /** 名单那几条照线上的 `state`；待发那几条是本端的：在飞 `sending` · 交了没回执 `held`（线上的队不再有这一态）。 */
  at: QueueItem["state"] | "sending" | "held";
  /** `null` ⇒ 此刻撤不了（待发成品说不给［撤回］）。 */
  undo: { of: "queue"; recall: string | null } | { of: "pending" } | null;
}

/** 名单（照先后在前）＋ 名单里还没有的待发：那一排与消息流末尾那一串都照这一串画。名单还没读到 ⇒ `null`。 */
export function queueLines(list: QueueList | null, pending: readonly PendingLine[]): QueueLine[] {
  const items: readonly QueueItem[] = list?.items ?? [];
  const out: QueueLine[] = items.map((it) => ({
    id: it.id,
    text: it.text,
    said: it.said,
    at: it.state,
    undo: { of: "queue", recall: it.rewind === undefined ? it.text : null },
  }));
  // 回执还没到、名单里已经有了的那一句只画一遍（照名单）。
  for (const o of pending) {
    if (items.some((it) => it.id === o.id)) continue;
    out.push({ id: o.id, text: o.text, said: o.said, at: o.refused ? "undelivered" : o.held ? "held" : "sending", undo: o.withdrawable === false ? null : { of: "pending" } });
  }
  return out;
}

/** 一句开头最多几个字。 */
const HEAD_CHARS = 60;

export class QueueRow {
  /** 那一排（没有一条 ⇒ 收起）。 */
  readonly el: HTMLElement;
  /** 每条一行的那一框（限高、框里滚）。 */
  private readonly lines: HTMLElement;

  constructor(private readonly host: QueueRowHost) {
    this.el = el("div");
    this.el.className = s.queueRow;
    this.el.dataset.role = "queue-row";
    this.el.hidden = true;
    this.lines = el("div");
    this.lines.className = s.queueLines;
    this.lines.dataset.role = "queue-lines";
  }

  /** 照此刻的名单与待发重画（名单还没读到 ⇒ `null`）。`stale` ＝ 那台此刻离线：那一排淡着、排头一行说名单是上次所知。 */
  paint(list: QueueList | null, pending: readonly PendingLine[], stale: boolean): void {
    const lines: HTMLElement[] = [];
    for (const l of queueLines(list, pending)) {
      // 已送进的撤不回：只在消息流末尾那一串。
      if (l.at === "handed") continue;
      const undo = l.undo;
      lines.push(this.line(l.said, l.text, l.at, undo === null ? null : () => (undo.of === "queue" ? this.host.cancel(l.id, undo.recall) : this.host.withdraw(l.id))));
    }
    this.lines.replaceChildren(...lines);
    if (stale && lines.length > 0) {
      const head = el("div", "", copyText("terminal.queue.stale"));
      head.className = s.queueHead;
      head.dataset.role = "queue-head";
      this.el.replaceChildren(head, this.lines);
      this.el.dataset.stale = "true";
    } else {
      this.el.replaceChildren(this.lines);
      delete this.el.dataset.stale;
    }
    this.el.hidden = lines.length === 0;
  }

  private line(said: string, text: string, at: string, cancel: (() => void) | null): HTMLElement {
    const line = el("div");
    line.className = s.queueLine;
    line.dataset.role = "queue-line";
    line.dataset.state = at;
    const st = el("span", "", said);
    st.className = s.queueState;
    const head = el("span", "", firstLineOf(text, HEAD_CHARS).line);
    head.className = s.queueText;
    head.title = text;
    const revert = button({ label: copyText("kit.act.revert"), kind: "ghost", size: "compact", onClick: () => cancel?.() });
    // 撤不了（成品说的）⇒ 那一行不挂［撤回］。
    line.append(st, head, ...(cancel === null ? [] : [revert]));
    return line;
  }
}
