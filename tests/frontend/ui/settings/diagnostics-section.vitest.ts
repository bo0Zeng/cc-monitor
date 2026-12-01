/**
 * 设置窗「日志」页（`diagnostics-section.ts`）：
 * - 「日志写入文件」改了 ⇒ 行内「重启后生效」＋ 顶上那条；拨回这次运行起来时的值 ⇒ 两处一起消。
 * - 会写回壳的三格读回来之前不可交互；读不到 ⇒ 原因落在这一页上。
 * - 存失败 ⇒ 拇指退回 ＋ 行下一句。
 * - 本机 cc-monitor 输出：有 ⇒ 路径 ＋［打开］打开恰是它；没有 ⇒ 只说没有，不摆按钮。
 * - 复制诊断信息：读到那一份之前置灰（悬停说为什么）；读到 ⇒ 复制的是壳出的那一整段；剪贴板不可用 ⇒ 只读文本框全选好。
 * - 「未识别数据」那一行读同一份答复里的数（读不到的那台照实说读不到）。
 */
import { describe, it, expect, vi, beforeEach, onTestFinished } from "vitest";
import { fakeClipboard } from "../../../test-support/clipboard-fake";

const { setDiag, getDiag, logInfo, opened, report, chan, fileWin, osOpened } = vi.hoisted(() => ({
  fileWin: [] as { host: unknown; at: unknown }[],
  osOpened: [] as string[],
  chan: { asked: [] as [string, string][] },
  setDiag: { fail: null as Error | null, calls: [] as unknown[] },
  getDiag: { fail: null as Error | null, logEnabled: true, level: "info" },
  logInfo: {
    value: {
      dir: "/d/logs",
      dir_shown: "壳写的目录显示形",
      current_file: "/d/logs/monitor.2026-09-25.log" as string | null,
      current_file_shown: "壳写的今天那份显示形" as string | null,
      current_size_text: "台架写的今天那份" as string | null,
      all_files: [] as unknown[],
      backend_stderr: [] as { path: string; shown: string; size_text: string | null; modified_ms: number }[],
    },
  },
  opened: vi.fn(),
  report: {
    asked: [] as unknown[],
    fail: null as Error | null,
    value: {
      text: "cc-monitor 诊断信息\n版本 4.1.1",
      unknownSaid: "后端拼好的那一句-u7",
      configUnknownKeys: ["aKey", "bKey", "cKey"],
    },
  },
}));

