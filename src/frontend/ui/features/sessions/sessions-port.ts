// sessions 交给别的功能的口：本功能已有的那几个件照口的形状摆出来。
import type { Machine } from "../../ipc/origin";
import type { SessionsPort } from "../../ui-feature";
import { NoTerminalWindow, openTerminal, sayNoTerminal } from "./terminals/terminal-open";

/** 开终端窗口跑那一行；这台开不了终端窗口 ⇒ 同起会话那一条（［设置］·［复制命令］）说过，答 `false`。 */
async function openTerminalSaying(origin: Machine, command: string): Promise<boolean> {
  try {
    await openTerminal(origin, command);
    return true;
  } catch (e) {
    if (!(e instanceof NoTerminalWindow)) throw e;
    sayNoTerminal(e);
    return false;
  }
}

// 每格在调用那一刻才取那个件（不在装口时取）。
export const SESSIONS_PORT: SessionsPort = { openTerminal: openTerminalSaying };
