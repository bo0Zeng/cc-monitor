---
name: ccm-files
description: 经 cc-monitor 操作机器上的文件：列出目录、查看元数据、读取文本、搜索内容与文件名、计算大小、新建、重命名、复制、删除、修改权限、解压、覆盖写入、在两台机器之间复制，以及删除与归档历史会话。调用方式与写入语义见入口 `ccm`。触发场景——「看看那台机器的 X 目录下有什么」「读一下那个文件」「在那台机器上搜索 X」「把这个文件复制到那台机器」「删除 / 重命名」。
---

# ccm-files：机器上的文件

调用方式、五种写入语义与分页见入口 `ccm`。

## 路径写法

- `path`、`root`、`rel` 写成字符串；路径中含有非 UTF-8 字节时写成 `{b16: "<十六进制>"}`（读回的路径是这种格式时，原样传回即可）。
- 写类命令分 `root`（所在的根目录）与 `rel`（根目录下的相对路径）。主目录用 `files-home` 查询。
- 这些命令作用于运行 ccm 的机器；在两台机器之间复制用 `transfer-copy`（`from` / `to` 填写机器表中的名字，本机写 `"<local>"`）。

## 查看与读取

1. `files-ls {path}`：列出一个目录。大目录带 `limit`；`dirs_only` 只返回目录；`sort` 选择排序方式。截断的列表带有 `{total, exact, next}`，取下一页时把 `next` 放进 `after`。
2. `files-stat {path}`：一个路径的元数据；`files-size {path}`：计算一个目录的大小。
3. `files-read-text {path, max_bytes}`：读取文本，必须提供 `max_bytes`，先给较小的值（几十 KB），不够再增加。
4. 搜索：`files-grep {path, needle}` 在一个目录中搜索内容（`ignore_ascii_case` 忽略大小写，`limit` 限制条数）；`files-find {query}` 按文件名查找（`under` 限定在某个目录下，`scope: "machine"` 在整台机器上查找，`limit` / `offset` 分页）。整机查找依赖索引，索引是否最新用 `files-index-status` 查询。

## 写入

写入前先读取一次，确认要修改的是哪个文件：

- `files-create {root, rel, content}`：新建一个此前不存在的文件（已存在时返回错误码，不覆盖）。动作。
- `files-write-text`：覆盖写入一个已存在的普通文件。条件写入：带上读到的版本（卡片上标出了该字段），版本不一致说明文件已被其他程序修改，应重新读取后再判断。不存在的文件用 `files-create`。
- `files-mkdir {root, rel}`：新建目录。`files-rename {root, from, to}`：重命名，或在同一根目录内移动。`files-copy {root, items}`：在同一根目录内复制一组文件，重名时按 `on_exists` 处理（`ask`、`overwrite`、`skip`、`keep_both`）。`files-extract {root, rel}`：解压到一个新目录。这几条都是动作，结果未知时先用 `files-stat` 读回确认，不自动重试。
- `files-delete {root, items}`：删除一组文件。删除整个目录树时须在该项中显式写 `recursive: true`。幂等，可安全重试。
- `files-chmod {root, items, mode}`：把一组文件改为同一个 Unix 权限位。幂等。
- 两台机器之间：`transfer-copy {from, to, items, to_dir}`（仅在流上可用，动作）；从一台机器拉取一个文件：`files-pull`。

## 历史会话记录

`files-delete-session {sid}` 删除一份历史会话；`files-archive-session` 与 `files-unarchive-session` 用于归档与取消归档。均为幂等。删除的是会话记录本身，执行前先与用户确认。

