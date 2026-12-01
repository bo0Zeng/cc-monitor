/**
 * 屏幕那一格：名单按台分组 · 画面 · 接手 · 别处接手 · 一台读不出。
 * 名单由场景答（`screen-list`）；画面由假壳的 `screen-view` 流接到页里的假 RFB 服务（`fake/rfb.ts`），不连真屏。
 */
import type { Scene } from "./index";
import type { World } from "../fake/types";
import { Refuse } from "../fake/types";
import { defaultWorld, LOCAL } from "../fake/world";
import { byText, click, mainReady, sleep, waitFor } from "./helpers";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { ScreenRow } from "../../../src/frontend/ui/generated/screens/ScreenRow";

/** 一块屏那一行（尺寸那一句照后端写法）。 */
const row = (screen: string, held = false, owner = "7ab10001-0000-4000-8000-000000000001"): ScreenRow => ({
  screen,
  display: 900,
  width: 960,
  height: 600,
  size: "960×600",
  owner,
  held,
  openedMs: Date.parse("2026-11-20T08:00:00Z"),
});

/** 各台答什么：一份名单 · 或那台没答（那一句）。 */
type Answer = ScreenRow[] | Refuse;

function screensWorld(answers: Record<string, Answer>): () => World {
  return () => {
    const w = defaultWorld();
    w.ops = {
      ...w.ops,
      "screen-list": (origin) => {
        const a = answers[origin] ?? [];
        if (a instanceof Refuse) throw a;
        return { screens: a };
      },
    };
    return w;
  };
}

/** 缺省世界那几个标签页（同 `main.ts`）。 */
const ALL_TABS = 7;

const EMPTY = screensWorld({});
const ONE = screensWorld({ [LOCAL]: [row("browser-qa")], devbox: [row("android"), row("scratch", false, "")] });
const HELD = screensWorld({ [LOCAL]: [row("browser-qa")], devbox: [row("android", true)] });
const DOWN = screensWorld({ [LOCAL]: [row("browser-qa")], "gpu-01": new Refuse("offline", copyText("detail.value.notConnected")) });

/** 开「屏幕」那一格（栏顶 ⋯ 里那一项）。 */
async function openScreens(): Promise<void> {
  await mainReady(ALL_TABS);
  await click(".head-more-trigger");
  await click(await byText("[role^=menuitem]", copyText("main.cmd.openScreens")));
  await waitFor("[data-list]");
  await sleep(400);
}

async function pick(name: string): Promise<void> {
  await click(`[data-screen="${name}"]`);
  await waitFor("canvas");
  await sleep(800);
}

function sc(id: string, title: string, desc: string, world: () => World, act: Scene["act"]): Scene {
  return { id, page: "index", dir: "屏幕", title, desc, width: 1280, height: 800, world, act };
}

export const SCREENS_SCENES: Scene[] = [
  sc("screens-00-none", "无屏", "每台一组都写「无开着的屏」，右边「选择屏查看」", EMPTY, openScreens),
  sc("screens-01-view", "一块屏在看", "本机 browser-qa：画面是假 RFB 服务那张桌面，状态行「在看 · 输入不送到屏上」", ONE, async () => {
    await openScreens();
    await pick("browser-qa");
  }),
  sc("screens-02-held", "人接手中", "按了［接手］：带 hold 重开那条流，行上「接手中」、按钮换成［交回］、画面描一圈强调色", ONE, async () => {
    await openScreens();
    await pick("browser-qa");
    await click("[data-take]");
    await sleep(800);
  }),
  sc("screens-03-elsewhere", "别处接手中", "devbox 的 android 有别处持有：行上「别处接手中」、［接手］置灰、状态行「别处正接手 · 只能看」", HELD, async () => {
    await openScreens();
    await pick("android");
  }),
  sc("screens-04-down", "一台读不出", "gpu-01 没答：那一组写那台那一句，别的台照画", DOWN, openScreens),
];
