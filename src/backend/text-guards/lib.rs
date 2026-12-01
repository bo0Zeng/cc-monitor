//! 只读源码文本的扫描型守卫：每一条都只读仓里的文本、不引后端任何一层，挂在这个小包里，改一份文档或不相干的一层不用编整棵后端。
//!
//! 体住 `tests/backend/`（这里只挂）；要引后端某一层的值或函数的守卫挂主 crate 的 `lib.rs` 或那一层自己。
//! 本包只在 dev 侧链 `guard-core` 与 `test-home`（判据 `text_guards_tests`）。

// 测试段直接读写盘、问系统钟、收尾时丢结果不写理由（同各包测试段）。
#![cfg_attr(
    test,
    allow(
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        clippy::disallowed_methods,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok,
        reason = "测试段放开禁用名单与吞结果那两条：守卫读盘、收尾时丢结果；用不用得到随判据增减，写成 `expect` 会在用不到时报 ⇒ 整包唯一许写 `allow` 的一行"
    )
)]

#[cfg(test)]
#[path = "../../../tests/backend/agent_boundary_guard.rs"]
mod agent_boundary_guard; // S1：通用层不许知道任何 agent 的名字与文件格式
#[cfg(test)]
#[path = "../../../tests/backend/allocator_guard.rs"]
mod allocator_guard; // 远端 musl 版的全局分配器是 mimalloc，本机 glibc 版与 Windows 版不换
#[cfg(test)]
#[path = "../../../tests/backend/cap_over_guard.rs"]
mod cap_over_guard; // 读上限的 `over` 与调用处对得上（硬报错不被吞 · 丢弃＋带身份报告的每一臂都说话）
#[cfg(test)]
#[path = "../../../tests/backend/no_timer_guard.rs"]
mod no_timer_guard; // 零定时器护栏两面：代码里没有会自己醒来的构件 · 散文不许许诺定时 / 轮询兜底
#[cfg(test)]
#[path = "../../../tests/backend/serde_rename_guard.rs"]
mod serde_rename_guard; // R2：字段 / 变体级的 serde(rename) 只许线上名是 Rust 关键字
#[cfg(test)]
#[path = "../../../tests/backend/single_stream_guard.rs"]
mod single_stream_guard; // 多客户按连接各一份 —— 「源码里恰好一份、按连接实例化」那几处的触发器
#[cfg(test)]
#[path = "../../../tests/backend/text_guards_tests.rs"]
mod text_guards_tests; // 本包只链 guard-core 与测试沙箱

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本包的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
