/**
 * 机器页「账号」栏：`{machine} 上的账号 · 新会话默认 X` ＋ 一张表（一号一行，至少 44 高：头像 · 名 ＋ 默认 · 种类 · 额度（那台写好的每号几行）· 动作 · ⋯），
 * 点行展开详情（命令 · API key · 默认模型 · 账号目录 · 删除）。本机远端同一张表，差别只在「打开账号目录」是文件夹还是文件窗口。
 *
 * 判定全在那台后端：清单与登录态（`accounts-list`，号名 `label` · 额度几行 `quota` · 命令名 `commands` · 删号确认框的正文与两行 `removeAsk`
 * 都在那一行里）· 对不上的几处（`accounts-verify`，打开时顺手核一次）· 能不能开终端窗口（壳那一处）。这里只排版、只认最后一趟回答（切机器快过读时，晚到的整份作废）。
 * 那台账号清单 / 凭据 / 用量一变，后端推一帧（`changed {accounts}` · `changed {quota}`），这一页自己重读。
 */
import { emit } from "@tauri-apps/api/event";
import { getCurrentMachine, subscribeMachine } from "../../../machine-context";
import { SETTINGS_APPLIED_EVENT, SETTINGS_GO_EVENT } from "../../../settings/events";
import { authPicker, modelCells, renderNewAccountForm, type NewAccountForm, type NewAccountRequest } from "./account-new-form";
import { accountRowKind, deriveUi, defaultAccount, type Account, type AccountsState } from "../accounts";
import { accountsAgentProfile, fetchAccounts } from "../account-reads";
import { displayNameOf } from "../../../agent-profile";
import { readPrefs, setPrefs } from "../../../machine-prefs";
import { accountAvatarEl } from "../../../account-color";
import { writeApikeyKey } from "../apikey-reads";
import { openFileWindow } from "../../files/public";
import { readMachineNames, readMachines } from "../../../machine-feed";
import { subscribeTopics } from "../../../events";
import { openLoginDrawer } from "../login-drawer";
import { loginOut, loginStatus } from "../login-reads";
import { accountsAdd, accountsInit, accountsRemove, accountsRepair, accountsRollback, accountsSetDefault, accountsVerify, type VerifyReport } from "../account-ops";
import { refusalIn } from "../../../ipc/chan-caller";
import { confirmDialog, type ConfirmFn } from "../../../kit/dialog";
import { button, buttonRow, setBusy, setDisabled } from "../../../kit/button";
import { banner } from "../../../kit/banner";
import { emptyState } from "../../../kit/empty";
import { skeletonRows } from "../../../kit/skeleton";
import { morph } from "../../../kit/morph";
import { field } from "../../../kit/field";
import { menuAnchoredOn, openMenu, type MenuItem } from "../../../kit/menu";
import { select as kitSelect, type SelectOption } from "../../../kit/select";
import { tag } from "../../../kit/badge";
import { toast, failToast } from "../../../kit/toast";
import { copyText } from "../../../copy-table";
import { writeClipboard } from "../../../clipboard";
import { machineName } from "../../../control-said";
import { isLocalOrigin, LOCAL, type Machine } from "../../../ipc/origin";
import { accountAnchor } from "../../../settings-dest";
import { saidOf } from "../../../kit/detail";
import { dispatcher, type OverlayHandle } from "../../../keybindings/registry";
import type { QuotaCell } from "../../../generated/accounts/QuotaCell";
import type { AuthStyle } from "../../../generated/accounts/AuthStyle";
import type { KeyModels } from "../../../generated/accounts/KeyModels";

/** 那台没问到、账号页只读时各键的悬停。离线是这一端自己知道的（那台后端断着，给不出这一句），所以这一句只在这里取一次；
 *  与核心「断着 ⇒ 写类做不了」（`copy_core::peer::write_refused`）同一把键（core-failure-said 的 ONE_MOUTH）。 */
const readOnlyHover = (): string => copyText("link.machine.readOnly");

/** 一趟读回来的那一台（都是那台后端的成品；读不到的那一格是 `null`）。 */
interface Facts {
  origin: Machine;
  state: AccountsState;
  verify: VerifyReport | null;
  /** 机器表里没有这台 ⇒ 没连上过（不去问）。 */
  unknown: boolean;
}

/** 带目的地进来、要落的那个号行的锚（[`accountAnchor`]）；那台的号单还没画出来 ⇒ 留着，画完再落。 */
let pendingAccount: string | null = null;

/** 号行高亮多久（同设置窗带目的地那一下）。 */
const ACCOUNT_HIGHLIGHT_MS = 1500;

/** 目的地的锚点是账号栏里一个号那一行（`account:` 开头）⇒ 交给「账号」栏，回 `true`。 */
export function focusAccount(anchor: string | undefined): boolean {
  if (!anchor?.startsWith("account:")) return false;
  pendingAccount = anchor;
  AccountsSection.live?.landPending();
  return true;
}

/** 注入缝（判据换掉确认框）。 */
export interface AccountsSectionOptions {
  confirm?: ConfirmFn;
}

