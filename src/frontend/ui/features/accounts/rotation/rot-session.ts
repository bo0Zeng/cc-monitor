/**
 * 会话账号面板中间那一块（目标 `{sid}`）：提示（后端那几条）→「轮换」一行（kit 下拉三选一：不轮换 · 本机池 · 自己一份；轮换着 ⇒ 分到的号，
 * 不轮换 ⇒ 只用的那个号）→ 理由一行（`seat.why`，后端照文案表写好的一句）→ 同池一行（`seat.mates`：别的几条各在哪个号，点会话名跳过去）→
 * 「号的先后」里折着顺序（`rot-order.ts`）。停发 ⇒ 那一格旁写 `seat.hold`。下拉的选项与字都照回包 `join`，界面只摆。
 * 改策略的设置 · 说明只在设置页一处：这里没有编辑策略 · 说明。
 *
 * - 只照 store 里这条会话那一格（`sessionRotation`，`acct-center` 问 `rotation-view {sid}` 放的）画：还没有 ⇒ 读取中；重读也经 `acct-center`（同一条在飞至多一问）。
 *   手势翻成命令（`rotation-join` · `rotation-temp` · `rotation-use-now`），成了重读。
 * - 推送来了取数那一处重问、这里照 store 那一格重画：手上按着一格 · 弹层开着时 kit `morph` 等放开再换；拖着一行 · 等回包时顺序那块先不画（`rot-order.ts`），交成一次挪动 ⇒ 静止了再读。读不出 ⇒ 红条 ＋［重试］，上次所知的淡掉、不拿起。
 * 判据：`tests/frontend/ui/rot-session.vitest.ts`。
 */
import { copyText } from "../../../copy-table";
import { callTyped, refusalIn } from "../../../ipc/chan-caller";
import type { Machine } from "../../../ipc/origin";
import { write } from "../../../ipc/write";
import { banner } from "../../../kit/banner";
import { button } from "../../../kit/button";
import { detailOf, saidOf } from "../../../kit/detail";
import { el } from "../../../kit/el";
import { fold } from "../../../kit/fold";
import { morph } from "../../../kit/morph";
import { select } from "../../../kit/select";
import { failToast, toast } from "../../../kit/toast";
import { avatar, hints, type TopSpec } from "./rot-board";
import { sendWrite, topActs } from "./rot-mount";
import { createOrder, type MoveEnd } from "./rot-order";
import { rotBudget } from "./rot-reads";
import { appStore, type SessionRotationEntry } from "../../../app-store";
import { rereadRotation } from "../acct-center";
import type { RotJoin } from "../../../generated/accounts/RotJoin";
import type { RotJoinRow } from "../../../generated/accounts/RotJoinRow";
import type { RotTempOp } from "../../../generated/accounts/RotTempOp";
import type { RotationViewReply } from "../../../generated/accounts/RotationViewReply";
import s from "./rot-order.module.css";

/** 骨架字与那几句失败标题（不随数据变）。 */
const W = {
  retry: copyText("front.act.retry"),
  reading: copyText("kit.state.reading"),
  label: copyText("machinePage.tab.rot"),
  at: copyText("rot.seat.at"),
  only: copyText("rot.seat.only"),
  mates: copyText("rot.seat.mates"),
  more: copyText("rot.seat.more"),
  failJoin: copyText("rot.fail.join"),
  failTemp: copyText("rot.fail.temp"),
  failUseNow: copyText("rot.fail.useNow"),
};

export interface SessionRot {
  root: HTMLElement;
  /** 重读（面板打开那一刻 ·［重试］）：经取数那一处问，回来落进 store、照 store 画。 */
  refresh(): Promise<void>;
  /** 面板关了：不再跟着 store 那一格。 */
  close(): void;
}

