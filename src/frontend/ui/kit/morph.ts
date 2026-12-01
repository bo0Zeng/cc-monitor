/**
 * 按身份原地画：全界面**只这一处**管「重画之后，人手上正在做的不丢」。
 *
 * - [`place`]：容器的孩子换成这一串（节点由调用方按身份留着）—— 留着的原地不动、次序不对才挪、没了的摘掉；
 *   焦点若被挪丢了（浏览器挪节点会失焦）还回去。面板按身份留节点的（任务 · agent · 网格 · 标签栏）都调它。
 * - [`morph`]：整棵重画的（设置各页 · 编辑浮层 · 历史列表 · 轮换板）把新树交给它：新树整棵换进来，但**正打着字的那一格**
 *   （焦点所在 · 或改过没交：值不等于画出来时的值）把人手上的值 · 光标 · 焦点搬到新树里同一格上。认同一格靠 `data-key`
 *   （新旧树里同一个 `data-key`、同一种元素）；新树里没有那个身份了 ⇒ 那一格跟着没。焦点在别的东西上（一行 · 一颗按钮）⇒
 *   新树里同一个 `data-key` 的那一个接过焦点（焦点在它里面也算：认最近的那个带 `data-key` 的祖先）。
 * - [`whenFree`]：手上按着 host 里一格、或有弹层锚在 host 里 ⇒ 这一次画等放开再补（`morph` · `place` 整次走它；自己整块重画的也走它）。
 *   收推送 · 钟点重画的面板，换掉的那一块里有能按的（按钮 · 可点的行 · 勾 · 可点的容器里的字与徽标）⇒ 换内容经 `morph` / `place`，
 *   不自己 `replaceChildren`；换上之后才做得的交 `then`。
 *
 * 为什么搬值、不留旧节点：新树里的按钮 · 回调认的是新树里那一格（闭包捕获的是新画的节点与新那份数据），留旧节点 ⇒
 * 同一行的［发送］读到的是没人打过字的那一格，改完交上去的是旧那份表单。画出来时的值记在 `defaultValue` 上（基准）。
 *
 * 判据：`tests/frontend/ui/kit/morph.vitest.ts`；别处不许自己再写一份（`tests/frontend/ui/morph-only.vitest.ts`）。
 */

/**
 * 容器 `host` 的孩子换成 `items`（按这个次序）。手上按着 · 弹层开着时等放开再摆（[`whenFree`]，同 `morph`）；
 * `then` ⇒ 摆上之后才做得的：跟摆同一下做，摆延后它也跟着延后。
 */
export function place(host: Element, items: readonly Node[], opts: { then?: () => void } = {}): void {
  whenFree(
    host,
    () => {
      arrange(host, items);
      opts.then?.();
    },
    items,
  );
}

function arrange(host: Element, items: readonly Node[]): void {
  const focused = document.activeElement;
  const hadFocus = focused instanceof HTMLElement && host.contains(focused);
  let cur: ChildNode | null = host.firstChild;
  for (const n of items) {
    if (n === cur) cur = cur.nextSibling;
    else host.insertBefore(n, cur);
  }
  while (cur) {
    const next: ChildNode | null = cur.nextSibling;
    cur.remove();
    cur = next;
  }
  if (hadFocus) refocus(focused, null);
}

type Field = HTMLInputElement | HTMLTextAreaElement;

const FIELDS = "input[data-key], textarea[data-key]";
const isField = (e: Element): e is Field => e instanceof HTMLInputElement || e instanceof HTMLTextAreaElement;
const isCheck = (f: Field): f is HTMLInputElement => f instanceof HTMLInputElement && (f.type === "checkbox" || f.type === "radio");
const idOf = (f: Field): string => `${f.tagName}\u0000${f.dataset.key}`;

/** 人手上那一格的值（勾选框是勾没勾）。 */
type Held = { checked?: boolean; value?: string; sel: [number, number] | null };

function hold(f: Field): Held {
  if (isCheck(f)) return { checked: f.checked, sel: null };
  return { value: f.value, sel: selectionOf(f) };
}