export class AccountsSection {
  /** 设置窗里那一栏（一扇设置窗一份）。 */
  static live: AccountsSection | null = null;
  readonly element: HTMLElement;
  private readonly titleEl: HTMLElement;
  private readonly subEl: HTMLElement;
  private readonly newBtn: HTMLButtonElement;
  private readonly formSlot: HTMLElement;
  private readonly formLayer: OverlayHandle;
  private readonly body: HTMLElement;
  private readonly confirm: ConfirmFn;
  private origin: Machine = LOCAL;
  /** 每趟重读一个号；晚到的那一趟作废。 */
  private seq = 0;
  /** 展开着的行（按「机器 ＋ 号」记，重读后不收起）。 */
  private readonly open = new Set<string>();
  /** 这次窗口里修复过的机器 → 那一趟修复留的备份编号（警告条 ⋯ 里才有「恢复到修复之前」，还原照这一份）。 */
  private readonly repaired = new Map<Machine, string>();
  private form: NewAccountForm | null = null;
  private facts: Facts | null = null;
  private subscribed = false;
  /** 宿主调过 `loadNow` 没有（之前切机器只记下，不发 I/O）。 */
  private loaded = false;

  constructor(opts: AccountsSectionOptions = {}) {
    AccountsSection.live = this;
    this.confirm = opts.confirm ?? confirmDialog;
    const root = document.createElement("div");
    root.className = "acct-page";
    const head = document.createElement("div");
    head.className = "acct-head";
    this.titleEl = document.createElement("h3");
    this.titleEl.className = "acct-head-title";
    this.subEl = document.createElement("span");
    this.subEl.className = "acct-head-sub";
    const right = document.createElement("div");
    right.className = "acct-head-actions";
    this.newBtn = button({ label: copyText("acctPage.head.new"), icon: "plus", size: "compact", onClick: () => this.toggleForm() });
    const refresh = button({
      label: copyText("accountChip.menu.refresh"),
      kind: "icon",
      icon: "refresh",
      size: "compact",
      hint: copyText("accountChip.menu.refresh"),
      onClick: () => void this.reload(),
    });
    right.append(this.newBtn, refresh);
    head.append(this.titleEl, this.subEl, right);
    this.formSlot = document.createElement("div");
    this.formSlot.className = "acct-form-slot";
    this.body = document.createElement("div");
    this.body.className = "acct-body";
    root.append(head, this.formSlot, this.body);
    // 新号表单开着时压一层，只在焦点在表单里时收 Esc（收起表单）。
    this.formLayer = { within: this.formSlot, passes: "all", handleEsc: () => void this.form?.dismiss() };
    this.element = root;
    subscribeMachine((origin) => {
      if (!this.loaded || origin === this.origin) return;
      this.origin = origin;
      this.closeForm();
      void this.reload();
    });
  }

  /** 宿主在这一栏第一次可见时调（重开设置再调一次）。 */
  loadNow(): void {
    this.loaded = true;
    this.origin = getCurrentMachine();
    // 每次（重）开都问那台。
    void this.reload();
    void this.subscribe();
  }

  /** 每台订 `changed/accounts` ＋ `changed/quota`：在看的那台推来一批就原位重读一次（几趟叠着的只留最后一趟，`seq` 管）。 */
  private async subscribe(): Promise<void> {
    if (this.subscribed) return;
    this.subscribed = true;
    // 本机后端问不到：只订本机。
    const origins: Machine[] = await readMachineNames().catch(() => [LOCAL]);
    try {
      await subscribeTopics(origins, ["accounts", "quota"], (origin) => {
        if (origin === this.origin) void this.reload(true);
      });
    } catch (e) {
      console.warn("[accounts] 订不上账号推送：", e);
    }
  }

  private key(name: string, origin: Machine = this.origin): string {
    return `${origin}\u0000${name}`;
  }

  // ───────────────────────────── 读 ─────────────────────────────

  /** `quiet`：推来的 / 动作之后的那一趟不画骨架（原位换）。 */
  private async reload(quiet = false): Promise<void> {
    const my = ++this.seq;
    const origin = this.origin;
    this.titleEl.textContent = copyText("acctPage.head.title", { machine: machineName(origin) });
    if (!quiet || this.facts?.origin !== origin) {
      this.facts = null;
      this.subEl.textContent = "";
      morph(this.body, [skeletonRows(3)]);
      this.body.setAttribute("aria-busy", "true");
    }
    const facts = await this.read(origin);
    if (my !== this.seq) return;
    this.body.removeAttribute("aria-busy");
    this.facts = facts;
    this.paint(facts);
  }

  /** 留着的那个号行画出来了 ⇒ 滚进视野、高亮 1.5 秒，不再留；还没画出来 ⇒ 接着留（下一趟画完再落）。 */
  landPending(): void {
    const want = pendingAccount;
    if (want === null) return;
    const row = [...this.body.querySelectorAll<HTMLElement>("[data-anchor]")].find((e) => e.dataset.anchor === want);
    if (!row) return;
    pendingAccount = null;
    row.scrollIntoView?.({ block: "nearest" });
    row.classList.add("settings-highlight");
    // 调度：一次性 —— 号行高亮 1.5 秒后摘掉
    window.setTimeout(() => row.classList.remove("settings-highlight"), ACCOUNT_HIGHLIGHT_MS);
  }

