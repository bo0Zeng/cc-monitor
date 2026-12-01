/**
 * accounts 交给设置窗的（登在 `settings-hook.ts`）：机器页「账号」栏那一块，与认自己的锚点（轮换那一格 · 一个号那一行）。
 */
import { copyText } from "../../../copy-table";
import type { MachineBlock } from "../../../ui-feature";
import { AccountsSection, focusAccount } from "./accounts-section";

/**
 * 账号两页都有意义（每台机器的账号归那台）：一台没配远端的机器只有本机页，写成只远端的话新用户就看不见它。
 * 渲染成什么样归 `accounts-section.vitest.ts`；在哪一页看得见归 `panel-machine-page-visibility.vitest.ts`。
 */
export const ACCT_BLOCK: MachineBlock = {
  appliesTo: "both",
  tab: "acct",
  title: () => copyText("beProfile.slot.account"),
  make: () => new AccountsSection(),
};

/** 目的地的锚点归 accounts ⇒ 接走：账号栏一个号那一行（`account:`，号单读回来才画 ⇒ 画完再落）。 */
export function focusAccounts(anchor: string | undefined): boolean {
  return focusAccount(anchor);
}
