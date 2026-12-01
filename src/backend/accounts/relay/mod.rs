//! **上游选择**（apikey 端点改写那一块）：`resolve` 那张决策表的**唯一住址**。
//!
//! 住账号域的子目录 `accounts/relay/`（模块名 `relay`）：`accounts/` 是账号**域**，
//! 它下面「挂在中转上当上游选择的这一块」与账号域别的几块（`accounts/manage/` · `accounts/oauth/` · `accounts/quota/`）是两件事，
//! 不共用一张登记表（用户「账号就账号, 中转就中转」）。两块互不引用，由
//! `upstream_selection_guard::the_two_halves_of_the_account_domain_do_not_reference_each_other` 钉着。
//!
//! # 它知道什么、不知道什么
//!
//! | | |
//! |---|---|
//! | **知道** | 账号模型 · `apikey-credentials.json` · 上游 · `auth_style` · 热重载 · 哪个账号走哪个模式 |
//! | **也管** | 这台机器上那份凭据文件的写与文件级读（[`file_face`]，帧面两条命令）—— 上游选择自己的状态 |
//! | **不知道** | HTTP 怎么发、字节怎么泵 —— 那是中转（`server.rs` / `listen.rs` / `http1.rs`） |
//!
//! ⇒ **「agent」与「账号」这两个业务词只在这一层出现。** 中转手里只有
//! `RouteKey{ seg1, seg2 }` 两个不透明段——
//! 把它们读成 agent 与账号是**本模块**的事，就在下面 [`Accounts::resolve`] 里。
//!
//! # 🔴 表的键是 agent ＋ 账号，默认上游每 agent 一行，未登记直接拒
//!
//! 只按账号查表的话，**claude 的 3 号账号与 codex 的 3 号账号是同一行**，
//! codex 会话一注入就**每一发都错发到 Anthropic**。所以三件一起成立：
//!
//! | 哪一件 | 是什么 | 住址 |
//! |---|---|---|
//! | 表的键 | `(seg1, seg2)` 两段都是键，一段都不省 | `table::RoutingTable::lookup` |
//! | 默认上游 | **每 agent 一行**：`agent → (环境旋钮, 内置默认)`；没有进程级的默认常量；那一格住适配层 | `agents::Adapter::upstream`（经 `agents::default_upstreams` 读） |
//! | 未登记的 agent | `/t/`（不看表里那一行）⇒ **404**（我们拒的一律 4xx）；`/s/` 无行 ⇒ 404。两格原因头不同。**不回落到任何一家** | [`decide`] 最后那一支 |
//!
//! ⚠ **「未登记 ⇒ 拒」不是没做完，是照 `§3.1` 第 4 行那条 🔴「不许回落到某一个写死的常量」
//! 做的 fail-closed**，只对表里没有的那几家成立。别把它改成「查不到就透传」：透传到哪一家？那正是不许有的那个回落。
//!
//! 登记了两家（`claude-code` · `codex`，都在适配层那一格）。codex 那一家同一个地址两种登录都用，
//! 默认上游按这一发带没带 `ChatGPT-Account-ID` 二选一（[`UpstreamPick::ByHeader`]，只看头名）。
//!
//! # ⚠ 「怎么验」那一栏与「不许回落到写死的常量」**同时成立**
//!
//! `§7` 步 3 的验收逐字是「`/t/` ＋ 表里无行 ⇒ **真的发到默认上游**且 auth 头逐字节原样」，
//! 而且**不许回落到某一个写死的常量**。
//! 靠的是「每 agent 一行的默认上游」那张表：登记过的 agent 走**它自己那一行**（不是某一个进程级常量），
//! 未登记的拒（404 ＋ 原因头 `agent-not-registered`）。两格的判据住 `tests/backend/accounts/relay/table_tests.rs`
//! （`decide` 被直接问，不经网络）；`wire_golden` 那一格用的 `seg1` 是一个**未登记**的名字，
//! 仍钉着「拒」那一半。

pub(crate) mod creds; // 从哪儿拿 key（**只读**）+ 读之前查一次权限
                      // 这台机器上那份凭据文件的**帧面写口**（`apikey-key-set`）与「表里有哪几行」。
                      // 上游选择自己的状态文件，不是用户文件 ⇒ 写经 `Own`，只从 `stream/inbound/` 递进来。
                      // ⚠ 它**不在**中转那条启动路径上：中转里的上游选择仍然只读（`creds`），写只在流模式的帧面上发生。
pub mod file_face;
// 起会话那一发走哪、注入什么（`ccm` 在最终 exec 那一处问）· 账号清单「这几个号在表里有没有行」（`accounts-list` 的徽章）——
// 那张表的唯一住址。
pub mod endpoint;
mod policy; // 热重载
mod recognize; // 认号：`/t/` 这一发记给哪个号（`Accounts::recognized`）
pub mod rotate;
// 每条会话一份的上游描述：`ccm` 起会话最终那一跳留 · 中转开上游那一口按这一发的来处读（读的那只手由 `host_relay` 递进中转）。
pub mod session_upstream;
pub mod table; // 路由表 —— 账号段 → **上游与 key 焊死的一个值**
pub mod turn; // 换号：这个会话这一发走哪个号（叫策略、缓存到下一个节点 · 备令牌与身份 · 钉号）

pub(crate) use policy::Reload;
use recognize::MismatchBy;

// 判据用：把一家的默认上游换成假上游（读写 `Upstreams` 的私有格，所以挂在这一层底下）：本包判据与上层判据（`test-support`）共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../../tests/backend/accounts/relay/upstreams_testing.rs"]
pub mod upstreams_testing;

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/mod_tests.rs"]
mod tests;
// 台架：假上游回 401，从中转一路到要重新登录的名单 · 铃 · 落盘 · 账号清单成品那一行。
#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/login_refused_bench.rs"]
mod login_refused_bench;

use crate::accounts::quota::ledger::{self, Ledger};
use backend_relay::{
    Ask, AuthSwap, Base, Destination, Destinations, Heard, Mode, Ready, RouteKey, Startup,
};
use creds_core::store::AuthStyle;
use std::io::Write;
use table::{RoutingTable, Row};

// 用户「写死, 跟着适配层」⇒ 那一格搬回 `agents::Adapter::upstream`（claude-code 那一行住 `agents/claudecode`），
// 本层只经 `agents::default_upstreams` 读 —— 形状（每家一行 · 每家一个旋钮 · 未登记即拒）一格不变，只换了住址。

/// 适配层那一格（`agents::Adapter::upstream`）解析之后的样子：`路由名 → 那一家的默认上游`。**一个进程一份**，首次装表与每次重载共用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upstreams {
    by_agent: std::collections::BTreeMap<&'static str, UpstreamPick>,
    /// 各家换号头里放访问令牌那一格（`agents::CredCell::Access`）的头名，去重：中转照它把下游鉴权头交来认号
    /// （[`Destinations::credential_headers`]）。跟默认上游同一趟读进来。
    access_heads: Vec<&'static str>,
}

/// 一家的默认上游解析之后：一个，或按这一发带没带那个头二选一（`agents::Fallback` 的两形）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpstreamPick {
    One(Base),
    ByHeader {
        header: &'static str,
        present: Base,
        absent: Base,
    },
}

impl UpstreamPick {
    /// 这一发（它带的头名，`names`）发到哪个。头名比对不分大小写。
    pub(crate) fn for_names(&self, names: &[&str]) -> &Base {
        match self {
            UpstreamPick::One(b) => b,
            UpstreamPick::ByHeader {
                header,
                present,
                absent,
            } => {
                if names.iter().any(|n| n.eq_ignore_ascii_case(header)) {
                    present
                } else {
                    absent
                }
            }
        }
    }

