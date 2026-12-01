//! 进程怎么收场：一套分级动作（拒新 → 停手上的 → 退 → 清产物 → 清根）· 每台可配的触发 · 同台同账号只一个 · 只在给定的根下清 · 按 pid 停一个进程。
//! 会写盘的两件（`single` 文件锁 · `wipe` 只在根下清与认属主）在 `root` 特性里：编译节点开它，后端与 platform-core 不开（链进去的只有不写盘的那几件）。
//! 编译节点与常驻后端共用这一份：只出机制，什么时候收、收到哪一级由用的一方的配置定；不起进程、不读配置文件，只有按 pid 等一个进程退（`stop::ByPid::gone_within`）隔一小段看一次。

pub mod ladder;
pub mod probe;
#[cfg(feature = "root")]
pub mod single;
pub mod stop;
pub mod trigger;
#[cfg(feature = "root")]
pub mod wipe;

pub use ladder::{wind_down, Hands, Why};
pub use trigger::{
    merge, parse, render, At, Bad, Fired, Item, Kind, Level, Op, ParseError, Sample, Trigger,
    Watch, AFTER_HITS,
};

/// 判据的家一开始就是沙箱（碰不到这台用户的真家）。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;
