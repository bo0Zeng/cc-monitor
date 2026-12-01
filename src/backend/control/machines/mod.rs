//! **机器表**：这一端连各台用的那张表（每台的名字 · 地址 · 端口 · 用户 · 钥匙路径 · 备用地址 · 跳板 · 连不连）。
//! 住拨号那一端的本机后端（`~/.cc-monitor/machines.json`，[`relay_route_core::MACHINES_REL`]）：钥匙路径是这台上的文件，
//! 手机有自己的一张（同一形、不共用一份）。
//!
//! - 读法只一份，住拨号层（`dial/machines.rs`：[`DOC`] · [`read_at`] · `dial::machines_now`）；本模块是写的那一半与三条帧命令。
//! - 谁写：只有本模块的 [`answer_set_in`]（帧面 `machines-set` ＋ 派生的 CLI 面）。
//!   补丁全按键认元素（[`MachineEdit`]），锁内现读现判 ⇒ 设置页改一格、另一扇窗口同写都不会互相盖掉。
//! - 一台的那一形（[`Host`]）、名字、判准、组拨号请求都住拨号核心（`ssh_dial::machine`），手机核心链同一份；
//!   判准没过的那一处说成界面那一句也在那里（[`table_fault`]，手机编辑页同读）。`machines-try` 与写口同一份。
//! - 主机钥匙不在这张表里：在拨号核心那份库（`dial/known_hosts.rs`）。
//! - 读不懂：照空表办，`machines-read` 照实报 `unreadable`；`machines-set` 拒（不拿空的盖掉原文）。
//! - 每次写完响一下（[`changes`]），流连接推 `changed {machines}`，monitor 照它重问、对齐远端那几条流。

// ── machines 的控制面其余几份（本文件自己是机器表的写口）──
// 装整套 ccm skill（常驻那一份 ＋ 各功能单开的那几份）：部署换进落点那一下 · 扩展页 ccm 那一行两个触发点；帧命令 `ccm-skill-state` · `ccm-skill-install`
pub mod ccm_skill;
pub mod deploy_plan; // 给那台装 / 升级后端（帧命令 `deploy-install`；编排住 `deploy` crate）
pub mod features; // 这台关了哪几个插件（`features.json`）· 帧命令 `features-set`
pub mod machine_menu; // 命令面板打机器名：`machine-find` 认那台 · `machine-menu` 那台能做的几样
pub mod plugins; // 插件名单：独立进程的插件一行一个（`plugins.json`）· 帧命令 `plugins-add` · `plugins-remove`
pub mod pubkey; // 公钥推进那台的 `authorized_keys`（`pubkey-push` 本机那一跳 · `authorized-keys-add` 被写那台）
pub mod public; // 别的功能用 machines 控制面件只经这一份转出
pub mod resident;
// skill 装记录（后端自有状态 `~/.cc-monitor/skill-installs.json`，经 `Own`）：cc-monitor 在这台写过的用户文件那本账，足迹照它列；装 · 卸 · 改 MCP 配置的各处经写口 `record_at` 记。一个用户文件都不写
pub mod skill_ledger;

use crate::common::said::Said;
use crate::platform::Own;
use copy_core::{copy_text, Discard, Why};
use serde_json::{Map, Value};
use std::path::Path;
// 判据那一份（`use super::*`）的临时家目录。
#[cfg(test)]
use std::path::PathBuf;

/// 某个家目录底下那份文件（判据也照它找）。
pub use crate::dial::machines::path_in;
/// 读法（盘上那一形 · 现读一次的三态 · 上限）住拨号层。
pub(crate) use crate::dial::machines::{read_at, Loaded, OnDisk, DOC, HOSTS_MAX};

/// 一台（盘上那一形，也是线上那一形）：住拨号核心。
pub(crate) use ssh_dial::machine::{
    fault, refused_said, table_fault, Host, MachineFault, MachineFaultCode, MachineRow,
};

/// 现读一次的三态在线上那一格。
fn state_of(l: &Loaded) -> cmd_wire::FileState {
    match l {
        Loaded::Absent => cmd_wire::FileState::Absent,
        Loaded::Present(_) => cmd_wire::FileState::Ok,
        Loaded::Unreadable(_) => cmd_wire::FileState::Unreadable,
    }
}

