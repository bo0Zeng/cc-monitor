/**
 * KeybindingDispatcher —— 全局快捷键派发 + 弹层栈管理。
 *
 * ## 责任
 *
 * 1. 维护 chord ↔ ActionId 映射（默认 + 用户覆盖）
 * 2. 维护 ActionId ↔ callback 映射（main.ts 启动时 `bind()` 注册）
 * 3. 挂一个 window keydown listener，dispatch 命中的 callback
 * 4. 维护 overlay stack —— `overlay.close` action（默认 Esc）触发时关栈顶
 *
 * ## 单例
 *
 * 全 app 只有一个 dispatcher 实例。在 main.ts 创建并通过模块默认导出共享。
 *
 * ## chord 规范化
 *
 * `Ctrl+Shift+Alt+Meta+<code>`：modifier 固定顺序、用 `KeyboardEvent.code`
 * 不用 `key`。`code` 是物理键位（KeyW / Digit1 / Backquote / Comma），不受
 * 键盘布局影响。`key` 是当前布局解释（在法语键盘 `e.key === ","` 永远触发不了
 * 因为 `,` 是 Shift+逗号）。
 *
 * 显示给用户时用 `prettyChord()` 转友好名：`Ctrl+Shift+KeyW` → `Ctrl + Shift + W`。
 */

import { ACTIONS, findAction, type ActionId, type Scope } from "./actions";
import { copyText } from "../copy-table";
import { imeComposing } from "./ime";
import { hideTooltips } from "../kit/tooltip";

export interface OverlayHandle {
  /** 轮到这一层收 Esc 时调（退一层：这一层自己分几步退，归它自己）。 */
  handleEsc(): void;
  /**
   * 只在焦点在它里头时收 Esc（就地表单 · 抬起的一行 · 补充说明那一格）：焦点不在里头 ⇒ 这一下轮到它下面那一层。缺省 ⇒ 开着就收。
   */
  readonly within?: HTMLElement;
  // 它不在页上了（那一块被重画掉）⇒ 层栈下一回退层时自己摘掉，不用各处记着 pop。
  /** 模态（确认框 · 命令面板）：开着时只放行 Esc（与 `passes`）。 */
  readonly modal?: boolean;
  /**
   * 这一层开着时仍放行的动作。缺省 ⇒ 单键（不带 Ctrl / Alt / Meta 的）一律不放行、带修饰键的照常；
   * `"all"` ⇒ 这一层不拦任何键（多选、跟着 tab 走的任务面板：它们不盖住底下的 tab）。
   */
  readonly passes?: readonly ActionId[] | "all";
}

type Callback = () => void;

export class KeybindingDispatcher {
  /** ActionId → callback。bind() 注册时填，未 bind 的 action 视为不存在 */
  private callbacks = new Map<string, Callback>();
  /**
   * chord 规范化串 → 绑在它上面的动作（按 ACTIONS 的先后）。两个来源 merge：
   *  - ACTIONS 表里的 default
   *  - 用户在编辑器里改的覆盖
   *
   * 覆盖优先：同 chord 用户改了就用用户的。一个键可以有几个动作 —— 作用范围不相交时（主区 · 栏）各管各的，
   * 按下时取第一个放行的（编辑器保存前按作用范围判撞键，相交的不会同时绑在一个键上）。
   */
  private chordToAction = new Map<string, ActionId[]>();
  /**
   * ActionId → 用户覆盖的 chord。`null` = 用户显式解绑（覆盖 default 为不绑）。
   * 不在 map 里 = 用 default。
   */
  private overrides = new Map<ActionId, string | null>();
  /**
   * 弹层栈。push 顺序 = 打开顺序；Esc 命中时 pop 栈顶调 handleEsc。
   * 多个弹层共存（如设置上面又开了快捷键编辑器）按 LIFO 关。
   */
  private overlayStack: OverlayHandle[] = [];
  /**
   * 谁更晚进来：每一层压栈那一下、每个不属于任何一层的输入框得到焦点那一下各记一个序号。
   * Esc 时两边比一比，更晚的那一个先退。
   */
  private tick = 0;
  private readonly entered = new WeakMap<object, number>();
  /** 不属于任何一层的输入框 ⇒ 离开它那一下（焦点回它的家，例如会话输入框回消息流）。 */
  private readonly homes = new Map<HTMLElement, () => void>();
  private started = false;
  /** 当前是否处于"录制中"——录制时绕过常规 dispatch 直接给 editor 拿 chord */
  private recordingHandler: ((chord: string | null) => void) | null = null;

