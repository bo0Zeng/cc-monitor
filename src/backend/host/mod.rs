//! 宿主口：终端住在哪种宿主里（tmux · 托管），一个口问全部。
//!
//! - [`tmux`]：tmux 那一形；起 `tmux` 进程只在那一份文件里。
//! - [`managed`]：托管那一形（cc-monitor 自己持伪终端）。
//!
//! 口按名单里的句柄下手，不收宿主自己的目标串。`control/` 与 `observe/` 都引它。
//!
//! 独立的包 `backend-host`：只引 `wire`（含 `ccm_line`）· `common` · `platform`，引了上层就编不过。上层只够得到这里的 `pub` 项。

// 测试段可以直接问系统钟（量具、夹具的时刻）；生产段只许纯工具那一层的 `time::now`（`clippy.toml`）。
// 测试段收尾时丢结果不写理由；生产段丢一个 `Result` 写 `.discard(Why::…)`。
#![cfg_attr(
    test,
    allow(
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        clippy::disallowed_methods,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok,
        reason = "测试段放开禁用名单与吞结果那两条：夹具自己定期限、读写盘、起进程、收尾时丢结果；用不用得到随判据增减，写成 `expect` 会在用不到时报 ⇒ 整包唯一许写 `allow` 的一行"
    )
)]

// 包里照旧写 `crate::host::…` · `crate::wire::…` · `crate::common::…` · `crate::platform::…`。
extern crate self as host;
use backend_common as common;
use backend_platform as platform;
use backend_wire as wire;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本包的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

pub mod managed;
pub mod tmux;

/// 名单里的一行：一个终端（tmux：一个挂着 sid 的窗格，或一个一个都没挂的 tmux 会话；托管：一个托管进程）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermRow {
    /// 住在哪种宿主里。
    pub host: crate::wire::TerminalHost,
    /// tmux：会话 ID（`$N`）；托管：句柄本身。
    pub id: String,
    /// 挂着 `sid` 的那个窗格（`%N`）；`None` ⇒ 这个 tmux 会话一个 sid 都没挂，看它当前的窗格。
    pub pane: Option<String>,
    /// 同一个 tmux 会话里还有别的窗格挂着别的 sid（结束这一个只关它的窗格，不关整个会话）。
    pub shared: bool,
    pub name: String,
    pub windows: u32,
    pub activity: u64,
    pub sid: String,
    pub agent: String,
    pub client: String,
    pub program: String,
    pub cwd: String,
    pub title: String,
    /// 输入怎么进：tmux 那一形各端都能打字；托管那一形只有一个持有者。
    pub input: Input,
}

/// 一个终端的输入此刻怎么进。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// tmux：连着的各端都能打字。
    Shared,
    /// 托管：只收持有者的；`None` ＝ 此刻没人持有。
    Held(Option<HeldBy>),
}

/// 托管终端此刻的输入持有者。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldBy {
    /// 一个真终端里的瘦客户端（用户的终端窗口 · ssh 进来的终端 · 手机的 SSH 终端）。
    Terminal,
    /// 后端替这个前端持有（`desktop` · `mobile`）。
    Front(String),
}

impl TermRow {
    /// 名单发的不透明句柄。
    pub fn handle(&self) -> String {
        match self.host {
            crate::wire::TerminalHost::Tmux => tmux::handle_of(&self.id, self.pane.as_deref()),
            crate::wire::TerminalHost::Managed => self.id.clone(),
        }
    }

    /// tmux 那一形对它下手用的目标：挂着 sid 的窗格，或那个会话（看它当前的窗格）。
    pub fn target(&self) -> &str {
        self.pane.as_deref().unwrap_or(&self.id)
    }
}

/// 两种宿主各交各的那一份（[`arms`]）：哪一臂列不出只少那一臂；调用方只从 [`Arms::rows`] · [`Arms::listed`] · [`Arms::whole`]
/// 里挑一样说，或者直接取两臂，不自己拼。
#[derive(Debug)]
pub struct Arms {
    /// tmux 那一臂：`Ok(None)` ＝ 没装 tmux；`Err` ＝ 列不出（卡住过了期限 · 装了起不来 · `list-panes` 失败）。
    pub tmux: Result<Option<tmux::Listed>, crate::common::said::Said>,
    /// 托管那一臂：列得出的行 ＋ 连着的真终端（问不到的那一行照列，整臂不会错）。
    pub managed: managed::Hosted,
}

/// **两种宿主合成一份名单的唯一一处**：tmux 那一臂（[`tmux::rows_found_on`]）与托管那一臂（调用方交：生产 =
/// [`managed::listed`] · [`managed::listed_at`]；判据交假托管）各交各的，一臂列不出不丢另一臂。
pub fn arms(on: tmux::On<'_>, managed: &dyn Fn() -> managed::Hosted) -> Arms {
    Arms {
        tmux: tmux::rows_found_on(on),
        managed: managed(),
    }
}

impl Arms {
    /// 列得出的行：tmux 那几行在前、托管在后；列不出的那一臂没有行。
    pub fn rows(self) -> Vec<TermRow> {
        let mut rows = self.tmux.ok().flatten().map(|l| l.0).unwrap_or_default();
        rows.extend(self.managed.0);
        rows
    }

