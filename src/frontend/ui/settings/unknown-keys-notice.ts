/**
 * 「配置里有 app 不认识的键」的常驻提示：用户手写的键（打错字 / 抄了过期文档 / 已退役的旧名字）各模块认不出就一个字都不说，
 * 用户只看到「我明明写了，它没生效」⇒ 这里指名道姓说出来。
 * 认不出哪几个由本机后端判（诊断回包 `configUnknownKeys`，照盘上的先后），这里只摆，不拿顶层键主人表另算。
 * 常驻、没有「知道了」（它一直为真到用户去改那个文件；状态性警告不得只活在悬停 / 点击之后，同 `restart-notice.ts`）。
 * 射程：只认顶层键（子对象的 schema 归各自的主人）；不判值对不对。
 */
import { commands } from "../ipc/commands";
import { copyText } from "../copy-table";

/**
 * 提示条上那句话（纯函数，判据直接打在这里）；空列表 ⇒ `null`。文案受 `ui-copy-discipline.vitest.ts` 管
 * （`config.json` 是用户自己机器上的文件，那把尺子不把 `.json` 当源码住址）。
 */
export function unknownKeysMessage(keys: readonly string[]): string | null {
  if (keys.length === 0) return null;
  return (
    copyText("unknownKeysNotice.unknownKeysMessage.message", { keysCount: keys.length, keys: keys.join(copyText("kit.text.sep")) })
  );
}

/** 这个窗口里的那几条（各自的重画）。 */
const renders = new Set<(keys: readonly string[]) => void>();

/** 问本机后端一次、交给这个窗口里的各条；问不到 ⇒ 不动已显示的那句（问不到不等于那些键消失了）。 */
function ask(): void {
  void commands.diagnostics_report().then(
    (r) => {
      for (const render of renders) render(r.configUnknownKeys);
    },
    () => {},
  );
}

/**
 * 设置窗刚重读过配置（窗口是藏起来再开，那条不会自己重建）⇒ 再问后端一次：改对了就消、新出现的就出。
 * 读到的那一份不用（认不出哪几个只由后端判）；参数留着是因为调用处还交它。
 */
export function rerenderUnknownKeys(_cfg?: unknown): void {
  ask();
}

/** 常驻条，没有关闭按钮：建好就问后端一次，照回包摆。 */
export function createUnknownKeysBar(): HTMLElement {
  const bar = document.createElement("div");
  bar.className = "settings-unknown-keys-bar";
  bar.setAttribute("role", "status");
  bar.hidden = true;
  renders.add((keys) => {
    const msg = unknownKeysMessage(keys);
    bar.hidden = msg === null;
    bar.textContent = msg ?? "";
  });
  ask();
  return bar;
}
