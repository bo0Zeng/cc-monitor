// 账号表上方就地展开的「新建账号」表单 —— 岔口在表单里、「哪个账号」只问一次、主按钮不是红色。
//
// 本文件判**表单自己**：交出去的请求形状、两支的显隐、校验挡不挡得住绕过 disabled 的点击、撞名那一句是那台说的、
// 「新增命令」是那台答的别名名字、Esc 填过先问。
//
// 预演那几步由那台后端出（帧命令 `accounts-add` 带 `dryRun`）：判据假扮通道那一跳，用罐头答（`accountsFakeInvoke`）
// —— 不在 JS 里再写一份规划器。输入一变表单就问一次，所以每次输入之后要等那一问回来（`settle()`）。
import { describe, it, expect, vi, beforeEach } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invokeMock(...a) }));

import { renderNewAccountForm, aliasHintFor, type NewAccountRequest } from "../../../../src/frontend/ui/features/accounts/settings/account-new-form";
import { accountsFakeInvoke, chanArgsJson, isChanCall, refusedReply, type ChanCallArgs } from "../../../test-support/chan-fake";
import { copyText } from "../../../../src/frontend/ui/copy-table";

/** 表单问的那几发预演（交给了哪台 ＋ 请求体）。 */
const asked: ChanCallArgs[] = [];
/** 下一发预演要不要让那台后端拒（`null` = 照罐头答）：那一句 ＋ 码（缺省 `refused`）。 */
let refuse: string | null = null;
let refuseCode = "refused";

beforeEach(() => {
  asked.length = 0;
  refuse = null;
  refuseCode = "refused";
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: unknown) => {
    if (isChanCall(cmd, args, "accounts-add")) {
      asked.push(args);
      if (refuse !== null) return Promise.reject(refusedReply(refuseCode, refuse));
      return accountsFakeInvoke(args);
    }
    return Promise.reject(new Error(`判据没料到这一发：${cmd}`));
  });
});

/** 等表单那一问回来（通道那几跳全是微任务）。 */
async function settle(): Promise<void> {
  for (let i = 0; i < 30; i++) await Promise.resolve();
}

function form(confirmAnswer = true, slots: readonly string[] = []) {
  const seen: NewAccountRequest[] = [];
  let cancelled = 0;
  const asks: string[] = [];
  const f = renderNewAccountForm("<local>", "devbox", {
    slots,
    onCreate: (r) => {
      seen.push(r);
    },
    onCancel: () => {
      cancelled++;
    },
    confirm: (spec) => {
      asks.push(spec.title);
      return confirmAnswer;
    },
  });
  const el = f.root;
  document.body.replaceChildren(el);
  const byLabel = (t: string): HTMLInputElement => {
    const l = [...el.querySelectorAll("label")].find((x) => x.textContent === t && x.htmlFor !== "")!;
    return el.querySelector<HTMLInputElement>(`#${l.htmlFor}`)!;
  };
  const name = byLabel(copyText("acctNew.name.label"));
  const key = byLabel("API key");
  const base = byLabel(copyText("machineForm.field.host"));
  const cred = byLabel(copyText("acctNew.import.label"));
  const radio = (t: string) => [...el.querySelectorAll<HTMLLabelElement>("label")].find((l) => l.textContent === t)!.querySelector("input")!;
  const btn = (t: string) => [...el.querySelectorAll("button")].find((b) => b.textContent === t)!;
  const type = async (inp: HTMLInputElement, v: string) => {
    inp.value = v;
    inp.dispatchEvent(new Event("input"));
    await settle();
  };
  const pick = async (t: string) => {
    radio(t).click();
    await settle();
  };
  const fieldOf = (inp: HTMLInputElement) => inp.closest<HTMLElement>("div[class]")!.parentElement!.closest<HTMLElement>("div")!;
  return { f, el, seen, name, key, base, cred, radio, btn, type, pick, fieldOf, byLabel, asks, cancelled: () => cancelled };
}

const SUB = copyText("acctNew.access.subscription");

