/**
 * 设置窗「轮换」栏的接线：读（`rotation-strategies` · `rotation-view {strategy}` · `rotation-view {pool}`）→ 画（`rot-board.ts`）→ 手势翻成命令 → 重读重画。
 * 「本机用」定这台跑哪份（`rotation-plan`）；下面看一份策略（缺省 ＝ 本机用的那份；改一格当场存成那份的新版）。会话面板另有一处（`rot-session.ts`），
 * 两处共用的只有提示那几颗按钮的命令（[`topActs`]）。界面不判：收不下的照后端的码说。
 */
import { board, draftKey, hints, type BoardActs, type BoardState, type TopActs } from "./rot-board";
import { planRow, poolCard } from "./rot-pool";
import { copyText } from "../../../copy-table";
import { callTyped } from "../../../ipc/chan-caller";
import type { Machine } from "../../../ipc/origin";
import { banner } from "../../../kit/banner";
import { filesPort } from "../../../feature-ports";
import { button } from "../../../kit/button";
import { askText, confirmDialog, type ConfirmFn } from "../../../kit/dialog";
import { failToast, toast } from "../../../kit/toast";
import { readStrategies, readView, rotBudget } from "./rot-reads";
import { write } from "../../../ipc/write";
import { morph } from "../../../kit/morph";
import type { RotationStrategiesReply } from "../../../generated/accounts/RotationStrategiesReply";
import type { RotationViewReply } from "../../../generated/accounts/RotationViewReply";
import { detailOf, saidOf } from "../../../kit/detail";

export interface RotMountSpec {
  origin: Machine;
  /** 第一行右边那台的名字。 */
  machine?: string;
  /** 问一句（测试注入）。 */
  confirm?: ConfirmFn;
  /** 问名字（测试注入）；`note` ＝ 框下面那一句。 */
  ask?: (title: string, initial: string, note?: string) => Promise<string | null>;
  /** 挑一份文件读成文本（测试注入）。 */
  pickFile?: () => Promise<{ name: string; text: string } | null>;
}

export interface RotMount {
  root: HTMLElement;
  /** 重读重画（推送来了 · 栏打开那一刻）。 */
  refresh(): Promise<void>;
}

/** 浏览器里挑一份 `.rhai` 读成文本。 */
function pickRhai(): Promise<{ name: string; text: string } | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".rhai";
    input.addEventListener("change", () => {
      const f = input.files?.[0];
      if (!f) return resolve(null);
      void f.text().then(
        (text) => resolve({ name: f.name.replace(/\.rhai$/i, ""), text }),
        () => resolve(null),
      );
    });
    input.click();
  });
}

/** 发一条写，结局归统一写口（`ipc/write.ts`）；不知道成没成 ⇒ 一条警示（后端写好的「结果未知」，已重读）；别的不成 ⇒ 一条失败 toast（字是后端那一句）。 */
export async function sendWrite(what: string, run: () => Promise<unknown>, reread: () => Promise<void>, clear?: () => void): Promise<boolean> {
  const end = await write(run, { reread, clear });
  if (!end.ok && end.unsure) toast(end.said, "", { level: "warn", detail: detailOf(end.error) });
  else if (!end.ok) failToast(what, end.error);
  return end.ok;
}

/**
 * 提示那几颗按钮的命令（会话面板 · 设置页同一处）：开文件 · 设时区 · 照编辑器重写 · 载入新版（这台载入那份此刻的版本：
 * `rotation-plan` 同一份）· 旧格式那几份展开。`pick`（策略一行看哪份）只设置页有，由调用方给。
 */
