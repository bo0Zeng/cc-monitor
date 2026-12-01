/**
 * **界面功能之间只引对方公开面、边登过**：`src/frontend/ui/features/<f>/` 底下的生产 `.ts` 引到别的功能 g 的文件
 * 只许是 g 的公开面 `features/<g>/[<子块>/]public[-<名>]`（只转出；一个子块的件要分进不同的窗就另立 `public-<名>`）；引到对方别的文件 ⇒ 红。静态 · 类型 · 动态 import ·
 * `export … from` 都算（照语法树认，读法只住 `ui-imports.ts`）。
 * sessions 与 accounts 之间不长边：两边要对方的经口（`features/<f>/port.ts` 登、各窗起步时装进 `feature-ports.ts`），量到的边里不许有这一对。
 *
 * 量到的每条 `(from, to)` 都在后端登记处 from 那一个的 `needs` 里（只判这一向，为什么见 `feature_edges_guard.rs` 头注释）。
 * 功能名 · needs · 文件属哪个功能经 `feature-of.ts`（`registeredFeatures` · `registeredNeeds` · `featureOf`），引到的目标属哪个功能经 `ui-imports.ts::targetFeature`。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { featureOf, needsOf, registeredFeatures, registeredNeeds, registryFeatureFiles } from "../../test-support/feature-of.ts";
import { filePaths } from "../../test-support/production-sources.ts";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { importsOf, targetFeature } from "../../test-support/ui-imports.ts";

const UI = "src/frontend/ui";
const FEATURES = `${UI}/features`;

/** 只经口接、不许长边的那一对（两向）。 */
const HOST_ONLY = ["sessions→accounts", "accounts→sessions"];

const read = (rel: string): string => readFileSync(resolve(REPO_ROOT, rel), "utf8");

/** 一次越界：`file`（相对 `features/`）引了别的功能 `to` 的 `target`（相对 `src/frontend/ui/`）。 */
interface Hit {
  readonly from: string;
  readonly to: string;
  readonly file: string;
  readonly target: string;
}

/** 一份功能文件（相对 `src/frontend/ui/`）里引到别的功能的那几处。 */
export function crossHits(rel: string, src: string, features: ReadonlySet<string>): Hit[] {
  const from = featureOf(`${UI}/${rel}`, features);
  if (from === undefined) return [];
  return importsOf(rel, src).flatMap((target) => {
    const to = targetFeature(target, features);
    return to === undefined || to === from ? [] : [{ from, to, file: rel, target }];
  });
}

/** 量到的边里没登进 needs 的那几条（排好序）。 */
const unlistedEdges = (got: ReadonlySet<string>, needs: ReadonlySet<string>): string[] => [...got].filter((e) => !needs.has(e)).sort();

/** 引的是对方的公开面：`features/<g>/[<子块>/]public[-<名>]`。 */
const viaPublic = (h: Hit): boolean => new RegExp(`^features/${h.to}/([^/]+/)?public(-[a-z0-9-]+)?$`).test(h.target);

const featureFiles = (): string[] => filePaths(FEATURES, { ext: ".ts" }).map((f) => f.slice(UI.length + 1));

function measured(): Hit[] {
  const features = new Set(registeredFeatures());
  return featureFiles().flatMap((rel) => crossHits(rel, read(`${UI}/${rel}`), features));
}

