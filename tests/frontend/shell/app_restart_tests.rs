//! 「现在重启」只经 `request_restart`：经事件循环发退出，`lib.rs` 退出那一臂照常跑（本机后端照它的退出行为去留 · 单实例锁随退出放掉），再起一个新的。
//! `restart()` 当场清理后重起、`process::exit` 直接退，都绕过那一臂。壳的测试里起不了 Tauri 事件循环 ⇒ 这一条钉源码（只看生产代码，注释不算）。

/// ★ 生产代码里经 `request_restart`，不调 `restart()` · `process::exit`。
#[test]
fn restarting_goes_only_through_the_event_loop() {
    let src = guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/app_restart.rs"
    ));
    guard_core::find_pinned(&src, "handle.request_restart();")
        .unwrap_or_else(|e| panic!("「现在重启」没经 request_restart：{e}"));
    for bypass in [".restart()", "process::exit"] {
        assert!(
            !src.contains(bypass),
            "「现在重启」用了 `{bypass}`：不走退出那一臂（本机后端去留 · 单实例锁）"
        );
    }
}