    /// 一家的那一格 ＋ 它的旋钮值（`None` ＝ 没配）⇒ 解析好的。配了旋钮 ⇒ 一律发到那个值。认不出 ⇒ `None`。
    /// 「能不能用」同 key 表那一行（[`table::base_if_usable`]：形状 ＋ 明文只许回环）：没写 `base_url` 的行与换号上订阅号令牌那一发都发到这里。
    pub(crate) fn parse(fallback: crate::agents::Fallback, knob: Option<&str>) -> Option<Self> {
        use crate::agents::Fallback;
        let one = |u: &str| table::base_if_usable(u).ok();
        Some(match (knob, fallback) {
            (Some(k), _) => UpstreamPick::One(one(k)?),
            (None, Fallback::One(u)) => UpstreamPick::One(one(u)?),
            (
                None,
                Fallback::ByHeader {
                    header,
                    present,
                    absent,
                },
            ) => UpstreamPick::ByHeader {
                header,
                present: one(present)?,
                absent: one(absent)?,
            },
        })
    }
}

impl Upstreams {
    /// 读每一家的环境旋钮、解析成 [`UpstreamPick`]。**任何一家认不出就是 `None`** ——
    /// 调用方出声并退 2，不跳过那一家、不回落到别家的值。
    ///
    /// ⚠ 取值器是**注入的**（与 `listen::run_reading` 同一条纪律：判据不许去改进程环境）。
    /// ⚠ 为什么是「一家坏了整个起不来」而不是「那一家当未登记」：后者会把一次打错字
    ///   变成「那一家的每一发都被拒」，而进程照常跑着、启动日志里只有一行 —— 那是静默降级。
    pub fn from_env(get: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        Self::from_env_among(crate::agents::REGISTRY, get)
    }

    /// [`Self::from_env`] 照给定注册表（交注册表下来的那几处照它读；判据喂合成注册表）。
    pub fn from_env_among(
        registry: &[crate::agents::Adapter],
        get: &dyn Fn(&str) -> Option<String>,
    ) -> Option<Self> {
        let mut by_agent = std::collections::BTreeMap::new();
        let mut access_heads: Vec<&'static str> = Vec::new();
        // 默认上游只查适配层（`agents::Adapter::upstream`）。
        for a in crate::agents::default_upstreams(registry) {
            let raw = get(a.env);
            by_agent.insert(a.route_id, UpstreamPick::parse(a.fallback, raw.as_deref())?);
            access_heads.extend(
                a.swap_heads
                    .iter()
                    .filter(|h| h.cell == crate::agents::CredCell::Access)
                    .map(|h| h.name),
            );
        }
        access_heads.sort_unstable();
        access_heads.dedup();
        Some(Self {
            by_agent,
            access_heads,
        })
    }

    /// 这一家登记了默认上游没有。
    pub fn has(&self, agent: &str) -> bool {
        self.by_agent.contains_key(agent)
    }

    /// 这一家、这一发（它带的头名）的默认上游。**未登记就是 `None`**，不许拿别家的顶上。
    pub(crate) fn of(&self, agent: &str, names: &[&str]) -> Option<&Base> {
        self.by_agent.get(agent).map(|p| p.for_names(names))
    }

    /// 装表那一口（[`table::Place`]）：一行的 id ⇒ 它那一家（`family`，照账号库认：[`families`]）＋ 那一家的默认上游
    /// （key 表的行不按头分，取不带头那一支）。那一家没登记默认上游 ⇒ `None`（那一行出声拒）。
    pub(crate) fn placer<'a>(
        &'a self,
        family: &'a dyn Fn(&str) -> Option<&'static str>,
    ) -> impl Fn(&str) -> Option<(&'static str, Base)> + 'a {
        move |id| {
            let agent = family(id)?;
            Some((agent, self.of(agent, &[])?.clone()))
        }
    }
}

/// ★ key 表的一行归哪一家（唯一一处）：账号库里路由段等于这一行 id 的那个号是哪一家（[`decide::route_among`]）；
/// 库里没有（手写的行 · 旧的单 key 行 · 没有账号库）⇒ 当清单里没写 `agent` 的号，归缺省那一家。
pub(crate) fn families<'a>(
    registry: &'a [crate::agents::Adapter],
    book: Option<&'a acct_core::AccountBook>,
) -> impl Fn(&str) -> Option<&'static str> + 'a {
    use crate::accounts::rotation::rules::decide;
    move |id| {
        let m = book.and_then(|b| {
            b.accounts
                .iter()
                .find(|m| m.route_id().as_deref() == Some(id))
        });
        match m {
            Some(m) => decide::route_among(registry, m),
            None => decide::route_among(registry, &acct_core::ManifestAccount::default()),
        }
    }
}

/// **常驻后端里的中转装配口**：中转的 `host` ＋ 上游选择那只手。进程入口（主 crate 的 `stream/entry.rs`）流模式那一处经 `faces::accounts::rotation::rotation_face::host_relay` 调它（那一层递进账号库与配置编辑层）。
///
/// # 它为什么住上游选择（而不是中转）
///
/// 装配要同时叫得出两层的名字。依赖方向只许上游选择 → 中转（上游选择本来就用中转的契约类型），
/// 反过来就是「中转层里有账号」—— 那正是「中转层里不要有账号」要拆掉的。
/// ⇒ 中转的 `host` 收一个 `&dyn Startup`，本函数把 [`Rotating`] 递进去；中转的生产段里
///   **一个上游选择的名字都没有**（`relay::upstream_selection_guard` ㈢ 零命中）。
///
/// 交没交端口、起没起来由中转答（`relay::Hosted`）；本函数一行逻辑都没有，只做接线 ——
/// 取值器是**真环境**。回一句给宿主日志看的话。中转只有这一个宿主（没有独立中转进程）。
/// `tap`：tee 的落点（生产 ＝ 进程级那一个 tap 口 `crate::stream::tap::port`，宿主交进来）—— 本函数只递，上游选择不碰它交出去的任何一件事
/// （② 不碰响应体）。
///
/// `book`：这台的号表怎么读（宿主交进来 —— 上游选择不认识账号库管理）；换号要它找各号的配置目录。
/// `own`：写自家状态的句柄（启动时造的那一份）；额度账 · 轮换 · 血缘 · 中转钥匙的写都经它。
/// `history`：这台活着的会话 · 需手动的铃（宿主交进来 —— 上游选择不认识 history）。
/// `quota`：这台的线程额度（宿主读好交进来），中转照它定在途上界。
pub fn host_relay(
    book: rotate::BookAt,
    history: rotate::HistoryPorts,
    tap: std::sync::Arc<dyn backend_relay::TapPort>,
    own: crate::platform::fs::Own,
    quota: Option<u64>,
) -> String {
    backend_relay::host(
        &|k| std::env::var(k).ok(),
        &Rotating(book, own.clone(), history),
        tap,
        &own,
        // 中转开上游那一口按来处取那条会话的出网描述（`ccm` 起会话时留的那一份）。
        session_upstream::egress_of(&own),
        quota,
    )
    .to_string()
}

/// 上游选择在中转启动路径上交给中转的那一只手（[`Startup`]）。
///
/// ★ 中转**叫不出**它的名字：[`host_relay`] 把它递进中转的 `host`，中转只见得到
/// `Startup` / `Ready` / `Destinations` 三个契约口。钉这一条的判据：`upstream_selection_guard`（㈢ 零命中）。
/// 上游选择在中转启动路径上交给中转的那一只手（[`Startup`]）：装上换号（额度满了换到轮换里下一个号），
/// 带着这台的账号库怎么读。判据交一份空账号库 ⇒ 永远只走起会话那个号。
/// 第二格是写自家状态的句柄（启动时造的那一份）；第三格是 history 那两口（宿主交进来 —— 上游选择不认识 history）。
pub struct Rotating(
    pub rotate::BookAt,
    pub crate::platform::fs::Own,
    pub rotate::HistoryPorts,
);

