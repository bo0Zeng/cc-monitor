// machines 在设置窗里挂的：「机器」（＋ 各台）·「文件与数据」两页，实体在 `settings/machines-pages.ts`；
// 「重启那台后端」那一口（「插件」页的［立即重启］用，与机器页［重启］同一条路）。
import type { UiSettings } from "../../ui-feature";
import { machinesPages } from "./settings/machines-pages";
import { restartBackend } from "./settings/backend-section";

export const settings: UiSettings = { name: "machines", pages: machinesPages, restartBackend };