  /** 把 KeyboardEvent 转成规范化 chord 串 */
  static normalizeChord(e: KeyboardEvent): string | null {
    // 单按 modifier 不算 chord（避免 Shift 单按生成 "Shift" 误命中）
    if (e.key === "Control" || e.key === "Shift" || e.key === "Alt" || e.key === "Meta") {
      return null;
    }
    const parts: string[] = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.shiftKey) parts.push("Shift");
    if (e.altKey) parts.push("Alt");
    if (e.metaKey) parts.push("Meta");
    // Escape / Tab / Backquote / KeyW / Digit1 / F1...F12 都直接走 e.code
    // e.code 在 numpad 上是 NumpadX，跟主键区 DigitX 区分（用户改了也是物理键）
    parts.push(e.code);
    return parts.join("+");
  }

  /** 把规范化 chord 串转给用户看的友好名 */
  static prettyChord(chord: string | null): string {
    if (!chord) return copyText("registry.prettyChord.unbound");
    if (chord === "Shift+Slash") return "?";
    const parts = chord.split("+");
    const out: string[] = [];
    for (const p of parts) {
      if (p === "Ctrl" || p === "Shift" || p === "Alt" || p === "Meta") {
        out.push(p);
        continue;
      }
      // KeyW → W；Digit1 → 1；Backquote → `；Comma → ,
      if (p.startsWith("Key") && p.length === 4) out.push(p.slice(3));
      else if (p.startsWith("Digit") && p.length === 6) out.push(p.slice(5));
      else if (p === "Backquote") out.push("`");
      else if (p === "Comma") out.push(",");
      else if (p === "Period") out.push(".");
      else if (p === "Slash") out.push("/");
      else if (p === "Semicolon") out.push(";");
      else if (p === "Quote") out.push("'");
      else if (p === "Minus") out.push("-");
      else if (p === "Equal") out.push("=");
      else if (p === "BracketLeft") out.push("[");
      else if (p === "BracketRight") out.push("]");
      else if (p === "Backslash") out.push("\\");
      else if (p === "ArrowUp") out.push(copyText("terminal.key.up"));
      else if (p === "ArrowDown") out.push(copyText("terminal.key.down"));
      else if (p === "ArrowLeft") out.push(copyText("registry.prettyChord.left"));
      else if (p === "ArrowRight") out.push(copyText("registry.prettyChord.right"));
      else out.push(p); // Escape / Tab / F1-F12 / Arrow* 保持原样
    }
    return out.join(" + ");
  }

  /** 主程序调：把一个 action 绑回调。重复 bind 会覆盖（无意义但合法） */
  bind(id: ActionId, callback: Callback): void {
    this.callbacks.set(id, callback);
  }

  /**
   * 应用用户覆盖（启动时调一次，编辑器保存后调）。
   *
   * 输入：完整的 keybindings 字段（含 null 表示显式解绑，缺失字段走 default）。
   * 完了之后 chordToAction 表反映"当前生效的绑定"。
   */
  applyOverrides(overrides: Record<string, string | null>): void {
    this.overrides.clear();
    for (const [k, v] of Object.entries(overrides)) {
      // 只接受 ACTIONS 里有的 id；陌生 key 静默丢
      if (findAction(k)) this.overrides.set(k as ActionId, v);
    }
    this.rebuildChordTable();
  }

  /**
   * 单条改：编辑器里点击 [改] 选了一个新 chord 后调。
   *
   * - `chord = null` 表示显式解绑
   * - `chord = ""` 表示恢复默认（删覆盖）
   */
  setOverride(id: ActionId, chord: string | null | ""): void {
    if (chord === "") this.overrides.delete(id);
    else this.overrides.set(id, chord);
    this.rebuildChordTable();
  }

  /** 获取某 action 当前实际生效的 chord */
  effectiveChord(id: ActionId): string | null {
    if (this.overrides.has(id)) return this.overrides.get(id)!;
    return findAction(id)?.default ?? null;
  }

  /** 导出供持久化的 overrides 字段（只含跟默认不同的） */
  exportOverrides(): Record<string, string | null> {
    const out: Record<string, string | null> = {};
    for (const [id, chord] of this.overrides.entries()) {
      out[id] = chord;
    }
    return out;
  }

  /** 这个键此刻绑着的、作用范围与 `scope` 相交的那个动作（编辑器撞键确认用）；没有 ⇒ `null`。 */
  whoOwns(chord: string, scope: Scope): ActionId | null {
    for (const id of this.chordToAction.get(chord) ?? []) {
      const a = findAction(id);
      if (a && KeybindingDispatcher.scopesOverlap(a.scope, scope, chord)) return id;
    }
    return null;
  }

  /** 两个作用范围放在同一个键上会不会同时放行（焦点在某一处时两边都放行 ⇒ 相交 ⇒ 撞键）。 */
  static scopesOverlap(a: Scope, b: Scope, chord: string): boolean {
    return FOCUS_WHERES.some((w) => KeybindingDispatcher.scopeAllows(a, chord, w) && KeybindingDispatcher.scopeAllows(b, chord, w));
  }

  /** 弹层 push：模块 open 时调。栈顶时按 Esc 会先关到它 */
  pushOverlay(h: OverlayHandle): void {
    // 防重复 push
    const i = this.overlayStack.indexOf(h);
    if (i >= 0) this.overlayStack.splice(i, 1);
    this.overlayStack.push(h);
    this.entered.set(h, ++this.tick);
  }

  /**
   * 一个不属于任何一层的输入框（会话输入框 · 终端页的输入框）：焦点在它里头时按 Esc ⇒ `leave`（焦点回它的家）。
   * 它与栈上的层谁先退，看谁更晚进来（它得到焦点那一下 · 层压栈那一下）。
   */
  homeInput(el: HTMLElement, leave: () => void): void {
    this.homes.set(el, leave);
    el.addEventListener("focusin", () => this.entered.set(el, ++this.tick));
  }

  /** 弹层 pop：模块 close 时调 */
  popOverlay(h: OverlayHandle): void {
    const i = this.overlayStack.indexOf(h);
    if (i >= 0) this.overlayStack.splice(i, 1);
  }

  /**
   * 录制模式：editor 里点 [改] 后调，下一次按键不走常规 dispatch，
   * 而是把 chord 喂给 handler 然后自动退出录制。
   *
   * - 按 modifier-only 不结束录制（等用户按完整组合）
   * - 按 Escape 结束录制并回调 null（取消）
   * - 按 Backspace 也回调 null（清空 / 解绑）
   * - 其他按键 → 回调 chord 串
   *
   * editor 显示完后调 `cancelRecording()` 兜底（万一用户没按任何键就关 modal）
   */
  startRecording(handler: (chord: string | null) => void): void {
    this.recordingHandler = handler;
  }

  cancelRecording(): void {
    this.recordingHandler = null;
  }

  /** 挂 window keydown 监听。main.ts 启动时调一次。 */
  start(): void {
    if (this.started) return;
    this.started = true;
    window.addEventListener("keydown", this.onKeyDown, true);
  }

  /** 摘掉 window keydown 监听（关窗 · 测试收尾）。 */
  stop(): void {
    if (!this.started) return;
    this.started = false;
    window.removeEventListener("keydown", this.onKeyDown, true);
  }

  /**
   * 退一层（`overlay.close` 那一键）：栈上从上往下第一个收得着的层（`within` 的只在焦点在它里头时收）与焦点所在的那个
   * 不属于任何一层的输入框，谁更晚进来谁退；都没有 ⇒ 什么都不做（回 `false`，这一键照常往下走）。
   */
  private stepBack(): boolean {
    // 提示框不算一层：每一下先顺手全收，不挡往下退。
    hideTooltips();
    this.prune();
    const focus = document.activeElement;
    let layer: OverlayHandle | undefined;
    for (let i = this.overlayStack.length - 1; i >= 0; i--) {
      const h = this.overlayStack[i];
      if (h.within === undefined || (focus !== null && h.within.contains(focus))) {
        layer = h;
        break;
      }
    }
    let home: HTMLElement | undefined;
    for (const el of this.homes.keys()) if (focus !== null && el.contains(focus)) home = el;
    if (home !== undefined && (layer === undefined || (this.entered.get(home) ?? 0) > (this.entered.get(layer) ?? 0))) {
      this.homes.get(home)!();
      return true;
    }
    if (layer === undefined) return false;
    // 层自己 close 时会调 popOverlay；这里不主动 pop（避免双弹）。
    layer.handleEsc();
    return true;
  }

  // === 私有 ===

  /** 栈上每一层都放行 `id` 才算放行（见 `OverlayHandle.modal` / `passes`）。 */
  /** 就地的那几层，所在那一块已被重画掉（不在页上）⇒ 这一层已不在：摘掉。 */
  private prune(): void {
    if (this.overlayStack.some((h) => h.within !== undefined && !h.within.isConnected)) {
      this.overlayStack = this.overlayStack.filter((h) => h.within === undefined || h.within.isConnected);
    }
  }

  private layersPass(id: ActionId, chord: string): boolean {
    this.prune();
    const bare = !chord.split("+").some((p) => p === "Ctrl" || p === "Alt" || p === "Meta");
    for (const h of this.overlayStack) {
      const p = h.passes;
      if (p === "all" || (p !== undefined && p.includes(id))) continue;
      if (h.modal || bare) return false;
    }
    return true;
  }

  private rebuildChordTable(): void {
    this.chordToAction.clear();
    for (const a of ACTIONS) {
      const chord = this.overrides.has(a.id)
        ? this.overrides.get(a.id)!
        : a.default;
      if (chord == null) continue;
      const on = this.chordToAction.get(chord);
      if (on) on.push(a.id);
      else this.chordToAction.set(chord, [a.id]);
    }
    // 固定的另一个键（菜单键）：不压过任何人自己绑的键。
    for (const a of ACTIONS) if (a.also && !this.chordToAction.has(a.also)) this.chordToAction.set(a.also, [a.id]);
  }

  /**
   * 这一键实际按哪一档算：单键动作改成带 Ctrl / Alt / ⌘ 的键 ⇒ 随时；`session` 那一档改成不带的键 ⇒ 只在主区
   * （不带修饰键的键在输入框里归输入框）。派发与键位总览都照它。
   */
  static effectiveScope(scope: Scope, chord: string | null): Scope {
    const modified = chord !== null && chord.split("+").some((p) => p === "Ctrl" || p === "Alt" || p === "Meta");
    if (scope === "bare" && modified) return "any";
    if (scope === "session" && !modified) return "main";
    return scope;
  }

  /** 此刻焦点在哪儿、这一键的作用范围放不放行（按 [`effectiveScope`] 那一档）。 */
  static scopeAllows(scope: Scope, chord: string, where: FocusWhere): boolean {
    switch (KeybindingDispatcher.effectiveScope(scope, chord)) {
      case "any":
        return true;
      case "idle":
        return where !== "input" && where !== "composer";
      case "session":
        return where === "main" || where === "rest" || where === "composer";
      case "main":
        return where === "main" || where === "rest";
      case "nav":
      case "bare":
        return where === "main" || where === "rest" || where === "tabs";
      case "bar":
        return where === "tabs";
      case "rest":
        return where === "rest";
    }
  }

  private onKeyDown = (e: KeyboardEvent): void => {
    // 录制模式：所有按键截胡给 editor
    if (this.recordingHandler) {
      // 单按 modifier 不算结束录制
      if (e.key === "Control" || e.key === "Shift" || e.key === "Alt" || e.key === "Meta") {
        return;
      }
      e.preventDefault();
      e.stopPropagation();
      const handler = this.recordingHandler;
      this.recordingHandler = null;
      // Escape / Backspace → 清空意图
      if (e.code === "Escape" || e.code === "Backspace") {
        handler(null);
        return;
      }
      const chord = KeybindingDispatcher.normalizeChord(e);
      handler(chord);
      return;
    }

    if (imeComposing(e)) return; // 组字中的键归输入法（含 Esc：先给输入法收候选）
    const chord = KeybindingDispatcher.normalizeChord(e);
    if (!chord) return;

    const ids = this.chordToAction.get(chord);
    if (!ids) return;
    const where = focusWhere();
    for (const id of ids) {
      // 作用范围：焦点在哪儿放行哪一档（单键在输入框 / 抽屉 / 状态栏里不触发；带修饰键的随时）。
      const action = findAction(id);
      if (!action?.available) continue;
      if (!KeybindingDispatcher.scopeAllows(action.scope, chord, where)) continue;

      // 退一层：只住这一处（元素不自己认 Esc）。退了就停下，不往下传。
      if (id === "overlay.close") {
        if (!this.stepBack()) return;
        e.preventDefault();
        e.stopPropagation();
        return;
      }

      // 上面有浮层 / 对话框 / 全屏视图：单键不落到底下看不见的 tab 上（模态连带修饰键的也挡）。
      if (!this.layersPass(id, chord)) return;

      const cb = this.callbacks.get(id);
      if (!cb) continue; // 注册了 chord 但宿主没 bind callback（这扇窗不管这一条）

      e.preventDefault();
      cb();
      return;
    }
  };
}