impl Startup for Rotating {
    fn check(&self, get: &dyn Fn(&str) -> Option<String>) -> Option<Box<dyn Ready>> {
        Upstreams::from_env(get).map(|upstreams| {
            Box::new(Booted {
                upstreams,
                book: std::sync::Arc::clone(&self.0),
                own: self.1.clone(),
                history: self.2.clone(),
            }) as Box<dyn Ready>
        })
    }
}

/// 起监听之前验过的那一份：默认上游 ＋（生产）账号库怎么读。
pub(crate) struct Booted {
    upstreams: Upstreams,
    book: rotate::BookAt,
    own: crate::platform::fs::Own,
    history: rotate::HistoryPorts,
}

impl Ready for Booted {
    /// 读一次凭据 → 装表 → 出声 → 起上游选择 → 接上热重载。
    ///
    /// ⚠ 这五步是本层的私事：中转一个都叫不出名字。
    fn into_destinations(
        self: Box<Self>,
        get: &dyn Fn(&str) -> Option<String>,
        out: &mut dyn Write,
    ) -> std::sync::Arc<dyn Destinations> {
        let Booted {
            upstreams,
            book,
            own,
            history,
        } = *self;
        // 额度账与换号的账本都住自家的数据目录。
        let home = crate::platform::paths::home_dir_from(&|k| get(k).map(Into::into));
        let data = own.root();
        let hop = rotate::Hop::here(data.as_ref().map(|d| d.as_path()), home, book, history);
        // 一行归哪一家照账号库认（号表现读）。装表之前先把旧 key 表里的 key 一次搬进号目录（`file_face::migrate_keys`）。
        let book = hop.book_here();
        file_face::migrate_keys(&own, book.as_ref(), hop.home.as_deref(), out);
        let (table, source) = load_credentials(get, &upstreams, book.as_ref(), out);
        // `D1 阻-2`：把重载源接上 —— 没有这一行，那张表就是一张**启动快照**，
        // 用户在界面上配完 key 必须重启中转才生效（而不重启的症状是一个静默的 404）。
        // 推不出那份文件在哪 ⇒ 空表、无重载源（那句话装表时已经说了）。
        let accounts = Accounts::new(table, upstreams, own.clone())
            .recording_to(std::sync::Arc::clone(&hop.quota))
            .rotating_with(hop)
            .tracing_lineage(std::sync::Arc::new(crate::lineage::LineageStore::at(
                own.path(crate::lineage::FILE_NAME)
                    .ok()
                    .map(|p| p.as_path().to_path_buf()),
            )));
        std::sync::Arc::new(match source {
            Some((path, stamp, keys)) => accounts.reloading_from(Reload::new(path, stamp, keys)),
            None => accounts,
        })
    }
}

/// 上游选择的实现：一张**可重载**的路由表。
///
/// ⚠ 表与默认上游住这里，不住中转：中转那个结构体里
/// 只有一个 `dest: Arc<dyn Destinations>` —— 上游选择整块藏在它后面。
pub struct Accounts {
    /// `(agent, 账号)` → 上游 + key。**决定这条请求发到哪儿、用哪把 key 的唯一住址。**
    ///
    /// ⚠ 它**不进任何 `Debug`**：`SecretKey` 手写的 `Debug` 恒为遮蔽形，
    /// 而本结构体**整个没有** `derive(Debug)`（第二道）。
    ///
    /// 锁里只放一个 `Arc`：读者克隆出指针就放锁，拿着那一份去连上游、写请求体；重载只换指针。
    /// ⇒ 一发卡在连上游时改凭据文件，重载那一下的写锁不排在它后面，别的请求照常答。
    table: std::sync::RwLock<std::sync::Arc<RoutingTable>>,
    /// 每 agent 一行的默认上游。`/t/` 无行时按 `seg1` 查它；重载时给没写 `base_url` 的行取值。
    upstreams: Upstreams,
    /// 重载源。`None` = 判据自己造的表（不从文件来）⇒ 永不重载。
    reload: Option<Reload>,
    /// 额度账：回包头读成的快照按号记在这里（中转的 `observe` 口进来）。
    quota: std::sync::Arc<Ledger>,
    /// 换号（不装 ⇒ 永远走起会话的号）。
    hop: Option<rotate::Hop>,
    /// 会话血缘（`lineage.rs`）：地址里的来处段 ＋ 头里的会话 ⇒ 谁起的谁。不装 ⇒ 不认。
    lineage: Option<std::sync::Arc<crate::lineage::LineageStore>>,
    /// 换号与额度账那一侧这一发的「此刻」（unix 秒）。产品恒是真钟；只有判据经 [`Accounts::clocked`] 换（判「隔没隔一天」）。
    clock: Clock,
    /// 写自家状态的句柄（启动时造的那一份，经中转起监听那一处递进来）：中转经手的那一发要记的几份都经它写。
    own: crate::platform::fs::Own,
    /// 路由写的号（家, 号）→ 上次认出的那个号与原因：换号那行 warn 只在它们变了的那一下打（[`Accounts::tell`]）。
    told: std::sync::Mutex<std::collections::BTreeMap<(String, String), (String, MismatchBy)>>,
}

/// 换号与额度账那一侧读的钟。
type Clock = std::sync::Arc<dyn Fn() -> u64 + Send + Sync>;

impl Accounts {
    /// 从一张已经装好的表 ＋ 那张每 agent 一行的默认上游起一层上游选择。
    pub fn new(table: RoutingTable, upstreams: Upstreams, own: crate::platform::fs::Own) -> Self {
        Self {
            table: std::sync::RwLock::new(std::sync::Arc::new(table)),
            upstreams,
            reload: None,
            quota: std::sync::Arc::new(Ledger::at(None)),
            hop: None,
            lineage: None,
            clock: std::sync::Arc::new(crate::common::time::now_secs),
            own,
            told: std::sync::Mutex::default(),
        }
    }

    /// 装上换号（额度满了换到轮换里下一个号）。
    pub fn rotating_with(mut self, hop: rotate::Hop) -> Self {
        self.hop = Some(hop);
        self
    }

    /// 装上会话血缘（每一发换号之前先认「谁起的谁」）。
    pub fn tracing_lineage(mut self, store: std::sync::Arc<crate::lineage::LineageStore>) -> Self {
        self.lineage = Some(store);
        self
    }

