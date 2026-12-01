/**
 * **消息流末尾的待发气泡**：说出去、记录里那一条还没到的每一句，在流尾巴上待发那一块（`MessageStream.pendingElement`，活卡之后）
 * 一条淡色的「我」气泡（靠右，字照原文、不排 Markdown）＋ 底下一行小字（那一刻的样子）。
 * 画的是输入框交来的同一串（`queue-row.ts::queueLines`：名单全部各态 ＋ 名单里还没有的待发），字照那一串的 `said`，这里不挑字、不判。
 * 名单 `sent` 交了它的编号（记录里那一条到了）⇒ 那一串里没了它，这一条收掉、定稿那一张接上。气泡上不放按钮：撤在输入框上方那一排。
 */
import { el } from "../../../kit/el";
import type { QueueLine } from "./queue-row";
import s from "./pending-tail.module.css";

/** 照那一串重画那一块（空串 ⇒ 空着）。 */
export function paintPendingTail(host: HTMLElement, lines: readonly QueueLine[]): void {
  host.className = s.tail;
  host.dataset.role = "pending-tail";
  host.replaceChildren(
    ...lines.map((l) => {
      const said = el("div", s.said);
      said.dataset.role = "pending-said";
      // 只带附件没字 ⇒ 不画空气泡，只画小字。
      if (l.text !== "") {
        const bubble = el("div", s.bubble, l.text);
        bubble.dataset.role = "pending-said-text";
        said.append(bubble);
      }
      const state = el("div", s.state, l.said);
      state.dataset.role = "pending-said-state";
      state.dataset.state = l.at;
      said.append(state);
      return said;
    }),
  );
}
