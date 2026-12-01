/**
 * 生产 TS 源码里的取文调用点（`copyText("…", { 名: 值, … })`）：用 TypeScript 编译器读（同 `rust-refs.ts` · `kotlin-refs.ts` 一排）。
 * 两个读者：文案表 ↔ 代码两向相等（`copy-table.vitest.ts`）· C-W18「原话不上句子」按值认原话型占位（`copy-rules.vitest.ts`）。
 */
import ts from "typescript";

import { productionTsFiles } from "../test-support/production-sources.ts";
import type { Ref } from "./copy-support.ts";
import { RAW_VAR } from "./rust-refs.ts";

/**
 * 一个参数的值是不是下层原话（TS 那一侧，错误变量名与 Rust 同一组 `RAW_VARS`）：错误值直接变成字串的
 * `String(e)` · `e.message` · `(e as Error).message` · `e.toString()` · `` `${e}` ``，错误值本身当占位值，
 * 以及值里出现 `stderr` · `stdout` 这个名字的（`r.stderr` · `stdoutTail`）。`saidOf(e)` · `failSaid(…)` 这类经 kit 取那一句的不算。
 */
export function isRawValueTs(v: string): boolean {
  const t = v.trim();
  return (
    new RegExp(`^${RAW_VAR}$`).test(t) ||
    new RegExp(`\\bString\\(\\s*${RAW_VAR}\\s*\\)`).test(t) ||
    new RegExp(`(?:\\b${RAW_VAR}|\\(\\s*${RAW_VAR}\\s+as\\s+\\w+\\s*\\))\\.(?:message\\b|toString\\(\\))`).test(t) ||
    new RegExp(`\\$\\{\\s*${RAW_VAR}\\s*\\}`).test(t) ||
    /\b(?:stderr|stdout)(?:[A-Z_]\w*)?\b/.test(t)
  );
}

/** 取文口自己住的文件：它里头的 `copyText` 是定义，不是引用。 */
export const TS_HOME = "src/frontend/ui/copy-table.ts";
export const TS_FN = "copyText";

/** 用 TypeScript 编译器读一份源码里的全部 `copyText` 调用点。 */
export function refsIn(file: string, text: string): { refs: Ref[]; problems: string[] } {
  const refs: Ref[] = [];
  const problems: string[] = [];
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const at = (n: ts.Node): string => `${file}:${sf.getLineAndCharacterOfPosition(n.getStart()).line + 1}`;
  const visit = (n: ts.Node): void => {
    if (ts.isImportSpecifier(n) && (n.propertyName ?? n.name).text === TS_FN && n.propertyName)
      problems.push(`${at(n)}：把 ${TS_FN} 改名导入 —— 改了名的调用本判据看不见`);
    if (ts.isIdentifier(n) && n.text === TS_FN && file !== TS_HOME) {
      const parent = n.parent;
      const isCallee = ts.isCallExpression(parent) && parent.expression === n;
      const isImport = ts.isImportSpecifier(parent);
      if (!isCallee && !isImport) problems.push(`${at(n)}：${TS_FN} 被当值用了（不是直接调用）—— 本判据看不见它会被拿去取哪条`);
    }
    if (ts.isCallExpression(n) && ts.isIdentifier(n.expression) && n.expression.text === TS_FN && file !== TS_HOME) {
      const [k, a] = n.arguments;
      if (!k || !(ts.isStringLiteral(k) || ts.isNoSubstitutionTemplateLiteral(k))) {
        problems.push(`${at(n)}：${TS_FN} 的 key 不是字面量`);
      } else {
        const args: string[] = [];
        const raw: string[] = [];
        if (a !== undefined) {
          if (!ts.isObjectLiteralExpression(a)) problems.push(`${at(n)}：${TS_FN} 的参数不是对象字面量`);
          else
            for (const prop of a.properties) {
              if ((ts.isPropertyAssignment(prop) || ts.isShorthandPropertyAssignment(prop)) && !ts.isComputedPropertyName(prop.name)) {
                const name = prop.name.getText(sf).replace(/^["']|["']$/g, "");
                args.push(name);
                // 简写 `{ e }` 的值就是那个名字本身。
                const value = ts.isPropertyAssignment(prop) ? prop.initializer.getText(sf) : prop.name.getText(sf);
                if (isRawValueTs(value)) raw.push(name);
              } else problems.push(`${at(n)}：${TS_FN} 的参数对象里有展开或计算属性名`);
            }
        }
        refs.push({ file: at(n), key: k.text, args, ...(raw.length ? { raw } : {}) });
      }
    }
    ts.forEachChild(n, visit);
  };
  visit(sf);
  return { refs, problems };
}

/** 生产 TS（`src/` 底下）的调用点：文件 · 调用点 · 读不了的写法。取文口自己那一份进文件列表、不进引用人群。 */
export function tsRefsOfTree(): { files: { file: string; text: string }[]; refs: Ref[]; problems: string[] } {
  const files = productionTsFiles("src");
  const all = files.filter((f) => new RegExp(`\\b${TS_FN}\\b`).test(f.text)).map((f) => refsIn(f.file, f.text));
  return { files, refs: all.flatMap((x) => x.refs), problems: all.flatMap((x) => x.problems) };
}
