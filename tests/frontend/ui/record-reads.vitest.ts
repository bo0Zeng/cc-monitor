/**
 * 记录读面（`src/frontend/ui/features/sessions/record/record-reads.ts`）交不交「折起那一行」那份声明。
 *
 * | 性质 | 判据 |
 * |---|---|
 * | 按偏移取一段 · 按行号取一段带声明；声明就是 `src/shared/views/folded-record.json` 那一份，放在 `chan_call` 的 `view` 那一格、不进载荷 | 「带声明」那一条 |
 * | 按记录 id 取回那一行不带声明（展开那一下要的就是全文） | 「不带声明」那一条 |
 * | 一页的行数不设上限（一页按字节算 1 MiB，短行能有几十万行）：拼页不把一页展开成实参（V8 的实参上限） | 「一页 20 万行」那一条 |
 *
 * 买不到：后端照声明裁得对不对（后端 `query::body::tests` 用同一份文件量）；monitor 那一跳把它搬进信封（`webview_tests` · `inbound_client_tests`）。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { readLines, readRange, readRecordById } from "../../../src/frontend/ui/features/sessions/record/record-reads";
import { REPO_ROOT } from "../../test-support/repo-root";
import { chanArgsJson, chanReply, type ChanCallArgs } from "../../test-support/chan-fake";
import { copyText } from "../../../src/frontend/ui/copy-table";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;
const FOLDED = JSON.parse(readFileSync(resolve(REPO_ROOT, "src/shared/views/folded-record.json"), "utf8")) as unknown;

const line = (seq: number, id: string) => ({
  session_id: "s",
  path: "/p/s.jsonl",
  seq,
  cwd: null,
  record: { id },
});

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation((_cmd: string, args: ChanCallArgs) =>
    Promise.resolve(
      args.op === "history-page"
        ? chanReply({ lines: [line(3, "r3")], next: 90, nextSeq: 4, eof: true })
        : chanReply({ from: 0, next: 1, eof: true, lines: [line(0, "r0")] }),
    ),
  );
});

const calls = (): ChanCallArgs[] => invokeMock.mock.calls.map((c) => c[1] as ChanCallArgs);

describe("记录读面：折起那一行的声明", () => {
  it("那份声明就是省掉工具入参 · 结果正文 · 逐段改动 · 一步展开那一格", () => {
    expect(FOLDED).toEqual({
      omit: {
        record: [
          "blocks[type=tool_use].input",
          "blocks[type=tool_result].content",
          "results.*.patch",
          "steps.*.body",
        ],
      },
    });
  });

  it("★ 按偏移取一段 · 按行号取一段：带声明（`view` 那一格，不进载荷）", async () => {
    await readRange("<local>", "/p/s.jsonl", 0, 90, 3);
    await readLines("<local>", "/p/s.jsonl", 0, undefined, 5_000);
    const [page, lines] = calls();
    expect([page.op, lines.op]).toEqual(["history-page", "history-lines"]);
    expect(page.view).toEqual(FOLDED);
    expect(lines.view).toEqual(FOLDED);
    expect(Object.keys(chanArgsJson(page) as object).sort()).toEqual(["offset", "path", "seq", "until"]);
  });

  it("★ 按行号取回那一行、认 id：不带声明（要的就是全文）；不知道行号 ⇒ 说索引未就绪、不问", async () => {
    const factsOf = vi.fn((seq: number) => (seq === 3 ? { o: 40, n: 50 } : undefined));
    const rec = await readRecordById("<local>", "/p/s.jsonl", { factsOf }, { id: "r3", seq: 3 });
    expect(rec).toEqual({ id: "r3" });
    const [page] = calls();
    expect([page.op, page.view]).toEqual(["history-page", null]);
    expect(chanArgsJson(page)).toMatchObject({ offset: 40, until: 90, seq: 3 });
    invokeMock.mockClear();
    await expect(readRecordById("<local>", "/p/s.jsonl", { factsOf }, { id: "r3", seq: undefined })).rejects.toThrow(copyText("recordReads.byId.notIndexed"));
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("一页 20 万行（合成的短行）：拼页不抛，行一条不少", async () => {
    const n = 200_000;
    const many = Array.from({ length: n }, (_, i) => line(i, `r${i}`));
    invokeMock.mockImplementation(() => Promise.resolve(chanReply({ lines: many, next: 90, nextSeq: n, eof: true })));
    const rows = await readRange("<local>", "/p/s.jsonl", 0, 90, 0);
    expect(rows.length).toBe(n);
    expect(rows[n - 1].seq).toBe(n - 1);
  });
});
