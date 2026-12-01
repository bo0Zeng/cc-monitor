# 后端（`src/backend/`，crate `cc-monitor-backend`）

每台机器上的 `~/.cc-monitor/bin/ccm` 就是那台的后端：读会话、起进程、动 tmux、拨 SSH、管资产、写用户的文件，全在这里；monitor 与外部前端只经帧面说话，用户敲的 `ccm` 走 CLI 面（[ARCHITECTURE §2.2](../doc/ARCHITECTURE.md)）。

- **模块地图**在 ARCHITECTURE §2.2（`platform/` · `observe/` · `control/` · `files/` · `accounts/` · `agents/` · `assets/` · `wire/` · `stream/` · `faces/` …）；每个目录的 `mod.rs` 头注是那一块的说明。这里不再抄一份。
- **协议**：帧、CLI 子命令、协议级码与命令目录在 [IPC-COMMANDS.md](../doc/IPC-COMMANDS.md)，入方向命令逐格每个功能一份在 [`src/shared/ccm/<功能>.md`](../shared/ccm/)（都从命令注册表 `stream/inbound/registry/` 与帧类型生成，勿手改）；载体、信封、握手在 [IPC-PROTOCOL.md](../doc/IPC-PROTOCOL.md)。
- **拨号核心另是一个包**：住通信层目录 `src/comms/ssh-dial/`（crate `ssh-dial`，本目录这一棵 workspace 的成员；出网口 `src/comms/egress/` 同样）—— 竞速 · 跳板（可多跳）· host key 判定 · 鉴权（钥匙 · agent · 外部签名器 · 密码）· 保活 · 按身份复用 · 开 channel 之后的几种用法（含 PTY）· SFTP 客户端。手机嵌的 Rust 核心链同一份；平台的事从它的 `ssh-dial/env.rs` 那几个口进，本后端在 `dial/mod.rs::host` 装自己那一套。本包清单的 `population` 写着它，扫描型判据的人群照旧管到它。
- **不是壳的 workspace 成员**：它要能在目标机上原生构建，发版时交叉编成 x86_64 / aarch64 的 musl 静态二进制，内嵌进 monitor，第一次接一台远端时部署过去（整趟由帧命令 `deploy-install` 做）。本机那份随包带上（Windows 上是 monitor 监护的子进程）。手机端经 SSH 连同一份后端，自己不部署。远端只支持 Linux。
- **身份**（在 `common/id.rs`）：`BUILD_ID` 是这份二进制的身份，换不换后端按它判（加 / 删命令、改帧形、改冻结格时，合进主线那一刻经 `tests/scripts/bump-build-id.sh` 打）。这台接受哪些命令由 hello 的 `commands` 现报（从命令表 `stream/inbound/registry/` 来），不另有能力集。

## 构建与测试

```bash
cd src/backend
cargo test --workspace --lib     # 单测与登记类判据（这棵 workspace 的各包；判据本体住 tests/backend/，经 #[path] 挂进来）
cargo fmt --check $(cargo metadata --no-deps --format-version 1 \
  | python3 -c 'import json,sys; print(" ".join("-p "+p["name"] for p in json.load(sys.stdin)["packages"] if p["name"] != "mobcore"))')
                                 # 同门禁 fmt-backend 那一格：成员逐个 -p（包名单现取，手机嵌的 mobcore 除外），不加 --all
cargo clippy --workspace --all-targets
cargo check --workspace --all-targets --target x86_64-pc-windows-msvc   # 平台线的判据：跨 target 编得过（CI 那一步；本机门禁 winchk-backend 对 windows-gnu 跑 clippy）
```

这几条经开发调度跑（`devsched <命令…>`），手工跑测试一律前缀 `bash ../../tests/scripts/session-scrub.sh`（摘会话继承来的环境变量），都见 [DEVELOPMENT.md](../doc/DEVELOPMENT.md) §Rust。金样与协议参考是生成物，分支上不拷回，只在并进主线的那一处重打（[ARCHITECTURE §3.7](../doc/ARCHITECTURE.md)）。测试自己在沙箱里跑：起 tmux 的显式 `-S` / `-L` 私有 socket，起真后端的经唯一的隔离口拿私有 tmux（INVARIANTS §48.3）。
