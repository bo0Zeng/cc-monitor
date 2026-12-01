/**
 * toast 的两条全局排版规则：按「 · 」分段、段内不拆行 · 右侧抽屉开着时让开它（「消息」那一份记录在 `status-messages-log.vitest.ts`）。
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { copyText } from "../../../../src/frontend/ui/copy-table";

type Kit = typeof import("../../../../src/frontend/ui/kit/toast");
let kit: Kit;

const toasts = (): HTMLElement[] => [...(document.getElementById("kit-toast-stack")?.children ?? [])] as HTMLElement[];

describe("toast 排版", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    document.body.innerHTML = "";
    document.documentElement.style.removeProperty("--kit-drawer-right");
    vi.resetModules();
    kit = await import("../../../../src/frontend/ui/kit/toast");
  });
  afterEach(() => {
    vi.runOnlyPendingTimers();
    vi.useRealTimers();
  });

  it("🔴 一句按「 · 」分段：每段一个不拆行的块，段与段之间才换行；多行逐行照排；空的第二行不画", () => {
    kit.toast("已结束 11 · 失败 1", "排序模型蒸馏 · gpu-01 离线\n第二行", { level: "error" });
    const [t] = toasts();
    const segs = (part: Element) => [...part.querySelectorAll(":scope > span")].map((x) => x.textContent);
    const head = t.querySelector<HTMLElement>("[data-part=detail]")!.previousElementSibling!;
    expect(segs(head).filter((x) => x !== "")).toEqual(["已结束 11", "失败 1"]);
    const detail = t.querySelector<HTMLElement>("[data-part=detail]")!;
    expect(segs(detail)).toEqual(["排序模型蒸馏", "gpu-01 离线", "第二行"]);
    expect(detail.querySelectorAll("br").length).toBe(1);
    kit.toast("已复制", "", { level: "info" });
    expect(toasts()[0].querySelector("[data-part=detail]")!.childNodes.length, "空的第二行要是真空（CSS :empty 收起）").toBe(0);
  });

  it("🔴 右侧抽屉开着 ⇒ toast 让到它左边（抽屉宽写进 toast 那一栏的 --kit-drawer-right：开着之前就有的、开着时才出来的都算），关了还原", async () => {
    const { openDrawer } = await import("../../../../src/frontend/ui/kit/drawer");
    const inset = (): string => document.getElementById("kit-toast-stack")?.style.getPropertyValue("--kit-drawer-right") ?? "<没有那一栏>";
    const d = openDrawer({ title: copyText("beProfile.slot.account"), body: document.createElement("div"), width: 440 });
    kit.toast("已复制", "", { level: "info" });
    expect(inset()).toBe("440px");
    await d.close();
    expect(inset()).toBe("");
    kit.toast("已复制", "", { level: "info" });
    const d2 = openDrawer({ title: copyText("beProfile.slot.account"), body: document.createElement("div"), width: 400 });
    expect(inset()).toBe("400px");
    await d2.close();
    expect(inset()).toBe("");
  });

  it("🔴 抽屉开关不碰根元素的样式（根上写自定义属性 ＝ 整页每个节点重算样式：WebKitGTK 上一下几百毫秒到一秒多）", async () => {
    const { openDrawer } = await import("../../../../src/frontend/ui/kit/drawer");
    const seen: string[] = [];
    const mo = new MutationObserver((rs) => rs.forEach((r) => seen.push(r.attributeName ?? "")));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["style"] });
    const d = openDrawer({ title: copyText("beProfile.slot.account"), body: document.createElement("div"), width: 440 });
    await d.close();
    await Promise.resolve();
    mo.disconnect();
    expect(seen).toEqual([]);
  });
});
