/**
 * 「别名与配置文件」那一页读的 `~/.bashrc` 原文：一台用了几年的机器 —— 终端接入那一块已装上，块外有两行指着已不在的文件、
 * 用户自己又写了 `cc` · `cct` 两个函数（与清单里那两条同名，写在块后面 ⇒ 生效的是用户那一份）。
 * 接没接上 · 同名冲突 · 谁生效全由真后端读这份原文算（`control/sessions/launch/aliases/`），这里只写原文；
 * 行号与「文件与数据」那几件（`fake/machine.ts::DEVBOX_CHORES`）说的同一处。
 */
import type { MachineDisk } from "./index";

/** 接入那一块（围栏照终端接入那一份的写法；块里写什么真后端不看，只认围栏）。 */
const BLOCK = [
  "# === cc-monitor remote ccm BEGIN v3 ===",
  "# （装进来的那几行）",
  "# （装进来的那几行）",
  "# === cc-monitor remote ccm END ===",
];

/** 第 `at` 行起放 `lines`（1 起），中间照常的配置填满。 */
function place(rows: string[], at: number, lines: string[]): void {
  while (rows.length < at - 1) rows.push(rows.length % 7 === 0 ? "" : `export HISTSIZE_${rows.length}=1000`);
  rows.push(...lines);
}

function bashrc(): string {
  const rows: string[] = ["# ~/.bashrc"];
  place(rows, 40, BLOCK);
  place(rows, 118, ["source ~/.old-ccm.sh", ". ~/bin/ccm-env"]);
  place(rows, 125, ["cc() {", '  claude "$@"', "}", ""]);
  place(rows, 129, ["cct() {", '  tmux new-session claude "$@"', "}"]);
  return rows.join("\n") + "\n";
}

/** 那台家里的 `~/.bashrc`。 */
export function putBashrc(d: MachineDisk): void {
  d.files[".bashrc"] = bashrc();
}
