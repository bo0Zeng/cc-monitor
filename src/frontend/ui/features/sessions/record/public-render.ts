// 渲染栈的公开面（照树排版 · 画公式 · 整篇装进去）：只主窗口的功能用（计划页），设置窗只引同一子块的 `public.ts`，不经这一份。只转出、不写逻辑。
export { refSlots } from "./md-view";
export { fetchDoc, hlPullOf, mountWhole } from "./render";