/// 锁里整份写进 `dir`（`~/.cc-monitor`）。
fn put(
    own: &Own,
    dir: &crate::platform::fs::OwnPath,
    held: &crate::platform::fs::OwnLock,
    hosts: &[Host],
) -> Result<(), Said> {
    DOC.write(
        own,
        dir,
        held,
        &OnDisk {
            hosts: hosts.to_vec(),
        },
    )
}

fn mkdir_said(dir: &Path, e: std::io::Error) -> Said {
    Said::with_raw(
        copy_text(
            "reason.fs.writeFailed",
            &[
                ("path", &dir.display().to_string()),
                ("why", &copy_core::io_reason(e.kind())),
            ],
        ),
        &e,
    )
}

// ───────────────────────────── 补丁 ─────────────────────────────

/// 认一台的一条：那一台里 `fields` 按序取**第一个非空字符串**，它 == `equals`
/// （名字就是 `["label", "host"]`：`label` 非空取它、否则 `host`）。
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(deny_unknown_fields)]
pub(crate) struct ElemKey {
    pub(crate) fields: Vec<String>,
    pub(crate) equals: String,
}

/// 一条补丁：全按键认一台（`where` 每一条都对得上的**恰好一台**），锁内现读现判。
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
#[expect(
    clippy::enum_variant_names,
    reason = "线上 `op` 的值照这几个名字小写，改名就是改协议"
)]
pub(crate) enum MachineEdit {
    /// 只改认出的那一台的 `field` 那一格；`value` 是 `null` ⇒ 拿掉那一格（回缺省）。
    #[serde(rename_all = "camelCase")]
    SetIn {
        r#where: Vec<ElemKey>,
        field: String,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
        value: Value,
    },
    /// 加一台：已有满足 `where` 的 ⇒ 整批拒；否则追加到末尾。
    InsertIn {
        r#where: Vec<ElemKey>,
        #[cfg_attr(any(test, feature = "ts"), ts(type = "unknown"))]
        value: Value,
    },
    /// 删一台：认出恰好一台才删。
    RemoveIn { r#where: Vec<ElemKey> },
}

impl MachineEdit {
    fn r#where(&self) -> &[ElemKey] {
        match self {
            MachineEdit::SetIn { r#where, .. }
            | MachineEdit::InsertIn { r#where, .. }
            | MachineEdit::RemoveIn { r#where } => r#where,
        }
    }

    /// 动了认人的那几格（加一台 · 改名称 / 地址 / 端口 / 用户 / 备用地址）⇒ 改完的整张表要过 [`table_fault`]。
    fn moves_identity(&self) -> bool {
        match self {
            MachineEdit::InsertIn { .. } => true,
            MachineEdit::SetIn { field, .. } => {
                ["label", "host", "port", "user", "addresses"].contains(&field.as_str())
            }
            MachineEdit::RemoveIn { .. } => false,
        }
    }
}

/// 一条补丁落下去的结局。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Applied {
    Done,
    /// `removein` · `setin`：满足 `where` 的不是恰好一行（没有 · 不止一行，不猜是哪台）。
    NotOne,
    /// `insertin`：已有满足 `where` 的。
    Exists,
}

crate::wire::typed::codes! {
    /// `machines-set` 的码：盘上那份读不懂（不拿空的盖掉它）· 认不出那一台（没有 · 不止一台）·
    /// 要加的那一台已在 · 改完的表不成立（那一处）· 写没成。
    pub enum MachinesSetErr {
        Unreadable = "unreadable",
        ElementGone = "element_gone",
        ElementExists = "element_exists",
        BadMachine = "bad_machine" => MachineFault,
        IoFailed = "io_failed",
    }
}

/// 元素里 `fields` 按序第一个非空字符串。
fn elem_key<'a>(elem: &'a Map<String, Value>, fields: &[String]) -> Option<&'a str> {
    fields.iter().find_map(|f| {
        elem.get(f)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    })
}

fn elem_matches(o: &Map<String, Value>, r#where: &[ElemKey]) -> bool {
    r#where
        .iter()
        .all(|k| elem_key(o, &k.fields) == Some(k.equals.as_str()))
}