/** `go` ＝ 跳到那条会话（同池那一行点会话名；宿主给）。 */
export function mountSessionRotation(origin: Machine, sid: string, go: (sid: string) => void): SessionRot {
  const root = el("div", s.rotSession);
  /** store 里这条会话那一格（取数问回来放的；`undefined` ＝ 还没读到，`read: null` ＝ 中转没见过它）。 */
  const entry = (): SessionRotationEntry | undefined => {
    const e = appStore.sessionRotation.get().get(sid);
    return e?.origin === origin ? e : undefined;
  };
  let view: RotationViewReply | null = entry()?.read ?? null;
  let readErr: string | null = null;
  let refused: { account: string; text: string } | null = null;
  /** 刚交成一次挪动：静止了再读。 */
  let owed = false;

  const reread = async (): Promise<void> => {
    const err = await rereadRotation(origin, sid);
    readErr = err === null ? null : saidOf(err);
    paint();
  };
  const refresh = reread;
  // 那一格换了（取数问回来 · 推送重问）⇒ 照它重画。
  const unsub = appStore.sessionRotation.subscribe(() => {
    const next = entry()?.read ?? null;
    if (next === view) return;
    view = next;
    // 那一格换了新的 ＝ 那台又读成了（推送那一路也算）：上回读不出那一条不再作数。
    readErr = null;
    paint();
  });

  const temp = (op: RotTempOp): Promise<boolean> => sendWrite(W.failTemp, () => callTyped(origin, "rotation-temp", { sid, op }, rotBudget()), refresh);

  const order = createOrder(
    origin,
    {
      move: async (account, to): Promise<MoveEnd> => {
        const end = await write(() => callTyped(origin, "rotation-temp", { sid, op: { move: { account, to } } }, rotBudget()));
        if (end.ok) {
          refused = null;
          owed = true;
          return "done";
        }
        // 不知道成没成（发出后没回话 · 转过去那一跳断了）⇒ 说不清：留在放下处，下一次重读（连上 · 推送）照后端画。
        if (end.unsure) return "unsure";
        const code = refusalIn(end.error)?.code;
        // 换到 `account`（拖到第一格 · 小窗［立即用］）那台说它事实上发不出去 ⇒ 不换，那台写好的整句摆在顺序上方。
        if (code === "unusable") refused = { account, text: end.said };
        else failToast(W.failTemp, end.error);
        return "back";
      },
      off: (account, off) => void temp({ off: { account, off } }),
      clear: () => void temp("clear"),
      useNow: (account) =>
        void (async () => {
          const end = await write(() => callTyped(origin, "rotation-use-now", { sid, account }, rotBudget()));
          if (end.ok) refused = null;
          else if (end.unsure) toast(end.said, "", { level: "warn", detail: detailOf(end.error) });
          else if (refusalIn(end.error)?.code !== "unusable") return void failToast(W.failUseNow, end.error);
          else refused = { account, text: end.said };
          await refresh();
        })(),
    },
    // 静止了：交成过 ⇒ 重读；否则照手上最新那一份重画（拖着时读回来的 · 被拦下的那一句）。
    () => {
      if (!owed) return paint();
      owed = false;
      void reread();
    },
  );

  // 「更多」：顺序折在里面、默认折着（展开与否只归界面）。一直是同一个节点：重画时原样放回去，按着的那一勾不被摘下。
  const more = fold({ title: W.more, open: false, bare: true, body: order.el });
  more.dataset.rotMore = "";

  // 提示那几颗按钮（开文件 · 设时区 · 重写 · 载入新版）同设置页一处；会话侧不选策略。
  // 载入新版：自己一份 ⇒ 交 rotation-join 同一份（只这一条）；本机池 ⇒ 同设置页，交 rotation-plan。
  const shared: TopSpec["acts"] = topActs({ origin, view: () => view, refresh, toggleOld: () => undefined, pick: () => undefined });
  const top: TopSpec["acts"] = {
    ...shared,
    loadNew: () => {
      const value = view?.join?.value;
      if (value !== null && value !== undefined && value !== "machine") void join(value);
      else shared.loadNew();
    },
  };

  /** 号牌：照视图里那一格的号色与号牌字。 */
  const plate = (v: RotationViewReply, account: string): HTMLElement => {
    const p = avatar(v, account, origin);
    p.dataset.rotPlate = account;
    return p;
  };

  /** 交「轮换」那一格的一项（`null` ＝ 不轮换；自己一份同一份再交 ＝ 载入新版）；没成 ⇒ 照手上那一份重画（框回到原值）。 */
  const join = async (pool: RotJoin | null): Promise<void> => {
    if (!(await sendWrite(W.failJoin, () => callTyped(origin, "rotation-join", { sid, pool }, rotBudget()), refresh))) paint();
  };

  /** 「轮换」那一格（kit 下拉，三选一：不轮换 · 本机池 · 自己一份）：选项 · 框上那一句 · 灰着的为什么都照后端 `join`；选一项才交。 */
  const joinBox = (row: RotJoinRow): HTMLElement => {
    const at = row.choices.findIndex((c) => JSON.stringify(c.value) === JSON.stringify(row.value));
    const sel = select({
      label: W.label,
      fixed: true,
      closedKeys: "open",
      options: row.choices.map((c, i) => ({ value: String(i), label: c.label, shown: c.shown, enabled: c.enabled, why: c.why })),
      value: at < 0 ? undefined : String(at),
      // 带 `head` 的那一项前面一行组名（后端定插在哪、写好字）。
      decorate: (items) =>
        items.flatMap((it) => {
          const head = row.choices[Number(it.id)]?.head;
          return head === undefined ? [it] : [{ heading: true, label: head }, it];
        }),
      onChange: (v) => void join(row.choices[Number(v)]?.value ?? null),
    });
    sel.el.dataset.rotJoin = "";
    return sel.el;
  };

  /** 「轮换」一行：那一格 ＋ 轮换着 ⇒「分到」分到的号（停发 ⇒ 不带号，几点恢复写在旁边）；不轮换 ⇒「只用」此刻在用的号。 */
  const seatRow = (v: RotationViewReply): HTMLElement => {
    const row = el("div", s.rotSeat);
    row.dataset.rotSeat = "";
    const on = v.seat !== undefined;
    row.appendChild(el("span", "", W.label));
    if (v.join) row.appendChild(joinBox(v.join));
    const at = on ? v.seat?.account : v.current;
    // 停发 ⇒ 没分到号，开关旁写后端那一句「停到 14:05」。
    const hold = v.seat?.hold;
    if (hold !== undefined) row.appendChild(el("span", s.rotSeatAt, hold));
    if (at !== undefined && at !== "") row.append(el("span", s.rotSeatAt, on ? W.at : W.only), plate(v, at));
    return row;
  };

  /** 同池一行：别的几条会话的标题 ＋ 它分到的号牌（停发的没有号牌）。 */
  const matesRow = (v: RotationViewReply): HTMLElement | null => {
    const mates = v.seat?.mates ?? [];
    if (mates.length === 0) return null;
    const row = el("div", s.rotMates);
    row.dataset.rotMates = "";
    row.appendChild(el("span", s.rotMatesHead, W.mates));
    for (const m of mates) {
      const one = el("span", s.rotMate);
      const name = button({ label: m.title, kind: "ghost", size: "compact", onClick: () => go(m.sid) });
      name.dataset.rotMateSid = m.sid;
      one.appendChild(name);
      if (m.account !== undefined) one.appendChild(plate(v, m.account));
      row.appendChild(one);
    }
    return row;
  };

  const paint = (): void => {
    const kids: Node[] = [];
    if (readErr !== null) kids.push(banner("error", readErr, [button({ label: W.retry, kind: "ghost", size: "compact", onClick: () => void refresh() })]));
    else if (entry() === undefined) kids.push(banner("info", W.reading));
    kids.push(...hints({ view, list: null, acts: top }));
    if (view) {
      kids.push(seatRow(view));
      const why = view.seat?.why;
      if (why !== undefined) {
        const w = el("div", s.rotWhy, why);
        w.dataset.rotWhy = "";
        kids.push(w);
      }
      const mates = matesRow(view);
      if (mates) kids.push(mates);
      order.draw({ view, refused, offline: readErr !== null });
      kids.push(more);
    }
    root.dataset.stale = String(readErr !== null && view !== null);
    morph(root, kids);
  };

  paint();
  return { root, refresh, close: unsub };
}
