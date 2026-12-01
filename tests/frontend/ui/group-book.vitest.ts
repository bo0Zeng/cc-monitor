/**
 * 组的账（`group-book.ts`）：读只问本机 `groups-read`（带上要问的那几台）；组跟着组员走，没有「家」。
 *
 * | # | 判据 |
 * |---|---|
 * | B1 | ★ 读：本机那一问带着记下的每一台；读回来交给订的人；读失败 ⇒ 留着上一份 |
 * | B2 | 写：建组只向本机要 id（回整份记录；交那几条、名字后端起）· 进出组交本机 `sessions-batch move`（带那一组的记录与组员那台）· 改名 · 解散只交本机组 id（不带台表，本机自己定发给哪几片）· 固定问会话那台的注解 |
 * | B5 | 解散回后端分好的撤销那几问；撤销把它们原样交回本机 `sessions-batch`，有没成的 ⇒ 抛那一句 |
 * | B3 | 那台推 `changed {groups}` 连着来 ⇒ 合成一问 |
 * | B4 | 改名 · 解散有没送到的那几台 ⇒ 抛出、说出哪几台与为什么 |
 */
import { describe, it, expect, vi } from "vitest";
import { GroupBook, type GroupCall } from "../../../src/frontend/ui/features/sessions/group-book";
import type { GroupsRead } from "../../../src/frontend/ui/generated/sessions/GroupsRead";

const READ: GroupsRead = {
  groups: [{ id: "g1", kind: "user", can: { rename: { can: "yes" }, dissolve: { can: "yes" }, nest: { can: "yes" } }, name: "开发", title: "开发", made: 1, named: 1, known: { is: "now" } as never, depth: 1, into: [], members: [], counts: [] }],
  pinned: [],
  machines: [],
  bar: [],
};

const G9 = { id: "g9", name: "新", made: 2, named: 2 };

function book(answer: (cmd: string, req: unknown) => unknown): { b: GroupBook; calls: Array<[string, string, unknown]> } {
  const calls: Array<[string, string, unknown]> = [];
  const call: GroupCall = async (origin, cmd, req) => {
    calls.push([origin, cmd, req]);
    const r = answer(cmd, req);
    if (r instanceof Error) throw r;
    return r as never;
  };
  return { b: new GroupBook(call, 5), calls };
}

function writes(answerOp: (op: string) => unknown): ReturnType<typeof book> {
  return book((cmd, req) => {
    if (cmd === "groups-read") return READ;
    if (cmd === "history-annotate") return { entry: {}, prev_title: null };
    if (cmd === "sessions-batch") return { failed: false, said: "S", results: [], lines: [], copyDetail: "", windows: [], undo: [] };
    return answerOp((req as { op: string }).op);
  });
}

const sent = (missed: Array<{ origin: string; why: string }> = [], undo: unknown[] = []) => ({ is: "sent", id: "g1", missed, undo });

describe("组的账", () => {
  it("B1 读：本机一问、不带名单（它照自己的机器表问到各台）；读失败留着上一份", async () => {
    let fail = false;
    const { b, calls } = book(() => (fail ? new Error("本机后端没答") : READ));
    const seen: Array<GroupsRead | null> = [];
    b.subscribe(() => seen.push(b.read()));
    await b.again();
    expect(calls).toEqual([["<local>", "groups-read", {}]]);
    expect(b.read()).toEqual(READ);
    expect(seen).toEqual([READ]);
    fail = true;
    await b.again();
    expect(b.read()).toEqual(READ);
  });

  it("B2 写：建组只要 id（名字后端起）、进出组交本机 sessions-batch、改名解散只交本机组 id、固定问会话那台", async () => {
    const { b, calls } = writes((op) =>
      op === "make_for" ? { is: "made", ...G9 } : sent(),
    );
    expect(await b.makeFor([{ machine: "devbox", sid: "s1" }])).toEqual(G9);
    await b.move("devbox", "s1", G9, null);
    await b.move("<local>", "s2", null, "g1");
    await b.rename("g1", "改");
    await b.dissolve("g1");
    await b.pin("<local>", "s2", true);
    expect(calls.filter((c) => c[1] !== "groups-read")).toEqual([
      ["<local>", "groups-write", { op: "make_for", items: [{ machine: "devbox", sid: "s1" }] }],
      ["<local>", "sessions-batch", { op: { move: { join: G9, leave: null } }, items: [{ machine: "devbox", sid: "s1" }] }],
      ["<local>", "sessions-batch", { op: { move: { join: null, leave: "g1" } }, items: [{ machine: "<local>", sid: "s2" }] }],
      ["<local>", "groups-write", { op: "rename", id: "g1", name: "改" }],
      ["<local>", "groups-write", { op: "dissolve", id: "g1" }],
      ["<local>", "history-annotate", { sid: "s2", patch: { pinned: true } }],
    ]);
  });

  it("B3 连着来的推送合成一问", async () => {
    vi.useFakeTimers();
    try {
      const { b, calls } = book(() => READ);
      await b.again();
      calls.length = 0;
      b.poke();
      b.poke();
      b.poke();
      await vi.advanceTimersByTimeAsync(10);
      expect(calls).toEqual([["<local>", "groups-read", {}]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("B4 改名 · 解散有没送到的 ⇒ 抛出、说出哪几台", async () => {
    const { b } = writes(() => sent([{ origin: "laptop", why: "absent" }]));
    await expect(b.rename("g1", "改")).rejects.toThrow(/laptop.*absent/);
    await expect(b.dissolve("g1")).rejects.toThrow(/laptop/);
  });

  it("B5 解散回撤销那几问；撤销原样交回本机 sessions-batch（同一个 id）", async () => {
    const back = { op: { move: { join: { id: "g1", name: "开发", made: 1, named: 1 }, leave: null } }, items: [{ machine: "devbox", sid: "s1" }] };
    const { b, calls } = writes(() => sent([], [back]));
    const undo = await b.dissolve("g1");
    expect(undo).toEqual([back]);
    calls.length = 0;
    await b.replay(undo);
    expect(calls.filter((c) => c[1] !== "groups-read")).toEqual([["<local>", "sessions-batch", back]]);
    const refused = book((cmd) => (cmd === "sessions-batch" ? { failed: true, said: "那台没放回", results: [], lines: [], copyDetail: "", windows: [], undo: [] } : READ));
    await expect(refused.b.replay([back as never])).rejects.toThrow(/那台没放回/);
  });
});