describe("界面功能之间只引对方公开面、边登过", () => {
  it("人群没坏：登记处的功能名读全了 · 功能文件读得到 · 量到了边", () => {
    // 对照：后端登记处盘上的功能文件（`registryFeatureFiles`，插件绑定不算），不写死个数。
    const files = registryFeatureFiles();
    expect(registeredFeatures().length).toBe(files.length);
    expect(featureFiles().length).toBeGreaterThan(200);
    expect(measured().length).toBeGreaterThan(0);
  });

  it("★ 引别的功能只经它的公开面", () => {
    const bad = measured().filter((h) => !viaPublic(h)).map((h) => `${h.file} → ${h.target}`);
    expect(bad, "引了别的功能的内部文件：改成引 `features/<g>/public`（在它的 public.ts 转出要用的件）").toEqual([]);
  });

  it("★ 量到的边都登在 from 那一个的 needs 里", () => {
    const needs = registeredNeeds();
    const got = new Set(measured().map((h) => `${h.from}→${h.to}`));
    expect(unlistedEdges(got, needs), "这几条功能之间的边没登进 from 那一个的 needs（后端 `registry/<功能>.rs`）：登上，或者拆掉").toEqual([]);
  });

  it("★ sessions 与 accounts 之间两向都不许有边（经口接）", () => {
    const got = new Set(measured().map((h) => `${h.from}→${h.to}`));
    expect(HOST_ONLY.filter((e) => got.has(e))).toEqual([]);
  });

  it("人群没坏：needs 读得到", () => {
    expect(registeredNeeds().size).toBeGreaterThan(0);
  });

  it("🔴 正控：needsOf 认两种写法、认不得的抛；没登的边报得出", () => {
    expect(needsOf('    needs: &["machines", super::sessions::FEATURE.name],\n')).toEqual(["machines", "sessions"]);
    expect(needsOf("    needs: &[],\n")).toEqual([]);
    expect(() => needsOf("    needs: &[OTHER],\n")).toThrow();
    expect(() => needsOf("    tier: x,\n")).toThrow();
    expect(unlistedEdges(new Set(["plan→sessions", "bus→plan"]), new Set(["plan→sessions"]))).toEqual(["bus→plan"]);
  });

  it("🔴 正控：引对方内部文件 · 类型 · 动态 · 转出都认得出；引公开面与自己功能里的不算越界", () => {
    const fs = new Set(["sessions", "machines", "plan"]);
    const hits = (rel: string, src: string): string[] => crossHits(rel, src, fs).map((h) => `${h.from}→${h.to}:${viaPublic(h) ? "public" : h.target}`);
    expect(hits("features/machines/a.ts", 'import { o } from "../sessions/terminals/terminal-open";')).toEqual(["machines→sessions:features/sessions/terminals/terminal-open"]);
    expect(hits("features/plan/v/a.ts", 'import type { T } from "../../sessions/tab-model";')).toEqual(["plan→sessions:features/sessions/tab-model"]);
    expect(hits("features/sessions/a.ts", 'const m = await import("../machines/machine-commands");')).toEqual(["sessions→machines:features/machines/machine-commands"]);
    expect(hits("features/plan/a.ts", 'export { x } from "../sessions/launch/new-session";')).toEqual(["plan→sessions:features/sessions/launch/new-session"]);
    expect(hits("features/plan/a.ts", 'import { x } from "../sessions/public";\nimport type { Y } from "../../features/sessions/public";')).toEqual(["plan→sessions:public", "plan→sessions:public"]);
    expect(hits("features/plan/a.ts", 'import { x } from "../sessions/launch/public";')).toEqual(["plan→sessions:public"]);
    expect(hits("features/plan/a.ts", 'import { x } from "../sessions/launch/settings/public";\nimport { y } from "../sessions/launch/publicity";\nimport { z } from "../sessions/record/public-render";')).toEqual(["plan→sessions:features/sessions/launch/settings/public", "plan→sessions:features/sessions/launch/publicity", "plan→sessions:public"]);
    expect(hits("features/plan/a.ts", 'import { x } from "../sessions";\nimport { y } from "../sessions/index";')).toEqual(["plan→sessions:features/sessions", "plan→sessions:features/sessions/index"]);
    expect(hits("features/plan/a.ts", 'import { x } from "./plan-refs";\nimport { k } from "../../kit/button";\n// import { z } from "../sessions/tabs";')).toEqual([]);
  });
});
