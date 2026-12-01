<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# plan：命令参考

功能 `plan` 登记的 12 条入方向命令，各字段由代码生成。

## 目录

- `plan-list`：本机的 pb 工作区与分片（目录 ＝ 存活会话的工作目录 ∪ `dirs`，pb 自行向上查找工作区）
- `plan-read`：一个工作区的成品（几个仓库的图 · 状态 · 权力范围 · 校验；负责人与 signer 对到会话；不带 agent_view）
- `plan-cell-view`：一个节点的 agent 视角（agent 位于该节点时 pb 输出给它的内容，原样返回；点击时才运行 `pb dump --node`）
- `plan-command`：以用户身份代为运行 pb 命令：`continue` · `pause`（开关自动继续，作用于整个工作区）· `adopt`（接管 `slice` 指定的仓库，若不是当前仓库则先切换）· `render`（pb 把整张图写入系统临时目录，返回页面路径）· `repo`（在 `workspace` 目录登记 `path` 指定的分片，带 `domain`；与已有分片冲突时只按名称切换）；调用方带有 agent 身份时不代为运行用户命令
- `plan-new`：新建计划对话框所需的信息：该目录可选的领域（`pb dump --domains`）· pb 向上找到的工作区 · 仓库位置 · 路径最后一段冲突的分片 · 要运行的 `pb repo …` 命令；pb 不可用 · 版本过旧写在响应中
- `plan-pb-check`：检查一个路径能否作为 pb 使用（入口存在 · 可以启动），返回供人阅读的说明；在设置中保存 pb 路径前调用
- `plan-files`：文件窗口反查：该目录属于哪个分片的仓库、每个文件归属哪个节点（只查已读取过的工作区，不启动 pb）
- `plan-refs`：会话消息中提到的计划节点：按会话认领的块（否则按工作目录所在的分片）确定分片，把几段正文一次传给 pb 的 `dump --refs`，返回每段中的引用位置（UTF-16 下标 ＋ 编号后面的标题）；无法确定分片 · pb 不可用时每段为空
- `plan-ack`：认可一条待审阅项（只记录在 cc-monitor；键带条目版本，版本变化后该项重新出现）；推送一帧 `changed {plan}`，带新的计数
- `plan-unack`：取消一条认可（不存在也不报错）；推送一帧 `changed {plan}`，带新的计数
- `plan-return`：把用户的话投递给负责该节点的会话：后端拼成「人 · {编号} {标题}：{原话}」；无法识别会话时只提供复制，会话已结束时只提供复制或（`resume`）照常投递（投递时在本机恢复该会话），可投递时放入其输入队列；入队后记录一条已退回
- `plan-ask`：打开「问图」对话框前的查询：后端拼好开头一句（别名对应的句子 ＋「看 {编号}「{标题}」：」），别名默认选中本机记录的问图用别名；传入别名时将其记录为问图用别名

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `plan-list`

本机的 pb 工作区与分片（目录 ＝ 存活会话的工作目录 ∪ `dirs`，pb 自行向上查找工作区）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 20 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --plan-list` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlanListReq` · 响应 `PlanList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanList = { pb: PlanPb, workspaces: Array<PlanListWorkspace>, };
type PlanListReq = { 
/**
 * `true` ⇒ 已识别过的目录也重新查询 pb。
 */
fresh?: boolean | null, };
type PlanListSlice = { name: string, domain: string | null, current: boolean, progress: PlanProgress | null, needCount: number, error: string | null, stale: PlanStale | null, 
/**
 * 与该仓库视图数据中的值相同（原样复制）。
 */
said: PlanSliceSaid, };
type PlanListWorkspace = { workspace: string, repo: string | null, auto: boolean, rev: string, stale: PlanStale | null, needCount: number, bySession: { [key in string]: PlanSessionBlock }, slices: Array<PlanListSlice>, };
```

用到的共用类型（见文末「共用类型」）：`PlanPb` · `PlanProgress` · `PlanSessionBlock` · `PlanSessionSaid` · `PlanSliceSaid` · `PlanStale`

错误码：`bad_args`

#### `plan-read`

