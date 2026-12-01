//! **装 / 卸那一趟**（桌面后端 · 手机同一份）：①–④ 在一条池连接上做完（计划 · 取字节 ＋ 自检 · 放进暂存区 ＋ 读回 · 那一份自己换进落点 · 收拾残件）。⑤ 起常驻 / 换旧的由宿主跑。
//! 卸载（[`uninstall`]）走同一条：传一份暂存件、由它删落点那一份。
//!
//! 字节是宿主交来的一份文件（桌面：monitor 落成的那一格；手机：App 从包里解到私有目录的那一格；每版一次）：宿主经 [`Load`] 从文件读。
//!
//! 中途断了 / 失败：暂存件 · 它的临时件都是唯一名，断了就留成残件，下次连上照计划（[`crate::stale_leftovers`]）删；
//! SFTP 只写暂存区，落点只由那一份自己 `rename(2)` 盖掉（原子）· 删掉 ⇒ 换进去之前断，落点上旧的那一份原样不动；读回不对当场删掉。

use std::path::PathBuf;

use cmd_wire::machine::{MachineStateKind, Stage};
use copy_core::copy_text;
use deploy_contract::{DeployAction, Key, RemoteIdentity, SkillsPlaced};

use serde_json::Value;

use crate::{Facing, Fut, Plan};
use copy_core::said::Said;

/// 宿主带着的一格：哪种机器 · 那一份自报的身份（构建时扫出来的）· 字节在哪个文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub key: Key,
    pub id: String,
    pub path: PathBuf,
}

/// 读一格的字节（宿主给：本 crate 不碰本机文件系统，读文件是宿主的事）。读不成 ⇒ 那一句就是原因（原因词 · 超出上限 …），原话随 `raw` 走。
pub type Load = dyn Fn(&std::path::Path) -> Result<Vec<u8>, Said> + Send + Sync;

/// 走到哪一步了（宿主照它显示进度；那一句 [`Step::said`] 两端照画）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// 问那台：要哪一格 · 落点那一份是谁。
    Plan,
    /// 放字节（`updating` = 落点上原有一份旧的）。
    Place { updating: bool },
    /// ⑤ 换常驻（宿主跑 `--resident-ensure --replace`）。
    Restart,
}

impl Step {
    /// 这一步时那台的态与阶段（机器状态成品照它收）。
    pub fn kind(self) -> (MachineStateKind, Option<Stage>) {
        match self {
            Step::Plan => (MachineStateKind::Connecting, Some(Stage::Deploy)),
            Step::Place { updating: false } => (MachineStateKind::Installing, None),
            Step::Place { updating: true } => (MachineStateKind::Updating, None),
            Step::Restart => (MachineStateKind::Connecting, Some(Stage::Attach)),
        }
    }

    /// 这一步对人说的那一句（`machine` = 那台的名字；与那台状态成品问题行那一句同一句）。
    pub fn said(self, machine: &str) -> String {
        let (state, stage) = self.kind();
        copy_core::machine::said(state, stage, None, machine)
    }
}

impl Plan {
    /// 这一趟做了什么那一句：已是这一版 · 装上了这一版（带原因）· 那台不比这一版旧、没动它（计划里那一句接上出路：
    /// 先卸载再部署 = 明确授权覆盖，手动点也不降级）。桌面 `deploy-install` 应答与手机结局行同用这一句。
    pub fn said(&self) -> String {
        let path = format!("~/{}", relay_route_core::BACKEND_LANDING_REL);
        let machine = self.key.label();
        match &self.action {
            DeployAction::Skip => copy_text(
                "rsSftp.deploy.upToDate",
                &[
                    ("buildId", &self.expected),
                    ("machine", &machine),
                    ("path", &path),
                ],
            ),
            DeployAction::Deploy(reason) => {
                let done = copy_text(
                    "rsSftp.deploy.done",
                    &[
                        ("buildId", &self.expected),
                        ("machine", &machine),
                        ("path", &path),
                        ("reason", reason),
                    ],
                );
                // 换进落点那一下顺带装整套 ccm skill 的结局接在后面；那台没带这一格（旧后端）⇒ 照旧那一句。
                let skills = match &self.skills {
                    None => return done,
                    Some(SkillsPlaced::Installed { .. }) => {
                        copy_text("rsSftp.deploy.skillsInstalled", &[])
                    }
                    Some(SkillsPlaced::Current) => copy_text("rsSftp.deploy.skillsCurrent", &[]),
                    Some(SkillsPlaced::Failed { why }) => {
                        copy_text("rsSftp.deploy.skillsFailed", &[("why", why)])
                    }
                };
                format!("{done}{}{skills}", copy_text("kit.text.sep", &[]))
            }
            DeployAction::Keep { why, .. } => {
                copy_text("rsSftp.deploy.keptNotOlder", &[("why", why)])
            }
        }
    }
}

