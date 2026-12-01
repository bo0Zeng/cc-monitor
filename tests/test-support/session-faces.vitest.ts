/**
 * `session-faces` 自己的测试：替身认的键与后端打的会话脸金样两向相等，每个键取得出一张整脸。
 * 金样里有、这边不认的 ⇒ 判据取不到那一形；这边认、金样里没有的 ⇒ 替身在拼一张后端不会出的脸。
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { FACE_KEYS, goldenFace, liveFace } from "./session-faces";
import { REPO_ROOT } from "./repo-root";
import { nonEmpty } from "./non-empty";

const GOLDEN_KEYS = Object.keys(JSON.parse(readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/session-face.golden.json"), "utf8")) as object);

describe("session-faces", () => {
  it("★ FaceKey 与会话脸金样的键两向相等", () => {
    nonEmpty(GOLDEN_KEYS);
    expect([...FACE_KEYS].sort()).toEqual([...GOLDEN_KEYS].sort());
  });

  it("每个键取得出一张整脸（点 · 字 · 能做什么都在）", () => {
    for (const k of FACE_KEYS) {
      const f = goldenFace(k);
      expect(f.dot, k).toBeTruthy();
      expect(f.name, k).toBeTruthy();
      expect(f.line, k).toBeTruthy();
      expect(f.can, k).toBeTruthy();
    }
  });

  it("没给宿主时各态取哪一格：working ⇒ 不在任何宿主里 · needs_you ⇒ tmux · 其余 ⇒ 宿主不明", () => {
    expect(liveFace("working")).toEqual(goldenFace("live-working-plain"));
    expect(liveFace("needs_you")).toEqual(goldenFace("live-needs-you-tmux"));
    expect(liveFace("idle")).toEqual(goldenFace("live-idle"));
    expect(liveFace("background_work")).toEqual(goldenFace("live-background"));
    expect(liveFace(null)).toEqual(goldenFace("live-unclear"));
  });

  it("liveFace 只按键取：给了宿主就是金样里那一格的整张脸", () => {
    expect(liveFace("idle", true)).toEqual(goldenFace("live-idle-tmux"));
    expect(liveFace("working", false)).toEqual(goldenFace("live-working-plain"));
    expect(liveFace("needs_you", false)).toEqual(goldenFace("live-needs-you-plain"));
  });
});