    /// 列得出的行 ＋ 连着的客户端（两种宿主合一份，`(行的 id, 接上, 最近动静)`）；「报全了没有」照 tmux 那一份，
    /// tmux 那一臂列不出 ⇒ 否（名单画「部分」），那一臂的原话记一行日志。
    pub fn listed(self) -> tmux::Listed {
        let (mut rows, mut clients, complete) = match self.tmux {
            Ok(got) => got.unwrap_or((vec![], vec![], true)),
            Err(f) => {
                tracing::warn!(
                    "CCM_TMUX_ARM_UNLISTED tmux 那一臂列不出，名单只带托管那几行：{}",
                    f.logged()
                );
                (vec![], vec![], false)
            }
        };
        let (m_rows, m_clients) = self.managed;
        rows.extend(m_rows);
        clients.extend(m_clients);
        (rows, clients, complete)
    }

    /// 要凭「名单里没有它」下结论的那一份：tmux 那一臂列不出 ⇒ 整份错，码同那一臂。
    pub fn whole(self) -> Result<tmux::Listed, crate::common::said::Said> {
        let tmux = self.tmux?;
        Ok(Self {
            tmux: Ok(tmux),
            managed: self.managed,
        }
        .listed())
    }
}

/// [`arms`] 的 [`Arms::whole`] 那一份（tmux 那一臂列不出 ⇒ 整份错）。
pub fn list_with(
    on: tmux::On<'_>,
    managed: &dyn Fn() -> managed::Hosted,
) -> Result<tmux::Listed, crate::common::said::Said> {
    arms(on, managed).whole()
}

/// 进程内那一张会话快照（判活 · 铸名避让），探测器是 tmux 那一形的 [`tmux::list_sessions`]。
pub fn snapshot() -> &'static crate::common::session_snapshot::SessionSnapshot {
    static ONE: std::sync::OnceLock<crate::common::session_snapshot::SessionSnapshot> =
        std::sync::OnceLock::new();
    ONE.get_or_init(|| {
        crate::common::session_snapshot::SessionSnapshot::new(Box::new(tmux::list_sessions))
    })
}

/// **一条会话住在哪的唯一一处判法**：名单里挂着 `sid` 的那一行（tmux 在前、托管在后，取第一行）⇒ 那种宿主 ＋ 句柄；
/// 哪行都不挂 ⇒ `None`（不知道：没打上标 · 私有 socket 上的 tmux 都认不出，不许说「不在宿主里」）。
pub fn housed(rows: &[TermRow], sid: &str) -> Option<crate::wire::SessionContainer> {
    if sid.is_empty() {
        return None;
    }
    rows.iter()
        .find(|r| r.sid == sid)
        .map(|r| container(r.host, r.handle()))
}

/// 一种宿主 ＋ 它的句柄 ⇒ 会话脸要的容器那一格（[`housed`] 与按名单停会话那一处同一个写法）。
pub fn container(
    host: crate::wire::TerminalHost,
    terminal: String,
) -> crate::wire::SessionContainer {
    use crate::wire::{SessionContainer, TerminalHost};
    let terminal = Some(terminal);
    match host {
        TerminalHost::Tmux => SessionContainer::Tmux { terminal },
        TerminalHost::Managed => SessionContainer::Managed { terminal },
    }
}

/// 一趟请求问几条会话住哪（清单 · 搜索 · 分组 · 历史脸 · 一批会话）：名单第一次被问到才列（一趟至多一次，一条都没问就不列），
/// 不跨请求留着（宿主会变，留着就是拿陈值说话）。哪一臂列不出就只少那一臂的行 ⇒ 住在那里的都是不知道。
pub struct Housing<'a> {
    list: &'a dyn Fn() -> Vec<TermRow>,
    rows: std::cell::OnceCell<Vec<TermRow>>,
}

impl Housing<'static> {
    /// 这台此刻的名单（tmux 那一臂列不出只丢那一臂：托管那几行照认）。
    pub fn here() -> Self {
        Self::with(&rows_here)
    }
}

impl<'a> Housing<'a> {
    /// 名单那一发由调用方给（判据交假名单）。
    pub fn with(list: &'a dyn Fn() -> Vec<TermRow>) -> Self {
        Self {
            list,
            rows: std::cell::OnceCell::new(),
        }
    }

    /// `sid` 住在哪（[`housed`]）。
    pub fn of(&self, sid: &str) -> Option<crate::wire::SessionContainer> {
        housed(self.rows.get_or_init(|| (self.list)()), sid)
    }

    /// 那台判的一生是活着 ⇒ 它住在哪（[`Housing::of`]）；不是活着 ⇒ 不问（宿主只给活会话的脸用，不为它列名单）。
    pub fn live(
        &self,
        sid: &str,
        life: &crate::wire::WireLife,
    ) -> Option<crate::wire::SessionContainer> {
        if matches!(life, crate::wire::WireLife::Live { .. }) {
            self.of(sid)
        } else {
            None
        }
    }
}

/// [`Housing::here`] 那一发：两臂合一份的 [`Arms::rows`]（tmux 没装 · 列不出 ⇒ 只有托管那几行）。
fn rows_here() -> Vec<TermRow> {
    arms(tmux::On::default(), &managed::listed).rows()
}

#[cfg(test)]
#[path = "../../../tests/backend/host/housed_tests.rs"]
mod housed_tests;
