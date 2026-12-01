/**
 * S4b-3b-3：`componentSources` 自身的测试。
 *
 * 它是那几条源码级守卫的地基 —— 地基空转的话，守卫会**全绿地失效**，
 * 而这正是提醒的那种病。
 */
import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { componentSources } from "./component-sources";
import { nonEmpty } from "./non-empty";
import { REPO_ROOT } from "./repo-root";
import { stripComments } from "./strip-comments";

describe("componentSources", () => {
  it("★ 一个前缀能收到**多个**文件（这就是「扩到组件级」的全部意义）", () => {
    // `machine` 前缀今天真实覆盖好几个组件文件。写死单文件名的老守卫只看得见其中一个。
    const files = componentSources("features/machines/settings", "machine").map((f) => f.file);
    expect(files.length).toBeGreaterThan(1);
    expect(files).toContain("machine-card.ts");
    expect(files).toContain("machine-aliases.ts");
  });

  it("排除测试文件（否则守卫会扫到自己的断言字符串，恒红或恒绿都可能）", () => {
    for (const f of componentSources("features/bus/views", "cc-bus")) {
      expect(f.file).not.toMatch(/\.vitest\.|\.test\./);
    }
  });

  it("前缀没匹配到任何文件时返回空数组（调用方须自检，见各守卫）", () => {
    expect(componentSources("settings", "根本没有这个组件")).toEqual([]);
  });

  it("剥注释只经共用那一份：交出的代码 == `stripComments(原文, \"ts\")`（块注释 · 行尾注释都剥掉）", () => {
    const files = componentSources("features/machines/settings", "machine");
    nonEmpty(files);
    for (const f of files) {
      const raw = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/features/machines/settings", f.file), "utf8");
      expect(f.code, f.file).toBe(stripComments(raw, "ts"));
    }
  });

  it("返回的 code 已剥注释（守卫不必再剥一遍）", () => {
    const hooks = componentSources("features/bus/views", "cc-bus-section");
    nonEmpty(hooks);
    // 文件头注是 `//` 开头的整行，剥完不该还在
    expect(hooks[0]!.code.split("\n").some((l) => l.trimStart().startsWith("//"))).toBe(
      false,
    );
  });
});