  private async read(origin: Machine): Promise<Facts> {
    if (!isLocalOrigin(origin)) {
      // 各台的成品每一趟都问（表是本机后端的）；问不到就不核：问不到不等于这台不在。
      const known = await readMachines().catch(() => null);
      if (known !== null && !(origin in known)) {
        const state: AccountsState = { origin, available: false, error: null, oldBackend: false, meta: null, accounts: [], notice: null };
        return { origin, state, verify: null, unknown: true };
      }
    }
    const state = await fetchAccounts(origin);
    if (!state.available || deriveUi(state).kind !== "ready") {
      return { origin, state, verify: null, unknown: false };
    }
    const verify = await accountsVerify(origin).catch(() => null);
    return { origin, state, verify, unknown: false };
  }

  // ───────────────────────────── 画 ─────────────────────────────

  /** 换上这一趟画的（收推送重画：手上按着里面一格时 kit 等松手再换）；换上之后把留着的那个号行落下。 */
  private show(out: HTMLElement[]): void {
    morph(this.body, out, { then: () => this.landPending() });
  }

  private paint(f: Facts): void {
    const machine = machineName(f.origin);
    const out: HTMLElement[] = [];
    setDisabled(this.newBtn, null);
    if (f.unknown) {
      setDisabled(this.newBtn, copyText("acctPage.never.newHint"));
      out.push(this.emptyCard(copyText("acctPage.never.title", { machine }), copyText("acctPage.never.hint")));
      this.show(out);
      return;
    }
    const s = f.state;
    // 这一次没问到：有上次的 ⇒ 画上次的（只读）＋ 警告条；没有 ⇒ 照实说。
    if (!s.available) {
      setDisabled(this.newBtn, readOnlyHover());
      const last = s.last ?? null;
      const retry = button({ label: copyText("front.act.retry"), size: "compact", onClick: () => void this.reload() });
      const text = last
        ? copyText("acctPage.offline.bar", { machine, seen: last.seen.said })
        : copyText("acctPage.offline.noLast", { machine, why: s.error ?? "" });
      out.push(banner("warn", text, [retry]));
      if (last && last.meta.face === "ready") {
        const def = last.meta.effectiveDefault;
        this.subEl.textContent = def === null ? "" : copyText("acctPage.head.default", { name: def });
        out.push(this.table({ ...f, state: { ...s, meta: last.meta, accounts: last.accounts } }, true));
      }
      this.show(out);
      return;
    }
    // 这台做不了多账号（后端答的）⇒ 一张卡，不摆启用表单。
    if (s.meta?.unsupported) {
      setDisabled(this.newBtn, s.meta.unsupported);
      out.push(this.emptyCard(copyText("acctPage.unsupported.title"), copyText("acctPage.unsupported.hint")));
      this.show(out);
      return;
    }
    // 那台的账号库说不清（清单读不懂 · 家目录说不出，那台写好的那一句）⇒ 照摆那一句 ＋［重试］，不摆启用卡。
    // ［重试］在分支外备好：读了线上值的分支里不取文（出口零判定）。
    const unclear = s.meta?.error ?? null;
    const retryUnclear = button({ label: copyText("front.act.retry"), size: "compact", onClick: () => void this.reload() });
    if (unclear !== null) {
      setDisabled(this.newBtn, unclear);
      out.push(banner("error", unclear, [retryUnclear]));
      this.show(out);
      return;
    }
    const ui = deriveUi(s);
    if (ui.kind !== "ready") {
      setDisabled(this.newBtn, copyText("acctPage.notEnabled.newHint"));
      out.push(this.enableCard(f.origin));
      this.show(out);
      return;
    }
    const def = defaultAccount(s);
    this.subEl.textContent = def ? copyText("acctPage.head.default", { name: def.name }) : "";
    const v = this.verifyBar(f);
    if (v) out.push(v);
    if (ui.notice) out.push(banner("warn", ui.notice));
    out.push(this.table(f, false), this.mcpLine(f.origin));
    this.show(out);
  }

  private emptyCard(text: string, hint: string): HTMLElement {
    const box = document.createElement("div");
    box.className = "acct-box";
    box.appendChild(emptyState({ text, hint, icon: "empty" }));
    return box;
  }

