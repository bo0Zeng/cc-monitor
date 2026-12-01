//! **上游描述**：一条会话一份，按来处（`ccm` 起会话时铸、拼在中转地址尾上的那一段）存。
//!
//! 两样：出网那两格（出网代理 · 免代理表：`ccm` 起会话那一刻 agent 继承来的、那一家认的出网设置变量原样（名, 值），
//! 读回来经 [`egress::Egress::from_env`] 读成出网描述 —— 怎么读代理 URL · 免代理表只在出网口一处）· 用户自己的上游地址（[`UpstreamDesc::base`]）。
//! 两者可同时有：agent → 中转 → 出网代理 → 用户的网关。没有描述 ⇒ 调用方照这台的出网描述、这一家的默认上游。
//!
//! 住上游选择：写的 `ccm`（control）与读的中转宿主（relay，读的那只手由 [`super::host_relay`] 递进去）都只够得到这一层。
//!
//! 落点：起会话便条那个目录底下的 `upstream/<来处>.json`（那个目录登记为缓存；便条那一侧只认数字名的文件）。
//! 带起 agent 那个进程的 pid：写下一份的那一下顺手清掉进程已不在的那几份（不起定时器）。

use crate::common::said::Said;
use crate::platform::fs::Own;
use backend_relay::Base;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 一条会话的上游描述。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamDesc {
    /// agent 继承来的出网设置变量（名, 值），原样。可能带代理鉴权：只落在本人 0700 的目录里，不进日志。
    pub egress: Vec<(String, String)>,
    /// 用户自己的上游地址（agent 继承来的上游地址变量，不是我们那一形）原样；`None` ＝ 照这一家的默认上游。
    /// 有它 ⇒ 中转把这条会话的直通请求发到这里，鉴权头原样（[`super::Accounts`] 的 `resolve`）。
    pub base: Option<String>,
    /// `ccm` 起会话时这条会话用的号（路由第 2 段那个值域）；`None` ＝ 没记（旧的那份 · 没说是哪个号）。
    /// 先不知道会话号的那一家（那一家声明 `Bind::Origin`）：中转第一发按来处读它，把会话绑到这个号。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// 这条会话进不进池子（缺 ⇒ 进）：按来处绑号的那一家带了 `ccm --no-rotation` ⇒ 假，中转头一回绑号时照它把会话记成不轮换。
    #[serde(default = "rotates", skip_serializing_if = "rotates_is")]
    pub rotate: bool,
    /// 钉在 [`UpstreamDesc::account`] 那个号上（缺 ⇒ 不钉）：按来处绑号的那一家 `ccm --account <号>` 点了号起新会话 ⇒ 真，
    /// 中转头一回看见这条会话时照它钉（发得了就一直用它，发不出去才照策略换）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pin: bool,
    /// 起 agent 的那个进程。
    pub pid: u32,
    /// 写下的时刻（unix 秒）。
    pub at: u64,
}

/// `rotate` 缺省那一值：进池子。
fn rotates() -> bool {
    true
}

/// `rotate` 是缺省那一值 ⇒ 不写进盘上那一份。
fn rotates_is(v: &bool) -> bool {
    *v
}

impl UpstreamDesc {
    /// 读成出网描述。
    pub(crate) fn egress(&self) -> egress::Egress {
        egress::Egress::from_env(&|k| {
            self.egress
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.clone())
        })
    }
}

/// 子目录名（便条目录底下）。
const SUB: &str = "upstream";

/// 一条会话一份：状态（读不懂的那份不作数；落点 · 版本 · 读上限照表）。
const DESC: crate::common::own_state::Doc<UpstreamDesc> =
    crate::common::own_state::Doc::of(&relay_route_core::SESSION_UPSTREAM_FILE);

/// 便条目录名（落点的上一层）。
const NOTES_DIR: &str = relay_route_core::file_name_of(relay_route_core::LAUNCH_NOTES_DIR_REL);

