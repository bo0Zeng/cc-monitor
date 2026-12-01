/**
 * **会话内查找（框 ＋ 命中清单）**：历史页查看器的工具行与主窗口的会话内查找面板共用这一个。
 *
 * - 框：回车立刻找（组字中的回车归输入法）；给了 `autoMs` ⇒ 停这么久也自己找（主窗口）。`Ctrl+F` 在框里 ⇒ 全选。
 *   结果已经是框里这个词的 ⇒ 回车 / `F3` 下一条、`Shift+F3` 上一条，↑↓ 也走；选中一条就交宿主跳过去。
 * - 清单一页 `FIND_LIMIT` 条；没列完的滚到底自己续下一页（问那台后端 `skip` ＝ 已列的条数）。
 * - 跳到一条还没加载的：那一行下面写「未加载 · 加载后跳转」，取到就跳；取失败写原因 ＋［重试］。
 * - 范围：分段「全部 | 用户」，换段 ⇒ 词不变、马上重找；「用户」⇒ 问那台时带 `scope: "user"`
 *   （谁算用户说的由那台判，与流里画成「人说的」同一口径），「含工具输出与思考」禁用（悬停说为什么）、勾着的记住，切回「全部」还原；
 *   命中头一行不再写「用户」；没命中 ⇒「无匹配「x」 · 仅用户」＋［搜全部］。范围只在这扇窗开着时记（换标签页不清、不落盘）。
 *   焦点在框 / 查找条里时 Alt+U 换范围、Alt+T 开关工具（键位进快捷键一览、可改：`session.find-scope-user` · `session.find-tools`）。
 * - 两种摆法：就地展开（头一行「{n} 处 · 全部 | 用户 · ☐ 含工具输出与思考 · ✕」，开着时登记在快捷键弹层栈上）· 面板（`panel`：
 *   头一行只有计数与键位提示，范围与含工具那个勾由宿主摆 [`FindStrip.scopeEl`] · [`FindStrip.tools`]，开合与 Esc 归宿主）。
 * - 只排版：查什么、哪几处算命中、第几轮由那台后端（`history-find`）给。迟到的旧结果不盖新结果（代数）。
 */
import { button } from "../../../kit/button";
import { icon } from "../../../kit/icon";
import { saidOf } from "../../../kit/detail";
import { spinner } from "../../../kit/progress";
import { checkbox } from "../../../kit/switch";
import { segmented } from "../../../kit/tabs";
import { dispatcher, KeybindingDispatcher, type OverlayHandle } from "../../../keybindings/registry";
import { imeComposing } from "../../../keybindings/ime";
import { copyText } from "../../../copy-table";
import type { FindHit, FindResult } from "../session-reads";
import type { JumpResult, JumpTarget } from "../record/views/user-input-panel";
import s from "./find-strip.module.css";

/**
 * 命中片段去掉行内排版记号（与 `history-turns` 回复头同一套：`**` `__` 反引号，片段开头的 `#` / `>`）—— 片段是纯文本，
 * 记号留着就是「统一做**重试」那样一串。命中词那一段也去；去完空了（命中的就是记号本身）⇒ 那一段原样留着，高亮不丢。
 */
