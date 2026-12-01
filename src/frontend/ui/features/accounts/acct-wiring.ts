/**
 * accounts 的 mount（主窗口接线）：状态栏「上下文」与「当前账号」两枚 · 「账号」面板（右侧抽屉：状态栏按钮 · 标签页右键「账号…」·
 * 会话头 ⋯ · 命令面板开同一个）· 会话里的换号条与停发提示 · 号与额度那几个主题 · 需手动那一行点开登录抽屉。
 * rotation 那一段在 `rotation/rot-wiring.ts`，这里一并调。只在主窗口跑一次。
 */
import { copyText } from "../../copy-table";
import { LOCAL, type Machine } from "../../ipc/origin";
import { openSettingsWindow } from "../../open-settings";
import * as dest from "../../settings-dest";
import type { AppHost } from "../../ui-feature";
import { AccountChip } from "./account-chip";
import { onAccountsChanged as reaskSessionAccounts, onQuotaChanged, syncSessions } from "./acct-center";
import { followActive, toggleAccountPanel, type AcctPanelHost } from "./acct-panel";
import { acctSessionWiring } from "./acct-session";
import { openLoginDrawer } from "./login-drawer";
import { UsageHud } from "./quota/usage-hud";
import { wireRotation } from "./rotation/rot-wiring";

export function wireAccounts(host: AppHost): void {
  const { tabs } = host;
  wireRotation(host);

  // 「上下文」chip：当前会话最新一轮占上限多少（后端定上限）；点开看用量与上限来源。
  const usageHud = new UsageHud();
  host.status.chip(usageHud.summaryElement);
  usageHud.host = {
    openSettings: () => {
      const sid = tabs.activeSessionId();
      void openSettingsWindow(undefined, dest.contextLimitsOf((sid === null ? null : tabs.originOf(sid)) ?? LOCAL));
    },
    retry: () => tabs.retryActiveFacts(),
  };
  // tab 集合变了 ⇒ 新出现的会话问一次它那台的轮换格（排到下一拍：同一拍里主区先把那几处画完）。
  host.onTabsChanged(() => queueMicrotask(() => syncSessions(tabs.snapshotSessions())));

  // 状态栏「当前账号」chip：有当前会话 ⇒ 画会话那台写好的那一份；没有 ⇒ 本机的默认号（未启用多账号安静降级）。点了一律开账号面板。
  // 「账号」面板（右侧抽屉）：状态栏按钮 · 右键「账号…」· 会话头 ⋯ 开同一个。
  // 会话里停发提示的重画（接线在下面 `acctSessionWiring`）。
  let noticeRepaint = (_sid: string): void => {};
  const panelHost: AcctPanelHost = {
    sessionTitle: (sid) => tabs.snapshotSessions().find((x) => x.sessionId === sid)?.title ?? sid.slice(0, 8),
    openSettings: (origin) => void openSettingsWindow(undefined, dest.accountsOf(origin)),
    goSession: (sid) => tabs.switchTo(sid),
  };
  // 没有当前会话 ⇒ 那台的账号设置（「新会话默认」只在那里）。
  const openAcctPanel = (sid: string | null, origin: string): void =>
    sid === null ? void openSettingsWindow(undefined, dest.accountsOf(origin)) : toggleAccountPanel(sid, origin, panelHost);
  tabs.onOpenAccountPanel = openAcctPanel;
  const accountChip = new AccountChip({ togglePanel: openAcctPanel });
  host.status.divider.after(accountChip.element); // 还没有当前会话：账号排在竖线后（有会话时挪到前面那一组）
  void accountChip.refresh();

  // 那台连上 / 那台账号清单变了 ⇒ 那台有 tab 的会话的号重问 ＋ chip（经通道订的 `changed/accounts`）；不给 ⇒ 各台。
  const onAccountsChanged = (origin?: Machine): void => {
    reaskSessionAccounts(origin);
    void accountChip.refresh();
  };

  tabs.active.subscribe((a) => {
    // 当前 tab 那一格变了 → 刷新 HUD context% chip（会话事实到了 / 切会话 / 要不到 ⇒ chip 说原因）。
    usageHud.setActive(a.usage, a.modelText);
    usageHud.setUnavailable(a.unavailable);
    // 状态栏账号按钮 = 本会话（排在竖线前那一组）；没有会话 ⇒ `默认 work`，排到竖线后。面板开着就跟着换成那个会话（不关）。
    const origin = a.sid === null ? null : tabs.originOf(a.sid);
    const cur = a.sid !== null && origin !== null ? { sid: a.sid, origin } : null;
    accountChip.setActive(cur);
    if (cur !== null) host.status.divider.before(accountChip.element);
    else host.status.divider.after(accountChip.element);
    followActive(cur, panelHost);
    if (a.sid !== null) noticeRepaint(a.sid); // 「还有多久」只在画的那一刻算：切到这个 tab 那一刻重算
  });

  // 会话里的换号条 · 停发提示。
  const acctSession = acctSessionWiring({
    streamContentOf: (sid) => tabs.streamContentOf(sid),
    openPanel: openAcctPanel,
  });
  noticeRepaint = acctSession.repaintNotice;

  // 远端配置 / 默认账号可能变了 ⇒ 设置窗改过就刷新账号 chip。
  host.settingsApplied(() => void accountChip.refresh());
  // 账号清单 ⇒ 重问账号清单 ＋ chip（那台的长连接又通了也算）· 额度 ⇒ `acct-center.ts`（画的那几处订 store）。
  host.onChanged("accounts", (origin) => onAccountsChanged(origin));
  host.onChanged("quota", (origin, change) => onQuotaChanged(origin, "quota", change));
  // 起来那一批的账号在订阅登记好之后一起补刷；之后新来的那台当场补。
  //   订阅登记之前那一窗里连上的不会有 `seen`（句柄只在状态变时说）⇒ 登记好之后补刷一次 —— 与「独立窗口的订阅本身就是它的就绪点」同一个道理。
  let settled = false;
  host.onMachinesAdded((added) => {
    if (settled) for (const o of added) onAccountsChanged(o);
  });
  host.ready(() => {
    settled = true;
    onAccountsChanged();
  });

  // 「需手动」里会话外那一行：点了开登录抽屉（入参 ＝ 那一项的 `fix.args`），登完重问那本账。
  host.needsFix((origin, item) => {
    if (item.fix) openLoginDrawer({ origin, target: item.fix.args, onDone: () => void host.needs.again() });
  });

  // 命令面板「账号」那一组：只「账号…」一条（有当前会话 ⇒ 这条会话的账号面板；没有 ⇒ 那台的账号设置）。
  host.commands(() => {
    const cur = tabs.activeSessionId();
    const curOrigin = cur === null ? null : tabs.originOf(cur);
    return [{ id: "acct-panel", group: "account", icon: "account", title: copyText("acct.menu.open"), keywords: copyText("acct.menu.open"), run: () => openAcctPanel(cur, curOrigin ?? LOCAL) }];
  });
}
