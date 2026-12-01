/**
 * 快捷键编辑器 modal overlay。
 *
 * 视觉等同独立小窗口（居中浮窗 + 半透明背景遮罩 + 标题栏 + 关闭按钮 + 阴影），
 * 但实际是前端 fixed-position lightbox —— 复用主题样式、零跨窗口 IPC、瞬开瞬关。
 *
 * ## 行为
 *
 * - 表格按 Category 分组列出所有 Action：动作名 / 当前 chord / 操作按钮
 * - [改] → 行内 inline 录制（"按下你想要的组合键…"），监听一次 keydown 拿 chord
 * - 拿到 chord 后：
 *    - 解绑（Esc / Backspace）→ setOverride(id, null)
 *    - 跟其他 action 冲突 → 弹覆盖确认；点确认 → 旧 action 自动变 null
 *    - 改成 default 一致 → setOverride(id, "")（删覆盖恢复默认）
 *    - 正常自定义 → setOverride(id, chord)
 * - [↺] 单条恢复 default
 * - [全部重置默认] 一键清空所有覆盖
 *
 * ## Esc 例外
 *
 * `overlay.close` (默认 Escape) 改起来要带强警告 —— 改了之后用户只能点 X 关弹层。
 *
 * ## 持久化
 *
 * 每次改动立即落盘，只交这一下前后变了的那几个 id（`setKeybindings`，不整表写回：盘上别的 id 连认不出的都留着）——
 * 没有 [保存/取消] 按钮，模拟 macOS 风格"改即生效"。dispatcher 立刻 rebind，下次按键就走新映射。
 * 打开时照盘上重读一次（`readKeybindings`）：读不成 ⇒ 各键与「全部重置」禁用、提示行说读不成，不写；关掉再开重读。
 */

import {
  ACTIONS,
  CATEGORY_LABEL,
  CATEGORY_ORDER,
  findAction,
  groupByCategory,
  pluginOff,
  type Action,
  type ActionId,
  type Category,
} from "./actions";
import { dispatcher, KeybindingDispatcher, type OverlayHandle } from "./registry";
import { readKeybindings, setKeybindings } from "./store";
// 键位改动落盘后广播，主窗口跨窗热应用（事件名在中立模块，避免与 settings/panel 循环）。
import { emit } from "@tauri-apps/api/event";
import { SETTINGS_APPLIED_EVENT } from "../settings/events";
import { confirmDialog } from "../kit/dialog";
import { failToast } from "../kit/toast";
import { copyText } from "../copy-table";
import { icon } from "../kit/icon";
import { onFeaturesMoved } from "../ui-feature";

export class KeybindingsEditor implements OverlayHandle {
  private overlay: HTMLElement;
  private isOpen = false;
  /** 当前录制中的行的 chord 显示单元；非 null 时按键走录制 handler */
  private recordingCell: HTMLElement | null = null;
  /** 各 action 行的 chord cell + 操作按钮的引用，用于 setOverride 后局部刷新 */
  private rowRefs = new Map<
    ActionId,
    { chordCell: HTMLElement; recordBtn: HTMLButtonElement; resetBtn: HTMLButtonElement }
  >();

  /** 每次改动落盘之后（外面据此实时重数「已改 N 项」）。 */
  private readonly onChange?: () => void;
  /** 表身（各分组那几节）：插件开关一变照它重画。 */
  private body!: HTMLElement;
  /** 录着键时插件开关变了：录完 · 收起录制再重画。 */
  private repaintLater = false;
  /** 这一次打开时盘上那份读不成：各键与「全部重置」禁用、不写（不拿此刻分派器里那份当盘上的整表）。 */
  private readFailed = false;
  /** 顶上那一行：平常是用法说明，读不成时换成读不成那一句。 */
  private hint!: HTMLElement;
  private resetAllBtn!: HTMLButtonElement;

  constructor(opts: { onChange?: () => void } = {}) {
    this.onChange = opts.onChange;
    this.overlay = this.build();
    document.body.appendChild(this.overlay);
    // 各台都不开的插件的动作不列：书一变重画表身（录着键时不打断，录完再补）。覆盖表不动，开回来照旧。
    onFeaturesMoved(() => {
      if (this.recordingCell) this.repaintLater = true;
      else this.paintBody();
    });
  }

  readonly modal = true;