fn hits(rows: &[Map<String, Value>], r#where: &[ElemKey]) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, o)| elem_matches(o, r#where))
        .map(|(i, _)| i)
        .collect()
}

fn apply(rows: &mut Vec<Map<String, Value>>, e: &MachineEdit) -> Applied {
    let found = hits(rows, e.r#where());
    match e {
        MachineEdit::InsertIn { value, .. } => {
            if !found.is_empty() {
                return Applied::Exists;
            }
            rows.push(value.as_object().cloned().unwrap_or_default());
            Applied::Done
        }
        MachineEdit::RemoveIn { .. } => match found.as_slice() {
            [i] => {
                rows.remove(*i);
                Applied::Done
            }
            _ => Applied::NotOne,
        },
        MachineEdit::SetIn { field, value, .. } => {
            let [i] = found.as_slice() else {
                return Applied::NotOne;
            };
            let i = *i;
            // `null` ⇒ 拿掉那一格，回拨号核心的缺省（界面端口框清空交的就是它）。
            if value.is_null() {
                rows[i].remove(field);
            } else {
                rows[i].insert(field.clone(), value.clone());
            }
            Applied::Done
        }
    }
}

/// 一串补丁打完的样子。
#[derive(Debug)]
pub(crate) struct Patched {
    pub(crate) hosts: Vec<Host>,
    /// 有没有一条真动了。
    pub(crate) changed: bool,
}

/// 把一串补丁逐条打到 `base` 上，再过机器表那一道（动了认人的格才过）。写口与试算口同一份。**纯函数**。
pub(crate) fn patched(base: &[Host], edits: &[MachineEdit]) -> Result<Patched, MachinesSetErr> {
    let bad = |m: String| MachinesSetErr::BadArgs(crate::common::contract::malformed_said(&m));
    if edits.iter().any(|e| e.r#where().is_empty()) {
        return Err(bad("empty `where`".into()));
    }
    let mut rows: Vec<Map<String, Value>> = base
        .iter()
        .map(|h| match serde_json::to_value(h) {
            Ok(Value::Object(m)) => m,
            _ => Map::new(),
        })
        .collect();
    let mut changed = false;
    for e in edits {
        match apply(&mut rows, e) {
            Applied::Done => changed = true,
            Applied::NotOne => {
                return Err(MachinesSetErr::ElementGone(
                    copy_text("rsConfig.write.elementGone", &[]).into(),
                ))
            }
            Applied::Exists => {
                return Err(MachinesSetErr::ElementExists(
                    copy_text("rsConfig.write.elementExists", &[]).into(),
                ))
            }
        }
    }
    if rows.len() > HOSTS_MAX {
        return Err(bad(format!("{} hosts (at most {HOSTS_MAX})", rows.len())));
    }
    let hosts = rows
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            serde_json::from_value::<Host>(Value::Object(m))
                .map_err(|e| bad(format!("hosts[{i}]: {e}")))
        })
        .collect::<Result<Vec<Host>, _>>()?;
    if changed && edits.iter().any(MachineEdit::moves_identity) {
        if let Some(f) = table_fault(&hosts) {
            return Err(MachinesSetErr::BadMachine(refused_said(&f).into(), f));
        }
    }
    Ok(Patched { hosts, changed })
}

// ───────────────────────────── 推送 ─────────────────────────────

/// 进程里那条「机器表变了」的铃（流连接订它推 `changed {machines}`）。
pub fn changes() -> &'static tokio::sync::broadcast::Sender<()> {
    static TX: std::sync::OnceLock<tokio::sync::broadcast::Sender<()>> = std::sync::OnceLock::new();
    TX.get_or_init(|| tokio::sync::broadcast::channel::<()>(16).0)
}

fn ring() {
    // 此刻没有流连接订它 ⇒ 发不出是正常的，盘上那份照旧在，客户端重问就有
    changes().send(()).discard(Why::NotAnError);
    crate::control::machine_state::table_moved();
    // 各台的常驻流照新表对齐（只在常驻进程里有；一次性进程里改表不起流）。
    if crate::control::feeds::hosted() {
        crate::control::feeds::align();
    }
}

// ───────────────────────────── 三条命令 ─────────────────────────────