一个工作区的成品（几个仓库的图 · 状态 · 权力范围 · 校验；负责人与 signer 对到会话；不带 agent_view）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 20 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --plan-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlanReadReq` · 响应 `PlanRead`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanAudit = { 
/**
 * 报告路径，相对于工作区根目录。
 */
file: string, 
/**
 * 发起方；无法识别 ⇒ `null`。
 */
by: "person" | "agent" | null, 
/**
 * 由 agent 发起 ⇒ 该身份对应的会话（同负责人字段）；由人发起 ⇒ `null`。
 */
who: PlanWho | null, 
/**
 * 发起时刻（pb 原样：带时区的 ISO 8601）。
 */
startedAt: string | null, 
/**
 * 带编号发起 ⇒ 该编号（`project` ＝ 整个仓库）；不带 ⇒ `null`（审阅上次之后修改过的节点）。
 */
tree: string | null, 
/**
 * 应审阅的节点数。
 */
due: number, 
/**
 * 本次审阅的节点（编号，按顺序）。
 */
nodes: Array<string>, 
/**
 * 结果；无法识别 ⇒ `null`。
 */
status: "done" | "failed" | "unfinished" | null, 
/**
 * 校验结果中涉及这些节点的未通过项数。
 */
check: number, said: PlanAuditSaid, };
type PlanAuditSaid = { 
/**
 * 审图范围：带编号 ⇒ 该子树（「编号 标题」）· 整个仓库；不带 ⇒ 上次审图后修改过的节点。
 */
what: string, 
/**
 * 由人发起 ⇒ 说明文本；由 agent 发起 ⇒ `null`（按 `who` 显示标签）。
 */
by: string | null, 
/**
 * 结果：审图完成并报告的条数 · 未完成 · 无法启动的原因。
 */
result: string, 
/**
 * 发起时刻的文本（按查看端的时区）；pb 返回无法识别的值 ⇒ 原样显示。
 */
at: string | null, };
type PlanBlock = { id: string, 
/**
 * 根节点（最上层 ⇒ `project`）。
 */
cells: Array<string>, 
/**
 * 根节点下计入进度的直接子节点中已签收的数量；根节点不在仓库中 · 没有计入进度的子节点 ⇒ `null`。
 */
inside: PlanKids | null, dir: string | null, owner: PlanWho | null, phase: string | null, 
/**
 * 当前站位节点（编号）；`null` ⇒ 起点。
 */
at: string | null, 
/**
 * 划出它的排期项是否仍存在（false ⇒ 已删除，下一次 update 时并回）。
 */
listed: boolean, 
/**
 * 交接说明（pb 原文，不含认领码：认领码位置写作 `<认领码>`，句末说明从哪里获取）；无法提供 ⇒ `null`。
 */
handoff: string | null, 
/**
 * 无法提供的原因；已提供 ⇒ `null`。
 */
handoffError: string | null, 
/**
 * 「新会话接手」字段（由后端判定，界面原样显示；文案在 `handoff` · `handoffError`）。
 */
takeover: PlanTakeover, 
/**
 * 接手会话当前所在的分组（帧协议响应之前实时标注，见后端 `plan::groups`；pb 不知道分组）。
 */
groups: PlanBlockGroups, said: PlanBlockSaid, };
type PlanBlockGroups = { 
/**
 * 分组模块已响应 ⇒ 该会话所在的分组（按分组顺序；不在任何分组中 ⇒ 空）；没有接手会话 · 分组模块未响应 ⇒ 空。
 */
groups: Array<PlanGroup>, 
/**
 * 该列的文本：按顺序排列的分组名；没有任何分组（不在分组中 · 没有接手会话 · 未响应）⇒「—」。
 */
text: string, 
/**
 * 分组模块未响应 ⇒ 说明文本（「读取组失败 · …」，悬停查看）；已响应 · 无需查询 ⇒ `null`。
 */
unread: string | null, };
type PlanBlockSaid = { 
/**
 * 权力范围名：最上层 ⇒ 顶层文案；否则为根节点的标题（没有 ⇒ 根节点编号 ⇒ 块编号）。
 */
name: string, 
/**
 * 根节点下已签收的节点数（权力范围表的「里面」一列 · 手机本会话区块）；`inside` 为 `null` ⇒ `null`。
 */
inside: string | null, };
type PlanCell = { id: string, title: string | null, kind: string | null, body: string | null, parent: string | null, children: Array<string>, edges: PlanEdges, pointedBy: PlanEdges, files: Array<PlanFile>, 
/**
 * 状态中记录的值，每个值一项并带次数（pb 原样，按类中登记的顺序）。
 */
state: Array<PlanState>, 
/**
 * 状态行文本（「已签收 2 · decided」，同 `pb render`）；没有任何记录 ⇒ `null`。
 */
stateLine: string | null, 
/**
 * 以它为依据的节点（pb 提供）。
 */
evidencedBy: Array<string>, 
/**
 * 计入进度的：已记录完成值 ⇒ `done`，未记录 ⇒ `open`；类不允许记录完成值 ⇒ `null`（不计入任何分母）。
 */
statusCode: "done" | "open" | null, 
/**
 * 类为待定、尚未记录 decided。
 */
undecided: boolean, 
/**
 * 显示类别（图标 · 颜色）：按上面两个字段判定，两端据此选择。
 */
look: PlanLook, 
/**
 * 行右端的文本：状态行 ＋ 原因短词，以分隔符连接；都没有 ⇒ `null`。
 */
end: string | null, 
/**
 * 状态部分为空（未记录值、也没有指向它的未执行 sets）时的文本：计入进度且有子节点 ⇒ 随子节点状态；其他 ⇒ 未记录状态。
 * 有内容可显示 ⇒ `null`。
 */
quiet: string | null, 
/**
 * 行末的原因短词；没有原因 ⇒ `null`。
 */
whyShort: PlanWhyShort | null, 
/**
 * 节点自身写的、尚未执行的 sets。
 */
sets: Array<PlanSetsTo>, 
/**
 * 在其下添加节点需在哪个权力范围内进行（pb 的 `children_in`；最上层 ⇒ `project`）。
 */
block: string | null, 
/**
 * 是某个块的根节点 ⇒ 该块的编号（同 `blocks[].id`）；`project` 的根节点与非根节点 ⇒ `null`。
 */
rootOf: string | null, 
/**
 * 该权力范围的负责人（需要修改它时应联系的对象）。
 */
owner: PlanWho | null, 
/**
 * 有权修改其元数据的一方（pb 的 `signer`）。
 */
signer: PlanWho | null, 
/**
 * 其声明的 covers（节点编号或 `project`）。
 */
covers: Array<string>, 
/**
 * 通过 covers 管辖它的节点（由 pb 计算）。
 */
coveredBy: Array<string>, refs: PlanRefs, 
/**
 * 曾被退回 ⇒ 该次退回的状态；没有 ⇒ `null`。
 */
returned: PlanReturned | null, said: PlanCellSaid, };
type PlanCellSaid = { 
/**
 * 上层各级的「编号 标题」，从顶层向下拼接；顶层 ⇒ `null`。
 */
trail: string | null, 
/**
 * 根节点 ⇒ 完整文本「权力范围名 · 负责人名称 · 阶段」（没有负责人 · 阶段时省略对应部分）；不是根节点 ⇒ `null`。
 */
blockRoot: string | null, };
type PlanCheck = { unreadable: Array<PlanReadError>, 
/**
 * 元数据损坏但编号仍可识别的节点：无法判定，不包含在 `cells` 中。
 */
unparsed: Array<string>, red: Array<PlanRed>, };
type PlanEdges = { to: Array<string>, with: Array<string>, after: Array<string>, replaces: Array<string>, };
type PlanFile = { path: string, 
/**
 * 核对码；pb 返回无法识别的值 ⇒ `null`。
 */
stateCode: "ok" | "uncommitted" | "missing" | "empty" | "broken" | null, 
/**
 * pb 的说明文本（长度 · 损坏位置）。
 */
note: string | null, 
/**
 * 文件核对列的文本（存在 · 缺失 · 为空 · 损坏，由后端按核对码生成；无法识别的码 ⇒ `null`）。
 */
checkText: string | null, 
/**
 * 同一文件还被哪些节点声明（编号）。
 */
alsoBy: Array<string>, };
type PlanGroup = { id: string, title: string, };
type PlanKids = { done: number, of: number, };
type PlanLook = "done" | "open" | "undecided" | "none";
type PlanNeed = { key: string, kind: "top" | "red" | "ended" | "ask", block: string | null, cell: string | null, 
/**
 * 该事项关联的会话（提问的 · 已停止的会话）。
 */
sid: string | null, 
/**
 * 未通过的校验项在 `check.red` 中的位置。
 */
red?: number, 
/**
 * 该事项的标题（由后端按种类生成）。
 */
title: string, 
/**
 * 标题下方的文本行（顶层已签收数 · pb 的说明与修复方法 · 子节点已签收数 · 子 agent 由主会话接收）；负责人标签由出口附加，不在此处。
 */
lines: Array<string>, 
/**
 * 「第几条 / 共几条」（按确认记录去除已确认的事项后，剩余事项按顺序编号；尚未按确认记录标记 ⇒ `null`）。
 */
pos: string | null, 
/**
 * 负责人行（负责人名称，由后端生成）：提问 · 负责人已停止两种事项有此行；顶层全部签收 · 校验未通过 ⇒ `null`。
 */
who: string | null, };
type PlanPendingSet = { source: string | null, target: string | null, 
/**
 * 该次记录的文本：值（pb 的协议值转为文本）；移除一次 ⇒ `-值`。没有值 ⇒ `null`。
 */
said: string | null, 
/**
 * pb 的说明文本。
 */
blockedReason: string | null, };
type PlanRead = { pb: string | null, workspace: string, 
/**
 * 当前仓库（pb 的 `current_repo`）。
 */
repo: string | null, 
/**
 * 自动继续开没开（pb 的 `auto_continue`）。
 */
auto: boolean, 
/**
 * 可选的领域（`pb repo` 支持的每一种）。
 */
domains: Array<PlanDomain>, slices: Array<PlanSlice>, bySession: { [key in string]: PlanSessionBlock }, 
/**
 * 该输出的摘要：摘要变化才视为计划已变化。
 */
rev: string, readAt: number, 
/**
 * 上次采样字段（与读取时刻文本使用同一时钟）：该机器离线时，计划条据此显示该数据的读取时间。
 */
seen?: SeenAt, stale: PlanStale | null, needCount: number, };
type PlanReadError = { file: string | null, line: number | null, message: string | null, };
type PlanReadReq = { 
/**
 * 工作区根目录（`plan-list` 返回的值）。
 */
workspace: string, };
type PlanRed = { rule: string | null, what: string | null, 
/**
 * 应由哪个权力范围修改。
 */
block: string | null, fix: string | null, 
/**
 * `what` 中引用的节点（UTF-16 下标）。
 */
refs: Array<PlanRef>, };
type PlanRef = { start: number, end: number, ids: Array<string>, };
type PlanRefs = { title: Array<PlanRef>, body: Array<PlanRef>, };
type PlanReturned = { 
/**
 * 退回时刻（epoch ms）。
 */
at: number, atText?: string, to: PlanWho | null, state: "returned" | "unsure" | "landed", 
/**
 * 处理完成的方式：新增子节点 · 正文已修改。
 */
by: "child" | "body" | null, child: PlanReturnedChild | null, };
type PlanReturnedChild = { id: string, title: string | null, };
type PlanSetsTo = { target: string | null, value: string | null, 
/**
 * 添加一次 · 移除一次。
 */
op: "add" | "remove", };
type PlanSlice = { name: string, domain: string | null, 
/**
 * 仓库相对于工作区根目录的路径（pb 提供，原样使用；pb 未提供 ⇒ `null`）。
 */
path: string | null, current: boolean, 
/**
 * 只做计划：用户尚未执行 `pb adopt`（由 `plan-command adopt` 执行）。
 */
docsOnly: boolean, 
/**
 * 当前无法读取时的说明文本（pb 原样）。
 */
error: string | null, stale: PlanStale | null, bare: boolean, kinds: Array<PlanKind>, top: Array<string>, 
/**
 * 顶层进度；没有完成值 ⇒ `null`。
 */
progress: PlanProgress | null, 
/**
 * 计入进度、尚未签收的节点数。
 */
openCells: number, blocks: Array<PlanBlock>, 
/**
 * 已划出、尚未创建的权力范围。
 */
unbuiltBlocks: Array<PlanUnbuilt>, 
/**
 * 无归属文件（代码仓库无法读取 ⇒ `paths` 为 null、`why` 说明原因）。
 */
unowned: PlanUnowned, 
/**
 * 尚未执行的 sets（显示为虚线，原因写在目标节点上）。
 */
pendingSets: Array<PlanPendingSet>, check: PlanCheck, 
/**
 * 编号 ⇒「编号 标题」（图中的每个节点，包括排期中的 ＋ 归档中的；由后端拼接，界面凡显示编号处都使用它）。
 */
labels: { [key in string]: string }, cells: Array<PlanCell>, 
/**
 * 审图报告，每份一项，按发起顺序排列。
 */
audits: Array<PlanAudit>, needs: Array<PlanNeed>, 
/**
 * 该仓库的待审阅数（未确认的，不含提问）。
 */
needCount: number, 
/**
 * 最上层权力范围（`project`）曾被退回 ⇒ 该次退回的当前状态；从未退回 ⇒ `null`（缺失 ⇒ 同）。
 */
returned: PlanReturned | null, said: PlanSliceSaid, };
type PlanState = { value: string, count: number, };
type PlanTakeover = "open" | "no_line" | "running" | "unsure" | "merging";
type PlanUnbuilt = { id: string | null, cells: Array<string>, };
type PlanUnowned = { paths: Array<string> | null, why: string | null, };
type PlanWhyShort = { text: string, wait: boolean, };
type SeenAt = { 
/**
 * 记录的时刻（毫秒）。
 */
atMs: number, 
/**
 * 「采样于 12:03」（后端按文案表与该机器的时钟生成）。
 */
said: Words, };
```