/// 留下来处 `origin` 那条会话的描述；顺手清掉 `alive` 答不在的进程的那几份。来处不过段闸 · 没有数据目录 ⇒ 拒。
pub fn leave(
    own: &Own,
    origin: &str,
    desc: &UpstreamDesc,
    alive: &dyn Fn(u32) -> bool,
) -> Result<(), Said> {
    let name = file_name(origin)?;
    let data = own
        .root()
        .ok_or_else(|| Said::from(copy_core::copy_text("beOwnState.path.noHome", &[])))?;
    let notes = data.join(NOTES_DIR)?;
    let dir = notes.join(SUB)?;
    for d in [&data, &notes, &dir] {
        own.ensure_dir(d).map_err(|e| failed(d.as_path(), &e))?;
    }
    let held = own.lock(&dir)?;
    // 进程已不在的那几份（读不懂的也算）清掉。
    if let Ok(rd) = crate::platform::fs::Ro::read_dir(dir.as_path()) {
        for ent in rd.flatten() {
            let path = ent.path();
            let stale = match DESC.read(&path) {
                crate::common::own_state::Read::Present(d) => !alive(d.pid),
                _ => true,
            };
            if let (true, Some(f)) = (
                stale,
                path.file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| dir.join(n).ok()),
            ) {
                // 清不掉只记一行：下一次写的时候再清，不挡这一份落盘。
                if let Err(e) = own.delete_file(&f) {
                    tracing::warn!("上游描述清不掉（{}）：{e}", f.as_path().display());
                }
            }
        }
    }
    DESC.write_named(own, &dir, &name, &held, desc)
}

/// 来处 `origin` 那条会话的描述（`data` ＝ 数据目录）。没有 · 读不懂 · 来处不过段闸 ⇒ `None`。
pub fn of(data: &Path, origin: &str) -> Option<UpstreamDesc> {
    let f = data.join(NOTES_DIR).join(SUB).join(file_name(origin).ok()?);
    match DESC.read(&f) {
        crate::common::own_state::Read::Present(d) => Some(d),
        _ => None,
    }
}

/// ★ 进程 `pid` 起来时注入了中转没有（`data` ＝ 数据目录）：`ccm` 注入中转时总给不从环境变量读上游地址的那一家留一份描述
/// （`control::sessions::launch::ccm::egress::onto`），带着起 agent 那个进程的 pid ⇒ 有一份记着它 ⇒ 是。
/// 没有 ⇒ unix 上不是（`ccm` 就地 exec，pid 就是 agent 那个进程）；别处说不清（`ccm` 起子进程等它，记的是 `ccm` 自己的 pid）。
/// 会话归号判「经不经本机中转」时，不从环境变量读的那一家问这里（进程入口把 [`relayed_here`] 接给会话归号那一侧）。
pub fn relayed(data: &Path, pid: u32) -> Option<bool> {
    let dir = data.join(NOTES_DIR).join(SUB);
    let hit = crate::platform::fs::Ro::read_dir(&dir).is_ok_and(|rd| {
        rd.flatten().any(|ent| {
            matches!(DESC.read(&ent.path()), crate::common::own_state::Read::Present(d) if d.pid == pid)
        })
    });
    if hit {
        Some(true)
    } else {
        cfg!(unix).then_some(false)
    }
}

/// [`relayed`]，数据目录照这台的；没有数据目录 ⇒ 说不清。
pub fn relayed_here(pid: u32) -> Option<bool> {
    crate::platform::paths::data_home().and_then(|d| relayed(&d, pid))
}

/// 中转开上游那一口要的那只手：来处 ⇒ 这条会话的出网描述（数据目录取自 `own`；没有描述 ⇒ `None`，中转照这台的）。
pub(crate) fn egress_of(own: &Own) -> backend_relay::EgressOf {
    let data = own.root().map(|p| p.as_path().to_path_buf());
    std::sync::Arc::new(move |origin: &str| {
        data.as_deref()
            .and_then(|d| of(d, origin))
            .map(|d| d.egress())
    })
}

/// 来处 ⇒ 那条会话自己的上游（用户的地址读成中转的上游基址）。没有描述 · 描述里没有那一格 ⇒ `None`；
/// 有而认不出 ⇒ `Some(Err(为什么))`（调用方拒，不回落到默认上游：那会把用户网关的鉴权发去别处）。
pub(crate) fn base_of(own: &Own, origin: &str) -> Option<Result<Base, &'static str>> {
    let data = own.root()?;
    let raw = of(data.as_path(), origin)?.base?;
    Some(backend_relay::base_of(&raw))
}

