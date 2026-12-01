/**
 * 线上语气（`Tone`，后端写好的那一档）⇒ 界面严重度：全界面只这一张表。
 * 契约（`cells::Tone`）：`offline` 画离线的灰、与常规不同色、也不算出错；只有 `fail` 是出错。
 * 用它的地方只做投影（问题行三种样子 · 底部条四个级别），不另写一张语气表。
 */
import type { Tone } from "../generated/Tone";
import type { ToastLevel } from "./toast";

/** 严重度：出错 · 该留意 · 正在做 · 常规 · 离线（灰，单列）。 */
export type ToneLevel = "error" | "warn" | "busy" | "info" | "offline";

/** 那一张表（导出给判据核它盖全七档）。 */
export const TONE_LEVEL: Readonly<Record<Tone, ToneLevel>> = {
  plain: "info",
  fail: "error",
  now: "busy",
  busy: "busy",
  need: "warn",
  warn: "warn",
  offline: "offline",
};

/** 那一档语气的严重度。 */
export function toneLevel(t: Tone): ToneLevel {
  return TONE_LEVEL[t];
}

/** 底部条（toast）的级别：toast 没有正在做 · 离线两种样子 ⇒ 落成 info。 */
export function toastLevel(t: Tone): ToastLevel {
  const l = toneLevel(t);
  return l === "error" || l === "warn" ? l : "info";
}
