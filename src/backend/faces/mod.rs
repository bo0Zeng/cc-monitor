//! 帧面宿主：各条帧命令的处理器。读的那几条在这里把 `observe/` · `history/` · `accounts/` 交上来的事实拼成线上成品（写好的字 · 语气）；
//! 写的那几条多数把入参交给 `control/` 的本体（个别本体就住这里，如送一句的 `sessions::session_send`）、把下层的失败翻成这一条的码；不是本机的经 `dial::remote_ask` 交那台（`stream/inbound/` 不许出现 `observe::`）。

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

// 包里照旧写 `crate::faces::…` · `crate::agents::…` · `crate::control::…` ·
// `crate::dial::…` · `crate::footprint::…` · `crate::history::…` · `crate::host::…` · `crate::observe::…` ·
// `crate::relay::…` · `crate::wire::…` · `crate::common::…` · `crate::platform::…`；账号 · 资产 · 计划那三个包写全名 `backend_accounts::` · `backend_assets::` · `backend_plan::`（`accounts` · `assets` · `plan` 是功能文件夹）。
extern crate self as faces;
use backend_agents as agents;
use backend_common as common;
use backend_control as control;
use backend_dial as dial;
use backend_footprint as footprint;
use backend_history as history;
use backend_host as host;
use backend_observe as observe;
use backend_platform as platform;
use backend_relay as relay;
use backend_wire as wire;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本包的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

// 公共：格目录 · 通用投影 · 会话侧只读查询。
pub mod cells_catalog; // 格目录：每件成品有哪些格（从成品的 Rust 类型序列化出来，不手写第二份；`view` 投影按它认成品名与路径）
pub mod feature_face; // 会话侧只读查询的帧面宿主（tasks-list · session-terminals）—— 薄壳，本体在 observe/，与 read_face 分家的理由在它头注
pub mod project; // 通用投影 `project(成品, 声明)`：出口在请求信封里交的 `view`（cells · omit）照格目录校验、挑格去格，只这一处

// 功能文件夹（一个功能一个，先后同登记处；底下各份的说明住各自那一份 `mod.rs`）。
pub mod accounts;
pub mod assets;
pub mod bus;
pub mod files;
pub mod machines;
pub mod plan;
pub mod screens;
pub mod sessions;
pub mod translate;
