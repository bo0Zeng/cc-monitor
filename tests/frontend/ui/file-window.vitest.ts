/**
 * 原生文件窗口的前端开口（`src/frontend/ui/features/files/file-window.ts`）与**全部入口**的判据。
 *
 * 两件事，各一种判法：
 *
 * 1. **开口本身**（行为判据）：三种落点翻成的 `open_file_window` 实参，与 Rust 侧
 *    `filewin::entry::plan_target` 的三支逐一相等；失败带着原文出声，成功不出声。
 *    期望是按 `IPC` 契约**手写**的，实得是 mock 住的 `invoke` 真收到的那一份 —— 两侧不同源。
 * 2. **入口人群**（结构判据，两向相等）：生产树里调 `openFileWindow(` 的 (文件, 落点) 多重集
 *    == 下面 `ENTRIES` 那张表；而 `open_file_window` 这条命令在包装层之外**恰好一处**
 *    （就是那个开口）。多一处 ＝ 有人绕开开口另起一条路；少一处 ＝ 某个入口掉线了。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...a: unknown[]) => invokeMock(...a),
  Channel: class {
    onmessage: ((p: unknown) => void) | null = null;
  },
}));
const toastMock = vi.fn();
const plainToast = vi.fn();
vi.mock("../../../src/frontend/ui/kit/toast", () => ({ failToast: (...a: unknown[]) => toastMock(...a), toast: (...a: unknown[]) => plainToast(...a) }));

import { openFileWindow, fileWindowTheme } from "../../../src/frontend/ui/features/files/file-window";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { THEME_TOKENS } from "../../../src/frontend/ui/generated/filewin-theme-tokens";
import { TabSessionActions } from "../../../src/frontend/ui/features/sessions/tab-session-actions";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import { productionTsFiles, sourceFiles } from "../../test-support/production-sources";
import { stripComments } from "../../test-support/strip-comments";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { PORTS } from "../../../src/frontend/ui/features/ports";
import { installPorts } from "../../../src/frontend/ui/feature-ports";

// 开文件窗口经各窗起步时装的口：照窗口那样装上。
installPorts(PORTS);

/** 那台的名字（机器表里那一格；壳那一头自己认那台）。 */
const CFG = "devbox";

