/**
 * 设置窗「插件」页（公共件）：各台 × 各可选插件一个开关，照本机后端的 `features-matrix` 那一份书摆（`ui-feature.ts`：
 * 那台连上 · 断开 · 机器表改了书自己重问，这一页跟着重画）。内核那几格不画（一直在）；每行的字照格的 `title`（后端填好），不按登记名查表、不自己退回。
 *
 * 开关停在格的 `next`（那台文件里那一份）。`next` 跟跑着的不一样（拨了没生效，不论哪扇窗拨的）⇒ 那几行小字是
 * 「重启后端后启用 / 停用」，那一块顶上常驻条（`featuresPage.bar.pending` ＋［立即重启］）。本页不另记拨后的那一份：
 * 拨 ⇒ 那台 `features-set {off: 拨后这台关着的全部}`，在路上时那一颗停在拨后的位置。结局三态：
 * 成 ⇒ 重问，照读回的摆；拒 · 没发出 ⇒ 开关退回、行下那一句（`refused`）；不知道（发出去了没等到回话）⇒
 * 行下那一句（`unsure`，不当成也不当拒）、当场重问一次照读回的摆。行下那几句到同一台再拨时清。
 * ［立即重启］经宿主交的那一口（设置登记处里登 `restartBackend` 的那个功能：问会打断什么 → 有才确认 → 停 → 起）。
 */
import { unsure } from "../ipc/write";
import { budgetWithin, callTyped } from "../ipc/chan-caller";
import { LOCAL, type Machine } from "../ipc/origin";
import { copyText } from "../copy-table";
import { banner } from "../kit/banner";
import { button } from "../kit/button";
import { toggleSwitch } from "../kit/switch";
import { detailOf, saidOf, sayWithDetail } from "../kit/detail";
import { featuresBook, onFeaturesMoved, refreshFeatures } from "../ui-feature";
import type { FeatureColumn } from "../generated/machines/FeatureColumn";
import type { FeatureCell } from "../generated/machines/FeatureCell";

/** `features-set` 等多久。 */
const SET_BUDGET_MS = 10_000;

export interface FeaturesPageHost {
  /** 重启那台后端；在框里取消 ⇒ `false`。没有功能登 ⇒ 条上不给按钮。 */
  readonly restartBackend?: (origin: Machine) => Promise<boolean>;
  /** 写那台关着的那一份（注入缝；不给 ⇒ 问那台的 `features-set`）。 */
  readonly write?: (origin: Machine, off: string[]) => Promise<unknown>;
}

/** 第几列是哪台：头一列是本机（名字是「本机」那个词），别台照名字。 */
const originOf = (i: number, col: FeatureColumn): Machine => (i === 0 ? LOCAL : col.machine);

/** 那台文件里关着的全部。 */
const offNext = (col: FeatureColumn): string[] => col.cells.filter((c) => !c.next).map((c) => c.name);

/** 拨了没生效：文件里那一份跟跑着的不一样。 */
const moved = (c: FeatureCell): boolean => c.next !== (c.state !== "off");

export class FeaturesPage {
  readonly element: HTMLElement;
  /** 正在写的那一笔（拨后这台关着的全部）：回来之前那一颗停在拨后的位置。 */
  private readonly flying = new Map<Machine, string[]>();
  /** 正在写 · 正在重启的那几台：那一块的开关与按钮灰着（`features-set` 是整份换，同一台一次只许一笔在路上）。 */
  private readonly busy = new Set<Machine>();
  /** 没成的那几句（键：`台\0插件` 是拨被拒，`台\0` 是重启没成）：记在这里、由重画画出来，重画不丢。 */
  private readonly failed = new Map<string, unknown>();
  /** 写了不知道成没成的那几句（键 `台\0插件`）。 */
  private readonly unsure = new Map<string, unknown>();
  private readonly write: (origin: Machine, off: string[]) => Promise<unknown>;

  constructor(private readonly host: FeaturesPageHost = {}) {
    this.element = document.createElement("div");
    this.write = host.write ?? ((origin, off) => callTyped(origin, "features-set", { off }, budgetWithin(SET_BUDGET_MS)));
    onFeaturesMoved(() => this.paint());
    this.paint();
  }

  /** ［重试］· 再看这一页：重问一次（问完书一变就重画；没变也画一次，好把出错那一句换掉）。 */
  load(): void {
    void refreshFeatures().then(() => this.paint());
  }

  private paint(): void {
    const { reply, failed } = featuresBook();
    const out: HTMLElement[] = [];
    if (reply === null && failed !== null) {
      const retry = button({ label: copyText("front.act.retry"), size: "compact", onClick: () => this.load() });
      out.push(banner("error", saidOf(failed), [retry], detailOf(failed)));
    } else if (reply === null) {
      out.push(this.line(copyText("kit.state.reading"), "loading"));
    } else {
      reply.columns.forEach((col, i) => out.push(this.column(originOf(i, col), col)));
      // 页底那一句自成一组（与各台那几块隔开），不像最后一台的说明。
      const foot = document.createElement("div");
      foot.className = "settings-group";
      foot.appendChild(this.line(copyText("featuresPage.foot.attached"), "foot"));
      out.push(foot);
    }
    this.element.replaceChildren(...out);
  }

