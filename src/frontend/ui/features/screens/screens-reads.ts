/**
 * 屏幕那一格要的读写（缺省接真的；测试换成假的）：问那台的屏名单 · 截一张投给主人 · 开一条看屏的流 · 把流接到画面上（noVNC）。
 */
import type RFB from "@novnc/novnc";
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import { LOCAL, type Machine } from "../../ipc/origin";
import type { ScreenList } from "../../generated/screens/ScreenList";
import type { ScreenShot } from "../../generated/screens/ScreenShot";
import { RfbChannel } from "./rfb-channel";

/** 画面那一块：noVNC 接上一条流之后手里那一件。 */
export interface Picture {
  /** 只看（不送键鼠）。 */
  setViewOnly(on: boolean): void;
  /** 收掉（关流）。 */
  drop(): void;
}

export interface ScreensReads {
  /** 那台此刻活着的屏。 */
  list(origin: Machine): Promise<ScreenList>;
  /** 截一张、投给这块屏的主人会话。 */
  give(origin: Machine, screen: string): Promise<ScreenShot>;
  /** 开一条看屏的流（`hold` ⇒ 这一条持有输入）。 */
  channel(origin: Machine, screen: string, hold: boolean): RfbChannel;
  /** 把流接到 `target` 上画；连上 · 断了各叫一声。 */
  picture(target: HTMLElement, ch: RfbChannel, on: { connected(): void; ended(): void }): Picture;
}

/** 名单 · 截图的期限。 */
const ASK_MS = 15_000;

export const REAL_READS: ScreensReads = {
  list: (origin) => callTyped(origin, "screen-list", { machine: LOCAL }, budgetWithin(ASK_MS)),
  give: (origin, screen) => callTyped(origin, "screen-shot", { machine: LOCAL, screen, give: true }, budgetWithin(ASK_MS)),
  channel: (origin, screen, hold) => new RfbChannel(origin, screen, hold),
  picture(target, ch, on) {
    // noVNC 只在头一回看屏时才载（不进主窗口起步那一张模块图）。
    let rfb: RFB | null = null;
    let viewOnly = true;
    let dropped = false;
    void import("@novnc/novnc").then(
      ({ default: Rfb }) => {
        if (dropped) return;
        // 载好之前流已经结束了（屏不在 · 带 hold 被拒 · 那台断了）：noVNC 接不上已关的流，照「断了」交回（那一句在流上）。
        if (ch.readyState === "closed") return on.ended();
        try {
          rfb = new Rfb(target, ch, { shared: true });
        } catch (e) {
          // JS 自己抛的不上屏：原话进复制详情，盖层说「未连接」。
          ch.detail ||= String(e);
          ch.close();
          return on.ended();
        }
        rfb.scaleViewport = true;
        rfb.resizeSession = false;
        rfb.background = "transparent";
        rfb.viewOnly = viewOnly;
        rfb.addEventListener("connect", () => on.connected());
        rfb.addEventListener("disconnect", () => on.ended());
      },
      (e: unknown) => {
        // 查看器没载成：原话进复制详情（JS 自己抛的不上屏，盖层说「未连接」）。
        ch.detail ||= String(e);
        ch.close();
        on.ended();
      },
    );
    return {
      setViewOnly: (v) => {
        viewOnly = v;
        if (rfb !== null) rfb.viewOnly = v;
      },
      drop: () => {
        dropped = true;
        rfb?.disconnect();
      },
    };
  },
};
