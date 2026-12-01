/**
 * **界面外面按层、层里按功能**（登记处那条判据的界面那半）：`src/frontend/ui/features/` 底下一个功能一个文件夹，名字 == 后端登记处
 * `stream/inbound/registry/<功能>.rs` 那几个（功能名全仓一套，登记处是那一套的家）；界面根上（`features/` · `generated/` 以外）
 * 留下的每一份都是公共的 —— 判法：删掉任何一个功能它都还要在。
 *
 * 公共表两向相等：根上多一份没登的 ⇒ 红（新写的界面件要么进功能文件夹，要么登进公共表写清为什么是公共）；登了盘上没有 ⇒ 红。
 * 整目录是公共的（kit · ipc · keybindings · styles）登目录，目录里的不逐份登。公共表只住 `tests/test-support/ui-public.ts`（文案判据也读它）。
 *
 * 同一套判法还管两处按功能分的：文案表 `src/shared/copy/table/` 的功能份（去掉 common）== 功能名；
 * `src/shared/` 根上每一项，名字是功能名的目录是功能文件夹，别的逐项登在 [`SHARED_COMMON`]（两向相等）。
 * 功能名经 `feature-of.ts::registeredFeatures()`。
 */

import { describe, it, expect } from "vitest";

import { copyTableParts } from "../../test-support/copy-table-files.ts";
import { COMMON_PART, registeredFeatures, registryFeatureFiles } from "../../test-support/feature-of.ts";
import { blankReasons } from "../../test-support/non-empty.ts";
import { filePaths } from "../../test-support/production-sources.ts";
import { COMMON_DIRS, COMMON_FILES, NOT_ROOT, commonKey } from "../../test-support/ui-public.ts";

const UI = "src/frontend/ui";
const SHARED = "src/shared";

/** `src/shared/` 根上不是功能文件夹的每一项（目录带尾斜杠 → 为什么是公共）。 */
const SHARED_COMMON: Readonly<Record<string, string>> = {
  "ccm/": "常驻 skill `ccm`：功能地图与各功能的命令参考（从 `FEATURES` 生成）",
  "copy/": "文案表（按功能分份住 `copy/table/`）与文案规则 · 术语",
  "fonts/": "公式用的字体",
  "icons/": "各平台打包要的图标（png · icns · ico）：壳与文件窗口共用这一组",
  "theme/": "主题 token",
  "views/": "几个出口共用的视图约定（折叠记录省掉哪几格）",
  "cc.ps1.tpl": "Windows 终端接入脚本的模板（别名 · 用 cc 起 claude）",
  "ccm-aliases.sh": "POSIX 终端接入脚本（认得 ccm · 接上别名清单）",
  "config-keys.json": "config.json 每个键归哪份读写口",
};

/** 根上的件（相对 `src/frontend/ui/`）⇒ 公共表里的键集合。 */
function rootKeys(rels: readonly string[]): Set<string> {
  return new Set(rels.filter((r) => !NOT_ROOT.some((p) => r.startsWith(p))).map(commonKey));
}

/** `features/<f>/…` ⇒ 功能文件夹名集合（`features/` 根上那几份是登记处的汇总表，不是功能文件夹）。 */
function featureFolders(rels: readonly string[]): Set<string> {
  return new Set(rels.filter((r) => r.startsWith("features/") && r.split("/").length > 2).map((r) => r.split("/")[1]));
}

const uiRels = (): string[] =>
  filePaths(UI, { ext: [".ts", ".css"] }).map((f) => f.slice(UI.length + 1));

const registered = registeredFeatures;

/** 后端登记处盘上的功能文件有几份（`registryFeatureFiles`，插件绑定不算）：功能名读法的对照，不写死个数。 */
const registryFiles = (): number => registryFeatureFiles().length;

/** 文案表各份的名字里去掉公共那一份 ⇒ 功能份的名字。 */
const featureParts = (names: readonly string[]): string[] => names.filter((n) => n !== COMMON_PART);

/** `src/shared/` 底下的文件（相对它）⇒ 根上的每一项（目录带尾斜杠）。 */
function sharedRootItems(rels: readonly string[]): Set<string> {
  return new Set(rels.map((r) => (r.includes("/") ? `${r.split("/")[0]}/` : r)));
}

