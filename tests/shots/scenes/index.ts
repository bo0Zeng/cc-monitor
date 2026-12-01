/**
 * 场景清单：每张图一个场景（哪扇窗 · 多大 · 放进哪个目录 · 标题 · 一句「这是什么状态」· 世界 · 开页之后做什么）。
 */
import type { SceneCtx, World } from "../fake/types";
import { defaultWorld } from "../fake/world";
import { MAIN_SCENES } from "./main";
import { DPI_SCENES, FRONT_SCENES, PANEL_SCENES } from "./panels";
import { SETTINGS_SCENES } from "./settings";
import { HISTORY_SCENES } from "./history";
import { KIT_SCENES } from "./kit";
import { ACCT_SCENES } from "./acct";
import { DRAWER_SCENES } from "./drawer";
import { AGENT_SCENES } from "./agent";
import { FOLDALL_SCENES } from "./foldall";
import { PLAN_SCENES } from "./plan";
import { PERF_SCENES } from "../perf/scene";
import { TABGROUP_SCENES } from "./tabgroup";
import { BGWORK_SCENES } from "./bgwork";
import { ANSWER_SCENES } from "./answer";
import { READING_SCENES } from "./reading";
import { ROTATION_SCENES } from "./rotation";
import { LOGIN_SCENES } from "./login";
import { HIDDEN_SCENES } from "./hidden";
import { SWITCH_SCENES } from "./switch";
import { COMPOSE_SCENES } from "./compose";
import { SAID_EDIT_SCENES } from "./said-edit";
import { SCREENS_SCENES } from "./screens";
import { TRANSLATE_SCENES } from "./translate";

export interface Scene {
  id: string;
  /** 哪扇窗：主窗口 / 设置窗 / 查看窗。 */
  page: "index" | "settings" | "viewer" | "tests/shots/kit";
  /** 图集里的目录（按界面分）。 */
  dir: string;
  title: string;
  desc: string;
  width: number;
  height: number;
  world: () => World;
  /** 页地址上另加的参数（查看窗要 `viewer=<sid>`）。 */
  query?: string;
  /** 设备像素比（高 DPI 那几张给 1.5 / 2；不给 ⇒ 1）。 */
  scale?: number;
  /** 真画滚动条（截图台默认藏起滚动条，图才稳；要真鼠标按在滚动条上的那几张给 `true`）。 */
  scrollbars?: boolean;
  /** 装成哪个系统上的 cc-monitor（不给 ⇒ 按浏览器的 UA；↗ 那几张要 `windows`）。 */
  hostOs?: "windows" | "linux";
  /** 开页之前写进 localStorage 的（tab 栏宽、提示看过没有 …）；不给 ⇒ 用 [`DEFAULT_STORAGE`]。 */
  storage?: Record<string, string>;
  /** 截之前把真鼠标停在这个元素中央（CSS `:hover` 只有真鼠标才触发，页里派事件不算）；量排版也在停好之后。 */
  pointer?: string;
  /**
   * 截之前拿真鼠标按一下（CDP `Input.dispatchMouseEvent`；页里派的事件不算真按）：从 `from` 中央按下；
   * 给了 `to` ⇒ 一路移过去、松在 `to` 横向正中顶边往里 3px（落在它前头）；没给 ⇒ 原地松开（一次点）。
   * 给了 `held` ⇒ 按着时先跑它、等它落定再松开。松开之后调 `check`：回一句话 ⇒ 进问题表（这一张算没过）；回 `null` ⇒ 过。
   * 给了 `at` ⇒ 按下 · 拖到的点照它算（拿 `from` 的外接框；按在滚动条上那种，不在正中），`to` 不看。
   */
  mouse?: () => {
    from: HTMLElement;
    to?: HTMLElement;
    at?: (r: DOMRect) => { x0: number; y0: number; x1?: number; y1?: number };
    held?: () => Promise<void>;
    check: () => Promise<string | null>;
  };
  /** 开页之后：等界面画好、点开要截的那一块。返回即可截。 */
  act: (ctx: SceneCtx) => Promise<void>;
}

/** 默认：tab 栏放宽到能读出标题、命令面板的首次高亮已经看过。 */
export const DEFAULT_STORAGE: Record<string, string> = {
  "cc-monitor.tab-bar-w": "260",
  "cc-monitor.cmdk-hint.seen": "1",
};

/**
 * 场景归哪份文件（路径相对 `tests/shots/`，同门禁影响表 `gate-affected/map` 的截图组）：清单照这张表的先后排，
 * `run.mjs --from` 照它只截点名的那几份。判据：`from.vitest.ts`。
 */
export const SCENE_FILES: ReadonlyArray<readonly [string, Scene[]]> = [
  ["scenes/main.ts", MAIN_SCENES],
  ["scenes/said-edit.ts", SAID_EDIT_SCENES],
  ["scenes/screens.ts", SCREENS_SCENES],
  ["scenes/translate.ts", TRANSLATE_SCENES],
  ["scenes/panels.ts", [...PANEL_SCENES, ...FRONT_SCENES, ...DPI_SCENES]],
  ["scenes/history.ts", HISTORY_SCENES],
  ["scenes/settings.ts", SETTINGS_SCENES],
  ["scenes/kit.ts", KIT_SCENES],
  ["scenes/acct.ts", ACCT_SCENES],
  ["scenes/drawer.ts", DRAWER_SCENES],
  ["scenes/agent.ts", AGENT_SCENES],
  ["scenes/foldall.ts", FOLDALL_SCENES],
  ["scenes/tabgroup.ts", TABGROUP_SCENES],
  ["scenes/plan.ts", PLAN_SCENES],
  ["scenes/bgwork.ts", BGWORK_SCENES],
  ["scenes/answer.ts", ANSWER_SCENES],
  ["scenes/reading.ts", READING_SCENES],
  ["scenes/rotation.ts", ROTATION_SCENES],
  ["scenes/login.ts", LOGIN_SCENES],
  ["scenes/hidden.ts", HIDDEN_SCENES],
  ["scenes/switch.ts", SWITCH_SCENES],
  ["scenes/compose.ts", COMPOSE_SCENES],
];

export const SCENES: Scene[] = SCENE_FILES.flatMap(([, s]) => s);

/** 只要这几份文件里的场景（`null` ⇒ 全部；表里没有的文件名不出场景，谁点错了由 `run.mjs` 照 `from.mjs::unknownFiles` 说）。 */
export function scenesFrom(files: readonly string[] | null): Scene[] {
  return files === null ? SCENES : SCENE_FILES.filter(([f]) => files.includes(f)).flatMap(([, s]) => s);
}

export function sceneById(id: string): Scene {
  return (
    // 性能台架那几个不进清单（不截图），只按名字认。
    [...SCENES, ...PERF_SCENES].find((s) => s.id === id) ?? {
      id: "",
      page: "index",
      dir: "",
      title: "",
      desc: "",
      width: 1280,
      height: 800,
      world: defaultWorld,
      act: async () => {},
    }
  );
}
