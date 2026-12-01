/**
 * 截图台架只截点名的场景文件（`run.mjs --from <文件…>`）：
 * ① 参数照 `plan.py <仓根> --shots` 印的那一行收（`PLAN-SHOTS:` 打头照收 · `all` ＝ 全部 · 空 ＝ 一张不截 · 整行一个参数也拆得开）；
 * ② 场景归哪份文件只住 `scenes/index.ts` 那一张表：每个场景恰好归一份文件；表里的文件 ＋ 文件窗口那一份 == 门禁影响表的截图组
 *    （`--from` 认得的就是截图组那几份）；
 * ③ 按文件筛出的正是那份文件导出的那几个；截图组里没有的文件名报出来（`run.mjs` 照它退 2）。
 */
import { describe, expect, it } from "vitest";
// @ts-expect-error 台架脚本是 .mjs、没有类型
import { FILEWIN_FILE, parseFrom, shotFiles, unknownFiles } from "./from.mjs";
import { REPO_ROOT } from "../test-support/repo-root.ts";

describe("--from 的参数", () => {
  it("★ 文件列表照收；`PLAN-SHOTS:` 前缀去掉；`all` ⇒ 全部（null）；空 ⇒ 一张不截；整行一个参数也拆得开", () => {
    expect(parseFrom(["scenes/acct.ts", "filewin.mjs"])).toEqual(["scenes/acct.ts", "filewin.mjs"]);
    expect(parseFrom(["PLAN-SHOTS:", "scenes/acct.ts"])).toEqual(["scenes/acct.ts"]);
    expect(parseFrom(["PLAN-SHOTS: scenes/acct.ts scenes/main.ts"])).toEqual(["scenes/acct.ts", "scenes/main.ts"]);
    expect(parseFrom(["PLAN-SHOTS:", "all"])).toBeNull();
    expect(parseFrom(["all"])).toBeNull();
    expect(parseFrom(["PLAN-SHOTS:"])).toEqual([]);
    expect(parseFrom([])).toEqual([]);
  });

  it("★ 截图组里没有的文件名报出来；文件窗口那一份认得", () => {
    const known: string[] = shotFiles(REPO_ROOT);
    expect(known).toContain(FILEWIN_FILE);
    expect(unknownFiles(["scenes/zz-none.ts", "scenes/acct.ts", FILEWIN_FILE], known)).toEqual(["scenes/zz-none.ts"]);
    expect(unknownFiles(null, known)).toEqual([]);
  });
});

describe("场景归哪份文件", () => {
  it("★ 每个场景恰好归一份文件；表里的文件 ＋ 文件窗口那一份 == 截图组", async () => {
    const { SCENES, SCENE_FILES } = await import("./scenes");
    const owners = new Map<string, string[]>();
    for (const [file, scenes] of SCENE_FILES) for (const s of scenes) owners.set(s.id, [...(owners.get(s.id) ?? []), file]);
    const bad = SCENES.filter((s) => owners.get(s.id)?.length !== 1).map((s) => `${s.id}：${owners.get(s.id)?.join(" · ") ?? "不归任何一份"}`);
    expect(bad).toEqual([]);
    expect(owners.size).toBe(SCENES.length);
    expect([...SCENE_FILES.map(([f]) => f), FILEWIN_FILE].sort()).toEqual([...shotFiles(REPO_ROOT)].sort());
  });

  it("★ 表里每份文件那一格 == 那份文件导出的全部 `*_SCENES`（新导出一组忘了登进表 ⇒ 红）", async () => {
    const { SCENE_FILES } = await import("./scenes");
    const bad: string[] = [];
    for (const [file, scenes] of SCENE_FILES) {
      const mod = (await import(`./${file}`)) as Record<string, unknown>;
      const exported = Object.entries(mod)
        .filter(([k, v]) => k.endsWith("_SCENES") && Array.isArray(v))
        .flatMap(([, v]) => (v as { id: string }[]).map((s) => s.id));
      const got = scenes.map((s) => s.id);
      if ([...exported].sort().join("\n") !== [...got].sort().join("\n")) bad.push(`${file}：导出 ${exported.length} 个，表里 ${got.length} 个`);
    }
    expect(bad).toEqual([]);
  });

  it("★ 按文件筛出的正是那份文件导出的；文件窗口那一份不带网页场景；不点名 ⇒ 全部", async () => {
    const { scenesFrom, SCENES } = await import("./scenes");
    const { ACCT_SCENES } = await import("./scenes/acct");
    const { SAID_EDIT_SCENES } = await import("./scenes/said-edit");
    expect(scenesFrom(["scenes/acct.ts"]).map((s) => s.id)).toEqual(ACCT_SCENES.map((s) => s.id));
    expect(scenesFrom(["scenes/said-edit.ts"]).map((s) => s.id)).toEqual(SAID_EDIT_SCENES.map((s) => s.id));
    expect(scenesFrom([FILEWIN_FILE])).toEqual([]);
    expect(scenesFrom([])).toEqual([]);
    expect(scenesFrom(null)).toBe(SCENES);
  });
});
