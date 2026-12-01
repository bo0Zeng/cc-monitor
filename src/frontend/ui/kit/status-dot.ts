/**
 * 状态点：会话 · agent · 机器 · 任务全产品一套。颜色 ＝ 现在在干什么，形状 ＝ 进程还在不在。
 *
 * 每个点带悬停提示与读屏名（调用方给人话状态名，文案表那几个）；只有「运行中」会动（减弱动效时常亮）。
 * 每一档画成什么（形 · 色令牌 · 呼不呼吸）只住 `cmd_wire::dot_look`，这里照生成物 `dot-looks.ts` 在点上写 `data-form` · `data-ink` ·
 * `data-breathe`，样式表只按形与色令牌各写一条。`up` 是机器「已连接」、`failed` 是 agent · 任务出错（同机器没连上那一档的样子）。
 * 窗口不在前台（失焦 / 看不见）时不呼吸：点照旧是绿的，只是不闪（`installDotRest`）。
 * 判据：`tests/frontend/ui/kit/components.vitest.ts`「转圈 · 计量条 · 徽标 · 键帽 · 骨架 · 状态点」那一节 · `status-dot-rest.vitest.ts`。
 */
import s from "./status-dot.module.css";
import type { SessionDot } from "../generated/SessionDot";
import { MACHINE_DOT_LOOKS, SESSION_DOT_LOOKS, type DotLook } from "../generated/dot-looks";

/** 会话那几颗是后端的 `SessionDot`（同一套线上名）；`failed` 给 agent · 任务出错那一颗。 */
export type DotState = SessionDot | "failed";

/** 机器的点：`up` 已连接 · `failed` 离线 · `needs-you` 要你处理 · `exited` 已停用 · `unknown` 连接中 / 状态不明。 */
export type MachineDotState = "up" | "failed" | "needs-you" | "exited" | "unknown";

/** 一颗点；`state` 为 `null` ⇒ 不画（还没收到这条会话的脸：占住位置、看不见、读屏也跳过）。「没有点」只在这里判。 */
export function statusDot(state: DotState | MachineDotState | null, label: string | null, size: "regular" | "compact" = "regular"): HTMLSpanElement {
  const d = document.createElement("span");
  d.className = s.dot;
  d.setAttribute("role", "img");
  setDot(d, state, label);
  d.dataset.size = size;
  return d;
}

export function setDot(d: HTMLElement, state: DotState | MachineDotState | null, label: string | null): void {
  paintDot(d, state, label);
  d.title = state === null ? "" : (label ?? "");
}

/**
 * 只换点的样子与读屏名（不碰悬停提示：标签页栏那颗点的悬停由悬停卡说）。`state` 为 `null` ⇒ 不画、读屏跳过。
 * 只写真变了的那几格（`data-state` · 形 · 色令牌 · 呼吸 · 读屏名，没变的不碰）。
 */
export function paintDot(d: HTMLElement, state: DotState | MachineDotState | null, label: string | null): void {
  const want = state ?? "none";
  if (d.dataset.state !== want) d.dataset.state = want;
  const look = state === null ? null : lookOf(state);
  setData(d, "form", look?.form);
  setData(d, "ink", look?.ink);
  setData(d, "breathe", look?.breathe ? "" : undefined);
  if (state === null) {
    if (!d.hasAttribute("aria-hidden")) d.setAttribute("aria-hidden", "true");
    if (d.hasAttribute("aria-label")) d.removeAttribute("aria-label");
    return;
  }
  if (d.hasAttribute("aria-hidden")) d.removeAttribute("aria-hidden");
  if (d.getAttribute("aria-label") !== (label ?? "")) d.setAttribute("aria-label", label ?? "");
}

/** 一档画成什么：机器「已连接」与出错那一颗取机器那一张，别的名字就是会话那几颗。 */
function lookOf(state: DotState | MachineDotState): DotLook {
  return state === "up" || state === "failed" ? MACHINE_DOT_LOOKS[state] : SESSION_DOT_LOOKS[state];
}

/** 只写真变了的那一格；`undefined` ⇒ 摘掉。 */
function setData(d: HTMLElement, key: "form" | "ink" | "breathe", v: string | undefined): void {
  if (d.dataset[key] === v) return;
  if (v === undefined) delete d.dataset[key];
  else d.dataset[key] = v;
}

/** 这一段动画是不是状态点的呼吸（样式里只有它会动）。 */
function isBreath(a: Animation): boolean {
  const t = (a.effect as KeyframeEffect | null)?.target;
  return t instanceof Element && t.classList.contains(s.dot) && t.hasAttribute("data-breathe");
}

/** 停在起点（不透明，颜色照旧）。 */
function rest(a: Animation): void {
  a.pause();
  a.currentTime = 0;
}

/**
 * 窗口失焦 / 看不见 ⇒ 运行中的点不呼吸（停在起点，颜色照旧），回到前台接着呼吸：呼吸每一帧都要重画，开着不看也一直在耗 CPU。
 * 只动那几段动画本身（不往根元素上写标记：WebKit 上根上一改整页重算样式，切回窗口那一下要多挨一两百毫秒）；
 * 不在前台时新冒出来的呼吸（点刚变成运行中 / 刚挂进页面）一冒出来就停。
 * 只认窗口那一层的焦点（页里元素之间换焦点不算）；装上那一刻按当时的状态办。返回值摘监听（判据用）。
 */
export function installDotRest(): () => void {
  let away = false;
  const mark = (next: boolean): void => {
    if (next === away) return;
    away = next;
    for (const a of document.getAnimations?.() ?? []) {
      if (!isBreath(a)) continue;
      if (next) rest(a);
      else a.play();
    }
  };
  const hidden = (): boolean => document.visibilityState === "hidden";
  // 失焦 / 得焦按事件本身认（事件到的那一刻 `hasFocus()` 各引擎未必已经翻过来）；
  // window 上不挂捕获：元素上的 focus / blur 不冒泡，到不了 window ⇒ 这里只收到窗口自己那一层的
  const onBlur = (): void => mark(true);
  const onFocus = (): void => mark(hidden());
  const onVisibility = (): void => mark(hidden() || !document.hasFocus());
  const onStart = (e: Event): void => {
    if (!away || !(e.target instanceof Element)) return;
    for (const a of e.target.getAnimations?.() ?? []) if (isBreath(a)) rest(a);
  };
  window.addEventListener("blur", onBlur);
  window.addEventListener("focus", onFocus);
  document.addEventListener("visibilitychange", onVisibility);
  document.addEventListener("animationstart", onStart, true);
  onVisibility();
  return () => {
    window.removeEventListener("blur", onBlur);
    window.removeEventListener("focus", onFocus);
    document.removeEventListener("visibilitychange", onVisibility);
    document.removeEventListener("animationstart", onStart, true);
  };
}
