/**
 * machines 的 mount（主窗口接线）：栏顶「文件」与命令面板那一条按远端台数分支开文件窗口（0 台提示 / 1 台直开 / 多台选单）；
 * 状态栏「待办 N」读足迹合好的那一份；空态「开始用」卡读本机后端 `first-run`、跳过交它记。只在主窗口跑一次。
 */
import { copyText } from "../../copy-table";
import { destLabel } from "../../global-dests";
import type { AppHost } from "../../ui-feature";
import { readChores } from "./footprint/settings/data-reads";
import { readReadiness, skipStart } from "./footprint/settings/readiness-reads";
import { openSftpFromTopbar } from "./sftp-host-picker";

export function wireMachines(host: AppHost): void {
  host.head("files", (anchor) => void openSftpFromTopbar(anchor));
  host.commands(() => [
    { id: "open-sftp", group: "open", icon: "files", title: destLabel("files"), keywords: copyText("main.cmd.filesKeywords"), run: () => void openSftpFromTopbar(host.headAnchor("files")) },
  ]);
  host.chores(readChores);
  host.firstRun({ read: readReadiness, skip: skipStart });
}
