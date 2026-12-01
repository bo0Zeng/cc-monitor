// 机器页 ②「别名」：接入那一格（先显示现状）＋ 清单那一块挂在下面（清单自己的判据在 `profiles-list.vitest.ts`）。
//
// 这里钉的是接入那一半与整块的读法：接入在最上 · 同名函数交给清单那一块画三个选择 · 构造零 I/O · 重读 · 远端同一个组件。
// shell 文本长什么样归后端 `tests/backend/control/sessions/launch/aliases/`，本文件一个字节的 shell 文本都不断言。
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import type { ExecPolicy } from "../../../../src/frontend/ui/features/sessions/launch/alias-reads";
import type { AliasNameClash as NameClash } from "../../../../src/frontend/ui/generated/sessions/AliasNameClash";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import type { UserPath } from "../../../../src/frontend/ui/generated/sessions/UserPath";

const flush = async (): Promise<void> => {
  for (let i = 0; i < 12; i += 1) await Promise.resolve();
};

// 一份组件、平台由那台读回里答 ⇒ 同一套断言对回包的两种 shell 各跑一遍，平台那几格（tmux 能力 · 首开发哪几发 · PowerShell 那几格）各有各的期望。
type Plat = "posix" | "powershell";

describe.each<Plat>(["posix", "powershell"])("buildAliasManager（%s）", (plat) => {
  let seen: Array<{ cmd: string; args?: unknown }>;
  const toasted: string[] = [];
  let blockAt: Set<string>;
  let clashes: NameClash[];
  let autoLaunchFail: string | null;
  let userPathAt: (op: string) => UserPath;
  let policyA: ExecPolicy | null;
  let policyAfter: ExecPolicy | null;
  let onPathSaid: string;
  let readFails: boolean;
  /** 壳命令 `os_open` 收到的每一样（「用系统编辑器打开」那一键）。 */
  const osOpen = vi.fn((_what: unknown) => Promise.resolve());

  // 显示形是那台写好的（`/h` 底下 ⇒ `~/…`）；界面照抄，不拿家目录自己缩。
  const cand = (path: string, over: { exists?: boolean; policy?: ExecPolicy | null } = {}) => ({
    path,
    shown: path.replace(/^\/h\//, "~/"),
    sourced: blockAt.has(path),
    policy: over.policy ?? null,
    exists: over.exists ?? true,
    unreadable: null,
    blockLines: 4,
    block: {
      present: blockAt.has(path),
      conflictingFunctions: path === "/h/rc-a" ? clashes : [],
    },
    // 接入那几句由那台后端写好（替身的字带着平台与那份文件，界面照抄就看得出抄的是哪一份）。
    onSaid: `〔已接入·${plat}·${path.replace(/^\/h\//, "~/")}${over.policy?.loads === false ? "·挡着" : ""}〕`,
    afterInstall: over.policy && over.policy.loads !== true ? "" : `〔接入之后·${plat}〕`,
  });

  /** 替身那台写好的接入成品：收着那一行的点与同名尾巴 · 没接入那一句 · 接入那颗的提示 · 卸载的小字；`dotSaid` 盖住替身自己数的点。 */
  let dotSaid: "ok" | "warn" | "off" | null;
  const statusOf = () => ({
    dot: dotSaid ?? (clashes.length ? "warn" : blockAt.size ? "ok" : "off"),
    tail: clashes.length ? "〔同名尾巴〕" : "",
    off: `〔没接入·${plat}〕`,
    installHint: `〔接入那颗·${plat}〕`,
    uninstallSub: `〔卸载小字·${plat}〕`,
  });
  /** 替身那台写好的同名那一块（谁生效那一句在标题里，码只出现在替身的字里）。 */
  const clashOf = () =>
    clashes.length
      ? {
          title: `〔同名标题·${clashes.map((c) => c.wins).join("+")}·~/rc-a〕`,
          copyLines: clashes.map((c) => `~/rc-a:${c.line}`).join("\n"),
          useListHint: "〔用清单的说明〕",
          renameHint: "〔改名的说明〕",
          rename: clashes[0].name,
        }
      : null;

  beforeEach(() => {
    seen = [];
    blockAt = new Set();
    clashes = [];
    autoLaunchFail = null;
    userPathAt = (op) =>
      op === "add"
        ? { state: "on", said: "（在 · 那一句）", detail: null, command: "（撤的那段）" }
        : { state: "off", said: "（不在 · 那一句）", detail: null, command: "（加的那段）" };
    policyA = null;
    policyAfter = null;
    onPathSaid = "";
    readFails = false;
    dotSaid = null;
    vi.resetModules();
    toasted.length = 0;
    vi.doMock("../../../../src/frontend/ui/kit/toast", () => ({
      toast: (title: string, body: string) => toasted.push(`${title}|${body}`),
      failToast: (title: string, e: unknown, o?: { fact?: string }) => toasted.push(`${title}|${String(e)}|${o?.fact ?? ""}`),
    }));
    osOpen.mockClear();
    vi.doMock("../../../../src/comms/inward/chan", () => ({
      ChanError: class ChanError extends Error {},
      chan: {
        subscribe: () => Promise.resolve({ want: () => undefined, stop: () => undefined }),
        call: (origin: string, op: string, body: Uint8Array) => {
          const args = JSON.parse(new TextDecoder().decode(body)) as { args?: string[] };
          seen.push({ cmd: `chan:${op}`, args: { origin, ...args } });
          return Promise.resolve(new TextEncoder().encode(JSON.stringify({ line: `LINE ${(args.args ?? []).join(" ")}` })));
        },
      },
    }));
    vi.doMock("../../../../src/frontend/ui/features/sessions/launch/profiles-reads", async (orig) => {
      const real = await orig<typeof import("../../../../src/frontend/ui/features/sessions/launch/profiles-reads")>();
      return {
        ...real,
        readProfiles: (origin: string) => {
          seen.push({ cmd: "profiles_read", args: { origin } });
          return Promise.resolve({
            path: "/h/.cc-monitor/profiles.toml",
            pathShown: "~/.cc-monitor/profiles.toml",
            exists: true,
            rev: "fp",
            modified: 1,
            fileProblem: null,
            profiles: [],
            seed: [],
            binDir: "/h/.cc-monitor/bin",
            accounts: ["z", "b"],
          });
        },
      };
    });
    vi.doMock("../../../../src/frontend/ui/features/sessions/launch/alias-reads", () => {
      return {
        readAliases: (origin: string, rcPath: string | null) => {
          seen.push({ cmd: "aliases_read", args: { origin, rcPath } });
          if (readFails) return Promise.reject(new Error("那台没答"));
          if (rcPath === "/etc/x") return Promise.reject(Object.assign(new Error("拒绝写这个配置文件：只能落在 home 之内"), { detail: "d-fence" }));
          const other = rcPath ? `/h/${rcPath.replace(/^~\//, "")}` : null;
          return Promise.resolve({
            shell: plat,
            rcCandidates: [cand("/h/rc-a", { policy: policyA }), cand("/h/rc-b", { exists: false }), ...(other ? [cand(other)] : [])],
            otherRc: other,
            status: statusOf(),
            clash: clashOf(),
          });
        },
        installAliasBlock: (origin: string, rcPath: string) => {
          seen.push({ cmd: "aliases_block_install", args: { origin, rcPath } });
          blockAt.add(rcPath);
          return Promise.resolve();
        },
        removeAliasBlock: (origin: string, rcPath: string) => {
          seen.push({ cmd: "aliases_block_remove", args: { origin, rcPath } });
          blockAt.delete(rcPath);
          return Promise.resolve();
        },
        allowLocalScripts: (origin: string, host: string) => {
          seen.push({ cmd: "powershell_policy_set", args: { origin, host } });
          policyA = policyAfter;
          return Promise.resolve({ policy: policyAfter, setError: null });
        },
        renderAliasBlock: (origin: string, rcPath: string) => {
          seen.push({ cmd: "aliases_block_render", args: { origin, rcPath } });
          return Promise.resolve(`# 接入那几行 → ${rcPath}`);
        },
        userPath: (origin: string, op: string) => {
          seen.push({ cmd: "ccm_user_path", args: { origin, op } });
          return Promise.resolve(userPathAt(op));
        },
        readCcmOnPath: (origin: string) => {
          seen.push({ cmd: "ccm_probe", args: { origin } });
          return Promise.resolve({ verdict: onPathSaid ? "other" : "ours", said: onPathSaid });
        },
      };
    });
    vi.doMock("../../../../src/frontend/ui/ipc/commands", () => ({
      commands: {
        os_open: (what: unknown) => osOpen(what),
        cc_get_auto_launch: () => {
          seen.push({ cmd: "cc_get_auto_launch" });
          if (autoLaunchFail !== null) return Promise.reject(autoLaunchFail);
          return Promise.resolve({ auto_launch_enabled: false, monitor_exe_path: null });
        },
      },
    }));
  });

  afterEach(() => {
    document.body.replaceChildren();
  });

  /** 建好的那几组（`open` 按元素找回它的 `load`：这一栏露出来时宿主就是这样叫的）。 */
  const built = new Map<HTMLElement, { load(): void }>();

  async function mount(confirm?: (spec: { body?: string }) => boolean): Promise<HTMLElement> {
    const m = await import("../../../../src/frontend/ui/features/machines/settings/machine-aliases");
    const mgr = m.buildAliasManager({ origin: () => "<local>", confirm });
    built.set(mgr.element, mgr);
    document.body.appendChild(mgr.element);
    await flush();
    return mgr.element;
  }

  /** 这一栏露出来（宿主叫 `load`）。 */
  async function open(el: HTMLElement): Promise<void> {
    built.get(el)!.load();
    await flush();
  }

  const clickText = (root: Element, text: string): void => {
    const b = [...root.querySelectorAll<HTMLButtonElement>("button")].find((x) => x.textContent === text);
    if (!b) throw new Error(`找不到按钮「${text}」`);
    b.click();
  };
  /** 重读：别名那一份 ＋ 终端里敲 ccm 走到哪那一格；PowerShell 那几格跟着重问（用户级 PATH 那一格有自己的「刷新」）。 */
  const REREAD: Record<Plat, string[]> = {
    posix: ["aliases_read", "ccm_probe", "profiles_read"],
    powershell: ["aliases_read", "cc_get_auto_launch", "ccm_probe", "ccm_user_path", "profiles_read"],
  };

  const FIRST_OPEN: Record<Plat, string[]> = {
    posix: ["aliases_read", "ccm_probe", "profiles_read"],
    powershell: ["aliases_read", "cc_get_auto_launch", "ccm_probe", "ccm_user_path", "profiles_read"],
  };

  it("★ 构造零 I/O；第一次展开**恰好**那几发，再展开一发都不多；平台照那台读回里答的 shell", async () => {
    const el = await mount();
    expect(seen, "还没展开就发了 IPC").toEqual([]);
    expect(el.querySelector<HTMLElement>(".machine-aliases")!.dataset.shell, "没读回之前不定平台").toBeUndefined();
    await open(el);
    expect(seen.map((c) => c.cmd).sort()).toEqual([...FIRST_OPEN[plat]].sort());
    expect(el.querySelector<HTMLElement>(".machine-aliases")!.dataset.shell).toBe(plat);
    expect(el.querySelectorAll('[data-role="win-row"]').length, "本机 PowerShell 才有「Windows 终端」那一行").toBe(plat === "powershell" ? 1 : 0);
    seen = [];
    await open(el);
    expect(seen.map((c) => c.cmd).sort(), "再露出来 ⇒ 重读一遍（不多问别的）").toEqual(REREAD[plat]);
    expect(el.querySelectorAll('[data-role="win-row"]').length, "重读不再多建一行").toBe(plat === "powershell" ? 1 : 0);
  });

  it("★ 那台读不回 ⇒ 平台那几格一格不画（没有 data-shell · 没有「Windows 终端」· 没有接上那一行），只说读不了", async () => {
    readFails = true;
    const el = await mount();
    await open(el);
    expect(el.querySelector<HTMLElement>(".machine-aliases")!.dataset.shell).toBeUndefined();
    expect(el.querySelector('[data-role="win-row"]')).toBeNull();
    expect(el.querySelectorAll('[data-role="access-line"]').length).toBe(0);
    expect(el.querySelector('[data-role="access-warn"]')!.textContent).toContain(copyText("machineAliases.readBack.failed"));
  });

  it("答过一次之后再读不回 ⇒ 平台那几格照上次的留着，只添一句读不了", async () => {
    const el = await mount();
    await open(el);
    const lines = el.querySelectorAll('[data-role="access-line"]').length;
    readFails = true;
    await open(el);
    expect(el.querySelector<HTMLElement>(".machine-aliases")!.dataset.shell).toBe(plat);
    expect(el.querySelectorAll('[data-role="access-line"]').length).toBe(lines);
    expect(el.querySelector('[data-role="access-warn"]')!.textContent).toContain(copyText("machineAliases.readBack.failed"));
  });

  it("★ 回到这一页 / 别处改了这台的别名清单：展开过的按机器重读一遍；没展开过的、别台的都不读", async () => {
    const m = await import("../../../../src/frontend/ui/features/machines/settings/machine-aliases");
    const el = await mount();
    m.rereadAliases("<local>");
    await flush();
    expect(seen, "没展开过就读了").toEqual([]);
    await open(el);
    seen = [];
    m.rereadAliases("devbox");
    await flush();
    expect(seen, "别台的清单变了，这台跟着读了").toEqual([]);
    m.rereadAliases("<local>");
    await flush();
    expect(seen.map((c) => c.cmd).sort()).toEqual(REREAD[plat]);
  });

  it("「终端接入」在最上、先说现状：没接入 ⇒ 醒目的「接入 …」；接入之后说「已接入」并给「卸载 ccm」，两发都带那份文件", async () => {
    const el = await mount();
    await open(el);
    const access = el.querySelector<HTMLElement>('[data-role="access"]')!;
    const list = el.querySelector('[data-role="profiles"]')!;
    expect(access.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING, "接入不在清单上面").toBeTruthy();
    // 没接入 / 已接入那几句是那台写好的（按它的 shell），界面照抄、不按 shell 挑字。
    const off = `〔没接入·${plat}〕`;
    expect(access.textContent).toContain(off);
    const connectBtn = [...access.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("machineAliases.access.connectTo", { path: "~/rc-a" }))!;
    expect(connectBtn.title, "接入那颗的提示没照回包").toBe(`〔接入那颗·${plat}〕`);
    expect(access.dataset.anchor, "主窗口 ↗［启用终端集成］落到这里").toBe("connect-terminal");
    // 「会在 … 末尾加 N 行」「会动：… 末尾 N 行」的 N 是那台后端数的（候选上的 blockLines），界面不数。
    expect(access.textContent).toContain(copyText("machineAliases.access.willAdd", { path: "~/rc-a", n: 4 }));
    expect(el.textContent).toContain(copyText("machineAliases.writes.line", { path: "~/rc-a", n: 4 }));
    clickText(access, copyText("machineAliases.access.connectTo", { path: "~/rc-a" }));
    await flush();
    expect(seen.filter((c) => c.cmd === "aliases_block_install").map((c) => c.args)).toEqual([{ origin: "<local>", rcPath: "/h/rc-a" }]);
    expect(access.textContent).toContain(`〔已接入·${plat}·~/rc-a〕`);
    expect(el.querySelector('[data-role="access-note"]')!.textContent, "接入之后那一句没照那份候选").toBe(`〔接入之后·${plat}〕`);
    // 卸载先给要拿掉的那几行（问后端要块的渲染），再点一次才卸。
    clickText(access, copyText("machineAliases.rc.uninstall"));
    await flush();
    expect(seen.filter((c) => c.cmd === "aliases_block_remove"), "没确认就卸了").toEqual([]);
    expect(access.querySelector('[data-role="block-text"]')!.textContent).toBe("# 接入那几行 → /h/rc-a");
    clickText(access.querySelector(".cfg-panel")!, copyText("machineAliases.rc.uninstall"));
    await flush();
    expect(seen.filter((c) => c.cmd === "aliases_block_remove").map((c) => c.args)).toEqual([{ origin: "<local>", rcPath: "/h/rc-a" }]);
    expect(access.textContent).toContain(off);
  });

  it("同名那一行照回包 `clash` 的成品画：标题（谁生效在里头）· 两条说明照抄，界面不按码挑字", async () => {
    clashes = [{ name: "cc", line: 5, wins: "yours" }];
    blockAt.add("/h/rc-a");
    const el = await mount();
    await open(el);
    // 同名函数交给清单那一块画（三个选择）：标题 · 说明都是那台写好的。
    const clash = el.querySelector<HTMLElement>('[data-role="clash"]')!;
    expect(clash.dataset.anchor, "「待办」同名那一件［去定…］落不到这里").toBe("clash");
    expect(clash.textContent).toContain("〔同名标题·yours·~/rc-a〕");
    expect(clash.textContent).toContain("〔用清单的说明〕");
    expect(clash.textContent).toContain("〔改名的说明〕");
    for (const k of ["nowYours", "nowList", "nowUnclear", "mixed"]) expect(clash.textContent, `界面自己按码取了 ${k}`).not.toContain(copyText(`machineAliases.clash.${k}`));
    // 回包换了 ⇒ 照新的那一份画（同一份界面，只抄成品）。
    clashes = [{ name: "cc", line: 5, wins: "list" }];
    built.get(el)!.load();
    await flush();
    expect(el.querySelector('[data-role="clash"]')!.textContent).toContain("〔同名标题·list·~/rc-a〕");
    // 回包没有同名 ⇒ 那一块拿掉。
    clashes = [];
    built.get(el)!.load();
    await flush();
    expect(el.querySelector('[data-role="clash"]')).toBeNull();
  });

  it("「我自己贴」交那台记下、去「待办」那一件（不再就地弹代码）；那一行变「已选自己贴」；［改由 cc-monitor 接上］撤记录再照常接上", async () => {
    const el = await mount();
    const went: unknown[] = [];
    el.addEventListener("settings-go", (e) => went.push((e as CustomEvent).detail));
    await open(el);
    clickText(el, copyText("machineAliases.access.selfPaste"));
    await flush();
    expect(seen.filter((c) => c.cmd === "chan:chores-mark").map((c) => c.args)).toEqual([{ origin: "<local>", op: "selfPaste", rc: "/h/rc-a" }]);
    expect(seen.some((c) => c.cmd === "aliases_block_render"), "不再就地渲染那几行").toBe(false);
    expect(went).toEqual([{ page: "data", anchor: "chores:<local>" }]);
    const access = el.querySelector<HTMLElement>('[data-role="access"]')!;
    expect(access.textContent).toContain(copyText("machineAliases.selfPaste.waiting"));
    clickText(access, copyText("machineAliases.selfPaste.undo"));
    await flush();
    expect(seen.filter((c) => c.cmd === "chan:chores-mark").at(-1)!.args).toEqual({ origin: "<local>", op: "unselfPaste" });
    expect(seen.filter((c) => c.cmd === "aliases_block_install").map((c) => (c.args as { rcPath: string }).rcPath)).toEqual(["/h/rc-a"]);
  });

  it("换一份：其它文件交给读回口过围栏、选中它再接入；过不了围栏 ⇒ 原话上屏", async () => {
    const el = await mount();
    await open(el);
    clickText(el, copyText("machineAliases.access.choose"));
    const other = el.querySelector<HTMLInputElement>(".ccm-rc-other")!;
    other.value = "/etc/x";
    clickText(el, copyText("machineAliases.rc.useOther"));
    await flush();
    expect(el.textContent).toContain("拒绝写这个配置文件");
    other.value = "~/.zshrc";
    clickText(el, copyText("machineAliases.rc.useOther"));
    await flush();
    clickText(el.querySelector('[data-role="access"]')!, copyText("machineAliases.access.connectTo", { path: "~/.zshrc" }));
    await flush();
    expect(seen.filter((c) => c.cmd === "aliases_block_install").map((c) => (c.args as { rcPath: string }).rcPath)).toEqual(["/h/.zshrc"]);
    const last = [...seen].reverse().find((c) => c.cmd === "aliases_read")!.args as { rcPath: string };
    expect(last.rcPath, "指过的那一份之后每次读回都带着").toBe("~/.zshrc");
  });

  it("执行策略那一行：不会挡 ⇒ 不占地方；挡住 / 说不清 / 组策略钉着 / 问不到各说各的；只有挡住且不是组策略才给按钮", async () => {
    const pol = (over: Partial<ExecPolicy>): ExecPolicy => ({ host: "powershell", effective: "Restricted", loads: false, groupPolicy: false, error: null, ...over });
    const ps = copyText("machineAliases.policy.hostPowershell");
    const cases: Array<[ExecPolicy, string, boolean]> = [
      [pol({ loads: true }), "", false],
      [pol({}), copyText("machineAliases.policy.blocks", { ps, policy: "Restricted" }), true],
      [pol({ loads: null }), copyText("machineAliases.policy.unclear", { ps, policy: "Restricted" }), false],
      [pol({ groupPolicy: true }), copyText("machineAliases.policy.groupPolicy", { ps, policy: "Restricted" }), false],
      [pol({ effective: null, loads: null, error: copyText("reason.io.unknown") }), copyText("machineAliases.policy.unknown", { ps, why: copyText("reason.io.unknown") }), false],
    ];
    for (const [p, said, btn] of cases) {
      policyA = p;
      blockAt.add("/h/rc-a");
      const el = await mount();
      await open(el);
      const access = el.querySelector<HTMLElement>('[data-role="access"]')!;
      const line = access.querySelector<HTMLElement>(":scope > .cfg-hint:not([data-role])")!;
      expect(line.textContent, JSON.stringify(p)).toBe(said);
      expect(line.hidden).toBe(said === "");
      const allow = [...access.querySelectorAll<HTMLButtonElement>(":scope > button")].find((b) => b.textContent === copyText("machineAliases.policy.allow"))!;
      expect(allow.hidden, JSON.stringify(p)).toBe(!btn);
      const loads = p.loads === false;
      // 「已接在 …」还是「接在 … · 新开的终端认得」由那台写好在候选上（替身的字带「挡着」），界面照抄。
      expect(access.textContent!.includes(`〔已接入·${plat}·~/rc-a·挡着〕`), JSON.stringify(p)).toBe(loads);
      // 执行策略只在那一行说（接上那一行不再说「不加载它」）。
      expect(access.textContent!.split(ps).length - 1, JSON.stringify(p)).toBe(said === "" ? 0 : 1);
      document.body.replaceChildren();
    }
  });

  it("接上时执行策略挡着：执行策略只在那一行说一次（接上之后那一句不再说「取决于执行策略」）", async () => {
    policyA = { host: "powershell", effective: "Restricted", loads: false, groupPolicy: false, error: null };
    const el = await mount();
    await open(el);
    const access = el.querySelector<HTMLElement>('[data-role="access"]')!;
    clickText(access, copyText("machineAliases.access.connectTo", { path: "~/rc-a" }));
    await flush();
    expect(seen.some((c) => c.cmd === "aliases_block_install")).toBe(true);
    const ps = copyText("machineAliases.policy.hostPowershell");
    expect(access.textContent!.split(ps).length - 1, access.textContent!).toBe(1);
    expect(el.querySelector('[data-role="access-note"]')!.textContent).toBe("");
  });

  it("［允许本地脚本］先问一句；不答应不动；答应 ⇒ 请那台设、重读，接着说设好了没有", async () => {
    policyA = { host: "pwsh", effective: "Restricted", loads: false, groupPolicy: false, error: null };
    policyAfter = { host: "pwsh", effective: "RemoteSigned", loads: true, groupPolicy: false, error: null };
    blockAt.add("/h/rc-a");
    let answer = false;
    const asked: string[] = [];
    const el = await mount((spec) => {
      asked.push(spec.body ?? "");
      return answer;
    });
    await open(el);
    const ps = copyText("machineAliases.policy.hostPwsh");
    clickText(el, copyText("machineAliases.policy.allow"));
    await flush();
    expect(asked).toEqual([copyText("machineAliases.policy.confirm", { ps })]);
    expect(seen.some((c) => c.cmd === "powershell_policy_set"), "没答应就改了").toBe(false);
    answer = true;
    seen = [];
    clickText(el, copyText("machineAliases.policy.allow"));
    await flush();
    expect(seen.map((c) => c.cmd).slice(0, 2)).toEqual(["powershell_policy_set", "aliases_read"]);
    expect(el.querySelector('[data-role="access-note"]')!.textContent).toBe(copyText("machineAliases.policy.setDone", { ps, policy: "RemoteSigned" }));
    expect(el.textContent).not.toContain("·挡着〕");
  });

  it("收着时那一行：没接上 ⇒ 主动作「接上 …」；已接上 ⇒ 不给主动作；有同名 ⇒ 点变黄、尾巴点名", async () => {
    const statusOf = (el: HTMLElement): { text: string; dot: string; acts: string[] } => {
      const row = el.querySelector<HTMLElement>('[data-role="access"]')!.closest<HTMLElement>(".cfg-row")!;
      if (!row.querySelector<HTMLElement>(".cfg-body")!.hidden) row.querySelector<HTMLButtonElement>(".cfg-toggle")!.click();
      const head = row.querySelector<HTMLElement>(".cfg-head")!;
      return { text: head.querySelector(".cfg-status")!.textContent ?? "", dot: head.querySelector<HTMLElement>(".cfg-dot")!.dataset.dot ?? "", acts: [...head.querySelectorAll(".cfg-action button")].map((b) => b.textContent ?? "") };
    };
    let el = await mount();
    await open(el);
    expect(statusOf(el)).toMatchObject({ dot: "off", acts: [copyText("machineAliases.status.connect", { path: "~/rc-a" })] });
    document.body.replaceChildren();
    blockAt.add("/h/rc-a");
    clashes = [{ name: "cc", line: 5, wins: "yours" }];
    el = await mount();
    await open(el);
    const st = statusOf(el);
    expect(st).toMatchObject({ dot: "warn", acts: [] });
    expect(st.text).toContain("〔同名尾巴〕");
    document.body.replaceChildren();
    clashes = [];
    el = await mount();
    await open(el);
    expect(statusOf(el)).toMatchObject({ dot: "ok", acts: [] });
    expect(statusOf(el).text).not.toContain("〔同名尾巴〕");
    // 点是那台给的：替身说的与界面能自己数出来的不一样 ⇒ 照替身的。
    document.body.replaceChildren();
    dotSaid = "warn";
    el = await mount();
    await open(el);
    expect(statusOf(el).dot, "收着那一行的点不照回包的 status").toBe("warn");
  });

  it("换一份文件的下拉：人换了选项 ⇒ 接上那一跳跟着换文件；候选标出已接上 / 新建", async () => {
    const el = await mount();
    await open(el);
    clickText(el, copyText("machineAliases.access.choose"));
    // 下拉是 kit 的（原生 <select> 不跟主题）：框上 `data-value` 是此刻那一份，展开是弹出菜单。
    const sel = el.querySelector<HTMLButtonElement>('[data-role="rc-choice"]')!;
    expect(sel.getAttribute("aria-haspopup")).toBe("listbox");
    const rcItems = (pick?: string): string[] => {
      sel.click();
      const items = [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role^="menuitem"]')];
      const got = items.map((b) => b.textContent ?? "");
      // 本文件每条重载模块（`resetModules`）：菜单那一份不是这里静态引的那一份 ⇒ 收起走「再点触发物」。
      if (pick !== undefined) items.find((b) => (b.textContent ?? "").startsWith(pick))!.click();
      else sel.click();
      return got;
    };
    expect(rcItems()).toEqual(["/h/rc-a", `/h/rc-b（${copyText("machineAliases.rc.tagNew")}）`]);
    expect(sel.dataset.value).toBe("/h/rc-a");
    rcItems("/h/rc-b");
    await flush();
    const access = el.querySelector<HTMLElement>('[data-role="access"]')!;
    clickText(access, copyText("machineAliases.access.connectTo", { path: "~/rc-b" }));
    await flush();
    expect(sel.dataset.value, "接上之后下拉停在已接上的那份").toBe("/h/rc-b");
    expect(rcItems()[1]).toContain(copyText("machineAliases.rc.tagBlock"));
    rcItems("/h/rc-a");
    await flush();
    expect(access.textContent).toContain(copyText("machineAliases.access.otherFile", { path: "~/rc-a" }));
    clickText(access, copyText("machineAliases.access.connectTo", { path: "~/rc-a" }));
    await flush();
    expect(seen.filter((c) => c.cmd === "aliases_block_install").map((c) => (c.args as { rcPath: string }).rcPath)).toEqual(["/h/rc-b", "/h/rc-a"]);
  });

  it("「看加了什么」与「卸载」是同一块的两面：再点同一个就收起；没接上时「看一眼」说「会加」", async () => {
    const el = await mount();
    await open(el);
    const access = el.querySelector<HTMLElement>('[data-role="access"]')!;
    const panel = access.querySelector<HTMLElement>(".cfg-panel")!;
    clickText(access, copyText("machineAliases.access.peek"));
    await flush();
    expect(panel.hidden).toBe(false);
    expect(panel.textContent).toContain(copyText("machineAliases.access.previewOff", { path: "~/rc-a" }));
    clickText(access, copyText("machineAliases.access.peek"));
    await flush();
    expect(panel.hidden, "再点同一个没收起").toBe(true);
    clickText(access, copyText("machineAliases.access.connectTo", { path: "~/rc-a" }));
    await flush();
    clickText(access, copyText("machineAliases.access.whatAdded"));
    await flush();
    expect(panel.textContent).toContain(copyText("machineAliases.access.previewOn", { path: "~/rc-a" }));
    clickText(access, copyText("machineAliases.rc.uninstall"));
    await flush();
    expect(panel.textContent).toContain(`〔卸载小字·${plat}〕`);
    expect(panel.textContent).toContain(copyText("machineAliases.access.uninstallWhat", { path: "~/rc-a" }));
    clickText(panel, copyText("kit.dialog.cancel"));
    await flush();
    expect(panel.hidden).toBe(true);
    expect(seen.some((c) => c.cmd === "aliases_block_remove")).toBe(false);
  });

  it("本机才有「用系统编辑器打开」：打开选中的那份；打不开 ⇒ 出声", async () => {
    const el = await mount();
    await open(el);
    clickText(el, copyText("machineAliases.access.choose"));
    clickText(el, copyText("machineAliases.rc.open"));
    await flush();
    expect(osOpen.mock.calls).toEqual([[{ kind: "path", path: "/h/rc-a" }]]);
    osOpen.mockRejectedValueOnce(new Error("没有关联程序"));
    clickText(el, copyText("machineAliases.rc.open"));
    await flush();
    // 交给失败 toast：那次失败（带详情 ⇒ 换成那一句）＋ 灰字一格事实（那份的路径）。
    expect(toasted).toEqual([`${copyText("machineAliases.openRc.failed")}|Error: 没有关联程序|/h/rc-a`]);
  });

  it("用户 PATH 判不了（只 PowerShell 有这一格）：那台后端那一句上屏、开关不给拨；原话不上屏，跟在［复制详情］里", async () => {
    userPathAt = () => ({ state: "unknown", said: "（判不了 · 那一句）", detail: "原话：Access is denied.", command: null });
    const el = await mount();
    await open(el);
    const help = el.querySelector<HTMLElement>(".ccm-user-path-status");
    if (plat === "posix") {
      expect(help, "POSIX 没有用户级 PATH 那一格").toBeNull();
      return;
    }
    expect(help).not.toBeNull();
    if (help === null) return;
    expect(help.textContent).toContain("（判不了 · 那一句）");
    expect(help.textContent, "原话不上屏").not.toContain("Access is denied");
    expect(help.querySelector('[data-part="copy-detail"]'), "有详情 ⇒ 句子后面跟［复制详情］").not.toBeNull();
    expect(el.querySelector('[data-role="win-path"] button')!.getAttribute("aria-disabled")).toBe("true");
    expect(el.querySelector<HTMLElement>(".ccm-user-path-cmd")!.textContent).toBe("");
  });

  it("用户 PATH 开关：拨一下 ⇒ 那台后端做那一下，回来的成品照画（开关位置 · 那一句 · 那段命令）", async () => {
    const el = await mount();
    await open(el);
    if (plat === "posix") return;
    const help = el.querySelector<HTMLElement>(".ccm-user-path-status")!;
    const cmd = el.querySelector<HTMLElement>(".ccm-user-path-cmd")!;
    const sw = el.querySelector<HTMLButtonElement>('[data-role="win-path"] button')!;
    expect(help.textContent).toBe("（不在 · 那一句）");
    expect(cmd.textContent).toBe("（加的那段）");
    expect(sw.getAttribute("aria-checked")).toBe("false");
    seen = [];
    sw.click();
    await flush();
    expect(seen).toEqual([{ cmd: "ccm_user_path", args: { origin: "<local>", op: "add" } }]);
    expect(help.textContent).toBe("（在 · 那一句）");
    expect(cmd.textContent).toBe("（撤的那段）");
    expect(sw.getAttribute("aria-checked")).toBe("true");
  });

  it("终端里敲 ccm 走到哪那一句照那台后端给的画：有话就露出来、原样；没话就藏起来", async () => {
    onPathSaid = "终端里敲 ccm 走到的是 /opt/x/ccm";
    const el = await mount();
    await open(el);
    const line = el.querySelector<HTMLElement>(".ccm-path-ccm")!;
    expect(line.hidden).toBe(false);
    expect(line.textContent).toBe(onPathSaid);
    onPathSaid = "";
    await open(el);
    expect(line.hidden).toBe(true);
  });

  it("远端卡是同一个组件：每一发都带那台的 origin，只本机的那几格不挂", async () => {
    const m = await import("../../../../src/frontend/ui/features/machines/settings/machine-aliases");
    const mgr = m.buildAliasManager({
      origin: () => "devbox",
    });
    const el = mgr.element;
    built.set(el, mgr);
    document.body.appendChild(el);
    await flush();
    expect(seen, "构造零 I/O").toEqual([]);
    await open(el);
    // 终端里敲 ccm 走到哪那一格问的也是那台（判词与那一句由那台后端出）。
    expect(seen.map((c) => c.cmd).sort()).toEqual(["aliases_read", "ccm_probe", "profiles_read"]);
    clickText(el.querySelector('[data-role="access"]')!, copyText("machineAliases.access.connectTo", { path: "~/rc-a" }));
    await flush();
    clickText(el.querySelector('[data-role="access"]')!, copyText("machineAliases.rc.uninstall"));
    await flush();
    clickText(el.querySelector(".cfg-panel")!, copyText("machineAliases.rc.uninstall"));
    await flush();
    clickText(el, copyText("machineAliases.access.selfPaste"));
    await flush();
    const sent = seen.filter((c) => c.cmd.startsWith("aliases_") || c.cmd.startsWith("profiles_") || c.cmd === "ccm_probe" || c.cmd === "chan:chores-mark");
    expect(new Set(sent.map((c) => c.cmd))).toEqual(new Set(["aliases_read", "ccm_probe", "profiles_read", "aliases_block_render", "aliases_block_install", "aliases_block_remove", "chan:chores-mark"]));
    expect(sent.filter((c) => (c.args as { origin?: string }).origin !== "devbox"), "有一发没带那台的 origin").toEqual([]);
    expect(seen.filter((c) => !sent.includes(c)), "远端卡问了只有本机才答得了的事").toEqual([]);
    expect(el.querySelector(".ccm-user-path-block")).toBeNull();
    expect([...el.querySelectorAll("button")].map((b) => b.textContent)).not.toContain(copyText("machineAliases.rc.open"));
  });
});
