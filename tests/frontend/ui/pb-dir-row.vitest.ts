/**
 * 设置里 pb 路径那一行（`pb-dir-row`）：先问那台能不能用，能用才存；清空交空串、不先问。
 * 判定都在后端；这里只钉界面把人的那一下原样交给后端、按回包画。期望手写，夹具是合成的中性例子。
 */
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../../../src/frontend/ui/copy-table", () => ({
  copyText: (k: string, a?: Record<string, unknown>) => (a ? `${k}(${Object.entries(a).map(([x, y]) => `${x}=${String(y)}`).join(",")})` : k),
}));

const typed: { op: string; args: unknown }[] = [];
let checked: { state: string; said: string } = { state: "ok", said: "能用" };
vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (orig) => ({
  ...(await orig<object>()),
  callTyped: (_o: string, op: string, args: unknown) => {
    typed.push({ op, args });
    if (op === "plan-pb-check") return Promise.resolve(checked);
    return Promise.resolve({ state: "ok", reason: null, detail: null, path: null, prefs: { launchers: {}, resumeWhere: "managed", models: {}, permissionModes: {}, contextLimits: {}, agentHomes: {}, pbDir: (args as { pbDir?: string }).pbDir ?? "/opt/pb" } });
  },
}));

import { pbDirRow } from "../../../src/frontend/ui/features/plan/settings/pb-dir-row.ts";

afterEach(() => {
  typed.length = 0;
  document.body.replaceChildren();
});

const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

describe("设置里 pb 路径那一行", () => {
  const change = async (row: HTMLElement, v: string): Promise<void> => {
    const input = row.querySelector("input")!;
    input.value = v;
    input.dispatchEvent(new Event("change"));
    await flush();
    await flush();
  };
  it("那台说不能用 ⇒ 不存、行下是那台那一句", async () => {
    const r = pbDirRow("<local>");
    r.load();
    await flush();
    checked = { state: "no_entry", said: "下面没有" };
    await change(r.row, "/opt/other");
    expect(typed.map((t) => t.op)).toEqual(["prefs-read", "plan-pb-check"]);
    expect(r.row.textContent).toContain("下面没有");
  });
  it("能用 ⇒ 存那一格；清空 ⇒ 交空串、不问能不能用", async () => {
    const r = pbDirRow("<local>");
    r.load();
    await flush();
    checked = { state: "ok", said: "能用" };
    await change(r.row, " /opt/pb2 ");
    expect(typed.slice(1)).toEqual([
      { op: "plan-pb-check", args: { dir: "/opt/pb2" } },
      { op: "prefs-set", args: { pbDir: "/opt/pb2" } },
    ]);
    await change(r.row, "");
    expect(typed.slice(3)).toEqual([{ op: "prefs-set", args: { pbDir: "" } }]);
  });
  it("带锚，计划页「未装」那一屏跳得过来", () => {
    expect(pbDirRow("<local>").row.dataset.anchor).toBe("pb-dir");
  });
});
