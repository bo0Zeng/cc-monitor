/**
 * 命令面板里没有两条同名的项（A2-17-12-2）：抽屉终端页那一条叫「看它的终端」（同右键），终端弹层那一条叫「终端名单」。
 */
import { describe, it, expect } from "vitest";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { copyTableEntries } from "../../test-support/copy-table-files";

const entries: Record<string, { zh?: string }> = copyTableEntries();

describe("命令面板项名", () => {
  it("main.cmd.* 的标题两两不同（Keywords 那几条是搜索词，不算）", () => {
    const seen = new Map<string, string[]>();
    for (const [k, v] of Object.entries(entries)) {
      if (!k.startsWith("main.cmd.") || k.endsWith("Keywords")) continue;
      seen.set(v.zh ?? "", [...(seen.get(v.zh ?? "") ?? []), k]);
    }
    expect([...seen.values()].filter((ks) => ks.length > 1)).toEqual([]);
  });

  it("两个「终端」：一条同会话头那一颗「终端」、一条「终端名单」", () => {
    expect(copyText("main.cmd.openTerminals")).not.toBe(copyText("mobDrawer.item.terminal"));
  });
});
