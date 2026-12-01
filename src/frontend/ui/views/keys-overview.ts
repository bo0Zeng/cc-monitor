/**
 * 快捷键一览（`?` · 命令面板「快捷键一览」）：kit 面板形 `sheet`（640 宽）。
 *
 * 顶上标题 ＋ 过滤框（按名字或按键找）；表三列（动作 · 当前键 · 何时生效），按「会话之间 · 当前会话 · 窗口与应用 · 未设键」分组；
 * 底栏一句单键规则 ＋［改快捷键…］（直达设置那一节）［关闭］。Esc / Enter 关。键位一律按当前键位现拼。
 *
 * 归某个功能的那几行登在它自己那份（`features/<f>/*-entries.ts` 的 `keys`，带格名 [`KeysCell`]），这里按功能名与格名挑、接回原位；
 * 这里只写公共的那几行（设置 · 缩放 · 命令面板这类），不写功能的动作 id。
 */
import { dispatcher, KeybindingDispatcher } from "../keybindings/registry";
import { findAction, SCOPE_LABEL, type ActionId, type Scope } from "../keybindings/actions";
import { panelDialog, type PanelHandle } from "../kit/dialog";
import { button } from "../kit/button";
import { icon } from "../kit/icon";
import { kbd } from "../kit/badge";
import { copyText } from "../copy-table";
import { UI_FEATURES } from "../features";
import { pickOn } from "../ui-feature";
import s from "./keys-overview.module.css";

/** 总览里的格名（一格就是一组）：会话之间 · 当前会话 · 标签页栏 · 窗口与应用 · 未设键（先后照 [`groups`]）。 */
export type KeysCell = "between" | "current" | "bar" | "app" | "unbound";

/** 总览里的一行。 */
export interface KeysRow {
  /** 进哪一格（功能登的才要写；公共的那几行由这里摆进格里）。 */
  cell?: KeysCell;
  /** 一行写几个动作的就给那一行自己的名字；单个动作 ⇒ 用动作名。 */
  label?: () => string;
  ids: readonly ActionId[];
  /** `1 – 9` 这种连着的一串：只画头尾。 */
  range?: true;
}

/** 登记处里那个功能登的总览行：经 [`pickOn`] 按功能名与格名挑（那个功能各台都不开 ⇒ 没有这几行）。 */
const featureKeys = (name: string, cell: KeysCell): readonly KeysRow[] => pickOn(UI_FEATURES, (f) => f.keys, name, cell);

/** 总览那几组（每次打开现拼；功能那几行经 [`pickOn`]，那个功能各台都不开 ⇒ 没有）。 */
export function keysGroups(): { title: string; rows: readonly KeysRow[] }[] {
  return [
    {
      title: copyText("keys.group.between"),
      rows: [...featureKeys("sessions", "between"), { ids: ["app.open-command-bar"] }],
    },
    { title: copyText("commandBar.group.current"), rows: featureKeys("sessions", "current") },
    { title: copyText("keys.group.bar"), rows: featureKeys("sessions", "bar") },
    {
      title: copyText("keys.group.app"),
      rows: [
        ...featureKeys("sessions", "app"),
        { ids: ["app.open-settings"] },
        { ids: ["app.keys"] },
        { ids: ["app.toggle-fullscreen"] },
        { ids: ["app.minimize"] },
        { label: () => copyText("keys.row.zoom"), ids: ["app.zoom-in", "app.zoom-out", "app.zoom-reset"] },
        { ids: ["overlay.close"] },
        { ids: ["app.undo"] },
      ],
    },
    {
      title: copyText("keys.group.unbound"),
      rows: [
        { ids: ["behavior.toggle-auto-follow"] },
        { ids: ["behavior.toggle-bring-monitor"] },
        ...featureKeys("bus", "unbound"),
        ...featureKeys("screens", "unbound"),
        { ids: ["app.toggle-tab-bar"] },
        ...featureKeys("sessions", "unbound"),
      ],
    },
  ];
}

function scopeText(scope: Scope, chord: string | null): string {
  return SCOPE_LABEL[KeybindingDispatcher.effectiveScope(scope, chord)];
}

