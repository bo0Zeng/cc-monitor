// 对别的功能的公开面（这一块里别的功能要用的件只经这一份引，`tests/frontend/ui/feature-edges.vitest.ts` 判）：只转出、不写逻辑，没人要的不转。
export { activityOf, isLive } from "./face-can";
export { placesOf } from "./session-hidden";
export type { TabPlace, TabPlaces } from "./session-hidden";
export { setPlace } from "./session-hidden-cmds";
export type { Tab } from "./tab-model";
// 插件挂上去的两个口：会话头的插件槽 · 卡上的格口（会话这一侧不认插件）。
export { onHeadTool } from "./session-head";
export { onProse, onRefs } from "./record/prose-cells";
export type { ProseSlot, RefsCell, Remount } from "./record/prose-cells";
