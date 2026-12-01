/**
 * **界面公共表**（界面那一层的公共件逐份清单）：`src/frontend/ui/` 根上不在功能文件夹里的每一份都是公共的 —— 判法：删掉任何一个功能它都还要在。
 * 整目录是公共的登目录，余下的逐份登，各带理由。表与盘上两向相等在 `tests/frontend/ui/features-folders.vitest.ts` 判；
 * 文案判据（`tests/copy/copy-table.vitest.ts` ③）经 [`isUiPublic`] 认「取文的是公共件」。
 */


/** 整目录都是公共的那几个（目录名 → 为什么）。 */
export const COMMON_DIRS: Readonly<Record<string, string>> = {
  kit: "组件库：对话框 · 菜单 · 按钮 · toast 只一个家",
  ipc: "通道：调用 · 解码 · 写 · 机器名",
  keybindings: "快捷键的分派器与编辑器",
  styles: "全局样式层",
};

/** 根上（与 `settings/` · `views/` 里）逐份登的公共件（相对 `src/frontend/ui/` → 为什么）。 */
export const COMMON_FILES: Readonly<Record<string, string>> = {
  "account-color.ts": "号色与账号头像（照公共 store 里那台账号库那一行画；会话 · 账号 · 扩展都画）",
  "agent-profile.ts": "agent 的画像（哪一家 · 认得的模型 · 叫法；agents 按家分，与后端同）",
  "app-store.ts": "主窗口那一个 store",
  "backend-errors.ts": "壳推来的出错 ⇒ toast",
  "behavior-toggle.ts": "行为开关的快捷键翻法",
  "behavior.ts": "行为类设置的桥接（config）",
  "changed-stream.ts": "「那台某样东西变了」那一种流",
  "clipboard.ts": "剪贴板只一个口",
  "config.ts": "config.json 的读写",
  "control-said.ts": "直接说控制类帧命令的那一薄层",
  "copy-fill.ts": "文案表一条变成一句",
  "copy-table.ts": "文案表的取文口",
  "css-marks.ts": "CSS 伪元素要的符号",
  "duration-format.ts": "时长与距今的读口",
  "e2e-probe.ts": "只在 DEV 的 E2E 探针",
  "entry-common.ts": "几个窗口入口共用的起步",
  "entry-main.ts": "主窗口入口",
  "entry-render-common.ts": "带渲染栈的入口共用的那一截",
  "entry-settings.ts": "设置窗入口",
  "entry-terminal.ts": "终端窗入口",
  "entry-viewer.ts": "查看器窗入口",
  "events.ts": "主窗口的事件订阅与批量调度",
  "feature-ports.ts": "功能之间的口装在哪（各窗起步时装、用的那一处取）",
  "format.ts": "排版小件",
  "front-result.ts": "一次性结局那一条（全产品一种样子）",
  "global-dests.ts": "栏顶那一排能放的入口",
  "local-backend-face.ts": "本机后端没起来那一格",
  "local-storage.ts": "本地存储只一个口",
  "machine-context.ts": "「在哪台机器上」（本机也只是一台）",
  "machine-dot.ts": "机器的状态点",
  "machine-feed.ts": "各台的名单流",
  "machine-prefs.ts": "那台的偏好读写",
  "machine-strip.ts": "栏底机器条",
  "main-drawer.ts": "主窗口底部抽屉的框",
  "main-empty.ts": "主窗口一个会话都没有时那一块",
  "main.ts": "主窗口装配",
  "open-settings.ts": "打开设置窗",
  "overlay-router.ts": "overlay 视图的路由",
  "paths.ts": "Claude 数据目录那一格（会话 · 资产都住那里）",
  "resync.ts": "手动对齐",
  "reveal-in-folder.ts": "在文件夹中显示",
  "settings-dest.ts": "设置窗的目的地",
  "status-messages.module.css": "状态栏「消息」那一枚的样式",
  "status-messages.module.d.css.ts": "同上的类型",
  "status-messages.ts": "状态栏「消息」那一枚",
  "styles.css": "全局样式",
  "tab-bar-fold.ts": "标签栏框架：折",
  "tab-bar-width.ts": "标签栏框架：宽",
  "theme.ts": "主题层",
  "ui-feature.ts": "界面登记处的形状（`UiFeature` · `UiSettings` · `UiMount` · `UiPorts` · `AppHost`）",
  "vite-env.d.ts": "Vite 的类型",
  "window-events.ts": "窗口之间的几件事",
  "yield-to-main.ts": "让出主线程一跳",
  "zoom.ts": "主窗口缩放",
  "settings/cc-row.ts": "设置窗骨架：「这台上的 cc-monitor」一行",
  "settings/cfg-row.ts": "设置窗骨架：一行设置",
  "settings/claude-dir-check.ts": "Claude 数据目录存之前问一次（跟 `paths.ts` 一样是公共）",
  "settings/config-page.ts": "设置窗骨架：设置页",
  "settings/diagnostics-section.ts": "日志页：诊断信息 · 日志（不属于哪个功能）",
  "settings/events.ts": "设置窗的事件",
  "settings/features-page.ts": "「插件」页：各台各可选插件的开关（插件清单本身不属于哪个插件）",
  "settings/index.ts": "设置窗的出口",
  "settings/info-icon.ts": "设置窗骨架：说明图标",
  "settings/panel.ts": "设置窗的路由与装配",
  "settings/restart-notice.ts": "「重启才生效」的常驻条（Claude 目录 · 日志页这些公共块供货）",
  "settings/restart-now.ts": "［现在重启］整个 cc-monitor（不属于哪个功能）",
  "settings/router.ts": "设置窗的路由",
  "settings/skeleton.ts": "设置窗骨架",
  "settings/unknown-keys-notice.ts": "config 里认不出的键",
  "views/command-bar.module.css": "命令面板的样式",
  "views/command-bar.module.d.css.ts": "同上的类型",
  "views/command-bar.ts": "命令面板（Ctrl+K）",
  "views/keys-overview.module.css": "快捷键一览的样式",
  "views/keys-overview.module.d.css.ts": "同上的类型",
  "views/keys-overview.ts": "列出全部快捷键的那一页",
};

/** 界面里不算「根上的件」的两个：功能文件夹本身，生成物（另有判据）。 */
export const NOT_ROOT = ["features/", "generated/"];

/** 一份界面文件（相对 `src/frontend/ui/`）在公共表里是哪一条：整目录的认目录，余下的认自己。 */
export function commonKey(rel: string): string {
  const top = rel.split("/")[0];
  return top in COMMON_DIRS ? `${top}/` : rel;
}

const UI = "src/frontend/ui/";

/** 一份仓里的文件（相对仓根，可以带 `:行号`）是不是界面公共表里登的公共件。 */
export function isUiPublic(file: string): boolean {
  const path = file.replace(/:\d+$/, "");
  if (!path.startsWith(UI)) return false;
  const rel = path.slice(UI.length);
  if (NOT_ROOT.some((p) => rel.startsWith(p))) return false;
  const key = commonKey(rel);
  return key.endsWith("/") ? key.slice(0, -1) in COMMON_DIRS : key in COMMON_FILES;
}