describe("新建账号表单", () => {
  it("量具自检：两支、四个输入框、两颗按钮都找得到（否则下面全是空真）", () => {
    const f = form();
    for (const x of [f.name, f.key, f.base, f.cred, f.radio(SUB), f.radio("API key")]) expect(x).toBeTruthy();
    expect(f.btn(copyText("acctNew.form.createLogin"))).toBeTruthy();
    expect(f.btn(copyText("kit.dialog.cancel"))).toBeTruthy();
  });

  it("默认是「订阅」：地址 / key 两格藏着、主按钮「创建并登录」；切到 API key 两格出来、主按钮「创建」、导入那一项藏起", async () => {
    const f = form();
    const hidden = (i: HTMLInputElement) => i.closest<HTMLElement>("[hidden]") !== null;
    expect([hidden(f.base), hidden(f.key)]).toEqual([true, true]);
    await f.pick("API key");
    expect([hidden(f.base), hidden(f.key)]).toEqual([false, false]);
    expect(f.btn(copyText("acctNew.form.create"))).toBeTruthy();
    expect(f.btn(copyText("acctNew.import.toggle")).hidden).toBe(true);
    expect(f.el.textContent).toContain(copyText("acctNew.key.help", { machine: "devbox" }));
  });

  it("名字下面「新增命令：teamcc、teamcct」是那台预演答的别名名字", async () => {
    const f = form();
    await f.type(f.name, "team");
    expect(f.el.textContent).toContain(copyText("acctNew.name.commands", { names: "teamcc、teamcct" }));
    expect(aliasHintFor([])).toBe("");
  });

  it("订阅：交出去的是 {name, kind: subscription, credFile?}，交完各格清空", async () => {
    const f = form();
    await f.type(f.name, "team");
    f.btn(copyText("acctNew.import.toggle")).click();
    await f.type(f.cred, "~/snap.json");
    expect(f.btn(copyText("acctNew.form.createLogin")).disabled).toBe(false);
    f.btn(copyText("acctNew.form.createLogin")).click();
    expect(f.seen).toEqual([{ name: "team", kind: "subscription", credFile: "~/snap.json" }]);
    expect([f.name.value, f.cred.value, f.key.value]).toEqual(["", "", ""]);
  });

  it("API key：没填 key 时主按钮是灰的，填了才交；交出去带 key、不带凭据文件；预演从不带 key", async () => {
    const f = form();
    await f.type(f.name, "team");
    await f.pick("API key");
    expect(f.btn(copyText("acctNew.form.create")).disabled).toBe(true);
    f.btn(copyText("acctNew.form.create")).click(); // jsdom 里 disabled 不拦 click —— 表单自己也得挡
    expect(f.seen).toEqual([]);
    await f.type(f.key, "  sk-ant-TYPED  ");
    expect(f.btn(copyText("acctNew.form.create")).disabled).toBe(false);
    f.btn(copyText("acctNew.form.create")).click();
    expect(f.seen).toEqual([{ name: "team", kind: "api-key", key: "sk-ant-TYPED" }]);
    for (const a of asked) expect((chanArgsJson(a) as { key?: string }).key, "预演带上了 key 的明文").toBeUndefined();
    expect(f.key.value, "交完 key 还留在输入框里").toBe("");
  });

  it("名字不合法：界面不判，原样问那台；说的是那台拒的原话、灰掉、绕过 disabled 点也不交；撞名同理", async () => {
    const f = form();
    const said = copyText("beAcctPlan.name.shape", { name: '"B!"', max: 32 });
    refuse = said;
    await f.type(f.name, "B!");
    expect(chanArgsJson(asked.at(-1)!)).toEqual({ name: "B!", kind: "subscription", dryRun: true });
    expect(f.btn(copyText("acctNew.form.createLogin")).disabled).toBe(true);
    expect(f.name.closest("[data-error]")?.textContent).toContain(said);
    f.btn(copyText("acctNew.form.createLogin")).click();
    expect(f.seen).toEqual([]);
    refuse = null;
    await f.type(f.name, " team ");
    expect((chanArgsJson(asked.at(-1)!) as { name: string }).name, "名字被界面改过（trim）才交").toBe(" team ");
    refuse = copyText("beAcctPlan.add.taken", { name: "team" });
    await f.type(f.name, "team");
    expect(f.el.textContent).toContain(copyText("beAcctPlan.add.taken", { name: "team" }));
    expect(f.btn(copyText("acctNew.form.createLogin")).disabled).toBe(true);
  });

  it("名字框里 Enter ＝ 点主按钮（合法时）", async () => {
    const f = form();
    await f.type(f.name, "team");
    f.name.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    expect(f.seen).toEqual([{ name: "team", kind: "subscription" }]);
  });

  it("地址：原样交那台预演；它以 bad_args 拒 ⇒ 那一句落在地址格、主按钮灰；留空不带 baseUrl", async () => {
    const f = form();
    await f.type(f.name, "team");
    await f.pick("API key");
    expect(chanArgsJson(asked.at(-1)!)).toEqual({ name: "team", kind: "api-key", dryRun: true });
    const said = copyText("beUpstreamTable.whyPlaintextOffLoopback.say");
    refuse = said;
    refuseCode = "bad_args";
    await f.type(f.base, " http://api.example.test ");
    expect((chanArgsJson(asked.at(-1)!) as { baseUrl?: string }).baseUrl).toBe(" http://api.example.test ");
    await f.type(f.key, "sk");
    expect(f.btn(copyText("acctNew.form.create")).disabled).toBe(true);
    expect(f.base.closest("[data-error]")?.textContent).toContain(said);
    expect(f.name.closest("[data-error]"), "地址的毛病记到了名字头上").toBeNull();
    refuse = null;
    await f.type(f.base, "https://api.example.test");
    await f.type(f.key, "sk");
    expect(f.base.closest("[data-error]")).toBeNull();
    expect(f.btn(copyText("acctNew.form.create")).disabled).toBe(false);
  });

  it("★ 鉴权方式：默认 Bearer 不交那一格；选「不发鉴权头」⇒ key 那格藏起、不填 key 也能交、交出去带 authStyle none 不带 key；预演也带它", async () => {
    const f = form();
    const hidden = (i: HTMLInputElement) => i.closest<HTMLElement>("[hidden]") !== null;
    await f.type(f.name, "team");
    expect(hidden(f.radio(copyText("acctNew.auth.bearer"))), "订阅那一支露着鉴权方式").toBe(true);
    await f.pick("API key");
    expect(f.radio(copyText("acctNew.auth.bearer")).checked).toBe(true);
    expect(f.el.textContent).toContain(copyText("beUpstreamTable.noteAuthStyleBearer.say"));
    await f.pick(copyText("acctNew.auth.none"));
    expect(hidden(f.key)).toBe(true);
    expect(f.el.textContent).toContain(copyText("beUpstreamTable.noteAuthStyleNoAuth.say"));
    expect(chanArgsJson(asked.at(-1)!)).toEqual({ name: "team", kind: "api-key", authStyle: "none", dryRun: true });
    expect(f.btn(copyText("acctNew.form.create")).disabled).toBe(false);
    f.btn(copyText("acctNew.form.create")).click();
    expect(f.seen).toEqual([{ name: "team", kind: "api-key", authStyle: "none" }]);
  });

  it("★ 鉴权方式选 x-api-key ⇒ 交出去带 authStyle x-api-key 与 key", async () => {
    const f = form();
    await f.type(f.name, "team");
    await f.pick("API key");
    await f.pick(copyText("acctNew.auth.xApiKey"));
    expect(f.el.textContent).toContain(copyText("beUpstreamTable.noteAuthStyleXApiKey.say"));
    await f.type(f.key, "sk-x");
    f.btn(copyText("acctNew.form.create")).click();
    expect(f.seen).toEqual([{ name: "team", kind: "api-key", authStyle: "x-api-key", key: "sk-x" }]);
  });

  it("★ 模型名映射：照交进来的档位一档一格（订阅那一支藏着）；填了的档进 models、空的不交；没有档位 ⇒ 一格都不画", async () => {
    const none = form();
    await none.pick("API key");
    expect(none.el.textContent).not.toContain(copyText("acctNew.models.label"));
    const f = form(true, ["main", "small"]);
    const hidden = (i: HTMLInputElement) => i.closest<HTMLElement>("[hidden]") !== null;
    const main = f.byLabel(copyText("acctNew.models.main"));
    const small = f.byLabel(copyText("acctNew.models.small"));
    expect(f.el.textContent).not.toContain(copyText("acctNew.models.subagent"));
    expect([hidden(main), hidden(small)]).toEqual([true, true]);
    await f.type(f.name, "team");
    await f.pick("API key");
    expect([hidden(main), hidden(small)]).toEqual([false, false]);
    await f.type(main, "m-main");
    expect((chanArgsJson(asked.at(-1)!) as { models?: unknown }).models).toEqual({ main: "m-main" });
    await f.type(f.key, "sk");
    f.btn(copyText("acctNew.form.create")).click();
    expect(f.seen).toEqual([{ name: "team", kind: "api-key", models: { main: "m-main" }, key: "sk" }]);
    expect(main.value, "交完各格清空").toBe("");
  });

  it("名字空着：不问那台、不报错、主按钮灰", async () => {
    const f = form();
    await f.type(f.name, "");
    expect(asked).toEqual([]);
    expect(f.el.querySelector("[data-error]")).toBeNull();
    expect(f.btn(copyText("acctNew.form.createLogin")).disabled).toBe(true);
  });

  it("Esc：空表单直接收；填过先问「放弃填写的内容」，答不放弃就不收", async () => {
    const a = form();
    expect(await a.f.dismiss()).toBe(true);
    expect([a.asks, a.cancelled()]).toEqual([[], 1]);
    const b = form(false);
    await b.type(b.name, "team");
    expect(await b.f.dismiss()).toBe(false);
    expect([b.asks, b.cancelled()]).toEqual([[copyText("acctNew.discard.title")], 0]);
  });
});
