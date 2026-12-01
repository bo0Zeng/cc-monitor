/**
 * 「终端」拉窗那一下的结局 ⇒ 底部一条（一次性结局全产品只这一种样子：锚在按钮上的浮层 · 打勾都不另起）。那一张一律由本机后端照
 * `face_core::front` 写好、壳照结局码挑出来交来（说不出链 · 窗口那一跳没成的每一种），这里照摆、不按结局挑字：
 * 只排语气 ⇒ 底部条的级别（照 `kit/tone` 那一张）、按钮上的字。切过去了 ⇒ 什么都不出（窗口到了前面就是回执）。分不清是哪个窗口不是结局、是要人挑：
 * 那一张连候选窗口列成 kit 菜单，挑了再拉一次（[`showFrontTold`]）。
 * 连那一张都没问到（壳那一问失败）⇒ 照壳交来的那一句进失败提示（详情可复制）。
 */
import type { FrontAct as WireAct } from "./generated/FrontAct";
import type { FrontTold } from "./generated/FrontTold";
import type { FrontWindow } from "./generated/FrontWindow";
import { openMenu, type MenuAnchor, type MenuItem } from "./kit/menu";
import type { Tone } from "./generated/Tone";
import { copyText } from "./copy-table";
import { failToast, toast, type ToastAction } from "./kit/toast";
import { toastLevel } from "./kit/tone";

/** 底部条上的一颗按钮（做什么由调用方接；名字在文案表）：那一张带来的几种，连就地更新失败后的［重试］。 */
export type FrontAct = WireAct | { kind: "retry-update" };

export interface FrontView {
  title: string;
  body: string;
  /** 灰字办法（没有 ⇒ 不出那一行）。 */
  hint: string | null;
  tone: Tone;
  acts: FrontAct[];
}

/** 结局 ⇒ 那一张（分不清 ⇒ 它带的那一张）。切过去了 ⇒ `null`（什么都不出，终端到前面就是回执）。 */
export function frontView(r: FrontTold): FrontView | null {
  if (r.kind === "switched") return null;
  const f = r.kind === "pick" ? r.face : r;
  return { title: f.title, body: f.body, hint: f.hint ?? null, tone: f.tone, acts: f.acts };
}

/**
 * 拉窗结局一律经这里：切过去了 ⇒ 什么都不出；分不清 ⇒ 菜单列出候选窗口（kit 菜单，锚在 `at`；那一张的标题 · 正文 · 灰字作组名，
 * 每一项是窗口标题 ＋ 属主程序，挑一个交 `pick`；那一张的按钮排在候选后面）；别的 ⇒ 底部一条（[`showFrontResult`]）。
 * `only`：这扇窗做得了的那几颗按钮（缺 ⇒ 全留）。
 */
export function showFrontTold(
  r: FrontTold,
  at: MenuAnchor,
  pick: (w: FrontWindow) => void | Promise<void>,
  act: (a: FrontAct) => void | Promise<void>,
  only: (a: FrontAct) => boolean = () => true,
): void {
  const full = frontView(r);
  if (full === null) return;
  const view = { ...full, acts: full.acts.filter(only) };
  const windows = r.kind === "pick" ? r.windows : null;
  if (windows === null) {
    showFrontResult(view, act);
    return;
  }
  shown?.();
  shown = null;
  // 壳回来要几秒：锚的那颗按钮这期间被重画掉了 ⇒ 改锚窗口中上。
  const anchor = "el" in at && !at.el.isConnected ? { x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 4) } : at;
  openMenu(anchor, frontPickItems(view, windows, pick, act), { label: view.title });
}

/** 拉窗那一下的锚：点它的那颗按钮（此刻有焦点的是按钮）；别的（快捷键时焦点在输入框 · 命令面板）⇒ 窗口中上那一点。 */
export function frontAnchor(): MenuAnchor {
  const el = document.activeElement;
  if (el instanceof HTMLElement && el.isConnected && (el.tagName === "BUTTON" || el.getAttribute("role") === "button")) return { el };
  return { x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 4) };
}

/** 分不清时那一份菜单：组名（标题 · 正文 · 灰字）→ 候选窗口 → 那一张的按钮（［复制详情］不进菜单）。 */
export function frontPickItems(view: FrontView, windows: FrontWindow[], pick: (w: FrontWindow) => void | Promise<void>, act: (a: FrontAct) => void | Promise<void>): MenuItem[] {
  const heads = [view.title, view.body, view.hint ?? ""].filter((x) => x !== "").map((label): MenuItem => ({ heading: true, label }));
  const wins = windows.map((w): MenuItem => ({ label: w.title, note: w.program, onClick: () => void pick(w) }));
  const acts = actButtons(view.acts, act).map((b): MenuItem => ({ label: b.label, onClick: b.run }));
  return [...heads, ...wins, ...(acts.length > 0 ? [{ divider: true, label: "" }, ...acts] : [])];
}

/** 那一张的按钮 ⇒ 字 ＋ 点了交 `act`（［复制详情］不在这里：底部条自己那一颗）。底部条与挑窗口那份菜单同一份。 */
function actButtons(acts: FrontAct[], act: (a: FrontAct) => void | Promise<void>): ToastAction[] {
  return acts.filter((a): a is Exclude<FrontAct, { kind: "copy" }> => a.kind !== "copy").map((a) => ({ label: frontActLabel(a), run: () => void act(a) }));
}

/** 一颗按钮上的字。 */
export function frontActLabel(a: Exclude<FrontAct, { kind: "copy" }>): string {
  switch (a.kind) {
    case "connect":
      return copyText("front.act.connect");
    case "open-in-terminal":
      return copyText("mobDrawer.item.terminal");
    case "open-here":
      return copyText("front.act.openHere");
    case "update":
      return copyText("front.act.update");
    case "retry":
    case "retry-update":
      return copyText("front.act.retry");
    case "reconnect":
      return copyText("history.list.reconnect");
  }
}

/** 上一条拉窗结局还开着时收起它的那一下（没有 ⇒ `null`）。 */
let shown: (() => void) | null = null;

/**
 * 那一张 ⇒ 底部一条：正文与灰字办法进灰字；［复制详情］照 `copy` 那一颗出；其余按钮点了交 `act`。
 * 每点一次都重新出一条：先收起上一条（同标题的不并进上一条成 ×N，「消息」里各记一条）。
 */
export function showFrontResult(view: FrontView, act: (a: FrontAct) => void | Promise<void>): void {
  shown?.();
  const detail = [view.body, view.hint ?? ""].filter((x) => x !== "").join("\n");
  const copy = view.acts.find((a): a is Extract<FrontAct, { kind: "copy" }> => a.kind === "copy");
  const action = actButtons(view.acts, act);
  shown = toast(view.title, detail, { level: toastLevel(view.tone), ...(action.length > 0 ? { action } : {}), ...(copy ? { detail: copy.detail } : {}) });
}

/** 连那一张都没问到（壳那一问失败，`bringTerminalToFront` 拒了）：照壳交来的那一句进全产品那条失败提示（标题是那一颗的名字「切到终端」，详情可复制）。 */
export function frontAskFailed(e: unknown): void {
  failToast(copyText("terminal.head.front"), e);
}