describe("F7b 开口：三种落点 → open_file_window 的实参", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    toastMock.mockReset();
  });

  it("目录 / 定位文件 / home 三支，实参与 plan_target 的三支逐一相等", async () => {
    invokeMock.mockResolvedValue(3);
    expect(await openFileWindow(CFG, { dir: "/srv/data" })).toBe(true);
    expect(await openFileWindow(CFG, { revealFile: "/srv/data/a.md" })).toBe(true);
    expect(await openFileWindow(CFG)).toBe(true);
    expect(invokeMock.mock.calls).toEqual([
      // `path` 非空 ⇒ Rust 侧 `Target::Dir`
      ["open_file_window", { origin: "devbox", path: "/srv/data", revealFile: null, theme: fileWindowTheme() }],
      // `path` 空 ＋ `revealFile` ⇒ `Target::Reveal`（父目录与尾段由 Rust 侧切，这里原样交）
      ["open_file_window", { origin: "devbox", path: "", revealFile: "/srv/data/a.md", theme: fileWindowTheme() }],
      // 两个都空 ⇒ `Target::Home`
      ["open_file_window", { origin: "devbox", path: "", revealFile: null, theme: fileWindowTheme() }],
    ]);
    expect(toastMock, "成功那一支不该出声（窗口自己出现就是回应）").not.toHaveBeenCalled();
  });

  it("样子那一格：名单上每个令牌都带上，值取的是 `:root` 此刻的计算值（含用户改过的）", async () => {
    invokeMock.mockResolvedValue(1);
    document.documentElement.style.setProperty("--accent", "#123456");
    await openFileWindow(CFG);
    document.documentElement.style.removeProperty("--accent");
    const theme = (invokeMock.mock.calls[0][1] as { theme: Record<string, string> }).theme;
    expect(Object.keys(theme).sort()).toEqual([...THEME_TOKENS].sort());
    expect(theme["--accent"]).toBe("#123456");
  });

  it("名单只住契约那一份：开口 import 生成物，自己不抄一个令牌名", () => {
    const own = productionTsFiles("src").find((f) => f.file === "src/frontend/ui/features/files/file-window.ts");
    expect(own, "找不到 file-window.ts").toBeDefined();
    const code = stripComments(own!.text, "ts");
    expect(code).toContain('from "../../generated/filewin-theme-tokens"');
    expect(code.match(/"--[\w-]+"/g) ?? [], "file-window.ts 里还写着令牌名").toEqual([]);
  });

  it("开不起来 ⇒ 交给失败 toast（壳那一句作标题、复制详情、灰字是那台），回 false", async () => {
    // 壳命令失败那一形（交出去那一形 `Failed`：码 · 那一句 · 复制详情）。
    const detail = `${copyText("detail.label.command")}：open_file_window`;
    invokeMock.mockRejectedValue({ code: "failed", said: "窗口没起来：没有图形会话", detail });
    expect(await openFileWindow(CFG, { dir: "/srv" })).toBe(false);
    expect(toastMock).toHaveBeenCalledTimes(1);
    const [title, e, opts] = toastMock.mock.calls[0] as [string, Error & { detail: string }, { fact: string }];
    expect(title).toBe(copyText("fileWindow.openFileWindow.failed"));
    expect([e.message, e.detail]).toEqual(["窗口没起来：没有图形会话", detail]);
    expect(opts.fact).toBe(CFG);
  });

  it("本机也开文件窗口：本机与远端同一条路（open_file_window 寻址本机），不交系统文件管理器", async () => {
    invokeMock.mockResolvedValue(1);
    await openFileWindow(LOCAL, { revealFile: "/home/u/a.md" });
    await openFileWindow(LOCAL, { dir: "/home/u" });
    expect(invokeMock.mock.calls).toEqual([
      ["open_file_window", { origin: LOCAL, path: "", revealFile: "/home/u/a.md", theme: fileWindowTheme() }],
      ["open_file_window", { origin: LOCAL, path: "/home/u", revealFile: null, theme: fileWindowTheme() }],
    ]);
  });

  it("★ 远端会话「打开工作目录」⇒ 只凭那台名字开文件窗口落在那个目录，不读机器表、不出「远端目录无法在本机打开」（A2-17-7-5）", async () => {
    invokeMock.mockResolvedValue(1);
    plainToast.mockReset();
    const t = { sessionId: "r1", origin: "gpu-01", projectDir: "/srv/proj" } as unknown as Tab;
    await new TabSessionActions({ tab: () => t }).openTabCwd("r1");
    expect(invokeMock.mock.calls).toEqual([["open_file_window", { origin: "gpu-01", path: "/srv/proj", revealFile: null, theme: fileWindowTheme() }]]);
    expect(plainToast).not.toHaveBeenCalled();
  });
});

/** 生产树里（剥掉注释）每一处 `openFileWindow(…)` 的 (文件, 落点)。 */
function entryCensus(): string[] {
  const out: string[] = [];
  for (const { file, text } of productionTsFiles("src")) {
    if (file === "src/frontend/ui/features/files/file-window.ts") continue; // 开口自己（声明处）不是入口
    const code = stripComments(text, "ts");
    for (const m of code.matchAll(/\bopenFileWindow\(([^)]*)\)/g)) {
      const arg = m[1];
      const kind = /\brevealFile\b/.test(arg) ? "定位文件" : /\bdir\b/.test(arg) ? copyText("gridMonitor.fact.dir") : "home";
      out.push(`${file} · ${kind}`);
    }
  }
  return out.sort();
}

/**
 * 入口全表。**改入口就改这张表**，理由写在行尾。
 */