  /** 没启用多账号：名字框 ＋［启用］；点了先列要做的几步（那台预演）再确认。 */
  private enableCard(origin: Machine): HTMLElement {
    const box = document.createElement("div");
    box.className = "acct-box acct-enable";
    const t = document.createElement("div");
    t.className = "acct-enable-title";
    t.textContent = copyText("accountChip.label.disabled");
    const hint = document.createElement("div");
    hint.className = "acct-enable-hint";
    hint.textContent = copyText("acctPage.notEnabled.hint");
    const name = field({ label: copyText("acctPage.notEnabled.name"), placeholder: copyText("acctNew.name.example"), noteOnDemand: true });
    const go = button({ label: copyText("acctPage.notEnabled.enable"), kind: "primary" });
    go.addEventListener("click", () => {
      // 名字原样交那台预演：能不能用只由它判，拒了那一句落在名字格（下面 catch）。
      const n = name.input.value;
      name.setError(null);
      void (async () => {
        setBusy(go, copyText("acctPage.notEnabled.enabling"));
        try {
          const plan = await accountsInit(origin, { name: n, dryRun: true });
          const yes = await this.confirm({
            title: copyText("acctPage.notEnabled.confirmTitle", { machine: machineName(origin) }),
            action: copyText("acctPage.notEnabled.enable"),
            list: plan.steps,
          });
          if (!yes) return;
          await accountsInit(origin, { name: n });
          await this.reload();
        } catch (e) {
          name.setError(saidOf(e));
        } finally {
          setBusy(go, null);
        }
      })();
    });
    const row = document.createElement("div");
    row.className = "acct-enable-row";
    row.append(name.root, go);
    box.append(t, hint, row);
    return box;
  }

  /** 打开时顺手核过一次：回包里有写好的那一句（有对不上的才有，那台后端写）才出一条警告条 ＋［修复…］；这次窗口里修复过 ⇒ ⋯ 里有「恢复到修复之前」。 */
  private verifyBar(f: Facts): HTMLElement | null {
    const machine = machineName(f.origin);
    const text = f.verify?.headline;
    if (!text) return null;
    const actions: HTMLElement[] = [button({ label: copyText("acctPage.verify.fix"), size: "compact", onClick: () => void this.repair(f.origin, machine) })];
    if (this.repaired.has(f.origin)) {
      actions.push(
        button({
          label: copyText("history.row.more"),
          kind: "icon",
          icon: "more",
          size: "compact",
              onClick: (ev) => {
            openMenu({ el: ev.currentTarget as HTMLElement, align: "end" }, [{ label: copyText("acctPage.verify.rollback"), onClick: () => void this.rollback(f.origin) }]);
          },
        }),
      );
    }
    return banner("warn", text, actions);
  }

  private async repair(origin: Machine, machine: string): Promise<void> {
    try {
      const plan = await accountsRepair(origin, { dryRun: true });
      if (plan.steps.length === 0) {
        toast(copyText("acctPage.verify.nothing", { machine }), "");
        return;
      }
      const yes = await this.confirm({
        title: copyText("acctPage.verify.repairTitle", { machine }),
        action: copyText("acctPage.verify.repair"),
        body: copyText("acctPage.verify.repairBody"),
        list: plan.steps,
      });
      if (!yes) return;
      const done = await accountsRepair(origin, {});
      if (done.backup !== null) this.repaired.set(origin, done.backup);
      toast(copyText("acctPage.verify.repaired", { machine }), "");
    } catch (e) {
      failToast(copyText("acctPage.verify.failed", { machine }), e, { level: "error" });
    }
    await this.reload(true);
  }

  private async rollback(origin: Machine): Promise<void> {
    const machine = machineName(origin);
    const backup = this.repaired.get(origin);
    if (backup === undefined) return;
    try {
      const plan = await accountsRollback(origin, { backup, dryRun: true });
      const yes = await this.confirm({ title: copyText("acctPage.verify.rollbackTitle", { machine }), action: copyText("acctPage.verify.rollback"), list: plan.steps });
      if (!yes) return;
      await accountsRollback(origin, { backup });
      this.repaired.delete(origin);
    } catch (e) {
      failToast(copyText("acctPage.verify.failed", { machine }), e, { level: "error" });
    }
    await this.reload(true);
  }

  /** 表下一行「共用 MCP：别名与配置文件」：点了切到同一台的「别名与配置文件」栏。 */
  private mcpLine(origin: Machine): HTMLElement {
    const line = document.createElement("div");
    line.className = "acct-mcp-line";
    const t = document.createElement("span");
    t.textContent = copyText("acctPage.mcp.where");
    const go = document.createElement("button");
    go.type = "button";
    go.className = "acct-pointer-link";
    go.dataset.go = "config";
    go.textContent = copyText("machinePage.tab.config");
    go.addEventListener("click", () => {
      this.element.dispatchEvent(new CustomEvent(SETTINGS_GO_EVENT, { bubbles: true, detail: { machine: origin, tab: "config", anchor: "shared-mcp" } }));
    });
    line.append(t, go);
    return line;
  }

  // ───────────────────────────── 表 ─────────────────────────────

  private table(f: Facts, readonly: boolean): HTMLElement {
    const list = document.createElement("div");
    list.className = "acct-table";
    list.setAttribute("role", "list");
    if (readonly) list.dataset.readonly = "true";
    for (const a of f.state.accounts) list.appendChild(this.row(f, a, readonly));
    return list;
  }

