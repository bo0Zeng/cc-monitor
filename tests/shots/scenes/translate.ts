/**
 * 翻译插件那一格：会话头一颗「译」· 卡上译文 · 段尾「看原文 / 看译文」。
 * `translate-*` 那几条由场景答（`world.ops`）：开 ⇒ 那台说开着；要译文 ⇒ 问到的每一段都回一份摆好的译文（夹具只造结构，正文是中性的占位话）。
 */
import type { Scene } from "./index";
import type { World } from "../fake/types";
import { Convo } from "../fake/records";
import { defaultWorld, LOCAL, session } from "../fake/world";
import { click, mainReady, sleep, waitFor } from "./helpers";
import { copyText } from "../../../src/frontend/ui/copy-table";

const SID = "7a7a0001-0000-4000-8000-000000000001";

/** 一条会话：人说一句，agent 用英文答两段。 */
function translateWorld(): World {
  const w = defaultWorld();
  const c = new Convo(SID, "/home/user/work/orders", new Date(Date.now() - 3600_000).toISOString());
  c.title("Retry for the order service");
  c.user("Add retries to the order client.");
  c.say("I looked at the order client first.\n\nThe retry count is read from the config, and the backoff doubles each time.", 20_000);
  w.sessions = [session(400, LOCAL, "/home/user/work/orders", c, { sid: SID, activity: "idle" })];
  let on = false;
  w.ops = {
    ...w.ops,
    "translate-set": (_o, req) => {
      on = req.on === true;
      return { on, lang: "zh", cells: [] };
    },
    "translate-want": (_o, req) => ({
      on,
      lang: "zh",
      cells: on
        ? (req.units as { id: string; at: unknown }[]).map((u) => ({
            id: u.id,
            at: u.at,
            state: { t: "ready", alt: { t: "prose", blocks: [{ t: "p", k: ["先看了订单客户端。"] }, { t: "p", k: ["重试次数从配置里读，退避每次翻倍。"] }] } },
          }))
        : [],
    }),
    "translate-lang-read": () => ({ lang: "zh", choices: [{ lang: "zh", label: copyText("beTranslate.lang.zh") }, { lang: "en", label: copyText("beTranslate.lang.en") }] }),
  };
  return w;
}

/** 开那条会话、按「译」，等卡上换成译文。 */
async function turnOn(): Promise<void> {
  await mainReady(1);
  await sleep(600);
  await click("[data-head=translate]");
  await waitFor(".block-text .block-body-show-full, .block-text button");
  await sleep(800);
}

function tr(id: string, title: string, desc: string, act: Scene["act"]): Scene {
  return { id, page: "index", dir: "翻译", title, desc, width: 1280, height: 800, world: translateWorld, act };
}

export const TRANSLATE_SCENES: Scene[] = [
  tr("translate-00-off", "没开「译」", "会话头一颗「译」没按下；卡上照原文、没有段尾", async () => {
    await mainReady(1);
    await sleep(800);
  }),
  tr("translate-01-on", "开着「译」", "按下「译」：会话头那颗「译」带按下的底色；卡上两段换成中文，段尾一颗「看原文」", turnOn),
  tr("translate-02-original", "切回原文", "点「看原文」：这一块换回英文原文，按钮变「看译文」", async () => {
    await turnOn();
    const b = [...document.querySelectorAll<HTMLButtonElement>(".block-text button")].find((x) => x.textContent === copyText("translate.cell.original"));
    if (!b) throw new Error("没有「看原文」那一颗");
    b.click();
    await sleep(600);
  }),
];
