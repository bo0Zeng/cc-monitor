// plan 在设置窗里挂的：机器页「这台上的 cc-monitor」里 pb 路径那一行。
import type { UiSettings } from "../../ui-feature";
import { pbDirRow } from "./settings/pb-dir-row";

export const settings: UiSettings = { name: "plan", machineRows: [pbDirRow] };
