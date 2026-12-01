// 界面登记处（功能之间的口那一张）：一行一个交口的功能，先后同 `features/index.ts`。主窗 · 设置窗 · 查看窗起步时交给 `installPorts`。
import type { UiPorts } from "../ui-feature";
import { port as accounts } from "./accounts/port";
import { port as files } from "./files/port";
import { port as sessions } from "./sessions/port";

export const PORTS: readonly UiPorts[] = [sessions, accounts, files];