/// 放得了字节的对面：计划那几问之外，还给得出这条连接上的 SFTP 会话。
pub trait Place: Facing {
    fn sftp(&self) -> Fut<'_, Result<&ssh_dial::sftp::Session, Said>>;
}

impl Place for crate::DialFacing {
    fn sftp(&self) -> Fut<'_, Result<&ssh_dial::sftp::Session, Said>> {
        Box::pin(async move {
            self.session().await.map_err(|s| {
                Said::new(cmd_wire::failed::UNREACHABLE, s.said.clone()).and_raw(s.raw.as_deref())
            })
        })
    }
}

/// 写那一步没成 ⇒ 码 ＋ 那一句 ＋ 原话。
fn refusal(r: ssh_dial::sftp::Refusal) -> Said {
    let code = match r {
        ssh_dial::sftp::Refusal::Fenced { .. } => "fenced",
        ssh_dial::sftp::Refusal::Io { .. } => "io_failed",
    };
    Said::new(code, r.message().to_string()).and_raw(r.raw())
}

/// 暂存那一份的名字打头那一段：后端认自己的名字（被叫成别的名字 ⇒ 当一段配置，`--place-self` 进不了后端）。
pub const STAGED_STEM: &str = "cc-monitor-backend";

/// 把字节放进那台的暂存区、核过放对了：回暂存件的家目录相对路径。
///
/// 核分两步，结局三态：那台算的摘要对上 ⇒ 放好了（线上只多 64 位摘要，不把整份读回来）；对不上或算不出（没那两个工具 ·
/// 答读不懂 · exec 没成）⇒ 不当失败，整份读回逐字节比；读回不对 ⇒ 当场删、说哪里不同（删不掉也照实说）。
async fn stage(host: &dyn Place, bytes: &[u8]) -> Result<String, Said> {
    let s = host.sftp().await?;
    ssh_dial::sftp::make_dirs(s, ssh_dial::sftp::STAGING_ROOT)
        .await
        .map_err(refusal)?;
    let name = ssh_dial::sftp::staged_name(STAGED_STEM);
    let staged = format!("{}/{name}", ssh_dial::sftp::STAGING_ROOT);
    ssh_dial::sftp::put_atomic(s, &staged, bytes, 0o700)
        .await
        .map_err(refusal)?;
    if remote_digest(host, &staged).await.as_deref() == Some(sha256_hex(bytes).as_str()) {
        return Ok(staged);
    }
    read_back(s, &staged, bytes).await.map_err(refusal)?;
    Ok(staged)
}

/// 在那台上算暂存区里 `rel` 那一份的 SHA-256 那一条命令：只读、路径照家目录相对段加引号（`home_shell`）；
/// `sha256sum` 不在就用 `shasum -a 256`（macOS）。两样都从标准输入读，答的头一段就是 64 位小写十六进制。
/// `rel` 那一段不加引号拼进去（`home_shell` 只给 `$HOME` 加引号）⇒ 只收 `[A-Za-z0-9._/-]`，别的字一个都有 ⇒ `None`（不问，走读回）。
pub fn digest_cmd(rel: &str) -> Option<String> {
    let plain = !rel.is_empty()
        && rel
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b));
    let at = relay_route_core::home_shell(rel);
    plain.then(|| format!("sha256sum < {at} 2>/dev/null || shasum -a 256 < {at}"))
}