    /// 判据换钟的那一口（产品不走：恒是真钟）。读者只有中转整趟的判据（`observe_retry_tests.rs`，测试档）。
    #[cfg(any(test, feature = "test-support"))]
    pub fn clocked(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// 此刻那张表 —— 上游选择取读锁**只在这一处**，只为克隆出指针，返回前就放了：
    /// `resolve` / `retry` 拿着这一份跑到 `act` 返回（连上游 · 写请求体都在里面），锁不跟着。
    fn table(&self) -> std::sync::Arc<RoutingTable> {
        std::sync::Arc::clone(&self.table.read().expect("lock"))
    }

    /// 换号那一侧要的这一发事实（按量号那几格现问表）；`rotate` ＝ 起会话那一刻没钉号（[`Self::recognized`] 一起交回）。
    fn rotate_ask<'a>(
        &self,
        key: &'a RouteKey,
        rotate: bool,
        ask: &Ask<'a>,
        row: &'a dyn Fn(&str) -> Option<table::KeyRow>,
    ) -> rotate::Turn<'a> {
        rotate::Turn {
            agent: key.seg1.as_str(),
            start: key.seg2.as_str(),
            rotate,
            sid: ask.label,
            body: ask.body,
            row,
            now: (self.clock)(),
        }
    }

    /// ★ 这一发许不许问换号（[`Destinations::resolve`] 与 [`Destinations::retry`] 同问这一处）：`/t/` 而进门范围只许直通
    /// （直通钥匙插在 Codex 的参数里，同机别的用户读得到）⇒ 只有这一发带的令牌就是账号库里这一家某个订阅号盘上那一把
    /// （[`rotate::Hop::holder`] 答 `Is`：它本来就拿着我们的一份凭据）才许；否则照起会话的号走那张决策表，下游的鉴权头原样上去，
    /// 本机号的凭据（订阅号令牌 · key 表那一行的 key · 号目录那一格的 key）一样都不代入。`/s/` · 全权进门照常问。
    /// `holds` ＝ 认号那一步已比过的「令牌是池子里一个号的」（[`Self::recognized`] 一起交回，令牌只比一次）。
    fn may_swap(mode: Mode, ask: &Ask<'_>, holds: bool) -> bool {
        mode != Mode::Passthrough || !ask.credentials.pass_key_only() || holds
    }

    /// 这个号在表里那一行：没有 ⇒ `None`；有 ⇒ 接不接得上（有 key，或这一行本来就不写鉴权头）· 是不是本地号（装表时记下的）。
    fn row_of(&self, agent: &str, account: &str) -> Option<table::KeyRow> {
        let t = self.table();
        t.lookup(agent, account).map(|r| table::KeyRow {
            reach: r.key().is_some() || auth_header_of(r.auth_style()).is_none(),
            local: t.local(agent, account),
        })
    }

    /// 答这一发的号是按量号 ⇒ 那一家把这一发译成的结局（[`crate::agents::outcome_of`]）；订阅号 · 那一家没声明 ⇒ 不知道
    /// （订阅号的被拒照额度读数那一路、401 照需登录那一路，不在这里记）。种类照换号那一边认（没装换号 ⇒ 照 key 表有没有这一行）。
    /// 这一发的方法与路径（`ask` 里中转交的）随回包一起交给那一家：扣没扣费只由它认。
    fn outcome_of_metered(
        &self,
        agent: &str,
        ask: &Ask<'_>,
        seen: &Heard<'_>,
        now: u64,
    ) -> crate::agents::Outcome {
        let row = |a: &str| self.row_of(agent, a);
        let metered = match &self.hop {
            Some(h) => h.metered_account(&row, agent, seen.tag),
            None => row(seen.tag).is_some(),
        };
        if !metered {
            return crate::agents::Outcome::Unknown;
        }
        let reply = crate::agents::Reply {
            method: ask.method,
            path: ask.path,
            status: seen.status,
            headers: seen.headers,
            body: seen.body,
        };
        crate::agents::route_named(agent)
            .and_then(crate::agents::outcome_of)
            .map_or(crate::agents::Outcome::Unknown, |f| f(&reply, now))
    }

    /// 额度账记到这一本（缺省是只在内存里的一本）。
    pub fn recording_to(mut self, quota: std::sync::Arc<Ledger>) -> Self {
        self.quota = quota;
        self
    }

    /// `D1 阻-2`：把「从哪儿重读那张表」接上。**只有 `run_with` 那条真路走它。**
    pub(crate) fn reloading_from(mut self, r: Reload) -> Self {
        self.reload = Some(r);
        self
    }

    /// 每条请求进来先问一次：那份凭据文件动过没有？动过就重读。
    ///
    /// ⚠ 它在 [`Accounts::resolve`] 的开头 ⇒ 落在中转**读完请求体之后**。
    /// 早一步晚一步只差「那一次 `stat` 发生在哪一刻」，**线上一个字节都不变**
    /// （`wire_golden` 那三条线的金标准逐字节钉着）。住这里的理由：热重载是**上游选择的私事**，
    /// 放进中转就等于中转认识「凭据文件」这个东西。
    ///
    /// # 为什么按 mtime 而不是「每次都读」
    ///
    /// 「每次都读」也对，但那是**每条请求一次磁盘读 + 一次 JSON 解析**；
    /// 按 mtime 只在**真的改过**之后付一次。
    /// ⚠ **它不是定时器**：没有任何线程自己醒来，读的是「这条请求进来的这一刻」的元数据。
    ///
    /// # 它买不到什么（照实写）
    ///
    /// 印记是 **(mtime, 字节数)** 两样，不是只有 mtime —— 因为 mtime 的粒度在某些文件系统上
    /// 是秒级，**同一秒内改两次**时它可能不动，而那一形的症状是「这一发还用旧表」
    /// 并且**会留下来**（文件不再变 ⇒ 永远不再重载），不是一次抖动。
    /// ⚠ 加上字节数**只是把那个窗口收窄，没有关掉它**：同一秒内改成**同样长**的另一份内容
    /// （比如把一把 key 换成等长的另一把）仍然看不见。**这一形我没量** —— 如实登记。
    fn refresh_if_changed(&self) {
        let Some(r) = self.reload.as_ref() else {
            return;
        };
        let now = r.now();
        if r.seen_is(&now) {
            return;
        }
        let mut loaded = creds::load(r.path());
        // ★★ `D2 阻-2`：**解析坏了就不换表。**
        //
        // `creds::load` 在「读不动 / 不是合法 JSON」时回的是 `accounts: 空 + problem: Some(_)`
        // ⇒ 照着装表就是**把整张表换成空**，而空表的行为是**全部 404**。
        // 用户那一侧看到的是「我明明配好了、刚才还能用，现在每一发都 404」——
        // 而成因是他刚才手编那份 JSON 少了一个逗号。
        // ⚠ 「一条都没配」与「读坏了」是两回事：前者 `problem` 是 `None`、accounts 空，
        //   那是一个**合法**状态（谁都不走中转），照换不误。
        if let Some(why) = loaded.problem.as_deref() {
            eprintln!("[apikey] 凭据文件读不成表，**保留上一张表不动**（不是换成空表）：{why}");
            // 印记也**不更新** —— 下次请求进来还会再试一次，人把文件改回来就自动恢复。
            return;
        }
        // 一行归哪一家 · 它的 key 照此刻的账号库认（号表现读一次）。
        let book = self.hop.as_ref().and_then(rotate::Hop::book_here);
        let home = self.hop.as_ref().and_then(|h| h.home.as_deref());
        let keys = keys_from_dirs(&mut loaded.accounts, book.as_ref(), home);
        let family = families(crate::agents::REGISTRY, book.as_ref());
        let (table, rejected, notes) = table::build(
            std::mem::take(&mut loaded.accounts),
            &self.upstreams.placer(&family),
        );
        // 重载也要**出声**：静默换掉一张表，与静默丢掉一行是同一族。
        // ⚠ `notes` 也要跟着走这一趟 —— 一次重载把某一行改成非默认行为
        //   （加了路径前缀 / 换了鉴权头形状）而**只有第一次启动才说**的话，
        //   那句话就成了「说过一次的历史」，而不是「现在盘上是这样」。
        creds::announce(
            &loaded,
            table.len(),
            &rejected,
            &notes,
            &mut std::io::stderr(),
        );
        *self.table.write().expect("lock") = std::sync::Arc::new(table);
        r.remember(now.first().copied().flatten(), keys);
    }
}

