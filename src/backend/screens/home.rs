//! 一块屏的家：公共零件 [`crate::common::hosted_home`] 那一种 `screens`（`screens/<id>/`，0700 · 判活看目录锁 · 陈旧清扫）。
//! 里面：`vnc.sock`（x11vnc 听的 Unix 套接字）· `facts.json`（事实，也是陈旧清扫的标记）· `hold/`（接手门的锁，[`crate::hold`]）·
//! `shots/`（截图）· `hands/`（人的录制：`<n>/` 一份一个目录 ＋ `look.json`，[`crate::hands`]）·
//! `bus`（会话 D-Bus 的套接字，这台有 `dbus-daemon` 才有）· `operator/`（操作者会话的工作目录）·
//! `tasks/`（派活的账：`operator.json` ＋ `<号>/` 一件一个目录）。写只经 `Own`。

use crate::common::hosted_home::{self, Hosted};
use crate::platform::fs::{Own, OwnPath};
use copy_core::copy_text;
use copy_core::said::Said;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub use crate::common::hosted_home::id_ok;

/// 数据目录底下那一层（名字住声明表 [`relay_route_core::SCREENS_DIR_REL`]）。
pub const SCREENS: &str = relay_route_core::file_name_of(relay_route_core::SCREENS_DIR_REL);
pub const SOCK: &str = "vnc.sock";
pub const FACTS: &str = "facts.json";
pub const HOLD: &str = "hold";
pub const SHOTS: &str = "shots";
pub const HANDS: &str = "hands";
pub const BUS: &str = "bus";
/// 操作者会话的工作目录。
pub const OPERATOR: &str = "operator";
/// 派活的账。
pub const TASKS: &str = "tasks";
/// 这块屏的 Xauthority（Xvfb 带 `-auth` 照它认人）。
pub const XAUTH: &str = "xauth";
/// Unix 套接字路径的上限（`sun_path` 108 字节含结尾的 0）。
const SOCK_PATH_MAX: usize = 107;

/// `facts.json`：屏进程起好之后写一次。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Facts {
    pub id: String,
    /// X 显示号（`DISPLAY=:<display>`）。
    pub display: u32,
    pub width: u16,
    pub height: u16,
    /// 开屏的那条会话（空 ＝ 没给）。
    #[serde(default)]
    pub owner: String,
    /// 屏进程的 pid（关屏给它 SIGTERM）。
    pub pid: u32,
    /// 几时开的（unix 毫秒）。
    pub opened_ms: i64,
    /// 会话 D-Bus 的地址（这台没有 `dbus-daemon` ⇒ 空）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bus: String,
    /// 连这块屏要带的 Xauthority（`XAUTHORITY` 指它）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub xauth: String,
    /// 这块屏是安卓（开屏时登记）：经哪份 adb、哪个序列号到屏上那台模拟器（[`crate::android`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android: Option<Android>,
}

/// 事实里登记的安卓：adb 的绝对路径 · 模拟器的序列号（`emulator-<口>`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Android {
    pub adb: String,
    pub serial: String,
}

/// `screens/` 那一层。
pub fn screens_dir(own: &Own) -> Result<OwnPath, Said> {
    hosted_home::kind_dir(own, SCREENS)
}

/// 一块屏的家（不建）。
pub fn dir_of(own: &Own, id: &str) -> Result<OwnPath, Said> {
    hosted_home::dir_of(own, SCREENS, id)
}