  private row(f: Facts, a: Account, readonly: boolean): HTMLElement {
    const origin = f.origin;
    const key = this.key(a.name, origin);
    const wrap = document.createElement("div");
    wrap.className = "acct-row-wrap";
    wrap.setAttribute("role", "listitem");
    wrap.dataset.account = a.name;
    wrap.dataset.anchor = accountAnchor(a);
    const row = document.createElement("div");
    row.className = "acct-row";
    row.tabIndex = 0;
    row.setAttribute("aria-expanded", String(this.open.has(key)));
    if (readonly) row.title = readOnlyHover();

    const who = document.createElement("div");
    who.className = "acct-row-who";
    const line1 = document.createElement("div");
    line1.className = "acct-row-name";
    const nm = document.createElement("span");
    nm.textContent = a.label ?? a.name;
    line1.appendChild(nm);
    const isDef = a.name === f.state.meta?.effectiveDefault;
    if (isDef) line1.appendChild(tag(copyText("resumeSelect.option.defaultBare")));
    // 选不了的那一句（没配 key · 不隔离 · 号目录不在）是那台写好的；需登录那一句已在第二行、另有［登录…］，不再挂一次。
    if (a.unselectable && accountRowKind(a) !== "notLoggedIn") {
      const t = tag(a.unselectable);
      t.dataset.shade = "error";
      line1.appendChild(t);
    }
    // 那一家的 MCP 登录不在号之间同步：那一句是那台写好的（`mcpLogins`），照摆。
    if (a.mcpLogins) line1.appendChild(tag(a.mcpLogins));
    const line2 = document.createElement("div");
    line2.className = "acct-row-kind one-line";
    // 第二行那一句是后端写好的（`name_words::kind_line`），照摆。
    line2.textContent = a.kindLine ?? "";
    who.append(line1, line2);

    const quota = document.createElement("div");
    quota.className = "acct-row-quota";
    fillQuota(quota, a.quota ?? []);

    const act = document.createElement("div");
    act.className = "acct-row-act";
    const stop = (fn: () => void) => (ev: MouseEvent): void => {
      ev.stopPropagation();
      fn();
    };
    if (!readonly) {
      if (accountRowKind(a) === "notLoggedIn") {
        // 需登录 ⇒［登录…］开登录抽屉（与「需手动」浮层里那一行同一个）。
        const go = button({ label: copyText("newSession.account.login"), size: "compact", onClick: stop(() => this.signIn(origin, a)) });
        go.dataset.action = "acct-login";
        act.appendChild(go);
      } else if (!isDef) {
        const setDef = button({ label: copyText("acctPage.row.setDefault"), size: "compact", onClick: stop(() => void this.setDefault(origin, a)) });
        setDef.classList.add("acct-row-hoverbtn");
        act.appendChild(setDef);
      }
    }
    const more = button({
      label: copyText("acctPage.row.more", { name: a.name }),
      kind: "icon",
      icon: "more",
      size: "compact",
      onClick: (ev) => {
        ev.stopPropagation();
        openMenu({ el: ev.currentTarget as HTMLElement, align: "end" }, this.menu(f, a, readonly));
      },
    });

    row.append(accountAvatarEl(a.name, { size: 24, origin }), who, quota, act, more);
    wrap.appendChild(row);
    const toggle = (): void => {
      if (this.open.has(key)) this.open.delete(key);
      else this.open.add(key);
      if (this.facts) this.paint(this.facts);
    };
    row.addEventListener("click", toggle);
    row.addEventListener("keydown", (ev) => {
      if ((ev.key === "Enter" || ev.key === " ") && ev.target === row) {
        ev.preventDefault();
        toggle();
      }
    });
    if (this.open.has(key)) wrap.appendChild(this.detail(f, a, readonly));
    return wrap;
  }

  private menu(f: Facts, a: Account, readonly: boolean): MenuItem[] {
    const origin = f.origin;
    const off = readonly ? { enabled: false, title: readOnlyHover() } : {};
    const items: MenuItem[] = [];
    if (a.name !== f.state.meta?.effectiveDefault) items.push({ label: copyText("acctPage.row.setDefault"), onClick: () => void this.setDefault(origin, a), ...off });
    if (accountRowKind(a) === "apikey") items.push({ label: copyText("acctPage.menu.changeKey"), onClick: () => this.openDetail(a.name), ...off });
    else {
      // 在终端窗口里登录只在登录抽屉里：抽屉那一趟起不来、后端说那条路在时才亮。
      items.push({ label: copyText("acctPage.menu.relogin"), onClick: () => this.signIn(origin, a), ...off });
    }
    // 退出 · 状态：那一家声明了那一条才给（后端写在这一行的 `signOut` · `status`，这里不认哪一家）。
    const declared: [boolean | undefined, MenuItem][] = [
      [a.signOut, { label: copyText("acctPage.menu.signOut"), onClick: () => void this.signOut(origin, a), ...off }],
      [a.status, { label: copyText("acctPage.menu.status"), onClick: () => void this.readStatus(origin, a), ...off }],
    ];
    items.push(...declared.filter(([given]) => given === true).map(([, item]) => item));
    const cmds = a.commands ?? [];
    if (cmds.length > 0) items.push({ label: copyText("acctPage.menu.copyCommands"), onClick: () => copyCmds(cmds) });
    if (a.configDir !== null) {
      const dir = a.configDir;
      items.push({ label: copyText("data.item.reveal"), onClick: () => void openFileWindow(origin, { dir }) });
      items.push({ divider: true, label: "" });
      items.push({ label: copyText("acctPage.menu.remove", { name: a.name }), danger: true, onClick: () => void this.remove(f, a), ...off });
    }
    return items;
  }