用到的共用类型（见文末「共用类型」）：`Allow` · `AskEnd` · `AskKind` · `CanClose` · `CanSay` · `CanView` · `FactsClock` · `Life` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `PlanDomain` · `PlanEdgeWords` · `PlanKind` · `PlanProgress` · `PlanSessionBlock` · `PlanSessionSaid` · `PlanSliceSaid` · `PlanStale` · `PlanWho` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `failed` · `no_pb` · `not_workspace` · `pb_unsupported`

#### `plan-cell-view`

一个节点的 agent 视角（agent 位于该节点时 pb 输出给它的内容，原样返回；点击时才运行 `pb dump --node`）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-cell-view` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlanCellViewReq` · 响应 `PlanCellView`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanCellView = { view: string, };
type PlanCellViewReq = { 
/**
 * 工作区根目录。
 */
workspace: string, 
/**
 * 仓库名。
 */
slice: string, 
/**
 * 节点编号。
 */
id: string, };
```

错误码：`bad_args` · `failed` · `no_pb` · `no_view` · `not_workspace` · `pb_unsupported`

#### `plan-command`

以用户身份代为运行 pb 命令：`continue` · `pause`（开关自动继续，作用于整个工作区）· `adopt`（接管 `slice` 指定的仓库，若不是当前仓库则先切换）· `render`（pb 把整张图写入系统临时目录，返回页面路径）· `repo`（在 `workspace` 目录登记 `path` 指定的分片，带 `domain`；与已有分片冲突时只按名称切换）；调用方带有 agent 身份时不代为运行用户命令。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-command` · 写入语义：动作（不自动重试）

