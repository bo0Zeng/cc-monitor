// A3 accounts store 纯函数 + 缓存 + config 读写测试（vitest + jsdom）。
import { describe, it, expect, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
// config 写只交补丁；替身记下交出去的补丁，不应用。
vi.mock("../../../src/frontend/ui/config", async (orig) => (await import("./config-patch-fake")).mockedConfigModule(orig));
// 记账失败要出声：只换 toast 这一个出口，判据读它收到了什么。
// 账号选不了的那句提示由 `withAccount` 自己出（调用方不各带「账号不可用」回调）。
vi.mock("../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn() }));
// 上次值交本机后端记那一跳另有判据（`last-seen.vitest.ts`）；这里数的是账号那一问。
vi.mock("../../../src/frontend/ui/features/machines/footprint/last-seen", () => ({ rememberSeen: vi.fn(async () => {}), recallSeen: vi.fn(async () => null) }));

import { invoke } from "@tauri-apps/api/core";
import { loadConfig } from "../../../src/frontend/ui/config";
import { deriveUi, defaultAccount, accountColorsActive, type AccountsState, type Account } from "../../../src/frontend/ui/features/accounts/accounts";
import { accountsAgentProfile, fetchAccounts } from "../../../src/frontend/ui/features/accounts/account-reads";
import { AGENT_PROFILE_TABLE } from "../../../src/frontend/ui/generated/agent-profile-table";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { chosenAccount } from "../../../src/frontend/ui/features/sessions/launch/launch-account";
import {
  accountReadCalls,
  chanArgsJson,
  isChanCall,
  withAccountReads,
  withHistoryReads,
  type ChanCallArgs,
} from "../../test-support/chan-fake";
import { nonEmpty } from "../../test-support/non-empty";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;
const loadCfg = loadConfig as unknown as ReturnType<typeof vi.fn>;

function acct(p: Partial<Account>): Account {
  return {
    name: "z",
    email: "z@example.test",
    configDir: "/h/.claude-alt/z",
    isDefault: false,
    mode: "isolated",
    exists: true,
    loggedIn: true,
    authKind: "subscription",
    authReady: true,
    selectable: true,
    badge: { text: copyText("accounts.badge.signedIn"), warn: false },
    ...p,
  };
}
/** 夹具照成品写：`selectable` · `meta.effectiveDefault` 是那台后端写好的格（规则住 `acct-core`，金样见下）。 */
function state(p: Partial<AccountsState>, effectiveDefault: string | null = null): AccountsState {
  return {
    origin: "devbox",
    available: true,
    oldBackend: false,
    error: null,
    notice: null,
    meta: {
      enabled: true,
      manifestPath: "/h/.claude-alt/accounts.json",
      updatedAt: null,
      count: 0,
      error: null,
      effectiveDefault,
      // 账号块那一形 · 号色开不开是那台写好的格（判法住后端 `library::list_faces`）：夹具照成品给，用例要别的值自己写。
      face: "ready",
      colorsActive: false,
    },
    accounts: [],
    ...p,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("deriveUi 降级矩阵（DESIGN §7）", () => {
  // 🔴 没有「daemonless → hidden」这一档：`accounts.rs::cfg_for` 不产出那条错误串（定框 `K35`），
  //    `AccountsUi` 没有 `hidden`。
  // 要求：「后端需更新在任何查询失败时都显示」⇒「只在真的版本不够时显示；查询失败按码说查询失败」。
  it("🔴 K-R59 · WF2：`available:false` 按失败种类分 —— 对端不认 ⇒ needs-update；其余 ⇒ query-failed；不再有「安静隐藏」那一档", () => {
    const failed = deriveUi(state({ available: false, error: "壳·离线" }));
    expect(failed).toEqual({ kind: "query-failed" });
    // 原因串里碰巧有「过旧」也不算（不按串猜）：种类只看 `oldBackend`。
    expect(deriveUi(state({ available: false, error: "版本过旧？" })).kind).toBe("query-failed");
  });
  it("旧 backend（对端说不认这条命令）→ needs-update", () => {
    const ui = deriveUi(state({ available: false, oldBackend: true, error: "远端后端不支持账号查询（版本过旧）——请更新 backend" }));
    expect(ui.kind).toBe("needs-update");
  });
  it("未启用（face:notEnabled）→ not-enabled；成品里没有清单路径那一格", () => {
    const ui = deriveUi(
      state({ meta: { enabled: false, manifestPath: "/h/.claude-alt/accounts.json", updatedAt: null, count: 0, error: "manifest 不可读", effectiveDefault: null, face: "notEnabled", colorsActive: false } }),
    );
    expect(ui).toEqual({ kind: "not-enabled" });
  });
  it("★ 不能用的三形只交那一形、不另带原因（没人读；没问到的原因各处直接读 `error`）", () => {
    const meta = { ...state({}).meta!, face: "notEnabled" as const };
    expect(deriveUi(state({ meta }))).toEqual({ kind: "not-enabled" });
    expect(deriveUi(state({ available: false, oldBackend: true, error: "不认" }))).toEqual({ kind: "needs-update" });
  });
  it("★ 那一形照那台写好的 meta.face：说 notEnabled ⇒ not-enabled（哪怕夹具里列着号、enabled 为真：界面不自己数）", () => {
    const meta = { ...state({}).meta!, face: "notEnabled" as const };
    expect(deriveUi(state({ meta, accounts: [acct({ name: "z", isDefault: true })] })).kind).toBe("not-enabled");
    expect(deriveUi(state({ accounts: [] })).kind, "说 ready 就是 ready（数号是那台的事）").toBe("ready");
  });
  it("有账号 → ready", () => {
    const ui = deriveUi(state({ accounts: [acct({ name: "z", isDefault: true })] }));
    expect(ui.kind).toBe("ready");
    if (ui.kind === "ready") expect(ui.accounts).toHaveLength(1);
  });
});

/**
 * 「这个号能不能选 · 默认号是谁」跨三处的金样（`tests/__fixtures__/account-default.golden.json`）：
 * 后端清单成品逐号写 `selectable`、`meta` 写 `effectiveDefault`（`library_tests` 钉）；命令行不带号落的是同一个（`plan_tests` 钉）；
 * 界面只照抄那两格 —— 这里按金样的期望造成品，界面读出的默认号与金样相等（不另判：`isDefault` 与 `selectable` 故意反着也照成品）。
 * 能选的号各处直接读成品的 `selectable`，界面不另算一份，这里不再钉。
 */
describe("默认号照那台写好的格（跨三处金样）", () => {
  const golden = JSON.parse(readFileSync(resolve(__dirname, "../../__fixtures__/account-default.golden.json"), "utf8")) as {
    cases: { what: string; accounts: { name: string; hasDir: boolean; isDefault: boolean; mode: string; authReady: boolean; exists: boolean }[]; effectiveDefault: string | null; selectable: string[] }[];
  };
  it("金样没被删薄", () => {
    nonEmpty(golden.cases);
  });
  for (const c of golden.cases) {
    it(c.what, () => {
      const accounts = c.accounts.map((a) =>
        acct({ name: a.name, configDir: a.hasDir ? `/h/${a.name}` : null, isDefault: a.isDefault, mode: a.mode, authReady: a.authReady, exists: a.exists, selectable: c.selectable.includes(a.name) }),
      );
      const s = state({ accounts }, c.effectiveDefault);
      expect(defaultAccount(s)?.name ?? null).toBe(c.effectiveDefault);
    });
  }
  it("界面不另判：成品说谁就是谁（与 isDefault · 鉴权那几格反着给也照成品）", () => {
    const s = state({ accounts: [acct({ name: "z", isDefault: true, selectable: false }), acct({ name: "b", authReady: false, selectable: true })] }, "b");
    expect(defaultAccount(s)?.name).toBe("b");
  });
});


describe("accountColorsActive（account-ux U8：单账号/降级时账号色系统休眠）", () => {
  const sel = (name: string): Account => acct({ name });
  /** 那台写好的号色开不开（判法：能选的号至少两个，住后端 `library::list_faces`）。 */
  const colors = (on: boolean, p: Partial<AccountsState> = {}) => state({ ...p, meta: { ...state({}).meta!, colorsActive: on } });
  it("★ 照那台写好的 meta.colorsActive：说开就开、说关就关（界面不数能选的号）", () => {
    expect(accountColorsActive(colors(true, { accounts: [sel("wei")] }))).toBe(true);
    expect(accountColorsActive(colors(false, { accounts: [sel("wei"), sel("amy")] }))).toBe(false);
  });
  it("available=false（老 backend / 查询失败）→ 休眠，哪怕那一格说开", () => {
    expect(accountColorsActive(colors(true, { available: false, accounts: [sel("wei"), sel("amy")] }))).toBe(false);
  });
});



describe("fetchAccounts：要用时问后端，界面不存一份", () => {
  // backend 的本机 origin（`<local>`）⇒ 问本机后端，不拿它去问远端。
  // 本机与远端同一条路：经通道问 `<local>` 那条长连接的 `accounts-list`（后端出成品）。
  it("A3 / C4c：`<local>` 经通道问本机后端（`accounts-list` 发给 `<local>`），不是拿 `<local>` 去问远端配置", async () => {
    loadCfg.mockResolvedValue({});
    invokeMock.mockImplementation(withHistoryReads(withAccountReads(() => ({ available: true, error: null, meta: null, accounts: [acct({})] }))));
    const st = await fetchAccounts("<local>");
    expect(invokeMock).toHaveBeenCalledTimes(1);
    expect(accountReadCalls(invokeMock.mock.calls, "list_local_accounts")).toHaveLength(1);
    expect(st.available).toBe(true);
  });
  it("★ 每一次要用都问一次后端（没有缓存、没有 force 这一说）：两次就是两问，第二次拿到的是后端此刻的答", async () => {
    loadCfg.mockResolvedValue({});
    let n = 0;
    invokeMock.mockImplementation(withHistoryReads(withAccountReads(() => ({ available: true, error: null, meta: null, accounts: [acct({ name: `z${++n}` })] }))));
    await fetchAccounts("devbox");
    const again = await fetchAccounts("devbox");
    expect(invokeMock, "第二次拿了界面存的那一份").toHaveBeenCalledTimes(2);
    expect(again.accounts.map((a) => a.name)).toEqual(["z2"]);
  });
  it("没问到 ⇒ 此刻的事实照旧是不可用（上次那份只问本机后端，见 `last-seen.vitest.ts`）", async () => {
    loadCfg.mockResolvedValue({});
    const meta = { enabled: true, manifestPath: "/a/accounts.json", updatedAt: null, count: 1, error: null };
    invokeMock.mockImplementation(withHistoryReads(withAccountReads(() => ({ available: true, error: null, meta, accounts: [acct({})] }))));
    expect((await fetchAccounts("devbox")).available).toBe(true);
    invokeMock.mockImplementation(withHistoryReads(withAccountReads(() => Promise.reject(copyText("beServer.words.cantConnect")))));
    const down = await fetchAccounts("devbox");
    expect(down.available).toBe(false);
    expect(down.accounts, "上次的混进了此刻的事实").toEqual([]);
    expect(down.last ?? null, "本机后端没记着那台，界面也不另记一份").toBeNull();
  });
  it("账号页那一家的画像与 `accounts-list` 线上交的 `agent` 是同一家，画像取自后端生成的画像表（不写死）", async () => {
    loadCfg.mockResolvedValue({});
    invokeMock.mockImplementation(withHistoryReads(withAccountReads(() => ({ available: true, error: null, meta: null, accounts: [acct({})] }))));
    await fetchAccounts("<local>");
    const sent = invokeMock.mock.calls.filter((c) => isChanCall(c[0] as string, c[1], "accounts-list"));
    expect(sent).toHaveLength(1);
    const agent = (chanArgsJson(sent[0][1] as ChanCallArgs) as { agent: string }).agent;
    const p = accountsAgentProfile();
    expect(p, "查不到账号页那一家的画像").not.toBeNull();
    expect(AGENT_PROFILE_TABLE).toContain(p);
    expect(p!.agent).toBe(agent);
  });
  it("invoke throw（远端没配）→ available:false 不崩", async () => {
    loadCfg.mockResolvedValue({});
    invokeMock.mockImplementation(withHistoryReads(withAccountReads(() => (Promise.reject("远端 'x' 未配置")))));
    const s = await fetchAccounts("x");
    expect(s.available).toBe(false);
    expect(s.error).toContain("未配置");
  });
});


// F05：resolveAccount 纯函数——withAccount 内部决策逻辑的可独立测试版本。



describe("Z01 账号 0（configDir 缺席）", () => {
  it("deriveUi 把降级说明透传出去（绝不静默）", () => {
    const st = state({ accounts: [acct({})], notice: "远端后端版本较旧：…" });
    const ui = deriveUi(st);
    expect(ui.kind).toBe("ready");
    if (ui.kind === "ready") expect(ui.notice).toContain("后端");
  });

  it("无缺时 notice 为 null", () => {
    const ui = deriveUi(state({ accounts: [acct({})] }));
    if (ui.kind === "ready") expect(ui.notice).toBeNull();
  });
});


// ============================================================================
// 鉴权方式那一维
// ============================================================================
//
// 能不能选 · 号色开不开都由那台写好（`selectable` · `meta.colorsActive`，规则与金样在 Rust 的 `acct_core`）；
// 界面这一侧只剩：api-key 号缺凭据文件也照成品当得了默认号。
describe("K-A1 鉴权方式：api-key 号不再因为缺凭据文件而不可用", () => {
  /** api-key 号，**目录里没有 `.credentials.json`**（⇒ `loggedIn:false`）。 */
  const apiKey = (name = "api") =>
    acct({
      name,
      configDir: `/h/.claude-alt/${name}`,
      loggedIn: false,
      authKind: "api-key",
      // 两个 Rust 生产者都会填它（值由 `acct_core::auth_ready` · `account_selectable` 算）。
      authReady: true,
      selectable: true,
    });

  it("★ KAY2 级联③：能当默认号（跟随选中它 · 与会话的号比都由那台后端判）", () => {
    const st = state({ accounts: [apiKey()] }, "api");
    expect(defaultAccount(st)?.name).toBe("api");
  });
});



// ═════════════════════════════════════════════════════════════════════════════
// **取值口的行为判据**
// ═════════════════════════════════════════════════════════════════════════════
//
// ★★ `D2` 现打过两刀，**两刀都是 1495 全绿**：
// ① 把取值口掏空成「永远说不出账号」；② 把它头注**逐字禁止**的那条回落
//（有 pin 但不可选 ⇒ 下沉到当前号）真加进生产段。
// ⇒ 那时只有两条**源码形状**判据（数调用点），一条量行为的都没有。
// 本组就是那两刀的反面：**掏空必须红，加回落也必须红。**

// ═══════════════════════════════════════════════════════════════════════════
// **拿身份 token 回填新会话的 sid**
//
// ★★ 本组买的是「**拿 token 说出了一个它自己里面没有的 sid**」——
//    输入里 token 与 sid 是两个独立的格，输出必须是**那一条**的 sid，
//    而不是「第一条」「唯一一条」或任何与 token 无关的东西。
// ⚠ **人群只算「新开」那一支**：resume 那一支会退化成布尔谓词
//   （token 就是 sid ⇒ 答案要么是它自己要么 `null`），本组一格都不为它写。
// ═══════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════
// **待回填表** —— 起会话方把 pin 写得出来
// ═══════════════════════════════════════════════════════════════════════════

describe("launch-account：点名那一格", () => {
  it("账号 0 ⇒ base；名字 ⇒ 按名字（线上只有名字那一形）", () => {
    expect(chosenAccount(null)).toEqual({ kind: "base" });
    expect(chosenAccount("z")).toEqual({ kind: "named", name: "z" });
  });
});
