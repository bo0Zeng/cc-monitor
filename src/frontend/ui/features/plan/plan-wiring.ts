/**
 * plan 的 mount（主窗口接线）：计划页（planned-build 的工作区 · 片 · 格）跟历史同形，是一个顶层视图；
 * 接手 / 签收人的标签与「切到会话」看主窗口此刻的标签页。只在主窗口跑一次（`main.ts` 照 `features/mounts.ts` 交 `AppHost`）。
 */
import { listen } from "@tauri-apps/api/event";
import { planMoves } from "./plan-moved";
import { copyText } from "../../copy-table";
import { destLabel } from "../../global-dests";
import { dispatcher } from "../../keybindings/registry";
import type { AppHost } from "../../ui-feature";
import { PLAN_OPEN_EVENT, type PlanOpenSaid } from "../../window-events";
import { PlanNeedsBook } from "./plan-needs";
import { PlanView } from "./views/plan";
import { wirePlanRefs } from "./plan-refs";

export function wirePlan(host: AppHost): void {
  // 卡上的格口：正文里的计划编号（查看窗起步时调同一段）。
  wirePlanRefs();
  const { tabs, overlays } = host;
  // 计划的账（会话头那一枚标 · 计划页开页先画的那一份；计划页问到的交给它）。
  const book = new PlanNeedsBook();
  const view = new PlanView();
  overlays.register("plan", view);
  view.tabOf = (sid) => tabs.tabsInOrder().find((t) => t.sessionId === sid) ?? null;
  view.cwdsOf = (origin) => [...new Set(tabs.tabsInOrder().flatMap((t) => (t.origin === origin && t.projectDir ? [t.projectDir] : [])))];
  view.switchTo = (sid) => tabs.switchTo(sid);
  view.reconnect = (origin) => tabs.reconnect(origin);
  view.resume = (anchor, sid) => tabs.openResumeFor(anchor, sid);
  // 计划那一侧的「需手动」：数进标签栏「需手动 N」与窗口标题，Ctrl J 会话在前、计划项在后。
  view.book = book;
  view.needItems = () => host.needs.plans();
  tabs.attachPlanNeeds({ at: () => view.needAt(), open: (i) => void view.openNeedItem(i) });
  // 文件窗口「在计划里看」：壳已把主窗口拉到前面；开计划页、选中那一格（片按机器区分）。
  void listen<PlanOpenSaid>(PLAN_OPEN_EVENT, (e) => void view.openAt(e.payload.origin, e.payload.workspace, e.payload.slice, e.payload.id));
  // 组的菜单「在计划里看这一组接的块」：开计划页、落到组员接手的那一片、块表按这一组筛。
  tabs.onPlanForGroup = (gid, name, members) => void view.openForGroup(gid, name, members);
  // 会话头那一枚标：这个会话接手的那一块；账变了会话头重画。
  host.sessionHead.mark((tab) => {
    const b = book.sessionBlock(tab.origin, tab.sessionId);
    if (!b) return null;
    return { slice: b.slice, label: b.said.mark, open: () => void view.openAt(tab.origin, b.workspace, b.slice, b.top ? null : b.cell) };
  });
  book.subscribe(() => host.sessionHead.render());
  // 那台的计划动了 ⇒ 计划页开着就重问（摘要没变不问）与「需手动」那一侧；那台的需手动响了 ⇒ 计划那一侧也重问（接手的会话停了可能多一条）。
  host.onChanged("plan", (origin, change) => {
    const moved = planMoves(change);
    const plan = { moved, all: change.all || moved.length !== change.cells.length };
    view.onChanged(origin, plan);
    book.onChanged(origin, plan);
  });
  host.onChanged("needs", (origin) => book.poke(origin));
  // 新来的那几台：计划那一侧逐台问。
  host.onMachinesAdded((added) => {
    for (const o of added) void book.refresh(o);
  });
  // 栏顶入口 · 快捷键：开着关、关着开；命令面板只开不关。
  host.head("plan", () => overlays.toggle("plan"));
  dispatcher.bind("app.toggle-plan", () => overlays.toggle("plan"));
  host.commands((hint) => [
    { id: "open-plan", group: "open", icon: "plan", title: destLabel("plan"), keywords: copyText("main.cmd.planKeywords"), hint: hint("app.toggle-plan"), run: () => overlays.open("plan") },
  ]);
}
