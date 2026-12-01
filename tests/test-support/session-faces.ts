/**
 * 后端那份整份脸的金样（`tests/__fixtures__/session-face.golden.json`，`SessionFace::of` 对每种 `Life` 写的）读成测试里的帧。
 * 界面测试的脸只从这里取，不手写一份、不拼格（两端对同一份金样画点）。
 *
 * 活着的那几张写全「在干什么 × 宿主」那一格：键 `live-<在干什么>[-tmux|-managed|-plain]`（宿主不明不带尾巴）。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import type { SessionFace } from "../../src/frontend/ui/generated/SessionFace";
import type { SessionActivity } from "../../src/frontend/ui/generated/SessionActivity";
import type { TabManager } from "../../src/frontend/ui/features/sessions/tabs";
import type { TabStore } from "../../src/frontend/ui/features/sessions/tab-store";
import { REPO_ROOT } from "./repo-root";

/** 活着时在干什么（判不出 ⇒ `unclear`）。 */
const LIVE_ACTIVITIES = ["working", "needs-you", "idle", "background", "unclear"] as const;
type LiveActivity = (typeof LIVE_ACTIVITIES)[number];
/** 在哪种宿主里：tmux · 托管 · 不在任何宿主里（`-plain`）· 不明（不带尾巴）。 */
const LIVE_HOSTS = ["-tmux", "-managed", "-plain", ""] as const;
type LiveHost = (typeof LIVE_HOSTS)[number];

const OTHER_KEYS = ["ended", "gone", "live-asks", "reading", "reconnectable", "unclear", "unseen"] as const;

export type FaceKey = (typeof OTHER_KEYS)[number] | `live-${LiveActivity}${LiveHost}`;

/** 这边认的每一个键（判据拿它与金样的键两向比）。 */
export const FACE_KEYS: readonly FaceKey[] = [...OTHER_KEYS, ...LIVE_ACTIVITIES.flatMap((a) => LIVE_HOSTS.map((h) => `live-${a}${h}` as const))];

const GOLDEN = JSON.parse(readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/session-face.golden.json"), "utf8")) as Partial<Record<FaceKey, SessionFace>>;

/** 金样里那一张（每次一份新的，改了不串）；金样里没有这个键 ⇒ 当场抛。 */
export function goldenFace(key: FaceKey): SessionFace {
  const f = GOLDEN[key];
  if (f === undefined) throw new Error(`会话脸金样里没有 ${key}`);
  return structuredClone(f);
}

/** 金样里每一张（照这边认的键取；与金样的键两向相等由 `session-faces.vitest.ts` 判）。 */
export function allFaces(): Array<[FaceKey, SessionFace]> {
  return FACE_KEYS.map((k) => [k, goldenFace(k)]);
}

const ACTIVITY: Record<SessionActivity, LiveActivity> = {
  working: "working",
  needs_you: "needs-you",
  idle: "idle",
  background_work: "background",
};

/**
 * 没说宿主时取的那一格 —— 各态不一样，是照旧金样留下来的：旧金样每态只打一张，`working` 那张是不在任何宿主里的（`-plain`：
 * `say` · `end` 都是 no，「非 cc-monitor 起的」）、`needs-you` 那张是在 tmux 里的、其余是宿主不明的。全仓不给宿主调
 * `liveFace("working" | "needs_you")` 的判据（七十来处）拿到的就是这几张，这里照旧取，那几处的脸不变。
 * 判据要哪种宿主的脸就显式写 `tmux`；往后改成一律取宿主不明、各处显式写宿主（那时这张表删掉）。
 */
const DEFAULT_HOST: Record<LiveActivity, LiveHost> = {
  working: "-plain",
  "needs-you": "-tmux",
  idle: "",
  background: "",
  unclear: "",
};

/**
 * 活着、在干那一态的那一张（`null` ＝ 判不出在干什么）；`tmux` 给了 ⇒ 在 tmux 里（`true`）或不在任何宿主里（`false`）的那一张。
 * 没给 ⇒ 照 {@link DEFAULT_HOST}：`working` 取不在任何宿主里的（`say` · `end` 都是 no）、`needs_you` 取在 tmux 里的、其余取宿主不明的。
 * 只按键取整张脸，不拼格。
 */
export function liveFace(activity: SessionActivity | null, tmux?: boolean): SessionFace {
  const a = activity === null ? "unclear" : ACTIVITY[activity];
  const host: LiveHost = tmux === undefined ? DEFAULT_HOST[a] : tmux ? "-tmux" : "-plain";
  return goldenFace(`live-${a}${host}`);
}

/**
 * 判据里的 `TabManager`：建 tab 那一刻那台还没给过脸的，当它刚宣告过（活着、在 tmux 里干活那一张）——
 * 生产里宣告与行同一条流、宣告那一帧在先（脸当场暂存，建 tab 时落实）。固定条复活那一趟不经它（复活出来的本来就没有脸），
 * 测「还没收到脸」的那几条也不经它。
 */
export function announced<T extends TabManager>(tm: T): T {
  type Revive = (p: unknown) => void;
  const { store, prefs } = tm as unknown as { store: TabStore; prefs: { revive: Revive } };
  let restoring = false;
  const revive = prefs.revive.bind(prefs);
  prefs.revive = (p) => {
    restoring = true;
    try {
      revive(p);
    } finally {
      restoring = false;
    }
  };
  const build = tm.ensureTab.bind(tm);
  tm.ensureTab = (sid, ...rest) => {
    if (!restoring && !store.tabs.has(sid) && !store.pendingFace.has(sid)) store.pendingFace.set(sid, liveFace("working", true));
    return build(sid, ...rest);
  };
  return tm;
}
