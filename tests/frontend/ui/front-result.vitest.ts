/**
 * 拉窗结局 ⇒ 底部一条：写好的那一张照摆（句子由本机后端照 `face_core::front` 写、壳照结局码挑，逐种判在 `tests/common/face-core/front_tests.rs`）。切过去了 ⇒ 什么都不出。
 * 一次性结局只有底部条一种样子；分不清是哪个窗口不是结局、是要人挑 ⇒ 候选列成 kit 菜单。
 * 接线（只发壳一条命令、壳拒了走失败提示）在 `tabs.vitest.ts`「拉窗」那一组里走。
 */
import { describe, expect, it, vi } from "vitest";
// 底部条本身（排版 · 停留 · 同标题合流 ×N · ［复制详情］）住 `kit/toast.ts` 自己的判据；这里换成 spy，判的是交给它的那几样。
vi.mock("../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn(), failToast: vi.fn() }));
// 菜单本身（定位 · 关法 · 键盘）住 `kit/menu.ts` 自己的判据；这里换成 spy，判的是交给它的那一份项。
vi.mock("../../../src/frontend/ui/kit/menu", () => ({ openMenu: vi.fn() }));
import { frontActLabel, frontPickItems, frontView, showFrontResult, showFrontTold } from "../../../src/frontend/ui/front-result";
import { toast, type ToastAction } from "../../../src/frontend/ui/kit/toast";
import { openMenu } from "../../../src/frontend/ui/kit/menu";

describe("拉窗结局 ⇒ 底部一条", () => {
  it("切过去了 ⇒ null（窗口到前面就是回执）", () => {
    expect(frontView({ kind: "switched" })).toBeNull();
  });

  it("写好的那一张照摆：字照抄、按钮照带", () => {
    const v = frontView({ kind: "said", title: "标题原文", body: "正文原文", hint: "灰字原文", tone: "warn", acts: [{ kind: "open-in-terminal" }, { kind: "copy", detail: "细节" }] });
    expect(v).toEqual({ title: "标题原文", body: "正文原文", hint: "灰字原文", tone: "warn", acts: [{ kind: "open-in-terminal" }, { kind: "copy", detail: "细节" }] });
    expect(frontView({ kind: "said", title: "t", body: "", tone: "plain", acts: [] })?.hint, "没带灰字 ⇒ 不出那一行").toBeNull();
  });

  it("出成底部一条：语气 ⇒ 级别；正文 ＋ 灰字进细节；按钮点了交回调；［复制详情］交底部条自己那一颗", () => {
    const act = vi.fn();
    const at = (tone: "plain" | "warn" | "fail" | "need") => {
      vi.mocked(toast).mockClear();
      showFrontResult({ title: `t-${tone}`, body: "正文", hint: "办法", tone, acts: [{ kind: "open-here" }, { kind: "copy", detail: "细节" }] }, act);
      const [title, detail, opts] = vi.mocked(toast).mock.calls[0];
      return { title, detail, opts: opts ?? {} };
    };
    expect(at("fail").opts.level).toBe("error");
    expect(at("warn").opts.level).toBe("warn");
    expect(at("need").opts.level).toBe("warn");
    const plain = at("plain");
    expect(plain.title).toBe("t-plain");
    expect(plain.opts.level).toBe("info");
    expect(plain.detail).toBe("正文\n办法");
    expect(plain.opts.detail, "［复制详情］复制的是那份细节").toBe("细节");
    const acts = plain.opts.action as ToastAction[];
    expect(acts.map((a) => a.label)).toEqual([frontActLabel({ kind: "open-here" })]);
    acts[0].run();
    expect(act).toHaveBeenCalledWith({ kind: "open-here" });
  });

  it("分不清是哪个窗口 ⇒ 候选列成菜单（不出底部条）：组名是那一张的字，每一项窗口标题 ＋ 属主程序，挑一个交 pick；按钮排在候选后面", () => {
    const win = (title: string, hwnd: number) => ({ title, program: "WindowsTerminal.exe", hwnd, pid: 500, start: "132456789012345678" });
    const wins = [win("项目甲 — 终端", 0x22), win("", 0x33)];
    const pick = vi.fn();
    const act = vi.fn();
    vi.mocked(toast).mockClear();
    vi.mocked(openMenu).mockClear();
    showFrontTold(
      { kind: "pick", face: { title: "标题原文", body: "正文原文", tone: "warn", acts: [{ kind: "connect" }, { kind: "copy", detail: "d" }] }, windows: wins },
      { x: 10, y: 20 },
      pick,
      act,
    );
    expect(vi.mocked(toast), "分不清时不出底部条").not.toHaveBeenCalled();
    expect(vi.mocked(openMenu), "候选列成菜单").toHaveBeenCalledTimes(1);
    const [anchor, items] = vi.mocked(openMenu).mock.calls[0];
    expect(anchor).toEqual({ x: 10, y: 20 });
    expect(items.filter((i) => i.heading).map((i) => i.label), "组名：那一张的标题 · 正文").toEqual(["标题原文", "正文原文"]);
    const rows = items.filter((i) => !i.heading && !i.divider);
    expect(
      rows.map((i) => [i.label, i.note]),
      "两个候选（窗口标题 ＋ 属主程序）＋ 那一张的［启用终端集成］；［复制详情］不进菜单",
    ).toEqual([
      ["项目甲 — 终端", "WindowsTerminal.exe"],
      ["", "WindowsTerminal.exe"],
      [frontActLabel({ kind: "connect" }), undefined],
    ]);
    rows[1].onClick!();
    expect(pick).toHaveBeenCalledWith(wins[1]);
    expect(act).not.toHaveBeenCalled();
    rows[2].onClick!();
    expect(act).toHaveBeenCalledWith({ kind: "connect" });
  });

  it("挑窗口那一份菜单：空正文不出那一行，灰字进组名", () => {
    const items = frontPickItems({ title: "t", body: "", hint: "办法", tone: "warn", acts: [{ kind: "connect" }] }, [], () => {}, () => {});
    expect(items.filter((i) => i.heading).map((i) => i.label)).toEqual(["t", "办法"]);
    expect(items.filter((i) => !i.heading && !i.divider).map((i) => i.label)).toEqual([frontActLabel({ kind: "connect" })]);
  });

  it("切过去了 · 写好的那一张：showFrontTold 照旧（什么都不出 · 底部一条），不开菜单；only 筛掉这扇窗做不了的按钮", () => {
    vi.mocked(toast).mockClear();
    vi.mocked(openMenu).mockClear();
    showFrontTold({ kind: "switched" }, { x: 0, y: 0 }, () => {}, () => {});
    expect(vi.mocked(toast)).not.toHaveBeenCalled();
    showFrontTold({ kind: "said", title: "t", body: "", tone: "plain", acts: [{ kind: "update" }] }, { x: 0, y: 0 }, () => {}, () => {}, (a) => a.kind !== "update");
    expect(vi.mocked(toast).mock.calls[0][0]).toBe("t");
    expect(vi.mocked(toast).mock.calls[0][2]?.action, "only 筛掉了［更新］").toBeUndefined();
    expect(vi.mocked(openMenu)).not.toHaveBeenCalled();
  });

  it("每一种按钮都有字", () => {
    for (const a of [{ kind: "connect" }, { kind: "open-in-terminal" }, { kind: "open-here" }, { kind: "update" }, { kind: "retry" }, { kind: "retry-update" }, { kind: "reconnect" }] as const) {
      expect(frontActLabel(a), a.kind).not.toBe("");
    }
  });

  it("同一张连点两次 ⇒ 两次底部条：出新的之前先收起上一条（底部条不把它并进上一条成 ×2，「消息」里各记一条）", () => {
    vi.mocked(toast).mockClear();
    const order: string[] = [];
    vi.mocked(toast).mockImplementation((title) => {
      const n = order.filter((x) => x.startsWith("出")).length + 1;
      order.push(`出${n}:${title}`);
      return () => order.push(`收${n}`);
    });
    const view = { title: "同一类", body: "正文", hint: null, tone: "plain" as const, acts: [] };
    showFrontResult(view, () => {});
    showFrontResult(view, () => {});
    expect(order).toEqual(["出1:同一类", "收1", "出2:同一类"]);
    vi.mocked(toast).mockReset();
  });
});