  /** OverlayHandle 接口：Esc 关闭。但不能"覆盖自己（overlay.close）改成 Esc 时绕过" */
  handleEsc(): void {
    if (this.recordingCell) {
      // 录制模式 Esc 在 dispatcher 那边已经截胡走录制 handler，理论到不了这里
      return;
    }
    this.close();
  }

  open(): void {
    if (this.isOpen) return;
    this.isOpen = true;
    this.overlay.classList.add("open");
    dispatcher.pushOverlay(this);
    void this.reload();
  }

  /** 照盘上那份重读：读成了 ⇒ 分派器换成它、表里照它摆、放开；读不成 ⇒ 禁用、提示行说读不成，分派器里生效的那份不动。 */
  private async reload(): Promise<void> {
    try {
      dispatcher.applyOverrides(await readKeybindings());
      this.setReadFailed(false);
    } catch (e) {
      console.warn("[keybindings] 读不到已存的快捷键：", e);
      this.setReadFailed(true);
    }
    if (this.recordingCell) this.repaintLater = true;
    else this.paintBody();
  }

  private setReadFailed(failed: boolean): void {
    this.readFailed = failed;
    this.hint.textContent = failed ? copyText("keybindingEditor.reload.readFailed") : copyText("keybindingEditor.build.intro");
    this.resetAllBtn.disabled = failed;
  }

  close(): void {
    if (!this.isOpen) return;
    // 录制中关 modal 要先取消录制
    if (this.recordingCell) {
      dispatcher.cancelRecording();
      this.cancelInlineRecording();
    }
    this.isOpen = false;
    this.overlay.classList.remove("open");
    dispatcher.popOverlay(this);
  }

  // === DOM ===

  private build(): HTMLElement {
    const overlay = document.createElement("div");
    overlay.className = "kb-editor-overlay";
    overlay.addEventListener("click", (e) => {
      // 点空白遮罩关闭；点 window 内部不关
      if (e.target === overlay) this.close();
    });

    const win = document.createElement("div");
    win.className = "kb-editor-window";
    overlay.appendChild(win);

    // 标题栏
    const titleBar = document.createElement("div");
    titleBar.className = "kb-editor-titlebar";
    const title = document.createElement("span");
    title.className = "kb-editor-title";
    title.textContent = copyText("keys.title.main");
    titleBar.appendChild(title);
    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "kb-editor-close";
    closeBtn.title = copyText("kit.drawer.close");
    closeBtn.textContent = copyText("keybindingEditor.build.close");
    closeBtn.addEventListener("click", () => this.close());
    titleBar.appendChild(closeBtn);
    win.appendChild(titleBar);

    // 提示
    this.hint = document.createElement("div");
    this.hint.className = "kb-editor-hint";
    this.hint.textContent =
      copyText("keybindingEditor.build.intro");
    win.appendChild(this.hint);

    // 表格容器
    this.body = document.createElement("div");
    this.body.className = "kb-editor-body";
    win.appendChild(this.body);
    this.paintBody();

    // 底部
    const footer = document.createElement("div");
    footer.className = "kb-editor-footer";
    const resetAll = document.createElement("button");
    resetAll.type = "button";
    resetAll.className = "kb-editor-reset-all";
    resetAll.textContent = copyText("keybindingEditor.build.resetAll");
    resetAll.addEventListener("click", () => void this.onResetAll());
    this.resetAllBtn = resetAll;
    footer.appendChild(resetAll);
    win.appendChild(footer);

    return overlay;
  }

  /** 表身：按分组列各动作，登它的那个插件各台都不开的不列（[`pluginOff`]）。 */
  private paintBody(): void {
    this.repaintLater = false;
    this.rowRefs.clear();
    this.body.replaceChildren();
    const groups = groupByCategory();
    const ordered = CATEGORY_ORDER; // 单一源头在 actions.ts（漏加会让整组静默消失，那里有测锁）
    for (const cat of ordered) {
      const list = (groups.get(cat) ?? []).filter((a) => !pluginOff(a));
      if (list.length === 0) continue;
      this.body.appendChild(this.buildCategorySection(cat, list));
    }
  }

  private buildCategorySection(cat: Category, actions: Action[]): HTMLElement {
    const section = document.createElement("section");
    section.className = "kb-editor-section";

    const h = document.createElement("h3");
    h.className = "kb-editor-section-title";
    h.textContent = CATEGORY_LABEL[cat];
    section.appendChild(h);

    const table = document.createElement("table");
    table.className = "kb-editor-table";
    const tbody = document.createElement("tbody");
    table.appendChild(tbody);

    for (const a of actions) {
      tbody.appendChild(this.buildActionRow(a));
    }

    section.appendChild(table);
    return section;
  }

