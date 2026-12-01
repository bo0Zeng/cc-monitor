/**
 * translate 在设置窗里的那一行：每台「这台上的 cc-monitor」里一行「译成 [简体中文 ▾]」。值住那台后端（`translate/lang.json`），
 * 界面不存副本：建好不问，`load()` 才问那台；改了交 `translate-lang-set`。选项过码，标签是后端写好的。
 * 问没成 ⇒ 选择框照旧置灰，那一句（后端写好的）摆在说明那一格。
 */
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import type { Machine } from "../../ipc/origin";
import { copyText } from "../../copy-table";
import { detailOf, sayWithDetail, saidOf } from "../../kit/detail";
import { select } from "../../kit/select";
import { ccRow } from "../../settings/cc-row";
import type { Lang } from "../../generated/translate/Lang";
import type { TranslateLangs } from "../../generated/translate/TranslateLangs";

const ASK_MS = 15_000;

/** 一台的那一行与问那台的那一手。 */
export function langRow(origin: Machine): { row: HTMLElement; load: () => void } {
  const help = document.createElement("div");
  const failed = (e: unknown): void => sayWithDetail(help, saidOf(e), detailOf(e));
  const took = (got: TranslateLangs | null): void => {
    if (got === null) return;
    pick.setOptions(
      got.choices.map((c) => ({ value: c.lang, label: c.label })),
      got.lang,
    );
    pick.setDisabled(false);
  };
  const pick = select({
    label: copyText("translate.settings.lang"),
    fixed: true,
    options: [],
    onChange: (v) => {
      pick.setDisabled(true);
      callTyped(origin, "translate-lang-set", { lang: v as Lang }, budgetWithin(ASK_MS)).then(took, (e: unknown) => {
        failed(e);
        pick.setDisabled(false);
      });
    },
  });
  pick.setDisabled(true);
  const row = ccRow(copyText("translate.settings.lang"), help, [pick.el]);
  const load = (): void => {
    callTyped(origin, "translate-lang-read", {}, budgetWithin(ASK_MS)).then(took, failed);
  };
  return { row, load };
}
