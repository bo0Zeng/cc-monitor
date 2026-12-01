/**
 * 截图工具的清单页：把场景清单（不含世界与动作）交给 `run.mjs` / WebKit 那一路。
 * 页地址带 `from=<文件>,<文件>` ⇒ 只列这几份场景文件里的（`run.mjs --from`；不带 ⇒ 全部）。
 */
import { scenesFrom } from "./scenes";

declare global {
  interface Window {
    __shotsManifest?: { id: string; page: string; query: string; dir: string; title: string; desc: string; width: number; height: number; scale?: number; scrollbars?: boolean }[];
  }
}

const from = new URLSearchParams(location.search).get("from");
window.__shotsManifest = scenesFrom(from === null ? null : from.split(",").filter(Boolean)).map(({ id, page, query, dir, title, desc, width, height, scale, scrollbars }) => ({ id, page, query: query ?? "", dir, title, desc, width, height, scale, scrollbars }));