/// `machines-read` / `machines-set` 读回的那一份：状态 ＋ 照用的那一张（读不懂 ⇒ 空表）。
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub struct MachinesReply {
    /// 没有这份 · 读得懂 · 读不懂（读不懂也照答，不是失败）。
    pub(crate) state: cmd_wire::FileState,
    /// `unreadable` 时的原因（那一句不带原话）。
    pub(crate) reason: Option<String>,
    /// `unreadable` 时的复制详情。
    pub(crate) detail: Option<String>,
    /// 那份文件的路径（家目录说不出 ⇒ `null`）。
    pub(crate) path: Option<String>,
    /// 照用的那一张：一台一行，带后端算好的名字（`{name, host}`；名字的算法只在拨号核心 `Host::name`，界面 · 壳都不再算）。
    pub hosts: Vec<MachineRow>,
    /// 每台记下的主机指纹（名字 → 指纹，库里没有的那台不出现；拨号核心那份库现读）。
    pub(crate) host_keys: std::collections::BTreeMap<String, Vec<String>>,
}

/// 库里每台记下的那几把的指纹（库读不出来 ⇒ 空：那一处另有拨号时的那一句）。
fn host_keys_of(home: &Path, hosts: &[Host]) -> std::collections::BTreeMap<String, Vec<String>> {
    let known = crate::dial::known_hosts::KNOWN_HOSTS;
    let text =
        crate::dial::known_hosts::read_at(&crate::platform::paths::home_join(home, known.rel))
            .unwrap_or_default();
    hosts
        .iter()
        .filter_map(|h| {
            let fps: Vec<String> = ssh_dial::known_hosts::known(&text, &h.endpoints())
                .iter()
                .map(ssh_dial::known_hosts::fingerprint)
                .collect();
            (!fps.is_empty()).then(|| (h.name().to_string(), fps))
        })
        .collect()
}

fn reply(l: &Loaded, path: Option<&Path>, home: Option<&Path>) -> MachinesReply {
    let why = match l {
        Loaded::Unreadable(w) => Some(w),
        _ => None,
    };
    let (reason, detail) = crate::wire::detail::unreadable("machines-read", why);
    MachinesReply {
        state: state_of(l),
        reason,
        detail,
        path: path.map(|p| p.display().to_string()),
        host_keys: home
            .map(|h| host_keys_of(h, &l.hosts()))
            .unwrap_or_default(),
        hosts: l.hosts().into_iter().map(MachineRow::of).collect(),
    }
}

/// `machines-read` 的本体（家目录是参数）。
pub fn answer_read_in(home: Option<&Path>) -> MachinesReply {
    let path = home.map(path_in);
    let l = path.as_deref().map_or(Loaded::Absent, read_at);
    reply(&l, path.as_deref(), home)
}

/// `machines-try` / `machines-set` 的入参。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(deny_unknown_fields)]
pub struct MachinesEdits {
    pub(crate) edits: Vec<MachineEdit>,
}

/// `machines-try` 的回包。
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct MachinesTried {
    /// 这串补丁若现在落盘，机器表那一道没过的那一处；过 ⇒ `null`（补丁本身认不出那一台 · 不成形 ⇒ 也是 `null`，留给写口去拒）。
    pub(crate) fault: Option<MachineFault>,
}

/// `machines-try` 的本体：盘上一个字节不动。
pub fn answer_try_in(home: Option<&Path>, req: &MachinesEdits) -> MachinesTried {
    let base = home
        .map(path_in)
        .map_or(Loaded::Absent, |p| read_at(&p))
        .hosts();
    let fault = match patched(&base, &req.edits) {
        Err(MachinesSetErr::BadMachine(_, f)) => Some(f),
        // 往表里加一台、而同名的已经在了 ⇒ 这一道说成同名。
        Err(MachinesSetErr::ElementExists(_)) => req.edits.iter().find_map(|e| match e {
            MachineEdit::InsertIn { r#where, .. } => Some(fault(
                MachineFaultCode::NameTaken,
                r#where
                    .first()
                    .map(|k| k.equals.clone())
                    .unwrap_or_default(),
            )),
            _ => None,
        }),
        _ => None,
    };
    MachinesTried { fault }
}