impl Destinations for Accounts {
    /// ★★★ ** 那张决策表的唯一实现。** 中转不许在别处再判一次。
    ///
    /// # 这里把两个不透明段读成业务名 —— 就这一处
    ///
    /// `seg1` = agent · `seg2` = 账号 ⇒ **两段一起**是表的索引键；
    /// `seg1` 另外还是「每 agent 一行的默认上游」那张表的键。
    ///
    /// # 表里有那一行时答什么
    ///
    /// 那一格**不在这里**，在 [`dispatch_auth`] —— 三种鉴权处置与
    /// 「为什么 `Substitute` 的 key 是 `Option`」整段写在它头上。**一个事实一个住址。**
    fn resolve(
        &self,
        mode: Mode,
        key: &RouteKey,
        ask: &Ask<'_>,
        act: &mut dyn FnMut(Destination<'_>),
    ) {
        // `D1 阻-2`：查表**之前**先看那份文件动过没有 —— 不然「界面上配完 key」要重启才生效，
        // 而不重启的症状是一个静默的 404（与「账号 id 打错」同形）。
        self.refresh_if_changed();
        // 会话血缘先认（换号那一问要读它：新会话默认跟随父会话）。
        if let Some(l) = &self.lineage {
            let origin = ask.origin.map(|o| crate::lineage::Origin {
                token: &o.token,
                parent: o.parent.as_deref(),
            });
            crate::lineage::relay_saw(l, &self.own, origin, ask.label, &key.seg1, (self.clock)());
        }
        // 上游是那条会话自己的（`ccm` 起会话时留在上游描述里的用户地址）⇒ 直通过去：下游的鉴权头原样（用户网关自己的），
        // 不查表、不问换号。只认 `/t/`：`/s/` 是「这一行的鉴权由表说了算」，那一路不改道。
        if mode == Mode::Passthrough {
            match ask
                .origin
                .and_then(|o| session_upstream::base_of(&self.own, &o.token))
            {
                Some(Ok(base)) => {
                    return act(Destination::Passthrough {
                        upstream: &base,
                        tag: OWN_UPSTREAM_TAG,
                    })
                }
                Some(Err(why)) => {
                    return act(Destination::Refuse {
                        status: NO_ROUTE,
                        reason: "own-upstream-unusable",
                        why,
                    })
                }
                None => {}
            }
        }
        // 表是克隆出来的一份指针，读锁在 `table()` 里就放了 ⇒ `act` 里连上游、写请求体都不按着它
        // （`resolve` 的契约另外禁止在 `act` 里做流式转发，见 `Destinations::resolve` 头注第 2 条硬约束）。
        // 换号那一问（可能要续令牌 ⇒ 有网络 IO）在取表**之前**做完，取表之后只照备好的去处交给中转。
        let (key, rotate, holds, pin) = &self.recognized(mode, key, ask);
        let row = |a: &str| self.row_of(&key.seg1, a);
        let go = match &self.hop {
            Some(h) if Self::may_swap(mode, ask, *holds) => {
                let turn = self.rotate_ask(key, *rotate, ask, &row);
                // 起会话那一刻点了号（按来处绑号的那一家）：首见这一下先钉在起会话那个号上，再问换号。
                if *pin {
                    h.pin_new(&turn, &self.own);
                }
                h.steer(&turn, &self.own).go()
            }
            _ => rotate::Go::Start,
        };
        let table = self.table();
        rotate::dispatch_go(&table, &self.upstreams, mode, key, &names_of(ask), go, act);
    }

    /// 名单只从适配层来（`agents::session_headers`，与默认上游同一张注册表）。
    fn stream_label_headers(&self) -> Vec<&'static str> {
        crate::agents::session_headers()
    }

    /// 上游连接空闲多久内还复用：[`UPSTREAM_IDLE_REUSE`]。
    fn upstream_idle_reuse(&self) -> std::time::Duration {
        UPSTREAM_IDLE_REUSE
    }

    /// 中转要带回的请求头：同上，只从适配层来（`agents::relay_headers`）。
    fn relay_headers(&self) -> Vec<&'static str> {
        crate::agents::relay_headers()
    }

    /// 下游鉴权头名单：各家换号头里放访问令牌那一格的头名（[`Upstreams::access_heads`]）—— 认号只比它。
    fn credential_headers(&self) -> Vec<&'static str> {
        self.upstreams.access_heads.clone()
    }

    /// 真 key 比对口：递来的那一串是不是这条 `/s/` 路由那个号那一行的 key（号目录里那一格，装表时取的）。
    /// 先照 [`Self::resolve`] 同一步看要不要重读（号目录换了 key ⇒ 认新的）；比对定长（`SecretKey::matches`），只回布尔。
    /// 表里没有那一行 · 那一行没 key ⇒ 不开。
    fn key_opens(&self, key: &RouteKey, presented: &str) -> bool {
        self.refresh_if_changed();
        self.table()
            .lookup(&key.seg1, &key.seg2)
            .and_then(table::Row::key)
            .is_some_and(|k| k.matches(presented))
    }

    /// 回包头 → 这一家的读法 → 额度账（记在答这一发的那个号名下：`tag` 就是那个号）。
    /// 回包被拒（读法同 `observe`）⇒ 问轮换要下一个号；要到了就按它备好的去处重发（先备料，再取表交给中转）。
    fn retry(
        &self,
        mode: Mode,
        key: &RouteKey,
        ask: &Ask<'_>,
        seen: &Heard<'_>,
        tried: &[&str],
        act: &mut dyn FnMut(Destination<'_>),
    ) {
        let Some(h) = self.hop.as_ref().filter(|_| seen.tag != OWN_UPSTREAM_TAG) else {
            return;
        };
        let Some(read) =
            crate::agents::route_named(&key.seg1).and_then(crate::agents::quota_read_of)
        else {
            return;
        };
        let now = (self.clock)();
        // 换不换由池子照事实定：被拒（额度读数那一路）· 这一家说确定用不了 · 暂时用不了 ⇒ 问池子重判；答了 · 不知道 ⇒ 不换。
        let reading = match read(seen.status, seen.headers, now) {
            Some(r) if r.refused => r,
            Some(_) => return,
            None => match self.outcome_of_metered(&key.seg1, ask, seen, now) {
                crate::agents::Outcome::Unusable(_) => quiet_refusal(None),
                crate::agents::Outcome::Paused { until } => quiet_refusal(Some(until)),
                crate::agents::Outcome::Answered { .. } | crate::agents::Outcome::Unknown => return,
            },
        };
        let tried: Vec<String> = tried.iter().map(|t| t.to_string()).collect();
        let (key, rotate, holds, _) = &self.recognized(mode, key, ask);
        if !Self::may_swap(mode, ask, *holds) {
            return;
        }
        let row = |a: &str| self.row_of(&key.seg1, a);
        let Some(go) = h.on_refused(
            &self.rotate_ask(key, *rotate, ask, &row),
            seen.tag,
            &reading,
            &tried,
            &self.own,
        ) else {
            return;
        };
        let table = self.table();
        rotate::dispatch_go(
            &table,
            &self.upstreams,
            mode,
            key,
            &names_of(ask),
            go.go(),
            act,
        );
    }

    fn observe(&self, _mode: Mode, key: &RouteKey, ask: &Ask<'_>, seen: &Heard<'_>) {
        if seen.tag == OWN_UPSTREAM_TAG {
            return;
        }
        let agent = key.seg1.as_str();
        if let Some(line) = auth_refusal_line(seen.tag, seen.status) {
            tracing::warn!("{line}");
        }
        // 上游的码原样交到事实那一口（记不记、记成什么只在 `Hop::heard`）。
        if let Some(h) = self.hop.as_ref() {
            h.heard(&self.own, agent, seen.tag, seen.status);
        }
        let Some(read) = crate::agents::route_named(agent).and_then(crate::agents::quota_read_of)
        else {
            return;
        };
        let now = (self.clock)();
        let retry_after = crate::agents::header(seen.headers, crate::agents::RETRY_AFTER);
        let reading = read(seen.status, seen.headers, now);
        // 429 而通用层没判成被拒（没有一窗用满、读数也没说被拒：短时限流）⇒ 不换号、不记账，但日志里要看得见它。
        if seen.status == crate::agents::TOO_MANY_REQUESTS
            && !reading.as_ref().is_some_and(|r| r.refused)
        {
            tracing::warn!("{}", throttle_line(seen.tag, seen.status, retry_after));
        }
        let sid = (!ask.label.is_empty()).then_some(ask.label);
        if let Some(reading) = reading {
            if reading.refused {
                tracing::warn!(
                    "{}",
                    refusal_line(seen.tag, seen.status, &reading, retry_after)
                );
            }
            ledger::record_seen(&self.quota, &self.own, sid, agent, seen.tag, reading, now);
            // 读得出额度的回包是上游答了这个号：上回说的确定用不了不再作数。
            ledger::record_settled(&self.quota, agent, seen.tag, None, sid);
            return;
        }
        // 额度读数说不出（按量号的回包没有额度头）⇒ 这一家把这一发译成结局，照它记这个号的事实（不认码）。
        use crate::agents::Outcome;
        match self.outcome_of_metered(agent, ask, seen, now) {
            Outcome::Unusable(why) => {
                ledger::record_settled(&self.quota, agent, seen.tag, Some(why), sid);
            }
            Outcome::Paused { until } => {
                ledger::record_seen(
                    &self.quota,
                    &self.own,
                    sid,
                    agent,
                    seen.tag,
                    quiet_refusal(Some(until)),
                    now,
                );
            }
            Outcome::Answered { charged } => {
                ledger::record_answered(&self.quota, agent, seen.tag, charged, sid);
                let refused = self
                    .quota
                    .entry(agent, seen.tag)
                    .is_some_and(|o| crate::accounts::quota::facts::refused_at(&o.reading, now));
                if refused {
                    let mut clear = quiet_refusal(None);
                    clear.refused = false;
                    ledger::record_seen(&self.quota, &self.own, sid, agent, seen.tag, clear, now);
                }
            }
            Outcome::Unknown => {}
        }
    }
}

