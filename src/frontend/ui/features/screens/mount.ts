// screens 的 mount（主窗口接线），实体在 `screens-wiring.ts`。
import type { UiMount } from "../../ui-feature";
import { wireScreens } from "./screens-wiring";

export const mount: UiMount = { name: "screens", mount: wireScreens };
