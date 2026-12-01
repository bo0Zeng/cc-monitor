/**
 * **功能之间的口装在哪**：各扇窗起步时把 `PORTS`（`features/ports.ts`）交给 [`installPorts`]，用口的那一处经
 * [`accountsPort`] · [`sessionsPort`] · [`filesPort`] 取。sessions 与 accounts 之间不互相 import、别的功能不点 files，要对方的都经这里（形状见 `ui-feature.ts`）。
 * 每样口恰一个功能交；这扇窗没装就取 ⇒ 抛（我们自己的接线错，不静默降级）。
 */
import type { AccountsPort, FilesPort, SessionsPort, UiPorts } from "./ui-feature";

let accounts: AccountsPort | null = null;
let sessions: SessionsPort | null = null;
let files: FilesPort | null = null;

/** 只认恰一个功能交的那一样。 */
function one<K extends "accounts" | "sessions" | "files">(list: readonly UiPorts[], key: K): NonNullable<UiPorts[K]> {
  const got = list.filter((p) => p[key] !== undefined);
  if (got.length !== 1) throw new Error(`${key} port needs exactly one feature, got ${got.map((p) => p.name).join(",") || "none"}`);
  return got[0][key]!;
}

/** 这扇窗起步时装上（再装一次 ⇒ 整份换掉）。 */
export function installPorts(list: readonly UiPorts[]): void {
  accounts = one(list, "accounts");
  sessions = one(list, "sessions");
  files = one(list, "files");
}

export function accountsPort(): AccountsPort {
  if (accounts === null) throw new Error("accounts port not installed in this window");
  return accounts;
}

export function sessionsPort(): SessionsPort {
  if (sessions === null) throw new Error("sessions port not installed in this window");
  return sessions;
}

export function filesPort(): FilesPort {
  if (files === null) throw new Error("files port not installed in this window");
  return files;
}
