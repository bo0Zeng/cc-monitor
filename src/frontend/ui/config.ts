// config.json 读写桥：读直通 Rust `load_config`；写只有 `patch_config` 一个口（schema-agnostic，
// 后端按 serde_json::Value 透传，所有字段语义收敛在前端各模块）。
//
// 写只交「改哪几条路径」（[`ConfigEdit`]），不交整份：主窗与设置窗是两个 realm，读-改-写整份一交错就把别人的键盖掉。
// Rust `config.rs::patch_config_at` 在一把进程级锁里现读盘、逐条应用 ⇒ 谁写的键谁的值留在盘上
// （判据：`tests/frontend/ui/config-lost-update.vitest.ts` · `tests/frontend/shell/config_tests.rs`）。
//
// 未知键不静默：哪几个顶层键认不出由本机后端照同一份登记判（诊断回包 `configUnknownKeys`），
// `settings/unknown-keys-notice.ts` 照它画一条**常驻**提示条；这里不另数（`INVARIANTS §12`：状态性警告不许只活在 hover / 日志里）。
import { commands } from "./ipc/commands";
import type { ConfigEdit } from "./generated/ConfigEdit";
import OWNERS from "../../shared/config-keys.json";

export type { ConfigEdit };

export type Config = Record<string, unknown>;

/**
 * 🔴 **config.json 顶层键的唯一登记**：住 `src/shared/config-keys.json`，界面（这里）与本机后端（诊断信息里「config 认不出几项」，
 * `faces/machines/diagnostics_face.rs`）共读那一份。
 *
 * 每一行的值是它**今天的主人** —— 键的语义只在那一个文件里解释（`config.rs` 是 schema-agnostic 的，Rust 侧只透传）。
 * `diagnostics` 是 Rust 写的那一格（`logging.rs`，设置页「诊断」经 `set_diagnostics_config`）：漏登记就会被提示条点名（假警报）。
 *
 * ⚠ **加了新键却忘了加在那里**，后果不是静默：app 会当它是未知键，在设置里指名道姓地喊出来。吵，但不瞎 —— 这正是本表要的失效方向。
 *
 * ⚠ 射程：只管**顶层**。子对象里的键（`remote.hosts[].keyPath`、`theme.bg` …）由各自的主人自己解释，本表一个都不认、也不该认。
 */
export const CONFIG_KEY_OWNERS: Readonly<typeof OWNERS> = OWNERS;

/** config.json 的顶层键。写口的路径首段只收这些 ⇒ 写一个没登记的顶层键**编不过**。 */
export type ConfigKey = keyof typeof CONFIG_KEY_OWNERS;

/** 读盘那一份（认不出哪几个键不在这里判：本机后端照同一份登记判、诊断回包带出）。 */
export function loadConfig(): Promise<Config> {
  return commands.load_config();
}

/** 路径首段是登记过的顶层键，其后是逐层子键。 */
export type ConfigPath = readonly [ConfigKey, ...string[]];

/** 一条「把这个路径设成这个值」。值必须能 JSON 化；`undefined` 是写者的错（线上会整条丢字段）⇒ 抛。 */
export function setAt(path: ConfigPath, value: unknown): ConfigEdit {
  if (value === undefined) throw new Error(`setAt(${path.join(".")}): value is undefined`);
  return { op: "set", path: [...path], value };
}

/** 一条「删掉这个路径」。路上就没有 ⇒ Rust 那边什么都不做。 */
export function removeAt(path: ConfigPath): ConfigEdit {
  return { op: "remove", path: [...path] };
}

/**
 * 本 realm 的写队列：同一个窗口里先发的写先落盘，不靠 IPC 到达顺序
 *（同一模块连发两次同一个键，盘上必是后发的那次）。失败不堵后面的写。
 */
let queue: Promise<unknown> = Promise.resolve();

function enqueue<T>(job: () => Promise<T>): Promise<T> {
  const run = queue.then(job, job);
  queue = run.catch(() => undefined);
  return run;
}

/** 🔴 **写 config.json 的唯一口。** 只交改哪几条路径。 */
export function patchConfig(edits: readonly ConfigEdit[]): Promise<void> {
  const copy = [...edits];
  return enqueue(() => commands.patch_config({ edits: copy }));
}
