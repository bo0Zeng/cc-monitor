<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# translate：命令参考

功能 `translate` 登记的 4 条入方向命令，各字段由代码生成。

## 目录

- `translate-want`：屏上这几段要译文：有存的直接回，没有的攒一批去翻，翻好推 translate 主题
- `translate-set`：这条会话开 · 关「译」（关了清掉没译成的账）
- `translate-lang-read`：本机的目标语言与可选语言
- `translate-lang-set`：修改本机的目标语言

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `translate-want`

屏上这几段要译文：有存的直接回，没有的攒一批去翻，翻好推 translate 主题。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --translate-want` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `TranslateWant` · 响应 `TranslateNow`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/translate/TypedCommands.ts`）：

```ts
type TranslateUnit = { id: string, at: TranslateAt, };
type TranslateWant = { sid: string, units: Array<TranslateUnit>, };
```

用到的共用类型（见文末「共用类型」）：`AlertKind` · `Alt` · `CellState` · `Failed` · `Inl` · `InlNode` · `Lang` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote` · `TranslateAt` · `TranslateCell` · `TranslateNow`

错误码：`bad_args` · `failed`

#### `translate-set`

这条会话开 · 关「译」（关了清掉没译成的账）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --translate-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `TranslateSet` · 响应 `TranslateNow`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/translate/TypedCommands.ts`）：

```ts
type TranslateSet = { sid: string, on: boolean, };
```

用到的共用类型（见文末「共用类型」）：`AlertKind` · `Alt` · `CellState` · `Failed` · `Inl` · `InlNode` · `Lang` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote` · `TranslateAt` · `TranslateCell` · `TranslateNow`

错误码：`bad_args` · `failed`

#### `translate-lang-read`

本机的目标语言与可选语言。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --translate-lang-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `TranslateLangRead` · 响应 `TranslateLangs`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/translate/TypedCommands.ts`）：

```ts
type TranslateLangRead = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`Lang` · `LangChoice` · `TranslateLangs`

错误码：`bad_args` · `failed`

#### `translate-lang-set`

修改本机的目标语言。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --translate-lang-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `TranslateLangSet` · 响应 `TranslateLangs`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/translate/TypedCommands.ts`）：

```ts
type TranslateLangSet = { lang: Lang, };
```

用到的共用类型（见文末「共用类型」）：`Lang` · `LangChoice` · `TranslateLangs`

错误码：`bad_args` · `failed`

## 共用类型

```ts
type AlertKind = "note" | "tip" | "important" | "warning" | "caution";
type Alt = { "t": "prose", blocks: Array<MdBlock>, };
type CellState = { "t": "ready", alt: Alt, } | { "t": "pending", note: string, } | { "t": "failed", said: Failed, note: string, } | { "t": "same" };
type Failed = { code: string, said: string, detail: string, data?: unknown, };
type Inl = string | InlNode;
type InlNode = { "t": "b", k: Array<Inl>, } | { "t": "i", k: Array<Inl>, } | { "t": "del", k: Array<Inl>, } | { "t": "c", x: string, } | { "t": "m", tex: string, m: MathBox | null, } | { "t": "a", href: string, k: Array<Inl>, } | { "t": "img", src: string, alt: string, } | { "t": "br" } | { "t": "fn", n: number, } | { "t": "ref", x: string, ids: Array<string>, label: string, };
type Lang = "zh" | "en";
type LangChoice = { lang: Lang, label: string, };
type MathBox = { w: number, h: number, d: number, items: Array<MathItem>, };
type MathItem = { "t": "g", f: string | null, u: number, x: number, y: number, s: number, } | { "t": "l", x: number, y: number, w: number, th: number, dash: boolean, } | { "t": "r", x: number, y: number, w: number, h: number, } | { "t": "p", x: number, y: number, fill: boolean, d: Array<MathPath>, };
type MathPath = { "t": "m", x: number, y: number, } | { "t": "l", x: number, y: number, } | { "t": "c", x1: number, y1: number, x2: number, y2: number, x: number, y: number, } | { "t": "q", x1: number, y1: number, x: number, y: number, } | { "t": "z" };
type MdAlign = "none" | "left" | "center" | "right";
type MdBlock = { "t": "p", k: Array<Inl>, } | { "t": "h", level: number, k: Array<Inl>, } | { "t": "code", lang: string | null, x: string, cont: boolean, } | { "t": "math", tex: string, m: MathBox | null, } | { "t": "list", start: number | null, tight: boolean, items: Array<MdItem>, } | { "t": "quote", blocks: Array<MdBlock>, } | { "t": "alert", kind: AlertKind, blocks: Array<MdBlock>, } | { "t": "table", align: Array<MdAlign>, head: Array<Array<Inl>>, rows: Array<Array<Array<Inl>>>, } | { "t": "rule" } | { "t": "notes", items: Array<MdNote>, };
type MdItem = { task: boolean | null, blocks: Array<MdBlock>, };
type MdNote = { n: number, blocks: Array<MdBlock>, };
type TranslateAt = { "t": "prose", b: number, s: number, };
type TranslateCell = { id: string, at: TranslateAt, state: CellState, };
type TranslateLangs = { lang: Lang, choices: Array<LangChoice>, };
type TranslateNow = { on: boolean, lang: Lang, cells: Array<TranslateCell>, };
```
