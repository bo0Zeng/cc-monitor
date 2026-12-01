/**
 * 端口转发面板「起一条」：面板不判端口 · 主机 · 有没有选机器，敲进去的原文原样交 `forward-start`；
 * 本机后端拒了 ⇒ 弹出的那一条就是后端写好的那一句（`beForwards.spec.*`），面板一个字不补。期望手写。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const { started, toasts } = vi.hoisted(() => ({
  started: [] as unknown[],
  toasts: [] as Array<{ title: string; e: unknown }>,
}));

vi.mock("../../../../src/frontend/ui/features/machines/port-forward-reads", () => ({
  listForwards: vi.fn(async () => []),
  stopForward: vi.fn(async () => undefined),
  startForward: vi.fn(async (spec: unknown) => {
    started.push(spec);
    throw Object.assign(new Error("后端那一句"), { detail: "D-detail" });
  }),
}));
vi.mock("../../../../src/frontend/ui/features/machines/remote-config", () => ({ readRemoteConfig: vi.fn(async () => ({ hosts: [] })) }));
const remotes = vi.hoisted(() => ({ names: [] as string[] }));
vi.mock("../../../../src/frontend/ui/machine-feed", async (orig) => ({ ...(await orig<object>()), readRemoteNames: () => Promise.resolve(remotes.names) }));
vi.mock("../../../../src/frontend/ui/kit/toast", () => ({
  toast: (title: string) => void toasts.push({ title, e: null }),
  failToast: (title: string, e: unknown) => void toasts.push({ title, e }),
}));

import { openPortForwardPanel } from "../../../../src/frontend/ui/features/machines/settings/port-forward";
import { listForwards } from "../../../../src/frontend/ui/features/machines/port-forward-reads";
import { copyText } from "../../../../src/frontend/ui/copy-table";

const flush = () => new Promise((r) => setTimeout(r, 0));

describe("端口转发面板起一条", () => {
  beforeEach(() => {
    started.length = 0;
    toasts.length = 0;
  });

  it("★ 没选机器、端口空着 ⇒ 照样原样交 forward-start；拒了 ⇒ 弹的就是后端那一句", async () => {
    openPortForwardPanel();
    await flush();
    const panel = document.querySelector<HTMLElement>(".pf-panel")!;
    // 选机器是 kit 的下拉（原生 <select> 不跟主题）。
    expect(panel.querySelector(".pf-form")?.firstElementChild?.getAttribute("aria-haspopup")).toBe("listbox");
    const [local, , rport] = [...panel.querySelectorAll<HTMLInputElement>("input.pf-input")];
    local.value = " 15432x";
    rport.value = "";
    [...panel.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("backend.buildCells.start"))!.click();
    await flush();
    expect(started).toEqual([{ origin: "", localPort: " 15432x", remoteHost: "localhost", remotePort: "" }]);
    expect(toasts.map((t) => t.title)).toEqual(["后端那一句"]);
  });

  it("★ 机器下拉列那几台远端；选一台 ⇒ 交出去的 origin 是它", async () => {
    remotes.names = ["devbox", "gpu-01"];
    openPortForwardPanel();
    await flush();
    await flush();
    const panel = [...document.querySelectorAll<HTMLElement>(".pf-panel")].at(-1)!;
    const box = panel.querySelector<HTMLButtonElement>(".pf-form > button[aria-haspopup]")!;
    box.click();
    const items = [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role^="menuitem"]')];
    expect(items.map((b) => b.textContent)).toEqual(["devbox", "gpu-01"]);
    items[1]!.click();
    [...panel.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === copyText("backend.buildCells.start"))!.click();
    await flush();
    expect(started.at(-1)).toMatchObject({ origin: "gpu-01" });
    remotes.names = [];
  });

  it("★ 列表那一行照抄后端写好的那一句（不拿端口 · 连接数自己拼）", async () => {
    vi.mocked(listForwards).mockResolvedValueOnce([
      { id: "fwd-1", origin: "dev", localPort: 15432, remoteHost: "localhost", remotePort: 5432, state: "running", said: "那一行（夹具）" },
    ]);
    openPortForwardPanel();
    await flush();
    await flush();
    expect([...document.querySelectorAll(".pf-desc")].map((e) => e.textContent)).toEqual(["那一行（夹具）"]);
  });
});