请求参数 `PlanCommandReq` · 响应 `PlanCmdReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanAdopted = { slice: string, 
/**
 * 仓库相对于工作区根目录的路径。
 */
path: string, 
/**
 * `true` ⇒ 已先将当前仓库切换为它（pb 的 `adopt` 只接管当前仓库）。
 */
switched: boolean, };
type PlanCmdReply = { rc: number, said: string | null, path: string | null, 
/**
 * 仅 `adopt` 时有：接管的仓库。
 */
adopted: PlanAdopted | null, };
type PlanCommandReq = { 
/**
 * 工作区根。
 */
workspace: string, 
/**
 * `continue` · `pause` · `adopt` · `render` · `repo`（`repo` 的 `workspace` 是新计划框里选的目录）。
 */
cmd: "continue" | "pause" | "adopt" | "render" | "repo", 
/**
 * `adopt` 接过哪一个仓库（仓库名）；别的动词不带。
 */
slice?: string | null, 
/**
 * `repo` 登记的仓库相对工作区根在哪；别的动词不带。
 */
path?: string | null, 
/**
 * `repo` 选的那一档领域（缺 ⇒ 不带）；别的动词不带。
 */
domain?: string | null, };
```

错误码：`bad_args` · `failed` · `no_pb` · `no_such_slice` · `not_workspace` · `pb_unsupported` · `refused`

#### `plan-new`

新建计划对话框所需的信息：该目录可选的领域（`pb dump --domains`）· pb 向上找到的工作区 · 仓库位置 · 路径最后一段冲突的分片 · 要运行的 `pb repo …` 命令；pb 不可用 · 版本过旧写在响应中。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-new` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlanNewReq` · 响应 `PlanNewForm`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanNewExisting = { slice: string, domain: string | null, };
type PlanNewForm = { 
/**
 * 找不到 pb ⇒ `missing`；pb 不支持 `dump --domains` ⇒ `unsupported`（两者都带说明文本）。
 */
pb: PlanPb, 
/**
 * pb 向上查找到的工作区根目录；找不到 ⇒ `null`（`root` 即成为工作区根目录）。
 */
workspace: string | null, 
/**
 * 在哪个目录中运行 `pb repo`（＝ `workspace`，没有 ⇒ 请求中的目录）。
 */
root: string, 
/**
 * 注册后的仓库名（路径最后一段 ＝ 仓库名；重名 ⇒ 已有的仓库）；路径为空 ⇒ `null`。
 */
slice: string | null, 
/**
 * 可选的领域（格式同 `PlanRead.domains`）。
 */
domains: Array<PlanDomain>, 
/**
 * 路径最后一段重名的已有仓库（领域创建后不可修改）。
 */
existing: PlanNewExisting | null, 
/**
 * 仓库的创建位置（绝对路径）；路径为空 ⇒ `null`。
 */
repoDir: string | null, 
/**
 * 路径下方的说明文本（「仓库 …」· 重名 ⇒「已有此片 · 软件 · 只切换」）；路径为空 ⇒ `null`。
 */
note: string | null, 
/**
 * 需要运行的命令；路径为空 ⇒ `null`。
 */
line: string | null, 
/**
 * 启动 pb 失败（超时 · 输出无法解析 · 其他退出码）：说明文本。
 */
failed: string | null, };
type PlanNewReq = { 
/**
 * 在哪个目录开（那台机器上的绝对路径；还不在也行）。
 */
dir: string, 
/**
 * 仓库相对工作区根在哪（最后一段是片名）；空 ⇒ 只问领域。
 */
path: string, 
/**
 * 选的那一档领域。
 */
domain?: string | null, };
```

用到的共用类型（见文末「共用类型」）：`PlanDomain` · `PlanEdgeWords` · `PlanKind` · `PlanPb`

错误码：`bad_args`

#### `plan-pb-check`

检查一个路径能否作为 pb 使用（入口存在 · 可以启动），返回供人阅读的说明；在设置中保存 pb 路径前调用。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-pb-check` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlanPbCheckReq` · 响应 `PlanPbCheck`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanPbCheck = { state: "ok" | "missing" | "no_entry" | "not_runnable", said: string, };
type PlanPbCheckReq = { 
/**
 * 要校验的插件根目录（那台机器上的绝对路径）。
 */
dir: string, };
```

错误码：`bad_args`

#### `plan-files`

