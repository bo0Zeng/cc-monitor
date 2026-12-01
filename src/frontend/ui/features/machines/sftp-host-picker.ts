/**
 * 栏顶「文件」入口（栏顶「更多去处 ⋯」那一项 · 命令面板）：本机就是一台，跟能开文件窗口的远端排在一起（本机在前）——
 * 只一台 ⇒ 直开 / 几台 ⇒ 先在一个小选单里挑（终点是原生文件窗口，`file-window.ts`）。
 * 机器表问不到 ⇒ 说那一句、不开窗（不当成只有本机去直开）。
 */
import { filesPort } from "../../feature-ports";
import { askRemoteConfig, sftpEligibleHosts } from "./remote-config";
import { failToast } from "../../kit/toast";
import { copyText } from "../../copy-table";
import { openMenu } from "../../kit/menu";
import { machineName } from "../../ipc/chan-caller";
import { LOCAL, type Machine } from "../../ipc/origin";

/** 文件入口：本机 ＋ 能开的远端；一台直开、几台选单（锚在 `anchor` 上）。 */
export async function openSftpFromTopbar(anchor: HTMLElement): Promise<void> {
  let remotes: Machine[];
  try {
    remotes = sftpEligibleHosts(await askRemoteConfig()).map((h) => h.name);
  } catch (e) {
    failToast(copyText("settingsPanel.machines.buildFailed"), e);
    return;
  }
  const machines: Machine[] = [LOCAL, ...remotes];
  if (machines.length === 1) {
    void filesPort().openFileWindow(LOCAL);
    return;
  }
  // 几台：选机器菜单（全产品那一个弹出菜单）。
  openMenu(
    { el: anchor, align: "end" },
    machines.map((m) => ({ label: machineName(m), onClick: () => void filesPort().openFileWindow(m) })),
    { label: copyText("detail.label.machine") },
  );
}
