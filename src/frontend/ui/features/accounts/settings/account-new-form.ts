/**
 * 账号表上方就地展开的「新建账号」：名字 · 登录方式（订阅 / API key：地址 ＋ key ＋ 鉴权方式 ＋ 模型名映射）· 设为默认 · 导入已有登录。
 * 鉴权方式与映射那几格（[authPicker] · [modelCells]）改号那一处（`accounts-section.ts` 的［更换…］）同用。
 * 建目录、搭共享链接、写清单、放凭据或 key、补这个号的别名，全由那台机器的后端做（帧命令 `accounts-add`，
 * `src/frontend/ui/features/accounts/account-ops.ts`）。填表时每改一格问那台后端预演一次（不带 key）：预演过了主按钮才亮，
 * 「新增命令：workcc、workcct」是它答的别名名字，撞名 / 非法是它拒的那一句（与这台已有的号、已有的别名命令名都不许撞）。
 *
 * # ★ key 的纪律（`KS6`）
 *
 * 本文件里每一处 `.value =` 赋值的右边都只许是空串 —— 输入框从不预填、交出去之前先清空。
 * 由 `accounts-section.vitest.ts` 里 `KS6` 那条源码扫描钉着（人群含本文件）。
 */
import { accountsAdd, type AccountAddArgs } from "../account-ops";
import { copyText } from "../../../copy-table";
import { refusalIn } from "../../../ipc/chan-caller";

import { field } from "../../../kit/field";
import { button, buttonRow, setButtonLabel } from "../../../kit/button";
import { checkbox, radio } from "../../../kit/switch";
import { confirmDialog, type ConfirmFn } from "../../../kit/dialog";
import type { Machine } from "../../../ipc/origin";
import { saidOf } from "../../../kit/detail";
import type { AuthStyle } from "../../../generated/accounts/AuthStyle";
import type { KeyModels } from "../../../generated/accounts/KeyModels";

/**
 * 鉴权方式那一组（建号 · 改号同一组）：选中哪一项、它的说明照文案表；选了交 [onPick]。
 * 「交不交这一格」「要不要 key」只在这里判：交的是 [changed] 为真时的 [value]（没动 ⇒ 不交，那台照原样 / 缺省），[wantsKey] 假 ⇒ 不收 key。
 */
export interface AuthPick {
  root: HTMLElement;
  value(): AuthStyle;
  changed(): boolean;
  wantsKey(): boolean;
}

/** `AuthStyle` 闭集逐项：名字与说明照文案表。 */
const AUTH_COPY: Record<AuthStyle, { label: () => string; note: () => string }> = {
  bearer: { label: () => copyText("acctNew.auth.bearer"), note: () => copyText("beUpstreamTable.noteAuthStyleBearer.say") },
  "x-api-key": { label: () => copyText("acctNew.auth.xApiKey"), note: () => copyText("beUpstreamTable.noteAuthStyleXApiKey.say") },
  none: { label: () => copyText("acctNew.auth.none"), note: () => copyText("beUpstreamTable.noteAuthStyleNoAuth.say") },
};
const AUTH_STYLES = Object.keys(AUTH_COPY) as AuthStyle[];
/** 不写那一格时那台照哪一项（`AccountAddArgs.authStyle` 缺席 ⇒ bearer）：界面只在这一处记它，用来摆初选。 */
const AUTH_ABSENT: AuthStyle = "bearer";

/** [initial] 缺 ＝ 那一行没写那一格（新号 · key 表里没有那一行）⇒ 初选照 [AUTH_ABSENT]。 */
export function authPicker(initial: AuthStyle | undefined, onPick: (a: AuthStyle) => void): AuthPick {
  const start = initial ?? AUTH_ABSENT;
  const root = document.createElement("div");
  root.className = "acct-auth";
  const label = document.createElement("div");
  label.className = "acct-new-label";
  label.textContent = copyText("acctNew.auth.label");
  const radios = document.createElement("div");
  radios.className = "acct-new-radios";
  radios.setAttribute("role", "radiogroup");
  radios.setAttribute("aria-label", copyText("acctNew.auth.label"));
  const note = document.createElement("div");
  note.className = "acct-auth-note";
  let cur = start;
  const group = `acct-auth-${++formSeq}`;
  for (const a of AUTH_STYLES)
    radios.appendChild(
      radio(group, AUTH_COPY[a].label(), a === start, () => {
        cur = a;
        note.textContent = AUTH_COPY[a].note();
        onPick(a);
      }),
    );
  note.textContent = AUTH_COPY[start].note();
  root.append(label, radios, note);
  return { root, value: () => cur, changed: () => cur !== start, wantsKey: () => cur !== "none" };
}

