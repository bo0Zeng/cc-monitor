// 设置窗里 machines 那两页（机器 ＋ 各台 · 文件与数据）由 machines 自己建，面板只交 `SettingsPagesHost`、收 `SettingsPages`。
// 本文件拿一个假的宿主直接建它：路由照「机器」·「文件与数据」的先后登；目的地里归它的认作自己的，别的不认；
// 那台的页还没注册上来时要等，机器表读完了落回机器列表；添加机器框等机器表读回来再开。

import { describe, it, expect, vi, beforeEach } from "vitest";

const captured = vi.hoisted(() => ({
  register: null as null | (() => void),
  settle: null as null | (() => void),
  /** 分节叫宿主改一页的名字（同真分节：本机成品到了、标题换成成品的 `name`）。 */
  rename: null as null | ((id: string, title: string) => void),
  added: [] as (string | undefined)[],
  dataFocus: [] as string[],
}));

vi.mock("../../../../src/frontend/ui/machine-feed", () => ({
  onMachineState: () => () => {},
  onLocalBackend: () => () => {},
}));

vi.mock("../../../../src/frontend/ui/features/machines/settings/remote-section", () => ({
  MACHINE_PAGE_PREFIX: "machine:",
  LOCAL_MACHINE_PAGE_ID: "machine:<local>",
  RemoteSection: class {
    private registered = false;
    headActions = (): HTMLElement[] => [];
    pageIdOfMachine = (origin: string): string | null => (origin === "devbox" && this.registered ? "machine:devbox" : null);
    menuFor = (): unknown[] => [];
    metaOfPage = (): string | null => null;
    setMachine = (): void => {};
    setFacts = (): void => {};
    setFleet = (): void => {};
    originOfPage = (id: string): string | null => (id === "machine:devbox" ? "devbox" : null);
    isUnconfiguredPage = (): boolean => false;
    addMachine = (name?: string): void => void captured.added.push(name);
    element = document.createElement("div");
    refresh = vi.fn().mockResolvedValue(undefined);
    constructor(opts?: {
      pages?: {
        addMachinePage: (id: string, title: string, el: HTMLElement) => void;
        machinePagesSettled?: () => void;
        renameMachinePage?: (id: string, title: string) => void;
      };
    }) {
      captured.rename = (id, title) => opts?.pages?.renameMachinePage?.(id, title);
      captured.register = () => {
        this.registered = true;
        // 本机页建时本机成品多半还没到：标题是「机器不明」（同真分节 `machineName(LOCAL)`）。
        opts?.pages?.addMachinePage("machine:<local>", copyText("control.machine.unsure"), document.createElement("div"));
        opts?.pages?.addMachinePage("machine:devbox", "devbox", document.createElement("div"));
      };
      captured.settle = () => opts?.pages?.machinePagesSettled?.();
    }
  },
}));
vi.mock("../../../../src/frontend/ui/features/machines/settings/backend-section", () => ({
  BackendSection: class {
    element = document.createElement("div");
    refresh = vi.fn();
    machineChanged = vi.fn();
    // 那几格原样摆进去（判据要看「怎么起会话」那几行的说明）。
    cellsFor = (_origin: string, p: { rows: HTMLElement[] }): HTMLElement => {
      const d = document.createElement("div");
      d.append(...p.rows);
      return d;
    };
  },
}));
vi.mock("../../../../src/frontend/ui/features/machines/footprint/settings/data-section", () => ({
  DataSection: class {
    element = document.createElement("div");
    loadNow = vi.fn();
  },
}));
vi.mock("../../../../src/frontend/ui/features/machines/footprint/settings/data-page", () => ({
  DataPage: class {
    element = document.createElement("div");
    loadNow = vi.fn();
    focus = (a: string): void => void captured.dataFocus.push(a);
  },
}));

import { machinesPages } from "../../../../src/frontend/ui/features/machines/settings/machines-pages";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { SettingsRouter } from "../../../../src/frontend/ui/settings/router";
import type { SettingsPages, SettingsPagesHost } from "../../../../src/frontend/ui/ui-feature";

function build(): { pages: SettingsPages; router: SettingsRouter } {
  const router = new SettingsRouter({ landingId: "machines" });
  const host: SettingsPagesHost = {
    router,
    safeBlock: (_t, b) => b(),
    onFirstVisit: () => {},
    resetFirstVisit: () => {},
    visited: () => false,
    forget: () => {},
    goTo: () => {},
    pagesChanged: () => {},
    machineBlocks: () => [],
    machineRows: () => ({ rows: [], load: () => {} }),
    claudeDir: { build: () => document.createElement("div"), load: () => {} },
  };
  return { pages: machinesPages(host), router };
}

describe("设置窗里 machines 那两页", () => {
  beforeEach(() => {
    captured.added = [];
    captured.dataFocus = [];
  });

  it("★ 路由照「机器」·「文件与数据」的先后登", () => {
    const { router } = build();
    expect(router.has("machines")).toBe(true);
    expect(router.has("data")).toBe(true);
    const ids = [...router.element.querySelectorAll<HTMLButtonElement>("button[data-route-id]")].map((e) => e.dataset.routeId);
    expect(ids.indexOf("machines")).toBeLessThan(ids.indexOf("data"));
  });

  it("★ 目的地：两页的认作自己的，别的不认", () => {
    const { pages } = build();
    expect(pages.pageOf({ page: "data" })).toBe("data");
    expect(pages.pageOf({ page: "machines" })).toBe("machines");
    expect(pages.pageOf({ page: "ext" })).toBeNull();
    expect(pages.pageOf({ page: "appearance", anchor: "keybindings" })).toBeNull();
  });

  it("★ 那台的页没注册上来 ⇒ 等；注册了 ⇒ 那一页；机器表读完还没有 ⇒ 机器列表", () => {
    const { pages, router } = build();
    expect(pages.pageOf({ machine: "devbox" })).toBe("wait");
    captured.register!();
    expect(router.has("machine:devbox")).toBe(true);
    expect(pages.pageOf({ machine: "devbox" })).toBe("machine:devbox");
    expect(pages.pageOf({ machine: "gone" })).toBe("wait");
    captured.settle!();
    expect(pages.pageOf({ machine: "gone" })).toBe("machines");
  });

  it("★ 本机页建时名字不明、之后成品到了改页名 ⇒「启动程序」那一行的说明照新名字重写（不留「仅 机器不明」）", () => {
    const { router } = build();
    captured.register!();
    const scopeOf = (n: string): string => copyText("machineCard.field.resumeCmdScope", { machine: n });
    const page = (): string => router.element.textContent ?? "";
    expect(page()).toContain(scopeOf(copyText("control.machine.unsure")));
    captured.rename!("machine:<local>", "box-b");
    expect(page()).toContain(scopeOf("box-b"));
    expect(page()).not.toContain(scopeOf(copyText("control.machine.unsure")));
  });

  it("★ 添加机器框等机器表读回来再开；文件与数据的锚点交给那一页", () => {
    const { pages } = build();
    const add = { page: "machines", anchor: "add-machine:devbox" };
    expect(pages.pageOf(add)).toBe("wait");
    captured.settle!();
    expect(pages.pageOf(add)).toBe("machines");
    expect(pages.land(add, "machines")).toBe(true);
    expect(captured.added).toEqual(["devbox"]);
    expect(pages.land({ page: "data", anchor: "chores:devbox" }, "data")).toBe(true);
    expect(captured.dataFocus).toEqual(["chores:devbox"]);
    expect(pages.land({ page: "data", anchor: "own" }, "data")).toBeNull();
  });
});
