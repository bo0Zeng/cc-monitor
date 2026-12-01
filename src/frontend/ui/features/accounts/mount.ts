// accounts 的 mount（主窗口接线），实体在 `acct-wiring.ts`（rotation 那一段在 `rotation/rot-wiring.ts`，由它一并调）。
import type { UiMount } from "../../ui-feature";
import { wireAccounts } from "./acct-wiring";

export const mount: UiMount = { name: "accounts", mount: wireAccounts };
