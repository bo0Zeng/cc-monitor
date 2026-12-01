// 设置窗「插件」页：各台一块、可选插件一行开关、内核不画；开关停在格的 `next`（那台文件里那一份），`next` 跟跑着的不一样 ⇒
// 小字说重启后会怎样、块顶常驻条 ＋［立即重启］（本页不另记拨后的那一份：拨成了就重问，照读回的摆）。拨 ⇒ features-set 整份；
// 拒 · 没发出 ⇒ 开关退回、行下那一句；不知道 ⇒ 行下淡字那一句、当场重问；行下那几句同一台再拨时清；拨回 ⇒ 条消；重启做完 ⇒ 重问、跑着的跟文件里一样了条消；读取中 · 问不到 · 说不清 · 没有可选插件各有样子。
import { beforeEach, describe, expect, it, vi } from "vitest";

const callTyped = vi.fn();
vi.mock("../../../../src/frontend/ui/ipc/chan-caller", () => ({ budgetWithin: () => 0, callTyped: (...a: unknown[]) => callTyped(...a) }));

import { FeaturesPage } from "../../../../src/frontend/ui/settings/features-page";
import { __resetFeaturesForTests, refreshFeatures } from "../../../../src/frontend/ui/ui-feature";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
import { ChanError } from "../../../../src/comms/inward/chan";
import { WALL_CEILING_MS } from "../../../test-support/wall-ceiling";
import type { FeaturesMatrixReply } from "../../../../src/frontend/ui/generated/machines/FeaturesMatrixReply";
import type { FeatureCell } from "../../../../src/frontend/ui/generated/machines/FeatureCell";

/**
 * 替身后端：本机两个可选插件，各有「跑着的」与「文件里的」两份；写 ⇒ 只改文件里那一份；重启 ⇒ 跑着的换成文件里的。
 * devbox 那一列说不清，nas 没有可选插件。
 */
function backend(running: Record<string, boolean> = { files: true, plan: false }, file: Record<string, boolean> = { ...running }) {
  const cell = (name: string): FeatureCell =>
    ({ name, title: `夹具·显示名·${name}`, tier: "optional", said: running[name] ? "夹具·在用" : "夹具·停用", state: running[name] ? "on" : "off", next: file[name] }) as FeatureCell;
  const matrix = (): FeaturesMatrixReply => ({
    columns: [
      { machine: "夹具·本机", cells: [{ name: "sessions", title: "夹具·显示名·sessions", tier: "core", said: "夹具·内核", state: "on", next: true } as FeatureCell, ...Object.keys(running).map(cell)] },
      { machine: "devbox", said: "夹具·要更新", cells: [] },
      { machine: "nas", cells: [{ name: "sessions", title: "夹具·显示名·sessions", tier: "core", said: "夹具·内核", state: "on", next: true } as FeatureCell] },
    ],
  });
  callTyped.mockImplementation(async () => matrix());
  const write = vi.fn(async (_o: string, off: string[]) => {
    for (const n of Object.keys(file)) file[n] = !off.includes(n);
    return "夹具·已写入";
  });
  const restarted = (): void => void Object.assign(running, file);
  return { write, restarted };
}

const block = (page: FeaturesPage, origin: string): HTMLElement => page.element.querySelector<HTMLElement>(`[data-machine="${origin}"]`)!;
const row = (page: FeaturesPage, origin: string, name: string): HTMLElement | null => block(page, origin).querySelector<HTMLElement>(`[data-feature="${name}"]`);
const sw = (page: FeaturesPage, origin: string, name: string): HTMLButtonElement => row(page, origin, name)!.querySelector<HTMLButtonElement>("[role=switch]")!;
const isOn = (b: HTMLButtonElement): boolean => b.getAttribute("aria-checked") === "true";
const bar = (page: FeaturesPage): HTMLElement | null => block(page, LOCAL).querySelector<HTMLElement>("[data-role=pending]");

async function loaded(host: ConstructorParameters<typeof FeaturesPage>[0] = {}): Promise<FeaturesPage> {
  const page = new FeaturesPage(host);
  document.body.replaceChildren(page.element);
  await refreshFeatures();
  return page;
}