export function plainSnippet(h: { before: string; matched: string; after: string }): { before: string; matched: string; after: string } {
  const strip = (t: string): string => t.replace(/\*\*|__|`/g, "");
  const matched = strip(h.matched) || h.matched;
  return { before: strip(h.before).replace(/^(?:\s*[#>]+)+\s*/, ""), matched, after: strip(h.after) };
}

/** 查找范围：全部 · 只搜用户说的。 */
export type FindScope = "all" | "user";

/** 这扇窗此刻的查找范围（各标签页的面板与查看器那条共用；不落盘，重开回「全部」）。 */
let windowScope: FindScope = "all";

/** 仅供测试：范围回「全部」（模块级状态会跨用例串味）。 */
export function __resetFindScopeForTests(): void {
  windowScope = "all";
}

export interface FindStripHost {
  /**
   * 在这一份会话里找（宿主决定问哪台机器上的哪份文件）；`skip` ＝ 跳过前几条（续下一页）。
   * 范围「用户」⇒ 第四个参数是 `"user"`、`includeTools` 恒假；「全部」⇒ 不给第四个参数。
   */
  search(query: string, includeTools: boolean, skip: number, scope?: "user"): Promise<FindResult>;
  /**
   * 跳到那一条（返回真正落到的那张卡；可以是 Promise —— 要先取回那一段；取失败 ⇒ reject 带原因）。
   * `tool` ＝ 核心说它落在哪次工具调用的卡里（命中的 `tool`）；缺 ⇒ 落在它自己那张卡上。
   */
  jumpTo(to: JumpTarget, tool?: string): JumpResult;
  /** 落空（找不到那张卡）时那一行下面写的一句。 */
  readonly unjumpableHint: string;
}

export interface FindStripOptions {
  /** 停多少毫秒自己找；不给 ⇒ 回车才找。 */
  autoMs?: number;
  /** 命中行摆不摆头一行（那台按范围写好的 `meta`：谁 · 第几轮 · 时刻）；不给 ⇒ 只一行片段。 */
  meta?: boolean;
  /** 面板摆法（见头注）。 */
  panel?: boolean;
}

interface Row {
  hit: FindHit;
  el: HTMLElement;
  state: HTMLElement;
}

export class FindStrip {
  /** 那个框（宿主摆进工具行 / 面板顶）。 */
  readonly box: HTMLElement;
  /** 命中清单（宿主摆在框下）；就地展开摆法收着时 `hidden`。 */
  readonly strip: HTMLElement;
  /** 「含工具输出与思考」那个勾（面板摆法由宿主摆；就地摆法已在清单头一行里）。 */
  readonly tools: HTMLElement;
  /** 范围「全部 | 用户」（同上）。 */
  readonly scopeEl: HTMLElement;
  private readonly toolsBox: HTMLInputElement;
  private readonly keys: HTMLElement | null = null;
  private readonly input: HTMLInputElement;
  private readonly head: HTMLElement;
  private readonly list: HTMLElement;
  private withTools = false;
  private gen = 0;
  private rows: Row[] = [];
  private total = 0;
  private selected = -1;
  /** 清单此刻是哪个词、勾没勾工具找出来的（回车时判「再找」还是「下一条」）。 */
  private shown: string | null = null;
  private more: Promise<void> | null = null;
  /** 续页没成时清单尾巴上那一行（续成了 · 重找 · 收起 ⇒ 摘掉）。 */
  private moreFailEl: HTMLElement | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private readonly layer: OverlayHandle = {
    handleEsc: () => {
      this.close();
    },
  };

  constructor(
    private readonly host: FindStripHost,
    private readonly opts: FindStripOptions = {},
  ) {
    this.box = document.createElement("label");
    this.box.className = s.fsBox;
    if (opts.panel) this.box.dataset.layout = "panel";
    this.box.appendChild(icon("search", "compact"));
    this.input = document.createElement("input");
    this.input.type = "search";
    this.input.className = s.fsInput;
    this.input.dataset.role = "find-input";
    const placeholder = opts.panel ? copyText("sessionFind.box.placeholder") : copyText("findStrip.box.placeholder");
    this.input.placeholder = placeholder;
    this.input.setAttribute("aria-label", placeholder);
    this.input.addEventListener("keydown", (e) => this.onKey(e));
    this.input.addEventListener("input", () => this.armAuto());
    this.box.appendChild(this.input);

    this.tools = checkbox(copyText("history.filter.tools"), false, (on) => {
      this.withTools = on;
      if (this.input.value.trim()) void this.run();
    });
    this.toolsBox = this.tools.querySelector("input")!;
    this.scopeEl = segmented<FindScope>({
      items: [
        { key: "all", label: copyText("extPage.filter.all") },
        { key: "user", label: copyText("machineForm.field.user") },
      ],
      current: windowScope,
      label: copyText("sessionFind.scope.label"),
      onChange: (k) => this.setScope(k),
    });
    this.scopeEl.dataset.role = "find-scope";
    // Alt+U · Alt+T：焦点在框 / 范围 / 勾上时（框自己的 keydown 已管；这两格补上）。
    for (const el of [this.scopeEl, this.tools]) el.addEventListener("keydown", (e) => this.onScopeKeys(e));
    this.paintTools();

    this.strip = document.createElement("div");
    this.strip.className = s.fsStrip;
    this.strip.dataset.role = "find-strip";
    if (opts.panel) this.strip.dataset.layout = "panel";
    const bar = document.createElement("div");
    bar.className = s.fsBar;
    this.head = document.createElement("span");
    this.head.className = s.fsHead;
    this.head.dataset.role = "find-head";
    if (opts.panel) {
      const keys = document.createElement("span");
      keys.className = s.fsKeys;
      keys.dataset.role = "find-keys";
      this.keys = keys;
      keys.textContent = copyText("sessionFind.status.keys"); // 带上范围那一键：开的那一刻按当前键位拼（`focus`）
      bar.append(this.head, keys);
      this.setShown(true);
    } else {
      const close = button({
        label: copyText("findStrip.box.close"),
        kind: "icon",
        icon: "close",
        size: "compact",
        hint: copyText("findStrip.box.close"),
        onClick: () => this.close(),
      });
      bar.append(this.head, this.scopeEl, this.tools, close);
      this.setShown(false);
    }
    this.list = document.createElement("div");
    this.list.className = s.fsList;
    this.list.setAttribute("role", "listbox");
    this.list.addEventListener("scroll", () => {
      if (this.list.scrollTop + this.list.clientHeight >= this.list.scrollHeight - 24) void this.loadMore();
    });
    this.strip.append(bar, this.list);
  }

  get isOpen(): boolean {
    return !this.strip.hidden;
  }

  /** `Ctrl+F`：焦点进框、全选（再按一次就是改词）。范围照这扇窗此刻的（别的标签页上换过 ⇒ 这里跟上）。 */
  focus(): void {
    this.syncScope();
    this.paintKeys();
    this.input.focus();
    this.input.select();
  }

  /** 此刻的范围（这扇窗共用那一格）。 */
  get scope(): FindScope {
    return windowScope;
  }

  /** 换范围：词不变、马上重找（不等停顿）。 */
  setScope(k: FindScope): void {
    if (k === windowScope && this.shownScope === k) return;
    windowScope = k;
    this.syncScope();
    this.paintTools();
    if (this.input.value.trim()) void this.run();
  }

  /** 这一条上画的是哪个范围（分段与复选框跟着那一格）。 */
  private shownScope: FindScope = windowScope;

  private syncScope(): void {
    if (this.shownScope === windowScope) return;
    this.shownScope = windowScope;
    // 分段那一组的样子跟上（点那一段 ⇒ 它自己标勾；onChange 回到 setScope，范围已一致 ⇒ 不再找）。
    this.scopeEl.querySelector<HTMLElement>(`[data-key="${windowScope}"]`)?.click();
    this.paintTools();
  }

  /** 「用户」⇒ 含工具那个勾禁用、悬停说为什么（勾着的状态留着）；「全部」⇒ 照常。 */
  private paintTools(): void {
    const user = windowScope === "user";
    this.toolsBox.disabled = user;
    this.tools.title = user ? copyText("sessionFind.tools.userOnly") : "";
    if (user) this.tools.setAttribute("aria-disabled", "true");
    else this.tools.removeAttribute("aria-disabled");
  }

  /** 提示行「↑↓ 或 F3 · Alt+U 用户」（键按当前键位拼；没绑 ⇒ 只留前半）。 */
  private paintKeys(): void {
    if (!this.keys) return;
    const chord = dispatcher.effectiveChord("session.find-scope-user");
    const base = copyText("sessionFind.status.keys");
    this.keys.textContent = chord ? copyText("sessionFind.status.keysScope", { keys: base, scopeKey: KeybindingDispatcher.prettyChord(chord) }) : base;
  }

  /** Alt+U / Alt+T（按当前键位比；组字时不算）⇒ 换范围 / 开关工具，焦点不动。认出了 ⇒ `true`。 */
  private scopeKey(e: KeyboardEvent): boolean {
    if (imeComposing(e)) return false;
    const chord = KeybindingDispatcher.normalizeChord(e);
    if (!chord) return false;
    if (chord === dispatcher.effectiveChord("session.find-scope-user")) {
      e.preventDefault();
      this.setScope(windowScope === "user" ? "all" : "user");
      return true;
    }
    if (chord === dispatcher.effectiveChord("session.find-tools")) {
      e.preventDefault();
      if (windowScope === "user") return true; // 「用户」时不响应
      this.toolsBox.checked = !this.toolsBox.checked;
      this.withTools = this.toolsBox.checked;
      if (this.input.value.trim()) void this.run();
      return true;
    }
    return false;
  }

  private onScopeKeys(e: KeyboardEvent): void {
    this.scopeKey(e);
  }

  /** 按框里的词从头找一次。空 ⇒ 清单清空（就地摆法收起）、不发。 */
  async run(): Promise<void> {
    this.disarm();
    const q = this.input.value.trim();
    const gen = ++this.gen;
    this.rows = [];
    this.total = 0;
    this.selected = -1;
    this.more = null;
    this.moreFailEl = null;
    this.list.replaceChildren();
    if (!q) {
      this.shown = null;
      if (this.opts.panel) this.head.textContent = "";
      else this.close();
      return;
    }
    this.open(copyText("findStrip.status.busy"));
    const key = this.queryKey(q);
    const res = await this.ask(q, 0);
    if (gen !== this.gen) return; // 迟到的旧结果
    this.shown = key;
    if (!res.available) {
      this.head.textContent = copyText("findStrip.status.unavailable", { reason: res.reason });
      return;
    }
    this.total = res.total;
    this.append(res.hits);
    this.sayHead(res);
  }

  /** 选下一条 / 上一条并跳过去（到头绕回）。清单空 ⇒ 什么都不做。 */
  step(delta: number): void {
    const n = this.rows.length;
    if (n === 0) return;
    const i = this.selected < 0 ? (delta > 0 ? 0 : n - 1) : (this.selected + delta + n) % n;
    this.select(i);
    if (i === n - 1) void this.loadMore();
  }

  /** 收起：清单清空、在途那趟作废（框里的词留着）。 */
  close(): void {
    this.disarm();
    if (!this.opts.panel) {
      if (this.isOpen) dispatcher.popOverlay(this.layer);
      this.setShown(false);
    }
    this.gen++;
    this.rows = [];
    this.selected = -1;
    this.shown = null;
    this.moreFailEl = null;
    this.list.replaceChildren();
    if (this.opts.panel) this.head.textContent = "";
  }

  /** 换会话：收起，词也清掉（上一份会话的词对这一份没意义）。 */
  reset(): void {
    this.close();
    this.input.value = "";
  }

  private queryKey(q: string): string {
    return `${windowScope}\u0000${this.withTools ? 1 : 0}\u0000${q}`;
  }

  private async ask(q: string, skip: number): Promise<FindResult> {
    try {
      return await (windowScope === "user" ? this.host.search(q, false, skip, "user") : this.host.search(q, this.withTools, skip));
    } catch (e) {
      return { available: false, reason: saidOf(e), hits: [], total: 0 };
    }
  }

  /** 滚到底 / 走到最后一条：没列完就续下一页（同一时刻只一趟）。 */
  private loadMore(): Promise<void> {
    if (this.more) return this.more;
    if (this.shown === null || this.rows.length >= this.total) return Promise.resolve();
    const q = this.input.value.trim();
    if (this.queryKey(q) !== this.shown) return Promise.resolve();
    const gen = this.gen;
    this.more = this.ask(q, this.rows.length).then((res) => {
      if (gen !== this.gen) return;
      this.more = null;
      if (!res.available) {
        this.moreFailed(res.reason);
        return;
      }
      this.moreFailed(null);
      this.append(res.hits);
      this.sayHead(res);
    });
    return this.more;
  }

  /** 续页没成：清单尾巴上一行写那台那一句 ＋［重试］（点了再续）；`null` ⇒ 摘掉那一行。 */
  private moreFailed(said: string | null): void {
    this.moreFailEl?.remove();
    this.moreFailEl = null;
    if (said === null) return;
    const el = document.createElement("div");
    el.className = s.fsState;
    el.dataset.role = "find-more-failed";
    const t = document.createElement("span");
    t.textContent = said;
    const retry = button({
      label: copyText("front.act.retry"),
      kind: "ghost",
      size: "compact",
      onClick: () => void this.loadMore(),
    });
    retry.addEventListener("mousedown", (e) => e.preventDefault()); // 焦点留在框里
    el.append(t, retry);
    this.list.appendChild(el);
    this.moreFailEl = el;
  }

  /** 结果头照摆那台写好的那一句；那台说可以放宽 ⇒ 旁边给一颗［搜全部］（回「全部」、词不变、马上找、焦点留在框里）。 */
  private sayHead(res: Extract<FindResult, { available: true }>): void {
    if (res.widen) {
      const all = button({
        label: copyText("sessionFind.status.searchAll"),
        size: "compact",
        onClick: () => {
          this.setScope("all");
          this.input.focus();
        },
      });
      all.addEventListener("mousedown", (e) => e.preventDefault());
      this.head.replaceChildren(document.createTextNode(res.head), all);
      return;
    }
    this.head.textContent = res.head;
  }

  private armAuto(): void {
    if (this.opts.autoMs === undefined) return;
    this.disarm();
    // 调度：一次性 —— 停 300ms 自己找（防抖），再输入就清掉重排
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.run();
    }, this.opts.autoMs);
  }

  private disarm(): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }

  private onKey(e: KeyboardEvent): void {
    if (imeComposing(e)) return; // 组字中的回车 / 方向键归输入法
    if (this.scopeKey(e)) return;
    const fresh = this.shown !== null && this.shown === this.queryKey(this.input.value.trim());
    if (e.key === "Enter") {
      e.preventDefault();
      if (fresh && this.rows.length > 0) this.step(e.shiftKey ? -1 : 1);
      else void this.run();
    } else if (e.key === "F3") {
      e.preventDefault();
      this.step(e.shiftKey ? -1 : 1);
    } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && this.rows.length > 0) {
      e.preventDefault();
      this.step(e.key === "ArrowDown" ? 1 : -1);
    } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyF") {
      e.preventDefault();
      this.input.select();
    }
  }

  private open(head: string): void {
    if (!this.opts.panel && !this.isOpen) dispatcher.pushOverlay(this.layer);
    this.setShown(true);
    this.head.textContent = head;
  }

  /** 命中清单露 / 收（`.fsStrip` 写了 display:flex ⇒ CSS 里另有一条 `[hidden]` 把它收住）。 */
  private setShown(on: boolean): void {
    this.strip.hidden = !on;
  }

  private append(hits: FindHit[]): void {
    for (const h of hits) {
      const row = this.hitRow(h, this.rows.length);
      this.rows.push(row);
      this.list.appendChild(row.el);
    }
  }

  private select(i: number): void {
    const prev = this.rows[this.selected];
    if (prev) prev.el.setAttribute("aria-selected", "false");
    this.selected = i;
    const row = this.rows[i];
    if (!row) return;
    row.el.setAttribute("aria-selected", "true");
    row.el.scrollIntoView?.({ block: "nearest" });
    this.jump(row);
  }

  private jump(row: Row): void {
    const landed = this.host.jumpTo(row.hit, row.hit.tool);
    const settle = (el: HTMLElement | null): void => {
      if (el) {
        delete row.el.dataset.unjumpable;
        this.setState(row, null);
      } else {
        row.el.dataset.unjumpable = "1";
        this.setState(row, this.host.unjumpableHint);
      }
    };
    if (!(landed instanceof Promise)) {
      settle(landed);
      return;
    }
    this.setState(row, copyText("sessionFind.jump.pending"), spinner());
    landed.then(settle, (e: unknown) => {
      row.el.dataset.unjumpable = "1";
      const retry = button({
        label: copyText("front.act.retry"),
        kind: "ghost",
        size: "compact",
        onClick: (ev) => {
          ev.stopPropagation();
          this.jump(row);
        },
      });
      this.setState(row, copyText("sessionFind.fetchFailed.line", { reason: e instanceof Error ? e.message : String(e) }), undefined, retry);
    });
  }

  private setState(row: Row, text: string | null, lead?: HTMLElement, tail?: HTMLElement): void {
    row.state.replaceChildren();
    row.state.hidden = text === null;
    if (text === null) return;
    if (lead) row.state.appendChild(lead);
    const t = document.createElement("span");
    t.textContent = text;
    row.state.appendChild(t);
    if (tail) row.state.appendChild(tail);
  }

  private hitRow(h: FindHit, index: number): Row {
    const el = document.createElement("div");
    el.className = s.fsHit;
    el.dataset.role = "find-hit";
    el.setAttribute("role", "option");
    el.setAttribute("aria-selected", "false");
    // 🔴 与「你说过的话」清单行同一条纪律：**不叫 `data-id`**（那个名字在本仓只指「一张渲染出来的消息卡」）。
    el.dataset.hitUuid = h.uuid;
    if (this.opts.meta) {
      const meta = document.createElement("div");
      meta.className = s.fsMeta;
      meta.textContent = h.meta;
      el.appendChild(meta);
    }
    const t = plainSnippet(h);
    const snip = document.createElement("div");
    snip.className = s.fsSnip;
    const mark = document.createElement("mark");
    mark.className = s.fsMark;
    mark.textContent = t.matched;
    snip.append(document.createTextNode(t.before), mark, document.createTextNode(t.after));
    const state = document.createElement("div");
    state.className = s.fsState;
    state.dataset.role = "find-state";
    state.hidden = true;
    el.append(snip, state);
    el.addEventListener("mousedown", (e) => e.preventDefault()); // 焦点留在框里（接着改词 / ↑↓）
    el.addEventListener("click", () => this.select(index));
    return { hit: h, el, state };
  }
}
