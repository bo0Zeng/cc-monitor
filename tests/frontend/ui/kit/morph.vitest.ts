/**
 * 按身份原地画（`kit/morph.ts`）：重画不丢正在打的字 · 不丢焦点 · 不丢光标；新树的回调认得的就是人在打字的那一格。
 */
import { describe, it, expect, beforeEach } from "vitest";
import { morph, place } from "../../../../src/frontend/ui/kit/morph";
import { select } from "../../../../src/frontend/ui/kit/select";
import { closePopover, openPopover } from "../../../../src/frontend/ui/kit/popover";

beforeEach(() => document.body.replaceChildren());

function row(key: string, value = ""): HTMLElement {
  const r = document.createElement("div");
  r.dataset.key = key;
  const input = document.createElement("input");
  input.dataset.key = `${key}.at`;
  input.value = value;
  r.appendChild(input);
  return r;
}

describe("morph：整棵新树换进来，正打着的那一格不丢", () => {
  it("输入框有焦点、值为 20:，morph 一棵值为空的新树后：同一格（同一个身份）、焦点还在、值还是 20:、光标还在原处", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    morph(host, [row("a"), row("b")]);
    const input = host.querySelector<HTMLInputElement>('[data-key="b.at"]')!;
    input.focus();
    input.value = "20:";
    input.setSelectionRange(2, 2);
    const fresh = [row("a"), row("b"), row("c")];
    morph(host, fresh);
    const after = host.querySelector<HTMLInputElement>('[data-key="b.at"]')!;
    expect((after.parentElement as HTMLElement).dataset.key).toBe("b");
    expect(fresh[1].contains(after), "是新树里那一格（新树的回调认得它）").toBe(true);
    expect(document.activeElement).toBe(after);
    expect(after.value).toBe("20:");
    expect(after.selectionStart).toBe(2);
    expect(host.querySelectorAll("[data-key$='.at']").length).toBe(3);
  });

  it("没焦点但改过没交的框（值不等于画出来时的值）也留着字；没改过的照新树的值", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    morph(host, [row("a", "1"), row("b", "2")]);
    host.querySelector<HTMLInputElement>('[data-key="a.at"]')!.value = "改了";
    morph(host, [row("a", "9"), row("b", "9")]);
    expect(host.querySelector<HTMLInputElement>('[data-key="a.at"]')!.value).toBe("改了");
    expect(host.querySelector<HTMLInputElement>('[data-key="b.at"]')!.value).toBe("9");
  });

  it("新树里没有那个身份了 ⇒ 那一格跟着没（不凭空留一格）", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    morph(host, [row("a")]);
    const a = host.querySelector<HTMLInputElement>("input")!;
    a.focus();
    a.value = "x";
    morph(host, [row("b")]);
    expect(host.querySelector('[data-key="a.at"]')).toBeNull();
    expect(host.querySelector('[data-key="b.at"]')).not.toBeNull();
  });

  it("同一行的按钮读的就是人打过字的那一格（新树的闭包捕获的是新画的那一格）", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    let sent = "";
    const mk = (): HTMLElement => {
      const r = document.createElement("div");
      const msg = document.createElement("input");
      msg.dataset.key = "msg";
      const send = document.createElement("button");
      send.addEventListener("click", () => (sent = msg.value));
      r.append(msg, send);
      return r;
    };
    morph(host, [mk()]);
    host.querySelector("input")!.value = "你好";
    morph(host, [mk()]);
    host.querySelector("button")!.click();
    expect(sent).toBe("你好");
  });
});

describe("morph：画出来时的值就是基准", () => {
  it("没人改过 ⇒ 下一次照新值；人改了 ⇒ 留着；交上去后端也回成同一个值 ⇒ 又照新值", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const mk = (v: string): HTMLInputElement => {
      const i = document.createElement("input");
      i.dataset.key = "k";
      i.value = v;
      return i;
    };
    const val = (): string => host.querySelector("input")!.value;
    morph(host, [mk("x")]);
    morph(host, [mk("y")]);
    expect(val()).toBe("y");
    host.querySelector("input")!.value = "人打的";
    morph(host, [mk("z")]);
    expect(val()).toBe("人打的");
    morph(host, [mk("人打的")]);
    morph(host, [mk("w")]);
    expect(val()).toBe("w");
  });
});

describe("morph：焦点在一行上（不是输入框）", () => {
  it("新树里同一个 data-key 的那一行接过焦点", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const mk = (k: string): HTMLElement => {
      const r = document.createElement("div");
      r.dataset.key = k;
      r.tabIndex = 0;
      r.appendChild(document.createElement("span"));
      return r;
    };
    host.append(mk("a"), mk("b"));
    host.querySelector<HTMLElement>('[data-key="b"]')!.focus();
    morph(host, [mk("b"), mk("a")]);
    expect((document.activeElement as HTMLElement).dataset.key).toBe("b");
    expect(host.contains(document.activeElement)).toBe(true);
  });
});

