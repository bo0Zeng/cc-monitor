/**
 * 复制详情（条带 §5.1）：空串不出按钮 · 复制的是「屏上那句 ＋ 详情」· 已复制 1.5s 回默认、连点重计 · 写不进就地展开全选 · 合流 ×N 段间空一行 · 取详情只认带 `detail` 的错。
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { copyDetailButton, detailOf, detailBody, detailMany, failSaid, sayFailure, COPIED_MS } from "../../../../src/frontend/ui/kit/detail";
import { REPO_ROOT } from "../../../test-support/repo-root";
import { fakeClipboard, type ClipboardFake } from "../../../test-support/clipboard-fake";
import { nonEmpty } from "../../../test-support/non-empty";
import { dispatcher } from "../../../../src/frontend/ui/keybindings/registry";

// Esc 只经层栈那一处（原文框开着时那一层）：起派发（同主窗口启动时）。
dispatcher.applyOverrides({});
dispatcher.start();

const label = (b: HTMLElement): string => b.querySelector("button")?.textContent ?? "";

describe("复制详情按钮", () => {
  let clip: ClipboardFake;
  beforeEach(() => {
    vi.useFakeTimers();
    document.body.innerHTML = "";
    clip = fakeClipboard();
  });
  afterEach(() => {
    clip.restore();
    vi.useRealTimers();
  });

  it("详情是空的 ⇒ 不出按钮", () => {
    expect(copyDetailButton("端口限 1–65535", "")).toBeNull();
    expect(copyDetailButton("x", "   \n")).toBeNull();
  });

  it("复制出去的首行是屏上那句，下面原样是详情；已复制 1.5s 回默认、连点重计", async () => {
    const el = copyDetailButton("结束 orders 失败", "码：kill_failed\n原话：boom")!;
    document.body.appendChild(el);
    expect(label(el)).toBe(copyText("detail.act.copy"));
    el.querySelector("button")!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(clip.written).toEqual(["结束 orders 失败\n码：kill_failed\n原话：boom"]);
    expect(label(el)).toBe(copyText("detail.act.copied"));
    expect(el.textContent).toContain(copyText("detail.aria.copied"));
    await vi.advanceTimersByTimeAsync(COPIED_MS - 200);
    el.querySelector("button")!.click();
    await vi.advanceTimersByTimeAsync(COPIED_MS - 100);
    expect(label(el)).toBe(copyText("detail.act.copied"));
    await vi.advanceTimersByTimeAsync(200);
    expect(label(el)).toBe(copyText("detail.act.copy"));
  });

  it("已复制之后按钮被摘下（页拆了 · 测试环境拆了）⇒ 1.5s 到点照样回默认，不碰全局 document", async () => {
    // 复现：扩展页判据点过［复制详情］，文件跑完、测试环境拆掉（全局 document 没了）之后这个计时器才到点、重画图标 ⇒ 偶报 `document is not defined`。
    const el = copyDetailButton("结束 orders 失败", "码：kill_failed")!;
    document.body.appendChild(el);
    el.querySelector("button")!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(label(el)).toBe(copyText("detail.act.copied"));
    el.remove();
    vi.stubGlobal("document", undefined);
    try {
      await vi.advanceTimersByTimeAsync(COPIED_MS);
    } finally {
      vi.unstubAllGlobals();
    }
    expect(label(el), "回默认（放回建好的那一形）").toBe(copyText("detail.act.copy"));
  });

  it("剪贴板写不进（壳回失败；网页自己的剪贴板口照样说成功也不信）⇒ 复制失败 ＋ 就地展开原文全选，Esc 收起", async () => {
    // WebView2 在剪贴板被占着时 `navigator.clipboard.writeText` 照样 resolve（WIN5 · 10-08）：这里让它「成功」，真成败只看壳。
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.resolve() } });
    clip.refuse();
    const host = document.createElement("div");
    const el = copyDetailButton("读取失败", "码：x")!;
    host.appendChild(el);
    document.body.appendChild(host);
    el.querySelector("button")!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(label(el)).toBe(copyText("detail.act.failed"));
    const box = host.querySelector("textarea")!;
    expect(box.value).toBe("读取失败\n码：x");
    expect(box.readOnly).toBe(true);
    expect(document.activeElement).toBe(box);
    expect(host.textContent).toContain(copyText("detail.fallback.hint", { copyKey: "Ctrl+C" }));
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
    expect(host.querySelector("textarea")).toBeNull();
  });

  it("窄 ⇒ 只剩图标，读屏名仍是「复制详情」", () => {
    const el = copyDetailButton("x", "码：y", { iconOnly: true })!;
    const b = el.querySelector("button")!;
    expect(b.getAttribute("aria-label")).toBe(copyText("detail.act.copy"));
    expect(b.textContent).toBe("");
  });

  it("合流 ×N：首行带 ×N，下面每段「那句 ＋ 详情」，段间空一行（与文件窗口进度那一行同一排法）", () => {
    expect(detailBody([["s-merge", "码：a"]])).toBe("s-merge\n码：a");
    expect(
      detailBody([
        ["s-merge", "码：a"],
        ["s-merge", "码：b"],
      ]),
    ).toBe(`s-merge ${copyText("kit.toast.count", { n: 2 })}\n\ns-merge\n码：a\n\ns-merge\n码：b`);
  });

  it("★ 一行汇总底下几件的整段：与 Rust `copy_core::detail::many` 读同一份跨语言金样", () => {
    const g = JSON.parse(readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/detail-many.golden.json"), "utf8")) as {
      cases: { head: string; segments: [string, string][]; body: string | null }[];
    };
    nonEmpty(g.cases);
    for (const c of g.cases) expect(detailMany(c.head, c.segments), c.head).toBe(c.body);
  });

  it("★ 一件失败的整段：与 Rust `copy_core::detail::one`（CLI `--text` 的失败那一形）读同一份金样的 `one`", () => {
    const g = JSON.parse(readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/detail-many.golden.json"), "utf8")) as {
      one: { said: string; detail: string; body: string }[];
    };
    nonEmpty(g.one);
    for (const c of g.one) expect(detailBody([[c.said, c.detail]]), c.said).toBe(c.body);
  });

  it("取详情：带字符串 detail 的错才有，别的一律空", () => {
    const e = Object.assign(new Error("s"), { detail: "码：x" });
    expect(detailOf(e)).toBe("码：x");
    expect(detailOf(new Error("s"))).toBe("");
    expect(detailOf("s")).toBe("");
    expect(detailOf({ detail: "码：x" })).toBe("");
  });
});

describe("一次失败给人看的那一句（failSaid · sayFailure）", () => {
  it("出错那端写好的（Error 带字符串 detail，空的也算）⇒ 它的那一句；JS 自己抛的 ⇒ 界面那句，原文进控制台、不上屏", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const written = Object.assign(new Error("夹具动作未成 · 夹具原因"), { detail: "码：not_installed" });
    const noDetail = Object.assign(new Error("夹具机 · 夹具版本旧"), { detail: "" });
    expect(failSaid("夹具动作没成", written)).toBe("夹具动作未成 · 夹具原因");
    expect(failSaid("夹具动作没成", noDetail)).toBe("夹具机 · 夹具版本旧");
    expect(failSaid("夹具动作没成", new TypeError("x is undefined"))).toBe("夹具动作没成");
    expect(failSaid("夹具动作没成", "boom")).toBe("夹具动作没成");
    expect(warn.mock.calls.flat().some((x) => x instanceof TypeError), "原文进控制台").toBe(true);
    const el = document.createElement("div");
    sayFailure(el, "夹具动作没成", written);
    expect(el.textContent).toContain("夹具动作未成 · 夹具原因");
    expect(el.textContent).not.toContain("夹具动作没成");
    expect(el.querySelector('[data-part="copy-detail"]')).not.toBeNull();
    sayFailure(el, "夹具动作没成", new TypeError("x is undefined"));
    expect(el.textContent).toBe("夹具动作没成");
    expect(el.querySelector('[data-part="copy-detail"]')).toBeNull();
    warn.mockRestore();
  });
});
