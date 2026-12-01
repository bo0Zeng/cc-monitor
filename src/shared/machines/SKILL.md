---
name: ccm-machines
description: 经 cc-monitor 管理机器：机器表中有哪些机器；某台机器当前是否已连接；添加或修改机器；在目标机器上安装、升级或卸载后端；唤醒或停止到目标机器的长连接；端口转发；推送公钥；清除已记录的 SSH 主机指纹；本机偏好设置；后端日志与诊断；偏差记录。调用方式与写入语义见入口 `ccm`。触发场景——「添加一台机器」「那台机器离线了」「在那台机器上安装 / 升级后端」「停止那台机器的守护进程」「开一个端口转发」「查看后端日志」。
---

# ccm-machines：机器与部署

调用方式、五种写入语义与错误处理见入口 `ccm`。机器字段填写机器表中的机器名；无法识别的名字返回 `unknown_machine`，`data` 中附带可选的名字。

## 机器列表与连接状态

- `machines-read`：本机的机器表。`machine-find {query}`：判断输入的文字是否恰好对应一台机器（按名字、本机、SSH 配置中的 Host 匹配）。
- `machine-read`：机器表中每台机器的当前状态，每台附一句说明。仅在流上可用。
- 目标机器离线时：用 `remote-probe` 测试一次连接，按它返回的说明处理；目标机器重新安装过系统、SSH 主机指纹已变化时，先 `host-keys-forget` 再测试；未配置免密登录时，用 `pubkey-push` 把本机公钥推送过去。

## 添加与修改机器

先预演再写入：`machines-try {edits}` 查看这些修改生效后机器表的样子，以及哪些修改无效；确认无误后执行 `machines-set`，带上读到的版本（条件写入，版本不一致时重新读取）。仅在流上可用。

## 安装、升级、卸载后端与启停守护进程

1. 先执行 `machine-interrupts {machine}`：查看这一步会中断什么（目标机器上运行中的会话、文件窗口、端口转发）。有会被中断的内容时，先告知用户。
2. `deploy-install {machine}`：在目标机器上安装或升级后端（幂等，可安全重试；建立连接需要时间，`--within-ms` 应给足几分钟）。`deploy-uninstall {machine}`：卸载目标机器上的后端。均仅在流上可用。
3. `machine-wake {machine}`：唤醒到目标机器的长连接；`machine-stop {machine}`：停止到目标机器的长连接以及该机器上的后端守护进程。均为幂等。

## 端口转发

`forward-start {origin, localPort, remoteHost, remotePort}` 新建一条（动作）；`forward-list` 列出；`forward-stop {id}` 停止（幂等）。均仅在流上可用。

## 本机偏好设置

`prefs-read` 读取；`prefs-set` 只写入提供的字段（每种 agent 类型使用的启动命令、默认模型、权限模式、计划目录等），写入后读回确认。幂等。

## 故障排查

- `backend-log {maxBytes}`：本机后端 stderr 诊断文件的末尾，先取较小的长度。
- `diagnostics-report`：日志页中的完整诊断信息。
- `drift-report`：本机后端的偏差记录。

## 命令

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `machine-interrupts` · 只读：停 / 重启 / 更新 / 卸载一台的 cc-monitor 之前，会打断什么。请求参数 `{ machine?: string | null, appExit?: boolean | null, fleet?: boolean | null, act?: ("stop" | "restart" | "update" | "uninstall") | null, files?: { unsaved: number, running: number } | null }`
- `deploy-install` · 幂等 · 仅在流上可用：在目标机器上安装 / 升级后端。请求参数 `{ machine: string }`
- `deploy-uninstall` · 幂等 · 仅在流上可用：卸载目标机器的后端。请求参数 `{ machine: string }`
- `machine-read` · 只读 · 仅在流上可用：机器表里每台此刻的状态。无参数
- `machine-find` · 只读：打的字是不是恰好一台（名字 · 本机 · ssh 配置的 Host · 名字后跟第几条）。请求参数 `{ query: string }`
- `machine-wake` · 幂等 · 仅在流上可用：唤醒目标机器的长连接（解除暂停，断开时立即重连）。请求参数 `{ machine: string }`
- `machine-stop` · 幂等 · 仅在流上可用：先停止目标机器的长连接，再停止目标机器的后台服务。请求参数 `{ machine: string }`
- `pubkey-push` · 幂等：把本机公钥写入目标机器的 `authorized_keys`。请求参数 `{ machine: { label: string, host: string, port?: number, user: string, keyPath: string, addresses: Array<string>, jump: string, connect: boolean }, pubKeyPath?: string | null }`
- `prefs-read` · 只读：读取本机的偏好设置。无参数
- `prefs-set` · 幂等：修改本机的偏好设置，写入后读回。请求参数 `{ launchers?: { [key in string]: string }, resumeWhere?: ("managed" | "tmux" | "as_started"), models?: { [key in string]: string | null }, permissionModes?: { [key in string]: string | null }, contextLimits?: { [key in string]: number }, agentHomes?: { [key in string]: string }, childTab?: ("show" | "hide"), bgTab?: ("show" | "hide"), pbDir?: string, planDirs?: Array<string>, statusLine?: string | null }`
- `machines-read` · 只读：读取本端的机器表。无参数
- `machines-try` · 只读：这组补丁若现在写入磁盘，机器表校验能否通过（不修改磁盘）。请求参数 `{ edits: Array<({ "op": "setin", where: Array<{ fields: Array<string>, equals: string }>, field: string, value: unknown } | { "op": "insertin", where: Array<{ fields: Array<string>, equals: string }>, value: unknown } | { "op": "removein", where: Array<{ fields: Array<string>, equals: string }> })> }`
- `machines-set` · 条件写入（`edits`） · 仅在流上可用：修改机器表（按键识别目标机器），写入后读回并推送 `changed {machines}`。请求参数 `{ edits: Array<({ "op": "setin", where: Array<{ fields: Array<string>, equals: string }>, field: string, value: unknown } | { "op": "insertin", where: Array<{ fields: Array<string>, equals: string }>, value: unknown } | { "op": "removein", where: Array<{ fields: Array<string>, equals: string }> })> }`
- `host-keys-forget` · 幂等 · 仅在流上可用：忘掉一台记下的主机指纹，读回机器表、推 `changed {machines}`。请求参数 `{ machine: string }`
- `drift-report` · 只读：本机后端的偏差记录。无参数
- `diagnostics-report` · 只读：日志页的诊断信息整段。请求参数 `{ version: string, logFile?: string, configKeys: Array<string> }`
- `forward-start` · 动作 · 仅在流上可用：起一条本地端口转发。请求参数 `{ origin: string, localPort: string, remoteHost: string, remotePort: string }`
- `remote-probe` · 只读 · 仅在流上可用：测试连接。请求参数 `{ ticket: string, machine: { label: string, host: string, port?: number, user: string, keyPath: string, addresses: Array<string>, jump: string, connect: boolean }, confirmed_host_key?: string }`
- `forward-stop` · 幂等 · 仅在流上可用：停一条转发。请求参数 `{ id: string }`
- `forward-list` · 只读 · 仅在流上可用：列转发。无参数
- `backend-log` · 只读：本机后端 stderr 诊断文件的末尾部分。请求参数 `{ maxBytes?: number }`
<!-- /命令卡片 -->