describe("place：容器的孩子换成这一串，留着的节点原地不动", () => {
  it("次序变了只挪不建；焦点在挪过的那一个上 ⇒ 还在", () => {
    const host = document.createElement("ul");
    document.body.appendChild(host);
    const [a, b, c] = ["a", "b", "c"].map((k) => {
      const li = document.createElement("li");
      li.tabIndex = 0;
      li.dataset.key = k;
      return li;
    });
    host.append(a, b, c);
    a.focus();
    place(host, [c, b, a]);
    expect([...host.children]).toEqual([c, b, a]);
    expect(document.activeElement).toBe(a);
    place(host, [b]);
    expect([...host.children]).toEqual([b]);
  });
});

describe("morph：调用方自己留着的那个节点（原样交回）", () => {
  it("焦点 · 字 · 光标都还在", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const wrap = document.createElement("div");
    const i = document.createElement("input");
    i.dataset.key = "k";
    wrap.appendChild(i);
    morph(host, [wrap]);
    i.focus();
    i.value = "xy";
    i.setSelectionRange(1, 1);
    // 直接交回那个节点（先挪进别的新容器会当场失焦 —— 那样的画法该整棵新画、交给 morph 搬值）。
    morph(host, [document.createElement("hr"), wrap]);
    expect([document.activeElement === i, i.value, host.contains(i), i.selectionStart]).toEqual([true, "xy", true, 1]);
  });
});

