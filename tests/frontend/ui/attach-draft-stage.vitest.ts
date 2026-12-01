/**
 * 附件字节交壳（`attach_stage`）：原样字节交 `invoke`；没成是壳命令那一形（`Failed`：码 · 一句 · 复制详情），
 * 附件那一格拿到的就是壳写的那一句与复制详情，不按通道三层解。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { channelIo } from "../../../src/frontend/ui/features/sessions/record/attach-draft";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { detailOf, saidOf } from "../../../src/frontend/ui/kit/detail";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;

beforeEach(() => {
  invokeMock.mockReset();
});

describe("attach_stage", () => {
  it("字节原样交 invoke，回的路径原样交出", async () => {
    invokeMock.mockResolvedValueOnce("/h/.cc-monitor/staging/ab.part");
    const at = await channelIo(LOCAL).stage(new Blob([new Uint8Array([0, 1, 255])]));
    expect(at).toBe("/h/.cc-monitor/staging/ab.part");
    const [cmd, body] = invokeMock.mock.calls[0] as [string, unknown];
    expect(cmd).toBe("attach_stage");
    expect(body).toBeInstanceOf(Uint8Array);
    expect(Array.from(body as Uint8Array)).toEqual([0, 1, 255]);
  });

  it("没成 ⇒ 那一句与复制详情就是壳写的那一份", async () => {
    const failed = { code: "fallback", said: "壳写的那一句", detail: "时刻：…\n命令：attach_stage" };
    invokeMock.mockRejectedValueOnce(failed);
    const e = await channelIo(LOCAL)
      .stage(new Blob([new Uint8Array([1])]))
      .catch((x: unknown) => x);
    expect([saidOf(e), detailOf(e)]).toEqual([failed.said, failed.detail]);
  });
});
