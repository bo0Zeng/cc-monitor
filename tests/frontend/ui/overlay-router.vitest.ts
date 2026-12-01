/**
 * 〔「一个 store，一个 router」〕overlay 视图（历史 / 网格 / 收件箱 / 驾驶舱）的路由。
 * 守的要求：「overlay 视图的路由（历史 / 全景 / 网格 / 收件箱）还在 `main.ts`」⇒ 收进 router。
 *
 * ① 两个动作的语义（期望手写）：toggle 开着关 / 关着开 · open 只开不关；
 * ② `main.ts` 生产段零处自己判 `isVisible(`（带正控），登记的名字 == 那三个（两向）。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { OverlayRouter, type OverlayView } from "../../../src/frontend/ui/overlay-router";
import { filePaths } from "../../test-support/production-sources.ts";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { stripComments } from "../../test-support/strip-comments.ts";

function fake(): OverlayView & { log: string[]; shown: boolean } {
  const v = {
    log: [] as string[],
    shown: false,
    isVisible: () => v.shown,
    open: () => {
      v.log.push("open");
      v.shown = true;
    },
    close: () => {
      v.log.push("close");
      v.shown = false;
    },
  };
  return v;
}

describe("〔GAP1〕overlay 路由", () => {
  it("★ toggle 开着关、关着开；open 只开不关", () => {
    const r = new OverlayRouter();
    const h = fake();
    r.register("history", h);
    r.toggle("history");
    r.toggle("history");
    r.open("history");
    r.open("history");
    expect(h.log).toEqual(["open", "close", "open"]);
    expect(() => r.register("history", fake())).toThrow();
    expect(() => r.toggle("grid")).toThrow();
  });

  it("★ main.ts 与各功能的 mount 零处自己判 overlay 开没开；登记的恰是那几个", () => {
    // 登记 overlay 的：main.ts，与登记处的功能 mount 的实体（`features/**/*-wiring.ts`）。
    const files = ["src/frontend/ui/main.ts", ...filePaths("src/frontend/ui/features", { ext: "-wiring.ts" })];
    const code = files.map((f) => stripComments(readFileSync(resolve(REPO_ROOT, f), "utf8"), "ts")).join("\n");
    const judged = (src: string): number => (src.match(/\.isVisible\(/g) ?? []).length;
    expect(judged(code), "又自己判 overlay 开没开了 —— 走 overlays.toggle / open").toBe(0);
    expect(judged(`${code}\nif (historyView.isVisible()) x();`), "正控：量具认得出").toBe(1);
    const names = [...code.matchAll(/overlays\.register\("([^"]+)"/g)].map((m) => m[1]).sort();
    expect(names).toEqual(["cc-bus", "grid", "history", "plan", "screens", "terminals"]);
  });
});
