//! 后端二进制：全局分配器 ＋ 两形进程的分岔：某个功能的托管进程那一形（照登记处认，[`cc_monitor_backend::hosted`]，
//! 单线程运行时、阻塞池按需），其余是后端那一形 [`cc_monitor_backend::run`]（身子住库里的 `stream/entry.rs`）。

// 远端 musl 版换分配器：musl 自带的那个放掉的内存不还给系统（理由与读数住 `Cargo.toml` 那一段）。
// 只在本二进制定，不在库面定：链这个库的（判据那几份测试二进制）不跟着换。判据 `allocator_guard`。
#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> std::process::ExitCode {
    #[expect(
        clippy::disallowed_methods,
        reason = "进程 argv 只在这里取一次：托管进程那一形看 `[1..]`，后端那一形整条交给 `run`"
    )]
    let argv: Vec<String> = std::env::args().collect();
    if let Some(code) = cc_monitor_backend::hosted(argv.get(1..).unwrap_or_default()) {
        // 退出码交回 `main` 退（不在这里 `process::exit`：退出口只在后端那一形的入口与收场闸，判据 x15）；进程照 POSIX 只留低 8 位。
        return std::process::ExitCode::from(code.to_le_bytes()[0]);
    }
    // 后端那一形：多工作线程、照线程额度封顶（`Disposition::SpawnBlocking` 那一档的论证压在「不止一条」上，判据 `the_backend_runtime_keeps_more_than_one_worker`）。
    match cc_monitor_backend::backend_runtime() {
        Ok(rt) => {
            rt.block_on(cc_monitor_backend::run(argv));
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ccm: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
