// 插件开没开：界面照本机后端的 `features-matrix` 记一份书，`onAt`（那一台）· `onAny`（有一台开着）照它答；
// 全局入口（栏顶 · 快捷键 · 键位总览 · 命令面板）有一台开着就出现；书空 · 那台没报 · 那一列说不清 ⇒ 当开着（说不清不藏）。
import { beforeEach, describe, expect, it, vi } from "vitest";

const callTyped = vi.fn();
vi.mock("../../../src/frontend/ui/ipc/chan-caller", () => ({ budgetWithin: () => 0, callTyped: (...a: unknown[]) => callTyped(...a) }));

import { __resetFeaturesForTests, featuresBook, onAny, onAt, onFeaturesMoved, pickOn, refreshFeatures, rowsAt, watchFeatures } from "../../../src/frontend/ui/ui-feature";
import { HEAD_ENTRIES, overflowOf, shownHead } from "../../../src/frontend/ui/global-dests";
import { ACTIONS } from "../../../src/frontend/ui/keybindings/actions";
import { keysGroups } from "../../../src/frontend/ui/views/keys-overview";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import type { FeaturesMatrixReply } from "../../../src/frontend/ui/generated/machines/FeaturesMatrixReply";
import type { FeatureCell } from "../../../src/frontend/ui/generated/machines/FeatureCell";
import { UI_FEATURES } from "../../../src/frontend/ui/features";
import { WALL_CEILING_MS } from "../../test-support/wall-ceiling";

/** 那个功能在登记处登的栏顶 id · 快捷键 id。 */
const headOf = (name: string): string[] => UI_FEATURES.filter((f) => f.name === name).flatMap((f) => (f.head ?? []).map((e) => e.id));
const actionsOf = (name: string): string[] => UI_FEATURES.filter((f) => f.name === name).flatMap((f) => (f.actions ?? []).map((a) => a.id));

const on = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier: "optional", next: true, said: "夹具·开", state: "on" });
const core = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier: "core", next: true, said: "夹具·内核", state: "on" });
const off = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier: "optional", next: false, said: "夹具·关", state: "off" });
const gap = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier: "optional", next: true, said: "夹具·缺", state: "gap", code: "no_xvfb" });

/** 本机关了 plan · screens；devbox 的 screens 缺东西、没编进 bus；old 那一列说不清（没有格）。 */
const MATRIX: FeaturesMatrixReply = {
  columns: [
    { machine: "夹具·本机", cells: [core("sessions"), core("machines"), core("accounts"), off("plan"), off("screens"), on("bus")] },
    { machine: "devbox", cells: [core("sessions"), core("machines"), core("accounts"), on("plan"), gap("screens"), on("files")] },
    { machine: "old", said: "夹具·要更新", cells: [] },
  ],
};

beforeEach(() => {
  __resetFeaturesForTests();
  callTyped.mockReset();
});

describe("书", () => {
  it("还没问到 ⇒ 哪台哪个都当开着", () => {
    expect(onAt(LOCAL, "plan")).toBe(true);
    expect(onAny("screens")).toBe(true);
    expect(featuresBook()).toEqual({ reply: null, failed: null });
  });

  it("问到了：头一列是本机，别台照名字；只有 on 算开着（关 · 缺东西 · 报了却没列 ⇒ 不算）", async () => {
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    expect(callTyped).toHaveBeenCalledWith(LOCAL, "features-matrix", {}, 0);
    expect(onAt(LOCAL, "plan")).toBe(false);
    expect(onAt("devbox", "plan")).toBe(true);
    expect(onAt(LOCAL, "bus")).toBe(true);
    expect(onAt("devbox", "screens")).toBe(false);
    expect(onAt("devbox", "bus")).toBe(false);
  });

  it("没报的那台 · 说不清的那一列 ⇒ 当开着", async () => {
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    expect(onAt("nas", "plan")).toBe(true);
    expect(onAt("old", "screens")).toBe(true);
  });

  it("onAny：有一台开着就算；报了的各台都不开 ⇒ 不算（说不清的那一列不替它开）", async () => {
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    expect(onAny("plan")).toBe(true);
    expect(onAny("screens")).toBe(false);
  });

  it("那台断开（矩阵里没了那一列）⇒ 照最近一次读到的那一列摆；从没问到过的台照旧当开着", async () => {
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    callTyped.mockResolvedValue({ columns: [MATRIX.columns[0]] });
    await refreshFeatures();
    expect(onAt("devbox", "screens")).toBe(false);
    expect(onAt("devbox", "plan")).toBe(true);
    expect(onAny("plan")).toBe(true);
    expect(onAny("screens")).toBe(false);
    expect(onAt("nas", "screens")).toBe(true);
  });

  it("问不到 ⇒ 记下那一份失败，上一份照留（不当关）", async () => {
    callTyped.mockRejectedValue(new Error("夹具·断了"));
    await refreshFeatures();
    expect(featuresBook().failed).toBeInstanceOf(Error);
    expect(onAny("screens")).toBe(true);
  });

  it("订各台状态：每来一帧重问一次；回包变了才通知", async () => {
    let push: ((origin: string) => void) | null = null;
    const sub = vi.fn((each: (origin: string) => void) => {
      push = each;
      return () => {};
    });
    callTyped.mockResolvedValue(MATRIX);
    const moved = vi.fn();
    onFeaturesMoved(moved);
    watchFeatures(sub);
    await vi.waitFor(() => expect(moved).toHaveBeenCalledTimes(1), { timeout: WALL_CEILING_MS });
    push!("devbox");
    await vi.waitFor(() => expect(callTyped).toHaveBeenCalledTimes(2), { timeout: WALL_CEILING_MS });
    await new Promise((r) => setTimeout(r, 0));
    expect(moved).toHaveBeenCalledTimes(1);
    callTyped.mockResolvedValue({ columns: [MATRIX.columns[0]] });
    push!("devbox");
    await vi.waitFor(() => expect(moved).toHaveBeenCalledTimes(2), { timeout: WALL_CEILING_MS });
  });
});