/**
 * 当前焦点是否在**可编辑文本**元素里（会"打字"的 input/textarea/contenteditable）。
 * 单键快捷键守卫用：这些元素聚焦时不触发快捷键，否则 h/m/t/数字… 会在搜索/设置/重命名里误触发。
 * **只挡可打字控件**：checkbox/radio/range/color（设置面板的勾选 / 取色器）不算，在它们上
 * 单键导航仍可用；readonly/disabled 也不算。
 */
function isEditableTarget(): boolean {
  const el = document.activeElement;
  if (!(el instanceof HTMLElement)) return false;
  // 先按种类判会不会打字（不碰几何）；只有会打字的那几种才看它有没有渲染盒 ——
  // 读几何会逼浏览器当场排版：按住单键切 tab 时每一下都把上一下切出来的那个 tab 整个排一遍（还没画就排）。
  if (!typesText(el)) return false;
  // 不可见的输入不算"正在打字"：弹层关闭后仍滞留焦点的隐藏输入（display:none / 脱离
  // 渲染树）若被当成可编辑，会吞掉所有单键快捷键。getClientRects() 为空 = 没有渲染盒；
  // 可见的 fixed 定位输入仍有 rect，不会误判（历史搜索框聚焦时照常拦截单键）。
  return el.getClientRects().length > 0;
}

