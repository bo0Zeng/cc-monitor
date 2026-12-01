//! 远端屏幕的本体（screens 功能的整包 `backend-screens`）：一块屏是这台后端的一个托管进程（Xvfb ＋ openbox ＋ x11vnc），
//! 家在数据目录底下 `screens/<id>/`，判活只看家的锁（公共层 `common::hosted_home`）。
//!
//! - [`home`]：家里有什么 · 事实 · 活着的屏
//! - [`run`]：屏进程那一形（`ccm -- --screen-run <id> [宽x高]`）与这台缺不缺开屏要的程序
//! - [`attach`]：远端那一头搬 RFB 字节（`ccm -- --screen-attach <id> [--hold]`）· 客户端消息的切法
//! - [`hold`]：接手门（持有 ＝ 攥着家里 `hold/` 的锁）
//! - [`hands`]：录语义（人持有期间的一步一步 · `steps.json` · `sop.md` · 回放；控件树从 AT-SPI 或画布来）
//! - [`rfb`] · [`look`] · [`act`]：后端唯一的 RFB 客户端：看 · 动 · 等
//!
//! 只引纯工具 · 平台两层；用它的是 screens 的 control · faces 两个功能文件夹与登记处。

// 测试段放开禁用名单与吞结果那几条（同别的包根那一行）。
#![cfg_attr(
    test,
    allow(
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        clippy::disallowed_methods,
        clippy::disallowed_types,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok,
        reason = "测试段：夹具自己定期限、读写盘、起进程、收尸时丢结果；整包唯一许写 `allow` 的一行"
    )
)]

use backend_common as common;
use backend_platform as platform;

pub mod act;
pub mod android;
pub mod attach;
pub mod hands;
pub mod hold;
pub mod home;
pub mod look;
pub mod rfb;
pub mod run;

/// 托管进程那一形认的两个词（`ccm -- --screen-run …` · `ccm -- --screen-attach …`）。
pub mod flag {
    pub const RUN: &str = "--screen-run";
    pub const ATTACH: &str = "--screen-attach";
    /// `--screen-attach` 之后：这一条就是持有者。
    pub const HOLD: &str = "--hold";
}

/// 登记处那一格「认参数」：`-- --screen-run …` 或 `-- --screen-attach …`（只许紧跟打头的 `--`）⇒ 交回从那个词起的那一串。
pub fn hosted_args(args: &[String]) -> Option<&[String]> {
    let end = args.first().map(String::as_str) == Some("--");
    let word = args.get(1).map(String::as_str);
    (end && matches!(word, Some(flag::RUN) | Some(flag::ATTACH))).then(|| &args[1..])
}

/// 登记处那一格「跑它」：照打头的词分给屏进程或搬字节那一跳。
pub fn hosted_process(args: &[String], own: &platform::Own) -> i32 {
    match args.split_first() {
        Some((w, rest)) if w == flag::RUN => run::process(rest, own),
        Some((w, rest)) if w == flag::ATTACH => attach::process(rest, own),
        _ => 2,
    }
}

/// 登记处那一格「这台起不起得来」：缺开屏要的程序 ⇒ 那个码（[`run::NO_TOOLS`]）。
pub fn hosted_gap(path: Option<&std::ffi::OsStr>) -> Option<&'static str> {
    (!run::missing_tools(path).is_empty()).then_some(run::NO_TOOLS)
}

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本 crate 的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

// 带 `unix` 的这几份用 unix 那一口（信号 · 进程组 · 权限位 · Unix 套接字 · 可执行位）：Windows 上不编。
#[cfg(all(test, unix))]
#[path = "../../../tests/backend/screens/android_live_tests.rs"]
mod android_live_tests;
#[cfg(all(test, unix))]
#[path = "../../../tests/backend/screens/android_tests.rs"]
mod android_tests;
#[cfg(all(test, unix))]
#[path = "../../../tests/backend/screens/auth_tests.rs"]
mod auth_tests;
#[cfg(all(test, unix))]
#[path = "../../../tests/backend/screens/fake_adb.rs"]
mod fake_adb;
/// 判据共用的假 RFB 服务（帧面包的直连判据也引它）。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../tests/backend/screens/fake_rfb.rs"]
pub mod fake_rfb;
#[cfg(test)]
#[path = "../../../tests/backend/screens/hands_tests.rs"]
mod hands_tests;
#[cfg(test)]
#[path = "../../../tests/backend/screens/hold_tests.rs"]
mod hold_tests;
#[cfg(all(test, unix))]
#[path = "../../../tests/backend/screens/life_tests.rs"]
mod life_tests;
#[cfg(test)]
#[path = "../../../tests/backend/screens/rig.rs"]
mod rig;
#[cfg(test)]
#[path = "../../../tests/backend/screens/x_claim_tests.rs"]
mod x_claim_tests;
