// bus 的 mount（主窗口接线），实体在 `bus-wiring.ts`。
import type { UiMount } from "../../ui-feature";
import { wireBus } from "./bus-wiring";

export const mount: UiMount = { name: "bus", mount: wireBus };