export function topActs(o: {
  origin: Machine;
  view: () => RotationViewReply | null;
  refresh: () => Promise<void>;
  toggleOld: () => void;
  pick: (id: string | null) => void;
}): TopActs {
  const { origin } = o;
  const showFile = (path: string): void => void filesPort().openFileWindow(origin, { revealFile: path });
  return {
    pick: o.pick,
    showFile,
    setTz: (zone) => {
      const id = o.view()?.strategy?.id;
      const ifRev = o.view()?.strategy?.rev;
      if (id === undefined || ifRev === undefined) return;
      void sendWrite(copyText("rot.fail.tz"), () => callTyped(origin, "rotation-strategy-tz", { id, tz: zone, ifRev }, rotBudget()), o.refresh);
    },
    act: (a) => {
      if (a.does.k === "code") {
        showFile(a.does.path);
        return;
      }
      const id = o.view()?.strategy?.id;
      const ifRev = o.view()?.strategy?.rev;
      if (id === undefined || ifRev === undefined) return;
      void sendWrite(a.label, () => callTyped(origin, "rotation-strategy-rewrite", { id, ifRev }, rotBudget()), o.refresh);
    },
    loadNew: () => {
      const id = o.view()?.strategy?.id;
      if (id === undefined) return;
      void sendWrite(copyText("rot.fail.reload"), () => callTyped(origin, "rotation-plan", { strategy: id }, rotBudget()), o.refresh);
    },
    toggleOld: o.toggleOld,
  };
}