beforeEach(() => {
  __resetFeaturesForTests();
  callTyped.mockReset();
});

describe("各态", () => {
  it("还没问到 ⇒ 读取中", () => {
    const page = new FeaturesPage();
    expect(page.element.querySelector("[data-role=loading]")?.textContent).toBe(copyText("kit.state.reading"));
  });

  it("问不到 ⇒ 一句 ＋［重试］，重试问到了照摆", async () => {
    callTyped.mockRejectedValue(new Error("夹具·断了"));
    const page = new FeaturesPage();
    await refreshFeatures();
    expect(page.element.textContent).toContain("夹具·断了");
    const retry = [...page.element.querySelectorAll("button")].find((b) => b.textContent === copyText("front.act.retry"))!;
    backend();
    retry.click();
    await vi.waitFor(() => expect(block(page, LOCAL)).not.toBeNull(), { timeout: WALL_CEILING_MS });
  });

  it("每台一块：本机只画可选那几行（内核不画）· 说不清的只那一句 · 没有可选插件一句 · 页底一句", async () => {
    backend();
    const page = await loaded();
    expect(row(page, LOCAL, "files")).not.toBeNull();
    expect(row(page, LOCAL, "sessions")).toBeNull();
    expect(isOn(sw(page, LOCAL, "files"))).toBe(true);
    expect(isOn(sw(page, LOCAL, "plan"))).toBe(false);
    expect(row(page, LOCAL, "files")!.textContent).toContain("夹具·在用");
    expect(bar(page)).toBeNull();
    expect(block(page, "devbox").textContent).toContain("夹具·要更新");
    expect(block(page, "devbox").querySelector("[role=switch]")).toBeNull();
    expect(block(page, "nas").textContent).toContain(copyText("featuresPage.column.none"));
    expect(page.element.querySelector("[data-role=foot]")?.textContent).toBe(copyText("featuresPage.foot.attached"));
  });

  it("行上的字照格的 title（后端填好），登记名不上屏、只当键", async () => {
    backend();
    const page = await loaded();
    const label = row(page, LOCAL, "plan")!.querySelector("label")!.textContent!;
    expect(label).toContain("夹具·显示名·plan");
    expect(label.split("夹具·显示名·plan").join("")).not.toContain("plan");
  });

  it("拨了没生效（读回的 next 跟跑着的不一样，本页没拨过）⇒ 开关停在 next、小字说重启后怎样、块顶常驻条", async () => {
    backend({ files: true, plan: false }, { files: false, plan: true });
    const page = await loaded();
    expect(isOn(sw(page, LOCAL, "files"))).toBe(false);
    expect(isOn(sw(page, LOCAL, "plan"))).toBe(true);
    expect(row(page, LOCAL, "files")!.textContent).toContain(copyText("featuresPage.cell.willOff"));
    expect(row(page, LOCAL, "plan")!.textContent).toContain(copyText("featuresPage.cell.willOn"));
    expect(bar(page)?.textContent).toContain(copyText("featuresPage.bar.pending"));
  });
});