/// ★ **一条会话的上游是不是用户自己的**（唯一判的地方；`data` ＝ 数据目录）：会话血缘里绑给它的来处、那份描述里有用户的地址。
/// 是 ⇒ 中转按描述直通、不记额度不换号（[`super::Accounts`] 的 `resolve`）⇒ 界面那几格照实写额度看不到 · 换号不适用。
/// 没有血缘 · 来处没绑给它（还没发过请求）· 描述已清（进程不在了）⇒ 不是。
pub(crate) fn own_upstream_of(data: &Path, sid: &str) -> bool {
    let book = match crate::lineage::read_cached(&data.join(crate::lineage::FILE_NAME)) {
        crate::common::own_state::Read::Present(b) => b,
        _ => return false,
    };
    book.origins
        .iter()
        .filter(|(_, b)| b.sid == sid)
        .any(|(token, _)| of(data, token).is_some_and(|d| d.base.is_some()))
}

/// [`own_upstream_of`]，数据目录照这台的。
pub fn own_upstream_here(sid: &str) -> bool {
    crate::platform::paths::data_home().is_some_and(|d| own_upstream_of(&d, sid))
}

/// 中转按来处绑号那一下交回的：起会话那个号 · 进不进池子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    pub account: String,
    pub rotate: bool,
    /// 起会话那一刻点了号、钉在 `account` 上（只按来处绑号的那一家、描述里记着才真）。
    pub pin: bool,
}

/// ★ 起会话那个号与进不进池子（唯一一处）：先不知道会话号的那一家（[`crate::agents::Bind::Origin`]）⇒ 这一发带的来处那份描述里记的；
/// 描述里没有号 · 没有描述 · 没带来处 · 先定会话号的那一家 · 没声明默认上游 ⇒ 号照路由第 2 段 `seg2`、进池子（先定会话号的那一家
/// 不轮换由账本里起之前那一条说）。描述里记着钉（[`UpstreamDesc::pin`]）⇒ `pin` 真，别的一律假。`data` ＝ 数据目录。
pub fn bound(
    data: &Path,
    bind: Option<crate::agents::Bind>,
    seg2: &str,
    origin: Option<&str>,
) -> Bound {
    let desc = (bind == Some(crate::agents::Bind::Origin))
        .then(|| of(data, origin?))
        .flatten();
    Bound {
        account: desc
            .as_ref()
            .and_then(|d| d.account.clone())
            .unwrap_or_else(|| seg2.to_string()),
        pin: desc.as_ref().is_some_and(|d| d.pin),
        rotate: desc.is_none_or(|d| d.rotate),
    }
}

/// 起会话那条中转地址（不带钥匙的那一形）⇒ 路由第 2 段的号（[`UpstreamDesc::account`] 记的就是它）。
/// 没说是哪个号（`_`）· 不是中转地址 ⇒ `None`。
pub fn account_in(relay_url: &str) -> Option<String> {
    let path = upstream_url_core::parse(relay_url).ok()?.path;
    let target = format!("{path}/");
    let p = relay_route_core::parse_target(&target)?;
    (p.seg2 != relay_route_core::UNDECLARED_ACCOUNT_SEGMENT).then(|| p.seg2.to_string())
}

/// 来处 ⇒ 文件名；不过段闸 ⇒ 拒（不让一段来处拼出目录外的路径）。
fn file_name(origin: &str) -> Result<String, Said> {
    if relay_route_core::segment_is_safe(origin) {
        Ok(format!("{origin}.json"))
    } else {
        Err(copy_core::copy_text("beOwnState.path.notRelative", &[("rel", origin)]).into())
    }
}

fn failed(p: &Path, e: &std::io::Error) -> Said {
    Said::with_raw(
        copy_core::copy_text(
            "reason.fs.writeFailed",
            &[
                ("path", &p.display().to_string()),
                ("why", &copy_core::io_reason(e.kind())),
            ],
        ),
        e,
    )
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/session_upstream_tests.rs"]
mod tests;
