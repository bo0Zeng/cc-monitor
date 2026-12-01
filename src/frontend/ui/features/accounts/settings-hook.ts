// accounts 在设置窗里挂的：机器页「账号」与「轮换」两栏的块；目的地锚点是这两栏的交给它。
import type { UiSettings } from "../../ui-feature";
import { ROT_BLOCK } from "./rotation/rot-block";
import { ACCT_BLOCK, focusAccounts } from "./settings/acct-block";

export const settings: UiSettings = { name: "accounts", machineBlocks: [ACCT_BLOCK, ROT_BLOCK], focus: focusAccounts };
