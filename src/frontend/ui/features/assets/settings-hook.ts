// assets 在设置窗里挂的：顶层「扩展」页，实体在 `settings/ext-pages.ts`。
import type { UiSettings } from "../../ui-feature";
import { extPages } from "./settings/ext-pages";

export const settings: UiSettings = { name: "assets", pages: extPages };
