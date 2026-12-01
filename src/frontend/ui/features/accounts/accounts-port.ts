// accounts 交给别的功能的口：本功能已有的那几个件照口的形状摆出来，不另写逻辑。
// 每格在调用那一刻才取那个件（不在装口时取）：装口那一刻不碰这几个模块的导出。
import type { AccountsPort } from "../../ui-feature";
import { fetchAccountsOf } from "./account-reads";
import { openLoginDrawer } from "./login-drawer";
import { readStrategies } from "./rotation/rot-reads";

export const ACCOUNTS_PORT: AccountsPort = {
  accountsOf: (origin, agent) => fetchAccountsOf(origin, agent),
  openLoginDrawer: (spec) => openLoginDrawer(spec),
  strategies: (origin) => readStrategies(origin),
};