  private buildActionRow(action: Action): HTMLElement {
    const tr = document.createElement("tr");
    tr.className = "kb-editor-row";
    tr.dataset.actionId = action.id;
    if (!action.available) tr.classList.add("kb-editor-row-disabled");

    // 动作名
    const nameCell = document.createElement("td");
    nameCell.className = "kb-editor-name";
    nameCell.textContent = action.label;
    tr.appendChild(nameCell);

    // chord 显示单元
    const chordCell = document.createElement("td");
    chordCell.className = "kb-editor-chord";
    chordCell.textContent = KeybindingDispatcher.prettyChord(
      dispatcher.effectiveChord(action.id as ActionId),
    );
    tr.appendChild(chordCell);

    // 操作按钮
    const opCell = document.createElement("td");
    opCell.className = "kb-editor-ops";
    const recordBtn = document.createElement("button");
    recordBtn.type = "button";
    recordBtn.className = "kb-editor-btn-record";
    recordBtn.textContent = copyText("history.rename.action");
    recordBtn.disabled = !action.available || this.readFailed;
    recordBtn.addEventListener("click", () => this.startRecording(action, chordCell));
    opCell.appendChild(recordBtn);

    const resetBtn = document.createElement("button");
    resetBtn.type = "button";
    resetBtn.className = "kb-editor-btn-reset";
    resetBtn.appendChild(icon("reset", "compact"));
    resetBtn.title = copyText("rot.cell.reset");
    resetBtn.setAttribute("aria-label", resetBtn.title);
    resetBtn.disabled = !action.available || this.readFailed;
    resetBtn.addEventListener("click", () => void this.resetOne(action));
    opCell.appendChild(resetBtn);

    tr.appendChild(opCell);

    this.rowRefs.set(action.id as ActionId, { chordCell, recordBtn, resetBtn });
    return tr;
  }

  // === 录制流程 ===

  private startRecording(action: Action, chordCell: HTMLElement): void {
    // 如果有其他行正在录制，先取消
    if (this.recordingCell) {
      dispatcher.cancelRecording();
      this.cancelInlineRecording();
    }
    this.recordingCell = chordCell;
    chordCell.classList.add("kb-editor-recording");
    chordCell.textContent = copyText("keybindingEditor.startRecording.recording");

    dispatcher.startRecording((chord) => {
      // chord = null → Esc/Backspace，意味着「清空 / 解绑」
      this.cancelInlineRecording();
      if (chord === null) {
        void this.applyChord(action, null);
      } else {
        void this.applyChord(action, chord);
      }
    });
  }

  private cancelInlineRecording(): void {
    if (this.recordingCell) {
      this.recordingCell.classList.remove("kb-editor-recording");
      this.recordingCell = null;
    }
    if (this.repaintLater) this.paintBody();
  }

