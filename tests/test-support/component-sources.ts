/**
 * S4b-3b-3：按**组件**收集源文件，供「源码级守卫」扫描。
 *
 * # 为什么需要它
 *
 * 那几条守卫（`cc-bus-section` 无定时器 …）此前是
 * **写死单个文件名**去读的。问题：哪天有人把被守的那段代码搬到隔壁一个新文件，
 * **守卫还是绿的** —— 它只盯着原来那个文件名，而被守的代码已经跑到守卫看不见的地方。
 * 这不是假设：本区 S4b-3b-3 就把 `MachineCard` 从 `remote-section.ts` 搬走了 970 行。
 *
 * # 为什么**不是**「扫整个目录」
 *
 * 那些不变量是**针对某个组件**的，不是针对整个目录。
 * 「不许写盘」对只读面板成立，对 `accounts-section` / `remote-section`
 * 根本不成立（它们本来就要写配置）。一刀切会得到一堆假红，然后守卫被放宽或删掉 ——
 * 比范围缩小更糟。
 *
 * ⇒ 折中：**按组件前缀收集**。`machine` 会收到 `machine-card.ts`、`machine-aliases.ts`、
 * 将来拆出的 `machine-xxx.ts` 等等。
 *
 * **局限如实说**：若拆出去的文件不带该前缀（叫 `hooks-diag.ts`），仍然漏。
 * 没有纯静态方案能完全解决「代码搬到哪儿了」；这一条把最常见的那种漂移堵上，
 * 并用 `expect(files.length)` 的反向自检保证它至少扫到了东西、不是空转。
 *
 * 读目录经 `production-sources`，剥注释经 `strip-comments`：这里不另写一份。
 */
import { sourceFiles } from "./production-sources.ts";
import { stripComments } from "./strip-comments.ts";

export interface ComponentSource {
  file: string;
  /** 已剥掉注释的代码（`stripComments(…, "ts")`：块注释 · 行尾注释都剥，行结构不变）。 */
  code: string;
}

/**
 * 收集 `src/frontend/ui/<dir>/` 这一层里以 `prefix` 开头的**生产** `.ts`（测试文件不进）。
 * 调用方应断言返回非空（反向自检：别让守卫空转成假绿）。
 */
export function componentSources(
  dir: "settings" | "views" | `features/${string}`,
  prefix: string,
): ComponentSource[] {
  const at = `src/frontend/ui/${dir}`;
  return sourceFiles(at, { ext: ".ts", shallow: true, allowEmpty: true })
    .map((s) => ({ file: s.file.slice(at.length + 1), text: s.text }))
    .filter((s) => s.file.startsWith(prefix))
    .map((s) => ({ file: s.file, code: stripComments(s.text, "ts") }));
}