/// `machines-set` 的回包：写完读回的那一张。
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct MachinesSet {
    pub(crate) machines: MachinesReply,
}

/// `machines-set` 的本体（家目录是参数）：锁内现读 → 逐条打 → 判 → 整份写 → 读回 → 响一下。一条都没动 ⇒ 不写、不响。
/// 机器表是这一端独有的 ④ ⇒ 只收本端写句柄。
pub fn answer_set_in(
    home: Option<&Path>,
    end: &crate::wire::spec::EndOwn,
    req: &MachinesEdits,
) -> Result<MachinesSet, MachinesSetErr> {
    let own = end.own();
    let io = |e: Said| MachinesSetErr::IoFailed(e);
    let home = home.ok_or_else(|| {
        MachinesSetErr::IoFailed(copy_text("beExitPolicy.answerSet.noHome", &[]).into())
    })?;
    let path = path_in(home);
    let dir = own.home_dir().map_err(io)?;
    own.ensure_dir(&dir)
        .map_err(|e| io(mkdir_said(dir.as_path(), e)))?;
    let held = own.lock(&dir).map_err(&io)?;
    let base = match read_at(&path) {
        Loaded::Unreadable(why) => return Err(MachinesSetErr::Unreadable(why)),
        l => l.hosts(),
    };
    let p = patched(&base, &req.edits)?;
    if p.changed {
        put(own, &dir, &held, &p.hosts).map_err(io)?;
    }
    drop(held);
    if p.changed {
        let fresh: Vec<&Host> = p
            .hosts
            .iter()
            .filter(|h| !base.iter().any(|b| b.name() == h.name()))
            .collect();
        seed_from_user(home, end, &fresh);
        ring();
    }
    Ok(MachinesSet {
        machines: reply(&read_at(&path), Some(&path), Some(home)),
    })
}

/// 这一次新加的那几台（名字原表里没有）：库里这台一行都没有、用户那份 `~/.ssh/known_hosts` 里有人在终端 `ssh` 核过的钥匙
/// （`dial::ssh_config::user_known_keys`，吊销过的不算）⇒ 照这台全部地址每把记一行，当作已确认，不再弹首见确认。
/// 库里已有这台的行 ⇒ 一个字节不动（`remembered` 只在一行都没有时才加）；改已有的那台 · 忘掉之后再改都不走这里（忘掉是人要重新核）。
/// 记没成只记日志：机器表那一次已经写成，钥匙下次连上照首见确认。
fn seed_from_user(home: &Path, end: &crate::wire::spec::EndOwn, fresh: &[&Host]) {
    for h in fresh {
        let addrs = h.endpoints();
        let keys = crate::dial::ssh_config::user_known_keys(home, &addrs);
        let Some((first, rest)) = keys.split_first() else {
            continue;
        };
        let names = ssh_dial::known_hosts::names(&addrs);
        let seeded = crate::dial::known_hosts::writer_at(end).rewrite(&mut |t| {
            let mut out = ssh_dial::known_hosts::remembered(t, &addrs, first)?;
            for k in rest {
                out.push_str(&format!("{names} {k}\n"));
            }
            Some(out)
        });
        if let Err(e) = seeded {
            tracing::warn!(
                "机器表：{} 照用户 known_hosts 记钥匙没成：{}",
                h.name(),
                e.logged()
            );
        }
    }
}

crate::wire::typed::codes! {
    /// `machines-read` 没有别的码：读不懂是一个状态，不是一次失败。
    pub enum MachinesReadErr {}
}

crate::wire::typed::codes! {
    /// `machines-try` 没有别的码：说不出的一律当「这一道没话说」。
    pub enum MachinesTryErr {}
}

/// `machines-read`：这一端的机器表（同步文件 I/O ⇒ 阻塞档）。
pub struct MachinesRead;

impl crate::wire::typed::Command for MachinesRead {
    const NAME: &'static str = "machines-read";
    const TAKES_INPUT: bool = false;
    type Req = crate::wire::typed::NoArgs;
    type Reply = MachinesReply;
    type Err = MachinesReadErr;
}

impl crate::wire::typed::Handle for MachinesRead {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<MachinesReply, MachinesReadErr> {
        Ok(answer_read_in(
            crate::platform::paths::home_dir().as_deref(),
        ))
    }
}