  private line(text: string, role: string): HTMLElement {
    const p = document.createElement("p");
    p.className = "settings-hint";
    p.dataset.role = role;
    p.textContent = text;
    return p;
  }

  /** 一台那一块：标题 ＝ 那台的名字；那一句（说不清 · 读不懂）先摆；没有格的就只那一句；没有可选插件 ⇒ 一句；否则每个可选插件一行。 */
  private column(origin: Machine, col: FeatureColumn): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "settings-group";
    wrap.dataset.machine = origin;
    const title = document.createElement("div");
    title.className = "settings-group-title";
    title.textContent = col.machine;
    wrap.appendChild(title);
    const optional = col.cells.filter((c) => c.tier === "optional");
    if (optional.some(moved)) wrap.appendChild(this.pendingBar(origin));
    const restartFailed = this.failed.get(`${origin}\u0000`);
    if (restartFailed !== undefined) wrap.appendChild(this.failure("restart-failed", restartFailed));
    if (col.said !== undefined) wrap.appendChild(this.line(col.said, "column-said"));
    if (col.said === undefined && optional.length === 0) wrap.appendChild(this.line(copyText("featuresPage.column.none"), "none"));
    for (const c of optional) wrap.appendChild(this.row(origin, col, c));
    return wrap;
  }

  private pendingBar(origin: Machine): HTMLElement {
    const acts: HTMLElement[] = [];
    const restart = this.host.restartBackend;
    if (restart) {
      const b = button({
        label: copyText("restartNow.bar.action"),
        size: "compact",
        onClick: () => {
          this.failed.delete(`${origin}\u0000`);
          this.busy.add(origin);
          this.paint();
          // 做完重问：那台起来、跑着的跟文件里一样了，条自己消（起来之前读回的还是旧的）。
          void restart(origin)
            .then((done) => {
              if (done) this.load();
            })
            .catch((e: unknown) => void this.failed.set(`${origin}\u0000`, e))
            .finally(() => {
              this.busy.delete(origin);
              this.paint();
            });
        },
      });
      b.dataset.action = "restart-backend";
      b.disabled = this.busy.has(origin);
      acts.push(b);
    }
    const bar = banner("warn", copyText("featuresPage.bar.pending"), acts);
    bar.dataset.role = "pending";
    return bar;
  }

  /** 此刻那台关着的全部：一笔在路上照那一笔，否则照文件里那一份。 */
  private offOf(origin: Machine, col: FeatureColumn): string[] {
    return this.flying.get(origin) ?? offNext(col);
  }

  private row(origin: Machine, col: FeatureColumn, c: FeatureCell): HTMLElement {
    const willOff = this.offOf(origin, col).includes(c.name);
    const key = `${origin}\u0000${c.name}`;
    const row = document.createElement("div");
    row.dataset.feature = c.name;
    const sw = toggleSwitch({
      // 摆后端填好的显示名；登记名只当键（拨 · 拒了那一句挂哪一行）。
      label: c.title,
      // 拨了没生效的那一行：小字说重启之后会怎样；别的照那一格的那一句。
      help: !moved(c) ? c.said : c.next ? copyText("featuresPage.cell.willOn") : copyText("featuresPage.cell.willOff"),
      on: !willOff,
      onChange: async (on) => {
        // 整份换：照此刻这台关着的那一份算，写的时候这一块别的开关灰着（这一笔回来之前不许再拨）。
        const before = this.offOf(origin, col);
        const off = on ? before.filter((n) => n !== c.name) : [...before, c.name];
        // 行下那几句（拒 · 不知道）到这台再拨时一起清（重启没成那一句的键是 `台\0`，不在此列）。
        for (const m of [this.failed, this.unsure])
          for (const k of [...m.keys()]) if (k.startsWith(`${origin}\u0000`) && k !== `${origin}\u0000`) m.delete(k);
        this.flying.set(origin, off);
        this.busy.add(origin);
        this.paint();
        try {
          await this.write(origin, off);
          await refreshFeatures();
        } catch (e) {
          if (!unsure(e)) this.failed.set(key, e);
          else {
            // 不知道成没成：不猜，冷读那台一次、照读回的摆（写成了就是 next 变了、条出来）。
            this.unsure.set(key, e);
            this.flying.delete(origin);
            await refreshFeatures();
          }
        } finally {
          this.flying.delete(origin);
          this.busy.delete(origin);
          this.paint();
        }
        return true;
      },
    });
    if (this.busy.has(origin)) sw.input.setAttribute("aria-disabled", "true");
    row.appendChild(sw.root);
    const refused = this.failed.get(key);
    if (refused !== undefined) row.appendChild(this.failure("refused", refused));
    const lost = this.unsure.get(key);
    if (lost !== undefined) {
      const line = this.failure("unsure", lost);
      line.className = "settings-hint";
      row.appendChild(line);
    }
    return row;
  }

  /** 没成的那一句：出错那一端写好的那一句照摆（带［复制详情］），界面不另起一句。 */
  private failure(role: string, e: unknown): HTMLElement {
    const said = document.createElement("div");
    said.dataset.role = role;
    sayWithDetail(said, saidOf(e), detailOf(e));
    return said;
  }
}
