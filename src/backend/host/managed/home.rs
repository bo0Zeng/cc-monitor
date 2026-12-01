//! 一个托管终端的家：公共零件 [`crate::common::hosted_home`] 那一种 `hosts`（`hosts/<id>/`，0700 · 判活看目录锁 · 陈旧清扫），
//! 里面 `sock`（托管口）与 `facts.json`（事实）。这里只管终端自己的事实：事实的形状与读写 · 套接字路径 · 托管名单那一页。
//! 写只经 `Own`：原子写事实。

use crate::common::hosted_home::{self, Hosted};
use crate::platform::fs::{Own, OwnPath};
use copy_core::copy_text;
use copy_core::said::Said;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub use crate::common::hosted_home::id_ok;

/// 数据目录底下那一层（名字住声明表 [`relay_route_core::HOSTS_DIR_REL`]）。
pub(crate) const HOSTS: &str = relay_route_core::file_name_of(relay_route_core::HOSTS_DIR_REL);
pub(crate) const SOCK: &str = "sock";
pub const FACTS: &str = "facts.json";
/// Unix 套接字路径的上限（`sun_path` 108 字节含结尾的 0）。超过 ⇒ 起不来并说清，不偷偷换地方。
pub(crate) const SOCK_PATH_MAX: usize = 107;

/// `facts.json`：托管进程自己写，后端经托管口 `tag` 补 sid。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Facts {
    pub id: String,
    /// 名单里给人看的名（`ccm --attach <名>` 认它）。
    pub name: String,
    /// 托管进程自己的 pid 与起来的时刻（unix 毫秒）。
    pub host_pid: u32,
    pub started_ms: i64,
    /// 伪终端里那个子进程。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_pid: Option<u32>,
    /// 里面那个 ccm 起 agent 的那一跳（`control::sessions::launch::ccm` 起好那一刻经托管口 `hop` 交来，只这一处写）：POSIX 就地 exec，就是子进程自己；
    /// Windows 是 ccm 起的子进程（原生 `claude.exe` 就是会话进程；`claude.cmd` · `.ps1` 是 `cmd.exe` · PowerShell，会话进程是它的子进程）。
    /// 读不到终端那一样的平台照它认前台（`host::managed` 的 `seat_in`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hop_pid: Option<u32>,
    /// 那一跳是 ccm 起它时就知道的「包一层」（`cmd.exe /c` 起 `.cmd` · `.bat`、`powershell -File` 起 `.ps1`，`platform::shell::launch_wraps`）：
    /// 那一层只跑这一条命令，它的直接子进程就是 agent。与 `hop_pid` 同一帧写。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hop_wrapped: bool,
    pub cwd: String,
    /// 哪一家（`claude` · `codex` …；起的时候 ccm 交来，后端 `tag` 可改）。
    #[serde(default)]
    pub agent: String,
    /// 谁起的（词同 tmux 那一形的 `@ccm_client`：`ccm` ＝ 用户自己的终端 · `desktop` · `mobile`；空 ＝ 没声明），门按它判（`gate::identity_of`）。
    #[serde(default)]
    pub client: String,
    /// 后端写来的会话 id。
    #[serde(default)]
    pub sid: String,
    /// 起它时点名的号（`--account`；空 ＝ 没点名，照缺省号）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// 此刻有没有真终端接着（瘦客户端接上 · 断开时托管进程改写）。
    #[serde(default)]
    pub attached: bool,
}

/// `hosts/` 那一层（观测侧盯它底下各家的 `facts.json`）。
pub fn hosts_dir(own: &Own) -> Result<OwnPath, Said> {
    hosted_home::kind_dir(own, HOSTS)
}

/// 一个托管终端的目录（不建）。
pub fn dir_of(own: &Own, id: &str) -> Result<OwnPath, Said> {
    hosted_home::dir_of(own, HOSTS, id)
}

/// 它的套接字路径；超过上限 ⇒ 拒，说清路径多长。上限只在通道是盘上一个文件的平台上有（Windows 命名管道的名字由
/// `own-chan` 自己判长短，绑那一下照实回）。
pub fn sock_of(own: &Own, id: &str) -> Result<PathBuf, Said> {
    let p = dir_of(own, id)?.as_path().join(SOCK);
    let n = p.as_os_str().len();
    if own_chan::BOUND_AS_FILE && n > SOCK_PATH_MAX {
        return Err(copy_text(
            "beHost.home.sockTooLong",
            &[
                ("path", &p.display().to_string()),
                ("len", &n.to_string()),
                ("max", &SOCK_PATH_MAX.to_string()),
            ],
        )
        .into());
    }
    Ok(p)
}

/// 托管进程攥着的那个家。
pub struct Home {
    home: Hosted,
    sock: PathBuf,
}

