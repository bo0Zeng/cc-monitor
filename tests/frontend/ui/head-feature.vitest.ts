// 栏顶一颗属哪个插件：登它的功能之外可以另标（`HeadEntry.feature`）。「文件」那一颗登在 machines（内核）名下、属 files：
// 各台都不开 files ⇒ 栏顶 · ⋯ 都不摆；有一台开着 ⇒ 照摆。
import { beforeEach, describe, expect, it, vi } from "vitest";

const callTyped = vi.fn();
vi.mock("../../../src/frontend/ui/ipc/chan-caller", () => ({ budgetWithin: () => 0, callTyped: (...a: unknown[]) => callTyped(...a) }));

import { __resetFeaturesForTests, refreshFeatures } from "../../../src/frontend/ui/ui-feature";
import { HEAD_ENTRIES, HEAD_IDS, overflowOf, shownHead } from "../../../src/frontend/ui/global-dests";
import type { FeatureCell } from "../../../src/frontend/ui/generated/machines/FeatureCell";

const core = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier:"core", next: true, said: "夹具·内核", state: "on" });
const on = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier:"optional", next: true, said: "夹具·开", state: "on" });
const off = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier:"optional", next: false, said: "夹具·关", state: "off" });

beforeEach(() => {
  __resetFeaturesForTests();
  callTyped.mockReset();
});

describe("栏顶那一颗属哪个插件", () => {
  it("「文件」那一颗标属 files（标了的恰这一颗）", () => {
    const marked = HEAD_ENTRIES.filter((e) => e.feature !== undefined).map((e) => [e.id, e.feature]);
    expect(marked).toEqual([["files", "files"]]);
  });

  it("各台都不开 files ⇒ 栏顶 · ⋯ 都没有「文件」；别的照摆", async () => {
    callTyped.mockResolvedValue({
      columns: [
        { machine: "夹具·本机", cells: [core("machines"), off("files")] },
        { machine: "devbox", cells: [core("machines"), off("files")] },
      ],
    });
    await refreshFeatures();
    expect(shownHead(HEAD_IDS)).not.toContain("files");
    expect(overflowOf([])).not.toContain("files");
    expect(shownHead(HEAD_IDS)).toContain("settings");
  });

  it("有一台开着 files ⇒ 照摆", async () => {
    callTyped.mockResolvedValue({
      columns: [
        { machine: "夹具·本机", cells: [core("machines"), off("files")] },
        { machine: "devbox", cells: [core("machines"), on("files")] },
      ],
    });
    await refreshFeatures();
    expect(shownHead(HEAD_IDS)).toContain("files");
  });
});
