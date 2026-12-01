/**
 * 「文件与数据」·「cc-monitor 的文件」每行的写了多少 · 每分钟：画完那台的 `own` 再问那台 `own-io`，按 `id` 照抄后端写好的两格；
 * 那台后端没有这条命令 ⇒ 置灰带 `data.io.oldBackend`；问失败 ⇒ 置灰带通道那一句；断开那台不问、置灰带那台没问到的那一句。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

const { answers, lastSeen, io, asked } = vi.hoisted(() => ({
  /** 各台 `data-report`（不在 ⇒ 那台没问到）。 */
  answers: new Map<string, unknown>(),
  /** 本机后端替界面记着的各台上次那一份。 */
  lastSeen: new Map<string, unknown>(),
  /** 各台 `own-io` 怎么答：回包 · `"old"`（那台没有这条命令）· `Error`（问失败）。 */
  io: new Map<string, unknown>(),
  /** 问过 `own-io` 的那几台。 */
  asked: [] as string[],
}));

vi.mock("../../../../src/frontend/ui/ipc/commands", () => ({
  commands: {
    load_config: () => Promise.resolve({}),
    footprint_client_facts: () => Promise.resolve({ home: "/h", path: null }),
    os_open: () => Promise.resolve(),
  },
}));
vi.mock("../../../../src/comms/inward/chan", () => {
  class ChanError extends Error {
    constructor(
      readonly error: { layer: string; why: string },
      said = "",
      readonly detail = "",
    ) {
      super(said);
    }
  }
  const enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));
  return {
    ChanError,
    chan: {
      call: (origin: string, op: string, body: Uint8Array) => {
        if (op === "chores-merge") {
          const machines = ["<local>", "devbox"].map((o) => (answers.has(o) ? { origin: o, report: answers.get(o) } : { origin: o, said: `${o} 断开（台架）` }));
          return Promise.resolve(enc({ total: { badge: 0, open: 0, must: 0, decide: 0, install: 0, optional: 0, done: 0 }, machines }));
        }
        if (op === "own-io") {
          asked.push(origin);
          const a = io.get(origin);
          if (a === "old") return Promise.reject(new ChanError({ layer: "peer", why: "unsupported" }, "那台后端比这一版老（台架）"));
          if (a instanceof Error) return Promise.reject(a);
          return Promise.resolve(enc(a));
        }
        if (op === "last-seen-write") return Promise.resolve(enc({ atMs: 1 }));
        if (op === "last-seen-read") {
          const want = (JSON.parse(new TextDecoder().decode(body)) as { origin: string }).origin;
          const last = lastSeen.get(want);
          const data = last === undefined ? null : { state: "kept", seen: { atMs: 7, said: "采样于 台架" }, value: last };
          return Promise.resolve(enc({ accounts: null, data }));
        }
        if (op === "machines-read") return Promise.reject(new Error("台架不答机器表"));
        return Promise.reject(new Error(`没料到 ${op}`));
      },
    },
  };
});
vi.mock("../../../../src/frontend/ui/machine-prefs", () => ({
  readPrefs: async () => ({ state: "ok", reason: null, detail: null, path: null, prefs: { launchers: {}, resumeWhere: "tmux", models: {}, permissionModes: {}, contextLimits: {} } }),
}));
vi.mock("../../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn(), failToast: vi.fn() }));

import { DataPage } from "../../../../src/frontend/ui/features/machines/footprint/settings/data-page";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
import { PORTS } from "../../../../src/frontend/ui/features/ports";
import { installPorts } from "../../../../src/frontend/ui/feature-ports";

installPorts(PORTS);

const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
};

const own = (id: string, label: string) => ({ id, what: id, path: `~/.cc-monitor/${label}`, label, abs: `/h/.cc-monitor/${label}`, dir: false, class: "truth", exists: true, absent_said: null, size_text: "1 KB" });