/** 记下画出来时的值（之后跟它比，就知道人改没改过）。 */
function stamp(f: Field): void {
  if (isCheck(f)) f.defaultChecked = f.checked;
  else f.defaultValue = f.value;
}

/** 改过没交：值不等于画出来时的值。 */
function dirty(f: Field): boolean {
  if (isCheck(f)) return f.checked !== f.defaultChecked;
  return f.value !== f.defaultValue;
}

function put(f: Field, h: Held): void {
  if (isCheck(f) && h.checked !== undefined) f.checked = h.checked;
  else if (h.value !== undefined) f.value = h.value;
}

/*
 * 重画等手：按下到松开之间那一格（连它的祖先）被摘下过，浏览器就不把这一下算成点；弹层（kit 菜单 · 浮层面板，挂在 body 上）
 * 开着时锚点被换掉，它就跟丢了。所以 host 里有按着的元素、或有登着的弹层锚点时，这一次画先记下（同一个 host 只留最后一份），
 * 放开之后下一拍补画（松开这一下的 click · change 先派到原来那一格上）。按着：主键 pointerdown 记下，pointerup（落在哪都算）·
 * pointercancel · 窗口失焦 · 主键没按着的 pointermove 放开（滚动条上按下拖完，Chromium 不一定派 pointerup）。弹层：开时 [`holdOpen`]
 * 登锚点、关时放开。只认 host 的子孙：按在 host 自己身上（它的滚动条 · 空白处）换孩子摘不掉它，照画 —— 不然拖着虚拟列表的滚动条，
 * 滚出来的那一窗画不上去。
 * 判据：`tests/frontend/ui/kit/morph.vitest.ts`「按着的那一格 · 开着的弹层所在那一格不被换掉」。
 */
let pressed: Element | null = null;
const anchors = new Set<Element>();
const owed = new Map<Element, { paint: () => void; keep: readonly Node[] }>();

/**
 * 推后过几次 · 补画过几次：只给判据读（截图台核「按着时来的推送真被推后、松手后真补上」），不改行为。
 */
export const deferTally = { deferred: 0, caughtUp: 0 };

const inside = (host: Element, e: Element): boolean => e !== host && host.contains(e);
/** 锚点在新的那一份里留着（调用方原样交回的节点或它里面）⇒ 换完它还在页里，弹层跟得住，不算。 */
const busyIn = (host: Element, keep: readonly Node[]): boolean =>
  (pressed !== null && inside(host, pressed)) || [...anchors].some((a) => inside(host, a) && !keep.some((k) => k.contains(a)));

/** 放开了：下一拍把记下的那几份补画（那时还被手按着的照旧等）。 */
function release(): void {
  // 调度：一次性 —— 松开 · 弹层收起之后，同一下的 click · change 派完了再补画
  setTimeout(() => {
    for (const [host, { paint, keep }] of [...owed]) {
      // 容器已摘下（画它的那一方不再要它）：那一份作废，不把别处的节点挪进一个不在页里的容器。
      if (!host.isConnected) {
        owed.delete(host);
        continue;
      }
      if (busyIn(host, keep)) continue;
      owed.delete(host);
      deferTally.caughtUp++;
      paint();
    }
  }, 0);
}

if (typeof document !== "undefined") {
  document.addEventListener(
    "pointerdown",
    (e) => {
      if (e.button === 0 && e.target instanceof Element) pressed = e.target;
    },
    true,
  );
  const up = (): void => {
    if (pressed === null) return;
    pressed = null;
    release();
  };
  document.addEventListener("pointerup", up, true);
  document.addEventListener("pointercancel", up, true);
  document.addEventListener(
    "pointermove",
    (e) => {
      if (pressed !== null && (e.buttons & 1) === 0) up();
    },
    true,
  );
  window.addEventListener("blur", up);
}

/** 弹层开着：锚点 `anchor` 所在那一格的重画等它关（回的函数在关时调）。 */
export function holdOpen(anchor: Element): () => void {
  anchors.add(anchor);
  let done = false;
  return () => {
    if (done) return;
    done = true;
    anchors.delete(anchor);
    release();
  };
}