/// 一份不带窗的读数：`until` 有 ⇒ 被拒到那一刻（暂时用不了记进额度账那一形）；没有 ⇒ 被拒、说不出几点（只交池子重判用）。
fn quiet_refusal(until: Option<u64>) -> crate::agents::QuotaReading {
    crate::agents::QuotaReading {
        status: None,
        refused: true,
        limiting: None,
        resets_at: until,
        windows: Vec::new(),
        overage: None,
    }
}

/// 上游是那条会话自己的（用户的地址）那个去处的标签。它不是任何一个号（号的 id 过段闸，带不了 `~`）⇒
/// `observe` 不记额度账（鉴权是用户网关的，回包头就算长得像额度头，也说不出是哪个号的额度 ⇒ 照实是看不到），
/// `retry` 不换号（换号要把我们的号的令牌发去默认上游，改了用户选的去处）。
const OWN_UPSTREAM_TAG: &str = "~own";

/// 中转上游那一跳还回来的连接空闲多久以内还拿去复用（过了就扔、新连）。
///
/// 探活只看得出对端已经发了 FIN / RST 的那几形；看不出的两形都随空闲时长变多：
/// 对端（或路上的代理）恰在探活之后才按它自己的空闲期限关；路上的 NAT 表项已过期却没发 RST（这一发写进黑洞，等满期限）。
/// 两形都落在请求已写出之后，那时照规矩不重发（`POST /v1/messages` 不幂等）⇒ 只能在取的时候不拿它。
/// 30 秒：短于常见上游与代理的空闲关闭期限（几十秒到十几分钟），又盖得住一轮里紧挨着的几发（agent 连着调工具）；
/// 隔得更久的那一发多付一次建连 ＋ TLS 握手。
#[expect(
    clippy::disallowed_methods,
    reason = "不是定时器：没有线程按它醒来，连接池在取连接那一下拿它比一下还回来的时刻"
)]
const UPSTREAM_IDLE_REUSE: std::time::Duration = std::time::Duration::from_secs(30);

/// 被拒那一发记进后端日志的一行：号名 · 状态码 · 代表窗 · `retry-after`。只用这几格 ⇒ 不带令牌、不带回包体。
/// 被拒由通用层判（`agents::judged`：要这一家的读法读出了额度）⇒ 「有没有限额头」恒为有，不印。
pub fn refusal_line(
    account: &str,
    status: u16,
    r: &crate::agents::QuotaReading,
    retry_after: Option<&str>,
) -> String {
    format!(
        "[quota] 被拒：号 {account} · 状态码 {status} · 代表窗 {} · retry-after {}",
        r.limiting.as_deref().unwrap_or("—"),
        retry_after.filter(|v| !v.is_empty()).unwrap_or("—"),
    )
}

/// 短时限流（429、没读成被拒）那一发记进后端日志的一行：号名 · 状态码 · `retry-after`。只用这几格 ⇒ 不带令牌、不带回包体。
fn throttle_line(account: &str, status: u16, retry_after: Option<&str>) -> String {
    format!(
        "[quota] 短时限流：号 {account} · 状态码 {status} · retry-after {}",
        retry_after.filter(|v| !v.is_empty()).unwrap_or("—"),
    )
}

/// 上游以令牌无效拒了这一发（401 / 403）⇒ 记进后端日志的一行：号名 · 状态码。别的状态码 ⇒ `None`。只用这两格 ⇒ 不带令牌、不带回包体。
pub(crate) fn auth_refusal_line(account: &str, status: u16) -> Option<String> {
    matches!(status, 401 | 403)
        .then(|| format!("[auth] 被拒：号 {account} · 状态码 {status} · 令牌不被上游认"))
}

/// 上游选择 `Refuse` 的码 —— **只有这一处**。
///
/// 照 HTTP 代理通行做法：路由不成立是**我们拒的**，一律 4xx（找不到路由 ⇒ 404，Envoy 的 `NR` 同形）；
/// 5xx 只留给上游那侧（中转的传输失败 502 / 504，住 `relay` 那一侧）。两格同码，靠原因头（`reason`）分开。
/// 钉「4xx 与 5xx 两组不相交、每个码一处常量」的判据住中转那边
/// （`server_tests::every_status_we_make_has_one_home_and_the_three_groups_are_disjoint`，它扫整个 crate 的生产段）。
///
/// `/s/` 表里没这一行（`§3.1` 第 2 行）· `/t/` 这个 agent 没登记默认上游（`§3.1` 第 4 行；`/t/` 不看表里那一行）。
const NO_ROUTE: &str = "404 Not Found";

/// 中转带回的那几个头里出现了哪些（头名）：默认上游按带没带某个头二选一时看它（[`UpstreamPick::ByHeader`]）。
fn names_of<'a>(ask: &Ask<'a>) -> Vec<&'a str> {
    ask.heads.iter().map(|&(k, _)| k).collect()
}

