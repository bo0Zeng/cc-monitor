// 界面登记处（只设置面板读的那一张）：一行一功能，先后同 `features/index.ts`。
import type { UiSettings } from "../ui-feature";
import { settings as accounts } from "./accounts/settings-hook";
import { settings as assets } from "./assets/settings-hook";
import { settings as machines } from "./machines/settings-hook";
import { settings as plan } from "./plan/settings-hook";
import { settings as sessions } from "./sessions/settings-hook";
import { settings as translate } from "./translate/settings-hook";

export const SETTINGS_HOOKS: readonly UiSettings[] = [sessions, accounts, machines, plan, assets, translate];