/// 它的 `vnc.sock`；超过 Unix 套接字路径上限 ⇒ 拒，说清路径多长。
pub fn sock_of(own: &Own, id: &str) -> Result<PathBuf, Said> {
    let p = dir_of(own, id)?.as_path().join(SOCK);
    let n = p.as_os_str().len();
    if own_chan::BOUND_AS_FILE && n > SOCK_PATH_MAX {
        return Err(copy_text(
            "beScreens.home.sockTooLong",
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

/// 屏进程攥着的那个家。
pub struct Home {
    home: Hosted,
    sock: PathBuf,
}

impl Home {
    /// 占一个家（种 `screens`）：先扫掉陈旧的家，再占；上一个留下的 `vnc.sock` · `facts.json` · `bus` 删掉；
    /// 建 `hold/` · `shots/` · `hands/` · `operator/` · `tasks/`。
    pub fn claim(own: &Own, id: &str) -> Result<Home, Said> {
        let sock = sock_of(own, id)?;
        sweep_stale(own);
        let home = Hosted::claim(own, SCREENS, id, &[SOCK, FACTS, BUS, XAUTH])?;
        // 上一个留下的子目录（锁在这一个手里，只可能是上一个的）：先清掉再建。
        clear_subdirs(own, home.dir());
        for sub in [HOLD, SHOTS, HANDS, OPERATOR, TASKS] {
            own.own_dir(&home.dir().join(sub)?)?;
        }
        Ok(Home { home, sock })
    }

    pub fn sock(&self) -> &Path {
        &self.sock
    }

    pub fn dir(&self) -> &Path {
        self.home.dir().as_path()
    }

    /// 写这块屏的 Xauthority（一条通配项），交回它的路径。
    pub fn write_xauth(&self, display: u32, cookie: &[u8; 16]) -> Result<PathBuf, Said> {
        let h = &self.home;
        let path = h.dir().join(XAUTH)?;
        h.own()
            .write(&path, h.lock(), &xauth_entry(display, cookie))?;
        tracing::debug!(
            "屏的口令写好了：{}（{}）",
            path.as_path().display(),
            XAUTH_DOC.rel
        );
        Ok(path.as_path().to_path_buf())
    }

    /// 整份写事实。
    pub fn write_facts(&self, f: &Facts) -> Result<(), Said> {
        let h = &self.home;
        FACTS_DOC.write_named(h.own(), h.dir(), FACTS, h.lock(), f)
    }

    /// 收尾：先删 `hold/` · `shots/` · `hands/` · `operator/` · `tasks/` 几个子目录，再删整个家（锁随之放）。
    pub fn clear(self) {
        clear_subdirs(self.home.own(), self.home.dir());
        self.home.clear();
    }
}

/// 删家里的子目录（公共层收尾只删文件再删目录本身，不进子目录）：`hold/` · `shots/` 一层；`hands/` 连 `hands/<n>/`；
/// `operator/` · `tasks/` 一层层往下删（操作者会话在里面写什么都随它）。`hold/` 有人攥着（带 `--hold` 的那一跳还连着）⇒ 留着。
fn clear_subdirs(own: &Own, home: &OwnPath) {
    if let Ok(hands) = home.join(HANDS) {
        for sub in subdirs(&hands) {
            clear_one(own, &sub);
        }
    }
    for sub in [OPERATOR, TASKS] {
        if let Ok(dir) = home.join(sub) {
            clear_tree(own, &dir);
        }
    }
    for sub in [HOLD, SHOTS, HANDS] {
        let Ok(dir) = home.join(sub) else { continue };
        clear_one(own, &dir);
    }
}

/// 一层目录里的子目录（符号链接不算：当文件删，不跟进去）。
fn subdirs(dir: &OwnPath) -> Vec<OwnPath> {
    let Ok(rd) = crate::platform::fs::Ro::read_dir(dir.as_path()) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| dir.join(&e.file_name().to_string_lossy()).ok())
        .collect()
}

/// 先删子目录、再删自己（每层攥那一层的锁）。这一层本身是符号链接 ⇒ 只删这个链接，不跟进去。
fn clear_tree(own: &Own, dir: &OwnPath) {
    if crate::platform::fs::Ro::symlink_metadata(dir.as_path())
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        if let Err(e) = own.delete_file(dir) {
            tracing::warn!("屏收尾：删链接 {} 没删成：{e}", dir.as_path().display());
        }
        return;
    }
    for sub in subdirs(dir) {
        clear_tree(own, &sub);
    }
    clear_one(own, dir);
}

/// 删一个子目录（只一层文件）。
fn clear_one(own: &Own, dir: &OwnPath) {
    if crate::platform::fs::Ro::symlink_metadata(dir.as_path()).is_err() {
        return;
    }
    match own.try_lock(dir) {
        Ok(Some(lock)) => {
            if let Err(e) = own.clear_dir(dir, &lock) {
                tracing::warn!("屏收尾：删 {} 没删成：{e}", dir.as_path().display());
            }
        }
        _ => tracing::warn!("屏收尾：{} 有人攥着，留着", dir.as_path().display()),
    }
}

/// 删掉陈旧的屏的家（事实在、锁没人攥）：先清两个子目录，再照公共层删家。
fn sweep_stale(own: &Own) {
    for f in stale(own) {
        if let Ok(dir) = dir_of(own, &f) {
            if let Ok(Some(lock)) = own.try_lock(&dir) {
                clear_subdirs(own, &dir);
                drop(lock);
            }
        }
    }
    hosted_home::sweep_stale(own, SCREENS, FACTS);
}

/// `screens/` 底下每个家的名（不看活不活、不碰锁）。
pub fn ids(own: &Own) -> Vec<String> {
    let Ok(layer) = screens_dir(own) else {
        return Vec::new();
    };
    let Ok(rd) = crate::platform::fs::Ro::read_dir(layer.as_path()) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| id_ok(n))
        .collect()
}

/// 有事实、锁拿得到的那几块屏的名。
fn stale(own: &Own) -> Vec<String> {
    let Ok(layer) = screens_dir(own) else {
        return Vec::new();
    };
    ids(own)
        .into_iter()
        .filter(|n| {
            crate::platform::fs::Ro::symlink_metadata(layer.as_path().join(n).join(FACTS)).is_ok()
        })
        .collect()
}

/// Xauthority 那一份的声明（后端不读它，交给 X 与它的客户端读）。
const XAUTH_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_XAUTH_FILE);