/** 模型名映射那几格（一档一格，档位是那台给的 `modelSlots`）。 */
export interface ModelCells {
  root: HTMLElement;
  inputs: readonly HTMLInputElement[];
  /** 填了的那几档（建号交的）。 */
  filled(): KeyModels;
  /** 跟 [from] 比改了的那几档（改号交的；原有、清空了 ⇒ 空串摘掉那一档）。 */
  changed(from: KeyModels | undefined): KeyModels;
  clear(): void;
}

type Slot = keyof KeyModels;

/** 每一档的格名住文案表哪一把键（`KeyModels` 那几档逐项登）。 */
const SLOT_COPY: Record<Slot, () => string> = {
  main: () => copyText("acctNew.models.main"),
  small: () => copyText("acctNew.models.small"),
  subagent: () => copyText("acctNew.models.subagent"),
};

const isSlot = (s: string): s is Slot => s in SLOT_COPY;

/** 照 [slots] 画那几格、预填 [current]；一档都没有 ⇒ `null`（不画）。 */
export function modelCells(slots: readonly string[], current?: KeyModels): ModelCells | null {
  const known = slots.filter(isSlot);
  if (known.length === 0) return null;
  const root = document.createElement("div");
  root.className = "acct-models";
  const label = document.createElement("div");
  label.className = "acct-new-label";
  label.textContent = copyText("acctNew.models.label");
  const grid = document.createElement("div");
  grid.className = "acct-models-grid";
  const cells = known.map((s) => ({ s, f: field({ label: SLOT_COPY[s](), value: current?.[s] ?? "", placeholder: copyText("acctNew.models.help"), noteOnDemand: true }) }));
  for (const c of cells) grid.appendChild(c.f.root);
  root.append(label, grid);
  const inputs = cells.map((c) => c.f.input as HTMLInputElement);
  const pick = (keep: (s: Slot, v: string) => boolean): KeyModels => {
    const out: KeyModels = {};
    cells.forEach((c, i) => {
      const v = inputs[i]!.value.trim();
      if (keep(c.s, v)) out[c.s] = v;
    });
    return out;
  };
  return {
    root,
    inputs,
    filled: () => pick((_s, v) => v !== ""),
    changed: (from) => pick((s, v) => v !== (from?.[s] ?? "")),
    clear: () => {
      for (const input of inputs) input.value = "";
    },
  };
}

/** 接入方式 —— `§4.4` 那个岔口的两支。 */
export type AccountAccess = "subscription" | "apikey";

/** 交给调用方的那一份请求（就是 `accounts-add` 的入参；API 号那一支带着 key）。 */
export type NewAccountRequest = AccountAddArgs;

let formSeq = 0;

/** 命令名那一行：名字是那台后端预演时答的（`aliasNames`），这里只套一句话。 */
export function aliasHintFor(names: readonly string[]): string {
  return names.length ? copyText("acctNew.name.commands", { names: names.join(copyText("plan.page.listSep")) }) : "";
}

export interface NewAccountForm {
  root: HTMLElement;
  /** 焦点落在名字框。 */
  focus(): void;
  /** Esc：空表单直接收；填过先问「放弃填写？」。回 `true` ＝ 收了。 */
  dismiss(): Promise<boolean>;
}

/**
 * 画出那张表单。`onCreate` 收到的是一份**那台后端预演过**的请求（名字合法、API 号有 key 且地址可用）；
 * 不合法 / 预演没过时主按钮是灰的，就算被绕过 `disabled` 点了也不交出去。`onCancel`：表单收起。
 */
