/**
 * **界面一份文件引了谁**：照语法树认 import · `export … from` · `import("…")` 调用 · `import("…")` 类型（注释与字符串里的不算），
 * 只收相对路径，解析成相对 `src/frontend/ui/` 的目标（不带后缀）。界面的功能判据（公共件不点名功能 · 功能之间只引对方公开面）只经这一份读，
 * 目标属哪个功能也只经这里的 [`targetFeature`]。
 */
import { dirname, posix } from "node:path";
import ts from "typescript";

import { featureOf } from "./feature-of.ts";

const UI = "src/frontend/ui";

/** `rel` 相对 `src/frontend/ui/`；回它引的目标（相对 `src/frontend/ui/`，不带后缀）。 */
export function importsOf(rel: string, src: string): string[] {
  const sf = ts.createSourceFile(rel, src, ts.ScriptTarget.Latest, true);
  const specs: string[] = [];
  const visit = (n: ts.Node): void => {
    if ((ts.isImportDeclaration(n) || ts.isExportDeclaration(n)) && n.moduleSpecifier && ts.isStringLiteral(n.moduleSpecifier)) specs.push(n.moduleSpecifier.text);
    else if (ts.isCallExpression(n) && n.expression.kind === ts.SyntaxKind.ImportKeyword && n.arguments[0] && ts.isStringLiteral(n.arguments[0])) specs.push(n.arguments[0].text);
    else if (ts.isImportTypeNode(n) && ts.isLiteralTypeNode(n.argument) && ts.isStringLiteral(n.argument.literal)) specs.push(n.argument.literal.text);
    ts.forEachChild(n, visit);
  };
  visit(sf);
  return specs.filter((s) => s.startsWith(".")).map((s) => posix.normalize(posix.join(dirname(rel), s)));
}

/** [`importsOf`] 交回的一个目标属哪个功能（照 `featureOf`）；`features/<f>` 本身（入口）也认得出属 f。认不出 ⇒ `undefined`。 */
export function targetFeature(target: string, features: ReadonlySet<string>): string | undefined {
  // 接一段假的文件名：目标不带后缀，`features/<f>` 那一级得当文件夹认。
  return featureOf(`${UI}/${target}/x`, features);
}
