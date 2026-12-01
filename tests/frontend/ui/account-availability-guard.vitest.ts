/**
 * **可选只由那台后端那一格答**：可用性一律读那台后端写好的 `selectable`（规则住 `acct_core::account_selectable`，
 * 跨三处金样 `tests/__fixtures__/account-default.golden.json`）。
 *
 * 「鉴权那几格（`loggedIn` · `authReady` · `authKind`）只在 `accounts.ts` 出现」由 eslint 守（`eslint.config.js` 的
 * `singleDoors`，家是 `src/frontend/ui/features/accounts/accounts.ts`；`single-home-lint.vitest.ts` 证会抓）。本文件钉另一半：
 * 界面里按「能不能选」筛号的那几处（起会话框的 `ready` · 恢复菜单的可选那一筛）确实只读成品那一格 —— 否则把可选判定挪回界面
 * （`mode` · `exists` 拼一遍），那一条照样绿（`mode` / `exists` 不在被禁的名字里）。
 *
 * 买不到：
 * - Rust 侧的同类绕过：由两条同名判据各守自己那份（`src/frontend/shell/src/local_accounts.rs` 与
 *   `tests/backend/accounts/manage/library_tests.rs` 的 `the_auth_dimension_has_exactly_one_computation_path`）。
 * - 别处新长出一处按可选筛号的：这里只钉今天那两处。
 * - 测试侧手抄的一份 `isSelectable`（`vi.mock` 替身可以与真身语义相反）：靠「测试侧不许手抄纯函数」那条纪律。
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it, expect } from "vitest";

import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { stripComments } from "../../test-support/strip-comments.ts";

/** 按可选筛号的那几处：文件 · 切出那一段的式子（切不出 ⇒ 形状变了，判据先红）。 */
const SITES: { file: string; cut: RegExp }[] = [
  { file: "src/frontend/ui/features/sessions/launch/new-session.ts", cut: /const opts = list\.map\(\(a\) => \(\{\n[\s\S]*?\n\s*ready: ([^,\n]*),\n/ },
  { file: "src/frontend/ui/features/sessions/launch/resume-menu.ts", cut: /rows = state\.accounts\.filter\(\(a\) => ([^;\n]*)\);/ },
];

describe("账号可用性只有一个出口", () => {
  for (const { file, cut } of SITES) {
    it(`${file}：按可选筛号只照那台写好的 \`selectable\`（界面不另判）`, () => {
      const src = stripComments(readFileSync(join(REPO_ROOT, ...file.split("/")), "utf8"), "ts");
      const m = cut.exec(src);
      expect(m, `切不出 ${file} 里按可选筛号的那一段（式子形状变了）`).not.toBeNull();
      const body = m?.[1] ?? "";
      expect(/\ba\.selectable\b/.test(body), `${file} 那一段不再读成品的 \`selectable\``).toBe(true);
      for (const f of ["mode", "authReady", "exists", "loggedIn"]) {
        expect(new RegExp(`\\ba\\.${f}\\b`).test(body), `${file} 那一段又自己读了 \`${f}\` —— 可选判定长回了界面`).toBe(false);
      }
    });
  }
});
