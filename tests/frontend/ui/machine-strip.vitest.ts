/**
 * 机器条（A2-17-6-1）：钉在标签页栏底，一行一台、只列没连上的那几台；行上的字 · 点 · 修法都照那台的成品摆（`MachineState`，后端 `deploy::machine` 判）。
 * 连上那一下那一行当场摘掉；多于 3 台收成一行「未连上（n）」，点开再列。
 */
import { describe, it, expect, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { MachineStrip } from "../../../src/frontend/ui/machine-strip";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { MachineState } from "../../../src/frontend/ui/generated/MachineState";
import type { LocalBackend } from "../../../src/frontend/ui/generated/LocalBackend";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { UNTIL_CEILING } from "../../test-support/wall-ceiling";

const m = (name: string, over: Partial<MachineState> = {}): MachineState =>
  ({
    name,
    state: "down",
    dot: "failed",
    linked: false,
    offline: true,
    reason: "unreachable",
    stage: null,
    version: null,
    versionRelation: null,
    os: null,
    word: "核心·未连上",
    said: `核心·${name} 无应答`,
    offlineSaid: `核心·${name} 离线`,
    fixes: [{ fix: "retry", label: "核心·重新连接" }, { fix: "conn_settings", label: "核心·连接设置" }],
    seenHostKey: null,
    expectedHostKey: null,
    detail: null,
    strip: { tone: "offline", progress: false },
    ...over,
  }) as MachineState;

/** 连着那一份（核心不给 `strip`）。 */
const UP: Partial<MachineState> = { state: "up", dot: "up", linked: true, offline: false, word: "", said: "", fixes: [], strip: undefined };

const rows = (s: MachineStrip): string[] => [...s.el.querySelectorAll<HTMLElement>(".machine-strip-row")].map((r) => r.dataset.machine ?? "");

describe("机器条", () => {
  it("★ 一台离线（上面一条会话都没有）⇒ 一行：名字 · 那个词 · 那一句 ·［第一个修法］；点修法交宿主", () => {
    const fix = vi.fn();
    const s = new MachineStrip({ fix });
    s.set("gpu-01", m("gpu-01"));
    const row = s.el.querySelector<HTMLElement>(".machine-strip-row")!;
    expect(row.querySelector(".machine-strip-name")?.textContent).toBe("gpu-01");
    expect(row.querySelector(".machine-strip-word")?.textContent).toBe("核心·未连上");
    expect(row.querySelector(".machine-strip-said")?.textContent).toBe("核心·gpu-01 无应答");
    const btns = [...row.querySelectorAll<HTMLButtonElement>("button")];
    expect(btns.map((b) => b.textContent), "只给第一个修法").toEqual(["核心·重新连接"]);
    btns[0].click();
    expect(fix).toHaveBeenCalledWith("gpu-01", "retry");
  });

  it("★ 连上那一下当场摘掉；在连的照那台的词与那一句摆（不按 stage 自己取字）", () => {
    const s = new MachineStrip({ fix: vi.fn() });
    s.set("gpu-01", m("gpu-01", { state: "connecting", dot: "pending", linked: false, offline: false, stage: "deploy", word: "核心·连接中", said: "核心·核对版本", fixes: [], strip: { tone: "busy", progress: false } }));
    expect(s.el.querySelector(".machine-strip-word")?.textContent).toBe("核心·连接中");
    expect(s.el.querySelector(".machine-strip-said")?.textContent).toBe("核心·核对版本");
    expect(s.el.querySelectorAll("button")).toHaveLength(0);
    s.set("gpu-01", m("gpu-01", UP));
    expect(rows(s)).toEqual([]);
  });

  it("★ 进不进条只照成品的 `strip`：缺 ⇒ 不进（哪一态都一样）；有 ⇒ 进，点照它的语气", () => {
    const s = new MachineStrip({ fix: vi.fn() });
    s.set("a", m("a", UP));
    s.set("b", m("b", { said: "核心·没进条", strip: undefined }));
    expect(rows(s)).toEqual([]);
    s.set("c", m("c", { state: "newer", dot: "up", linked: true, word: "核心·较新", said: "核心·那台较新", strip: { tone: "warn", progress: false } }));
    s.set("d", m("d", { state: "connecting", dot: "pending", linked: false, word: "核心·连接中", said: "核心·在连", fixes: [], strip: { tone: "busy", progress: false } }));
    expect(rows(s)).toEqual(["c", "d"]);
    const dot = (o: string): string => s.el.querySelector<HTMLElement>(`[data-machine="${o}"] > :first-child`)?.dataset.state ?? "";
    expect([dot("c"), dot("d")], "点照语气挑，不照态").toEqual(["needs-you", "unknown"]);
  });

  it("★ 多于 3 台 ⇒ 收成一行「未连上（n）」，点开逐台列；少回 3 台以内又逐台列", () => {
    const s = new MachineStrip({ fix: vi.fn() });
    for (const n of ["a", "b", "c", "d"]) s.set(n, m(n));
    expect(rows(s)).toEqual([]);
    const more = s.el.querySelector<HTMLButtonElement>(".machine-strip-more")!;
    expect(more.textContent).toContain(copyText("tabBar.strip.more", { n: 4 }));
    more.click();
    expect(rows(s)).toEqual(["a", "b", "c", "d"]);
    s.set("d", m("d", UP));
    expect(rows(s)).toEqual(["a", "b", "c"]);
    expect(s.el.querySelector(".machine-strip-more")).toBeNull();
  });
});

describe("机器条：推送重画不丢点击（R25）", () => {
  it("★ 按着［重新连接］时那台的成品又推来了 ⇒ 按钮不被摘掉、这一下点得着；松手后补画成新的那一份", async () => {
    const fix = vi.fn();
    const s = new MachineStrip({ fix });
    document.body.replaceChildren(s.el);
    try {
      s.set("gpu-01", m("gpu-01"));
      const btn = s.el.querySelector<HTMLButtonElement>(".machine-strip-fix")!;
      btn.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      s.set("gpu-01", m("gpu-01", { said: "核心·又推来一句" }));
      expect(btn.isConnected, "按着的那颗不该被换掉").toBe(true);
      btn.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
      btn.click();
      expect(fix).toHaveBeenCalledWith("gpu-01", "retry");
      await vi.waitFor(() => expect(s.el.querySelector(".machine-strip-said")?.textContent).toBe("核心·又推来一句"), UNTIL_CEILING);
    } finally {
      document.body.replaceChildren();
    }
  });
});

describe("机器条：本机后端没起来那一行（A2-17-15-1-1）", () => {
  const down = (said: string): LocalBackend => ({
    state: "down",
    dot: "failed",
    tone: "fail",
    word: "壳·未连上",
    said,
    fixes: [{ fix: "retry", label: "壳·重试" }],
    next: null,
  });

  it("★ 壳那一格不是 up ⇒ 本机那一行写壳的那一句（起不来那一句）·［重试］交宿主；排在最前、盖过本机那台的成品", () => {
    const fix = vi.fn();
    const s = new MachineStrip({ fix });
    s.set("gpu-01", m("gpu-01"));
    s.set(LOCAL, m("核心·本机名", { said: "核心·旧的那一句" }));
    s.local(down("壳·没带本机后端"));
    expect(rows(s)).toEqual([LOCAL, "gpu-01"]);
    const row = s.el.querySelector<HTMLElement>(".machine-strip-row")!;
    expect(row.querySelector(".machine-strip-word")?.textContent).toBe("壳·未连上");
    expect(row.querySelector(".machine-strip-said")?.textContent).toBe("壳·没带本机后端");
    const btn = row.querySelector<HTMLButtonElement>("button")!;
    expect(btn.textContent).toBe("壳·重试");
    btn.click();
    expect(fix).toHaveBeenCalledWith(LOCAL, "retry");
  });

  it("★ 壳说 up ⇒ 那一行摘掉，本机那台照它自己的成品（连着就不列）", () => {
    const s = new MachineStrip({ fix: vi.fn() });
    s.local(down("壳·起不来"));
    expect(rows(s)).toEqual([LOCAL]);
    s.local({ state: "up" });
    expect(rows(s)).toEqual([]);
  });

  it("正在起 ⇒ 那一行写正在起那一句、不给修法", () => {
    const s = new MachineStrip({ fix: vi.fn() });
    s.local({ state: "starting", dot: "pending", tone: "busy", word: "壳·连接中", said: "壳·启动 cc-monitor" });
    expect(s.el.querySelector(".machine-strip-said")?.textContent).toBe("壳·启动 cc-monitor");
    expect(s.el.querySelectorAll("button")).toHaveLength(0);
  });
});