impl Home {
    /// 占一个家（[`Hosted::claim`]，种 `hosts`）；套接字路径超了上限 ⇒ 先拒，不建这个家。
    /// 上一个托管进程没收尾就没了时留下的套接字与事实删掉：锁在这一个手里，那两份只可能是上一个的 ⇒ 托管口重绑、事实照写。
    pub fn claim(own: &Own, id: &str) -> Result<Home, Said> {
        let sock = sock_of(own, id)?;
        let home = Hosted::claim(own, HOSTS, id, &[SOCK, FACTS])?;
        Ok(Home { home, sock })
    }

    pub fn sock(&self) -> &Path {
        &self.sock
    }

    /// 整份写事实。
    pub fn write_facts(&self, f: &Facts) -> Result<(), Said> {
        let h = &self.home;
        FACTS_DOC.write_named(h.own(), h.dir(), FACTS, h.lock(), f)
    }

    /// 收尾：删整个目录（锁随之放）。
    pub fn clear(self) {
        self.home.clear();
    }
}

/// `facts.json` 的声明：状态（托管进程活着时它是那个终端的事实；读不出来 · 超了读上限 ⇒ [`read_facts`] 说是哪一个、
/// 这个终端不列，不覆盖）。落点 · 版本 · 读上限照表；只有紧跟着的 [`read_facts`] 读它。
const FACTS_DOC: crate::common::own_state::Doc<Facts> =
    crate::common::own_state::Doc::of(&relay_route_core::HOST_FACTS_FILE);

/// 读一个托管终端目录里的事实（读不懂 ⇒ `None`，`warn!` 带目录）。
pub fn read_facts(dir: &Path) -> Option<Facts> {
    match FACTS_DOC.read(&dir.join(FACTS)) {
        crate::common::own_state::Read::Present(f) => Some(f),
        crate::common::own_state::Read::Absent => None,
        crate::common::own_state::Read::Unreadable(why) => {
            tracing::warn!(
                "托管终端 {}：事实文件读不出来，不列：{}",
                dir.display(),
                why.logged()
            );
            None
        }
    }
}

/// 这台此刻活着的托管终端（锁有人攥着的那几个），按起来的先后排。陈旧的不列、也不在这里删（写只在起托管的那一处）。
pub fn alive(own: &Own) -> Vec<Facts> {
    let mut v: Vec<Facts> = hosted_home::live(own, HOSTS)
        .into_iter()
        .filter_map(|(name, dir)| read_facts(dir.as_path()).filter(|f| f.id == name))
        .collect();
    v.sort_by(|a, b| a.started_ms.cmp(&b.started_ms).then(a.id.cmp(&b.id)));
    v
}

/// 删掉陈旧的家（机器重启过 · 托管进程被杀：目录与事实还在、锁没人攥）。只由起托管进程的那一方调（写只在托管那一处）。
/// 标记是事实：托管进程起了子进程才写它（[`hosted_home::sweep_stale`]）。
pub(crate) fn sweep_stale(own: &Own) {
    hosted_home::sweep_stale(own, HOSTS, FACTS);
}

/// `ccm -- --hosts`（`cch ls`）印的那几行：[`alive`] 的一个一行（名字 · 目录 · 账号 · 起的时刻 · 有没有人接着）；一个都没有 ⇒ 一句。
/// `now` 是此刻（unix 秒），时刻按 `tz` 写（`common::time::fmt_at`）。
pub fn listing(all: &[Facts], now: i64, tz: &crate::common::time::Tz) -> String {
    if all.is_empty() {
        return copy_text("beHost.hosts.none", &[]) + "\n";
    }
    let default_account = copy_text("beHost.hosts.defaultAccount", &[]);
    let (on, off) = (
        copy_text("beHost.hosts.attached", &[]),
        copy_text("beHost.hosts.detached", &[]),
    );
    all.iter()
        .map(|f| {
            let at = crate::common::time::fmt_at(f.started_ms.div_euclid(1_000), now, tz);
            let account = if f.account.is_empty() {
                &default_account
            } else {
                &f.account
            };
            copy_text(
                "beHost.hosts.row",
                &[
                    ("name", &f.name),
                    ("cwd", &f.cwd),
                    ("account", account),
                    ("at", &at),
                    ("attached", if f.attached { &on } else { &off }),
                ],
            ) + "\n"
        })
        .collect()
}

/// 按名或句柄认一个活着的托管终端（`ccm --attach <名|句柄>`）。
pub fn find(own: &Own, name_or_id: &str) -> Option<Facts> {
    let all = alive(own);
    all.iter()
        .find(|f| f.id == name_or_id)
        .or_else(|| all.iter().find(|f| f.name == name_or_id))
        .cloned()
}

#[cfg(test)]
#[path = "../../../../tests/backend/host/home_tests.rs"]
mod tests;