const report = () => ({
  changedFiles: [],
  todo: [],
  tmux: true,
  counts: { badge: 0, open: 0, must: 0, decide: 0, install: 0, optional: 0, done: 0 },
  rank: 2,
  own: [own("chores", "chores.json"), own("prefs", "prefs.json")],
});

/** 后端写好的那一格（台架里的字认得出、界面不该改它）。 */
const ioRow = (id: string, wrote: string, rate: string) => ({ id, wrote, rate });

async function placed(origin: string): Promise<HTMLElement> {
  const page = new DataPage({ claudeDir: document.createElement("div"), ownFiles: document.createElement("div"), goTo: () => {}, setBadge: () => {} });
  document.body.appendChild(page.element);
  page.loadNow();
  await settle();
  page.openTab("placed");
  // chip 照本机后端那一份的先后排：本机 · devbox。
  if (origin !== LOCAL) page.element.querySelectorAll<HTMLButtonElement>(".data-chip")[1]!.click();
  await settle();
  return page.element.querySelector<HTMLElement>('[data-pane="placed"]')!;
}

const cells = (pane: HTMLElement, id: string) => {
  const li = pane.querySelector<HTMLElement>(`.settings-data-item[data-own="${id}"]`)!;
  return [li.querySelector<HTMLElement>(".settings-data-item-io")!, li.querySelector<HTMLElement>(".settings-data-item-rate")!];
};

beforeEach(() => {
  document.body.replaceChildren();
  answers.clear();
  lastSeen.clear();
  io.clear();
  asked.length = 0;
});

describe("写了多少 · 每分钟", () => {
  it("★ 按 id 照抄后端写好的两格；表里没有的那一行写「没有数」", async () => {
    answers.set(LOCAL, report());
    io.set(LOCAL, { rows: [ioRow("chores", "台架 3 次", "台架 1 KB/分")] });
    const pane = await placed(LOCAL);
    const [w, r] = cells(pane, "chores");
    expect([w.textContent, r.textContent]).toEqual(["台架 3 次", "台架 1 KB/分"]);
    expect(w.classList.contains("grey")).toBe(false);
    expect(w.title).toBe(copyText("data.io.hint"));
    const [w2, r2] = cells(pane, "prefs");
    expect([w2.textContent, r2.textContent]).toEqual([copyText("acct.val.none"), copyText("acct.val.none")]);
    expect(asked).toEqual([LOCAL]);
  });

  it("★ 那台后端没有 own-io ⇒ 两格置灰、提示「后端较旧」那一句，别的照画", async () => {
    answers.set(LOCAL, report());
    io.set(LOCAL, "old");
    const pane = await placed(LOCAL);
    for (const c of cells(pane, "chores")) {
      expect(c.textContent).toBe(copyText("acct.val.none"));
      expect(c.classList.contains("grey")).toBe(true);
      expect(c.title).toBe(copyText("data.io.oldBackend"));
    }
    expect(pane.querySelector('.settings-data-item[data-own="chores"] .settings-data-item-meta')!.textContent).toBe("1 KB");
  });

  it("★ 问失败 ⇒ 置灰、提示通道写好的那一句", async () => {
    answers.set(LOCAL, report());
    io.set(LOCAL, Object.assign(new Error("通道那一句（台架）"), { detail: "原话（台架）" }));
    const pane = await placed(LOCAL);
    for (const c of cells(pane, "chores")) {
      expect(c.classList.contains("grey")).toBe(true);
      expect(c.title).toBe("通道那一句（台架）");
    }
  });

  it("★ 断开那台（画的是上次的）⇒ 不问 own-io、置灰、提示那台没问到的那一句", async () => {
    answers.set(LOCAL, report());
    lastSeen.set("devbox", report());
    const pane = await placed("devbox");
    for (const c of cells(pane, "chores")) {
      expect(c.classList.contains("grey")).toBe(true);
      expect(c.title).toBe("devbox 断开（台架）");
    }
    expect(asked).not.toContain("devbox");
  });
});