export function renderNewAccountForm(
  origin: Machine,
  machine: string,
  hooks: {
    onCreate: (req: NewAccountRequest) => void | Promise<void>;
    onCancel: () => void;
    confirm?: ConfirmFn;
    /** 新号那一家有哪几档模型名映射（那台在账号清单上给的）；缺 ⇒ 不画映射格。 */
    slots?: readonly string[];
  },
): NewAccountForm {
  const box = document.createElement("div");
  box.className = "acct-new";
  const title = document.createElement("div");
  title.className = "acct-new-title";
  title.textContent = copyText("acctPage.head.new");
  box.appendChild(title);

  const grid = document.createElement("div");
  grid.className = "acct-new-grid";
  const name = field({ label: copyText("acctNew.name.label"), placeholder: copyText("acctNew.name.example") });
  const nameIn = name.input as HTMLInputElement;
  const accessCol = document.createElement("div");
  accessCol.className = "acct-new-access";
  const accessLabel = document.createElement("div");
  accessLabel.className = "acct-new-label";
  accessLabel.textContent = copyText("acctNew.access.label");
  const radios = document.createElement("div");
  radios.className = "acct-new-radios";
  radios.setAttribute("role", "radiogroup");
  radios.setAttribute("aria-label", copyText("acctNew.access.label"));
  let access: AccountAccess = "subscription";
  const group = `acct-new-access-${++formSeq}`;
  const pick = (a: AccountAccess) => (): void => {
    access = a;
    sync();
  };
  radios.append(
    radio(group, copyText("acctNew.access.subscription"), true, pick("subscription")),
    radio(group, copyText("acctNew.key.label"), false, pick("apikey")),
  );
  accessCol.append(accessLabel, radios);
  const base = field({ label: copyText("machineForm.field.host"), placeholder: copyText("acctNew.base.example"), help: copyText("acctNew.base.help") });
  const baseIn = base.input as HTMLInputElement;
  baseIn.autocomplete = "off";
  baseIn.dataset.field = "base-url";
  const key = field({ label: copyText("acctNew.key.label"), help: copyText("acctNew.key.help", { machine }) });
  const keyIn = key.input as HTMLInputElement;
  keyIn.type = "password";
  keyIn.autocomplete = "off";
  // 地址 / key 两格各包一层（kit 输入框自己写了 display，不能直接拿 hidden 切它）。
  const baseCell = document.createElement("div");
  baseCell.className = "acct-new-cell";
  baseCell.appendChild(base.root);
  const keyCell = document.createElement("div");
  keyCell.className = "acct-new-cell";
  keyCell.appendChild(key.root);
  const authPick = authPicker(undefined, () => sync());
  const models = modelCells(hooks.slots ?? []);
  // 鉴权方式 · 映射各包一层占整行（只在 API 号那一支露着，拿 hidden 切的是这一层）。
  const authCell = document.createElement("div");
  authCell.className = "acct-new-wide";
  authCell.appendChild(authPick.root);
  const modelsCell = document.createElement("div");
  modelsCell.className = "acct-new-wide";
  grid.append(name.root, accessCol, baseCell, keyCell, authCell);
  if (models) {
    modelsCell.appendChild(models.root);
    grid.appendChild(modelsCell);
  }
  box.appendChild(grid);

  const extras = document.createElement("div");
  extras.className = "acct-new-extras";
  let makeDefault = false;
  const def = checkbox(copyText("acctPage.row.setDefault"), false, (on) => {
    makeDefault = on;
    sync();
  });
  def.dataset.field = "is-default";
  const importToggle = document.createElement("button");
  importToggle.type = "button";
  importToggle.className = "acct-new-import";
  importToggle.setAttribute("aria-expanded", "false");
  importToggle.textContent = copyText("acctNew.import.toggle");
  extras.append(def, importToggle);
  box.appendChild(extras);
  const cred = field({ label: copyText("acctNew.import.label"), placeholder: copyText("acctNew.import.example") });
  const credIn = cred.input as HTMLInputElement;
  const credCell = document.createElement("div");
  credCell.className = "acct-new-cell";
  credCell.hidden = true;
  credCell.appendChild(cred.root);
  box.appendChild(credCell);
  importToggle.addEventListener("click", () => {
    credCell.hidden = !credCell.hidden;
    importToggle.setAttribute("aria-expanded", String(!credCell.hidden));
  });

  const cancel = button({ label: copyText("kit.dialog.cancel") });
  const create = button({ label: copyText("acctNew.form.createLogin"), kind: "primary" });
  box.appendChild(buttonRow(cancel, create));

  /**
   * 这一份输入的意图（不带 key）：原样打的字，预演问的就是它 —— 名字 · 地址能不能用只由那台后端判（`accounts-add` 带 `dryRun`）。
   * 名字那一格还空着 ⇒ `null`（还没什么可问）。
   */
  const intent = (): AccountAddArgs | null => {
    if (!nameIn.value) return null;
    const args: AccountAddArgs = { name: nameIn.value, kind: access === "apikey" ? "api-key" : "subscription" };
    if (makeDefault) args.isDefault = true;
    if (access === "apikey") {
      if (baseIn.value !== "") args.baseUrl = baseIn.value;
      // 鉴权方式没动 ⇒ 不写那一格（那台照缺省）；映射只交填了的档。
      if (authPick.changed()) args.authStyle = authPick.value();
      const m = models?.filled() ?? {};
      if (Object.keys(m).length > 0) args.models = m;
    } else if (credIn.value !== "") {
      args.credFile = credIn.value;
    }
    return args;
  };

  /** 那台后端对「这一份输入」预演过了 ⇒ `true`（只认最后一问）。主按钮要它为真。 */
  let dryOk = false;
  let asked = 0;
  /** 交不交 key：API 号、鉴权方式不是「不发鉴权头」。 */
  const wantsKey = (): boolean => access === "apikey" && authPick.wantsKey();
  /** 本侧那几格齐不齐（要交 key 的还要有 key）。 */
  const filled = (): boolean => intent() !== null && (!wantsKey() || keyIn.value.trim() !== "");
  const dirty = (): boolean => [nameIn, baseIn, keyIn, credIn, ...(models?.inputs ?? [])].some((i) => i.value.trim() !== "");

  const sync = (): void => {
    const apikey = access === "apikey";
    baseCell.hidden = !apikey;
    keyCell.hidden = !wantsKey();
    authCell.hidden = !apikey;
    modelsCell.hidden = !apikey;
    importToggle.hidden = apikey;
    if (apikey) credCell.hidden = true;
    setButtonLabel(create, apikey ? copyText("acctNew.form.create") : copyText("acctNew.form.createLogin"));
    const cur = intent();
    name.setError(null);
    base.setError(null);
    create.disabled = true;
    dryOk = false;
    const my = ++asked;
    if (cur === null) {
      setNameHelp("");
      return;
    }
    void accountsAdd(origin, { ...cur, dryRun: true }).then(
      (plan) => {
        if (my !== asked) return; // 输入又变了：这一问作废
        setNameHelp(aliasHintFor(plan.aliasNames));
        dryOk = true;
        create.disabled = !filled();
      },
      (e: unknown) => {
        if (my !== asked) return;
        setNameHelp("");
        // 挑格照那台回的码：`bad_args` 是地址那一格（表单里只有它会被这样拒），其余落在名字上。
        (refusalIn(e)?.code === "bad_args" ? base : name).setError(saidOf(e));
      },
    );
  };
  const nameHelp = name.root.lastElementChild as HTMLElement;
  const setNameHelp = (t: string): void => {
    if (!name.root.dataset.error) nameHelp.textContent = t;
  };

  for (const el of [nameIn, baseIn, credIn, ...(models?.inputs ?? [])]) el.addEventListener("input", sync);
  // key 那一格不进预演（预演不带 key）：只重算主按钮亮不亮。
  keyIn.addEventListener("input", () => {
    create.disabled = !(dryOk && filled());
  });
  nameIn.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter" && !create.disabled) {
      ev.preventDefault();
      create.click();
    }
  });

  const clear = (): void => {
    nameIn.value = "";
    keyIn.value = "";
    baseIn.value = "";
    credIn.value = "";
    models?.clear();
  };
  cancel.addEventListener("click", () => {
    clear();
    hooks.onCancel();
  });
  create.addEventListener("click", () => {
    const cur = intent();
    if (cur === null || !dryOk || !filled()) return;
    const req: NewAccountRequest = { ...cur };
    if (wantsKey()) req.key = keyIn.value.trim();
    // 先清空再交出去：明文在 DOM 里停留的时间越短越好（`KS6`）。
    clear();
    sync();
    void hooks.onCreate(req);
  });

  sync();
  return {
    root: box,
    focus: () => nameIn.focus(),
    dismiss: async () => {
      if (dirty()) {
        const ok = await (hooks.confirm ?? confirmDialog)({ title: copyText("acctNew.discard.title"), action: copyText("kit.drawer.discard") });
        if (!ok) return false;
      }
      clear();
      hooks.onCancel();
      return true;
    },
  };
}
