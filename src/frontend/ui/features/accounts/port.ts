// accounts 交给别的功能的口，实体在 `accounts-port.ts`。
import type { UiPorts } from "../../ui-feature";
import { ACCOUNTS_PORT } from "./accounts-port";

export const port: UiPorts = { name: "accounts", accounts: ACCOUNTS_PORT };