文件窗口反查：该目录属于哪个分片的仓库、每个文件归属哪个节点（只查已读取过的工作区，不启动 pb）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-files` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlanFilesReq` · 响应 `PlanFiles`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanFileDup = { id: string, 
/**
 * 「编号 标题」，由后端拼接。
 */
label: string, title: string | null, };
type PlanFileOwner = { 
/**
 * 文件名（目录中的条目）。
 */
name: string, 
/**
 * 归属的节点（排期中最先声明它的节点）。
 */
id: string, 
/**
 * 「编号 标题」（没有标题 ⇒ 只写编号），由后端拼接。
 */
label: string, title: string | null, 
/**
 * 类不允许记录完成值 ⇒ `null`（不计入进度）。
 */
statusCode: "done" | "open" | null, 
/**
 * 状态行文本（后端按 pb 记录的值生成，如「已签收 2」）；没有任何记录 ⇒ `null`。
 */
status: string | null, 
/**
 * 节点所在的权力范围（权力范围根节点的标题）；位于最上层 ⇒ `null`。
 */
block: string | null, 
/**
 * 核对码；无法识别 ⇒ `null`。
 */
fileState: "ok" | "uncommitted" | "missing" | "empty" | "broken" | null, fileNote: string | null, 
/**
 * 同样声明它的其他节点（pb 校验报「两个节点声明同一个文件」）。
 */
dup: Array<PlanFileDup>, };
type PlanFiles = { workspace: string | null, slice: string | null, 
/**
 * 该仓库当前无法读取时的说明文本（此时条目为空）。
 */
unreadable: string | null, entries: Array<PlanFileOwner>, 
/**
 * 该目录中无归属的文件（文件名）；不属于任何仓库 · 仓库无法读取 · 代码仓库无法读取 ⇒ `null`。
 */
unowned: Array<string> | null, 
/**
 * 代码仓库无法读取、无法判断无归属文件时的说明文本（pb 原文）；可以判断 ⇒ `null`。
 */
unownedWhy: string | null, };
type PlanFilesReq = { 
/**
 * 目标机器上的绝对路径。
 */
dir: string, };
```

错误码：`bad_args`

#### `plan-refs`

会话消息中提到的计划节点：按会话认领的块（否则按工作目录所在的分片）确定分片，把几段正文一次传给 pb 的 `dump --refs`，返回每段中的引用位置（UTF-16 下标 ＋ 编号后面的标题）；无法确定分片 · pb 不可用时每段为空。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-refs` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlanRefsReq` · 响应 `PlanMsgRefs`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type AlertKind = "note" | "tip" | "important" | "warning" | "caution";
type Doc = { blocks: Array<MdBlock>, 
/**
 * 长正文分段：第 i 段（i ≥ 1）从 `blocks[segs[i-1]]` 起；只有一段时为空。
 */
segs: Array<number>, };
type Inl = string | InlNode;
type InlNode = { "t": "b", k: Array<Inl>, } | { "t": "i", k: Array<Inl>, } | { "t": "del", k: Array<Inl>, } | { "t": "c", x: string, } | { "t": "m", tex: string, m: MathBox | null, } | { "t": "a", href: string, k: Array<Inl>, } | { "t": "img", src: string, alt: string, } | { "t": "br" } | { "t": "fn", n: number, } | { "t": "ref", x: string, ids: Array<string>, label: string, };
type MathBox = { w: number, h: number, d: number, items: Array<MathItem>, };
type MathItem = { "t": "g", f: string | null, u: number, x: number, y: number, s: number, } | { "t": "l", x: number, y: number, w: number, th: number, dash: boolean, } | { "t": "r", x: number, y: number, w: number, h: number, } | { "t": "p", x: number, y: number, fill: boolean, d: Array<MathPath>, };
type MathPath = { "t": "m", x: number, y: number, } | { "t": "l", x: number, y: number, } | { "t": "c", x1: number, y1: number, x2: number, y2: number, x: number, y: number, } | { "t": "q", x1: number, y1: number, x: number, y: number, } | { "t": "z" };
type MdAlign = "none" | "left" | "center" | "right";
type MdBlock = { "t": "p", k: Array<Inl>, } | { "t": "h", level: number, k: Array<Inl>, } | { "t": "code", lang: string | null, x: string, cont: boolean, } | { "t": "math", tex: string, m: MathBox | null, } | { "t": "list", start: number | null, tight: boolean, items: Array<MdItem>, } | { "t": "quote", blocks: Array<MdBlock>, } | { "t": "alert", kind: AlertKind, blocks: Array<MdBlock>, } | { "t": "table", align: Array<MdAlign>, head: Array<Array<Inl>>, rows: Array<Array<Array<Inl>>>, } | { "t": "rule" } | { "t": "notes", items: Array<MdNote>, };
type MdItem = { task: boolean | null, blocks: Array<MdBlock>, };
type MdNote = { n: number, blocks: Array<MdBlock>, };
type PlanMsgRef = { start: number, end: number, ids: Array<string>, label: string, };
type PlanMsgRefs = { workspace: string | null, slice: string | null, refs: Array<Array<PlanMsgRef>>, docs: Array<Doc | null>, };
type PlanRefsReq = { sid: string, texts: Array<string>, docs: Array<Doc>, };
```

错误码：`bad_args`

#### `plan-ack`

认可一条待审阅项（只记录在 cc-monitor；键带条目版本，版本变化后该项重新出现）；推送一帧 `changed {plan}`，带新的计数。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-ack` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `PlanAckReq` · 响应 `PlanAckReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`PlanAckReply` · `PlanAckReq`

错误码：`bad_args` · `io_failed` · `no_such_need` · `not_ackable` · `not_read` · `review_unreadable`

#### `plan-unack`

取消一条认可（不存在也不报错）；推送一帧 `changed {plan}`，带新的计数。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-unack` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `PlanAckReq` · 响应 `PlanAckReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`PlanAckReply` · `PlanAckReq`

错误码：`bad_args` · `io_failed` · `not_read` · `review_unreadable`

#### `plan-return`