export function mountRotation(spec: RotMountSpec): RotMount {
  const root = document.createElement("div");
  const { origin } = spec;
  const state: BoardState = { hours: 12, open: null };
  let view: RotationViewReply | null = null;
  let list: RotationStrategiesReply | null = null;
  let pool: RotationViewReply | null = null;
  let readErr: string | null = null;
  /** 头一趟读回来过（之前「还没读到」不当「不轮换」画）。 */
  let loaded = false;
  let seq = 0;
  /** 在看哪一份（缺 ⇒ 这台用的那份）。 */
  let shown: string | undefined;
  const confirmFn = spec.confirm ?? confirmDialog;
  const ask =
    spec.ask ??
    (async (title: string, initial: string, note?: string): Promise<string | null> =>
      await askText({
        title,
        action: note === undefined ? copyText("rot.ask.go") : copyText("mobTerms.new.detached"),
        label: note === undefined ? copyText("rot.ask.name") : copyText("acctNew.name.label"),
        initial,
        note,
      }));
  const pickFile = spec.pickFile ?? pickRhai;

  const paint = (): void => {
    const top: HTMLElement[] = [];
    if (readErr !== null) {
      top.push(
        banner("error", readErr, [
          button({
            label: copyText("front.act.retry"),
            kind: "ghost",
            size: "compact",
            onClick: () => void refresh(),
          }),
        ]),
      );
    }
    // 头一趟还没读回来：只说读取中（读不出就只那一条红条），不画「本机用」那一格与号牌。
    if (!loaded) {
      morph(root, top.length > 0 ? top : [banner("info", copyText("kit.state.reading"))]);
      return;
    }
    const b = board({ view, list, state, acts, origin, machine: spec.machine });
    // 最上面：「本机用」· 这台在用的那份改过了（载入新版）· 池子卡；下面是看哪份 · 编辑 · 模拟。
    const head: HTMLElement[] = [planRow(list, acts.plan)];
    if (pool) {
      head.push(...hints({ view: pool, list, acts: poolActs }));
      const card = poolCard(pool, origin);
      if (card) head.push(card);
    }
    b.prepend(...top, ...head);
    // 正打着字的那一格（焦点所在 · 改过没交）留着：kit morph。
    morph(root, [b]);
  };

  const refresh = async (): Promise<void> => {
    const my = ++seq;
    try {
      // 目录与池子卡同时问（池子卡：这台缺省那一家此刻怎么分、照这样几点满；家不由界面写，这台不轮换 ⇒ 没有行）；看哪份只等目录回来定。
      const poolRead = readView(origin, { pool: null });
      // 目录先读不出时池子那一问照样落地，不留一个没人接的拒绝。
      void poolRead.catch(() => undefined);
      const l = await readStrategies(origin);
      const id = shown !== undefined && l.strategies.some((x) => x.id === shown) ? shown : l.plan;
      const [v, p] = await Promise.all([id !== "" ? readView(origin, { strategy: id }, state.hours) : null, poolRead]);
      if (my !== seq) return;
      list = l;
      view = v;
      pool = p;
      readErr = null;
      loaded = true;
    } catch (e) {
      if (my !== seq) return;
      readErr = saidOf(e);
    }
    paint();
  };

  const send = (what: string, run: () => Promise<unknown>, clear?: () => void): Promise<boolean> => sendWrite(what, run, refresh, clear);

  /** 换去看 `id` 那一份（缺 ⇒ 本机用的那份）。 */
  const show = (id: string | undefined): void => {
    shown = id;
    state.open = null;
    void refresh();
  };

  const toggleOld = (): void => {
    state.oldOpen = !state.oldOpen;
    paint();
  };
  // 池子卡上面那几条提示（后端挑好的：这份改过了 ·［载入新版］）：按钮照池子那一形的策略（这台载入的那份）。
  const poolActs = topActs({ origin, view: () => pool, refresh, toggleOld, pick: (id) => show(id ?? undefined) });
  const acts: BoardActs = {
    // 策略一行：看它（编辑 · 模拟照它）；这台用哪份只在「本机用」那一行定。
    ...topActs({ origin, view: () => view, refresh, toggleOld, pick: (id) => show(id ?? undefined) }),
    // 「本机用」：这台载入那一份此刻的版本（`null` ⇒ 不轮换）；同一份再设 ＝ 载入新版。
    plan: (id) => void send(copyText("rot.fail.plan"), () => callTyped(origin, "rotation-plan", { strategy: id }, rotBudget())),
    copy: (id) =>
      void (async () => {
        const name = await ask(copyText("rot.ask.copyTitle", { name: id }), "");
        if (name)
          await send(copyText("detail.act.failed"), () =>
            callTyped(origin, "rotation-strategy-copy", { id, name }, rotBudget()),
          );
      })(),
    rename: (id, ifRev) =>
      void (async () => {
        const name = await ask(
          copyText("rot.ask.renameTitle", { name: id }),
          id,
        );
        if (name && name !== id)
          await send(copyText("rot.fail.rename"), () =>
            callTyped(origin, "rotation-strategy-rename", { id, name, ifRev }, rotBudget()),
          );
      })(),
    remove: (id) =>
      void (async () => {
        const ok = await confirmFn({
          title: copyText("rot.ask.deleteTitle", { name: id }),
          action: copyText("rsFilewinWriteops.label.delete"),
          danger: true,
          body: copyText("rot.ask.deleteBody"),
        });
        if (ok)
          await send(copyText("rot.fail.delete"), () =>
            callTyped(origin, "rotation-strategy-delete", { id }, rotBudget()),
          );
      })(),
    create: () =>
      void (async () => {
        const name = await ask(copyText("rot.ask.createTitle"), "", copyText("rot.ask.createNote"));
        if (!name) return;
        // 成了先记下看新建的那一份，统一写口再重读。
        await send(copyText("rot.fail.create"), async () => {
          shown = (await callTyped(origin, "rotation-strategy-add", { name }, rotBudget())).id;
        });
      })(),
    add: () =>
      void (async () => {
        const f = await pickFile();
        if (!f) return;
        const name = await ask(copyText("rot.ask.addTitle"), f.name);
        if (name)
          await send(copyText("rot.fail.add"), () =>
            callTyped(origin, "rotation-strategy-add", { source: f.text, name }, rotBudget()),
          );
      })(),
    // 改一格当场存成那份的新版（版本对不上 ⇒ 重读，照此刻的再改）。草稿那一行交成了 ⇒ 草稿清掉。
    edit: (edit) => {
      const st = view?.strategy;
      if (!st) return;
      const seg = "seg" in edit && edit.seg.at === undefined && edit.seg.seg !== undefined ? edit.seg : null;
      const account = seg?.row === undefined ? null : (view?.board.rows.find((r) => r.row === seg.row)?.account ?? null);
      const done = seg ? () => void delete state.drafts?.[draftKey(account, seg.key, seg.window)] : undefined;
      void send(
        copyText("rot.fail.settings"),
        () => callTyped(origin, "rotation-settings", { strategy: st.id, edit, ifRev: st.rev }, rotBudget()),
        done,
      );
    },
    hours: (h) => {
      state.hours = h;
      void refresh();
    },
    open: (a) => {
      state.open = a;
      paint();
    },
  };
  paint();
  return { root, refresh };
}