/** 这个元素是不是会打字的那几种（contenteditable · 可写的 textarea / 文本类 input）。只看种类与属性，不读几何。 */
function typesText(el: HTMLElement): boolean {
  if (el.isContentEditable) return true;
  const tag = el.tagName;
  if (tag === "TEXTAREA") {
    const ta = el as HTMLTextAreaElement;
    return !ta.readOnly && !ta.disabled;
  }
  if (tag === "INPUT") {
    const inp = el as HTMLInputElement;
    if (inp.readOnly || inp.disabled) return false;
    const t = (inp.type || "text").toLowerCase();
    return ["text", "search", "url", "email", "password", "number", "tel"].includes(t);
  }
  return false;
}

/**
 * 焦点在哪一块：会话的输入框（`[data-role="composer"]` 里会打字的那一格）· 别的会打字的地方 · 标签页栏 ·
 * 主区里空闲的那一处（没焦点 · 消息流容器本身 · 当前标签页的消息流本身）· 主区别处（消息流里的按钮 · 会话头）·
 * 别处（抽屉 · 状态栏 · 浮层里的按钮 …）。
 */
export type FocusWhere = "composer" | "input" | "tabs" | "rest" | "main" | "other";
const FOCUS_WHERES: readonly FocusWhere[] = ["composer", "input", "tabs", "rest", "main", "other"];

export function focusWhere(): FocusWhere {
  if (isEditableTarget()) return document.activeElement!.closest('[data-role="composer"]') ? "composer" : "input";
  const el = document.activeElement;
  if (!(el instanceof HTMLElement) || el === document.body || el === document.documentElement) return "rest";
  // 消息流容器本身，或它直下的那一块（各标签页的消息流；Esc 离开输入框后焦点落在那里）。
  if (el.id === "message-stream" || el.parentElement?.id === "message-stream") return "rest";
  if (el.closest("#tab-bar")) return "tabs";
  if (el.closest("#message-stream, #session-head")) return "main";
  return "other";
}

/** 全 app 单例 */
export const dispatcher = new KeybindingDispatcher();