/** 按下到松开之间那一格被摘下过 ⇒ Chromium 不发 click；下拉开着时锚点被换掉 ⇒ 下拉跟丢。重画等手上那一下、等弹层收起。 */
describe("morph：按着的那一格 · 开着的弹层所在那一格不被换掉", () => {
  const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));
  /** 摘下过的节点（同步取：`takeRecords` 连还没派给回调的那几条一起拿）。 */
  const removed = (): { seen: () => Node[]; stop: () => void } => {
    const all: Node[] = [];
    const w = new MutationObserver((ms) => ms.forEach((m) => all.push(...m.removedNodes)));
    w.observe(document.body, { childList: true, subtree: true });
    return {
      seen: () => {
        w.takeRecords().forEach((m) => all.push(...m.removedNodes));
        return all;
      },
      stop: () => w.disconnect(),
    };
  };
  const cell = (key: string, text: string, onClick?: () => void): HTMLButtonElement => {
    const b = document.createElement("button");
    b.dataset.key = key;
    b.textContent = text;
    if (onClick) b.addEventListener("click", onClick);
    return b;
  };
  const press = (t: Element): boolean => t.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
  const up = (t: EventTarget): boolean => t.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));

  it("按下一格 → 重画 → 松开：那一格没被摘下过、这一下的 click 落在它上面；下一拍才换成新树", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    let clicked = 0;
    morph(host, [cell("a", "旧", () => clicked++)]);
    const old = host.querySelector("button")!;
    const w = removed();
    press(old);
    morph(host, [cell("a", "新")]);
    expect(w.seen().some((n) => n.contains(old)), "按着的那一格被摘下过").toBe(false);
    expect(old.isConnected).toBe(true);
    up(old);
    old.click();
    expect(clicked).toBe(1);
    await tick();
    w.stop();
    expect(host.textContent, "松开之后照新树画").toBe("新");
  });

  it("`then` 跟换树同一下做：按着时一起等，补画那一下看得到的是新树", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    morph(host, [cell("a", "旧")]);
    press(host.querySelector("button")!);
    const saw: string[] = [];
    morph(host, [cell("a", "新")], { then: () => saw.push(host.textContent ?? "") });
    expect(saw, "按着时不跑").toEqual([]);
    up(document.body);
    await tick();
    expect(saw).toEqual(["新"]);
  });

  it("按着时连来两次：只补最后一份；按在 host 外面的不挡", async () => {
    const host = document.createElement("div");
    const out = document.createElement("button");
    document.body.append(host, out);
    morph(host, [cell("a", "0")]);
    press(host.querySelector("button")!);
    morph(host, [cell("a", "1")]);
    morph(host, [cell("a", "2")]);
    expect(host.textContent).toBe("0");
    up(document.body);
    await tick();
    expect(host.textContent).toBe("2");
    press(out);
    morph(host, [cell("a", "3")]);
    expect(host.textContent, "按的不在 host 里 ⇒ 当场画").toBe("3");
    up(out);
    await tick();
  });

  it("松开落在别处 · pointercancel · 窗口失焦都放开，不把重画压住", async () => {
    const host = document.createElement("div");
    const other = document.createElement("div");
    document.body.append(host, other);
    const ends: Array<() => void> = [
      () => up(other),
      () => document.body.dispatchEvent(new MouseEvent("pointercancel", { bubbles: true })),
      () => window.dispatchEvent(new Event("blur")),
    ];
    for (const [k, end] of ends.entries()) {
      morph(host, [cell("a", `old${k}`)]);
      press(host.querySelector("button")!);
      morph(host, [cell("a", `new${k}`)]);
      expect(host.textContent).toBe(`old${k}`);
      end();
      await tick();
      expect(host.textContent).toBe(`new${k}`);
    }
  });

  it("下拉（kit 菜单）开着时重画：菜单照开、锚点还在页里、选一项照回调；收起之后补画", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const picked: string[] = [];
    const make = (v: string) => select({ label: "夹具·选", options: [{ value: "x", label: "X" }, { value: "y", label: "Y" }], value: v, onChange: (x) => picked.push(x) }).el;
    morph(host, [make("x")]);
    const box = host.querySelector("button")!;
    box.click();
    expect(document.querySelector('[role="menu"]')).not.toBeNull();
    morph(host, [make("x")]);
    expect(box.isConnected, "开着下拉的那一格被换掉了").toBe(true);
    expect(document.querySelector('[role="menu"]'), "下拉被关了").not.toBeNull();
    expect(box.getAttribute("aria-expanded")).toBe("true");
    [...document.querySelectorAll<HTMLButtonElement>('[role="menu"] button')].find((b) => b.textContent?.includes("Y"))!.click();
    expect(picked).toEqual(["y"]);
    await tick();
    expect(box.isConnected, "收起之后照新树画").toBe(false);
    expect(host.querySelector("button")).not.toBeNull();
  });

  it("浮层面板开着（挂在 body 上，按锚点认）：重画等它关了再补", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    morph(host, [cell("a", "旧")]);
    const anchor = host.querySelector("button")!;
    openPopover(anchor, document.createElement("div"), { label: "夹具" });
    morph(host, [cell("a", "新")]);
    expect(anchor.isConnected).toBe(true);
    closePopover();
    await tick();
    expect(host.textContent).toBe("新");
  });

  it("弹层锚在调用方原样交回的那个节点上（换完还在页里）：不用等，当场画", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const keep = cell("more", "⋯");
    morph(host, [cell("a", "旧"), keep]);
    openPopover(keep, document.createElement("div"), { label: "夹具" });
    morph(host, [cell("a", "新"), keep]);
    expect(host.textContent).toBe("新⋯");
    expect(keep.isConnected).toBe(true);
    closePopover();
  });

  it("`place` 同一条：按着 host 里一格时换掉它 ⇒ 那一格没被摘下、松开 click 到了；`then` 跟着等，下一拍才摆成新的", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    let clicked = 0;
    const old = cell("a", "旧", () => clicked++);
    place(host, [old]);
    const w = removed();
    press(old);
    const saw: string[] = [];
    place(host, [cell("a", "新")], { then: () => saw.push(host.textContent ?? "") });
    expect(w.seen().some((n) => n.contains(old)), "按着的那一格被摘下过").toBe(false);
    expect(saw, "按着时 then 不跑").toEqual([]);
    up(old);
    old.click();
    expect(clicked).toBe(1);
    await tick();
    w.stop();
    expect(host.textContent, "松开之后照新的摆").toBe("新");
    expect(saw).toEqual(["新"]);
  });

  it("推后的那份所在的容器被摘下了：松手时不补（不把别处的节点挪进摘下的容器）", async () => {
    const list = document.createElement("div");
    const hidden = document.createElement("div");
    document.body.append(list, hidden);
    const [a, b] = [cell("a", "A"), cell("b", "B")];
    place(list, [a, b]);
    const held = cell("h", "H");
    place(hidden, [held]);
    press(held);
    place(hidden, [a, b]);
    hidden.remove();
    up(document.body);
    await tick();
    expect([...list.children], "A · B 被挪进了已摘下的容器").toEqual([a, b]);
  });

  it("按在 host 自己身上（它的滚动条 · 空白处）：换孩子摘不掉它 ⇒ morph · place 都当场画", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    morph(host, [cell("a", "0")]);
    press(host);
    morph(host, [cell("a", "1")]);
    expect(host.textContent, "morph 被按在 host 上压住了").toBe("1");
    place(host, [cell("a", "2")]);
    expect(host.textContent, "place 被按在 host 上压住了").toBe("2");
    up(host);
    await tick();
  });

  it("按下之后没等到 pointerup（滚动条上拖完 Chromium 不一定派）：来一次主键没按着的 pointermove 就放开、补画", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    morph(host, [cell("a", "旧")]);
    const b = host.querySelector("button")!;
    press(b);
    morph(host, [cell("a", "新")]);
    b.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, buttons: 1 }));
    await tick();
    expect(host.textContent, "主键还按着的 pointermove 不算放开").toBe("旧");
    document.body.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, buttons: 0 }));
    await tick();
    expect(host.textContent).toBe("新");
  });
});
