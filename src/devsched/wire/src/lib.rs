//! 开发调度两端之间的帧与连接：一条连接上一行一帧的 JSON。调度端与编译节点链这同一份。

pub mod conn;
pub mod frame;
pub mod guard;
pub mod line;
pub mod shape;

pub use frame::*;
pub use line::{decode, encode, write_frame, FrameReader, WireError, MAX_LINE};
pub use shape::{build, digest, proto};

/// 只当兜底的等待期限（测试里等帧 · 等进程退 · 等条件，到了就当红；生产里没有别的兜底）：开发调度里只这一个数，各处都引用它。
pub const WALL_CEILING: std::time::Duration = std::time::Duration::from_secs(300);

/// 作业环境里的这个变量说「这是一趟作业」：节点起的值是这一趟的记号（扫漏出组的进程照它认），本机那一支起的是 `local:<调度端 pid>`。
/// 作业里再起的调度见了它就原地跑、不排队。两头只认这一份。
pub const JOB_VAR: &str = "DEVSCHED_JOB";

/// 节点根下放环境声明各项的目录（`<根>/env/<名>-<摘要>/`）：`tree` 为空的作业就在它里面起。两头只认这一份。
pub const ENV_DIR: &str = "env";

/// 节点程序认的命令行旗（调度端拼 ssh 那一条 · 节点换身时自己带的都在这里）：也是两头的契约，进协议指纹（[`shape::fingerprint_of`]），
/// 加一个旗指纹就变，旧节点程序不会收到它认不得的旗。节点的 `USAGE` 里出现的旗与它恰好一致（节点那边有判据）。
pub const NODE_FLAGS: &[&str] = &[
    "--own",
    "--root",
    "--on",
    "--heartbeat-timeout",
    "--nproc-limit",
    "--wrap",
    "--in-wrap",
    "--watch",
    "--audit",
    "--boot",
];

/// 收场触发的写法错在哪，说成一句（节点的 `--on` · 调度端主机表的 `on=` 共用这一份；核心只交类型）。
pub fn on_error_words(e: &life_core::ParseError) -> String {
    use life_core::Bad;
    let why = match &e.why {
        Bad::Shape => "格式应为 <种类><比较><阈值>:<级别> 或 <种类>:off".to_string(),
        Bad::Kind(k) => format!("无法识别的种类「{k}」"),
        Bad::Level(l) => format!(
            "无法识别的级别「{l}」（仅支持 {}）",
            life_core::Level::ALL
                .iter()
                .map(|l| l.name())
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Bad::NoOp => "缺少比较符（>= > < <=）".to_string(),
        Bad::NotNumber(v) => format!("阈值「{v}」不是非负数"),
        Bad::NoUnit(v) => format!("idle、lost 的阈值「{v}」必须带单位 s、m、h 或 d"),
        Bad::NotCount(v) => format!("阈值「{v}」不是整数"),
        Bad::Nproc(v) => format!("「{v}」格式应为 nproc-<个数>"),
        Bad::OverPercent(v) => format!("阈值「{v}」是百分比，不能超过 100"),
        Bad::IdleOp => "idle、lost 仅支持 >= 或 >".to_string(),
        Bad::IdleLevel => "idle、lost 到期的级别只能是 exit、clear 或 wipe".to_string(),
    };
    format!("第 {} 条「{}」：{why}", e.index, e.item)
}

/// 判到的那一条收场触发说成一句（`threads 171 >= 170 ⇒ shed`；量不到的照实说）。
pub fn fired_words(f: &life_core::Fired) -> String {
    use life_core::Kind;
    let unit = match f.trigger.kind {
        Kind::Idle | Kind::Lost => "s",
        Kind::Mem | Kind::Disk => "MiB",
        Kind::Psi | Kind::Io => "%",
        Kind::Threads | Kind::Procs => "",
    };
    let v = f
        .value
        .map_or("无法获取".to_string(), |v| format!("{v}{unit}"));
    format!(
        "{} {v} {} {}{unit} ⇒ {}",
        f.trigger.kind,
        f.trigger.op.text(),
        f.threshold,
        f.level.name()
    )
}
