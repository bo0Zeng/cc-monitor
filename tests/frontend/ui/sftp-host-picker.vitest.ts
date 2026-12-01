// 栏顶「文件」入口（`sftp-host-picker.ts::openSftpFromTopbar`）：本机就是一台，跟能开文件窗口的远端排在一起（本机在前）；
// 只一台 ⇒ 直开；机器表问不到 ⇒ 说那一句、不当成只有本机去直开。几台的选单在 `main-window-behavior` 那一组。
import { describe, it, expect, vi, beforeEach } from "vitest";

const st = vi.hoisted(() => ({ opened: [] as string[], answer: (): Promise<unknown> => Promise.resolve({ hosts: [] }) }));
vi.mock("../../../src/frontend/ui/features/machines/remote-config", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/machines/remote-config")>()),
  askRemoteConfig: () => st.answer(),
  readRemoteConfig: () => Promise.resolve({ hosts: [] }),
}));
vi.mock("../../../src/frontend/ui/features/files/file-window", () => ({
  openFileWindow: (name: string) => {
    st.opened.push(name);
    return Promise.resolve();
  },
}));

import { openSftpFromTopbar } from "../../../src/frontend/ui/features/machines/sftp-host-picker";
import { closeMenu } from "../../../src/frontend/ui/kit/menu";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { PORTS } from "../../../src/frontend/ui/features/ports";
import { installPorts } from "../../../src/frontend/ui/feature-ports";

// 开文件窗口经各窗起步时装的口：照窗口那样装上。
installPorts(PORTS);

const anchor = (): HTMLElement => document.body.appendChild(document.createElement("button"));
const toasts = (): string => [...document.querySelectorAll("#kit-toast-stack > *")].map((t) => t.textContent ?? "").join("|");
const row = (name: string, host: string, user: string) => ({ name, host: { label: name, host, port: 22, user, keyPath: "", addresses: [], jump: "", connect: true } });

beforeEach(() => {
  closeMenu();
  st.opened = [];
  document.body.replaceChildren();
});

describe("栏顶「文件」：本机算一台", () => {
  it("机器表里一台远端都没有 ⇒ 只本机一台，直开本机，不出选单、不出提示", async () => {
    st.answer = () => Promise.resolve({ hosts: [] });
    await openSftpFromTopbar(anchor());
    expect(st.opened).toEqual([LOCAL]);
    expect(document.querySelectorAll("[role=menu]")).toHaveLength(0);
    expect(toasts()).toBe("");
  });

  it("有一台能开的远端 ⇒ 两台，出选单、挑了才开；挑远端开的是那台", async () => {
    st.answer = () => Promise.resolve({ hosts: [row("pi", "pi.lan", "u"), row("half", "", "u")] });
    await openSftpFromTopbar(anchor());
    const items = [...document.querySelectorAll<HTMLElement>("[role=menu] [role=menuitem]")];
    expect(items).toHaveLength(2);
    expect(st.opened).toEqual([]);
    items[1].click();
    expect(st.opened).toEqual(["pi"]);
  });

  it("机器表问不到 ⇒ 说「读取机器列表失败」连那一句原因，不当成只有本机去直开", async () => {
    st.answer = () => Promise.reject(new Error("通道断了（夹具）"));
    await openSftpFromTopbar(anchor());
    expect(st.opened).toEqual([]);
    expect(document.querySelectorAll("[role=menu]")).toHaveLength(0);
    expect(toasts()).toContain(copyText("settingsPanel.machines.buildFailed"));
  });
});
