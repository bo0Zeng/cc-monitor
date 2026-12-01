//! `--place-self`：新传上去的那一份后端自己换进落点；`--unplace-self`：卸载那一趟传上去的那一份删掉落点那一份、再删自己。
//!
//! 部署那一趟（`deploy` crate）经 SFTP 只把字节放进暂存区（`~/.cc-monitor/staging/<名>`），再在那台上跑这份暂存件的这条子命令：
//! 它读自己的字节、自报的身份是这一版才往下，再 `rename(2)` 盖掉落点（`~/.cc-monitor/bin/ccm`；同在 `~/.cc-monitor` 下、同一块盘
//! ⇒ 原子，落点在换的全程都在）。换成了接着把这一份带着的整套 ccm skill 装进默认那一家的用户级根（`control::machines::ccm_skill`，装不成不挡换进落点），
//! 回一行 `{"placed":true,"build_id":…,"skills":{…}}`（`deploy_contract::PlacedLine`）；不对 ⇒ 失败信封（`not_self` · `outside_staging` · `place_failed`），
//! 自报不是这一版的那份暂存件当场删。
//! 盖落点之前，落点上原来那一份整份原子写进留存区（`~/.cc-monitor/bin/kept/ccm-<它自报的身份>`，字节原样、0600）；留不成就不换。
//! 留存区最多 [`KEPT_MAX`] 份、过 [`KEPT_MAX_AGE_SECS`] 删，每趟换完收拾。换回一份留下的 ＝ 把它当新的一份传进暂存区、照常跑这条子命令。
//! 卸载同一条路（SFTP 只写暂存区）：暂存件删落点那一份（不认身份：卸载就是明确授权）、连留存区里那几份，再删自己，回一行 `{"removed":true|false}`。

use crate::platform::fs::{Own, OwnPath, Ro};
use cap_core::{Cap, Over};
use copy_core::copy_text;
use copy_core::said::Said;
use copy_core::{Discard, Why};
use std::path::Path;

/// 复制详情「命令」那一项里的名字。
const CMD: &str = "place-self";

/// 复制详情「命令」那一项里卸载那一条的名字。
const UNPLACE_CMD: &str = "unplace-self";

/// 整份读一份后端字节的上限（数住部署契约 `deploy_contract::BACKEND_BYTES_MAX`，手机核心装后端同一个数）；
/// 超了 ⇒ 不读、回一句说清超了（这一趟换 · 装不做，落点一个字节不动）。
pub(crate) const BACKEND_BYTES_CAP: Cap = Cap {
    bytes: deploy_contract::BACKEND_BYTES_MAX,
    over: Over::Reject,
};

/// 留存区（落点那层 `bin` 底下的 `relay_route_core::BACKEND_KEPT_DIR_NAME`）最多留几份被盖掉的落点。
pub(crate) const KEPT_MAX: usize = 3;

/// 留下的那一份过多久删（从留下的那一刻算）。
pub(crate) const KEPT_MAX_AGE_SECS: u64 = 30 * 24 * 3600;

/// 这一份自己（`current_exe()`）；问不到 ⇒ `place_failed`。
fn this_exe() -> Result<std::path::PathBuf, Said> {
    std::env::current_exe().map_err(|e| {
        Said::with_raw(copy_text("beResident.spawn.noSelf", &[]), &e).coded("place_failed")
    })
}

/// `--place-self` 的入口：换进落点，成了接着把这一份带着的整套 ccm skill 装进默认那一家的用户级根（写经 `d`，这台的文件管理面）。
pub fn run(own: &Own, d: crate::wire::typed::Files) -> i32 {
    use crate::control::machines::public::{set, skills_root};
    match this_exe().and_then(|exe| {
        place_line(
            own,
            d,
            &exe,
            crate::common::id::BUILD_ID,
            set(),
            skills_root(),
        )
    }) {
        Ok(line) => {
            println!("{}", serde_json::to_string(&line).unwrap_or_default());
            0
        }
        Err(said) => {
            let code = cmd_wire::failed::Failed::code_or_fallback(said.code.clone());
            crate::wire::detail::emit_err(CMD, &code, said)
        }
    }
}

/// `--unplace-self` 的入口。
pub fn run_unplace(own: &Own) -> i32 {
    match this_exe().and_then(|exe| unplace(own, &exe)) {
        Ok(removed) => {
            println!("{}", serde_json::json!({ "removed": removed }));
            0
        }
        Err(said) => {
            let code = cmd_wire::failed::Failed::code_or_fallback(said.code.clone());
            crate::wire::detail::emit_err(UNPLACE_CMD, &code, said)
        }
    }
}