const ENTRIES: readonly string[] = [
  "src/frontend/ui/features/sessions/record/cards/index.ts · 定位文件", // 会话工具卡上的文件链接（定位到文件，F54）
  `src/frontend/ui/features/assets/settings/ext-section.ts · ${copyText("gridMonitor.fact.dir")}`, // 扩展页抽屉：那台（本机远端一样）上一个 skill 的目录「在文件窗口里打开」
  "src/frontend/ui/features/machines/footprint/settings/data-page.ts · 定位文件", // 「待办」点开一件：那台上要改的那份文件「打开这份文件」
  "src/frontend/ui/features/machines/footprint/settings/data-page.ts · 定位文件", // 「cc-monitor 的文件」远端那台那几份「在文件窗口里打开」
  `src/frontend/ui/features/accounts/settings/accounts-section.ts · ${copyText("gridMonitor.fact.dir")}`, // 账号页：那台（本机远端一样）一个号的账号目录「在文件窗口里打开」（详情那一颗）
  `src/frontend/ui/features/accounts/settings/accounts-section.ts · ${copyText("gridMonitor.fact.dir")}`, // 同上，那一行「⋯」菜单里那一项
  `src/frontend/ui/settings/diagnostics-section.ts · ${copyText("gridMonitor.fact.dir")}`, // 诊断页：本机日志目录「在文件窗口里打开」
  "src/frontend/ui/features/machines/settings/machine-card.ts · home", // 机器页「文件」按钮
  "src/frontend/ui/features/accounts/rotation/rot-mount.ts · 定位文件", // 轮换提示「看代码」· 旧格式那几份：那份策略文件（本机远端都开文件窗口）
  // 栏顶「文件」入口连选机器小单从 `src/frontend/ui/main.ts` 搬进 `src/frontend/ui/features/machines/sftp-host-picker.ts`。
  "src/frontend/ui/features/machines/sftp-host-picker.ts · home", // 顶栏 / 命令面板：只有一台远端时直开
  "src/frontend/ui/features/machines/sftp-host-picker.ts · home", // 顶栏 / 命令面板：多台时选单里点一台
  // 住址随会话动作从 `src/frontend/ui/features/sessions/tabs.ts` 搬到 `src/frontend/ui/features/sessions/tab-session-actions.ts`（openTabCwd 逐字随行）。
  `src/frontend/ui/features/sessions/tab-session-actions.ts · ${copyText("gridMonitor.fact.dir")}`, // 远端会话「打开工作目录」（直接进目录，F78）
  "src/frontend/ui/features/machines/machine-commands.ts · home", // 命令面板打中一台 ›「文件」：落在那台主目录
];

describe("F7b 入口人群", () => {
  it("生产树里调开口的 (文件, 落点) == 入口全表（两向）", () => {
    expect(entryCensus()).toEqual([...ENTRIES].sort());
  });

  it("开口只有一个名字：转调的那一层（旧名）全仓零命中，各页直接调 openFileWindow", () => {
    const gone = ["open", "On", "Machine"].join(""); // 拼出来，免得这一行自己命中
    const all = [...sourceFiles("src", { ext: ".ts", tests: true }), ...sourceFiles("tests", { ext: ".ts", tests: true })];
    expect(all.filter(({ text }) => text.includes(gone)).map(({ file }) => file)).toEqual([]);
  });

  it("`open_file_window` 在包装层之外恰好一处 —— 就是那个开口", () => {
    const sites: string[] = [];
    for (const { file, text } of productionTsFiles("src")) {
      if (file === "src/frontend/ui/ipc/commands.ts") continue; // 包装层自己
      const code = stripComments(text, "ts");
      const n = code.match(/\bopen_file_window\b/g)?.length ?? 0;
      for (let i = 0; i < n; i++) sites.push(file);
    }
    expect(sites).toEqual(["src/frontend/ui/features/files/file-window.ts"]);
  });
});