/// 那台算的摘要；算不出（exec 没成 · 退出码不是 0 · 答的头一段不是 64 位十六进制）⇒ `None`（不知道，不是对不上）。
async fn remote_digest(host: &dyn Place, rel: &str) -> Option<String> {
    let got = host.exec(digest_cmd(rel)?).await.ok()?;
    if got.exit_code() != Some(0) {
        return None;
    }
    let head = got.stdout.split_whitespace().next()?;
    (head.len() == 64 && head.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| head.to_ascii_lowercase())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 整份读回逐字节比（`ssh_dial::sftp::verify_readback`）：不对 ⇒ 当场删掉传坏的那一份（下一趟从头传），删不掉也照实说。
async fn read_back(
    s: &ssh_dial::sftp::Session,
    rel: &str,
    bytes: &[u8],
) -> Result<(), ssh_dial::sftp::Refusal> {
    let back = ssh_dial::sftp::read_all(s, rel).await;
    let Err(bad) = ssh_dial::sftp::verify_readback(rel, bytes, back.as_deref()) else {
        return Ok(());
    };
    Err(match ssh_dial::sftp::remove(s, rel).await {
        Ok(_) => ssh_dial::sftp::Refusal::Io {
            said: copy_text("rsSftp.upload.badRemoved", &[("bad", &bad)]),
            raw: None,
        },
        Err(e) => ssh_dial::sftp::Refusal::Io {
            said: copy_text("rsSftp.upload.badKept", &[("bad", &bad)]),
            raw: Some(
                [Some(e.message()), e.raw()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        },
    })
}

/// 在那台上跑暂存那一份的一条子命令（`--place-self` · `--unplace-self`）：退出 0 且 stdout 头一行是 JSON ⇒ 那一行；
/// 不然 ⇒ 那台说的那一句（失败信封的 `message`）。
async fn run_staged(
    host: &dyn Place,
    staged: &str,
    sub: &str,
    machine: &str,
) -> Result<Value, Said> {
    let failed = |why: &str| {
        Said::new(
            "place_failed",
            copy_text("deploy.place.failed", &[("machine", machine), ("why", why)]),
        )
    };
    let got = host
        .exec(format!(
            "{} -- --{sub}",
            relay_route_core::home_shell(staged)
        ))
        .await
        .map_err(|e| failed(&e))?;
    let line = |t: &str| {
        t.lines()
            .next()
            .and_then(|l| serde_json::from_str::<Value>(l).ok())
    };
    if got.exit_code() == Some(0) {
        if let Some(v) = line(&got.stdout) {
            return Ok(v);
        }
    }
    let said = line(&got.stderr)
        .and_then(|v| v["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| got.stderr.trim().to_string());
    Err(failed(&said).and_raw(Some(&format!("{}\n{}", got.stdout, got.stderr))))
}

/// 一格字节：从文件读出来、自报的身份恰是 `id`；不是 ⇒ `not_carried`（解错了文件 · 包里那份被换过）。
fn bytes_of(slot: &Slot, load: &Load) -> Result<Vec<u8>, Said> {
    let bytes = load(&slot.path).map_err(|s| {
        s.wrap(|why| copy_text("deploy.bytes.unreadable", &[("why", why)]))
            .coded("not_carried")
            .and_raw(Some(&slot.path.display().to_string()))
    })?;
    if deploy_contract::identity_of_bytes(&bytes, crate::MARKS)
        != RemoteIdentity::Stamp(slot.id.clone())
    {
        return Err(Said::new(
            "not_carried",
            copy_text("rsSftp.deploy.noBuildId", &[]),
        ));
    }
    Ok(bytes)
}

/// 装一趟：回那份计划（`action` 说这一趟做了什么：`Skip` 已是这一版 · `Deploy` 放上了这一版 · `Keep` 那台不比这一版旧、一个字节没写）。
/// `machine` = 那台的名字（只用来说话）；`now_secs` = 此刻（判残件新旧）。
pub async fn install(
    host: &dyn Place,
    slots: &[Slot],
    load: &Load,
    machine: &str,
    now_secs: u64,
    on: &(dyn Fn(Step) + Send + Sync),
) -> Result<Plan, Said> {
    on(Step::Plan);
    let carried: Vec<(Key, String)> = slots.iter().map(|s| (s.key, s.id.clone())).collect();
    let (mut plan, updating) = crate::plan_and_landing(host, &carried, machine, now_secs).await?;
    if let DeployAction::Deploy(_) = &plan.action {
        // ② 照计划取那一格的字节；计划说的身份与字节自报的对不上 ⇒ 不推。
        let not_this = || {
            Said::new(
                "not_carried",
                copy_text(
                    "rsSftp.plan.notThisSlot",
                    &[("machine", &plan.key.label()), ("expected", &plan.expected)],
                ),
            )
        };
        let slot = slots
            .iter()
            .find(|s| s.key == plan.key && s.id == plan.expected)
            .ok_or_else(not_this)?;
        let bytes = bytes_of(slot, load)?;
        // ③ 放进暂存区 ＋ 读回 → 那一份自己核字节、`rename(2)` 换进落点。落点上原来有一份 ⇒ 这一趟是更新。
        on(Step::Place { updating });
        let staged = stage(host, &bytes).await?;
        let placed = run_staged(host, &staged, "place-self", machine).await?;
        if placed["placed"] != Value::Bool(true) {
            return Err(Said::new(
                "place_failed",
                copy_text(
                    "deploy.place.failed",
                    &[("machine", machine), ("why", &placed.to_string())],
                ),
            ));
        }
        // 换进去了：那台顺带装整套 ccm skill 的结局照带（`deploy_contract::PlacedLine` 的 `skills` 那一格）。
        // 旧后端不带这一格 · 带了却认不出（更新的后端多了一形）⇒ `None`：落点已经换了，这一趟照成。
        plan.skills = serde_json::from_value::<SkillsPlaced>(placed["skills"].clone()).ok();
    }
    // ④ 照计划删上一趟没收拾掉的残件（删不掉只进日志、不挡这一趟，下次连上再来）。
    if !plan.leftovers.is_empty() {
        match host.sftp().await {
            Ok(s) => {
                for rel in &plan.leftovers {
                    match ssh_dial::sftp::remove(s, rel).await {
                        Ok(_) => tracing::info!("[{machine}] 删了上一趟留下的上传残件 ~/{rel}"),
                        Err(e) => tracing::warn!("[{machine}] 上传残件 ~/{rel} 没删掉：{e}"),
                    }
                }
            }
            Err(e) => tracing::warn!("[{machine}] 残件这一趟没删（{}）", e.said),
        }
    }
    Ok(plan)
}

/// 卸载那一趟做了什么：删了落点那一份 · 本来就不在；那一句。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    pub removed: bool,
    pub said: String,
}

/// 卸载一趟：SFTP 只写暂存区 ⇒ 照装那一趟传一份暂存件上去（那台要哪一格同 ①），由它删落点那一份（不认身份：卸载就是明确授权覆盖）、再删自己。
pub async fn uninstall(
    host: &dyn Place,
    slots: &[Slot],
    load: &Load,
    machine: &str,
) -> Result<Removed, Said> {
    let keys: Vec<Key> = slots.iter().map(|s| s.key).collect();
    let key = crate::slot_of(host, &keys, machine).await?;
    let slot = slots
        .iter()
        .find(|s| s.key == key)
        .expect("slot_of 只回带着的那一格");
    let bytes = bytes_of(slot, load)?;
    let staged = stage(host, &bytes).await?;
    let got = run_staged(host, &staged, "unplace-self", machine).await?;
    let removed = got["removed"].as_bool().ok_or_else(|| {
        Said::new(
            "place_failed",
            copy_text(
                "deploy.place.failed",
                &[("machine", machine), ("why", &got.to_string())],
            ),
        )
    })?;
    let path = format!("~/{}", relay_route_core::BACKEND_LANDING_REL);
    let said = if removed {
        copy_text("rsSftp.uninstall.done", &[("path", &path)])
    } else {
        copy_text("rsSftp.uninstall.absent", &[("path", &path)])
    };
    Ok(Removed { removed, said })
}
