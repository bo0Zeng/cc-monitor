/**
 * 设置窗「轮换」栏最上面两件：「本机用」一行（[`planRow`]，交 `rotation-plan`）与池子卡（`rotation-view {pool}` 的 `pool`）：这台这一家此刻怎么分 —— 每号一行：号牌 · 上面哪几条会话 ·
 * 照这样用到几点满 · 几点重置。两格的字（「17:40 满」「此刻满」「推演内不满」；钟面 ·「说不清」）都是后端写好的，这里只摆、不判缺。
 * 这台不轮换（回包没有行）⇒ 不画。随推送重读，整栏经 kit `morph` 换（按着的不摘）。
 * 判据：`tests/frontend/ui/rot-mount.vitest.ts`（池子卡 ·「本机用」那两条）。
 */
import { copyText } from "../../../copy-table";
import type { Machine } from "../../../ipc/origin";
import { el } from "../../../kit/el";
import { select } from "../../../kit/select";
import { avatar } from "./rot-board";
import type { RotationStrategiesReply } from "../../../generated/accounts/RotationStrategiesReply";
import type { RotationViewReply } from "../../../generated/accounts/RotationViewReply";
import s from "./rot-board.module.css";

/** 池子卡；回包没有行 ⇒ `null`。 */
export function poolCard(pool: RotationViewReply, origin: Machine): HTMLElement | null {
  if (pool.pool === undefined || pool.pool.length === 0) return null;
  const card = el("div", s.rotPool);
  card.dataset.rotPool = "";
  const head = el("div", s.rotPoolHead);
  head.append(el("span", s.rotPoolTitle, copyText("rot.pool.title")), el("span", s.rotPoolNow, pool.title ?? ""), el("span", s.rotSpacer), el("span", s.rotPoolNow, pool.nowText));
  card.appendChild(head);
  const table = el("table", s.rotPoolTable);
  const hr = el("tr");
  hr.append(el("th", "", copyText("rot.pool.hAccount")), el("th", "", copyText("rot.pool.hOn")), el("th", "", copyText("rot.pool.hFull")), el("th", "", copyText("rot.pool.hReset")));
  table.appendChild(el("thead")).appendChild(hr);
  const body = el("tbody");
  for (const r of pool.pool) {
    const tr = el("tr");
    tr.dataset.rotPoolRow = r.account;
    const plate = el("td");
    plate.appendChild(avatar(pool, r.account, origin));
    const on = el("span", s.rotPoolOn);
    for (const m of r.sessions) on.appendChild(el("span", s.rotPoolChip, m.title));
    const onCell = el("td");
    onCell.appendChild(on);
    tr.append(plate, onCell, el("td", s.rotPoolNum, r.fullAt), el("td", s.rotPoolNum, r.resetsAt));
    body.appendChild(tr);
  }
  table.appendChild(body);
  card.appendChild(table);
  return card;
}

/** 「本机用」一行：这台跑哪份（不轮换 ＋ 策略目录里每一份；值 ＝ 目录回包里 `plan` 那一份）。选了交 `rotation-plan`。 */
export function planRow(list: RotationStrategiesReply | null, plan: (id: string | null) => void): HTMLElement {
  const row = el("div", s.rotTop);
  row.dataset.rotPlan = "";
  row.appendChild(el("span", s.rotPlanLabel, copyText("rot.plan.label")));
  const sel = select({
    label: copyText("rot.plan.label"),
    menuWidth: 340,
    options: [
      { value: "", label: copyText("rot.none.label") },
      ...(list?.strategies ?? []).map((st) => ({
        value: st.id,
        label: st.id,
        detail: st.summary,
      })),
    ],
    value: list?.plan ?? "",
    onChange: (v) => plan(v === "" ? null : v),
  });
  sel.el.classList.add(s.rotPick);
  row.appendChild(sel.el);
  return row;
}
