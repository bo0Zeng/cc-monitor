// translate 的 mount（主窗口接线），实体在 `translate-wiring.ts`。
import type { UiMount } from "../../ui-feature";
import { wireTranslate } from "./translate-wiring";

export const mount: UiMount = { name: "translate", mount: wireTranslate };
