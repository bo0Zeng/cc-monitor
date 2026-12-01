/**
 * 标签页那几份判据（`tabs*.vitest.ts` · `tab-bar-*.vitest.ts` · `tab-groups-backend.vitest.ts`）共用的夹具：起真 `TabManager` · 拆开后各样东西的新家 ·
 * 组的后端替身 · 几个小工具。替身（`vi.mock` 的工厂）住 `tabs-rig-mocks.ts`，各份判据自己写 `vi.mock` 指过去。
 * 引进来时顺带：这一份里的会话都当 claude 会话（`ensureTab` 补 `agent`）· 恢复菜单问账号的口装上 · 键位派发起好（同主窗口启动时）。
 */
import { owned } from "../../test-support/owned-tab-manager.ts";
import type { UsageFact } from "../../../src/frontend/ui/features/sessions/session-reads";
import { openSession } from "../../../src/frontend/ui/features/sessions/launch/session-open";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import type { BarRow } from "../../../src/frontend/ui/generated/sessions/BarRow";
import type { BarTo } from "../../../src/frontend/ui/generated/sessions/BarTo";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { GroupBook, type GroupCall } from "../../../src/frontend/ui/features/sessions/group-book";
import type { GroupsRead } from "../../../src/frontend/ui/generated/sessions/GroupsRead";
import type { GroupsWriteReq } from "../../../src/frontend/ui/generated/sessions/GroupsWriteReq";
import type { SessionsBatchReq } from "../../../src/frontend/ui/generated/files/SessionsBatchReq";
import type { MemberFacts } from "../../../src/frontend/ui/generated/sessions/MemberFacts";
import type { Patch } from "../../../src/frontend/ui/generated/sessions/Patch";
import { announced, goldenFace } from "../../test-support/session-faces";
import type { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";
import type { TabBarView } from "../../../src/frontend/ui/features/sessions/tab-bar-view";
import type { TabBarDrag } from "../../../src/frontend/ui/features/sessions/tab-bar-drag";
import type { TabBarPrefs } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import { type TabStreamView } from "../../../src/frontend/ui/features/sessions/tab-stream-view";
import type { TabSessionActions } from "../../../src/frontend/ui/features/sessions/tab-session-actions";
import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";
import { PORTS } from "../../../src/frontend/ui/features/ports";
import { installPorts } from "../../../src/frontend/ui/feature-ports";
import { vi, onTestFinished } from "vitest";


/** 落点：插到 `sid` 之前。 */
export const before = (sid: string, origin: string = LOCAL): BarTo => ({ is: "before", item: { machine: origin, sid } });

/** 落点：顶层末尾。 */
export const END: BarTo = { is: "top" };


/**
 * 钉住钟面（`performance.now` 恒定，这一条结束还原）：要逐字比「这一问交了多少期限」（`leftMs`）的判据用。
 * 期限是造的那一刻起算、过线那一刻现算剩下的；真钟下两刻之间被 GC / 调度停几毫秒，交出去的数就少几毫秒
 * （10-07 负载下红过：同一段问两次，两次的 `leftMs` 差了一档）。
 */
export function pinClock(): void {
  const clock = vi.spyOn(performance, "now").mockReturnValue(1_000_000);
  onTestFinished(() => clock.mockRestore());
}


// 这一份里的会话都是 claude 会话：建好 tab 就当它的会话事实（`agent`）已经到了 —— 恢复 / 接回 / 选号要知道是哪一家，
//   事实没到之前那几项灰着的那一形另有判据（下面「还不知道是哪一家」那一组）。
export const realEnsureTab = TabManager.prototype.ensureTab;

TabManager.prototype.ensureTab = function (this: TabManager, ...args: Parameters<TabManager["ensureTab"]>) {
  const t = realEnsureTab.apply(this, args);
  if (t.agent === null && !(globalThis as { __keepAgentUnknown?: boolean }).__keepAgentUnknown) t.agent = "claude";
  return t;
};


/** 会话事实里的一格 usage（上限由后端定：这里按「判不出 ⇒ 1M」那一形造）。 */
export const usageOf = (promptTokens: number, model: string | null): UsageFact => ({
  model,
  limit: 1_000_000,
  percent: null,
  contextText: `核心·${promptTokens}`,
  contextTone: "plain",
  promptTokensText: `核心·${promptTokens}`,
  limitText: "核心·1M",
  limitFromText: null,
});


// 恢复菜单经各窗起步时装的口问账号：替身摆好之后照窗口那样装上。
installPorts(PORTS);


// Esc 只经层栈那一处（改名框 · 浮层都是一层）：整份起派发（同主窗口启动时；再起一次不重挂）。
dispatcher.applyOverrides({});

dispatcher.start();


// `TabManager` 拆开之后各样东西住各自的家（store · tab 栏视图 · 拖拽 · 落盘偏好 · 流视图 · 会话动作）。
// 判据**直接指向新家**；`TabManager` 上不再为旧判据留同名转交。TS 的 `private` 只在编译期，运行时这几个字段就在实例上。仅测试用。
export interface TMHomes {
  store: TabStore;
  bar: TabBarView;
  dragger: TabBarDrag;
  prefs: TabBarPrefs;
  view: TabStreamView;
  actions: TabSessionActions;
}

export const home = (tm: TabManager): TMHomes => tm as unknown as TMHomes;

/** 交给那台的每一问 `session-open`：`[哪台, 请求]`。 */
export const opens = (): unknown[][] => vi.mocked(openSession).mock.calls.map((c) => [c[0], c[1]]);
/**
 * 摆一份分组（只画、不经组的账写）：照给的组与这扇窗开着的 tab 拼一份组的账读回来的样子（`bar`：组照第一个组员的位置、
 * 组员挨着；没列到的 tab 散在顶层、照开的先后），交给栏去画。`tabs` 里的 sid 必须已经在栏里。
 */
export function setGroups(tm: TabManager, groups: { id: string; name: string; tabs?: string[]; kind?: "user" | "hidden"; collapsed?: boolean }[]): void {
  const store = home(tm).store;
  const groupOf = new Map<string, string>();
  for (const g of groups) for (const sid of g.tabs ?? []) groupOf.set(sid, g.id);
  const bar: BarRow[] = [];
  const seen = new Set<string>();
  const line = (sid: string, indent: number, group?: string): BarRow => {
    const t = store.tabs.get(sid)!;
    return { is: "tab", origin: t.origin, sid, indent, ...(group !== undefined ? { group } : {}), pinned: t.pinned, face: t.face ?? goldenFace("unclear"), facts: { title: t.title, cwd: t.projectDir, record: t.parentPath || null, account: null, bg: t.background, at: null } };
  };
  const hidden = groups.filter((g) => g.kind === "hidden").map((g) => g.id);
  const emit = (gid: string): void => {
    seen.add(gid);
    bar.push({ is: "group", id: gid, indent: 0, folded: false });
    for (const g of groups) if (g.id === gid) for (const sid of g.tabs ?? []) bar.push(line(sid, 1, gid));
  };
  for (const sid of store.orderedIds) {
    const gid = groupOf.get(sid);
    if (gid === undefined) bar.push(line(sid, 0));
    else if (!seen.has(gid) && !hidden.includes(gid)) emit(gid);
  }
  for (const g of groups) if (!seen.has(g.id) && (g.tabs ?? []).length > 0 && !hidden.includes(g.id)) emit(g.id);
  for (const gid of hidden) emit(gid);
  const read: GroupsRead = {
    groups: groups.map((g) => ({ id: g.id, kind: g.kind ?? "user", can: { rename: YES, dissolve: YES, nest: YES }, name: g.name, title: g.name, made: 0, named: 0, known: { is: "now" }, depth: 1, into: [], members: [], counts: [] })),
    pinned: [],
    machines: [],
    bar,
  };
  const book = drawn.get(tm) ?? new GroupBook(async () => read as never, 0);
  (book as unknown as { last: GroupsRead }).last = read;
  if (!drawn.has(tm)) {
    drawn.set(tm, book);
    tm.attachGroups(book);
  } else (home(tm).prefs as unknown as { applyRead(): void }).applyRead();
  const folded = groups.filter((g) => g.collapsed).map((g) => g.id);
  if (folded.length > 0) void home(tm).prefs.setCollapsed(folded, true);
}
const drawn = new WeakMap<TabManager, GroupBook>();
const YES = { can: "yes" } as const;

/** 开着的菜单里写着 `label` 的那一项。 */
export function groupMenuItem(label: string): HTMLElement {
  const it = [...document.body.querySelectorAll<HTMLElement>("[role=menu] [role^=menuitem]")].find((b) => b.textContent?.startsWith(label));
  if (!it) throw new Error(`菜单里没有「${label}」`);
  return it;
}

/** 组 `gid` 里此刻有谁（按栏里的顺序）。 */
export function membersOf(tm: TabManager, gid: string): string[] {
  return home(tm).bar.visibleOrder().filter((sid) => home(tm).store.tabs.get(sid)?.group === gid);
}

/** 拖这几个 tab（照这扇窗认得的台）到 `to`。 */
export function dropTabs(tm: TabManager, sids: string | readonly string[], to: BarTo): void {
  const list = typeof sids === "string" ? [sids] : sids;
  home(tm).dragger.drop({ is: "tabs", items: list.map((sid) => ({ machine: home(tm).store.tabs.get(sid)?.origin ?? LOCAL, sid })) }, to);
}


type Note = { origin: string; sid: string; groups: string[]; pinned: boolean; dismissed: boolean; facts: MemberFacts };

/**
 * 组的后端替身（照 `history/groups.rs` · `face_core::bar` 那几条的形状、只做判据要的）：组跟着组员走——有组员才读得出那一组（名字取最新那份），
 * 组员与固定是会话注解（住会话那台）；建组只起 id，进组带记录，改名 · 解散只交组 id（解散回撤销那几问）。
 * 栏（`bar`）：账上记过的会话（组员 · 固定 · 拖过 · 用 `note` 登过的）照固定的在前、再照记下的先后排，组落在它第一个组员那一格、组员挨着；关掉的不在栏上。
 * 拖动（`bar_move`）照意图改组员与先后；关掉（`dismiss`）取消固定、下栏；嵌套（`nest`）改父组。`calls` 记下每一问 `[哪台, 命令, 入参]`。
 */
export function groupBackend(): {
  book: GroupBook;
  calls: Array<[string, string, unknown]>;
  note: (origin: string, sid: string) => Note;
  group: (id: string, name: string) => void;
  /** 那台那几条在栏上的先后（本机的；没列到的照原先后排在后面）——替身里的先后就是记下的先后。 */
  arrange: (sids: readonly string[]) => void;
  connect: (tm: TabManager) => Promise<void>;
  /** 那台拒固定 / 取消固定那一问（`history-annotate {pinned}`）· 拒写组那一问（`groups-write`）。 */
  refuse: { pin: boolean; group: boolean };
} {
  const refuse = { pin: false, group: false };
  const groups: Array<{ id: string; name: string; named: number; parent?: string }> = [];
  const notes = new Map<string, Note>();
  const calls: Array<[string, string, unknown]> = [];
  let made = 0;
  const keyOf = (origin: string, sid: string): string => `${origin}\n${sid}`;
  const note = (origin: string, sid: string): Note => {
    const k = keyOf(origin, sid);
    let m = notes.get(k);
    if (!m) {
      m = { origin, sid, groups: [], pinned: false, dismissed: false, facts: { title: `标题-${sid}`, cwd: `/w/${sid}`, record: `/p/${sid}.jsonl`, account: null, bg: false, at: null } };
      notes.set(k, m);
    }
    return m;
  };
  const row = (m: Note): GroupsRead["pinned"][number] => ({ origin: m.origin, sid: m.sid, pinned: m.pinned, face: goldenFace("ended"), facts: m.facts });
  const membersOfGroup = (id: string): Note[] => [...notes.values()].filter((m) => m.groups.includes(id));
  const live = (): typeof groups => groups.filter((g) => membersOfGroup(g.id).length > 0 || groups.some((c) => c.parent === g.id));
  /** 一条画在哪一组：账上它直属的头一组（照建的先后）。 */
  const placed = (m: Note): string | undefined => groups.find((g) => m.groups.includes(g.id))?.id;
  const lay = (): BarRow[] => {
    const on = [...notes.values()].filter((m) => !m.dismissed);
    on.sort((a, b) => Number(b.pinned) - Number(a.pinned));
    const out: BarRow[] = [];
    const depthOf = (gid: string | undefined): number => (gid === undefined ? 0 : 1 + depthOf(groups.find((g) => g.id === gid)?.parent));
    const inTree = (gid: string | undefined, root: string): boolean => gid !== undefined && (gid === root || inTree(groups.find((g) => g.id === gid)?.parent, root));
    const emit = (container: string | undefined): void => {
      const items: Array<{ at: number; tab?: Note; group?: string }> = [];
      on.forEach((m, i) => {
        if (placed(m) === container) items.push({ at: i, tab: m });
      });
      for (const g of live().filter((x) => x.parent === container)) {
        const at = on.findIndex((m) => inTree(placed(m), g.id));
        if (at >= 0) items.push({ at, group: g.id });
      }
      items.sort((a, b) => a.at - b.at);
      for (const it of items) {
        if (it.tab) {
          const m = it.tab;
          out.push({ is: "tab", origin: m.origin, sid: m.sid, indent: depthOf(container), ...(container !== undefined ? { group: container } : {}), pinned: m.pinned, face: goldenFace("ended"), facts: m.facts });
        } else {
          out.push({ is: "group", id: it.group!, indent: depthOf(container), folded: false });
          emit(it.group);
        }
      }
    };
    emit(undefined);
    return out;
  };
  const read = (): GroupsRead => ({
    groups: live().map((g) => ({
      id: g.id,
      kind: "user" as const,
      can: { rename: { can: "yes" as const }, dissolve: { can: "yes" as const }, nest: { can: "yes" as const } },
      name: g.name,
      title: g.name,
      made: 0,
      named: g.named,
      known: { is: "now" },
      ...(g.parent !== undefined ? { parent: g.parent } : {}),
      depth: 1,
      into: live().filter((x) => x.id !== g.id).map((x) => x.id),
      members: membersOfGroup(g.id).map(row),
      counts: [],
    })),
    pinned: [...notes.values()].filter((m) => m.pinned).map(row),
    machines: [],
    bar: lay(),
  });
  /** 把这几条挪到 `at` 那一条之前（`null` ⇒ 最后）：替身里的先后就是记下的先后。 */
  const reorder = (moving: Note[], at: Note | null): void => {
    const rest = [...notes.values()].filter((m) => !moving.includes(m));
    const i = at === null ? rest.length : rest.indexOf(at);
    const next = [...rest.slice(0, i), ...moving, ...rest.slice(i)];
    notes.clear();
    for (const m of next) notes.set(keyOf(m.origin, m.sid), m);
  };
  const call: GroupCall = async (origin, cmd, req) => {
    calls.push([origin, cmd, req]);
    if (cmd === "groups-read") return read() as never;
    if (cmd === "sessions-batch") {
      const { op, items } = req as SessionsBatchReq;
      if (refuse.group) throw new Error("那台拒了写组-乙");
      if (typeof op !== "object" || !("move" in op)) throw new Error(`没料到的一批：${JSON.stringify(op)}`);
      const { join, leave } = op.move;
      for (const it of items) {
        const m = note(it.machine, it.sid);
        if (leave != null) m.groups = m.groups.filter((g) => g !== leave);
        if (join != null) {
          if (!m.groups.includes(join.id)) m.groups.push(join.id);
          const had = groups.find((g) => g.id === join.id);
          if (!had) groups.push({ id: join.id, name: join.name, named: join.named });
          else if (join.named > had.named) Object.assign(had, { name: join.name, named: join.named });
        }
      }
      return { results: [], said: "", failed: false, lines: [], copyDetail: "", windows: [], undo: [] } as never;
    }
    if (cmd === "groups-write") {
      const r = req as GroupsWriteReq;
      if (refuse.group) throw new Error("那台拒了写组-乙");
      if (r.op === "make" || r.op === "make_for") {
        made += 1;
        return { is: "made", id: `g${made}`, name: r.op === "make" ? r.name : `分组 ${made}`, made, named: made } as never;
      }
      if (r.op === "dismiss") {
        for (const it of r.items) Object.assign(note(it.machine, it.sid), { pinned: false, dismissed: true });
        return { is: "placed", missed: [] } as never;
      }
      if (r.op === "bar_move") {
        const what = r.what;
        const moving = what.is === "tabs" ? what.items.map((it) => note(it.machine, it.sid)) : [...notes.values()].filter((m) => placed(m) === what.id);
        const to = r.to;
        const target = to.is === "before" || to.is === "after" || to.is === "onto" ? note(to.item.machine, to.item.sid) : null;
        let join: string | undefined = to.is === "into" ? to.group : target ? placed(target) : undefined;
        let fresh: { id: string; name: string; made: number; named: number } | undefined;
        if (to.is === "onto") {
          made += 1;
          fresh = { id: `g${made}`, name: `分组 ${made}`, made, named: made };
          groups.push({ id: fresh.id, name: fresh.name, named: made, ...(join !== undefined ? { parent: join } : {}) });
          join = fresh.id;
          target!.groups = [...target!.groups.filter((g) => g !== placed(target!)), fresh.id];
        }
        if (r.what.is === "group") {
          const g = groups.find((x) => x.id === (r.what as { id: string }).id)!;
          if (join === undefined) delete g.parent;
          else if (join !== g.id) g.parent = join;
        } else for (const m of moving) m.groups = [...m.groups.filter((g) => g !== placed(m)), ...(join !== undefined ? [join] : [])];
        const list = [...notes.values()].filter((m) => !moving.includes(m));
        const anchor = to.is === "before" ? target : to.is === "after" || to.is === "onto" ? (list[list.indexOf(target!) + 1] ?? null) : null;
        reorder(moving, anchor);
        return { is: "placed", missed: [], ...(fresh ? { made: fresh } : {}) } as never;
      }
      if (r.op === "nest") {
        const g = groups.find((x) => x.id === r.id)!;
        const was = g.parent;
        if (r.into === undefined) delete g.parent;
        else g.parent = r.into;
        return { is: "sent", id: r.id, missed: [], undo: [], regroup: [was === undefined ? { op: "nest", id: r.id } : { op: "nest", id: r.id, into: was }] } as never;
      }
      const g = groups.find((x) => x.id === r.id);
      if (r.op === "rename" && g) Object.assign(g, { name: r.name, named: g.named + 1 });
      // 解散：本机后端自己定发给哪几片（有这组的每一片）；回撤销那几问：用原记录进回去，同一个 id。
      const undo: SessionsBatchReq[] = [];
      if (r.op === "dissolve") {
        const off = membersOfGroup(r.id);
        for (const m of off) m.groups = m.groups.filter((x) => x !== r.id);
        if (g && off.length > 0) undo.push({ op: { move: { join: { id: g.id, name: g.name, made: 0, named: g.named }, leave: null } }, items: off.map((m) => ({ machine: m.origin, sid: m.sid })) });
      }
      return { is: "sent", id: r.id, missed: [], undo } as never;
    }
    const { sid, patch } = req as { sid: string; patch: Patch };
    const m = note(origin, sid);
    if (patch.pinned != null && refuse.pin) throw new Error("那台拒了固定-甲");
    if (patch.pinned != null) m.pinned = patch.pinned;
    return { entry: {}, prev_title: null } as never;
  };
  const book = new GroupBook(call, 0);
  return {
    book,
    calls,
    note,
    group: (id, name) => void groups.push({ id, name, named: 0 }),
    arrange: (sids) => {
      const first = sids.map((s) => note(LOCAL, s));
      reorder(first, [...notes.values()].find((m) => !first.includes(m)) ?? null);
    },
    refuse,
    connect: async (tm) => {
      // 这扇窗开着的都是那台账上的会话（在栏上）：照开的先后登一遍。
      for (const sid of home(tm).store.orderedIds) note(home(tm).store.tabs.get(sid)!.origin, sid);
      tm.attachGroups(book);
      await book.again();
    },
  };
}

/** 写都是交出去不等的（先改内存再交那台）⇒ 看替身之前把那几跳跑完（推送重问也在里面）。 */
export const settleGroups = async (): Promise<void> => {
  for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0));
};


export function makeTM(): TabManager {
  document.body.innerHTML = "";
  const barEl = document.createElement("div");
  const streamRootEl = document.createElement("div");
  document.body.append(barEl, streamRootEl);
  return owned(announced(new TabManager(barEl, streamRootEl)));
}


/** 这个 tab 的悬停卡（标签页栏的 `hoverCard`；取代原先挂在按钮上的原生 title）。 */
export function cardOf(tm: TabManager, sid: string): HTMLElement | null {
  return (tm as unknown as { bar: { hoverCard(sid: string): HTMLElement | null } }).bar.hoverCard(sid);
}


/** 悬停卡逐行的字（第一行是标题全名）。 */
export function cardText(tm: TabManager, sid: string): string {
  const c = cardOf(tm, sid);
  return c ? [...c.children].map((x) => x.textContent ?? "").join("\n") : "";
}


export const flushMicro = (): Promise<void> => new Promise((r) => setTimeout(r, 0));
