//! 帧面 `session-fork` 的宿主 —— 与 `read_face` / `footprint` 同形的一层壳：
//! 找家目录（与帧面其余几条同一个出处 `agents::local_homes`）、交给本体；
//! 再收齐「分叉之后起」要的源会话事实（记录里的工作目录 · 进程名单 · 终端名单），交推断（`control/sessions/launch/fork_launch.rs`）出 `launch` 那一格。
//!
//! # 为什么要这一层壳（而不是 `control/sessions/launch/fork_write.rs` 自己找家）
//!
//! 本体住 `control/`，而 `control → observe` 是反向边（控制面那个包不依赖观测面，编不过）；本体直接问适配层要配置根
//! 又会让「加一家 agent 要回来改的地方」多一处（`agent_locality_guard` 那张只许降的表）。CLI 那一面的家目录
//! 由进程入口（`stream/entry.rs`）解析好传进去；帧面没有那一跳 ⇒ 由这层顶层壳补上，与 `read_face` 拿家目录是同一句。
//!
//! **写盘只在本体**：本文件领一只只会新建的手（`NewFile`）交给 `control/sessions/launch/fork_write.rs`（那一处 `O_EXCL` 新建），自己只转交与读。

use crate::control::sessions::launch::fork_launch;
use crate::control::sessions::launch::fork_write::{ForkErr, ForkReq, Forked};
use crate::wire::typed::Command;

/// `session-fork`：从某条消息处分叉出一个新会话。读整份 jsonl ⇒ 阻塞档。
pub struct SessionFork;

impl Command for SessionFork {
    const NAME: &'static str = "session-fork";
    type Req = ForkReq;
    type Reply = Forked;
    type Err = ForkErr;
}

impl crate::wire::typed::Handle for SessionFork {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: ForkReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<Forked, ForkErr> {
        let home = crate::agents::local_homes();
        #[expect(
            clippy::disallowed_methods,
            reason = "分叉写分支记录：这一条在这里领一只只会新建的手（别的命令拿不到它）"
        )]
        let nf = crate::platform::fs::NewFile::issue();
        crate::control::sessions::launch::fork_write::fork_at(&nf, &home, &req, &|source, sid| {
            launch_of(&home, source, sid)
        })
    }
}

/// 源会话（按 sid 找到的那一条）的三格事实。名单读不出 ⇒ 那一半落「不知道 / 不在任何终端里」（同推断的规矩），不挡分叉。
pub(crate) fn launch_of(
    home: impl crate::agents::IntoHomes,
    source: &crate::agents::SessionAt,
    sid: &str,
) -> fork_launch::Launch {
    let home_v = crate::agents::IntoHomes::into_homes(home);
    let home: &[crate::agents::AgentHome] = &home_v;
    let cwd = crate::control::sessions::launch::fork_write::source_cwd(source);
    let processes: Vec<fork_launch::ProcessRow> =
        backend_accounts::manage::library::session_accounts_here(home)
            .into_iter()
            .filter_map(|r| {
                Some(fork_launch::ProcessRow {
                    sid: r.sid?,
                    alive: r.alive,
                    live: r.live,
                    config_dir: r.config_dir,
                    account: r.account,
                    bare: r.bare,
                })
            })
            .collect();
    let terminals = super::session_batch_face::tmux_rows().ok().map(|l| l.rows);
    fork_launch::infer(&fork_launch::source_of(
        &processes,
        terminals.as_deref(),
        sid,
        cwd,
    ))
}
