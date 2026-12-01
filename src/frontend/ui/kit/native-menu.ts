/**
 * **右键菜单的总口**（四个窗口都由 `entry-common.ts` 装）：浏览器自带那一份只在这一处管。
 *
 * - 落在可编辑的地方（文本类输入框 · 多行框 · contenteditable）⇒ 放行自带那一份：剪切 · 复制 · 粘贴照用。
 * - 别处有选中的文字 ⇒ 拦下自带那一份（它还带「打印」「复制指向突出显示的链接」），在点下的地方出 app 自己的菜单（`menu.ts`）：
 *   复制（经 `../clipboard.ts`，壳回真成败；写不进 ⇒ 报「复制失败」）· 全选（选中那一段所在的、最近一层自己滚动的框；没有 ⇒ 整页）。
 * - 其余一律拦：不露返回 · 刷新 · 另存为 · 打印这类网页那一套。
 *
 * 界面自己有菜单的那几处（栏顶 · 标签页 · 会话头 · 历史行）自己 `preventDefault` 接走，与这里不打架。壳不关原生菜单（关了输入框里的那一份也没了）。
 * 判据：`tests/frontend/ui/kit/native-menu.vitest.ts`。
 */
import { copyText } from "../copy-table";
import { writeClipboard } from "../clipboard";
import { openMenu } from "./menu";
import { failToast } from "./toast";

/** 不是文本的那几种 `<input>`（勾选 · 按钮 · 滑条 …）：右键没有可剪切 · 粘贴的。 */
const NOT_TEXT = new Set(["checkbox", "radio", "button", "submit", "reset", "range", "color", "file", "image", "hidden"]);

/** 右键落在这里时该不该放行自带那一份。 */
function editable(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  if (target instanceof HTMLTextAreaElement) return true;
  if (target instanceof HTMLInputElement) return !NOT_TEXT.has(target.type);
  // 可编辑与否随最近那一层写了 contenteditable 的祖先（写 false 的那一层截断）。
  const host = target.closest("[contenteditable]");
  return host !== null && host.getAttribute("contenteditable") !== "false";
}

/** 「全选」选哪一框：选区起点往上最近一层自己滚动的（消息流 · 对话框正文）；没有 ⇒ 整页。 */
function scrollBoxOf(doc: Document, from: Node | null): Element {
  for (let el = from instanceof Element ? from : (from?.parentElement ?? null); el !== null && el !== doc.body; el = el.parentElement) {
    const y = getComputedStyle(el).overflowY;
    if (y === "auto" || y === "scroll") return el;
  }
  return doc.body;
}

export function installNativeMenuGuard(doc: Document): void {
  doc.addEventListener("contextmenu", (e) => {
    if (e.defaultPrevented || editable(e.target)) return;
    e.preventDefault();
    const sel = doc.getSelection();
    const text = sel === null || sel.isCollapsed ? "" : sel.toString();
    if (sel === null || text === "") return;
    const box = scrollBoxOf(doc, sel.anchorNode);
    openMenu({ x: e.clientX, y: e.clientY }, [
      {
        label: copyText("render.codeBlock.copy"),
        icon: "copy",
        onClick: () => void writeClipboard(text).catch((err: unknown) => failToast(copyText("detail.act.failed"), err, { level: "error" })),
      },
      { label: copyText("mobFiles.menu.selectAll"),onClick: () => sel.selectAllChildren(box) },
    ]);
  });
}