  private openDetail(name: string): void {
    this.open.add(this.key(name));
    if (this.facts) this.paint(this.facts);
  }

  /** 点开那一行：命令 · API key · 默认模型 · 账号目录 ·［删除 x…］。 */
  private detail(f: Facts, a: Account, readonly: boolean): HTMLElement {
    const origin = f.origin;
    const box = document.createElement("div");
    box.className = "acct-detail";
    const line = (label: string, ...value: Node[]): void => {
      const k = document.createElement("div");
      k.className = "acct-detail-key";
      k.textContent = label;
      const v = document.createElement("div");
      v.className = "acct-detail-val";
      v.append(...value);
      box.append(k, v);
    };
    const cmds = a.commands ?? [];
    if (cmds.length > 0) {
      const copy = button({ label: copyText("render.codeBlock.copy"), kind: "icon", icon: "copy", size: "compact", onClick: () => copyCmds(cmds) });
      line(copyText("detail.label.command"), mono(cmds.join(copyText("kit.text.sep"))), copy);
    }
    if (accountRowKind(a) === "apikey") line(copyText("acctNew.key.label"), this.keyEditor(origin, a, readonly));
    // 默认模型：键 ＝ 这台 ＋ 这个号（选中即存；第一项 ＝ 跟着这一家自己的默认）。选项是这一家认得的模型（后端画像）；
    // 盘上存的那个不在里面 ⇒ 照样多列它一项（不丢用户自己写的）。
    const profile = accountsAgentProfile();
    const optionsOf = (saved: string | undefined): SelectOption[] => {
      const names = [...(profile?.models ?? [])];
      if (saved && !names.includes(saved)) names.push(saved);
      return [{ value: "", label: copyText("acctPage.detail.modelDefault", { agent: displayNameOf(profile.agent) }) }, ...names.map((n) => ({ value: n, label: n }))];
    };
    const modelErr = document.createElement("span");
    modelErr.className = "acct-detail-err";
    // 人已经挑过一项 · 面板正开着 ⇒ 晚到的那份偏好不再盖掉它、也不把面板关掉。
    let picked = false;
    const model = kitSelect({
      label: copyText("acctPage.detail.model"),
      fixed: true,
      options: optionsOf(undefined),
      value: "",
      onChange: (v) => {
        picked = true;
        void setPrefs(origin, { models: { [a.name]: v || null } }).then(
          () => (modelErr.textContent = ""),
          (e: unknown) => (modelErr.textContent = saidOf(e)),
        );
      },
    });
    model.el.dataset.role = "model";
    model.setDisabled(readonly);
    // 这个号的默认模型住那台的偏好（`prefs-read`）；问不到 ⇒ 照「默认」那一项。
    void readPrefs(origin).then(
      (p) => {
        const saved = p.prefs.models[a.name];
        if (!picked && !menuAnchoredOn(model.el)) model.setOptions(optionsOf(saved), saved ?? "");
      },
      () => {},
    );
    const scope = document.createElement("span");
    scope.className = "acct-detail-scope";
    scope.textContent = copyText("acctPage.detail.modelScope", { machine: machineName(origin), name: a.name });
    line(copyText("acctPage.detail.model"), model.el, scope, modelErr);
    if (a.configDir !== null) {
      const dir = a.configDir;
      line(copyText("acctPage.detail.dir"), mono(a.configDirShown ?? dir), button({ label: copyText("data.item.reveal"), kind: "ghost", size: "compact", onClick: () => void openFileWindow(origin, { dir }) }));
      const del = button({ label: copyText("acctPage.menu.remove", { name: a.name }), kind: "danger-text", size: "compact", onClick: () => void this.remove(f, a) });
      if (readonly) setDisabled(del, readOnlyHover());
      const foot = document.createElement("div");
      foot.className = "acct-detail-foot";
      foot.appendChild(del);
      box.appendChild(foot);
    }
    return box;
  }

