<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# files：命令参考

功能 `files` 登记的 40 条入方向命令，各字段由代码生成。

## 目录

- `files-create`：在文件管理目标根底下新建一份此前不存在的文件
- `files-mkdir`：新建一个目录
- `files-rename`：重命名 / 在同一根目录内移动
- `files-delete`：删一组（文件 · 空目录 · 显式递归的整棵）
- `files-chmod`：一组改成同一个 unix 权限位
- `files-copy`：同根内复制一组
- `files-batch-stop`：取消一组复制 · 删除 · 修改权限操作
- `files-batch-run`：本机后端代窗口跑一组（复制 · 删除 · 改权限 · 两台之间搬）
- `files-batch-answer`：回答本机后端代为执行的批量操作中的同名冲突询问
- `files-text-part`：收一段要存的全文（体）
- `files-text-save`：全部内容已传完，保存到目标机器上的文件
- `files-pull`：把目标机器上的一个文件拉取到本机后端（有大小上限）
- `files-pull-part`：读取已拉取完成的文件中的一段（消息体）
- `files-extract`：解压到一个新目录
- `files-write-text`：覆盖写一份已经在的普通文件
- `files-delete-session`：删一份历史会话
- `files-archive-session`：归档一条会话
- `files-unarchive-session`：取消归档一条会话
- `files-stage-chunk`：存盘的一块进暂存区
- `files-commit-text`：按块读回、拼起来、覆盖写
- `files-commit-upload`：把暂存区里一份传完的上传件挪进目标
- `session-attachment-check`：开始传输前查询一次：本条消息的各个附件是否接受（上限 · 目录 · 工作目录是否可写）
- `session-attachment-commit`：把暂存区里传完的一份落进会话工作目录下一个新的附件目录
- `session-attachment-drop`：删除会话工作目录下的一个附件目录（草稿中移除的那个附件）
- `transfer-copy`：两台之间复制一组
- `files-browse`：告诉后端「这条连接现在在看哪几个目录」（各条连接的并集被盯着；连接断了摘掉它那份）
- `files-index-rebuild`：重建常驻文件名索引：走一遍，做完返回
- `files-grep`：在一个目录底下按内容搜
- `files-find`：在常驻索引里查
- `files-index-status`：索引的新鲜度 / 条目数 / 常驻字节
- `files-ls`：列一个目录的直接子项
- `files-stat`：一个路径的元数据
- `files-read-text`：读一份文本进编辑器
- `files-read-chunk`：按字节寻址分块读回
- `files-size`：算一个目录有多大
- `files-home`：后端这个用户的 home
- `files-case`：这个目录所在的盘比名字折不折大小写
- `files-menu`：选中这些项时桌面端菜单的视图数据
- `bookmarks-read`：本机的书签
- `bookmarks-edit`：切换 · 删 · 加几条书签，回改完的整份

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `files-create`