/**
 * 画 `host`：手上按着它里面的一格、或有弹层锚在它里面 ⇒ 记下，放开之后补画（只补最后一份）；否则当场画。
 * `keep` ＝ 这一次画完还留在页里的节点（新的那一份）：锚点在它们里面的不用等。
 */
export function whenFree(host: Element, paint: () => void, keep: readonly Node[] = []): void {
  if (busyIn(host, keep)) {
    owed.set(host, { paint, keep });
    deferTally.deferred++;
    return;
  }
  owed.delete(host);
  paint();
}

/**
 * `host` 的孩子换成新树 `fresh`；正打着字的那几格把值搬过去（见文件头）。手上按着 · 弹层开着时等放开再换（[`whenFree`]）。
 * `keepScroll` ⇒ 换完把 `host` 的滚动位置还回去；`fallback` ⇒ 焦点原在里面、新树里找不到同一个身份时交给它；
 * `then` ⇒ 换上新树之后才做得的（照新树标行 · 设 tabIndex · 换容器的 class）：跟换树同一下做，换树延后它也跟着延后。
 */
export function morph(host: Element, fresh: readonly Node[], opts: { keepScroll?: boolean; fallback?: HTMLElement; then?: () => void } = {}): void {
  whenFree(
    host,
    () => {
      swap(host, fresh, opts);
      opts.then?.();
    },
    fresh,
  );
}

function swap(host: Element, fresh: readonly Node[], opts: { keepScroll?: boolean; fallback?: HTMLElement }): void {
  const focused = document.activeElement instanceof HTMLElement && host.contains(document.activeElement) ? document.activeElement : null;
  const held = new Map<string, Held>();
  for (const f of host.querySelectorAll<Field>(FIELDS)) if (f === focused || dirty(f)) held.set(idOf(f), hold(f));
  const focusId = focused && isField(focused) && focused.dataset.key !== undefined ? idOf(focused) : null;
  const focusKey = focused?.closest<HTMLElement>("[data-key]")?.dataset.key;
  const top = host.scrollTop;
  let take: HTMLElement | null = null;
  for (const n of fresh) {
    if (!(n instanceof Element)) continue;
    for (const f of [...(isField(n) && n.dataset.key !== undefined ? [n] : []), ...n.querySelectorAll<Field>(FIELDS)]) {
      if (host.contains(f)) continue; // 调用方留着的旧节点：值 · 基准都是它自己的
      stamp(f);
      const h = held.get(idOf(f));
      if (h) put(f, h);
      if (focusId !== null && idOf(f) === focusId) take = f;
    }
  }
  host.replaceChildren(...fresh);
  if (opts.keepScroll) host.scrollTop = top;
  if (!focused) return;
  if (host.contains(focused)) return refocus(focused, focusId === null ? null : (held.get(focusId)?.sel ?? null)); // 调用方把那个节点本身留在新树里了
  if (take) return refocus(take, held.get(focusId!)?.sel ?? null);
  // 焦点在一个不是输入框的上面（一行 · 一颗按钮）⇒ 新树里同一个身份的那一个接过焦点。
  const next = focusKey === undefined ? null : [...host.querySelectorAll<HTMLElement>("[data-key]")].find((e) => e.dataset.key === focusKey);
  if (next) refocus(next, null);
  else if (opts.fallback) refocus(opts.fallback, null);
}

function selectionOf(f: Field): [number, number] | null {
  try {
    return f.selectionStart === null || f.selectionEnd === null ? null : [f.selectionStart, f.selectionEnd];
  } catch {
    return null; // 不支持选区的那几种 input（number · email …）
  }
}

function refocus(el: HTMLElement, sel: [number, number] | null): void {
  if (!el.isConnected) return;
  if (document.activeElement !== el) el.focus({ preventScroll: true });
  if (sel && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) {
    try {
      el.setSelectionRange(sel[0], sel[1]);
    } catch {
      // 同上
    }
  }
}
