// 界面登记处（每扇窗都读的那一张，`UI_FEATURES`）：一行一功能，先后照后端登记处（`stream/inbound/registry/mod.rs` 的 `FEATURES`）。
// 栏顶清单与快捷键表照它拼。
import type { UiFeature } from "../ui-feature";
import { feature as accounts } from "./accounts";
import { feature as assets } from "./assets";
import { feature as bus } from "./bus";
import { feature as files } from "./files";
import { feature as machines } from "./machines";
import { feature as plan } from "./plan";
import { feature as screens } from "./screens";
import { feature as sessions } from "./sessions";
import { feature as translate } from "./translate";

export const UI_FEATURES: readonly UiFeature[] = [sessions, accounts, files, machines, bus, screens, plan, assets, translate];