describe("拨开关", () => {
  it("拨开 plan ⇒ 写那台关着的整份；成了照读回的：块顶常驻条、那一行说重启后启用；拨回 ⇒ 条消", async () => {
    const { write } = backend();
    const page = await loaded({ write });
    sw(page, LOCAL, "plan").click();
    await vi.waitFor(() => expect(bar(page)).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(write).toHaveBeenLastCalledWith(LOCAL, []);
    expect(isOn(sw(page, LOCAL, "plan"))).toBe(true);
    expect(row(page, LOCAL, "plan")!.textContent).toContain(copyText("featuresPage.cell.willOn"));
    expect(row(page, LOCAL, "files")!.textContent).toContain("夹具·在用");
    sw(page, LOCAL, "plan").click();
    await vi.waitFor(() => expect(bar(page)).toBeNull(), { timeout: WALL_CEILING_MS });
    expect(write).toHaveBeenLastCalledWith(LOCAL, ["plan"]);
    expect(isOn(sw(page, LOCAL, "plan"))).toBe(false);
    expect(row(page, LOCAL, "plan")!.textContent, "拨回跑着的样子 ⇒ 小字回到格的那一句").toContain("夹具·停用");
  });

  it("拒的那一句到同一台再拨时清（拨的是别的一行也清）", async () => {
    const fake = backend();
    const err = Object.assign(new Error("夹具·被 X 用着"), { detail: "夹具·详情" });
    const write = vi.fn(async (_o: string, _off: string[]): Promise<unknown> => Promise.reject(err));
    const page = await loaded({ write });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(row(page, LOCAL, "files")!.querySelector("[data-role=refused]")).not.toBeNull(), { timeout: WALL_CEILING_MS });
    write.mockImplementation(fake.write);
    sw(page, LOCAL, "plan").click();
    await vi.waitFor(() => expect(bar(page)).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(row(page, LOCAL, "files")!.querySelector("[data-role=refused]")).toBeNull();
  });

  it("拒 ⇒ 开关退回、行下那一句，不挂常驻条", async () => {
    backend();
    const err = Object.assign(new Error("夹具·被 X 用着"), { detail: "夹具·详情" });
    const page = await loaded({ write: vi.fn(async () => Promise.reject(err)) });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(row(page, LOCAL, "files")!.querySelector("[data-role=refused]")).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(row(page, LOCAL, "files")!.textContent).toContain("夹具·被 X 用着");
    expect(isOn(sw(page, LOCAL, "files"))).toBe(true);
    expect(bar(page)).toBeNull();
  });

  it("写出去没等到回话（不知道）⇒ 行下那一句（不是拒的样子）、开关在读回的样子、当场重问一次矩阵；同一台再拨 ⇒ 那一句清掉", async () => {
    const fake = backend();
    const lost = new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Sent", why: "Overrun" }, "夹具·没等到回话", "夹具·详情");
    const write = vi.fn(async (_o: string, _off: string[]): Promise<unknown> => Promise.reject(lost));
    const page = await loaded({ write });
    const asked = (): number => callTyped.mock.calls.filter((c) => c[1] === "features-matrix").length;
    const before = asked();
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(row(page, LOCAL, "files")!.querySelector("[data-role=unsure]")).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(row(page, LOCAL, "files")!.textContent).toContain("夹具·没等到回话");
    expect(row(page, LOCAL, "files")!.querySelector("[data-role=refused]")).toBeNull();
    expect(isOn(sw(page, LOCAL, "files"))).toBe(true);
    await vi.waitFor(() => expect(asked()).toBeGreaterThan(before), { timeout: WALL_CEILING_MS });
    expect(bar(page)).toBeNull();
    write.mockImplementation(fake.write);
    sw(page, LOCAL, "plan").click();
    await vi.waitFor(() => expect(bar(page)).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(row(page, LOCAL, "files")!.querySelector("[data-role=unsure]")).toBeNull();
  });

  it("写其实成了、只是没等到回话 ⇒ 那一句照留，开关照重问读回的 next、条出来", async () => {
    const fake = backend();
    const lost = new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach: "Unknown", why: "Dropped" }, "夹具·没等到回话");
    const page = await loaded({
      write: vi.fn(async (o: string, off: string[]) => {
        await fake.write(o, off);
        throw lost;
      }),
    });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(bar(page)).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(row(page, LOCAL, "files")!.querySelector("[data-role=unsure]")).not.toBeNull();
    expect(isOn(sw(page, LOCAL, "files"))).toBe(false);
  });

  it("没发出（通道那一跳 reach 是 NotSent）⇒ 跟拒一样：开关退回、行下拒的那一句", async () => {
    backend();
    const unsent = new ChanError({ layer: "hop", at: { idx: 0, tag: "open" }, reach: "NotSent", why: "Unreachable" }, "夹具·没发出");
    const page = await loaded({ write: vi.fn(async () => Promise.reject(unsent)) });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(row(page, LOCAL, "files")!.querySelector("[data-role=refused]")).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(row(page, LOCAL, "files")!.textContent).toContain("夹具·没发出");
    expect(row(page, LOCAL, "files")!.querySelector("[data-role=unsure]")).toBeNull();
    expect(isOn(sw(page, LOCAL, "files"))).toBe(true);
  });

  it("一笔写在路上 ⇒ 拨的那颗停在拨后的位置，同一台别的开关灰着拨不动（整份换，不许两笔叠着）", async () => {
    const fake = backend();
    let done: () => void = () => {};
    const write = vi.fn(async (o: string, off: string[]) => {
      await new Promise<void>((r) => (done = r));
      return fake.write(o, off);
    });
    const page = await loaded({ write });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(sw(page, LOCAL, "plan").getAttribute("aria-disabled")).toBe("true"), { timeout: WALL_CEILING_MS });
    expect(isOn(sw(page, LOCAL, "files"))).toBe(false);
    sw(page, LOCAL, "plan").click();
    expect(write).toHaveBeenCalledTimes(1);
    done();
    await vi.waitFor(() => expect(sw(page, LOCAL, "plan").getAttribute("aria-disabled")).toBeNull(), { timeout: WALL_CEILING_MS });
    sw(page, LOCAL, "plan").click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledTimes(2), { timeout: WALL_CEILING_MS });
    expect(write).toHaveBeenLastCalledWith(LOCAL, ["files"]);
  });
});