/// `exe` 恰在暂存区里 ⇒ 暂存区（`Own` 发的那一条）＋ 它的名字；不在 ⇒ `outside_staging`（不是部署那一趟放上来的，一个字节不动）。
/// 两边都解开再比：暂存区本身是不是链接由远端写围栏管。
fn staged_self<'a>(own: &Own, exe: &'a Path) -> Result<(OwnPath, &'a str), Said> {
    let staging = own
        .at_home(relay_route_core::STAGING_DIR_REL)
        .map_err(|s| s.coded("outside_staging"))?;
    let inside = exe.parent().and_then(|d| Ro::canonicalize(d).ok())
        == Ro::canonicalize(staging.as_path()).ok();
    match (inside, exe.file_name().and_then(|n| n.to_str())) {
        (true, Some(name)) => Ok((staging, name)),
        _ => Err(crate::common::said::Said::new(
            "outside_staging",
            copy_text(
                "bePlaceSelf.place.outsideStaging",
                &[("path", &exe.display().to_string())],
            ),
        )),
    }
}

/// 落点那一下没成 ⇒ `place_failed`（那一句只有路径与原因词，系统原话进 `raw`）。
fn io_failed(shown: &str, e: std::io::Error) -> Said {
    Said::with_raw(
        copy_text(
            "bePlaceSelf.place.failed",
            &[("path", shown), ("why", &copy_core::io_reason(e.kind()))],
        ),
        &e,
    )
    .coded("place_failed")
}

/// 读一份后端字节没成 ⇒ `place_failed`（那一句只有路径与读里那一句，原话照带）。
fn read_failed(shown: &str, s: Said) -> Said {
    s.wrap(|why| copy_text("bePlaceSelf.place.failed", &[("path", shown), ("why", why)]))
        .coded("place_failed")
}

/// 卸载的本体：暂存区里的这一份删掉落点那一份（不在 ⇒ `false`）、再删自己。
pub(crate) fn unplace(own: &Own, exe: &Path) -> Result<bool, Said> {
    let (staging, name) = staged_self(own, exe)?;
    let removed = own
        .clear_landing()
        .map_err(|e| io_failed(relay_route_core::BACKEND_LANDING_REL, e))?;
    for (name, _) in own.kept_backends() {
        drop_kept(own, &name);
    }
    if let Ok(p) = staging.join(name) {
        own.delete_file(&p).discard(Why::CleanupAfterFailure); // 删不掉只剩一份残件，下一趟部署按陈旧残件清
    }
    Ok(removed)
}

/// 本体：`exe` 是这一份自己（生产 = `current_exe()`）· `mine` 是这一版自报的身份。
pub(crate) fn place(own: &Own, exe: &Path, mine: &str) -> Result<(), Said> {
    let shown = exe.display().to_string();
    let (staging, name) = staged_self(own, exe)?;
    let io = |e: std::io::Error| io_failed(&shown, e);
    let bytes = Ro::read_capped(exe, BACKEND_BYTES_CAP).map_err(|s| read_failed(&shown, s))?;
    if deploy_contract::identity_of_bytes(&bytes, deploy::MARKS)
        != deploy_contract::RemoteIdentity::Stamp(mine.to_string())
    {
        // 自报的不是这一版（传坏了 · 被换过）⇒ 留着没用：删掉，下次那一趟重传。
        if let Ok(p) = staging.join(name) {
            own.delete_file(&p).discard(Why::CleanupAfterFailure); // 主失败（`not_self`）已在回；删不掉只剩一份残件，下一趟部署按陈旧残件清
        }
        return Err(crate::common::said::Said::new(
            "not_self",
            copy_text(
                "bePlaceSelf.place.notSelf",
                &[("path", &shown), ("mine", mine)],
            ),
        ));
    }
    keep_old(own)?;
    own.place_staged(name).map_err(io)?;
    prune_kept(own, crate::common::time::now());
    Ok(())
}

/// 换进落点之后装整套那一步最多等多久（到期 ⇒ 照没装成回，换进落点那一行照常回；那条线程随这一趟进程退出收掉）。
#[expect(
    clippy::disallowed_methods,
    reason = "换进落点之后装整套那一步的有界等待期限（到期照没装成回，不是节拍）"
)]
pub(crate) const PLACE_SKILLS_WITHIN: std::time::Duration = std::time::Duration::from_secs(120);

/// 换进落点（[`place`]），成了接着装整套 ccm skill（`ccm_skill::after_place_at`，装不成不挡换进落点）：回那一行。
/// 整套与 skills 根由调用方交（生产 = 进程入口接上的那一套 · 默认那一家的用户级根；判据拿台架整套与临时目录喂）。
pub(crate) fn place_line(
    own: &Own,
    d: crate::wire::typed::Files,
    exe: &Path,
    mine: &str,
    set: Result<Vec<&'static crate::wire::spec::Skill>, Said>,
    skills: Result<std::path::PathBuf, Said>,
) -> Result<deploy_contract::PlacedLine, Said> {
    let at = own.clone();
    place_line_with(
        own,
        exe,
        mine,
        Box::new(move || crate::control::machines::public::after_place_at(d, &at, set, skills)),
        PLACE_SKILLS_WITHIN,
    )
}

