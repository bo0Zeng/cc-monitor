/**
 * 〔「一个 store，一个 router」〕**overlay 视图的路由**：顶层视图开还是关，只经这一处（顶栏按钮 · 快捷键 · 命令面板同一口）。
 * 有哪几个视图由各功能在自己的 mount 里登（`register(名字, 视图)`，名字取它栏顶入口的 id）；这里不认识任何一个。
 *
 * 顶栏按钮与快捷键 = 开着就关、关着就开（`toggle`）；命令面板只开不关（`open`）。零 DOM、零 IPC。
 */

/** 一个 overlay 视图要有的三样（这几个视图本来就长这样）。 */
export interface OverlayView {
  isVisible(): boolean;
  open(): unknown;
  close(): void;
}

/** 一个视图的名字：登它的那个功能起的；没登过的名字由 `toggle` / `open` 当场抛（我们自己代码的契约错）。 */
export type OverlayName = string;

export class OverlayRouter {
  private readonly views = new Map<OverlayName, OverlayView>();

  register(name: OverlayName, view: OverlayView): void {
    if (this.views.has(name)) throw new Error(`overlay registered twice: ${name}`); // 我们自己代码的契约错
    this.views.set(name, view);
  }

  private view(name: OverlayName): OverlayView {
    const v = this.views.get(name);
    if (!v) throw new Error(`overlay not registered: ${name}`);
    return v;
  }

  /** 开着 ⇒ 关；关着 ⇒ 开。 */
  toggle(name: OverlayName): void {
    const v = this.view(name);
    if (v.isVisible()) v.close();
    else void v.open();
  }

  /** 只开不关（已经开着 ⇒ 不动）。 */
  open(name: OverlayName): void {
    const v = this.view(name);
    if (!v.isVisible()) void v.open();
  }
}
