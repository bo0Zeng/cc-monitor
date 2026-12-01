/**
 * 手机线上类型的生成器（`tests/scripts/gen-kotlin-wire.mjs`）：一族（sealed interface）里各形是嵌套类，
 * 嵌套类的名在一族体内遮住同名的顶层类型与 Kotlin 标准名（`List` · `Map` · 别的生成类型）。
 * 判：一族体内对嵌套名的引用只许写成 `族.形`（或全名），不许裸写；集合 · 别的生成类型撞了名就写全名。
 * 夹具是测试里现写的几行 TS 声明，不是真导出；另跑一遍仓里真导出的那一份。
 * 另判按功能分份：只被一个功能的命令够到的类型落那个功能那一份，几个功能共用 · 谁都够不到的落公共那一份。
 */
import { describe, expect, it } from "vitest";
// @ts-expect-error 纯 JS 脚本，没有类型声明
import { commandParts, commandsFrom, contractConsts, declsFrom, featureOfTypes, kotlinTypes, loadDecls, rustFieldWidths, rustFloatFields } from "../../scripts/gen-kotlin-wire.mjs";
import { sourceFiles } from "../../test-support/production-sources";

/** 每一族体内裸写的嵌套名（声明那一处除外）：`族: 名 @ 那一行`。 */
function shadowed(kt: string): string[] {
  const out: string[] = [];
  for (const m of kt.matchAll(/^sealed interface (\w+)[^\n]*\{\n([\s\S]*?)^\}$/gm)) {
    const [, fam, body] = m;
    const clean = body.replace(/\/\*\*[\s\S]*?\*\//g, "").replace(/"(?:[^"\\]|\\.)*"/g, '""');
    const nested = [...clean.matchAll(/^ {4}(?:data class|class|data object) (\w+)/gm)].map((x) => x[1]);
    for (const n of nested) {
      for (const line of clean.split("\n")) {
        if (new RegExp(`(?<![\\w.])(?<!(?:class|object) )${n}\\b`).test(line)) out.push(`${fam}: ${n} @ ${line.trim()}`);
      }
    }
  }
  return out;
}

describe("一族体内不被嵌套名遮住", () => {
  it("形叫 List · Map · 同名生成类型 ⇒ 体内那几处写全名", () => {
    const decls = declsFrom([
      `export type Blk = { "t": "list", items: Array<Blk>, } | { "t": "map", m: Record<string, string>, } | { "t": "p", k: Array<Word>, };`,
      `export type Word = string | Node;`,
      `export type Node = { "t": "b", x: string, } | { "t": "i", x: string, };`,
    ]);
    const kt: string = kotlinTypes(decls, new Map());
    expect(shadowed(kt)).toEqual([]);
    expect(kt).toContain("kotlin.collections.List<");
    expect(kt).toContain("kotlin.collections.Map<");
    expect(kt).toMatch(/val value: [\w.]+\.gen\.Node,/);
    expect(kt).toMatch(/\{ [\w.]+\.gen\.Node\.ADAPTER \}/);
  });

  it("没撞名的一族照旧写短名", () => {
    const decls = declsFrom([`export type Box = { "t": "one", xs: Array<string>, } | { "t": "two" };`]);
    const kt: string = kotlinTypes(decls, new Map());
    expect(kt).toContain("val xs: List<String>,");
    expect(kt).not.toContain("kotlin.collections.");
  });

  it("形名撞了一族骨架要用的名（String · Ordered …）⇒ 生成不了，报出是哪一族哪一形", () => {
    const decls = declsFrom([`export type Bad = { "t": "string", x: string, } | { "t": "b" };`]);
    expect(() => kotlinTypes(decls, new Map())).toThrow(/Bad\.String/);
  });

  it("仓里真导出的那一份：每一族体内都没有裸写的嵌套名", () => {
    expect(shadowed(kotlinTypes(loadDecls(), rustFloatFields()))).toEqual([]);
  });
});

describe("Rust 格宽照类型读，不看可见性", () => {
  const ts = "#[derive(Serialize, TS)]\n";
  const widths = (src: string): Map<string, Set<string>> => rustFieldWidths([src]);
  const of = (w: Map<string, Set<string>>, name: string): string[] => [...(w.get(name) ?? [])];

  it("pub · pub(crate) · pub(super) · pub(in …) · 不写，格宽都读到", () => {
    const w = widths(
      [
        `${ts}pub struct A {\n    pub n: u32,\n}`,
        `${ts}pub(crate) struct B {\n    pub(crate) n: u32,\n    pub(crate) big: u64,\n}`,
        `${ts}pub(super) struct C {\n    pub(super) x: f64,\n}`,
        `${ts}pub(in crate::x) struct D {\n    n: Option<u16>,\n}`,
        `${ts}struct E {\n    n: Vec<i32>,\n}`,
        `${ts}pub(crate) enum F {\n    One { n: u8 },\n}`,
      ].join("\n\n"),
    );
    expect(of(w, "A")).toContain("i:n");
    expect(of(w, "B")).toEqual(expect.arrayContaining(["i:n", "u:big"]));
    expect(of(w, "C")).toContain("x");
    expect(of(w, "D")).toContain("i:n");
    expect(of(w, "E")).toContain("i:n");
    expect(of(w, "F")).toContain("i:n");
  });

  it("`pub(crate)` 的 flatten 格把被铺进来那个类型的格宽带上", () => {
    const w = widths(
      `${ts}pub(crate) struct Outer {\n    #[serde(flatten)]\n    pub(crate) inner: Inner,\n}\n\n${ts}pub(crate) struct Inner {\n    pub(crate) n: u32,\n}`,
    );
    expect(of(w, "Outer")).toContain("i:n");
  });

  it("没派生 TS 的类型不读", () => {
    expect(widths(`#[derive(Serialize)]\npub(crate) struct G {\n    n: u32,\n}`).has("G")).toBe(false);
  });

  it("仓里真的一个 `pub(crate)` 带 u32 的线上类型（SetLaunched.started）⇒ 生成物里是 Int", () => {
    const kt: string = kotlinTypes(loadDecls(), rustFloatFields());
    const body = kt.match(/^data class SetLaunched\(\n([\s\S]*?)^\)/m)?.[1] ?? "";
    expect(body).toContain("val started: Int,");
  });
});

describe("按功能分份：类型落只够到它的那个功能那一份", () => {
  const table = (rows: string, refusal = "") =>
    commandsFrom(`export interface TypedCommands {\n${rows}}\n\nexport interface RefusalData {\n${refusal}}\n`);

  it("合成夹具：只一个功能够到 ⇒ 那一份；两个功能够到 · 谁都够不到 ⇒ 公共", () => {
    const decls = declsFrom([
      "export type AReq = { x: Shared };",
      "export type AReply = { y: Deep };",
      "export type Deep = { z: string };",
      "export type BReq = { s: Shared };",
      "export type BReply = { n: number };",
      "export type BGone = { why: string };",
      "export type Shared = { k: string };",
      "export type Frame = { kind: string };",
    ]);
    const owner = featureOfTypes(
      decls,
      new Map([
        ["a", table('  "a-do": { req: AReq; reply: AReply; code: "bad_args" };\n')],
        ["b", table('  "b-do": { req: BReq; reply: BReply; code: "bad_args" | "gone" };\n', '  "b-do": { "gone": BGone };\n')],
      ]),
    );
    expect(Object.fromEntries(owner)).toEqual({
      AReq: "a",
      AReply: "a",
      Deep: "a",
      BReq: "b",
      BReply: "b",
      BGone: "b",
      Shared: null,
      Frame: null,
    });
  });

  it("仓里那几份：每份 gen/<功能>/Generated.kt 的顶层类型只归那个功能，公共那一份里的都不归哪一个", () => {
    const gen = "src/mobile/core-wire/src/main/kotlin/com/ccmonitor/mobile/core/wire/gen";
    const parts = commandParts();
    const owner: Map<string, string | null> = featureOfTypes(
      loadDecls(),
      new Map([...parts].map(([f, raw]: [string, string]) => [f, commandsFrom(raw)])),
    );
    const top = (text: string): string[] =>
      [...text.matchAll(/^(?:data class|class|sealed interface|enum class|data object|object|typealias|value class) (\w+)/gm)].map(
        (m) => m[1],
      );
    const bad: string[] = [];
    let seen = 0;
    for (const { file, text } of sourceFiles(gen, { ext: "Generated.kt", generated: true })) {
      const f = file.slice(gen.length + 1).split("/");
      if (f.length === 1) {
        for (const n of top(text)) if (owner.has(n) && owner.get(n) !== null) bad.push(`gen/Generated.kt: ${n} 归 ${owner.get(n)}`);
        continue;
      }
      expect(parts.has(f[0]), `gen/${f[0]}/ 不是一个有命令表的功能`).toBe(true);
      for (const n of top(text)) {
        seen++;
        if (owner.get(n) !== f[0]) bad.push(`gen/${f[0]}: ${n} 归 ${owner.get(n) ?? "公共"}`);
      }
    }
    expect(seen, "功能那几份里一个类型都没认出 —— 读法坏了").toBeGreaterThan(300);
    expect(bad).toEqual([]);
  });

  it("仓里那几份：同一个包里各份的 JVM 门面类名两两不同（都叫 Generated.kt，不写 @file:JvmName 就都是 GeneratedKt、编不过）", () => {
    const gen = "src/mobile/core-wire/src/main/kotlin/com/ccmonitor/mobile/core/wire/gen";
    const facade = new Map<string, string[]>();
    for (const { file, text } of sourceFiles(gen, { ext: "Generated.kt", generated: true })) {
      const named = /^@file:JvmName\("(\w+)"\)$/m.exec(text);
      const name = named ? named[1] : "GeneratedKt";
      facade.set(name, [...(facade.get(name) ?? []), file.slice(gen.length + 1)]);
    }
    expect([...facade.values()].flat().length, "一份 Generated.kt 都没读到 —— 读法坏了").toBeGreaterThan(1);
    expect([...facade].filter(([, files]) => files.length > 1)).toEqual([]);
  });
});

describe("契约常量（judgment-rules.ts ⇒ Generated.kt）", () => {
  // 现写的一份原文（同 `render_judgment_rules` 写出的那几行的形）。
  const rules = [
    'export const LOCAL = "<local>";',
    "export const SEEN_KEEP_MS = 2592000000;",
    'export const PUT_NO_RECEIPT: readonly string[] = ["offline","unsure","doing"];',
    'export const PUT_READ_LIST: readonly string[] = ["cut"];',
    "export const PUT_WAIT_MS = 20000;",
  ];
  const kt = (lines: string[]): string => contractConsts(lines.join("\n") + "\n");

  it("字符串 · 整数 · 字符串数组三种型各照样写出", () => {
    const out = kt(rules);
    expect(out).toContain('const val LOCAL: String = "<local>"\n');
    expect(out).toContain("const val SEEN_KEEP_MS: Long = 2592000000L\n");
    expect(out).toContain("const val PUT_WAIT_MS: Long = 20000L\n");
    expect(out).toContain('val PUT_NO_RECEIPT: List<String> = listOf("offline", "unsure", "doing")\n');
    expect(out).toContain('val PUT_READ_LIST: List<String> = listOf("cut")\n');
  });

  it("缺一个 ⇒ 报错，说是哪一个", () => {
    expect(() => kt(rules.filter((l) => !l.includes("PUT_READ_LIST")))).toThrow(/PUT_READ_LIST/);
  });

  it("型不对（数组那一格写成字符串）⇒ 报错", () => {
    expect(() => kt(rules.map((l) => (l.includes("PUT_NO_RECEIPT") ? 'export const PUT_NO_RECEIPT = "offline";' : l)))).toThrow(/PUT_NO_RECEIPT/);
  });
});