  /** API key 那一格：［更换…］就地展开 地址 ＋ key ＋ 鉴权方式 ＋ 模型名映射（与建号同一组格），只交改了的那几格（`apikey-key-set`）；保存失败错误句落在框下、填的不丢。掩码（末四位）与端点的主机照那台写好的那一行摆，写完重读那台。 */
  private keyEditor(origin: Machine, a: Account, readonly: boolean): HTMLElement {
    const box = document.createElement("div");
    box.className = "acct-key";
    const shown = mono(a.keyMasked ?? copyText("acctPage.row.keyNotSaved"));
    const host = document.createElement("span");
    host.className = "acct-key-host";
    host.textContent = a.endpointHost ?? "";
    host.hidden = !a.endpointHost;
    const change = button({ label: copyText("acctPage.detail.keyChange"), size: "compact" });
    if (readonly) setDisabled(change, readOnlyHover());
    const form = document.createElement("div");
    form.className = "acct-key-form";
    form.hidden = true;
    const base = field({ label: copyText("machineForm.field.host"), placeholder: copyText("acctNew.base.example"), noteOnDemand: true });
    const keyF = field({ label: copyText("acctNew.key.label"), help: copyText("acctNew.key.keep") });
    const keyIn = keyF.input as HTMLInputElement;
    keyIn.type = "password";
    keyIn.autocomplete = "off";
    // key 那一格包一层（kit 输入框自己写了 display，不能直接拿 hidden 切它）：选了「不发鉴权头」就藏起。
    const keyCell = document.createElement("div");
    keyCell.className = "acct-new-cell";
    keyCell.appendChild(keyF.root);
    // 鉴权方式 · 模型名映射与建号同一组格；照那台那一行摆，只交改了的。
    const auth = authPicker(a.authStyle, () => (keyCell.hidden = !auth.wantsKey()));
    keyCell.hidden = !auth.wantsKey();
    const models = modelCells(a.modelSlots ?? [], a.models);
    const save = button({ label: copyText("rsFilewinShell.editor.save"), kind: "primary", size: "compact" });
    const cancel = button({ label: copyText("kit.dialog.cancel"), size: "compact" });
    form.append(base.root, keyCell, auth.root);
    if (models) form.appendChild(models.root);
    form.appendChild(buttonRow(cancel, save));
    change.addEventListener("click", () => {
      form.hidden = false;
      keyIn.focus();
    });
    cancel.addEventListener("click", () => {
      keyIn.value = "";
      form.hidden = true;
    });
    save.addEventListener("click", () => {
      // key 留空 · 选了「不发鉴权头」⇒ 不交 key（原 key 不动 / 那台摘掉）。
      const k = auth.wantsKey() ? keyIn.value.trim() || undefined : undefined;
      // 地址原样交（留空 = 不碰那一格）：能不能用只由那台写口判。
      const b = base.input.value || undefined;
      const more: { authStyle?: AuthStyle; models?: KeyModels } = {};
      if (auth.changed()) more.authStyle = auth.value();
      const changed = models?.changed(a.models) ?? {};
      if (Object.keys(changed).length > 0) more.models = changed;
      if ((k === undefined && b === undefined && Object.keys(more).length === 0) || a.configDir === null) return;
      base.setError(null);
      keyF.setError(null);
      const dir = a.configDir;
      void (async () => {
        setBusy(save, copyText("acctPage.detail.keySaving"));
        try {
          await writeApikeyKey(origin, dir, k, b, more);
          keyIn.value = "";
          form.hidden = true;
          await this.reload(true);
        } catch (e) {
          // 挑格照那台回的码：`bad_args` 是地址那一格（空 key 这里先挡了），其余落在 key 上。
          (refusalIn(e)?.code === "bad_args" ? base : keyF).setError(saidOf(e));
        } finally {
          setBusy(save, null);
        }
      })();
    });
    box.append(shown, host, change, form);
    return box;
  }

  // ───────────────────────────── 动作 ─────────────────────────────

  private async setDefault(origin: Machine, a: Account): Promise<void> {
    try {
      await accountsSetDefault(origin, a.name);
      toast(copyText("acctPage.head.default", { name: a.name }), "");
      void emit(SETTINGS_APPLIED_EVENT);
    } catch (e) {
      failToast(copyText("acctPage.default.failed", { name: a.name }), e, { level: "error" });
    }
    await this.reload(true);
  }

  /** 删号（撤不回 ⇒ 确认框，默认焦点「取消」）：正文与「删除 · 保留」两行照那一行的 `removeAsk`（那台写好的；旧后端没有 ⇒ 不摆）。默认模型那一格由那台后端一起删。 */
  private async remove(f: Facts, a: Account): Promise<void> {
    const origin = f.origin;
    const machine = machineName(origin);
    const yes = await this.confirm({
      title: copyText("acctPage.remove.title", { name: a.name, machine }),
      action: copyText("acctPage.remove.action", { name: a.name }),
      danger: true,
      body: a.removeAsk?.body,
      rows: a.removeAsk?.rows,
    });
    if (!yes) return;
    try {
      // 只交这一条：默认模型那一条 · 各份策略里的它由那台后端一起收拾，收拾不成的那几句在回包的提示里。
      const got = await accountsRemove(origin, { name: a.name, force: a.isDefault });
      this.open.delete(this.key(a.name, origin));
      // 收拾不成的那几句（回包的提示）在 ⇒ 警示级别，不混成一条普通回执。
      toast(copyText("acctPage.remove.done", { name: a.name, machine }), got.notes.join("\n"), got.notes.length > 0 ? { level: "warn" } : {});
      if (a.isDefault) void emit(SETTINGS_APPLIED_EVENT);
    } catch (e) {
      failToast(copyText("acctPage.remove.failed", { name: a.name }), e, { level: "error" });
    }
    await this.reload(true);
  }

