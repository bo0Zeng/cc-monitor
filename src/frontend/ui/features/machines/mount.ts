// machines 的 mount（主窗口接线），实体在 `machines-wiring.ts`。
import type { UiMount } from "../../ui-feature";
import { wireMachines } from "./machines-wiring";

export const mount: UiMount = { name: "machines", mount: wireMachines };
