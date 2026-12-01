/**
 * 会话那颗点上叠的灯（标签栏 · 监控板）＋ 跨会话监控快照 DTO。点本身是那台后端判好的（`SessionFace.dot`），这里只管画法。
 * 「在等人」照生成物 `WAITING_DOTS`（契约常量住 `cmd_wire::SessionDot::WAITING`），不另判。
 */

import type { Machine } from "../../generated/Machine";
import type { SessionFace } from "../../generated/SessionFace";
import type { RunState } from "../../generated/RunState";
import type { DotState } from "../../kit/status-dot";
import type { BackgroundWork } from "./session-reads";
import { WAITING_DOTS } from "../../generated/judgment-rules";

/** tab/cell 根上活动灯那一档的钩子（`data-light`；没有样式、给判据与读屏读）。空串 = 不挂。 */
export type ActivityLightClass = "" | "idle" | "waiting";

/** 点 ⇒ 灯那一档：在等人的（照 `WAITING_DOTS`）呼吸、空闲暗着，别的不叠。 */
export function lightOf(dot: DotState | null): ActivityLightClass {
  return WAITING_DOTS.some((d) => d === dot) ? "waiting" : dot === "idle" ? "idle" : "";
}

/**
 * F91：跨会话监控快照的单条 DTO。`TabManager.snapshotSessions()` 产出，`GridMonitorView` 消费。
 * **纯派生值**——不含任何内部 DOM / Map 引用（防外部改到 TabManager 内部状态）。
 */
export interface GridSessionSnapshot {
  sessionId: string;
  /** Tab 标题（[项目] aiTitle > 项目名 > sid 前 8）。 */
  title: string;
  /** 哪台机器：本机 = `LOCAL`；其余 = 远端主机 label。不再用 `null` 表示本机。 */
  origin: Machine;
  /** 项目目录的显示形（`Tab.cwdShown`，那台按自己家目录写好的 `~/…`），不是原样 `projectDir`；会话事实还没到 ⇒ null，不画。 */
  cwdShown: string | null;
  /** 此刻画的那张脸（`Tab.face`，与 tab 栏同一份；还没收到 ⇒ `null`）：点 · 字 · 序 · 能做什么都照它。 */
  face: SessionFace;
  /** 已结束（已结束 · 记录已不在，照 `face-can.ts::isEnded`）：账号那边据此不再问它的号。 */
  ended: boolean;
  /** 在等人时等的是什么（核心写好的字：等批准 · 等回答 …，`needs.text`）；不在等 ⇒ null。 */
  needs: string | null;
  /** 格子上 agent 那一枚后端写好的字（「在跑 · agent n」，`RunGroups.running_text`）；没有在跑的 ⇒ null，不画。 */
  running: string | null;
  /** 本会话 agent 那一枚后端写好的字（总数后端照实数，`SessionRuns.summary`）；没有子 agent ⇒ null。 */
  agents: string | null;
  /** 上下文那一格（核心写好的字 · 语气 · 百分比；百分比为 null ＝ 上限判不出）；还没有用量 ⇒ null。 */
  context: { text: string; tone: string; percent: number | null } | null;
  /** 这条连接上它的未读（后端写好的字，含「99+」，`Tab.unreadSaid`）；没有 ⇒ null，不画。 */
  unread: string | null;
  /** 后台会话（⚙）。 */
  background: boolean;
  /** 后台任务运行中那一句（`Tab.backgroundWork` 原样，核心写的）；不是这一态 ⇒ null。 */
  backgroundWork: BackgroundWork | null;
  /** A3：该会话所属账号名（live 探测）；null = 本地会话 / 未知（不猜）。 */
  account: string | null;
}

/**
 * F91b（batch17）：监控板选中 cell 的「内容 peek」补充数据——比 `GridSessionSnapshot`（cell 面上那些）
 * 更细、只在选中一格时按需取的字段。全来自 TabManager 内存（纯读派生，无后端/无落盘，守 §1/§28）。
 */
export interface SessionPeek {
  /** 最新一轮 assistant 记录的 model 原串（供 peek 显示）；null = 尚无带 usage 记录。 */
  model: string | null;
  /** 本会话写类工具（Edit/Write/…）碰过的文件路径（首触序）——「谁跑偏」关键信号。 */
  recentFiles: string[];
  /** 「改过的文件 N」那一格（会话事实里后端写好的 `touchedText`，照抄）；还没有 ⇒ `null`。 */
  filesHead: string | null;
  /** 本会话的子运行：那台挑好的那几个（`RunGroups.peek`，三组序取前几个），供 peek 显示「在跑什么」。 */
  agents: { label: string; status: RunState }[];
  /** 子运行那一句（那台写好的「agent n · m 在跑」，`SessionRuns.summary`）；运行表是空的 ⇒ null。 */
  summary: string | null;
  /** 没列下的余下几个那一截（那台写好的「+n」，`RunGroups.peek_more_text`）；都列下了 ⇒ null。 */
  more: string | null;
}
