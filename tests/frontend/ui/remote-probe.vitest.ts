/**
 * 「测试连接：界面把表单里（未保存的）那台配置交给本机后端，后端组拨号请求、拨一次」——
 * 界面那一侧：交过去的只是表单那一台（跳板照本机后端的机器表按名字找；问 `<local>` 的 `remote-probe`）。
 * 〔「进度不许倒退」〕进度边拨边推：先订 `probe-progress/<票>` 再问；每一格（后端写好的那一句 ＋ 四段）边收边交 `onCell`；
 * 结局是进度流的最后一格（可以晚于应答到）。停在哪一步、等多久算没结果由后端判（结局那一格说）。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import type { Host } from "../../../src/frontend/ui/generated/Host";

type Sink = (items: unknown[]) => void;
const fake = vi.hoisted(() => ({
  subs: [] as { origin: string; kind: string; sink: (items: unknown[]) => void; stopped: boolean }[],
  call: null as null | ((origin: string, op: string, body: Uint8Array) => Promise<Uint8Array>),
  order: [] as string[],
}));

vi.mock("../../../src/comms/inward/chan", async (orig) => {
  const real = await orig<typeof import("../../../src/comms/inward/chan")>();
  return {
    ...real,
    chan: {
      subscribe: vi.fn((origin: string, kind: string, _from: unknown, _want: number, sink: Sink) => {
        fake.order.push("subscribe");
        const rec = { origin, kind, sink, stopped: false };
        fake.subs.push(rec);
        return Promise.resolve({ want: () => {}, stop: () => (rec.stopped = true) });
      }),
      call: vi.fn((origin: string, op: string, body: Uint8Array) => {
        fake.order.push("call");
        return fake.call!(origin, op, body);
      }),
    },
  };
});

import { ChanError } from "../../../src/comms/inward/chan";
import { probeMachine } from "../../../src/frontend/ui/features/machines/remote-probe";
import { PROBE_PROGRESS_KIND } from "../../../src/frontend/ui/generated/shell-names";
import type { ProbeCell } from "../../../src/frontend/ui/generated/machines/ProbeCell";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";

const host = (over: Partial<Host>): Host => ({
  label: "devbox",
  host: "192.0.2.2",
  port: 22,
  user: "u",
  keyPath: "",
  addresses: [],
  jump: "",
  connect: true,
  ...over,
});
const segs = { resolve: "ok", connect: "ok", auth: "ok", ready: "ok" } as const;
const ok: ProbeCell = {
  said: copyText("beProbe.test.ok"),
  tone: "plain",
  segs,
  end: { backendHello: "版本 p5o · 能用 40 项、这台做不到 0 项 · 往返 3 毫秒", backendGaps: [], detail: null, hostKeyUnknown: null },
};
const dialing: ProbeCell = { said: "连接-甲", tone: "now", segs: { ...segs, resolve: "wait", connect: "wait", auth: "wait", ready: "wait" }, end: null };
let seq = 0;
const cell = (c: unknown): unknown => ({ t: "frame", seq: seq++, body: JSON.stringify(c) });
const push = (...cells: unknown[]): void => fake.subs[0]!.sink(cells.map(cell));
const overrun = (): ChanError =>
  new ChanError({ layer: "hop", at: { idx: 1, tag: "wait" }, reach: "Sent", why: "Overrun" });

beforeEach(() => {
  fake.subs.length = 0;
  fake.order.length = 0;
  fake.call = null;
  seq = 0;
});

describe("请求与进度", () => {
  it("先订 `<local>` 的进度流再问 remote-probe：表单那一台 ＋ 已保存的同名那一份 ＋ 跳板那一台 ＋ 同一张票；每一格边收边交", async () => {
    let body: unknown = null;
    const drawn: ProbeCell[] = [];
    fake.call = (origin, op, b) => {
      body = { origin, op, args: JSON.parse(new TextDecoder().decode(b)) };
      expect(drawn, "应答之前的那几格此刻就该画出来了").toEqual([]);
      push(dialing);
      expect(drawn).toEqual([dialing]);
      push(ok);
      return Promise.resolve(new TextEncoder().encode("null"));
    };
    const form = host({ host: "192.0.2.3", jump: "bastion" });
    const r = await probeMachine(form, (c) => drawn.push(c));
    expect(fake.order).toEqual(["subscribe", "call"]);
    const sub = fake.subs[0]!;
    expect(sub.origin).toBe(LOCAL);
    const ticket = sub.kind.slice(`${PROBE_PROGRESS_KIND}/`.length);
    expect(sub.kind).toBe(`${PROBE_PROGRESS_KIND}/${ticket}`);
    expect(body).toEqual({
      origin: LOCAL,
      op: "remote-probe",
      args: { ticket, machine: form },
    });
    expect(r).toEqual(ok);
    expect(sub.stopped, "结局到了就撤订").toBe(true);
  });

  it("首见确认卡上点了确认 ⇒ 那一枚随请求交过去（`confirmed_host_key`）；没确认 ⇒ 请求里没有这一格", async () => {
    const asked: unknown[] = [];
    fake.call = (_o, _op, b) => {
      asked.push(JSON.parse(new TextDecoder().decode(b)));
      push(ok);
      return Promise.resolve(new TextEncoder().encode("null"));
    };
    const form = host({});
    await probeMachine(form, () => {}, "SHA256:seen");
    expect(asked[0]).toMatchObject({ machine: form, confirmed_host_key: "SHA256:seen" });
    fake.subs.length = 0;
    await probeMachine(form, () => {});
    expect(asked[1]).not.toHaveProperty("confirmed_host_key");
  });

  it("结局那一格晚于应答到 ⇒ 等它", async () => {
    fake.call = () => {
      setTimeout(() => push(ok), 0);
      return Promise.resolve(new TextEncoder().encode("null"));
    };
    await expect(probeMachine(host({}), () => {})).resolves.toEqual(ok);
  });

  it("通道没成（本机后端不在 · 到点没回）⇒ 抛那一句人话", async () => {
    fake.call = () => {
      push(dialing);
      return Promise.reject(overrun());
    };
    const err = await probeMachine(host({}), () => {}).catch((e: unknown) => e);
    expect(err).toBeInstanceOf(Error);
    expect(fake.subs[0]!.stopped).toBe(true);
  });

  it("流在结局之前关了 / 丢了格 ⇒ 抛（说不清停在哪）", async () => {
    fake.call = () => {
      fake.subs[0]!.sink([{ t: "gap", fromSeq: 0, toSeq: 1 }]);
      return Promise.resolve(new TextEncoder().encode("null"));
    };
    await expect(probeMachine(host({}), () => {})).rejects.toThrow();
  });
});