把用户的话投递给负责该节点的会话：后端拼成「人 · {编号} {标题}：{原话}」；无法识别会话时只提供复制，会话已结束时只提供复制或（`resume`）照常投递（投递时在本机恢复该会话），可投递时放入其输入队列；入队后记录一条已退回。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-return` · 写入语义：带幂等键（请求参数 `key` 是发起方生成的编号；相同编号的重复请求返回首次执行的结果）

请求参数 `PlanReturnReq` · 响应 `PlanReturnReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanReturnReply = { line: string, to: PlanWho | null, 
/**
 * `queued`（已放入该会话的输入队列，目标机器已持久化；在会话可接收时投递，已结束的会话先恢复）· `copy`（无法投递，只返回该行供复制）。
 */
result: "queued" | "copy", 
/**
 * `copy` 的原因：`unknown`（无法识别接手会话）· `ended`（已结束、未选择恢复）。
 */
why: string | null, said: string | null, };
type PlanReturnReq = { 
/**
 * 工作区根。
 */
workspace: string, 
/**
 * 片名。
 */
slice: string, 
/**
 * 格的编号；顶块 ⇒ `project`（标题是片名，送给顶块接手）。
 */
id: string, 
/**
 * 人的原话（换行并成空格）。
 */
text: string, 
/**
 * 这一次退回的编号（带键）：界面开框时铸，一个框一个，再交照原样带；投进队那一条的 id 是 `plan-{key}`。1–64 位 `[A-Za-z0-9_-]`。
 */
key: string, 
/**
 * `owner`（在长它的，缺省）· `signer`（签它的，pb 给了才有）。
 */
to?: "owner" | "signer", 
/**
 * 自报的前端（投进队的那一条记作发自它；投递时过 `terminal-input` 那一道身份门）。
 */
client?: string | null, 
/**
 * `true` ⇒ 目标会话已结束时照投（投递时在这台恢复它、这一行当它的第一句；人点了［恢复并退回］）。
 */
resume?: boolean | null, };
```

用到的共用类型（见文末「共用类型」）：`Allow` · `AskEnd` · `AskKind` · `CanClose` · `CanSay` · `CanView` · `FactsClock` · `Life` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `PlanWho` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `attachment_gone` · `child_timed_out` · `cut` · `doing` · `failed` · `id_reused` · `io_failed` · `no_pb` · `no_such_cell` · `no_target` · `not_workspace` · `pb_unsupported` · `queue_full` · `queue_unreadable` · `review_unreadable` · `text_too_long`

#### `plan-ask`

打开「问图」对话框前的查询：后端拼好开头一句（别名对应的句子 ＋「看 {编号}「{标题}」：」），别名默认选中本机记录的问图用别名；传入别名时将其记录为问图用别名。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plan-ask` · 在没有 tmux 的机器上不可用（hello 的 `unavailable` 列出该命令，错误码 `no_tmux`） · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `PlanAskReq` · 响应 `PlanAsk`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/plan/TypedCommands.ts`）：

```ts
type PlanAsk = { 
/**
 * 框顶那一句（「问图 · {标题}」）。
 */
title: string, 
/**
 * 预选的别名（这一问给的，或记着的那条）；没有 ⇒ `null`（框里那一格空着，选了才能起）。
 */
alias: string | null, 
/**
 * 开口那句：别名的那句 ＋ 换行 ＋「看 {编号}「{标题}」这一格：」；没有别名 / 别名没写 ⇒ 只有后一半。
 */
line: string, 
/**
 * 起在哪那一句（「tmux 里 · 号 lab（来自 look）· 进分组「看图」」，照别名合下来的写）；没有别名 ⇒ `null`。
 */
runs: string | null, };
type PlanAskReq = { 
/**
 * 工作区根。
 */
workspace: string, 
/**
 * 片名。
 */
slice: string, 
/**
 * 格的编号。
 */
id: string, 
/**
 * 改选的那条别名（记成这台问图用的）；缺 ⇒ 用记着的。
 */
alias?: string | null, };
```

错误码：`bad_args` · `child_timed_out` · `failed` · `io_failed` · `no_pb` · `no_such_alias` · `no_such_cell` · `no_tmux` · `not_workspace` · `pb_unsupported` · `refused` · `review_unreadable`

## 共用类型

```ts
type Allow = { "can": "yes" } | { "can": "no", why: Words, };
type AskEnd = { id: string, said: Words, stays: boolean, };
type AskKind = "approve" | "answer" | "plan";
type CanClose = { "can": "quiet" } | { "can": "menu" } | { "can": "no", why: Words, };
type CanSay = { "can": "yes", hint: Words, } | { "can": "no", why: Words, };
type CanView = { "can": "yes", said: Words, open: TermOpen, } | { "can": "no", why: Words, };
type FactsClock = { text: Words, from: number, };
type Life = { "is": "live", activity?: SessionActivity, } | { "is": "reconnectable" } | { "is": "ended", by?: string, } | { "is": "gone" } | { "is": "unclear" };
type Needs = { kind: NeedsKind, 
/**
 * 所等待的工具调用（工具名原样）；无法判定时为 `null`。
 */
tool: string | null, 
/**
 * 该调用的 id（记录中 `tool_use` 的 `id`）：界面据此把过程中的那一步显示为等待批准（文案表 `rsTurns.proc.awaitApprove` 条目）；无法判定时为 `null`。
 */
call: string | null, 
/**
 * 批准：该步的主参数（命令取能说明用意的那一段）；回答：问题原文第一行；计划 / 无法判定时为 `null`。
 */
what: string | null, 
/**
 * 写好的文字（等批准 · 等回答 · 需手动），前端原样显示。
 */
text: Words, 
/**
 * 固定条第一行（种类 ＋ 工具名：「等批准 · Bash」· 等批准 · 计划 · 等放行 · 联网 …，[`needs_head`]），前端原样显示；短格式字段是 `text`。
 */
head: Words, 
/**
 * 固定条中的等宽部分（批准 · 回答 · 放行带该步的主参数 / 问题；其他种类不带）时为 `null`。
 */
headCode: string | null, 
/**
 * 语气（始终为 `need`）。
 */
tone: Tone, 
/**
 * 处理顺序（小的先处理，前端只按它排序）：危险等级在高位（最上层的对话框先处理，再按危险等级），同一等级中等待越久值越小，
 * 不知道等待时长的排在该等级最后。计入的是生成这份结果时已等待的时长（在该机器的时钟上相减）；会话视图中的那一份按「不知道等待时长」的级别（视图固定不变）。
 */
rank: number, 
/**
 * 本次开始等待的时刻（毫秒，**该机器的时钟**）：pidfile 报告在等待时为它的 `statusUpdatedAt`；只根据挂起的待处理请求补出时为挂上的时刻。没有起点时为 `null`。
 * 固定值（视图与记录中是同一份，时钟走动不变）。前端的「已等待时长」＝（携带它的那份数据的 `sentAt` − 它）＋ 本机收到后经过的时间，不用本机时钟减它。
 */
sinceMs: number | null, 
/**
 * 该请求的处理方式（挂起的待处理请求，`control::sessions::asks`）：选项文字 · 样式 · 分段 · 是否需附言都已写好；没有挂起的请求 · 挂起的请求界面无法处理（只在后端 `agents::asks::Asked::manual` 一处判定，阻塞终端的那一种）时为 `null`，说明在 `manualText`。
 */
ask: NeedsAsk | null, 
/**
 * `ask` 为 `null` 时写好的说明（界面无法处理：「只能在终端里答」· 挂起的请求需在终端中处理时为「在终端中处理。」· 界面审批通道未接通的原因）；有 `ask` 时为 `null`。
 * **不变式**：`ask` 为 `null` ⇔ 该字段有文字；有 `ask` 时它的选项非空。两个字段只经 [`Needs::answer_with`] · [`Needs::manual`] 一起修改。
 */
manualText: Words | null, 
/**
 * 审批区块的标题：有 `ask` 时为 `head`，提问那一种再带题数（「{head} · n 题」）；没有 `ask` 时省略。前端原样显示。
 */
askHead?: Words, 
/**
 * 逐题显示端（手机抽屉）的标题：提问那一种为「{head} · {i}/n」，总题数已写好，题号留 `{i}` 占位符由前端填入（从 1 起）
 * （当前翻到哪一页是前端自己的状态）；其他种类 · 没有 `ask` 时省略。
 */
askPage?: Words, };
type NeedsAsk = { 
/**
 * 本次请求的 id（由后端分配，不是 agent 自己的）：回答时原样传回。
 */
id: string, 
/**
 * 种类（同 `needs.kind` 中的三种：approve · answer · plan）。
 */
kind: AskKind, 
/**
 * 工具名原样。
 */
tool: string, 
/**
 * 由子运行（agent）发出时为该运行 ＋ 写好的说明；主会话为 `null`。
 */
run: NeedsAskRun | null, 
/**
 * 一行摘要（命令中能说明用意的那一段 · 路径 · 第一道题）；无法确定时为 `null`。
 */
what: string | null, 
/**
 * 待批准内容的全文（命令全文 · 写入哪个文件及写入内容 · 计划原文），不截断。
 */
detail: string, 
/**
 * 可选的几项，已排序（「以后不再问」类选项不放在第一位）。
 */
choices: Array<NeedsChoice>, 
/**
 * 提问那一种的题目；其他种类为空。
 */
questions: Array<NeedsQuestion>, };
type NeedsAskRun = { 
/**
 * 该运行的 id（agent 给出的原样值）。
 */
id: string, 
/**
 * 请求方的说明（已写好）：名称（启动时的标签）· 类别（agent 给出的原样值，如 `general-purpose`），缺哪项就省略哪项；前端原样显示。
 */
text: Words, };
type NeedsChoice = { 
/**
 * 回答时传回的词（闭集见 `control::sessions::asks::verdict_of`）。
 */
id: string, text: Words, 
/**
 * 显示样式（前端据此渲染，不按 id · 顺序 · 分段自行选择）。
 */
look: NeedsChoiceLook, 
/**
 * 是否需要附言：none · optional · required。
 */
note: NeedsNote, 
/**
 * 所在分段（前端据此分段，不按 id 识别；每段一行 / 一组）。
 */
row: NeedsChoiceRow, 
/**
 * 回答时是否带上各题的答案（`AnswerReq.picks`）：只有提交答案的按钮才带。
 */
picks: boolean, };
type NeedsChoiceLook = "main" | "danger" | "plain" | "ghost";
type NeedsChoiceRow = "main" | "hold";
type NeedsKind = "approve" | "answer" | "plan" | "network" | "worker" | "goal" | "choose" | "unknown";
type NeedsNote = "none" | "optional" | "required";
type NeedsQuestion = { 
/**
 * `q0` · `q1` …（回答时 `picks` 以它为键）。
 */
id: string, text: string, 
/**
 * 题目标题，已写好（多选题带「多选」说明）；没有时为 `null`。
 */
head: string | null, multi: boolean, options: Array<NeedsQuestionOption>, 
/**
 * 始终为 `true`：每道题都允许填写自由文本（agent 对话框中的「Type something」）。
 */
other: boolean, };
type NeedsQuestionOption = { 
/**
 * `q0o0` …
 */
id: string, text: string, detail: string | null, };
type PlanAckReply = { key: string, 
/**
 * 该工作区当前的待审阅数。
 */
needCount: number, };
type PlanAckReq = { 
/**
 * 工作区根。
 */
workspace: string, 
/**
 * 片名。
 */
slice: string, 
/**
 * 那一条的键（`plan-read` 里 `needs[].key`）。
 */
key: string, };
type PlanDomain = { name: string | null, error: string | null, kinds: Array<PlanKind>, };
type PlanEdgeWords = { to: string | null, with: string | null, after: string | null, replaces: string | null, };
type PlanKind = { name: string | null, edgeWords: PlanEdgeWords, 
/**
 * 该类允许记录的状态值（按表中顺序）。
 */
values: Array<string>, };
type PlanPb = { state: "ok" | "missing" | "unsupported", 
/**
 * 不是 `ok` 时的说明文本（一行）。
 */
said: string | null, 
/**
 * 下一步（原因 · 处理方法，一行）；没有 ⇒ 缺失。
 */
hint?: string, version?: string, };
type PlanProgress = { done: number, of: number, };
type PlanSessionBlock = { slice: string, block: string, 
/**
 * 根节点（编号；点击会话头部的标签时选中它）。
 */
cell: string | null, 
/**
 * 根节点的标题；最上层 ⇒ `null`。
 */
title: string | null, top: boolean, phase: string | null, at: string | null, via: "session" | "subagent", said: PlanSessionSaid, };
type PlanSessionSaid = { 
/**
 * 权力范围名：同该权力范围的 [`PlanBlockSaid::name`]。
 */
name: string, 
/**
 * 会话头部的标签：仓库 · 权力范围名 · 阶段。
 */
mark: string, };
type PlanSliceSaid = { 
/**
 * 无法读取 ＋ 数据过期的说明：整体无法读取在前，该仓库无法读取在后；都没有 ⇒ `null`。
 */
strip: string | null, 
/**
 * 该仓库无法读取、只显示名称时的说明文本；可以读取 ⇒ `null`。
 */
bare: string | null, 
/**
 * 读取时刻的文本；时刻文本尚未生成 ⇒ `null`。
 */
readAt: string | null, 
/**
 * 顶层已签收的节点数（总览头部）；没有完成值 ⇒ `null`。
 */
top: string | null, 
/**
 * 大纲根行右端的「已完成/总数」；没有完成值 ⇒ `null`。
 */
root: string | null, };
type PlanStale = { said: string | null, raw: string | null, since: number, };
type PlanWho = { id: string, kind: "session" | "subagent" | "unknown", 
/**
 * 主会话 ⇒ 其自身；子 agent ⇒ 其所在的主会话；无法识别 ⇒ `null`。
 */
sid: string | null, 
/**
 * 等待用户处理时的类别（批准 · 回答 · 计划 · 未知）。
 */
needs: string | null, 
/**
 * 该会话当前的完整视图数据（无法识别 ⇒ 状态未知）。
 */
face: SessionFace, 
/**
 * 由后端生成的名称，两端原样显示：会话本身 ⇒ 该会话的标题（与标签页 · 会话列表使用同一规则）；
 * 子 agent ⇒「{主会话} 的 agent」；无法识别 ⇒ 无法识别的说明文本（id 截取首尾几位）。
 */
label: string, };
type SessionActivity = "working" | "needs_you" | "idle" | "background_work";
type SessionCan = { 
/**
 * 关闭其标签页。
 */
close: CanClose, 
/**
 * 恢复（启动一个新进程继续该记录）。
 */
resume: Allow, 
/**
 * 前置：将其所在的外部终端窗口切换到前台（标签页行末 ↗ · 右键菜单 · 会话头部 · 快捷键）。运行中 · 正在读取记录 · 程序已退出但 tmux 会话仍在 ⇒ 可以，
 * 与宿主类型无关（本机会话与远程会话相同：远程会话的窗口是查看端上运行 ssh 的终端）；查看端的桌面端能否前置窗口由其自行判断，不在此处表达。
 */
front: Allow, 
/**
 * 在终端里打开：另开一个终端窗口附加到其所在的终端（tmux 会话 · 托管终端）。不在宿主中 · 所在位置未知（终端列表中没有运行它的行）·
 * 已结束 · pidfile 表明无法附加 ⇒ 不可以。
 */
attach: Allow, 
/**
 * 查看其终端：在查看端打开其终端页（桌面底部抽屉 · 手机终端屏幕），见 [`CanView`]。
 */
view: CanView, 
/**
 * 程序已退出、tmux 会话仍在 ⇒ 附加到会话。
 */
reattach: Allow, 
/**
 * 换模型（`session-model`）。
 */
model: Allow, 
/**
 * 切换权限模式（`session-permission`）。
 */
permission: Allow, 
/**
 * 停止当前轮次（向该会话发送 Esc）：只在一轮正在运行时可用。
 */
stop: Allow, 
/**
 * 发送消息（消息流下方的输入框，`session-queue-put`）：在终端宿主中运行 · 目标机器不可见（进入待发送队列）· 已结束但可恢复（先恢复再发送）⇒ 可以，
 * `hint` 为输入框的占位文本；不在任何宿主中（非 cc-monitor 启动的）· 程序已退出 · 记录已不存在 · 未知 ⇒ 不可以，`why` 已生成。界面原样显示，不另行判断。
 */
say: CanSay, 
/**
 * 结束会话（右键菜单 · 多选 · 终端列表 · 占位页使用同一个确认对话框，提交 `sessions-stop`）：运行中且在终端宿主中（无法判断所在位置 ⇒ 提交后由目标机器确认）·
 * 程序已退出但 tmux 会话仍在 ⇒ 可以；不在任何宿主中 · 已结束 · 记录已不存在 · 未知 · 不可见 ⇒ 不可以，`why` 已生成。
 */
end: Allow, };
type SessionDot = "running" | "asks" | "needs-you" | "background" | "idle" | "exited" | "ended" | "gone" | "unknown";
type SessionFace = { dot: SessionDot, 
/**
 * 该会话的生命周期状态（当前活动只存在于「运行中」分支）。
 */
life: Life, 
/**
 * 目标机器不可见时仍然有效（已结束 · 记录已不存在）。
 */
settled: boolean, 
/**
 * 短名称（运行中 · 需手动 · 已结束 …）。
 */
name: Words, 
/**
 * 悬停文本。
 */
tip: Words, 
/**
 * 状态文本（静态文本，不含时长）：运行中且记录可读 ⇒ 目标机器按记录生成（正在执行的步骤 · 等待的类型 · 后台状态说明 …）；否则为该状态的固定文本。
 */
line: Words, 
/**
 * 动态计时部分（同一句文本，时长部分保留 `{dur}` ＋ 起点，由出口按当前时刻填入）；没有 ⇒ 不上线，使用 `line`。
 */
clock?: FactsClock, 
/**
 * 悬停卡片文本（等待中 ⇒ 等待的步骤 · 运行中 ⇒ 当前步骤 · 空闲 / 后台 ⇒ 最后一条消息）；没有 ⇒ 不上线。
 */
peek?: Words, tone: Tone, 
/**
 * 监控面板 · 组内的排序（小的在前）：等待用户 0 · 工作中 1 · 后台 2 · 空闲 / 未知 3 · Claude 已退出 4 · 已结束 / 记录已不存在 5。
 */
order: number, can: SessionCan, 
/**
 * 运行时使用账号库中的哪个账号：目标机器后端在发送 `session_added` 时读取会话进程环境判断一次，该会话之后的视图数据（含离开「运行中」后的）都携带它。
 * 该 agent 类型没有账号库 · 无法判断 · 非实时读取的视图数据（列表行 · 需手动处理行 · 会话关系）⇒ 不上线。
 */
account?: string, 
/**
 * 等待中的请求（格式同会话信息的 `needs`）：只经状态文本的生成入口（后端 `saying`）填写，界面据此显示回答区块；
 * 携带它 ⇒ 状态点为等待用户（待处理请求 · 需手动处理）。其他状态 · 不经状态文本生成的视图数据（列表行 · 终端面板 · 目标机器不可见时的数据）⇒ 不上线。
 */
needs?: Needs, 
/**
 * 上一条请求的结束方式（格式同会话信息的 `askEnd`，`id` 指明是哪一条）：只经后端 `ended` 入口填写（运行中会话的视图数据，与 `needs` 同时到达），
 * 界面据此显示回答区块的结束行。该会话尚无已结束的请求 · 又有新的挂起请求 · 不经运行中会话构造的视图数据（列表行 · 终端面板 · 目标机器不可见时的数据）⇒ 不上线。
 */
askEnd?: AskEnd, 
/**
 * 目标机器写出携带该视图数据的帧的时刻（目标机器时钟，毫秒）：只在写出会话三种帧时标记（后端 `wire::FrameExit::stamp_at`）；
 * 接收端（本机后端接收其他机器的 · 手机核心）据此将视图数据中目标机器的时刻换算为本机时间基准并去掉它（[`Frame::received_at`]），出口不读取它。后端内部传递的 · 响应中的视图数据 ⇒ 不上线。
 */
sentAt?: number, 
/**
 * 机器标签：其他机器的会话 ⇒ 该机器的名称（机器表中的键）；本机后端自己构造的视图数据 ⇒ 不上线。只经后端 `wire::stamp::Received::from_machine`
 * 标记：本机后端接收其他机器的会话三种帧时 · 该机器断开后转为未知状态的视图数据转发之前（`control::feeds`）。出口据此显示机器标签，不按来源区分本机与远程；
 * 尚未收到视图数据的标签页不显示。
 */
machine?: string, };
type TermOpen = { "kind": "attach", terminal?: string, } | { "kind": "resume" };
type Tone = "plain" | "fail" | "now" | "need" | "warn" | "busy" | "offline";
type Words = string;
```
