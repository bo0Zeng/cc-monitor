/**
 * 线上语气（`Tone`）⇒ 界面严重度只一张表（`kit/tone`）：机器问题行（`machine-dot::problemTone`）与拉窗底部条（`front-result`）都从它取。
 * 契约：`offline` 画离线的灰、不算出错；`fail` 才是出错。
 */
import { describe, expect, it, vi } from "vitest";
import { TONE_LEVEL, toastLevel, toneLevel } from "../../../../src/frontend/ui/kit/tone";
import { problemTone } from "../../../../src/frontend/ui/machine-dot";
import type { Tone } from "../../../../src/frontend/ui/generated/Tone";

const toasts: { opts: { level?: string } }[] = [];
vi.mock("../../../../src/frontend/ui/kit/toast", () => ({
  toast: (_t: string, _d: string, opts: { level?: string }) => {
    toasts.push({ opts });
    return () => {};
  },
  failToast: () => {},
}));

const { showFrontTold } = await import("../../../../src/frontend/ui/front-result");

const ALL: Tone[] = ["plain", "fail", "now", "need", "warn", "busy", "offline"];

describe("kit/tone：语气一张表", () => {
  it("★ 表恰好盖全七档；offline 单列一档（不是出错、不与常规同档）；fail 是出错", () => {
    expect(Object.keys(TONE_LEVEL).sort()).toEqual([...ALL].sort());
    expect(toneLevel("offline")).toBe("offline");
    expect(toneLevel("offline")).not.toBe(toneLevel("plain"));
    expect(toneLevel("fail")).toBe("error");
    expect(ALL.filter((t) => toneLevel(t) === "error")).toEqual(["fail"]);
  });

  it("★ 机器问题行照这一张：offline 不是出错；plain · offline 落成待办那一样", () => {
    expect(problemTone("offline")).not.toBe("error");
    expect(problemTone("offline")).toBe("warn");
    expect(problemTone("plain")).toBe("warn");
    expect(problemTone("fail")).toBe("error");
    expect(problemTone("now")).toBe("busy");
  });

  it("★ 底部条的级别照这一张：offline · plain 是 info，fail 是 error，与问题行同出一表", () => {
    for (const t of ALL) {
      toasts.length = 0;
      showFrontTold({ kind: "said", title: `t-${t}`, body: "", tone: t, acts: [] }, { x: 0, y: 0 }, () => {}, () => {});
      expect(toasts[0]?.opts.level, t).toBe(toastLevel(t));
    }
    expect(toastLevel("offline")).toBe("info");
    expect(toastLevel("fail")).toBe("error");
    expect(ALL.filter((t) => toastLevel(t) === "error")).toEqual(ALL.filter((t) => problemTone(t) === "error"));
  });
});