/** 根上的项里，不是功能文件夹的（名字是功能名的目录才算功能文件夹）。 */
function sharedNonFeature(items: ReadonlySet<string>, features: readonly string[]): string[] {
  return [...items].filter((i) => !(i.endsWith("/") && features.includes(i.slice(0, -1)))).sort();
}

const sharedRels = (): string[] =>
  filePaths(SHARED, { ext: [""], tests: true }).map((f) => f.slice(SHARED.length + 1));

describe("界面功能文件夹 == 登记处，根上只剩公共", () => {
  it("登记处的功能名读全了（人群没坏）", () => {
    expect(registered().length).toBe(registryFiles());
  });

  it("★ `features/` 底下的文件夹名 == 登记处的功能名", () => {
    expect([...featureFolders(uiRels())].sort()).toEqual(registered().sort());
  });

  it("★ 界面根上留下的 == 公共表（两向）", () => {
    const want = new Set([...Object.keys(COMMON_DIRS).map((d) => `${d}/`), ...Object.keys(COMMON_FILES)]);
    const got = rootKeys(uiRels());
    expect([...got].filter((k) => !want.has(k)).sort(), "根上有没登进公共表的：进功能文件夹，或登进公共表写清为什么").toEqual([]);
    expect([...want].filter((k) => !got.has(k)).sort(), "公共表里登了、盘上没有的：删掉那一行").toEqual([]);
  });

  it("★ 文案表的功能份（去掉公共那份）== 登记处的功能名", () => {
    const names = copyTableParts().map((p) => p.name);
    expect(names, "文案表没有公共那一份").toContain(COMMON_PART);
    expect(featureParts(names).sort()).toEqual([...registered()].sort());
  });

  it("★ `src/shared/` 根上：不是功能文件夹的 == shared 公共表（两向）", () => {
    const got = sharedNonFeature(sharedRootItems(sharedRels()), registered());
    const want = Object.keys(SHARED_COMMON).sort();
    expect(got.filter((k) => !want.includes(k)), "shared 根上有没登的：进功能文件夹，或登进 SHARED_COMMON 写清为什么").toEqual([]);
    expect(want.filter((k) => !got.includes(k)), "SHARED_COMMON 里登了、盘上没有（或已是功能文件夹）的：删掉那一行").toEqual([]);
  });

  it("★ 两张公共表每行理由不空（界面公共表的整目录的 · 逐份的两段，shared 公共表）", () => {
    expect(blankReasons(COMMON_DIRS), "界面公共表·整目录的").toEqual([]);
    expect(blankReasons(COMMON_FILES), "界面公共表·逐份的").toEqual([]);
    expect(blankReasons(SHARED_COMMON), "shared 公共表").toEqual([]);
  });

  it("🔴 正控：空理由 · 只有空白的理由都认得出", () => {
    expect(blankReasons({ "a.ts": "有", "b.ts": "", "c/": " \n\t" })).toEqual(["b.ts", "c/"]);
  });

  it("🔴 正控：文案多一份 · 少一份 · shared 根上多一项都认得出", () => {
    const fs = ["plan", "bus"];
    expect(featureParts(["bus", "common", "plan"]).sort()).toEqual(fs.sort());
    expect(featureParts(["bus", "common", "foo", "plan"]).sort()).not.toEqual(fs.sort());
    expect(featureParts(["common", "plan"]).sort()).not.toEqual(fs.sort());
    const items = sharedRootItems(["bus/SKILL.md", "ccm/SKILL.md", "x.tpl", "plan/a/b.md", "nope/c.md"]);
    expect(sharedNonFeature(items, fs)).toEqual(["ccm/", "nope/", "x.tpl"]);
  });

  it("🔴 正控：根上多一份 · 功能文件夹多一个都认得出", () => {
    expect([...rootKeys(["kit/button.ts", "zoom.ts", "rot-board.ts", "features/plan/plan-ask.ts"])].sort()).toEqual(["kit/", "rot-board.ts", "zoom.ts"]);
    expect([...featureFolders(["features/plan/a.ts", "features/nope/b.ts", "features/index.ts", "generated/X.ts"])].sort()).toEqual(["nope", "plan"]);
  });
});
