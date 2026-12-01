//! 控制面：会改变世界，或产出「要怎么改变世界」的计划。
//!
//! - [`sessions::launch::fork_write`]：写文件系统（`O_EXCL` 新建一个 `<new-sid>.jsonl`），经只会新建的 `NewFile`。
//! - [`sessions::launch::exit_policy`]：写后端自己的那一份状态文件（`~/.cc-monitor/backend.json`）；不碰用户数据，`readonly_guard` 为它单开一层。
//! - [`sessions::terminals::tmux_hook`]：改 tmux server 状态（`tmux set-hook -g`）+ 发信号（`SIGUSR1`）。
//! - [`sessions::terminals::gate`]：Gate 2（identity）在本侧的承载，判定本身在 [`sessions::terminals::gate_rules`]。它只读 tmux，但归 control/：它是「能不能改这个会话」这个决策的一部分。
//! - [`sessions::terminals::identity_tag`]：把 `@ccm_sid` 打到 tmux 窗格上；触发来自 observe 侧的 pidfile inotify（watcher 只报一声，`stream/entry.rs` 把 `identity_tag::tag_seen` 接成 `observe::watcher::Reactions::tag`）。
//! - [`sessions::terminals::capture_pane`]：抓一次某个窗格此刻那一屏（只读、只抓一次；`readonly_guard::capture_is_read_only` 逐元素钉 argv）。
//! - [`sessions::terminals::kill`]：杀一个 tmux 会话，过三道门（Gate 3 = `windows==1` 只给它），对 `#{session_id}` 句柄下手。
//! - [`sessions::launch`]：起 tmux 会话 / 往已有会话键入载荷（argv 直传不过 shell）；不 attach —— backend 在远端开不了你面前的窗。
//! - [`bus`]：cc-bus 一族（`bus-*` 那几条帧命令）：收件箱住这台后端的数据目录，读写只在 `bus/store.rs`；
//!   信封校验 `bus/envelope.rs` · 范围（组）`bus/scope.rs` · 发信规矩 `bus/rules.rs` · 线上形 `bus/wire.rs`。
//! - [`machines::deploy_plan`]：给那台装 / 升级后端（帧命令 `deploy-install`；编排住 `deploy` crate）。
//!
//! 独立的包 `backend-control`：引哪几层只看本包 `Cargo.toml`，不引观测面，引了上层就编不过。上层只够得到这里的 `pub` 项。
//! 通用的安全读文件住 `platform/fs/ro.rs`，不靠给反向边开例外。

// 测试段可以直接问系统钟（量具、夹具的时刻）；生产段只许纯工具那一层的 `time::now`（`clippy.toml`）。
// 测试段收尾时丢结果不写理由；生产段丢一个 `Result` 写 `.discard(Why::…)`。
#![cfg_attr(
    test,
    allow(
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        clippy::disallowed_methods,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok,
        reason = "测试段放开禁用名单与吞结果那两条：夹具自己定期限、读写盘、起进程、收尾时丢结果；用不用得到随判据增减，写成 `expect` 会在用不到时报 ⇒ 整包唯一许写 `allow` 的一行"
    )
)]

// 包里照旧写 `crate::control::…` · `crate::accounts::…` · `crate::agents::…` · `crate::dial::…` ·
// `crate::history::…` · `crate::host::…` · `crate::ccm_line::…` · `crate::wire::…` · `crate::common::…` · `crate::platform::…`。
extern crate self as control;
use backend_accounts as accounts;
use backend_agents as agents;
use backend_common as common;
use backend_dial as dial;
use backend_history as history;
use backend_host as host;
use backend_platform as platform;
use backend_wire as wire;
use backend_wire::ccm_line;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本包的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

// 测试档才引的那几样：判据照旧写 `crate::tmux_sandbox::…` · `crate::golden::…`；两台之间复制判据核落点的读面直接写 `backend_files::…`
// （`files` 这个名字是文件管理那个功能文件夹）。
#[cfg(test)]
use backend_platform::tmux_sandbox;
#[cfg(test)]
use test_meters::golden;

// 功能文件夹（一个功能一个；底下各份的说明住各自那一份 `mod.rs`）。
pub mod bus; // cc-bus 一族（`bus-*`）：收件箱住这台后端的数据目录
pub mod files; // 文件管理：附件草稿 · 书签 · 两台之间复制
pub mod machines; // 机器表的写口 · 装后端 · 常驻 · 机器菜单
pub mod screens; // 远端屏幕：开 · 关 · 列 · 在屏上起程序 · 看 · 截 · 动 · 等（屏本体住整包 `backend-screens`）
pub mod sessions; // 会话：起会话一族 · 终端一族 · 答批准 · 报到 · 补足一组
pub mod translate; // 翻译插件：译文账 · 「译」开关 · 目标语言 · 攒批一次问

// 公共：删掉任何一个功能都还要在。
pub mod feeds; // 各台的常驻流（机器表里要连的那几台各一条；那一态直接进机器状态 · 装后端在 connect 那一支）
pub mod machine_prefs;
pub use machine_prefs::apply_agent_homes;
pub mod machine_state;

// 那几条命令被拒时给人看的那一句（各条命令自己的「码 → 句」表）。
#[cfg(test)]
#[path = "../../../tests/backend/control/said_tests.rs"]
mod said_tests;

// 监听口拒绝理由闭集那一条（要问本层小中继的 `relay_refusal`；帧面零件那个包够不到这里）。
#[cfg(test)]
#[path = "../../../tests/backend/wire/listen_on_control_tests.rs"]
mod listen_on_control_tests;

// 宿主口判据里要问控制面的那几条（名单那一形 · 持有者那一句 · 回滚上限；宿主口那个包够不到这里）。
#[cfg(test)]
#[path = "../../../tests/backend/host/on_control_tests.rs"]
mod host_on_control_tests;

// 账号域里在 app 里登录一个号那几条（连接号跟生产同一个发号器 `asks::Desk` 取；账号域那个包够不到这里）。
#[cfg(test)]
#[path = "../../../tests/backend/accounts/sign_in_tests.rs"]
mod accounts_sign_in_tests;

// Codex 这一行喂给核心拼出来的起会话那一串（恢复 · 新起都带权限档那一对与模型；适配层那个包够不到这一层）。
#[cfg(test)]
#[path = "../../../tests/backend/agents/codex/launch_line_tests.rs"]
mod codex_launch_line_tests;
