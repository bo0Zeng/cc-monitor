/**
 * 「账号」面板（右侧抽屉）：状态栏账号按钮 · 右键「账号…」· 会话头 ⋯ 三处开的同一个。
 * 只管这条会话的号：头下一句（中转没见过这个会话 · 额度账读不出时的那一条）· 这个会话的轮换（提示 · 策略一行 · 顺序，
 * `rot-session.ts`；与设置窗「轮换」栏只共用策略一行与提示）· 底栏［管理账号…］。「新会话默认」只在设置窗账号页。
 *
 * - 数据只经 `quota-read` · `rotation-view` 与推送（`acct-center.ts` 收进 `appStore`）。界面不判「能不能换 / 该不该换」。
 */
import { appStore, quotaOf, type QuotaSlot, type SessionRotationEntry } from "../../app-store";
import { refreshAccounts, refreshQuota } from "./acct-center";
import { machineName } from "../../ipc/chan-caller";
import { copyText } from "../../copy-table";
import type { Machine } from "../../ipc/origin";
import { el } from "../../kit/el";
import { banner } from "../../kit/banner";
import { button } from "../../kit/button";
import { openDrawer, type DrawerHandle } from "../../kit/drawer";
import { morph, place } from "../../kit/morph";
import { mountSessionRotation, type SessionRot } from "./rotation/rot-session";
import s from "./acct.module.css";

/** 主窗口交进来的几样（都是回调，面板不认 tab 栏）。 */
export interface AcctPanelHost {
  /** 会话的标题（面板头 `orders · 本机`）。 */
  sessionTitle(sid: string): string;
  /** 设置窗那台的账号页（`管理账号…` · `接入…`）。 */
  openSettings(origin: Machine): void;
  /** 跳到那条会话（轮换那一块「同池」点会话名）。 */
  goSession(sid: string): void;
}

interface Open {
  sid: string;
  origin: Machine;
  drawer: DrawerHandle;
  body: HTMLElement;
  /** 头下那一条住的那一格（同一个节点，重画只换里面的）。 */
  head: HTMLElement;
  rot: SessionRot;
  unsub: (() => void)[];
}

let open: Open | null = null;

/** 开 / 关这个会话的面板（再点同一个入口 ＝ 关）。 */
export function toggleAccountPanel(sid: string, origin: Machine, host: AcctPanelHost): void {
  if (open !== null && open.sid === sid) {
    void open.drawer.close();
    return;
  }
  openAccountPanel(sid, origin, host);
}

/** 当前 tab 换了：面板开着就跟着换成那个会话（不关）；没有会话了 ⇒ 关。 */
export function followActive(a: { sid: string; origin: Machine } | null, host: AcctPanelHost): void {
  if (!open || open.sid === a?.sid) return;
  if (a === null) void open.drawer.close();
  else openAccountPanel(a.sid, a.origin, host);
}

export function openAccountPanel(sid: string, origin: Machine, host: AcctPanelHost): void {
  if (open) {
    const was = open;
    open = null;
    for (const u of was.unsub) u();
    void was.drawer.close();
  }
  const body = document.createElement("div");
  body.className = s.acctPanel;
  const statusBar = document.getElementById("status-bar");
  const drawer = openDrawer({
    title: copyText("beProfile.slot.account"),
    sub: copyText("acct.panel.sub", { session: host.sessionTitle(sid), machine: machineName(origin) }),
    body,
    width: 540,
    bottom: statusBar ? Math.round(statusBar.getBoundingClientRect().height) : undefined,
    onClose: () => {
      if (open?.drawer !== drawer) return;
      for (const u of open.unsub) u();
      open = null;
    },
  });
  const rot = mountSessionRotation(origin, sid, (to) => host.goSession(to));
  const o: Open = { sid, origin, drawer, body, head: el("div", s.acctHead), rot, unsub: [] };
  open = o;
  const repaint = (): void => {
    if (open === o) render(o, host);
  };
  // 这个会话的轮换变了（推送 ⇒ `acct-center` 换了它那一格）⇒ 头重画；轮换那一块自己照那一格画，不再追问。
  let lastEntry = appStore.sessionRotation.get().get(sid);
  const onRotation = (): void => {
    const e = appStore.sessionRotation.get().get(sid);
    if (e === lastEntry) return;
    lastEntry = e;
    repaint();
  };
  o.unsub.push(
    appStore.quota.subscribe(repaint),
    appStore.sessionRotation.subscribe(onRotation),
    appStore.accounts.subscribe(repaint),
    appStore.sessionAccount.subscribe(repaint),
    () => rot.close(),
  );
  render(o, host);
  // 打开那一刻再问一次这个会话（推送丢过也能补上）：轮换经那一块问（读不出它出红条）、号与额度账照取数问。
  void rot.refresh();
  refreshAccounts(origin, [sid]);
  void refreshQuota(origin);
}

function render(o: Open, host: AcctPanelHost): void {
  // 上游是自设的（那台在 `session-account` 里写好那一句）⇒ 额度看不到、换号不适用：只出那一条，不画轮换。
  const own = appStore.sessionAccount.get().get(o.sid)?.read.ownUpstream;
  if (own) {
    place(o.body, [banner("info", own), footer(o, host)]);
    return;
  }
  const entry = appStore.sessionRotation.get().get(o.sid);
  const head = stub(o, entry, quotaOf(o.origin));
  morph(o.head, head);
  // 中转没见过这个会话 ⇒ 轮换那几块没得画（头下那一条说清楚了）。头那一格（空着不占位）与轮换那一块按身份原地留着（kit `place`）：
  // 推送一来就摘下再放回，按着的那一勾松开就不算点。底栏每次新做一份：手上按着它时 kit 等松手再摆。
  place(o.body, [o.head, ...(entry !== undefined && entry.read === null ? [] : [o.rot.root]), footer(o, host)]);
}

/**
 * 头下那一条：中转没见过这个会话（只一句；去那台账号设置走底栏［管理账号…］）· 额度账还没问回来（读取中）·
 * 整问失败（出错那一层写好的那一句 ＋ 重试）· 那台读不出（后端写好的那一句）。读取中 · 重试是面板自己的骨架字，不随那份账变。
 */
function stub(o: Open, entry: SessionRotationEntry | undefined, quota: QuotaSlot): HTMLElement[] {
  const out: HTMLElement[] = [];
  if (entry !== undefined && entry.read === null) {
    out.push(banner("warn", copyText("acct.now.noRelay")));
    return out;
  }
  const reading = copyText("kit.state.reading");
  const retryLabel = copyText("front.act.retry");
  if (quota.state === "pending") {
    out.push(banner("info", reading));
  } else if (quota.state === "failed") {
    const retry = button({ label: retryLabel, kind: "ghost", size: "compact", onClick: () => void refreshQuota(o.origin) });
    out.push(banner("error", quota.said, [retry], quota.detail));
  } else if (quota.state === "unreadable" && quota.text !== null) {
    // 那一句后端写好（`quota_rows::head_text`：读不出恒有），面板照抄。
    out.push(banner("warn", quota.text, [], quota.detail ?? ""));
  }
  return out;
}

// ─────────────────────────────── 底栏

function footer(o: Open, host: AcctPanelHost): HTMLElement {
  const f = el("div", s.acctFoot);
  f.append(
    el("span", s.acctSpacer),
    button({
      label: copyText("acct.menu.manage"),
      kind: "ghost",
      size: "compact",
      onClick: () => host.openSettings(o.origin),
    }),
  );
  return f;
}