## 命令

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `files-create` · 动作：在文件管理目标根底下新建一份此前不存在的文件。请求参数 `{ root: (string | { b16: string }), rel: (string | { b16: string }), content?: (string | { b16: string }), single?: boolean }`
- `files-mkdir` · 动作：新建一个目录。请求参数 `{ root: (string | { b16: string }), rel: (string | { b16: string }), single?: boolean }`
- `files-rename` · 动作：重命名 / 在同一根目录内移动。请求参数 `{ root: (string | { b16: string }), from: (string | { b16: string }), to: (string | { b16: string }), single?: boolean }`
- `files-delete` · 幂等：删一组（文件 · 空目录 · 显式递归的整棵）。请求参数 `{ root: (string | { b16: string }), items: Array<({ rel: (string | { b16: string }), recursive?: boolean, expect?: ({ empty_dir: true } | string | { b16: string }) })>, ticket?: string }`
- `files-chmod` · 幂等：一组改成同一个 unix 权限位。请求参数 `{ root: (string | { b16: string }), items: Array<({ rel: (string | { b16: string }) })>, mode: string, ticket?: string }`
- `files-copy` · 动作：同根内复制一组。请求参数 `{ root: (string | { b16: string }), items: Array<({ from: (string | { b16: string }), to: (string | { b16: string }) })>, on_exists?: ("ask" | "overwrite" | "skip" | "keep_both"), decide?: { [key in string]: ("overwrite" | "skip" | "keep_both") }, ticket?: string, single?: boolean }`
- `files-pull` · 幂等：把目标机器上的一个文件拉取到本机后端（有大小上限）。请求参数 `{ ticket: string, machine: string, path: (string | { b16: string }), cap: number }`
- `files-extract` · 动作：解压到一个新目录。请求参数 `{ root: (string | { b16: string }), rel: (string | { b16: string }), fresh?: boolean }`
- `files-write-text` · 条件写入（`expect`）：覆盖写一份已经在的普通文件。请求参数 `{ root: (string | { b16: string }), rel: (string | { b16: string }), content: (string | { b16: string }), expect: { sha256: string } }`
- `files-delete-session` · 幂等：删一份历史会话。请求参数 `{ sid: string }`
- `files-archive-session` · 幂等：归档一条会话。请求参数 `{ sid: string }`
- `files-unarchive-session` · 幂等：取消归档一条会话。请求参数 `{ sid: string }`
- `transfer-copy` · 动作 · 仅在流上可用：两台之间复制一组。请求参数 `{ from: string, to: string, items: Array<({ path: (string | { b16: string }), name?: (string | { b16: string }) })>, to_dir: (string | { b16: string }), on_exists?: ("ask" | "overwrite" | "skip" | "keep_both"), decide?: { [key in string]: ("overwrite" | "skip" | "keep_both") }, ticket?: string }`
- `files-grep` · 只读：在一个目录底下按内容搜。请求参数 `{ path: (string | { b16: string }), needle: (string | { b16: string }), ignore_ascii_case?: boolean, limit?: number }`
- `files-find` · 只读：在常驻索引里查。请求参数 `{ query: string, under?: (string | { b16: string }), scope?: ("under" | "machine"), seq?: number, stream?: string, offset?: number, limit?: number, sort?: ("relevance" | "name" | "location" | "mtime" | "size"), desc?: boolean }`
- `files-index-status` · 只读：索引的新鲜度 / 条目数 / 常驻字节。无参数
- `files-ls` · 只读：列一个目录的直接子项。请求参数 `{ path: (string | { b16: string }), limit?: number, dirs_only?: boolean, sort?: ({ by: ("name" | "size" | "mtime" | "type"), reverse?: boolean }), held?: string, range?: { from: number, limit: number }, after?: string }`。`--view` 可选：`files_ls`
- `files-stat` · 只读：一个路径的元数据。请求参数 `{ path: (string | { b16: string }) }`
- `files-read-text` · 只读：读一份文本进编辑器。请求参数 `{ path: (string | { b16: string }), max_bytes: number }`
- `files-size` · 只读：算一个目录有多大。请求参数 `{ path: (string | { b16: string }) }`
- `files-home` · 只读：后端这个用户的 home。无参数
<!-- /命令卡片 -->