describe("立即重启", () => {
  it("取消 ⇒ 条留着；做完 ⇒ 重问，跑着的跟文件里一样了 ⇒ 条消", async () => {
    const fake = backend();
    const restartBackend = vi.fn(async () => false);
    const page = await loaded({ write: fake.write, restartBackend });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(block(page, LOCAL).querySelector("[data-action=restart-backend]")).not.toBeNull(), { timeout: WALL_CEILING_MS });
    block(page, LOCAL).querySelector<HTMLButtonElement>("[data-action=restart-backend]")!.click();
    await vi.waitFor(() => expect(restartBackend).toHaveBeenCalledWith(LOCAL), { timeout: WALL_CEILING_MS });
    await new Promise((r) => setTimeout(r, 0));
    expect(bar(page)).not.toBeNull();
    restartBackend.mockImplementation(async () => {
      fake.restarted();
      return true;
    });
    block(page, LOCAL).querySelector<HTMLButtonElement>("[data-action=restart-backend]")!.click();
    await vi.waitFor(() => expect(bar(page)).toBeNull(), { timeout: WALL_CEILING_MS });
    expect(isOn(sw(page, LOCAL, "files"))).toBe(false);
    expect(row(page, LOCAL, "files")!.textContent).toContain("夹具·停用");
  });

  it("重启没成 ⇒ 那一句留在块里，重画不丢", async () => {
    const fake = backend();
    const page = await loaded({ write: fake.write, restartBackend: vi.fn(async () => Promise.reject(new Error("夹具·停不下"))) });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(block(page, LOCAL).querySelector("[data-action=restart-backend]")).not.toBeNull(), { timeout: WALL_CEILING_MS });
    block(page, LOCAL).querySelector<HTMLButtonElement>("[data-action=restart-backend]")!.click();
    await vi.waitFor(() => expect(block(page, LOCAL).querySelector("[data-role=restart-failed]")).not.toBeNull(), { timeout: WALL_CEILING_MS });
    const more = await callTyped();
    callTyped.mockResolvedValue({ columns: [...more.columns, { machine: "gpu-01", said: "夹具·要更新", cells: [] }] });
    await refreshFeatures();
    expect(block(page, LOCAL).querySelector("[data-role=restart-failed]")).not.toBeNull();
  });

  it("没有功能登重启那一口 ⇒ 条上不给按钮", async () => {
    const fake = backend();
    const page = await loaded({ write: fake.write });
    sw(page, LOCAL, "files").click();
    await vi.waitFor(() => expect(bar(page)).not.toBeNull(), { timeout: WALL_CEILING_MS });
    expect(block(page, LOCAL).querySelector("[data-action=restart-backend]")).toBeNull();
  });
});