/// MIT-MAGIC-COOKIE-1 那一种口令的名字。
const COOKIE_NAME: &[u8] = b"MIT-MAGIC-COOKIE-1";

/// Xauthority 一条：通配（任何主机名都认）· 显示号 · MIT-MAGIC-COOKIE-1 · 16 字节口令（各段前面是两字节大端长度）。
pub fn xauth_entry(display: u32, cookie: &[u8; 16]) -> Vec<u8> {
    let number = display.to_string();
    let mut v = vec![0xff, 0xff, 0, 0];
    for part in [number.as_bytes(), COOKIE_NAME, cookie.as_slice()] {
        v.extend_from_slice(&(part.len() as u16).to_be_bytes());
        v.extend_from_slice(part);
    }
    v
}

/// 一份新的随机口令。
pub fn new_cookie() -> Result<[u8; 16], Said> {
    use ring::rand::SecureRandom as _;
    let mut c = [0u8; 16];
    ring::rand::SystemRandom::new()
        .fill(&mut c)
        .map_err(|_| Said::from(copy_text("beScreens.run.cookieFailed", &[])))?;
    Ok(c)
}

/// `facts.json` 的声明（落点 · 版本 · 读上限照表）。
const FACTS_DOC: crate::common::own_state::Doc<Facts> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_FACTS_FILE);

/// 读一块屏家里的事实（读不懂 ⇒ `None`，`warn!` 带目录）。
pub fn read_facts(dir: &Path) -> Option<Facts> {
    match FACTS_DOC.read(&dir.join(FACTS)) {
        crate::common::own_state::Read::Present(f) => Some(f),
        crate::common::own_state::Read::Absent => None,
        crate::common::own_state::Read::Unreadable(why) => {
            tracing::warn!(
                "屏 {}：事实文件读不出来，不列：{}",
                dir.display(),
                why.logged()
            );
            None
        }
    }
}

/// 这台此刻活着的屏（锁有人攥着、事实写好了的），按开的先后排。
pub fn alive(own: &Own) -> Vec<Facts> {
    let mut v: Vec<Facts> = hosted_home::live(own, SCREENS)
        .into_iter()
        .filter_map(|(name, dir)| read_facts(dir.as_path()).filter(|f| f.id == name))
        .collect();
    v.sort_by(|a, b| a.opened_ms.cmp(&b.opened_ms).then(a.id.cmp(&b.id)));
    v
}

/// 按名认一块活着的屏。
pub fn find(own: &Own, id: &str) -> Option<Facts> {
    alive(own).into_iter().find(|f| f.id == id)
}

/// 截图放哪：`<家>/shots/`（屏进程建好的）。
pub fn shots_of(own: &Own, id: &str) -> Result<OwnPath, Said> {
    dir_of(own, id)?.join(SHOTS)
}

/// 人的录制放哪：`<家>/hands/`（屏进程建好的）。
pub fn hands_of(own: &Own, id: &str) -> Result<OwnPath, Said> {
    dir_of(own, id)?.join(HANDS)
}

/// 操作者会话的工作目录：`<家>/operator/`（屏进程建好的）。
pub fn operator_dir(own: &Own, id: &str) -> Result<OwnPath, Said> {
    dir_of(own, id)?.join(OPERATOR)
}

/// 派活的账：`<家>/tasks/`（屏进程建好的）。
pub fn tasks_dir(own: &Own, id: &str) -> Result<OwnPath, Said> {
    dir_of(own, id)?.join(TASKS)
}

/// 接手门的锁那个目录：`<家>/hold/`。
pub fn hold_of(own: &Own, id: &str) -> Result<OwnPath, Said> {
    dir_of(own, id)?.join(HOLD)
}