describe("全局入口", () => {
  it("pickOn：那个功能各台都不开 ⇒ 一样都不挑", async () => {
    const owners = [{ name: "screens", items: [{ id: "a", cell: undefined }] }, { name: "plan", items: [{ id: "b", cell: undefined }] }];
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    expect(pickOn(owners, (o) => o.items, "screens")).toEqual([]);
    expect(pickOn(owners, (o) => o.items, "plan")).toEqual([{ id: "b", cell: undefined }]);
  });

  it("栏顶：各台都不开的那个功能的入口不上栏、不进 ⋯；清单本身不变（用户排的那一份不丢）", async () => {
    const screens = headOf("screens");
    const plan = headOf("plan");
    expect(screens.length).toBeGreaterThan(0);
    expect(plan.length).toBeGreaterThan(0);
    const all = HEAD_ENTRIES.map((e) => e.id);
    expect(shownHead(all)).toEqual(all);
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    expect(shownHead(all)).toEqual(all.filter((id) => !screens.includes(id)));
    expect(overflowOf([])).toEqual(all.filter((id) => !screens.includes(id)));
    expect(HEAD_ENTRIES.map((e) => e.id)).toEqual(all);
  });

  it("快捷键：各台都不开的那个功能的动作不可用（编辑器灰 · 分派器不放行），有一台开着的照常", async () => {
    const screens = ACTIONS.filter((a) => actionsOf("screens").includes(a.id));
    const plan = ACTIONS.filter((a) => actionsOf("plan").includes(a.id));
    expect(screens.length).toBeGreaterThan(0);
    expect(screens.every((a) => a.available)).toBe(true);
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    expect(screens.some((a) => a.available)).toBe(false);
    expect(plan.every((a) => a.available)).toBe(true);
  });

  it("键位总览：各台都不开的那个功能那几行不在（照登的动作 id 认）", async () => {
    const screens = actionsOf("screens");
    const ids = (): string[] => keysGroups().flatMap((g) => g.rows.flatMap((r) => [...r.ids]));
    expect(ids().some((id) => screens.includes(id))).toBe(true);
    callTyped.mockResolvedValue(MATRIX);
    await refreshFeatures();
    expect(ids().some((id) => screens.includes(id))).toBe(false);
  });
});

describe("跟着一台走的：机器页那几行", () => {
  /** 三行：plan · sessions · translate 各一行，挂在一个容器里；记下哪几行发过第一发。 */
  function rig(): { host: HTMLElement; loads: string[]; place: ReturnType<typeof rowsAt> } {
    const loads: string[] = [];
    const made = ["plan", "sessions", "translate"].map((name) => {
      const row = document.createElement("div");
      row.dataset.name = name;
      return { name, row, load: () => void loads.push(name) };
    });
    const place = rowsAt(LOCAL, made);
    const host = document.createElement("div");
    host.append(...place.rows);
    document.body.replaceChildren(host);
    return { host, loads, place };
  }
  const shown = (host: HTMLElement): string[] => [...host.children].map((e) => (e as HTMLElement).dataset.name!);

  it("书还没问到 ⇒ 都不摆、不发；问到了：那台没开的摘下、开着的摆上并发第一发", async () => {
    const { host, loads, place } = rig();
    place.load();
    expect(shown(host)).toEqual([]);
    expect(loads).toEqual([]);
    callTyped.mockResolvedValue({ columns: [{ machine: "夹具·本机", cells: [core("sessions"), off("plan"), on("translate")] }] });
    await refreshFeatures();
    expect(shown(host)).toEqual(["sessions", "translate"]);
    expect(loads).toEqual(["sessions", "translate"]);
  });

  it("那台又开了 ⇒ 换回原位、补发第一发；问不到 ⇒ 说不清，照摆", async () => {
    const { host, loads, place } = rig();
    place.load();
    callTyped.mockResolvedValue({ columns: [{ machine: "夹具·本机", cells: [core("sessions"), off("plan"), on("translate")] }] });
    await refreshFeatures();
    callTyped.mockResolvedValue({ columns: [{ machine: "夹具·本机", cells: [core("sessions"), on("plan"), on("translate")] }] });
    await refreshFeatures();
    expect(shown(host)).toEqual(["plan", "sessions", "translate"]);
    expect(loads).toEqual(["sessions", "translate", "plan"]);
    __resetFeaturesForTests();
    const b = rig();
    callTyped.mockRejectedValue(new Error("夹具·断了"));
    await refreshFeatures();
    b.place.load();
    expect(shown(b.host)).toEqual(["plan", "sessions", "translate"]);
  });
});
