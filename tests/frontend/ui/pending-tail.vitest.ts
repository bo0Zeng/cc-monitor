/**
 * 消息流末尾的待发气泡（`pending-tail.ts`）：说出去、记录里那一条还没到的每一句，一条淡色的「我」气泡 ＋ 底下一行小字（那一刻的样子）。
 * 画的是输入框交来的同一串（`queue-row.ts::queueLines`：名单全部各态 ＋ 名单里还没有的待发），字照那一串的 `said`，这里不挑字。
 */
import { describe, expect, it } from "vitest";

import { paintPendingTail } from "../../../src/frontend/ui/features/sessions/record/pending-tail";
import { QueueRow, queueLines, type PendingLine } from "../../../src/frontend/ui/features/sessions/record/queue-row";
import type { QueueItem } from "../../../src/frontend/ui/generated/sessions/QueueItem";
import type { QueueList } from "../../../src/frontend/ui/generated/sessions/QueueList";

type Item = Omit<QueueItem, "state"> & { state: QueueItem["state"] | "handed" };
const item = (n: number, state: Item["state"], text = `text ${n}`): QueueItem =>
  ({ seq: n, id: `q-${n}`, end: "monitor", text, state, said: `said-${n}` }) as Item as QueueItem;
const list = (items: QueueItem[], sent: string[] = []): QueueList => ({ items, sent });
const flying = (id: string, text: string): PendingLine => ({ id, text, said: "confirming", held: false, refused: false });

const bubbles = (host: HTMLElement): HTMLElement[] => Array.from(host.querySelectorAll<HTMLElement>('[data-role="pending-said"]'));
const textOf = (b: HTMLElement): string | null => b.querySelector('[data-role="pending-said-text"]')?.textContent ?? null;
const stateOf = (b: HTMLElement): HTMLElement => b.querySelector<HTMLElement>('[data-role="pending-said-state"]')!;

describe("消息流末尾的待发气泡", () => {
  it("★ 名单两条（排着 · 已送进）＋ 一句在飞的待发 ⇒ 三个气泡照先后，小字各是交来的那一句", () => {
    const host = document.createElement("div");
    paintPendingTail(host, queueLines(list([item(1, "queued"), item(2, "handed")]), [flying("p-1", "mine")]));
    const bs = bubbles(host);
    expect(bs.map((b) => [textOf(b), stateOf(b).textContent])).toEqual([
      ["text 1", "said-1"],
      ["text 2", "said-2"],
      ["mine", "confirming"],
    ]);
  });

  it("★ 已送进那一条在气泡里、不在输入框上方那一排（撤不回）", () => {
    const l = list([item(1, "queued"), item(2, "handed")]);
    const row = new QueueRow({ cancel: () => {}, withdraw: () => {} });
    row.paint(l, [], false);
    const rowTexts = Array.from(row.el.querySelectorAll('[data-role="queue-line"] > span:nth-child(2)')).map((s) => s.textContent);
    expect(rowTexts).toEqual(["text 1"]);
    const host = document.createElement("div");
    paintPendingTail(host, queueLines(l, []));
    expect(bubbles(host).map(textOf)).toEqual(["text 1", "text 2"]);
  });

  it("待发里名单已有的那一句只画一遍；交来的那一串没了它 ⇒ 气泡没了（sent 交了它那条路在 composer 判据里走）", () => {
    const host = document.createElement("div");
    paintPendingTail(host, queueLines(list([item(1, "handed", "same")]), [flying("q-1", "same")]));
    expect(bubbles(host)).toHaveLength(1);
    paintPendingTail(host, queueLines(list([], ["q-1"]), []));
    expect(bubbles(host)).toHaveLength(0);
  });

  it("★ 待发那台拒了 · 名单 undelivered ⇒ 小字是错误那一态；别的不是", () => {
    const host = document.createElement("div");
    paintPendingTail(host, queueLines(list([item(1, "undelivered"), item(2, "queued")]), [{ id: "p-1", text: "no", said: "full", held: false, refused: true }]));
    expect(bubbles(host).map((b) => stateOf(b).dataset.state)).toEqual(["undelivered", "queued", "undelivered"]);
  });

  it("只带附件没字 ⇒ 只画小字；交来空串 ⇒ 那一块空着", () => {
    const host = document.createElement("div");
    paintPendingTail(host, queueLines(list([item(1, "queued", "")]), []));
    const [b] = bubbles(host);
    expect(textOf(b!)).toBeNull();
    expect(stateOf(b!).textContent).toBe("said-1");
    paintPendingTail(host, []);
    expect(host.childNodes).toHaveLength(0);
  });

  it("字照原文、不排 Markdown", () => {
    const host = document.createElement("div");
    paintPendingTail(host, queueLines(null, [flying("p-1", "**粗** `code`\n第二行")]));
    const t = host.querySelector('[data-role="pending-said-text"]')!;
    expect(t.textContent).toBe("**粗** `code`\n第二行");
    expect(t.querySelector("strong, code")).toBeNull();
  });
});