  /**
   * 把 chord 应用到 action：
   *  - chord === null → 解绑（setOverride 为 null）
   *  - chord 命中 default → 删覆盖（setOverride 为空串）
   *  - chord 冲突 → 弹覆盖确认
   *  - 否则 → setOverride 为 chord
   */
  private async applyChord(action: Action, chord: string | null): Promise<void> {
    const id = action.id as ActionId;
    if (this.readFailed) return; // 读不成时不给改（按钮已禁用；录键回调也挡一下）
    const before = dispatcher.exportOverrides();

    if (chord === null) {
      // Esc 改 overlay.close 自己时：强警告
      if (id === "overlay.close") {
        const ok = await confirmDialog({
          title: copyText("keybindingEditor.applyChord.unbindCloseTitle"),
          action: copyText("keybindingEditor.applyChord.unbindAction"),
          body: copyText("keybindingEditor.applyChord.confirmUnbindClose"),
        });
        if (!ok) {
          this.refreshRow(id);
          return;
        }
      }
      dispatcher.setOverride(id, null);
      await this.persist(before);
      this.refreshRow(id);
      return;
    }

    // overlay.close 改成非 Escape 时强警告
    if (id === "overlay.close" && chord !== "Escape") {
      const pretty = KeybindingDispatcher.prettyChord(chord);
      const ok = await confirmDialog({
        title: copyText("keybindingEditor.applyChord.rebindCloseTitle"),
        action: copyText("keybindingEditor.applyChord.rebindAction"),
        body: copyText("keybindingEditor.applyChord.confirmRebindClose", { pretty }),
      });
      if (!ok) {
        this.refreshRow(id);
        return;
      }
    }

    // 冲突检测：这个 chord 现在被谁占着（只算作用范围相交的：主区与栏可以共用一个键）？
    const owner = dispatcher.whoOwns(chord, action.scope);
    if (owner && owner !== id) {
      const ownerAction = findAction(owner);
      const ownerLabel = ownerAction?.label ?? owner;
      const pretty = KeybindingDispatcher.prettyChord(chord);
      const ok = await confirmDialog({
        title: copyText("keybindingEditor.applyChord.overrideTitle", { pretty }),
        action: copyText("rsFilewinBatch.btn.overwrite"),
        body: copyText("keybindingEditor.applyChord.confirmOverride", { pretty, ownerLabel }),
      });
      if (!ok) {
        this.refreshRow(id);
        return;
      }
      // 解绑旧的
      dispatcher.setOverride(owner, null);
      this.refreshRow(owner);
    }

    // 改成跟 default 一致 → 删覆盖让 default 自然生效
    const defChord = action.default;
    if (chord === defChord) {
      dispatcher.setOverride(id, "");
    } else {
      dispatcher.setOverride(id, chord);
    }
    await this.persist(before);
    this.refreshRow(id);
  }

  /** 单条恢复默认：默认键已被别的动作占着 ⇒ 与录新键同一条撞键确认（[`applyChord`]）；默认未绑 ⇒ 直接删覆盖。 */
  private async resetOne(action: Action): Promise<void> {
    if (this.readFailed) return;
    if (action.default !== null) {
      await this.applyChord(action, action.default);
      return;
    }
    const before = dispatcher.exportOverrides();
    dispatcher.setOverride(action.id as ActionId, "");
    await this.persist(before);
    this.refreshRow(action.id as ActionId);
  }

  private async onResetAll(): Promise<void> {
    if (this.readFailed) return;
    const confirm = {
      title: copyText("keybindingEditor.onResetAll.title"),
      action: copyText("rot.cell.reset"),
      body: copyText("keybindingEditor.onResetAll.confirmResetAll"),
    };
    if (!(await confirmDialog(confirm))) return;
    const before = dispatcher.exportOverrides();
    for (const a of ACTIONS) {
      dispatcher.setOverride(a.id as ActionId, "");
    }
    await this.persist(before);
    // 全表刷新
    for (const a of ACTIONS) this.refreshRow(a.id as ActionId);
  }

  private refreshRow(id: ActionId): void {
    const refs = this.rowRefs.get(id);
    if (!refs) return;
    refs.chordCell.textContent = KeybindingDispatcher.prettyChord(
      dispatcher.effectiveChord(id),
    );
  }

  /**
   * 落盘：只交这一下前后变了的那几个 id（`before` 是改之前的覆盖表；这一下删掉的覆盖交 `undefined` ⇒ 删那一条回默认）。
   * 一条没变 ⇒ 不写。
   */
  private async persist(before: Record<string, string | null>): Promise<void> {
    const after = dispatcher.exportOverrides();
    const changes: Record<string, string | null | undefined> = {};
    for (const id of new Set([...Object.keys(before), ...Object.keys(after)])) {
      const was = id in before ? before[id] : undefined;
      const now = id in after ? after[id] : undefined;
      if (was !== now) changes[id] = now;
    }
    if (Object.keys(changes).length === 0) return;
    try {
      await setKeybindings(changes);
      // 编辑器挂在独立设置窗口里，键位改动落盘后广播，主窗口 listen 后
      // applyOverrides 热生效（否则跨窗后「改即生效」退化成要重启）。同窗（本编辑器所在
      // dispatcher）已即时生效，此广播是给**别的**窗口（主窗口）用的。
      void emit(SETTINGS_APPLIED_EVENT);
      this.onChange?.();
    } catch (e) {
      console.warn("[keybindings] persist failed:", e);
      // 不能只记日志：这次改的键位眼下生效、重启就回去，界面得说一句（E §3.3）。
      failToast(copyText("keybindings.persist.failed"), e);
    }
  }
}