/// 那张决策表**本身**，从「谁持锁、什么时候重载」里剥出来。
///
/// ★ 剥出来只为一件事：判据要能**拿生产段这一份**去问，而不是自己再写一份同构的
/// 「这一行该不该换头」。[`Accounts::resolve`] 自己也只是「重载 → 取表 → 调它」
/// ⇒ **实现只有这一份**，没有第二本账。
pub fn decide(
    table: &RoutingTable,
    upstreams: &Upstreams,
    mode: Mode,
    key: &RouteKey,
    names: &[&str],
    act: &mut dyn FnMut(Destination<'_>),
) {
    // ★ 两个不透明段在这里、**只在这里**被读成业务名。
    let (agent, account) = (key.seg1.as_str(), key.seg2.as_str());
    match (mode, table.lookup(agent, account)) {
        // ── `/s/` 有行 ⇒ 鉴权由这一行说了算（三种处置见 `dispatch_auth`）─────
        (Mode::Substitute, Some(row)) => dispatch_auth(row, account, None, act),

        // ── `/s/` 无行 ⇒ **404**（`§3.1` 第 2 行，今天的行为，一字不改）──────────
        (Mode::Substitute, None) => {
            // ★★★ **路由表的正主**：路由键里那一段账号在表里查不到 ⇒ **404**。
            //
            //   ⚠⚠ 三条**不许**做的，逐条写死（最坏的失效形态就在这里）：
            //     · 不许回落到别的账号的 key —— 那是**拿 A 的 key 发 B 的请求**；
            //     · 不许回落到默认上游 —— 「配错了」与「没配」会变成同一个结果；
            //     · 不许在这里「顺手补一行」。
            //   这三条靠的是：本支**只答 `Refuse`**，而中转手里没有任何可以回落的值
            //   （每 agent 一行的默认上游住本层，中转一个上游字面量都没有，`table_guard` 那条两向相等断言钉着）。
            act(Destination::Refuse {
                status: NO_ROUTE,
                reason: "no-account-row",
                why: copy_core::copy_static!("beUpstream.decide.noRow"),
            });
        }

        // ── `/t/` ⇒ **不看表里那一行**：按 `seg1` 取该 agent 的默认上游；未登记 ⇒ **404**（我们拒的）────
        //   ⚠⚠ 有没有同名那一行都一样，刻意不走 [`dispatch_auth`]（那一行有 key 时它答代入），也不取那一行的上游：
        //   起会话那一刻有行的号不走 `/t/`（`endpoint` 第 ① 格改走 `/s/`），表却会热重载 —— 活会话那个号后来配上第三方
        //   `base_url`，取 `row.base()` 就把下游的订阅令牌发去了第三方；表里 id 是 `_` · `0` 的行也会截走没表态 · 账号 0 的会话。
        //   钉这一条的是 `wire_golden` ⑤（同一个 `acctA` 配着 key、上游是假上游，`/t/` 不去那里）与
        //   `table_tests::passthrough_ignores_a_row_of_the_same_name_and_goes_to_that_familys_own_upstream`。
        (Mode::Passthrough, _) => match upstreams.of(agent, names) {
            // 🔴 **要求：「按 `seg1` 取该 agent
            //   的默认上游；`seg1` 未登记 ⇒ `Refuse { "502", "这个 agent 没有登记上游" }`。
            //   **不许回落到某一个写死的常量**」。
            //
            // ① 登记过 ⇒ 发到**这一家自己那一行**，下游那份鉴权头逐字节原样上去
            //   （`/t/` 从来不代入）。⚠ 取的是 `upstreams.of(agent, …)`，**不是**某一个进程级的值 ——
            //   没有进程级的默认常量。
            Some(base) => act(Destination::Passthrough {
                upstream: base,
                tag: account,
            }),
            // ② 未登记 ⇒ 拒（我们拒的一律 4xx）。★ 这不是没做完，是照那条 🔴 做的 fail-closed：
            //   能选的只有「回落到某一家」（那条 🔴 明禁，后果逐字是「把 codex 的请求发给
            //   Anthropic」）与「拒」。选拒。
            None => act(Destination::Refuse {
                status: NO_ROUTE,
                reason: "agent-not-registered",
                why: copy_core::copy_static!("beUpstream.decide.agentNotRegistered"),
            }),
        },
    }
}

/// 表里**有这一行**时，这一发的鉴权处置是什么。
///
/// # 三种鉴权处置，以及为什么 `Substitute` 的 key 是 `Option`
///
/// 🔴 **这是与那段伪码的第二处形状差异，理由要认下来**：规格那个枚举有
/// **两**种鉴权处置（原样转发 / 代入一把），而**实际有三种**：
///
/// | 这一行 | 发给上游的字节 | 落到哪个变体 |
/// |---|---|---|
/// | 有 key，`style` 要写头 | 丢掉下游那几个 auth 头，写这一行自己的（按 `style`） | `Substitute { auth.write: [..] }` |
/// | 没 key，`style` 不是 `NoAuth` | 下游那份 auth 头**逐字节原样**上去（订阅登录那一档） | `Passthrough` |
/// | `style` 是 `NoAuth`（有没有 key 都一样） | **丢掉**下游那几个 auth 头，而且一个头都不写 | `Substitute { auth.write: [] }` |
///
/// 第三行是「本地部署那一格」（本机推理服务不校验凭据 ⇒ 把一把真 key
/// 发过去就是白送）。它**不是** `Passthrough`：`Passthrough` 逐字是「下游送来的 auth 头
/// 原样转发」。⇒ 两个变体装不下三种处置，而丢掉一种就是**行为变化**。
///
/// ⇒ 处置是把 `Substitute` 的含义写准：「**这一行的鉴权由表说了算**（先把下游那份剥掉）」，
/// [`AuthSwap::write`] 给空表示「剥掉之后什么都不写」。`Passthrough` 仍然逐字是「原样转发」。
/// 中转那边因此只有一句话：`drop_client_auth == 这是不是 Substitute`
/// —— `(key.is_some() && …) || style == NoAuth` 这个复合条件（只看前者的话 `NoAuth` 那一行
/// 会把客户端的真 key 原样送给一个声明了不校验凭据的本地端点）**只在这里判**，中转没有第二处可以判错。
fn dispatch_auth(row: &Row, tag: &str, body: Option<&[u8]>, act: &mut dyn FnMut(Destination<'_>)) {
    let style = row.auth_style();
    let clear = headers_to_clear();
    match (row.key(), auth_header_of(style)) {
        // ① 有 key，而这个形状**要写一个头** ⇒ 丢掉下游那几份，写这一行自己的。
        (Some(k), Some((name, prefix))) => {
            // ★★ **这是整个后端生产段里唯一一处把明文取出来的地方**。
            //    它就在「拼这一行要写的那个鉴权头值」这一句上。
            //    处数由 `creds_store_exits` 照 `INNER_FIELD_USERS` 的 `HandsOut` 钉着（三棵树恰好 1 处）；加第二处是**放宽**。
            //    ⚠ 为什么住这里：中转的类型面上不许出现 `creds-core` 的类型（`C2`）
            //      ⇒ 「把 `AuthStyle` 翻成 HTTP」与「把 key 拼成头值」**同属上游选择的判断**，
            //      中转只拿到一个 `(头名, 完整头值)` 照写。
            let value = header_value(prefix, k);
            act(Destination::Substitute {
                upstream: row.base(),
                auth: AuthSwap {
                    clear,
                    write: &[(name, value.as_str())],
                },
                body,
                tag,
            });
        }
        // ② 这个形状**不写任何头**（`AuthStyle::NoAuth`，「本地部署那一格」）
        //    ⇒ 仍然要丢掉下游那几份：把一把真 key 发给一个声明了不校验凭据的端点就是白送。
        //    ⚠ 两支合在一条臂上是**有意的**：有没有 key 在这一格不改变字节（都是「丢掉、不写」）。
        (_, None) => act(Destination::Substitute {
            upstream: row.base(),
            auth: AuthSwap { clear, write: &[] },
            body,
            tag,
        }),
        // ③ 没 key，而这个形状本来要写头 ⇒ 没东西可代入 ⇒ **原样转发**（订阅登录那一档）。
        (None, Some(_)) => act(Destination::Passthrough {
            upstream: row.base(),
            tag,
        }),
    }
}

/// 一种鉴权头形状 → `(头名, 值前缀)`；`None` = **不发鉴权头**。
///
/// # ★ 它是 `AuthStyle` → HTTP 的映射，住**上游选择**
///
/// `creds-core` 那一侧刻意不认识 HTTP ⇒ 头名与前缀不许写在那边；**这并不推出「所以该住中转」** ——
/// `creds-core` 与中转之间还有上游选择，而上游选择正是「认识账号、也认识这一行要什么鉴权形状」
/// 的那一层。它收 `AuthStyle`（一个 `creds-core` 的类型）⇒ 按 `C2` 它**不可能**住中转。
///
/// ⇒ 分工是三段而不是两段：`creds-core` 管**格式**（文件里那个词是什么）·
/// 本层管**翻译**（那个词对应哪个头、值前面加什么）· 中转管**照写**（它只看见一个串）。
///
/// ⚠ 穷尽 `match`：加一个成员**编译不过** —— 这一格是编译器买的，不是一条文本判据买的。
/// 鉴权头的值：前缀 ＋ 明文。★★ **整个后端生产段里唯一一处把明文取出来的地方**：
/// 按量号那一行的 key 与换号时订阅号的访问令牌都经这里拼成头值，交中转照写。
fn header_value(prefix: &str, k: &creds_core::SecretKey) -> String {
    format!("{prefix}{}", k.expose_for_auth_header())
}

pub(crate) fn auth_header_of(style: AuthStyle) -> Option<(&'static str, &'static str)> {
    match style {
        AuthStyle::Bearer => Some(("Authorization", "Bearer ")),
        AuthStyle::XApiKey => Some(("x-api-key", "")),
        AuthStyle::NoAuth => None,
    }
}

/// 换头前要整条丢掉的下游鉴权头名 —— **从 [`auth_header_of`] 现算**。
///
/// # 🔴 它为什么不是一份手写名单（这一条是硬的）
///
/// 手写一份名单、再靠一条判据与 [`auth_header_of`] 焊在一起的话，焊缝的两端**分居两层**
/// （集合在中转、映射在上游选择）—— 而缺焊的症状是**同名鉴权头出现两次，上游谁赢没有定义**。
/// ⇒ 不要焊缝：名单由映射**派生**，天然只有一个家（`D1`）。
///
/// # ⚠ 射程：它是**全集**，不是「这一趟要写的那一个」
///
/// 走的是 `AuthStyle::ALL`（`creds-core` 现算的那个闭集）⇒ 任何形状**可能**写出来的头名
/// 全在里面。所以配了 `x-api-key` 的那一行也会把客户端的 `Authorization` 丢掉 ——
/// **那是安全性质，不是顺手**。缩成「只丢要写的那一个」是行为变更。
/// 钉这一条的判据住 `creds_guard`（它自己独立地从 `AuthStyle::ALL` 派生一遍去比对）。
///
/// ⚠ 大小写：本表原样返回 [`auth_header_of`] 给的名字（有大写），比对一律
/// `eq_ignore_ascii_case`。派生出来的名单没有给人读的那张表，不用为「读的人以为它区分大小写」统一成小写。
fn headers_to_clear() -> &'static [&'static str] {
    static CLEAR: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    // 换号那一发另并上它要写的那几个头名（`rotate::dispatch_go` 那一处）。
    CLEAR.get_or_init(|| {
        AuthStyle::ALL
            .iter()
            .filter_map(|s| auth_header_of(*s))
            .map(|(name, _)| name)
            .collect()
    })
}

/// ★ key 表一行的 key 住哪（唯一一处）：路由段等于这一行 id 的那个号在账号库里 ⇒（它那一家的账号面, 它那一家存 key 的那份文件，
/// 账号 0 照那一家真读的那一份，`oauth::store::key_file`）；库里没有这个号 · 那一家没声明那一格 ⇒ `None`。
pub(crate) fn key_home(
    book: Option<&acct_core::AccountBook>,
    home: Option<&std::path::Path>,
    id: &str,
) -> Option<(crate::agents::AccountsFace, std::path::PathBuf)> {
    use crate::accounts::rotation::rules::decide;
    let reg = crate::agents::REGISTRY;
    let m = book?
        .accounts
        .iter()
        .find(|m| m.route_id().as_deref() == Some(id))?;
    let kind = crate::agents::kind_of_route_among(reg, decide::route_among(reg, m)?);
    let face = crate::agents::accounts_face_among(reg, kind)?;
    let dir = crate::accounts::oauth::store::account_dir(reg, kind, m, home)?;
    let file = crate::accounts::oauth::store::key_file(
        &dir,
        crate::accounts::oauth::store::base_of(m, home),
        &face,
    )?;
    Some((face, file))
}

/// ★ key 表每一行的 key 照号目录里那一家存 key 的那一格（认法在 `oauth::store::api_key_at`，住哪在 [`key_home`]）：
/// 库里没有这个号 · 那一家没声明 · 那一格空 ⇒ 这一行没 key。key 表里那一格不读（key 只住号目录，那一家自己登录写的与 ccm 建号写的是同一格）。
/// 答各行的 key 读自哪几份 ＋ 读之前那一刻的印记（热重载跟着它们，[`Reload`]）。
pub(crate) fn keys_from_dirs(
    entries: &mut [creds_core::store::AccountEntry],
    book: Option<&acct_core::AccountBook>,
    home: Option<&std::path::Path>,
) -> Vec<(std::path::PathBuf, policy::Imprint)> {
    let mut read = Vec::new();
    for e in entries.iter_mut() {
        e.key = None;
        let Some((face, file)) = key_home(book, home, &e.id) else {
            continue;
        };
        // 先记印记再读：读完到记之间那一次改动不会被当成「已经读过」。
        let stamp = policy::stamp_of(&file);
        e.key = crate::accounts::oauth::store::api_key_at(&file, &face);
        read.push((file, stamp));
    }
    // 账号库那份清单也跟着：后加的号 · 号目录改了，下一发照新的认（各号的 key 文件随下一次装表进这一份名单）。
    if let Some(home) = home {
        let manifest = crate::platform::paths::home_join(home, relay_route_core::ACCOUNTS_DIR_REL)
            .join(relay_route_core::ACCOUNTS_MANIFEST_NAME);
        let stamp = policy::stamp_of(&manifest);
        read.push((manifest, stamp));
    }
    read
}

/// 读一次凭据并**把该说的话说出去**，返回装好的表 ＋ 那份文件的路径与印记 ＋ 各行的 key 读自哪几份（推不出路径 ⇒ `None`、空表）。
///
/// ★ 它为什么被抽成一个有名字的函数（同 `listen::resolve_port` / `run_reading` 那两次的理由）：
/// `run_with` 的尾巴是**永不返回**的 `serve()` ⇒ 长在里面的东西没有任何判据够得着。
/// 抽出来之后，「只放一份文件、一次界面都不开」与「过宽出声」两条判据
/// 打的都是**生产段真正跑的那一份**，不是一个同构的副本。
pub(crate) fn load_credentials(
    get: &dyn Fn(&str) -> Option<String>,
    upstreams: &Upstreams,
    book: Option<&acct_core::AccountBook>,
    out: &mut dyn Write,
) -> (RoutingTable, Option<CredsSource>) {
    let family = families(crate::agents::REGISTRY, book);
    let place = upstreams.placer(&family);
    let path = match creds::resolve_path(get) {
        Ok(p) => p,
        Err(why) => {
            creds::announce_unresolved(&why, out);
            let (table, _, _) = table::build(Vec::new(), &place);
            return (table, None);
        }
    };
    // `D1 阻-2`：把**这一刻**那份文件的 mtime 一起记下来 —— 重载靠它判「动过没有」。
    // ⚠ 顺序：**先 stat 再读**。反过来的话，「读完到 stat 之间那次写」会被记成「已经读过了」，
    //   那一次修改就永远不会被重载看见（一个会留下来的错，不是一次抖动）。
    let stamp = policy::stamp_of(&path);
    let mut loaded = creds::load(&path);
    let home = crate::platform::paths::home_dir_from(&|k| get(k).map(Into::into));
    let keys = keys_from_dirs(&mut loaded.accounts, book, home.as_deref());
    // ★ 装表这一步**在出声之前**：`announce` 要印的「有几行进得了表」
    //   与「哪几行进不去、为什么」都是它算出来的。
    //   ⚠ `take` 是因为 `AccountEntry` 里装着 `SecretKey`，而那个类型**刻意不给 `Clone`**
    //     （少一条能复制明文的路就少一个出口）⇒ 只能把所有权交出去。
    let (table, rejected, notes) = table::build(std::mem::take(&mut loaded.accounts), &place);
    creds::announce(&loaded, table.len(), &rejected, &notes, out);
    (table, Some((path, stamp, keys)))
}

/// 那张表从哪儿重读：key 表的路径 · 读之前它的印记 · 各行的 key 读自哪几份与它们的印记（[`Reload::new`] 收的那三样）。
pub(crate) type CredsSource = (
    std::path::PathBuf,
    policy::Imprint,
    Vec<(std::path::PathBuf, policy::Imprint)>,
);