/// `machines-try`：这串补丁若现在落盘，机器表那一道过不过（盘上不动）。
pub struct MachinesTry;

impl crate::wire::typed::Command for MachinesTry {
    const NAME: &'static str = "machines-try";
    type Req = MachinesEdits;
    type Reply = MachinesTried;
    type Err = MachinesTryErr;
}

impl crate::wire::typed::Handle for MachinesTry {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: MachinesEdits,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<MachinesTried, MachinesTryErr> {
        Ok(answer_try_in(
            crate::platform::paths::home_dir().as_deref(),
            &req,
        ))
    }
}

/// `machines-set`：改机器表，写完读回（写自家状态 ⇒ 只递写句柄）。
pub struct MachinesSetCmd;

impl crate::wire::typed::Command for MachinesSetCmd {
    const NAME: &'static str = "machines-set";
    type Req = MachinesEdits;
    type Reply = MachinesSet;
    type Err = MachinesSetErr;
}

impl crate::wire::typed::Handle for MachinesSetCmd {
    type Needs = crate::wire::typed::needs::End;
    fn run(
        req: MachinesEdits,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<MachinesSet, MachinesSetErr>> + Send + 'static
    {
        let (_cx, end) = cx.split();
        async move { answer_set_in(crate::platform::paths::home_dir().as_deref(), &end, &req) }
    }
}

// ───────────────────────────── 忘掉一台的主机指纹 ─────────────────────────────

/// `host-keys-forget` 的入参：哪一台（名字）。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(deny_unknown_fields)]
pub struct HostKeysForgetReq {
    pub(crate) machine: cmd_wire::Machine,
}

crate::wire::typed::codes! {
    /// `host-keys-forget` 的码：机器表读不懂 · 表里没有这一台 · 写没成。
    pub enum HostKeysForgetErr {
        Unreadable = "unreadable",
        ElementGone = "element_gone",
        IoFailed = "io_failed",
    }
}

/// `host-keys-forget` 的本体（家目录是参数）：库里删这台全部地址的行（拨号核心那条规矩），下回连上照首见记；读回机器表、响一下。
pub(crate) fn answer_forget_in(
    home: Option<&Path>,
    end: &crate::wire::spec::EndOwn,
    req: &HostKeysForgetReq,
) -> Result<MachinesReply, HostKeysForgetErr> {
    let home = home.ok_or_else(|| {
        HostKeysForgetErr::IoFailed(copy_text("beExitPolicy.answerSet.noHome", &[]).into())
    })?;
    let path = path_in(home);
    let hosts = match read_at(&path) {
        Loaded::Unreadable(why) => return Err(HostKeysForgetErr::Unreadable(why)),
        l => l.hosts(),
    };
    let host = hosts
        .iter()
        .find(|h| req.machine.host_name() == Some(h.name()))
        .ok_or_else(|| {
            HostKeysForgetErr::ElementGone(copy_text("rsConfig.write.elementGone", &[]).into())
        })?;
    let addrs = host.endpoints();
    crate::dial::known_hosts::writer_at(end)
        .rewrite(&mut |t| ssh_dial::known_hosts::forgotten(t, &addrs))
        .map_err(|e| HostKeysForgetErr::IoFailed(e))?;
    ring();
    Ok(reply(&read_at(&path), Some(&path), Some(home)))
}

/// `host-keys-forget`：忘掉这台记下的主机指纹（用户点了才调；写自家状态 ⇒ 只递写句柄）。
pub struct HostKeysForget;

impl crate::wire::typed::Command for HostKeysForget {
    const NAME: &'static str = "host-keys-forget";
    type Req = HostKeysForgetReq;
    type Reply = MachinesReply;
    type Err = HostKeysForgetErr;
}

impl crate::wire::typed::Handle for HostKeysForget {
    type Needs = crate::wire::typed::needs::End;
    fn run(
        req: HostKeysForgetReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<MachinesReply, HostKeysForgetErr>> + Send + 'static
    {
        let (_cx, needs) = cx.split();
        async move { answer_forget_in(crate::platform::paths::home_dir().as_deref(), &needs, &req) }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/machines/machines_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/control/machines/machines_seed_tests.rs"]
mod seed_tests;
