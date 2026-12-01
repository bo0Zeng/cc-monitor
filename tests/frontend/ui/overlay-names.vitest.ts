/**
 * **浮层名：登记的与打开的两向相等**（`overlay-router`）。浮层名是各功能在自己的接线里登的字符串，
 * 写错只在点到时由路由当场抛；这里在源码上判。
 */
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { sourceFiles } from "../../test-support/production-sources.ts";

const UI = "src/frontend/ui";

/**
 * 浮层名是各功能在自己的接线里登的字符串（`overlay-router.ts`），写错只在点到时由路由当场抛；这里在源码上判两向相等。
 * 路由只许经 `overlays` 这个名字拿：解构 · 对象字面量里的简写 `{ overlays }`（宿主就这样交）· 接口字段 · `const overlays = new OverlayRouter()`；
 * 名字只许是字符串字面量。别的用法（另起别名 · 当实参传走 · 变量当名字 · 别的变量名接 `new OverlayRouter()` · 方括号取 `["overlays"]` ·
 * import 时给 `OverlayRouter` 改名）记成认不出 ⇒ 红：扫不全就不绿。
 * 浮层名改回类型联合（编译器挡）的那一天删这一组。
 */
function overlayUses(files: readonly { file: string; text: string }[]): { registered: string[]; opened: string[]; faults: string[] } {
  const registered: string[] = [];
  const opened: string[] = [];
  const faults: string[] = [];
  for (const { file, text } of files) {
    const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true);
    const at = (n: ts.Node): string => `${file}:${sf.getLineAndCharacterOfPosition(n.getStart(sf)).line + 1}`;
    /** `r` 是拿到路由的那个式子（`overlays` 或 `x.overlays`）：它只许是 `register` / `open` / `toggle` 的接收者。 */
    const call = (r: ts.Expression): boolean => {
      const pa = r.parent;
      if (!ts.isPropertyAccessExpression(pa) || pa.expression !== r) return false;
      const c = pa.parent;
      const verb = pa.name.text;
      if (!ts.isCallExpression(c) || c.expression !== pa || !["register", "open", "toggle"].includes(verb)) return false;
      const [name] = c.arguments;
      const want = verb === "register" ? 2 : 1;
      if (c.arguments.length !== want || !name || !ts.isStringLiteral(name)) faults.push(`${at(c)} 浮层名不是字面量或实参个数不对：${c.getText(sf).slice(0, 60)}`);
      else (verb === "register" ? registered : opened).push(name.text);
      return true;
    };
    const visit = (n: ts.Node): void => {
      if (ts.isStringLiteral(n) && n.text === "overlays" && !ts.isImportDeclaration(n.parent)) faults.push(`${at(n)} 方括号取路由`);
      if (ts.isImportSpecifier(n) && n.propertyName?.text === "OverlayRouter") faults.push(`${at(n)} OverlayRouter 改了名`);
      if (ts.isNewExpression(n) && ts.isIdentifier(n.expression) && n.expression.text === "OverlayRouter") {
        const d = n.parent;
        if (!ts.isVariableDeclaration(d) || !ts.isIdentifier(d.name) || d.name.text !== "overlays") faults.push(`${at(n)} 路由没接在 overlays 这个名字上`);
      }
      if (ts.isIdentifier(n) && n.text === "overlays") {
        const p = n.parent;
        const ok =
          (ts.isPropertyAccessExpression(p) && p.name === n ? call(p) : call(n)) ||
          (ts.isBindingElement(p) && p.name === n && p.propertyName === undefined) ||
          (ts.isVariableDeclaration(p) && p.name === n && p.initializer !== undefined && ts.isNewExpression(p.initializer)) ||
          ts.isShorthandPropertyAssignment(p) ||
          (ts.isPropertySignature(p) && p.name === n);
        if (!ok) faults.push(`${at(n)} 浮层路由的用法认不出：${p.getText(sf).slice(0, 60)}`);
      }
      ts.forEachChild(n, visit);
    };
    visit(sf);
  }
  return { registered, opened, faults };
}

/** 两向相等那三问：同一个名字登了两次 · 打开的名字没登过（写错了）· 登了却没人打开；各交出犯了的那几个名字。 */
function mismatch({ registered, opened }: { registered: readonly string[]; opened: readonly string[] }): { twice: string[]; unregistered: string[]; unopened: string[] } {
  return {
    twice: registered.filter((n, i) => registered.indexOf(n) !== i),
    unregistered: [...new Set(opened)].filter((n) => !registered.includes(n)),
    unopened: registered.filter((n) => !opened.includes(n)),
  };
}

describe("浮层名", () => {
  it("★ 界面源码里登的浮层名与打开的两向相等、只登一次，路由的用法都认得出", () => {
    const uses = overlayUses(sourceFiles(UI, { ext: ".ts" }));
    expect(uses.faults).toEqual([]);
    expect(uses.registered.length, "一个浮层都没登 —— 下面恒绿").toBeGreaterThan(0);
    expect(mismatch(uses)).toEqual({ twice: [], unregistered: [], unopened: [] });
  });

  it("🔴 正控：两向相等那三问在合成源码上各红一次", () => {
    const of = (text: string) => mismatch(overlayUses([{ file: "x.ts", text }]));
    const reg = 'const { overlays } = host;\noverlays.register("plan", v);\n';
    expect(of(reg + 'overlays.open("plan");')).toEqual({ twice: [], unregistered: [], unopened: [] });
    expect(of(reg + 'overlays.register("plan", w);\noverlays.open("plan");').twice, "同名登两次").toEqual(["plan"]);
    expect(of(reg + 'overlays.open("plan");\noverlays.toggle("pla");').unregistered, "打开的没登过").toEqual(["pla"]);
    expect(of(reg + 'overlays.register("grid", w);\noverlays.open("plan");').unopened, "登了没人打开").toEqual(["grid"]);
  });

  it("🔴 正控：造的错名 · 只登不开 · 别名 · 变量当名字 · 改名的路由各认得出", () => {
    const one = (text: string) => overlayUses([{ file: "x.ts", text }]);
    const ok = one('const { overlays } = host;\noverlays.register("plan", v);\nhost.head("plan", () => overlays.toggle("plan"));');
    expect(ok).toEqual({ registered: ["plan"], opened: ["plan"], faults: [] });
    expect(one('const { overlays } = host;\noverlays.register("plan", v);\noverlays.open("pla");').opened).toEqual(["pla"]);
    expect(one('host.overlays.register("a", v);').registered).toEqual(["a"]);
    expect(one('const { overlays } = host;\nconst o = overlays;').faults).toHaveLength(1);
    expect(one('const { overlays: o } = host;').faults).toHaveLength(1);
    expect(one('const { overlays } = host;\noverlays.open(name);').faults).toHaveLength(1);
    expect(one('const { overlays } = host;\nwire(overlays);').faults).toHaveLength(1);
    expect(one('const { overlays } = host;\noverlays.register("a");').faults).toHaveLength(1);
    expect(one("const router = new OverlayRouter();").faults).toHaveLength(1);
    expect(one('host["overlays"].open("a");').faults).toHaveLength(1);
    expect(one('import { OverlayRouter as R } from "./overlay-router";\nconst overlays = new R();').faults).toHaveLength(1);
  });
});
