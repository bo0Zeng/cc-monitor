// 界面登记处（只主窗口读的那一张）：一行一功能的主窗口接线（主区那个功能登 body，先建），先后同 `features/index.ts`。
import type { UiMount } from "../ui-feature";
import { mount as accounts } from "./accounts/mount";
import { mount as bus } from "./bus/mount";
import { mount as machines } from "./machines/mount";
import { mount as plan } from "./plan/mount";
import { mount as screens } from "./screens/mount";
import { mount as sessions } from "./sessions/mount";
import { mount as translate } from "./translate/mount";

export const MOUNTS: readonly UiMount[] = [sessions, accounts, machines, bus, screens, plan, translate];