在文件管理目标根底下新建一份此前不存在的文件。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-create` · 写入语义：动作（不自动重试）

请求参数 `FilesCreateReq` · 响应 `FilesPathBytesReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesCreateReq = { root: WirePath, rel: WirePath, content?: WirePath, 
/**
 * `true` ⇒ `rel` 只允许是一段名字（界面原位新建 / 重命名时输入的名字）。
 */
single?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`FilesPathBytesReply` · `WirePath`

错误码：`bad_args` · `bad_name` · `bad_path` · `exists` · `io_failed` · `refused`

#### `files-mkdir`

新建一个目录。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-mkdir` · 写入语义：动作（不自动重试）

请求参数 `FilesMkdirReq` · 响应 `FilesPathReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesMkdirReq = { root: WirePath, rel: WirePath, single?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`FilesPathReply` · `WirePath`

错误码：`bad_args` · `bad_name` · `bad_path` · `exists` · `io_failed` · `refused`

#### `files-rename`

重命名 / 在同一根目录内移动。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-rename` · 写入语义：动作（不自动重试）

请求参数 `FilesRenameReq` · 响应 `FilesPathReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesRenameReq = { root: WirePath, from: WirePath, to: WirePath, single?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`FilesPathReply` · `WirePath`

错误码：`bad_args` · `bad_name` · `bad_path` · `exists` · `io_failed` · `refused`

#### `files-delete`

删一组（文件 · 空目录 · 显式递归的整棵）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-delete` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FilesDeleteReq` · 响应 `BatchReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`BatchOutcome` · `BatchReply` · `DeleteExpect` · `DeleteItem` · `FilesDeleteReq` · `ItemState` · `WirePath`

错误码：`bad_args` · `bad_path`

#### `files-chmod`

一组改成同一个 unix 权限位。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-chmod` · 在没有 unix 权限位的机器上不可用（hello 的 `unavailable` 列出该命令，错误码 `no_unix_mode`） · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FilesChmodReq` · 响应 `BatchReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`BatchOutcome` · `BatchReply` · `ChmodItem` · `FilesChmodReq` · `ItemState` · `WirePath`

错误码：`bad_args` · `bad_path` · `no_unix_mode` · `refused`

#### `files-copy`

同根内复制一组。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-copy` · 写入语义：动作（不自动重试）

请求参数 `FilesCopyReq` · 响应 `BatchReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`BatchOutcome` · `BatchReply` · `Conflict` · `Conflicts` · `CopyItem` · `Decide` · `FileKind` · `FilesCopyReq` · `ItemState` · `OnExists` · `WirePath`

错误码：`bad_args` · `bad_name` · `bad_path` · `exists`

失败时带 `data` 的错误码：`exists` ⇒ `Conflicts`

#### `files-batch-stop`

取消一组复制 · 删除 · 修改权限操作。

接受 `args` · 可取消 · CLI：`ccm -- --files-batch-stop` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FilesBatchStopReq` · 响应 `FilesBatchStopReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesBatchStopReply = { stopping: boolean, };
type FilesBatchStopReq = { ticket: string, };
```

错误码：`bad_args`

#### `files-batch-run`

本机后端代窗口跑一组（复制 · 删除 · 改权限 · 两台之间搬）。

接受 `args` · 可取消 · CLI：`ccm -- --files-batch-run` · 写入语义：带幂等键（请求参数 `ticket` 是发起方生成的编号；相同编号的重复请求返回首次执行的结果）

请求参数 `FilesBatchRunReq` · 响应 `BatchRun`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type BatchEnd = { "end": "done", reply: BatchReply, } | { "end": "failed", failed: Failed, } | { "end": "dropped" };
type BatchJob = { machine: Machine, order: BatchOrder, };
type BatchOrder = { "cmd": "files-copy", "args": FilesCopyReq } | { "cmd": "files-delete", "args": FilesDeleteReq } | { "cmd": "files-chmod", "args": FilesChmodReq } | { "cmd": "transfer-copy", "args": TransferCopyReq };
type BatchRun = { end: BatchEnd, 
/**
 * 该组的标题（`复制 5 项到 /proj/b`）。
 */
title: string, 
/**
 * 结果说明（失败 ⇒ 失败说明；取消 ⇒ 空串）。
 */
said: string, 
/**
 * 失败的各项，每项一行。
 */
lines: Array<string>, 
/**
 * 可复制的详情（没有 ⇒ 不显示按钮）。
 */
copy?: string, 
/**
 * 「重试失败的」对应的一组（没有失败项 ⇒ 缺失）。
 */
retry?: BatchJob, 
/**
 * 修改权限的撤销操作组（无法完全撤销 · 不是修改权限 ⇒ 空）。
 */
undo: Array<BatchJob>, };
type Failed = { code: string, said: string, detail: string, data?: unknown, };
type FilesBatchRunReq = { ticket: string, job: BatchJob, };
```

用到的共用类型（见文末「共用类型」）：`BatchOutcome` · `BatchReply` · `ChmodItem` · `CopyFrom` · `CopyItem` · `Decide` · `DeleteExpect` · `DeleteItem` · `FilesChmodReq` · `FilesCopyReq` · `FilesDeleteReq` · `ItemState` · `Machine` · `OnExists` · `TransferCopyReq` · `WirePath`

错误码：`bad_args`

#### `files-batch-answer`

回答本机后端代为执行的批量操作中的同名冲突询问。

接受 `args` · 可取消 · CLI：`ccm -- --files-batch-answer` · 写入语义：动作（不自动重试）

请求参数 `FilesBatchAnswerReq` · 响应 `FilesBatchAnswerReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesBatchAnswerReply = { taken: boolean, };
type FilesBatchAnswerReq = { ticket: string, answer?: Decide, picks?: { [key in string]: Decide }, };
```

用到的共用类型（见文末「共用类型」）：`Decide`

错误码：`bad_args`

#### `files-text-part`

收一段要存的全文（体）。

接受 `args` · 可取消 · CLI：`ccm -- --files-text-part` · 写入语义：动作（不自动重试）

请求参数 `FilesTextPartReq` · 响应 `FilesTextPartReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesTextPartReply = { bytes: number, };
type FilesTextPartReq = { ticket: string, seq: number, };
```

错误码：`bad_args`

#### `files-text-save`

全部内容已传完，保存到目标机器上的文件。

接受 `args` · 可取消 · CLI：`ccm -- --files-text-save` · 写入语义：动作（不自动重试）

请求参数 `FilesTextSaveReq` · 响应 `FilesWrittenReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesTextSaveReq = { ticket: string, machine: Machine, root: WirePath, rel: WirePath, parts: number, bytes: number, expect: Sha256Expect, };
```

用到的共用类型（见文末「共用类型」）：`FilesWrittenReply` · `Machine` · `Sha256Expect` · `Sha256Hex` · `WirePath`

错误码：`bad_args` · `stale` · `refused` · `unreachable` · `unknown_machine` · `io_failed`

#### `files-pull`

把目标机器上的一个文件拉取到本机后端（有大小上限）。

接受 `args` · 可取消 · CLI：`ccm -- --files-pull` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FilesPullReq` · 响应 `FilesPullReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesPullReply = { bytes: number, parts: number, };
type FilesPullReq = { ticket: string, machine: Machine, path: WirePath, cap: number, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `WirePath`

错误码：`bad_args` · `too_large` · `refused` · `unreachable` · `unknown_machine` · `io_failed`

#### `files-pull-part`

读取已拉取完成的文件中的一段（消息体）。

接受 `args` · 可取消 · CLI：`ccm -- --files-pull-part` · 写入语义：只读（幂等，可安全重试）

请求参数 `FilesPullPartReq` · 响应 `FilesPullPartReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesPullPartReply = { seq: number, };
type FilesPullPartReq = { ticket: string, seq: number, };
```

错误码：`bad_args`

#### `files-extract`

解压到一个新目录。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-extract` · 写入语义：动作（不自动重试）

请求参数 `FilesExtractReq` · 响应 `FilesTreeReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesExtractReq = { root: WirePath, rel: WirePath, fresh?: boolean, };
type FilesTreeReply = { path: WirePath, bytes: number, 
/**
 * `bytes` 格式化后的文字（同 [`LsEntry::size_text`]）。
 */
size_text: string, files: number, dirs: number, links: number, };
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `bad_path` · `exists` · `io_failed` · `refused` · `unsupported`

#### `files-write-text`

覆盖写一份已经在的普通文件。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-write-text` · 写入语义：条件写入（请求参数 `expect` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `FilesWriteTextReq` · 响应 `FilesWrittenReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesWriteTextReq = { root: WirePath, rel: WirePath, content: WirePath, expect: Sha256Expect, };
```

用到的共用类型（见文末「共用类型」）：`FilesWrittenReply` · `Sha256Expect` · `Sha256Hex` · `WirePath`

错误码：`bad_args` · `bad_path` · `io_failed` · `refused` · `stale`

#### `files-delete-session`

删一份历史会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-delete-session` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FilesDeleteSessionReq` · 响应 `FilesPathReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesDeleteSessionReq = { sid: string, };
```

用到的共用类型（见文末「共用类型」）：`FilesPathReply` · `WirePath`

错误码：`bad_args` · `io_failed` · `refused`

#### `files-archive-session`

归档一条会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-archive-session` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FilesArchiveSessionReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesArchiveSessionReq = { sid: string, };
```

错误码：`bad_args` · `io_failed` · `refused`

#### `files-unarchive-session`

取消归档一条会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-unarchive-session` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FilesUnarchiveSessionReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesUnarchiveSessionReq = { sid: string, };
```

错误码：`bad_args` · `io_failed` · `refused`

#### `files-stage-chunk`

存盘的一块进暂存区。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-stage-chunk` · 写入语义：动作（不自动重试）

请求参数 `FilesStageChunkReq` · 响应 `FilesStageChunkReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesStageChunkReply = { bytes: number, };
type FilesStageChunkReq = { key: string, seq: number, };
```

错误码：`bad_args` · `io_failed` · `refused`

#### `files-commit-text`

按块读回、拼起来、覆盖写。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-commit-text` · 写入语义：条件写入（请求参数 `expect` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `FilesCommitTextReq` · 响应 `FilesWrittenReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesCommitTextReq = { root: WirePath, rel: WirePath, key: string, chunks: number, bytes: number, expect: Sha256Expect, };
```

用到的共用类型（见文末「共用类型」）：`FilesWrittenReply` · `Sha256Expect` · `Sha256Hex` · `WirePath`

错误码：`bad_args` · `bad_path` · `io_failed` · `refused` · `stale`

#### `files-commit-upload`

把暂存区里一份传完的上传件挪进目标。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-commit-upload` · 写入语义：动作（不自动重试）

请求参数 `FilesCommitUploadReq` · 响应 `FilesPathBytesReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesCommitUploadReq = { root: WirePath, rel: WirePath, key: string, 
/**
 * 目标位置已有同名项：同批量复制（缺失 ⇒ `ask`：返回代码 `exists`，`data` 为同名清单，一个字节都不改动、数据块保留，修改选择后原样再次提交）。
 * 只有一项 ⇒ 不接受 `skip`（不需要放入就不要提交）。
 */
on_exists?: OnExists, expect: Sha256Expect, chunks?: number, bytes?: number, 
/**
 * `true` ⇒ `rel` 只允许是一段名字（界面上传单个文件：名字为本机文件的名字，或其他 App 传来的显示名）。无论是否提供，每一段都要经过该机器的命名规则检查。
 */
single?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`Conflict` · `Conflicts` · `Decide` · `FileKind` · `FilesPathBytesReply` · `OnExists` · `Sha256Expect` · `Sha256Hex` · `WirePath`

错误码：`bad_args` · `bad_name` · `bad_path` · `io_failed` · `refused` · `stale` · `exists`

失败时带 `data` 的错误码：`exists` ⇒ `Conflicts`

#### `session-attachment-check`

开始传输前查询一次：本条消息的各个附件是否接受（上限 · 目录 · 工作目录是否可写）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-attachment-check` · 写入语义：只读（幂等，可安全重试）

请求参数 `SessionAttachmentCheckReq` · 响应 `SessionAttachmentCheckReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type AttachItem = { name: string, bytes: number, dir?: boolean, };
type AttachRefused = "is_dir" | "too_big" | "too_many" | "too_much" | "dir_full" | "not_writable" | "no_session";
type AttachVerdict = { ok: boolean, 
/**
 * 按名称判定的类别（目录为文件夹；后端 `common/file_class.rs` 的 `class_of_name`）。
 */
class: FileClass, 
/**
 * 类别名称（由该机器写好，与文件管理「类型」列的用词相同）：chip 上的类别文字。
 */
class_text: string, why?: AttachRefused, said?: string, };
type SessionAttachmentCheckReply = { items: Array<AttachVerdict>, };
type SessionAttachmentCheckReq = { sid: Sid, items: Array<AttachItem>, };
```

用到的共用类型（见文末「共用类型」）：`FileClass` · `Sid`

错误码：`bad_args`

#### `session-attachment-commit`

把暂存区里传完的一份落进会话工作目录下一个新的附件目录。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-attachment-commit` · 写入语义：带幂等键（请求参数 `key` 是发起方生成的编号；相同编号的重复请求返回首次执行的结果）

请求参数 `SessionAttachmentCommitReq` · 响应 `SessionAttachmentCommitReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type SessionAttachmentCommitReply = { id: string, name: string, path: string, rel: string, bytes: number, sha256: Sha256Hex, class: FileClass, };
type SessionAttachmentCommitReq = { sid: Sid, key: string, 
/**
 * 原名（一段，需符合该机器的命名规则）。
 */
name: string, bytes: number, chunks?: number, expect: Sha256Expect, };
```

用到的共用类型（见文末「共用类型」）：`FileClass` · `Sha256Expect` · `Sha256Hex` · `Sid`

错误码：`bad_args` · `too_big` · `dir_full` · `not_writable` · `no_session` · `bad_name` · `io_failed` · `refused` · `stale` · `exists`

#### `session-attachment-drop`

删除会话工作目录下的一个附件目录（草稿中移除的那个附件）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-attachment-drop` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `SessionAttachmentDropReq` · 响应 `SessionAttachmentDropReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type SessionAttachmentDropReply = { removed: boolean, };
type SessionAttachmentDropReq = { sid: Sid, id: string, };
```

用到的共用类型（见文末「共用类型」）：`Sid`

错误码：`bad_args` · `no_session` · `not_writable` · `io_failed` · `refused`

#### `transfer-copy`

两台之间复制一组。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：动作（不自动重试）

请求参数 `TransferCopyReq` · 响应 `BatchReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`BatchOutcome` · `BatchReply` · `Conflict` · `Conflicts` · `CopyFrom` · `Decide` · `FileKind` · `ItemState` · `Machine` · `OnExists` · `TransferCopyReq` · `WirePath`

错误码：`bad_args` · `exists` · `unreachable` · `unknown_machine`

失败时带 `data` 的错误码：`exists` ⇒ `Conflicts`

#### `files-browse`

告诉后端「这条连接现在在看哪几个目录」（各条连接的并集被盯着；连接断了摘掉它那份）。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `BrowseReq` · 响应 `BrowseReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type BrowseReply = { added: number, removed: number, 
/**
 * 超过列表上限而未接受的目录。
 */
rejected: number, browse_watch_cap: number, 
/**
 * 实际挂上的监听器个数。
 */
watching: number, watch_failed: number, 
/**
 * 挂载监听器失败时的原始错误信息。
 */
watch_error: string | null, };
type BrowseReq = { dirs: Array<WirePath>, };
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `bad_path`

#### `files-index-rebuild`

重建常驻文件名索引：走一遍，做完返回。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-index-rebuild` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `RebuildReq` · 响应 `RebuildReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type RebuildReply = { path: WirePath, entries: number, resident_bytes: number, unreadable_dirs: number, unreadable_paths: Array<WirePath>, truncated: boolean, skipped_mounts: number, };
type RebuildReq = { path?: WirePath, };
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `already_rebuilding` · `bad_path` · `no_home` · `unreadable`

#### `files-grep`

在一个目录底下按内容搜。

接受 `args` · 可取消 · CLI：`ccm -- --files-grep` · 写入语义：只读（幂等，可安全重试）

请求参数 `GrepReq` · 响应 `GrepReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type GrepHit = { path: WirePath, 
/**
 * 相对于搜索起点的路径。
 */
rel: WirePath, line: number, text: WirePath, 
/**
 * 该文件中一共命中多少处。
 */
matches: number, lines: Array<GrepLine>, };
type GrepLine = { line: number, text: WirePath, 
/**
 * 命中部分的字节区间（最多一段）。
 */
marks: Array<[number, number]>, };
type GrepReply = { path: WirePath, hits: Array<GrepHit>, files: number, bytes: number, links: number, skipped_binary: number, skipped_large: number, skipped_mounts: number, unreadable: number, 
/**
 * 本次使用的命中上限。
 */
limit: number, truncated: boolean, 
/**
 * 未搜索完就停止的原因；已搜索完（或被取消）⇒ `null`。
 */
stopped: GrepStopped | null, };
type GrepReq = { path: WirePath, 
/**
 * 要搜索的字节串（1..=256 字节）。
 */
needle: WirePath, ignore_ascii_case?: boolean, 
/**
 * 最多返回多少条命中（缺失 · 0 ⇒ 后端默认；超过上限按上限）。
 */
limit?: number, };
type GrepStopped = "hits" | "bytes";
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `bad_path` · `unreadable`

#### `files-find`

在常驻索引里查。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-find` · 写入语义：只读（幂等，可安全重试）

请求参数 `FindReq` · 响应 `FindReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type FilesFindHit = { path: WirePath, kind: FileKind, 
/**
 * 显示哪种图标（索引不跟随链接 ⇒ 链接显示 [`FileClass::Link`]）。
 */
class: FileClass, 
/**
 * 相对于搜索起点的路径（所在目录）。
 */
location: WirePath, size: number | null, 
/**
 * `size` 格式化后的文字（同 [`LsEntry::size_text`]）；`size` 缺失 ⇒ 缺失。
 */
size_text?: string, mtime_secs: number | null, mtime_text: string | null, 
/**
 * 命中部分的字节区间。
 */
marks: Array<[number, number]>, 
/**
 * 是否为隐藏文件（同 [`LsEntry::hidden`]；索引中没有属性字段 ⇒ 只按名字是否以点开头判断）。手写的响应缺少此字段 ⇒ `false`。
 */
hidden: boolean, };
type FindReply = { hits: Array<FilesFindHit>, 
/**
 * 本次搜索的起点（缺少 `under` ⇒ 用户主目录；都无法确定 ⇒ `null`）。
 */
start: WirePath | null, sort: FindSort, desc: boolean, total_hits: number, truncated: boolean, scanned: number, index_missing: boolean, stale: boolean, index_root: WirePath | null, 
/**
 * 搜索位置在索引覆盖范围之外。
 */
out_of_index: boolean, cover_root: WirePath | null, seq: number | null, offset: number, 
/**
 * 状态行左侧，由目标机器生成：「起点目录 以下 · 多少个」（起点无法确定 ⇒ 只给数量）。
 */
scope_text: string, 
/**
 * 状态行右侧，由目标机器生成：「文件清单 · 多久之前」；从未建立过 ⇒ 对应的未建立说明。
 */
fresh_text: string, };
type FindReq = { 
/**
 * 窗口原样发来的搜索词。
 */
query: string, under?: WirePath, scope?: FindScope, 
/**
 * 同一搜索框的第几次查询（新序号到达后，旧查询停止）。
 */
seq?: number, 
/**
 * 哪一个搜索框。
 */
stream?: string, offset?: number, limit?: number, sort?: FindSort, desc?: boolean, };
type FindScope = "under" | "machine";
type FindSort = "relevance" | "name" | "location" | "mtime" | "size";
```

用到的共用类型（见文末「共用类型」）：`FileClass` · `FileKind` · `WirePath`

错误码：`bad_args` · `bad_path` · `bad_query` · `superseded`

#### `files-index-status`

索引的新鲜度 / 条目数 / 常驻字节。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-index-status` · 写入语义：只读（幂等，可安全重试）

请求参数 `IndexStatusReq` · 响应 `IndexStatusReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type IndexStatusReply = { index_missing: boolean, entries: number, resident_bytes: number, unreadable_dirs: number, 
/**
 * 无法进入的目录（前 20 个）。
 */
unreadable_paths: Array<WirePath>, truncated: boolean, 
/**
 * 未进入的挂载点个数。
 */
skipped_mounts: number, age_secs: number, rewalk_interval_secs: number, stale: boolean, browse_watches: number, browse_watch_cap: number, cold_first_build_secs: number, 
/**
 * 清单不完整的说明，由目标机器生成（已截断 · 未进入的挂载点）；都没有 ⇒ 空。
 */
hole_texts: Array<string>, 
/**
 * 「n 个目录无权限」，由目标机器生成；没有 ⇒ `null`。
 */
unreadable_text: string | null, };
type IndexStatusReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args`

#### `files-ls`

列一个目录的直接子项。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（整个响应为 `files_ls`） · CLI：`ccm -- --files-ls` · 写入语义：只读（幂等，可安全重试）

请求参数 `LsReq` · 响应 `SyncPatch<LsHead, LsEntry>`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type Crumb = { name: WirePath, path: WirePath, };
type LsHead = { 
/**
 * 所列目录的显示形式（由目标机器按自身用户主目录写成 `~/…`，原始字节），两端直接使用。
 */
shown: WirePath, 
/**
 * 上一级；已到根 ⇒ `null`。
 */
up: WirePath | null, 
/**
 * 从根到当前目录的每一段，根在最前（由目标机器按自身路径规则切分：Windows 的盘符段为 `C:\`）。
 */
crumbs: Array<Crumb>, 
/**
 * 结果之后还有更多（被 `limit` 截断）。
 */
truncated: boolean, 
/**
 * 目录中一共读到多少项（全量：含被 `limit` 截掉的、`after` 之前的；只列文件夹时只统计文件夹）。
 */
total: number, 
/**
 * 有多少项无法读取（如实计数，不静默遗漏）。
 */
unreadable: number, 
/**
 * 所列目录就是该机器的用户主目录（「主目录」项是否高亮依据它；无法获取主目录 ⇒ `false`；手写的响应缺少此字段 ⇒ `false`）。
 */
at_home: boolean, 
/**
 * 本次实际排序所用的列（由目标机器按 [`LsReq::sort`] 排序的列；缺少 `sort` ⇒ `name`）：表头箭头显示在该列上，
 * 而不是窗口自己记录的列（点击新列后响应尚未到达时，箭头仍在原列）；手写的响应缺少此字段 ⇒ `name`。
 */
by: LsSortBy, 
/**
 * 本次排序是否为降序（由目标机器按 [`LsReq::sort`] 判断；表头箭头据此显示；手写的响应缺少此字段 ⇒ `false`）。
 */
descending: boolean, 
/**
 * 分页：查询时提供了 `limit` 或 `after`、且结果之后还有更多 ⇒ 本次结果最后一行的键（下一页原样传回 [`LsReq::after`]）；
 * 其他情况缺失（不写 `null`）。
 */
next?: string, 
/**
 * 与 `next` 同时出现：`total` 是否为精确值（`false` ⇒ 只是下界）。目录全部读完才排序 ⇒ 出现时总是 `true`。
 */
exact?: boolean, };
type LsReq = { path: WirePath, 
/**
 * 本次最多返回多少条（缺失 · 0 ⇒ 后端默认 1000）：排序之后截断，截断后的结果才是集合（[`LsHead::truncated`]）。
 */
limit?: number, 
/**
 * `true` ⇒ 只列出文件夹（含指向目录的链接）；截断与计数都只统计文件夹。
 */
dirs_only?: boolean, 
/**
 * 按哪一列排序（缺失 ⇒ 名称）。目录（含指向目录的链接）总是在前；截断在排序之后进行。
 */
sort?: LsSort, 
/**
 * 客户端已有结果的标记（上一次响应的 `held`，原样传回）：缺失 ⇒ 全量。只有查询条件相同（目录 · 排序方式 · 只列文件夹 · 上限）时才有效。
 */
held?: SyncHeld, 
/**
 * 只要排序后结果中的一个窗口；缺失 ⇒ 全量（最多 `limit` 条）。
 */
range?: SyncRange, 
/**
 * 分页游标：上一页响应的 [`LsHead::next`] 原样传回（该行的键，与 `order` 中的键相同）。提供 ⇒ 本次结果从排序后的全量结果中
 * 该项之后开始、最多 `limit` 条；该项当前不在列表中 ⇒ `bad_args`。缺失 ⇒ 从头开始。
 */
after?: string, };
type LsSort = { by: LsSortBy, reverse?: boolean, };
type LsSortBy = "name" | "size" | "mtime" | "type";
type SeenAt = { 
/**
 * 记录的时刻（毫秒）。
 */
atMs: number, 
/**
 * 「采样于 12:03」（后端按文案表与该机器的时钟生成）。
 */
said: Words, };
type SyncHead<H> = { total: number, info: H, };
type SyncHeld = string;
type SyncPatch<H, T> = { held: SyncHeld, whole: boolean, same: boolean, order: Array<string> | null, up: { [key in string]: T }, head: SyncHead<H> | null, 
/**
 * 该响应在目标机器上的采样时间（时刻 ＋ 已生成的「采样于 …」）：不计入摘要（每次查询都是当前时刻，计入后就永远无法返回 `same`），`same` 响应也携带；
 * 离线时客户端原样显示。只有填写它的集合携带（目前是 `files-ls`，由文件窗口的断线提示条读取），其他集合省略。
 */
seen?: SeenAt, };
type SyncRange = { from: number, limit: number, };
type Words = string;
```

用到的共用类型（见文末「共用类型」）：`FileClass` · `FileKind` · `Gate` · `Gates` · `LinkTo` · `LsEntry` · `PreviewGate` · `TextPreview` · `WirePath`

错误码：`bad_args` · `bad_path` · `denied` · `not_dir` · `not_found` · `unreadable`

#### `files-stat`

一个路径的元数据。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-stat` · 写入语义：只读（幂等，可安全重试）

请求参数 `StatReq` · 响应 `StatReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type StatReply = { path: WirePath, 
/**
 * 上一级（由目标机器按自身路径规则切分）；已到根 ⇒ `null`。
 */
up: WirePath | null, kind: FileKind, size: number, 
/**
 * `size` 格式化后的文字（同 [`LsEntry::size_text`]）。
 */
size_text: string, readonly: boolean, 
/**
 * unix 权限位的低 12 位；非 unix 时缺失。
 */
mode?: number, mtime_secs?: number, mtime_text?: string, mtime_full?: string, 
/**
 * 属主名（查不到名字时给出 uid 数字字符串）；非 unix ⇒ `null`。
 */
owner: string | null, 
/**
 * 路径本身是链接 ⇒ 链接目标原文；否则 ⇒ `null`。
 */
link_target: WirePath | null, };
type StatReq = { path: WirePath, };
```

用到的共用类型（见文末「共用类型」）：`FileKind` · `WirePath`

错误码：`bad_args` · `bad_path` · `unreadable`

#### `files-read-text`

读一份文本进编辑器。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-read-text` · 写入语义：只读（幂等，可安全重试）

请求参数 `ReadTextReq` · 响应 `ReadTextReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type ReadTextReply = { path: WirePath, text: string, bytes: number, 
/**
 * 所读字节的 SHA-256（小写十六进制）：保存时作为 `expect` 传回。
 */
sha256: string, };
type ReadTextReq = { path: WirePath, 
/**
 * 本次允许读取的上限（每次都必须提供，1..=8 MiB）。
 */
max_bytes: number, };
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `bad_path` · `not_text` · `too_large` · `unreadable`

#### `files-read-chunk`

按字节寻址分块读回。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-read-chunk` · 写入语义：只读（幂等，可安全重试）

请求参数 `ReadChunkReq` · 响应 `ReadChunkReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type ReadChunkReply = { path: WirePath, offset: number, 
/**
 * 整个文件的大小。
 */
size: number, eof: boolean, };
type ReadChunkReq = { path: WirePath, offset: number, len: number, };
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `bad_path` · `not_text` · `unreadable`

#### `files-size`

算一个目录有多大。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-size` · 写入语义：只读（幂等，可安全重试）

请求参数 `SizeReq` · 响应 `SizeReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type SizeReply = { path: WirePath, bytes: number, 
/**
 * `bytes` 格式化后的文字（同 [`LsEntry::size_text`]）。
 */
size_text: string, files: number, dirs: number, links: number, other: number, skipped_mounts: number, unreadable_dirs: number, 
/**
 * 该项计算结果的说明（由目标机器生成：名字 · 大小 · 多少个文件和目录 · 未计入的项数）；前端直接显示。
 */
said: string, };
type SizeReq = { path: WirePath, };
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `bad_path` · `unreadable`

#### `files-home`

后端这个用户的 home。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-home` · 写入语义：只读（幂等，可安全重试）

请求参数 `HomeReq` · 响应 `FilesPathReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type HomeReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`FilesPathReply` · `WirePath`

错误码：`bad_args` · `no_home`

#### `files-case`

这个目录所在的盘比名字折不折大小写。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-case` · 写入语义：只读（幂等，可安全重试）

请求参数 `CaseReq` · 响应 `CaseReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type CaseReply = { folds: boolean, };
type CaseReq = { path: WirePath, };
```

用到的共用类型（见文末「共用类型」）：`WirePath`

错误码：`bad_args` · `bad_path`

#### `files-menu`

选中这些项时桌面端菜单的视图数据。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --files-menu` · 写入语义：只读（幂等，可安全重试）

请求参数 `FilesMenuReq` · 响应 `DeskMenu`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type ActState = { action: Action, text: string, why: string | null, };
type Action = "open" | "edit" | "view" | "copy" | "download" | "size" | "extract" | "cross_copy" | "across" | "copy_to" | "rename" | "chmod" | "delete" | "properties";
type ChmodAsk = { title: string, line: string, prefill: string | null, };
type Cut = "machine" | "monitor";
type DeskEntry = { item: Item, text: string, why: string | null, };
type DeskMenu = { groups: Array<Array<DeskEntry>>, acts: Array<ActState>, 
/**
 * 请求参数提供了 `modes` 且「修改权限」可用 ⇒ 该对话框的文字；否则缺失。
 */
chmod?: ChmodAsk, 
/**
 * 单选且「复制」可用 ⇒ 「复制为」对话框的默认名；否则缺失。
 */
copy_as?: string, };
type FilesMenuReq = { 
/**
 * 选中项在 `files-ls` 响应中的原始行（目标机器判定好的字段原样传回；本机后端按 `pick_core::PickIn::of_ls` 解析）。
 */
picked: Array<LsEntry>, here: Here, 
/**
 * 单选的文件所属计划条目的标题（`plan-files` 响应中由目标机器生成，原样传回）：提供 ⇒ 删除组之前多一组「在计划里看」。
 */
plan: string | null, 
/**
 * 逐项读回的权限位（`files-stat` 的 `mode`，与 `picked` 一一对应，`None` ＝ 该项未读到）：提供 ⇒ 响应附带修改权限对话框（[`DeskMenu::chmod`]）。
 */
modes?: Array<number | null>, };
type Here = { offline: Cut | null, unavailable: Array<string>, };
type Item = { "act": Action } | "in_plan" | "mkdir" | "new_file" | "upload" | "term" | "select_all";
```

用到的共用类型（见文末「共用类型」）：`FileClass` · `FileKind` · `Gate` · `Gates` · `LinkTo` · `LsEntry` · `PreviewGate` · `TextPreview` · `WirePath`

错误码：`bad_args`

#### `bookmarks-read`

本机的书签。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --bookmarks-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `BookmarksReadReq` · 响应 `Bookmarks`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type BookmarksReadReq = { 
/**
 * 各栏当前的目录（该机器上的绝对路径）：响应的 `here` 给出每一个是第几条。
 */
at?: Array<string>, };
```

用到的共用类型（见文末「共用类型」）：`Bookmarks`

错误码：`bad_args` · `io_failed` · `bookmarks_unreadable`

#### `bookmarks-edit`

切换 · 删 · 加几条书签，回改完的整份。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --bookmarks-edit` · 写入语义：动作（不自动重试）

请求参数 `BookmarksEditReq` · 响应 `Bookmarks`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/files/TypedCommands.ts`）：

```ts
type BookmarksEditReq = { op: "toggle" | "remove" | "add", 
/**
 * 要操作的目录（该机器上的绝对路径；按规范化之后的形式比较与存储）。
 */
dirs: Array<string>, 
/**
 * 各栏当前的目录：响应的 `here` 给出每一个在修改后的列表中是第几条。
 */
at?: Array<string>, };
```

用到的共用类型（见文末「共用类型」）：`Bookmarks`

错误码：`bad_args` · `io_failed` · `bookmarks_unreadable`

## 共用类型

```ts
type BatchOutcome = { key: string, state: ItemState, 
/**
 * 写入位置（已完成的项；保留两份时为新取的名字）。
 */
path?: WirePath, 
/**
 * 保留两份时新取的名字（只有一段）。
 */
new_name?: WirePath, 
/**
 * 该项写入了多少字节（复制 · 传输）。
 */
bytes?: number, 
/**
 * 该项复制了多少个文件 · 多少个目录（复制：目录项为整棵树的数量）。
 */
files?: number, dirs?: number, 
/**
 * 该项删除了多少条（删除：整棵树按条数计；中途取消时为已删除的条数）。
 */
removed?: number, 
/**
 * 修改权限之前的低 12 位（撤销 ＝ 用它再修改一次；无法读取则缺失）。
 */
before?: number, 
/**
 * 失败项的代码（与单条命令的代码表相同：`refused` · `io_failed` · `stale` · `no_unix_mode` · `exists` …）。
 */
code?: string, 
/**
 * 原因词（闭集，与界面「失败 · X」单元格相同）。
 */
reason?: string, 
/**
 * 可复制的详情（底层说明 ＋ 原始错误信息），不显示在界面的结果行中。
 */
detail?: string, };
type BatchReply = { outcomes: Array<BatchOutcome>, said: string, };
type Bookmarks = { dirs: Array<string>, 
/**
 * 请求参数 `at` 中的每个路径（不做修改，直接作为键）⇒ 它规范化之后在 `dirs` 中的下标；不在书签中的不列，未查询 ⇒ 空。
 */
here?: { [key in string]: number }, };
type ChmodItem = { rel: WirePath, };
type Conflict = { 
/**
 * 同 [`BatchOutcome::key`]。
 */
key: string, 
/**
 * 目标位置的名字（一段）。
 */
name: WirePath, 
/**
 * 要放入的项的类型。
 */
kind: FileKind, 
/**
 * 要放入的项的大小（文件）。
 */
size?: number, 
/**
 * `size` 格式化后的文字（`2.1 MB`）。
 */
size_text?: string, 
/**
 * 要放入的项的修改时间，由后端按查看方机器的时钟格式化（当天 `14:02` · 当年 `10-12 14:02` · 其他年份带年份）。
 */
mtime_text?: string, 
/**
 * 已存在的项的类型。
 */
there: FileKind, 
/**
 * 已存在的项的大小（文件）格式化后的文字。
 */
there_size_text?: string, 
/**
 * 已存在的项的修改时间（格式同 [`Conflict::mtime_text`]）。
 */
there_mtime_text?: string, 
/**
 * 该项可选的处理方式（由后端决定，界面直接显示、不另行判断）：任一端为目录 ⇒ 不提供覆盖（目录不合并）。
 */
answers: Array<Decide>, };
type Conflicts = { conflicts: Array<Conflict>, };
type CopyFrom = { path: WirePath, name?: WirePath, };
type CopyItem = { from: WirePath, to: WirePath, };
type Decide = "overwrite" | "skip" | "keep_both";
type DeleteExpect = { empty_dir: true } | string | { b16: string };
type DeleteItem = { rel: WirePath, recursive?: boolean, expect?: DeleteExpect, };
type FileClass = "folder" | "text" | "code" | "image" | "archive" | "pdf" | "link" | "other";
type FileKind = "dir" | "file" | "symlink" | "other";
type FilesChmodReq = { root: WirePath, items: Array<ChmodItem>, 
/**
 * 八进制写法原样传入（`644` · `0755`，即对话框中输入的文字）；由目标机器解析（为空 · 不是八进制 · 超出 7777 ⇒ 整组 `refused`，说明由目标机器生成）。
 */
mode: string, ticket?: string, };
type FilesCopyReq = { root: WirePath, items: Array<CopyItem>, on_exists?: OnExists, decide?: { [key in string]: Decide }, ticket?: string, 
/**
 * `true` ⇒ 每项的 `to` 只允许是一段名字、且不同于 `from`（界面「复制为」对话框中输入的就是一个名字）。
 */
single?: boolean, };
type FilesDeleteReq = { root: WirePath, items: Array<DeleteItem>, ticket?: string, };
type FilesPathBytesReply = { path: WirePath, bytes: number, };
type FilesPathReply = { path: WirePath, };
type FilesWrittenReply = { path: WirePath, bytes: number, sha256: Sha256Hex, };
type Gate = { "cap": number } | { "no": string };
type Gates = { preview: PreviewGate, 
/**
 * 查看页：只对两端都能解码的几种图片提供。
 */
view?: Gate, edit: Gate, };
type ItemState = "done" | "skipped" | "exists" | "failed" | "cancelled";
type LinkTo = "dir" | "file" | "missing";
type LsEntry = { path: WirePath, 
/**
 * 最后一段名字（由目标机器按自身的分隔符切分）。
 */
name: WirePath, kind: FileKind, size?: number, 
/**
 * `size` 格式化后的文字（`2.1 MB`，`copy_core::size_text`）；目录 · 指向目录的链接 · 无法读取大小 ⇒ 缺失。
 */
size_text?: string, mtime_secs?: number, 
/**
 * 由目标机器按本地时钟格式化的简短写法。
 */
mtime_text?: string, 
/**
 * 由目标机器按本地时钟格式化的完整写法。
 */
mtime_full?: string, 
/**
 * 链接指向的是否为目录（只对可解析的链接有）。
 */
link_dir?: boolean, 
/**
 * 链接指向的类型（只对链接有）。
 */
link_to?: LinkTo, 
/**
 * 显示哪种图标（链接显示其指向的类型：指向目录 ⇒ 文件夹，其余按名字）。
 */
class: FileClass, 
/**
 * 「类型」列的文字（由目标机器生成）。
 */
type_text: string, 
/**
 * 可读取的各项限制；目录（含指向目录的链接）缺失。
 */
gates?: Gates, 
/**
 * `path` 的显示形式（由目标机器按自身用户主目录写成 `~/…`，原始字节同 `path`），两端直接使用。
 */
shown: WirePath, 
/**
 * 是否为隐藏文件（由目标机器按自身平台判断：名字以点开头 · Windows 的隐藏属性）；两端据此淡化显示、关闭显示时隐藏，不自行按名字判断。
 * 手写的响应缺少此字段 ⇒ `false`。
 */
hidden: boolean, };
type Machine = string;
type OnExists = "ask" | "overwrite" | "skip" | "keep_both";
type PreviewGate = { "text": TextPreview } | { "image": number } | { "no": string };
type Sha256Expect = { sha256: Sha256Hex, };
type Sha256Hex = string;
type Sid = string;
type TextPreview = { cap: number, lang?: string, };
type TransferCopyReq = { 
/**
 * 源机器名。
 */
from: Machine, 
/**
 * 目标机器名。
 */
to: Machine, items: Array<CopyFrom>, 
/**
 * 目标机器上的目录（绝对路径；原始字节）。
 */
to_dir: WirePath, on_exists?: OnExists, decide?: { [key in string]: Decide }, ticket?: string, };
type WirePath = string | { b16: string };
```
