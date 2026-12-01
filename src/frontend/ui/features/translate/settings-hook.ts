/** translate 在设置窗里的那一样：每台「这台上的 cc-monitor」里一行「译成」（`lang-row.ts`）。 */
import type { UiSettings } from "../../ui-feature";
import { langRow } from "./lang-row";

export const settings: UiSettings = { name: "translate", machineRows: [langRow] };
