---
name: ccm-assets
description: 经 cc-monitor 管理 MCP、skill 与各 agent 的插件：各机器安装了什么；读取一个 skill 的原文；从一台机器安装到另一台；卸载；写备注；同步各账号共用的 MCP；撤回 cc-monitor 修改过的项目 MCP 配置；把整套 ccm skill 安装到本机。调用方式、写入语义与预演见入口 `ccm`。触发场景——「各机器装了哪些 MCP / skill」「把这个 skill 安装到那台机器」「卸载它」「各账号的 MCP 不一致」「安装 ccm skill」。
---

# ccm-assets：MCP、skill 与插件

调用方式、五种写入语义与预演见入口 `ccm`。

## 查看已有资产

- `ext-list`：本机各 agent 类型的 MCP、skill、插件，以及各机器汇总的目录（仅在流上可用）。`assets-catalog`：立即扫描本机一次并记录，返回完整的资产目录与「本机缺少的资产」；`assets-sync`：沿已连接的机器同步资产目录，同步后在任一机器上都能看到其他机器安装了什么。
- `mcp-read`：本机的 MCP 列表（提供 `projectDir` 时连同该项目的一起返回）。`skill-read {name, project}`：读取来源机器上某个 skill 的原文。
- 备注：`ext-note-set` 写入、修改或清除一个扩展的备注（幂等）。

## 安装到另一台机器与卸载

都先预演，确认后再写入；预演返回的版本原样传给写命令，版本不一致时重新预演：

- 安装：`ext-hub-preview {kind, name, to, place}` 给出差异 → 与用户确认 → `ext-hub-apply` 带上预演返回的版本。目标机器的后端版本不同时不安装，响应中会如实说明。仅在流上可用。
- 卸载：`ext-uninstall-preview {kind, name, at}` → `ext-uninstall-apply` 带上预演返回的版本。
- 各 agent 的插件：`plugin-install {name}`（动作，不自动重试）。
- 整套 ccm skill：先用 `ccm-skill-state` 查看本机是否已安装、哪些文件需要更新，再执行 `ccm-skill-install`（幂等）。手动复制的旧名称只列出来并提示手动删除，不代为删除。

## 各账号共用的 MCP

- `accounts-mcp-read`：本机各账号共用的用户级 MCP 的当前状态（两边都修改过的条目会标出）。
- `accounts-mcp-pick {name, from}`：为两边都修改过的条目选定版本；`accounts-mcp-remove {name}`：从共用列表中删除一条；`accounts-mcp-sync {on}`：停止或开启各账号之间的同步。均为幂等。

## cc-monitor 修改过的项目 MCP 配置

`mcp-project-revert {file}`：撤回到修改前的原文；`mcp-project-forget {file}`：对之后又被其他程序修改过的文件，不再列出。均为幂等。

## 命令

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `accounts-mcp-read` · 只读：本机各账号共用的用户级 MCP 当前状态。无参数
- `accounts-mcp-remove` · 幂等：从各账号共用的用户级 MCP 中删除一项。请求参数 `{ name: string, agent?: string }`
- `accounts-mcp-pick` · 幂等：两边都修改过的条目使用哪个版本。请求参数 `{ name: string, from?: string, agent?: string }`
- `accounts-mcp-sync` · 幂等：停止 / 开启各账号之间的用户级 MCP 同步（定义与登录共用一个开关）。请求参数 `{ on: boolean }`
- `ccm-skill-state` · 只读：安装整套 ccm skill 到本机前的预览。无参数
- `ccm-skill-install` · 幂等：把本机二进制自带的整套 ccm skill 安装到本机。无参数
- `assets-catalog` · 幂等：本机立即扫描一次并记录，返回完整资产目录 ＋「本机缺少什么」。无参数
- `assets-sync` · 幂等：本机常驻后端沿池里那条 SSH 同步资产目录。请求参数 `{ origin?: string }`
- `skill-read` · 只读：读取来源机器上的一个 skill。请求参数 `{ name: string, project: string | null, agent?: string }`
- `mcp-read` · 只读：本机的 MCP 列表视图数据。请求参数 `{ projectDir?: string }`
- `plugin-install` · 动作：通过该 agent 的插件命令把一个插件安装到本机。请求参数 `{ name: string, agent?: string }`
- `ext-hub-preview` · 只读 · 仅在流上可用：安装到多台机器前的预览卡片：本机后端作为枢纽，向各机器查询并合并。请求参数 `{ kind: ("skill" | "mcp" | "plugin"), name: string, to: Array<string | null>, place: ({ "level": "user" } | { "level": "project", dir: string }) | null, agent?: string, source?: string }`
- `ext-hub-apply` · 条件写入（`tokens`） · 仅在流上可用：安装到多台机器，本机后端作为枢纽；各机器分别返回结果。请求参数 `{ kind: ("skill" | "mcp" | "plugin"), name: string, to: Array<string | null>, place: ({ "level": "user" } | { "level": "project", dir: string }) | null, tokens: { [key in string]: ({ source: string, target: string | null }) }, fill: { [key in string]: { [key in string]: string } }, agent?: string, source?: string }`
- `ext-list` · 只读 · 仅在流上可用：设置「扩展」页那张表。请求参数 `{ visit?: boolean }`。`--view` 可选：`ext_list`
- `ext-note-set` · 幂等：写 / 改 / 清一个扩展的备注。请求参数 `{ kind: ("skill" | "mcp" | "plugin"), name: string, agent?: string, source?: string, text: string }`
- `ext-uninstall-preview` · 只读：从本机卸载一个扩展前的预览卡片。请求参数 `{ kind: ("skill" | "mcp" | "plugin"), name: string, agent?: string, source?: string, at: ({ "level": "user" } | { "level": "project", dir: string }) }`
- `ext-uninstall-apply` · 条件写入（`token`）：从本机卸载一个扩展。请求参数 `{ kind: ("skill" | "mcp" | "plugin"), name: string, agent?: string, source?: string, at: ({ "level": "user" } | { "level": "project", dir: string }), token: string }`
- `mcp-project-revert` · 幂等：把 cc-monitor 修改过的一份项目 MCP 配置恢复为修改前的原文。请求参数 `{ file: string }`
- `mcp-project-forget` · 幂等：不再列出 cc-monitor 改过、之后又被改过的一份项目 MCP 配置。请求参数 `{ file: string }`
<!-- /命令卡片 -->