/// 装整套的那一手（生产 = [`place_line`] 交的 `after_place_at`；判据交会崩 · 会卡的替身）。
pub(crate) type InstallSkills = Box<dyn FnOnce() -> deploy_contract::SkillsPlaced + Send>;

/// [`place_line`] 的本体：换进落点，成了另起一条线程装整套、等到 `within`；崩了 · 到期 ⇒ 那一格说没装成与原因，换进落点那一行照常回。
pub(crate) fn place_line_with(
    own: &Own,
    exe: &Path,
    mine: &str,
    install: InstallSkills,
    within: std::time::Duration,
) -> Result<deploy_contract::PlacedLine, Said> {
    place(own, exe, mine)?;
    Ok(deploy_contract::PlacedLine {
        placed: true,
        build_id: mine.to_string(),
        skills: Some(guarded(install, within)),
    })
}

/// 另起一条线程跑装整套那一手，接住崩溃、等到 `within`。
fn guarded(install: InstallSkills, within: std::time::Duration) -> deploy_contract::SkillsPlaced {
    use deploy_contract::SkillsPlaced;
    let crashed = |why: &str| SkillsPlaced::Failed {
        why: copy_text("beCcmSkill.place.crashed", &[("why", why)]),
    };
    let (tx, rx) = std::sync::mpsc::channel::<std::thread::Result<deploy_contract::SkillsPlaced>>();
    let spawned = std::thread::Builder::new()
        .name("place-skills".into())
        .spawn(move || {
            let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(install));
            tx.send(got).discard(Why::PeerGone);
        });
    if let Err(e) = spawned {
        return crashed(&e.to_string());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "换进落点之后装整套那一步的有界等待：那一手回了就醒，期限到就照没装成回（不是节拍）"
    )]
    let got = rx.recv_timeout(within);
    match got {
        Ok(Ok(placed)) => placed,
        Ok(Err(panic)) => crashed(
            panic
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
                .unwrap_or_default(),
        ),
        Err(_) => SkillsPlaced::Failed {
            why: copy_text(
                "beCcmSkill.place.stuck",
                &[(
                    "dur",
                    &copy_core::short_duration(
                        u64::try_from(within.as_millis()).unwrap_or(u64::MAX),
                    ),
                )],
            ),
        },
    }
}

/// 落点上那一份的字节与留下时叫什么：`ccm-<它自报的身份>`；身份读不出 · 不止一个 ⇒ `ccm-unstamped`。落点不在 ⇒ `None`（头一回装，没有可留的）。
fn old_copy(own: &Own) -> Result<Option<(Vec<u8>, String)>, Said> {
    let at = own
        .at_home(relay_route_core::BACKEND_LANDING_REL)
        .map_err(|s| s.coded("place_failed"))?;
    match Ro::metadata(at.as_path()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_failed(relay_route_core::BACKEND_LANDING_REL, e)),
        Ok(_) => {}
    }
    let bytes = Ro::read_capped(at.as_path(), BACKEND_BYTES_CAP)
        .map_err(|s| read_failed(relay_route_core::BACKEND_LANDING_REL, s))?;
    let name = match deploy_contract::identity_of_bytes(&bytes, deploy::MARKS) {
        deploy_contract::RemoteIdentity::Stamp(id) if !id.starts_with('.') => format!("ccm-{id}"),
        _ => "ccm-unstamped".to_string(),
    };
    Ok(Some((bytes, name)))
}

/// 盖落点之前把旧的那一份整份写进留存区（原子写；同名已在 ⇒ 盖掉）；留不成 ⇒ `place_failed`（不换，落点一个字节不动）。
fn keep_old(own: &Own) -> Result<(), Said> {
    let Some((bytes, name)) = old_copy(own)? else {
        return Ok(());
    };
    own.keep_backend(&name, &bytes)
        .map_err(|s| s.coded("place_failed"))
}

/// 删留存区里的一份；删不掉只进日志（不挡这一趟，下一趟再来）。
fn drop_kept(own: &Own, name: &str) {
    if let Err(e) = own.drop_kept_backend(name) {
        tracing::warn!("留存区那一份 {name} 没删掉：{e}");
    }
}

/// 留存区收拾：过了 [`KEPT_MAX_AGE_SECS`] 的删，余下按留下的先后只剩最新的 [`KEPT_MAX`] 份。
fn prune_kept(own: &Own, now: std::time::SystemTime) {
    let mut all = own.kept_backends();
    all.sort_by_key(|b| std::cmp::Reverse(b.1));
    for (i, (name, when)) in all.iter().enumerate() {
        // 比年纪，不是等待：秒数直接比，不造会让谁醒来的期限。
        let expired = now
            .duration_since(*when)
            .is_ok_and(|d| d.as_secs() > KEPT_MAX_AGE_SECS);
        if i >= KEPT_MAX || expired {
            drop_kept(own, name);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/control/sessions/launch/place_self_tests.rs"]
mod place_self_tests;
