//! **对外文案表的编译期内嵌** —— 全仓只这一包把表的内容编进去。
//!
//! 只有叶子（出一份能跑的东西、没人再链它的包：后端二进制 · monitor · 文件窗口 · 手机核心动态库）依赖它，
//! 入口头一件事 [`install`]：把这一张交给 `copy_core`，之后谁取文都取它。
//! copy-core 与链它的几十个包不读表的内容 ⇒ 改一句文案只重编这一包与那几个叶子。

/// 同一张表：`src/shared/copy/table/` 底下各份的并（`build.rs` 照 copy-core 的并法并好写进 `OUT_DIR`，这里编译期内嵌；
/// 前端 `copy-table.ts` 经 Vite 读同一个目录）。形状 `{"entries": {键: 条目}}`。
pub const TABLE_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/table.json"));

/// 把内嵌的那一张装给 copy-core：叶子入口头一件事调它（在第一次取文之前）。
pub fn install() {
    copy_core::install(TABLE_JSON);
}

#[cfg(test)]
#[path = "../../../../tests/common/copy-table/lib_tests.rs"]
mod tests;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本 crate 的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