/** 一行此刻的键（现拼）：`[[键…]…]`，每个动作一组；没绑 ⇒ 空组。 */
function chordsOf(row: KeysRow): string[][] {
  if (row.range) {
    const [from, to] = row.ids.map((id) => dispatcher.effectiveChord(id));
    if (!from || !to) return [[]];
    return [[copyText("keys.key.range", { from: KeybindingDispatcher.prettyChord(from), to: KeybindingDispatcher.prettyChord(to) })]];
  }
  return row.ids.map((id) => {
    const c = dispatcher.effectiveChord(id);
    const a = findAction(id);
    const out = c ? [KeybindingDispatcher.prettyChord(c)] : [];
    if (a?.also) out.push(copyText("keys.key.menu"));
    return out;
  });
}

export class KeysOverview {
  private handle: PanelHandle | null = null;
  private list!: HTMLElement;
  private filter!: HTMLInputElement;

  constructor(private readonly host: { editKeys: () => void }) {}

  get isOpen(): boolean {
    return this.handle !== null;
  }

  toggle(): void {
    if (this.handle) this.handle.close();
    else this.open();
  }

  open(): void {
    if (this.handle) return;
    const head = document.createElement("div");
    head.className = s.koHead;
    const h = document.createElement("h2");
    h.className = s.koTitle;
    h.textContent = copyText("keys.title.main");
    const box = document.createElement("label");
    box.className = s.koFilter;
    box.appendChild(icon("search", "compact"));
    this.filter = document.createElement("input");
    this.filter.type = "search";
    this.filter.dataset.role = "keys-filter";
    this.filter.placeholder = copyText("keys.search.placeholder");
    this.filter.setAttribute("aria-label", copyText("keys.search.placeholder"));
    this.filter.addEventListener("input", () => this.render());
    box.appendChild(this.filter);
    head.append(h, box);

    this.list = document.createElement("div");
    this.list.className = s.koList;

    const foot = document.createElement("div");
    foot.className = s.koFoot;
    const note = document.createElement("span");
    note.className = s.koNote;
    note.textContent = copyText("keys.foot.bare");
    const edit = button({
      label: copyText("keys.edit.open"),
      onClick: () => {
        this.handle?.close();
        this.host.editKeys();
      },
    });
    const done = button({ label: copyText("kit.drawer.close"), kind: "primary", onClick: () => this.handle?.close() });
    foot.append(note, edit, done);

    const panel = [head, this.list, foot];
    for (const el of panel) {
      el.addEventListener("keydown", (e) => {
        if (e.key === "Enter" && !e.isComposing && e.target !== edit) {
          e.preventDefault();
          this.handle?.close();
        }
      });
    }
    this.render();
    this.handle = panelDialog({
      label: copyText("keys.title.main"),
      size: "sheet",
      content: panel,
      first: done,
      onClose: () => {
        this.handle = null;
      },
    });
  }

  private render(): void {
    const q = this.filter.value.trim().toLowerCase();
    this.list.replaceChildren();
    for (const g of keysGroups()) {
      const rows = g.rows
        .map((r) => {
          const first = findAction(r.ids[0]);
          const label = r.label?.() ?? first?.label ?? r.ids[0];
          const chords = chordsOf(r);
          return { ids: r.ids, label, chords, scope: first ? scopeText(first.scope, dispatcher.effectiveChord(r.ids[0])) : "" };
        })
        .filter((r) => !q || r.label.toLowerCase().includes(q) || r.chords.flat().some((c) => c.toLowerCase().includes(q)));
      if (rows.length === 0) continue;
      const head = document.createElement("div");
      head.className = s.koGroup;
      head.textContent = g.title;
      this.list.appendChild(head);
      for (const r of rows) {
        const row = document.createElement("div");
        row.className = s.koRow;
        row.dataset.role = "keys-row";
        row.dataset.actions = r.ids.join(" ");
        const name = document.createElement("span");
        name.textContent = r.label;
        const keys = document.createElement("span");
        keys.className = s.koKeys;
        const all = r.chords.filter((c) => c.length > 0);
        if (all.length === 0) {
          const none = document.createElement("span");
          none.className = s.koNone;
          none.textContent = copyText("registry.prettyChord.unbound");
          keys.appendChild(none);
        } else {
          for (const c of all.flat()) keys.appendChild(kbd(c));
        }
        const scope = document.createElement("span");
        scope.className = s.koScope;
        scope.textContent = all.length === 0 ? "" : r.scope;
        row.append(name, keys, scope);
        this.list.appendChild(row);
      }
    }
  }
}
