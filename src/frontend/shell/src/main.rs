//! 二进制入口：装上文案表、转调库 crate 的 `monitor_lib::run()`，真正的装配都在 lib.rs。

// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 文案表只在叶子里内嵌：头一件事交给取文口（之后谁取文都取它）。
    copy_table::install();
    monitor_lib::run()
}
