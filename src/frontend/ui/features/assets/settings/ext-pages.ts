/**
 * assets 在设置窗里的整页：顶层「扩展」（跨机器的 skill / MCP，一张表 ＋ 一个抽屉，实体在 `ext-section.ts`）。
 * 每次切到它都重读一趟（「新」按上一次来看算）；构造零 I/O。目的地 `page: ext` 归它。
 */
import { copyText } from "../../../copy-table";
import type { SettingsTarget } from "../../../open-settings";
import type { SettingsPages, SettingsPagesHost } from "../../../ui-feature";
import { ExtSection } from "./ext-section";

/** 「扩展」页的 id（目的地的 `page` 用同一个）。 */
const EXT_PAGE = "ext";

export function extPages(host: SettingsPagesHost): SettingsPages {
  let section: ExtSection | undefined; // 构造失败 ⇒ 留 `undefined`（那一块由 `safeBlock` 画兜底）
  const page = document.createElement("div");
  page.appendChild(
    host.safeBlock(
      copyText("settingsPanel.nav.ext"),
      () => {
        section = new ExtSection();
        return section.element;
      },
      { untitled: true },
    ),
  );
  host.router.addRoute({ id: EXT_PAGE, title: copyText("settingsPanel.nav.ext"), element: page, icon: "plug" });
  host.router.onNavigate((id) => {
    if (id === EXT_PAGE) section?.loadNow();
  });
  return {
    open: () => {},
    pageOf: (t: SettingsTarget) => (t.page === EXT_PAGE ? EXT_PAGE : null),
    land: () => null,
  };
}