vi.mock("../../../../src/frontend/ui/ipc/commands", () => ({
  commands: {
    set_diagnostics_config: (a: unknown) => {
      setDiag.calls.push(a);
      return setDiag.fail ? Promise.reject(setDiag.fail) : Promise.resolve("none");
    },
    get_diagnostics_config: () =>
      getDiag.fail
        ? Promise.reject(getDiag.fail)
        : Promise.resolve({ log_enabled: getDiag.logEnabled, log_level: getDiag.level, error_toast: true, max_files: 3 }),
    get_log_file_info: () => Promise.resolve(logInfo.value),
    diagnostics_report: (a: unknown) => {
      report.asked.push(a);
      return report.fail ? Promise.reject(report.fail) : Promise.resolve(report.value);
    },
    os_open: (w: { kind: string; path?: string }) => {
      if (w.kind === "path") opened(w.path);
      else osOpened.push(w.kind);
      return Promise.resolve();
    },
    clipboard_write: async (a: { text: string }) => (await import("../../../test-support/clipboard-fake")).viaFake(a),
  },
}));
// 通道那一侧：记下问了谁、问什么（这一页不该经通道问任何东西）。
vi.mock("../../../../src/frontend/ui/ipc/chan-caller", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  callTyped: (origin: string, cmd: string) => {
    chan.asked.push([origin, cmd]);
    return Promise.reject(new Error("问不到"));
  },
}));
vi.mock("../../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn() }));
vi.mock("../../../../src/frontend/ui/features/files/file-window", () => ({
  openFileWindow: (host: unknown, at: unknown) => (fileWin.push({ host, at }), Promise.resolve(true)),
}));

import { DiagnosticsSection } from "../../../../src/frontend/ui/settings/diagnostics-section";
import { restartReasons, __resetRestartNoticeForTests } from "../../../../src/frontend/ui/settings/restart-notice";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
import { closeMenu } from "../../../../src/frontend/ui/kit/menu";

const settle = () => new Promise((r) => setTimeout(r, 0));

/** 面板交来的［现在重启］那一口（假口：什么都不断、重启记一笔）。 */
const asked = vi.fn(async () => []);
const restarted = vi.fn(async () => {});
const RESTART = { ask: asked, restart: restarted };

async function loaded(): Promise<DiagnosticsSection> {
  const sec = new DiagnosticsSection(RESTART);
  document.body.appendChild(sec.element);
  sec.loadNow();
  await settle();
  await settle();
  return sec;
}

/** 名字是 `label` 的那个开关。 */
function sw(el: HTMLElement, label: string): HTMLButtonElement {
  const row = [...el.querySelectorAll("label")].find((l) => l.querySelector("span")?.firstChild?.textContent === label);
  expect(row, `找不到开关「${label}」—— 下面是空真`).toBeTruthy();
  return row!.querySelector<HTMLButtonElement>("[role=switch]")!;
}

const fileSwitch = (el: HTMLElement) => sw(el, copyText("diagnostics.file.enable"));

/** 「记多细」那个下拉（kit 的下拉：原生 <select> 不跟主题）。 */
function levelBox(el: HTMLElement): HTMLButtonElement {
  // 合着时是 listbox；开过一次菜单之后 kit 的菜单把它记成 menu ⇒ 只认有这一格。
  const box = el.querySelector<HTMLButtonElement>("button[aria-haspopup]");
  expect(box, "「记多细」不是 kit 的下拉").not.toBeNull();
  return box!;
}

/** 展开「记多细」，回面板里各项的字；`pick` ⇒ 点那一项。 */
function levelItems(el: HTMLElement, pick?: string): string[] {
  levelBox(el).click();
  const items = [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role^="menuitem"]')];
  const got = items.map((b) => b.textContent ?? "");
  if (pick !== undefined) items.find((b) => b.textContent === pick)!.click();
  else closeMenu();
  return got;
}
const restartLine = (el: HTMLElement) => el.querySelector<HTMLElement>(".diag-restart")!;

beforeEach(() => {
  __resetRestartNoticeForTests();
  setDiag.fail = null;
  setDiag.calls = [];
  getDiag.fail = null;
  getDiag.logEnabled = true;
  getDiag.level = "info";
  report.fail = null;
  report.asked = [];
  chan.asked = [];
  logInfo.value.backend_stderr = [];
  logInfo.value.current_file = "/d/logs/monitor.2026-09-25.log";
  logInfo.value.current_file_shown = "壳写的今天那份显示形";
  opened.mockClear();
  fileWin.length = 0;
  osOpened.length = 0;
  document.body.replaceChildren();
});

describe("日志写入文件：改了要重启、拨回原值两处一起消", () => {
  it("★ 拨离这次运行起来时的值 ⇒ 行内一句 ＋ 顶上那条；拨回 ⇒ 两处都消", async () => {
    const sec = await loaded();
    expect(restartLine(sec.element).hidden, "前提：没改过时不说要重启").toBe(true);
    fileSwitch(sec.element).click();
    await settle();
    expect(setDiag.calls, "先确认真的交出去了（否则下面断言是空转）").toHaveLength(1);
    expect(restartLine(sec.element).hidden).toBe(false);
    expect(restartReasons()).toContain(copyText("diagnostics.save.fileSwitch"));
    fileSwitch(sec.element).click();
    await settle();
    expect(restartLine(sec.element).hidden, "拨回原值了还说要重启").toBe(true);
    expect(restartReasons(), "拨回原值了顶上那条还挂着").toEqual([]);
  });

  it("★ 行内那颗［现在重启］问的是面板交进来的那一口", async () => {
    asked.mockClear();
    restarted.mockClear();
    const sec = await loaded();
    restartLine(sec.element).querySelector<HTMLButtonElement>("button")!.click();
    await settle();
    await settle();
    expect(asked).toHaveBeenCalledTimes(1);
    expect(restarted).toHaveBeenCalledTimes(1);
  });

  it("★ 存失败 ⇒ 拇指退回 ＋ 行下一句，不说要重启", async () => {
    const sec = await loaded();
    // 壳命令失败带复制详情（`SaidError` 那一形）⇒ 那一句原样上屏。
    setDiag.fail = Object.assign(new Error("写不进去-xyz"), { detail: "d-xyz" });
    fileSwitch(sec.element).click();
    await settle();
    expect(fileSwitch(sec.element).getAttribute("aria-checked"), "存失败了拇指还停在新位置").toBe("true");
    expect(sec.element.textContent).toContain("写不进去-xyz");
    expect(restartReasons()).toEqual([]);
  });
});

describe("记多细", () => {
  it("★ 四档照读回来的那一档；点一档 ⇒ 交壳；存失败 ⇒ 退回原来那一档", async () => {
    const sec = await loaded();
    const said = [copyText("diagnostics.level.error"), copyText("diagnostics.level.warn"), copyText("diagnostics.level.info"), copyText("diagnostics.level.debug")];
    expect(levelItems(sec.element)).toEqual(said);
    expect(levelBox(sec.element).textContent).toContain(copyText("diagnostics.level.info"));
    levelItems(sec.element, copyText("diagnostics.level.debug"));
    await settle();
    expect(setDiag.calls.at(-1)).toMatchObject({ cfg: { log_level: "debug" } });
    setDiag.fail = new Error("写不进去");
    levelItems(sec.element, copyText("diagnostics.level.error"));
    await settle();
    expect(levelBox(sec.element).textContent).toContain(copyText("diagnostics.level.debug"));
  });

  it("盘上是四档以外的值（手改过）⇒ 照原样摆出来、多一项，不悄悄换成别的", async () => {
    getDiag.level = "trace";
    const sec = await loaded();
    expect(levelBox(sec.element).textContent).toContain("trace");
    expect(levelItems(sec.element)).toHaveLength(5);
  });
});

describe("会写回壳的三格：读回来之前不可交互", () => {
  const ready = (el: HTMLElement) => [
    !levelBox(el).disabled,
    fileSwitch(el).getAttribute("aria-disabled") !== "true",
    sw(el, copyText("diagnostics.toast.enable")).getAttribute("aria-disabled") !== "true",
  ];

  it("还没读：三个都灰着；读成功：三个都亮起", async () => {
    const sec = new DiagnosticsSection(RESTART);
    expect(ready(sec.element)).toEqual([false, false, false]);
    sec.loadNow();
    await settle();
    expect(ready(sec.element)).toEqual([true, true, true]);
  });

  it("读失败：那一句落在这一页上（原话进［复制详情］，不上句子），三个继续灰着", async () => {
    getDiag.fail = Object.assign(new Error("raw-1"), { detail: "d-raw-1" });
    const sec = await loaded();
    expect(ready(sec.element)).toEqual([false, false, false]);
    expect(sec.element.textContent).toContain(copyText("diagnostics.refresh.settingsUnreadable"));
    expect(sec.element.textContent).not.toContain("raw-1");
    expect(sec.element.querySelector('[data-part="copy-detail"]'), "没出［复制详情］").not.toBeNull();
  });
});

describe("文件：本机 cc-monitor 输出", () => {
  const row = (el: HTMLElement) => el.querySelector<HTMLElement>("[data-role=local-output]")!;

  it("★ 有那份文件：显示壳写好的显示形与大小，［打开］打开的恰是它（新在前的第一份）", async () => {
    logInfo.value.backend_stderr = [
      { path: "/d/logs/backend/stderr.log", shown: "壳写的新那份显示形", size_text: "台架写的新那份", modified_ms: 2 },
      { path: "/d/logs/backend/stderr.old.log", shown: "壳写的旧那份显示形", size_text: "台架写的旧那份", modified_ms: 1 },
    ];
    const sec = await loaded();
    expect(row(sec.element).textContent).toContain("壳写的新那份显示形");
    expect(row(sec.element).textContent, "界面不该摆原路径").not.toContain("/d/logs");
    // 大小是壳写好的字，界面照抄。
    expect(row(sec.element).querySelector(".diag-file-size")?.textContent).toBe("台架写的新那份");
    expect(sec.element.querySelector("[data-role=today-log] .diag-file-size")?.textContent).toBe("台架写的今天那份");
    expect(row(sec.element).textContent).not.toContain("stderr.old.log");
    row(sec.element).querySelector("button")!.click();
    await settle();
    expect(opened).toHaveBeenCalledWith("/d/logs/backend/stderr.log");
  });

  it("★ 另一向：没有那份文件 ⇒ 只说没有，不摆按钮", async () => {
    const sec = await loaded();
    expect(row(sec.element).textContent).toContain(copyText("diagnostics.files.outputNone"));
    expect(row(sec.element).querySelector("button")).toBeNull();
  });
});

describe("文件：今天的日志照抄壳写好的路径", () => {
  const today = (el: HTMLElement) => el.querySelector<HTMLElement>("[data-role=today-log]")!;

  it("★ 有今天那份 ⇒ 摆它的显示形，不摆原路径", async () => {
    const sec = await loaded();
    expect(today(sec.element).textContent).toContain("壳写的今天那份显示形");
    expect(today(sec.element).textContent).not.toContain("/d/logs");
  });

  it("★ 看目录那一颗 ⇒ 文件窗口开进本机日志目录（与各页同一句），不交系统文件管理器", async () => {
    const sec = await loaded();
    const b = today(sec.element).querySelector<HTMLButtonElement>(`button[aria-label="${copyText("data.item.reveal")}"]`);
    expect(b, "今天那一行少了看目录那一颗").toBeTruthy();
    b!.click();
    await settle();
    expect(fileWin).toEqual([{ host: LOCAL, at: { dir: "/d/logs" } }]);
    expect(osOpened, "不该交系统文件管理器").toEqual([]);
  });

  it("★ 还没有 ⇒ 那一句里的目录是壳写的显示形", async () => {
    logInfo.value.current_file = null;
    logInfo.value.current_file_shown = null;
    const sec = await loaded();
    expect(today(sec.element).textContent).toContain(copyText("diagnostics.files.noFile", { dir: "壳写的目录显示形" }));
  });
});

describe("复制诊断信息 · 未识别数据那一行", () => {
  it("★ 读到之前置灰（悬停说为什么）；读到 ⇒ 亮起，复制的是壳出的那一整段", async () => {
    const clip = fakeClipboard();
    onTestFinished(() => clip.restore());
    const sec = new DiagnosticsSection(RESTART);
    const head = sec.headButton();
    const btns = [head, ...sec.element.querySelectorAll<HTMLButtonElement>("[data-role=copy-diagnostics]")];
    expect(btns.length, "页头一颗 ＋ 那一行一颗").toBe(2);
    expect(btns.every((b) => b.getAttribute("aria-disabled") === "true")).toBe(true);
    expect(head.title).toBe(copyText("diagnostics.copy.notYet"));
    sec.loadNow();
    await settle();
    await settle();
    expect(btns.every((b) => b.getAttribute("aria-disabled") === null)).toBe(true);
    head.click();
    await settle();
    expect(clip.written).toEqual([report.value.text]);
  });

  it("★ 读不到 ⇒ 复制一直灰着、那一行说读不到（不拿空段冒充「都认得」）", async () => {
    report.fail = Object.assign(new Error("壳没答-xyz"), { detail: "d-xyz" });
    const sec = new DiagnosticsSection(RESTART);
    const head = sec.headButton();
    sec.loadNow();
    await settle();
    await settle();
    expect(head.getAttribute("aria-disabled")).toBe("true");
    expect(sec.element.textContent).toContain("壳没答-xyz");
  });

  it("★ 这一页只问壳一条、什么都不交：记录账 · 认不出的键都由本机后端并，界面不经通道另问", async () => {
    await loaded();
    expect(report.asked).toEqual([undefined]);
    expect(chan.asked, "界面不该自己问各台的记录账").toEqual([]);
  });

  it("★ 未识别数据那一行照后端拼好的整句摆，界面不另数（键名有 3 个也不出「3 项」）", async () => {
    const sec = await loaded();
    const line = sec.element.textContent ?? "";
    expect(line).toContain("后端拼好的那一句-u7");
    expect(line).not.toContain(copyText("diagnostics.unknown.config", { n: 3 }));
  });

  it("★ 剪贴板不可用 ⇒ 页内一个只读文本框、全选好，说按 Ctrl+C", async () => {
    const clip = fakeClipboard();
    clip.refuse();
    onTestFinished(() => clip.restore());
    const sec = await loaded();
    const head = sec.headButton();
    head.click();
    await settle();
    const box = sec.element.querySelector<HTMLTextAreaElement>(".diag-fallback textarea");
    expect(box, "没给退路").toBeTruthy();
    expect(box!.value).toBe(report.value.text);
    expect(box!.readOnly).toBe(true);
    expect([box!.selectionStart, box!.selectionEnd], "没全选好").toEqual([0, report.value.text.length]);
    expect(sec.element.textContent).toContain(copyText("diagnostics.copy.fallback"));
  });
});