  /** 「⋯ 退出登录」：跑那一家的退出那一条（令牌那一家自己删），之后那一行随重读变成需登录。 */
  private async signOut(origin: Machine, a: Account): Promise<void> {
    try {
      toast(await loginOut(origin, a.name), "", { level: "info" });
    } catch (e) {
      failToast(saidOf(e), e, { level: "error" });
    }
    await this.reload(true);
  }

  /** 「⋯ 登录状态」：问那一家这个号登没登，照它的答说一句。 */
  private async readStatus(origin: Machine, a: Account): Promise<void> {
    try {
      toast(await loginStatus(origin, a.name), "", { level: "info" });
    } catch (e) {
      failToast(saidOf(e), e, { level: "error" });
    }
  }

  /** ［登录…］·「⋯ 重新登录…」：开登录抽屉（目标只交号名：家由那台照号表认）。登成了那一行随推送自己变。 */
  private signIn(origin: Machine, a: Account): void {
    openLoginDrawer({ origin, target: { kind: "account", account: a.name }, onDone: () => void this.reload(true) });
  }

  // ───────────────────────────── 新建 ─────────────────────────────

  private toggleForm(): void {
    if (this.form) {
      void this.form.dismiss();
      return;
    }
    const origin = this.origin;
    const form = renderNewAccountForm(origin, machineName(origin), {
      onCreate: (req) => this.create(origin, req),
      onCancel: () => this.closeForm(),
      confirm: this.confirm,
      // 新号的映射档位照那台账号清单上给的（缺省那一家的，后端定）。
      slots: this.facts?.state.meta?.newSlots,
    });
    this.form = form;
    this.formSlot.replaceChildren(form.root);
    dispatcher.pushOverlay(this.formLayer);
    this.newBtn.setAttribute("aria-expanded", "true");
    form.focus();
  }

  private closeForm(): void {
    this.form = null;
    dispatcher.popOverlay(this.formLayer);
    this.formSlot.replaceChildren();
    this.newBtn.setAttribute("aria-expanded", "false");
  }

  /** 建好：订阅号开登录抽屉（登成了后端推一帧、行自己变「已登录」）；API 号 key 没存上 ⇒ 那一行展开。 */
  private async create(origin: Machine, req: NewAccountRequest): Promise<void> {
    const machine = machineName(origin);
    let change;
    try {
      change = await accountsAdd(origin, req);
    } catch (e) {
      failToast(copyText("acctPage.new.failed", { name: req.name }), e, { level: "error" });
      return;
    }
    this.closeForm();
    const key = this.key(req.name, origin);
    if (req.kind !== "api-key" && !req.credFile) {
      // 下一行照后端回的那几句（如「已开的终端要重读别名」），界面不另拼。
      toast(copyText("acctPage.new.done", { name: req.name, machine }), change.notes.join("\n"));
      openLoginDrawer({ origin, target: { kind: "account", account: req.name }, onDone: () => void this.reload(true) });
    } else {
      toast(copyText("acctPage.new.done", { name: req.name, machine }), [change.keyProblem, ...change.notes].filter((x): x is string => !!x).join("\n"), change.keyProblem ? { level: "error" } : {});
      if (change.keyProblem) this.open.add(key);
    }
    if (req.isDefault) void emit(SETTINGS_APPLIED_EVENT);
    await this.reload(true);
  }
}

// ───────────────────────────── 纯排版 ─────────────────────────────

/** 复制这个号的命令名（空格隔开）：写不进 ⇒ 报一条（不装作复制了）。 */
function copyCmds(cmds: readonly string[]): void {
  void writeClipboard(cmds.join(" ")).catch((e: unknown) => failToast(copyText("detail.act.failed"), e, { level: "error" }));
}

function mono(t: string): HTMLElement {
  const e = document.createElement("code");
  e.className = "acct-detail-mono";
  e.textContent = t;
  return e;
}

/** 那一号在额度账上那几行照摆，一行一条（那台写好的：收到几窗列几行 `5h 63% ↻18:30 +1h`，被拒那一句在最前）；每格的语气 fail ⇒ 红 · warn ⇒ 黄。 */
function fillQuota(el: HTMLElement, rows: readonly (readonly QuotaCell[])[]): void {
  for (const r of rows) {
    const line = document.createElement("div");
    line.className = "acct-row-quota-line";
    for (const c of r) {
      const s = document.createElement("span");
      s.textContent = c.text;
      if (c.tone === "fail") s.dataset.shade = "refused";
      else if (c.tone === "warn") s.dataset.shade = "warn";
      line.appendChild(s);
    }
    el.appendChild(line);
  }
}
