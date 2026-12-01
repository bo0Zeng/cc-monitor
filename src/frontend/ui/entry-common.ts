/**
 * 四个入口共用的那一小撮。
 *
 * | html | 入口模块 | 装什么 |
 * |---|---|---|
 * | `index.html` | `entry-main.ts` | 主窗口（`main.ts` 全套） |
 * | `settings.html` | `entry-settings.ts` | 只含设置面板 ＋ 主题 ＋ 键位 |
 * | `viewer.html` | `entry-viewer.ts` | 只含 tab 管理 ＋ 渲染栈 |
 * | `terminal.html` | `entry-terminal.ts` | 只含终端面部件 |
 *
 * 🔴 **本文件会进四个窗口的模块图** ⇒ 它只许 import 四个窗口都该有的东西。
 * 今天六个：`ipc/commands.ts`（外链经壳命令 `os_open` 走系统浏览器）· `css-marks.ts`（CSS 里的符号从文案表来，文案表本来就在每个窗口里）·
 * `kit/tooltip.ts`（元素上的 `title` 改走 kit 的悬停提示；kit 本来就在每个窗口里）· `features/machines/settings/host-os.ts`（根元素标系统，纯函数，零依赖）·
 * `kit/status-dot.ts`（窗口不在前台时运行中的点不呼吸；kit 本来就在每个窗口里）· `kit/native-menu.ts`（浏览器自带右键菜单只放行输入框与选中文字）。代码块「复制」那半只有带渲染栈的窗
 * （主窗 · viewer）要，住 `entry-render-common.ts`（单独终端窗也装它、只用外链那一半）。往这里加一个 import，
 * 就是往设置窗里塞一个模块 —— `tests/frontend/ui/entry-graphs.vitest.ts` 对构建产物的模块图做零命中断言，
 * 塞进高亮 / 数学排版 / tab 管理会当场红。
 */
import { commands } from "./ipc/commands";
import { installCssMarks } from "./css-marks";
import { adoptNativeTitles } from "./kit/tooltip";
import { markHostOs } from "./features/machines/settings/host-os";
import { installDotRest } from "./kit/status-dot";
import { installNativeMenuGuard } from "./kit/native-menu";

// CSS 伪元素里的符号从文案表来（`css-marks.ts`）：模块一求值就装上，每个窗口都一样。
installCssMarks();

// 元素上的 `title` 一律走 kit 的悬停提示（系统画的那种不跟主题，WebKitGTK 上是黑底白字）：每个窗口都一样。
adoptNativeTitles();

// 根元素标出跑在哪个系统上：只能按平台分的那几条样式据它分（今天一条：Linux 上等宽字体用通用名）。
markHostOs(document.documentElement);

// 窗口不在前台（失焦 / 看不见）时运行中的点不呼吸（颜色照旧）：呼吸每一帧都要重画，开着不看也一直在耗 CPU。每个窗口都一样。
installDotRest();

// 浏览器自带右键菜单：输入框里 · 选中了文字照放（剪切 · 复制 · 粘贴），别处不露返回 · 刷新 · 打印。四个窗口都一样。
installNativeMenuGuard(document);

// 全局错误捕获 —— 渲染到 status-bar 便于无 devtools 也能诊断。
// ⚠ 设置窗没有 `#status-bar`（`settings.html` 只有一个空 body），那边只进 console。
window.addEventListener("error", (e) => {
  // Batch13-F38:c-v 材料化→RO→snap 链路使这条**良性**浏览器提示变频繁
  // (RO 回调引发布局变化,浏览器推迟到下帧,无功能影响)——不上状态栏不进 console
  if (e.message.includes("ResizeObserver loop")) return;
  const bar = document.getElementById("status-bar");
  if (bar) bar.textContent = `ERR: ${e.message} @ ${e.filename}:${e.lineno}`;
  console.error("global error:", e.error ?? e.message);
});
window.addEventListener("unhandledrejection", (e) => {
  const bar = document.getElementById("status-bar");
  if (bar) bar.textContent = `REJ: ${e.reason}`;
  console.error("unhandled rejection:", e.reason);
});

/**
 * 外链的全局 click 代理。每个窗口都装（设置窗里也有外链）。
 * - 外链（render.ts 标 data-external）：preventDefault + 壳命令 `os_open` 走系统浏览器，
 *   避免 WebView2 把 UI 替换成外站。capture 阶段顶层接管防被卡片 handler 抢先。
 */
export function installExternalLinkDelegation(): void {
  document.addEventListener(
    "click",
    (e) => {
      const a = (e.target as HTMLElement | null)?.closest?.(
        "a[data-external]",
      ) as HTMLAnchorElement | null;
      if (!a) return;
      const href = a.getAttribute("href") ?? "";
      if (!href) return;
      e.preventDefault();
      void commands.os_open({ kind: "url", url: href }).catch((err: unknown) => {
        console.warn("[external link] os_open failed:", href, err);
      });
    },
    true,
  );
}
