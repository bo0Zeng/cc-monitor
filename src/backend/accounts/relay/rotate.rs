//! 上游选择里「这个会话这一发该走哪个号」那一问：问轮换（钉在哪 · 满了换谁），拿那个号的令牌与身份，备好这一发的去处。
//!
//! - 判换不换、换谁归策略（[`crate::accounts::rotation::rules::decide::turn`] 叫它）；只在节点上判、结论缓存到下一个节点（[`super::turn`]）。
//!   这里只备料（令牌 · 身份 · 改写后的请求体）。
//! - 起会话的号照今天走（[`Go::Start`]，那张决策表一个字节不变）；只有换到**别的号**时才由这里备料：
//!   订阅号 ⇒ 鉴权头换成那个号的访问令牌（账号域 `oauth` 给，快过期就续），请求体里账号身份那一格一起换；
//!   按量号 ⇒ 照它在 key 表里那一行，身份格换成空串。
//! - 账号库（哪些号 · 配置目录 · 是不是按量号）由宿主读好交进来（[`BookAt`]）：上游选择不认识账号库管理。
//! - 令牌只在备料时拿到、包在秘密类型里；拿不到只记原因码，那一句不带令牌。

use super::table::{KeyRow, RoutingTable};
use crate::accounts::oauth::{self, TokenEndpoint};
use crate::accounts::quota::facts::Kind;
use crate::accounts::quota::ledger::Ledger;
use crate::accounts::quota::show::{self, LoginState};
use crate::accounts::rotation::rules::decide;
use crate::accounts::rotation::RotationStore;
use crate::agents::{Adapter, CredCell, IdentityCell, LoginFace, SwapHead};
use crate::platform::fs::{Own, Ro};
use acct_core::{AccountBook, ManifestAccount};
use backend_relay::{AuthSwap, Destination, Mode, RouteKey};
use creds_core::SecretKey;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// 号的路由段 · 配置目录都照那一行现算（`route_id` · `config_dir`），这里不另存一张表；是不是按量号 · 目录 key 号照 `oauth::store::kind_of`。
pub type BookAt = Arc<dyn Fn(&Path) -> Option<AccountBook> + Send + Sync>;

/// 备好的这一发去处（自有值：令牌与改写后的请求体跨出判定、在上游选择的锁里交给中转）。
pub(crate) enum Go {
    /// 照起会话那个号走（那张决策表）。
    Start,
    /// 订阅号 · 目录 key 号：照那一家的换号头（[`crate::agents::SwapHead`]）写上那个号的几个头；`strip` 是只剥不写的头名
    /// （目录 key 号那一发：那一家的换号头去掉要写的那一个，`key_go`），上游照剥完的头名挑；`body` 是身份格换好的整份请求体（`None` ＝ 请求体里没有那一格，原样发）。
    Sub {
        account: String,
        heads: Vec<(&'static str, HeadValue)>,
        strip: Vec<&'static str>,
        body: Option<Vec<u8>>,
    },
    /// 按量号：照它在 key 表里那一行。
    Api {
        account: String,
        body: Option<Vec<u8>>,
    },
    /// 硬上限卡住：这一发不发上游，回这一家的「用满」回包。
    Hold { reply: crate::agents::LimitReply },
}

/// 换号头的一个值：令牌那一格到交中转那一刻才拼成明文（[`super::header_value`]）；凭据文件里点名的那一格原样。
pub(crate) enum HeadValue {
    Token {
        prefix: &'static str,
        token: SecretKey,
    },
    Plain(String),
}

/// ★ 订阅号那一发照那一家的换号头备料（唯一一处，不认哪一家）：`swap` 空 ⇒ 换号不成立、照起会话那个号走（[`Go::Start`]，
/// 不登录、不续令牌）；否则 `login` 交（访问令牌, 身份格换好的请求体），每个头照它的 [`CredCell`] 取值 ——
/// 访问令牌 ⇒ 令牌（带前缀）；凭据文件里点名的一格 ⇒ `field(那一格)`（带前缀），取不到 ⇒ 要登录。
pub(crate) fn swap_go(
    account: &str,
    swap: &[SwapHead],
    login: &mut dyn FnMut() -> Result<(SecretKey, Option<Vec<u8>>), Unready>,
    field: &dyn Fn(&str) -> Option<String>,
) -> Result<Go, Unready> {
    if swap.is_empty() {
        return Ok(Go::Start);
    }
    let (token, body) = login()?;
    let heads = swap
        .iter()
        .map(|h| {
            let v = match h.cell {
                CredCell::Access => HeadValue::Token {
                    prefix: h.prefix,
                    token: token.clone(),
                },
                CredCell::Field(f) => HeadValue::Plain(format!("{}{}", h.prefix, field(f)?)),
            };
            Some((h.name, v))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(Unready::NeedsLogin)?;
    Ok(Go::Sub {
        account: account.to_string(),
        heads,
        strip: Vec::new(),
        body,
    })
}

/// ★ 目录 key 号那一发（唯一一处，不认哪一家）：照那一家「key 怎么存」那张表里发上游的那个头（`head`：头名, 值前缀）写这把 key，
/// 那一家的换号头都只剥不写（换号前带来的是别的号的令牌；Claude Code 的 key 走 `x-api-key`，订阅令牌那个 `Authorization` 要剥掉）；
/// 那一家没有换号头 ⇒ 换号不成立、照起会话那个号走（同 [`swap_go`]）。
pub(crate) fn key_go(
    account: &str,
    head: (&'static str, &'static str),
    swap: &[SwapHead],
    key: &SecretKey,
    body: Option<Vec<u8>>,
) -> Go {
    if swap.is_empty() {
        return Go::Start;
    }
    let (name, prefix) = head;
    Go::Sub {
        account: account.to_string(),
        heads: vec![(
            name,
            HeadValue::Token {
                prefix,
                token: key.clone(),
            },
        )],
        strip: swap
            .iter()
            .map(|h| h.name)
            .filter(|n| !n.eq_ignore_ascii_case(name))
            .collect(),
        body,
    }
}

/// 为什么一个号接不上（备料那一下）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unready {
    /// 拿不到这个号能用的登录（没登录 · 续期失败 · 读不出账号身份）。
    NeedsLogin,
    /// 按量号在这台的 key 表里没有 key。
    NeedsKey,
    /// 这一发的请求体里账号身份那一格认不准，换不了。
    UnsureBody,
    /// 那一家声明账号 0 不续不写，这个账号 0 的令牌又快过期 / 过期了（[`oauth::unrenewed_base`]）：不是要重新登录。
    BaseUntouched,
}

/// 一发请求在上游选择这一侧的事实（判的时候要的；按量号那几格由调用方从 key 表答）。
pub(crate) struct Turn<'a> {
    pub(crate) agent: &'a str,
    /// 起会话的号（路由第 2 段）。
    pub(crate) start: &'a str,
    /// 起会话那一刻没钉号（[`super::session_upstream::Bound::rotate`]）：假 ⇒ 账本头一回记这条会话时记成不轮换。
    pub(crate) rotate: bool,
    /// 会话 id（流标签）。
    pub(crate) sid: &'a str,
    pub(crate) body: &'a [u8],
    /// 这个号在这台 key 表里那一行：没有 ⇒ `None`；有 ⇒ 接不接得上。
    pub(crate) row: &'a dyn Fn(&str) -> Option<KeyRow>,
    pub(crate) now: u64,
}

/// 这台此刻活着的会话（sid 集合）。判活住 history，由宿主递进来（生产那一份见 `faces::accounts::rotation::rotation_face`）。
pub(crate) type Live = Arc<dyn Fn() -> std::collections::BTreeSet<String> + Send + Sync>;

/// 需手动的铃：会话外那几项可能变了（续令牌没成 ⇒「需重新登录」可能进了清单）。铃住 history，由宿主递进来。
pub(crate) type Ring = Arc<dyn Fn() + Send + Sync>;

/// 这一条是不是这台此刻活着的一次性会话（`-p`）。判活住 history，由宿主递进来。
pub(crate) type Once = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// 宿主递进来的 history 那几口（上游选择不认识 history）：这台活着的会话 · 一次性会话 · 需手动的铃。
#[derive(Clone)]
pub struct HistoryPorts {
    pub live: Live,
    pub once: Once,
    pub ring: Ring,
}

/// 请求体里的账号身份对着路由写明的那个号（[`Hop::speaks_for`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speaks {
    /// 就是它的。
    Yes,
    /// 不是它的。
    No,
    /// 它盘上的身份读不到（没登录 · 文件不在）：说不出是不是它。
    Blank,
    /// 无从比（请求体里没有身份这一格 · 那一家没有登录面 · 没建账号库 · 它不是账号库里这一家的订阅号：
    /// 按量号的鉴权是 key，身份那一格说明不了用的是谁的额度）。
    Mute,
}

/// 下游那一发带的访问令牌对着账号库里的号（[`Hop::holder`]）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Holder {
    /// 令牌是这个号的（对上的不止一个而路由号在里面 ⇒ 路由号）。
    Is(String),
    /// 带了令牌，说得出不是路由号的、又认不出是谁的（谁都对不上 · 对上的不止一个且不含路由号）。
    Nobody,
    /// 说不出：没带令牌 · 那一家没有登录面或换号头里没有访问令牌那一格 · 没建账号库 · 路由号是按量号（鉴权是 key）·
    /// 谁都对不上而路由号盘上的令牌读不到。
    Unsaid,
}

/// 头值去掉前缀（前缀比对不分大小写；空前缀 ⇒ 原值）。前缀对不上 ⇒ `None`。
fn after_prefix<'v>(value: &'v str, prefix: &str) -> Option<&'v str> {
    let head = value.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &value[prefix.len()..])
}

/// 读身份的缓存：`.claude.json` 可能很大，按那份文件的戳缓存（文件动了再读）。
type IdentityCache = Mutex<BTreeMap<PathBuf, (Option<(std::time::SystemTime, u64)>, String)>>;

/// 一个数据目录那一份：轮换账本 · 额度账 · 池子调度 · 身份缓存（各自带着按文件戳的缓存与「上一判还作数」）。
#[derive(Clone)]
struct HopShared {
    store: Arc<RotationStore>,
    quota: Arc<Ledger>,
    pools: Arc<crate::accounts::rotation::schedule::Pools>,
    identities: Arc<IdentityCache>,
}

impl HopShared {
    /// 新造一份（池子订那一本额度账的节点）。
    fn fresh(store: Arc<RotationStore>, quota: Arc<Ledger>) -> Self {
        Self {
            pools: Arc::new(crate::accounts::rotation::schedule::Pools::new(
                store.clone(),
                quota.nodes(),
            )),
            store,
            quota,
            identities: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// 数据目录 `data` 那一份：一个进程里同一个目录只造一次，之后（帧面每条命令 · 中转）都拿它，缓存跨命令留着、
    /// 照旧只在源变了时重读重判。推不出数据目录（`None`，两份都不落盘）⇒ 每次新造。
    fn at(data: Option<&Path>) -> Self {
        let make = |d: Option<&Path>| {
            Self::fresh(
                Arc::new(RotationStore::at(
                    d.map(crate::accounts::rotation::path_under),
                )),
                Arc::new(Ledger::at(
                    d.map(crate::accounts::quota::ledger::path_under),
                )),
            )
        };
        let Some(d) = data else {
            return make(None);
        };
        static HERE: std::sync::OnceLock<Mutex<BTreeMap<PathBuf, HopShared>>> =
            std::sync::OnceLock::new();
        let mut kept = HERE
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        kept.entry(d.to_path_buf())
            .or_insert_with(|| make(Some(d)))
            .clone()
    }
}

/// 换号要的几样：轮换的账本 · 额度账 · 家目录 · 账号库 · 令牌端点（缺省用那一家登记的）。
pub struct Hop {
    pub store: Arc<RotationStore>,
    pub quota: Arc<Ledger>,
    pub(crate) home: Option<PathBuf>,
    pub book: BookAt,
    pub(crate) token: Option<TokenEndpoint>,
    /// 这台此刻活着的会话。
    pub live: Live,
    /// 这一条是不是一次性会话。
    pub(crate) once: Once,
    /// 需手动的铃。
    ring: Ring,
    identities: Arc<IdentityCache>,
    /// 这台的池子调度：中转只问它要号（[`super::turn`]）。公开只为帧面那一侧的判据认得出「同一个数据目录拿的是同一份」。
    pub pools: Arc<crate::accounts::rotation::schedule::Pools>,
    /// 认哪几家（生产那一份 ＝ [`crate::agents::REGISTRY`]；判据经 [`Self::among`] 喂合成的）。
    registry: &'static [Adapter],
    /// 开窗那一口：一判交的 `warm` 交给它（生产那一份 ＝ [`crate::accounts::quota::warm::kick`]，[`Self::here`] 装；
    /// [`Self::new`] 装的是一句都不发的那一份，判据要看交了什么就换成记账的）。
    pub(crate) warm: WarmPort,
}

/// 开窗那一口：（哪一家的路由名, 要开窗的号, 落点, 此刻）。
pub(crate) type WarmPort =
    Arc<dyn Fn(&str, &[String], &crate::platform::fs::Own, u64) + Send + Sync>;

impl Hop {
    /// `token`：续令牌发到哪（`None` ＝ 那一家登记的端点；判据一律给一个本机的假端点）。
    pub fn new(
        store: Arc<RotationStore>,
        quota: Arc<Ledger>,
        home: Option<PathBuf>,
        book: BookAt,
        history: HistoryPorts,
        token: Option<TokenEndpoint>,
    ) -> Self {
        Self::of(HopShared::fresh(store, quota), home, book, history, token)
    }

    /// 照一份账本 · 额度账 · 池子 · 身份缓存装（[`Self::new`] 新造的那一份，或 [`Self::here`] 这个进程那一份）。
    fn of(
        kept: HopShared,
        home: Option<PathBuf>,
        book: BookAt,
        history: HistoryPorts,
        token: Option<TokenEndpoint>,
    ) -> Self {
        Self {
            pools: kept.pools,
            store: kept.store,
            quota: kept.quota,
            home,
            book,
            token,
            live: history.live,
            once: history.once,
            ring: history.ring,
            identities: kept.identities,
            registry: crate::agents::REGISTRY,
            warm: Arc::new(|_: &str, _: &[String], _: &crate::platform::fs::Own, _: u64| {}),
        }
    }

    /// 中转头一回看见这条会话、起会话那一刻点了号（按来处绑号的那一家，上游描述里记着钉）⇒ 照起会话那个号（`a.start`）记下、钉住
    /// （[`crate::accounts::rotation::rules::book::Book::pin`]）；账本里已有这一条 ⇒ 不动（只钉首见那一下）。写不成只出声（照常问换号）。
    pub(crate) fn pin_new(&self, a: &Turn<'_>, own: &crate::platform::fs::Own) {
        if a.sid.is_empty() || self.store.shared().sessions.contains_key(a.sid) {
            return;
        }
        let r = crate::accounts::rotation::relay_change(&self.store, own, |b| {
            if !b.sessions.contains_key(a.sid) {
                b.drop_stale(a.now);
                b.pin(a.sid, a.agent, a.start, a.now);
            }
        });
        if let Err(e) = r {
            tracing::warn!("[rotate] 首见时钉不上 {}：{}", a.sid, e.logged());
        }
    }

    /// 换一张注册表认家（判据喂替身家用；生产那一份恒是 [`crate::agents::REGISTRY`]）。
    pub fn among(mut self, registry: &'static [Adapter]) -> Self {
        self.registry = registry;
        self
    }

    /// 路由名 `agent` 那一家的默认上游（照 [`Self::among`] 那张注册表；认不出 ⇒ `None`）。按路由名取的那几格都从它取。
    pub(super) fn upstream(&self, agent: &str) -> Option<&'static crate::agents::DefaultUpstream> {
        self.registry
            .iter()
            .filter_map(|a| a.upstream.as_ref())
            .find(|u| u.route_id == agent)
    }

    /// 那一家的订阅号登录格式：照路由名找到那一家（[`Self::among`] 那张注册表），只经它的账号面取（`AccountsFace.login`）；
    /// 没有账号面 · 没声明登录 ⇒ `None`，这一家换不了号。
    pub(super) fn login_face(&self, agent: &str) -> Option<LoginFace> {
        self.registry
            .iter()
            .find(|a| a.upstream.as_ref().is_some_and(|u| u.route_id == agent))
            .and_then(|a| a.accounts)
            .and_then(|f| f.login)
    }

    /// 那一家换号时写的那几个头（没登记 ⇒ 空：换号不成立）。
    fn swap_heads(&self, agent: &str) -> &'static [SwapHead] {
        self.upstream(agent).map_or(&[], |u| u.swap_heads)
    }

    /// 那一家的窗口名 → 语义位。
    pub(super) fn slot(&self, agent: &str) -> impl Fn(&str) -> Option<&'static str> {
        let f = self.upstream(agent).and_then(|u| u.window_slot);
        move |w: &str| f.and_then(|f| f(w))
    }

    /// 那一家的窗口名 → 窗口键（同额度行那一个：`5h` · `7d:<档>` · `30d` …）。
    fn window_key(&self, agent: &str) -> impl Fn(&str) -> Option<String> {
        let f = self.upstream(agent).and_then(|u| u.window_key);
        move |w: &str| f.and_then(|f| f(w))
    }

    /// 那一家的号什么时候由我方续（`base` ⇒ 账号 0）：续期条件照这张注册表里那一家的账号面。
    fn when(&self, agent: &str, base: bool) -> oauth::When {
        let kind = crate::agents::kind_of_route_among(self.registry, agent);
        oauth::When {
            renew: crate::agents::renew_among(self.registry, kind),
            ..oauth::When::here(kind, base)
        }
    }

    /// 号表里一个号走哪个路由名（[`decide::route_among`]，照这张注册表）。
    fn route(&self, m: &ManifestAccount) -> Option<&'static str> {
        decide::route_among(self.registry, m)
    }

    /// 号表里路由名 `agent` 那一家号名 `id` 的那一条（[`decide::in_route_among`]，照这张注册表）。
    fn in_route<'a>(
        &self,
        lib: &'a AccountBook,
        agent: &str,
        id: &str,
    ) -> Option<&'a ManifestAccount> {
        decide::in_route_among(self.registry, lib, agent, id)
    }

    /// 目录 key 号的那把 key（认法只在 `oauth::store::api_key_at`，住哪照 `oauth::store::key_file`，照这张注册表里那一家的账号面）；不是 ⇒ `None`。
    fn dir_key(&self, agent: &str, lib: &AccountBook, account: &str) -> Option<SecretKey> {
        let kind = crate::agents::kind_of_route_among(self.registry, agent);
        let face = crate::agents::accounts_face_among(self.registry, kind)?;
        let (dir, base) = self.dir_of(agent, lib, account)?;
        // 账号 0 照那一家真读的那一份（Claude Code：`$HOME/.claude.json`）。
        let file = oauth::store::key_file(&dir, base.as_deref(), &face)?;
        oauth::store::api_key_at(&file, &face)
    }

    /// 那一家拿 key 发上游的那个头（账号面「key 怎么存」那一格的 `head`）；没有 key 号这一形 ⇒ `None`。
    fn key_head(&self, agent: &str) -> Option<(&'static str, &'static str)> {
        let kind = crate::agents::kind_of_route_among(self.registry, agent);
        crate::agents::accounts_face_among(self.registry, kind)?
            .api_key
            .map(|k| k.head)
    }

    /// 号的种类那一问（[`oauth::store::kind_of`]，家照这一份装配的家）；`in_table` ＝ 这台 key 表里有它那一行。
    fn kind_said(
        &self,
        agent: &str,
        m: &ManifestAccount,
        in_table: bool,
    ) -> oauth::store::KindSaid {
        let kind = crate::agents::kind_of_route_among(self.registry, agent);
        oauth::store::kind_of(self.registry, kind, m, self.home.as_deref(), in_table)
    }

    /// 不看 key 表也说得出是按量号：账号库说它是 · 它是目录 key 号（[`oauth::store::kind_of`]，不解出 key）。
    fn keyed(&self, agent: &str, lib: &AccountBook, account: &str) -> bool {
        self.in_route(lib, agent, account)
            .is_some_and(|m| self.kind_said(agent, m, false).key)
    }

    /// 这个号是不是按量号（照 [`Self::kind_with`]）：上游说的确定用不了 · 暂时用不了只记在按量号上（订阅号照额度读数与需登录那两路）。
    pub(crate) fn metered_account(
        &self,
        row: &dyn Fn(&str) -> Option<KeyRow>,
        agent: &str,
        account: &str,
    ) -> bool {
        let lib = self.book();
        self.kind_with(row, agent, &lib, account) == Kind::Api
    }

    /// 号的种类：key 表里有行、或账号库说它是按量号、或它是目录 key 号 ⇒ 按量号；其余是订阅号。
    fn kind_with(
        &self,
        row: &dyn Fn(&str) -> Option<KeyRow>,
        agent: &str,
        lib: &AccountBook,
        account: &str,
    ) -> Kind {
        let in_table = row(account).is_some();
        let key = match self.in_route(lib, agent, account) {
            Some(m) => self.kind_said(agent, m, in_table).key,
            None => in_table,
        };
        if key {
            Kind::Api
        } else {
            Kind::Sub
        }
    }

    /// ★ 生产那一份装配（唯一一处：中转那一路 · 帧面那一份都调它）：轮换账本与额度账住数据目录 `data`
    /// （`rotation::path_under` · `ledger::path_under`；推不出 ⇒ `None`，两份都不落盘）·
    /// 家目录 · 号表怎么读 · history 那两口都由宿主给；令牌端点用那一家登记的。
    /// 账本 · 额度账 · 池子 · 身份缓存是这个进程里那个数据目录那一份（[`HopShared::at`]）：再装一次拿的还是它。
    pub fn here(
        data: Option<&Path>,
        home: Option<PathBuf>,
        book: BookAt,
        history: HistoryPorts,
    ) -> Self {
        // 盘上记着要重新登录的号并进进程里那一本（后端重启不忘）。
        if let Some(d) = data {
            oauth::missed::load(&oauth::missed::path_under(d));
        }
        Self {
            warm: Arc::new(crate::accounts::quota::warm::kick),
            ..Self::of(HopShared::at(data), home, book, history, None)
        }
    }

    /// ★ 只问「哪几个号要重新登录」（[`Self::needs_relogin`]）的那一份装配：不读额度账与轮换账本、不接 history，
    /// 只并进数据目录 `data` 底下记着的需登录（同 [`Self::here`]）。账号清单成品 · 到点重读记为什么经它问。
    pub fn for_relogin(data: Option<&Path>, home: Option<PathBuf>, book: BookAt) -> Self {
        if let Some(d) = data {
            oauth::missed::load(&oauth::missed::path_under(d));
        }
        Self::new(
            Arc::new(RotationStore::at(None)),
            Arc::new(Ledger::at(None)),
            home,
            book,
            HistoryPorts {
                live: Arc::new(std::collections::BTreeSet::new),
                once: Arc::new(|_: &str| false),
                ring: Arc::new(|| {}),
            },
            None,
        )
    }

    /// 这台的号表；没建账号库 / 读不懂 / 没有家目录 ⇒ `None`（只能用起会话那个号）。
    pub(crate) fn book_here(&self) -> Option<AccountBook> {
        self.home.as_deref().and_then(|h| (self.book)(h))
    }

    /// [`Self::book_here`]，没有就是空表（列事实、拼一个号的样子用；判换不换先看 `book_here`）。
    pub fn book(&self) -> AccountBook {
        self.book_here().unwrap_or_default()
    }

    /// 轮换里的号：号表里每个号的路由段，照表里的先后；路由段推不出来的那一行不算。
    /// 账号 0（不设配置目录的那一份 `~/.claude`，账号库写清单时合成那一条）不算：它不经选号（`acct_core::account_selectable`），
    /// 往往与库里某个号是同一份订阅；会话恰好起在它上面时，开会话的号那一条由调用方另拼（[`Self::fact_one`]）。
    /// 每个号带着它是哪一家的号（[`Self::family`]；说不出是哪一家的那一行不算）：号按（家, 号名）认。
    fn ids<'a>(
        &'a self,
        lib: &'a AccountBook,
    ) -> impl Iterator<Item = (&'static str, String)> + 'a {
        lib.accounts
            .iter()
            .filter_map(|m| Some((self.route(m)?, m.route_id()?)))
            .filter(|(_, id)| id != acct_core::BARE_ACCOUNT)
    }

    /// 轮换里的号名（[`Self::ids`]，几家同名的只列一次）：新策略的号列表 · 清掉库里没有的号都照它。
    pub fn roster(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, id) in self.ids(&self.book()) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// 新建策略的号列表：[`Self::roster`] 去掉按量号（没有额度窗口，轮换不自己碰它）。`rows`（路由名, 号）＝ 这台 key 表里那一行。
    pub fn roster_auto(&self, rows: &dyn Fn(&str, &str) -> Option<KeyRow>) -> Vec<String> {
        let lib = self.book();
        let mut out: Vec<String> = Vec::new();
        for (agent, id) in self.ids(&lib) {
            let metered = self.kind_with(&|a| rows(agent, a), agent, &lib, &id) == Kind::Api;
            if !metered && !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// 这一发起会话的号是按量号 ⇒ 这一发当不轮换问池子（轮换不自己碰没有额度窗口的号）。
    pub(crate) fn metered(&self, a: &Turn<'_>, lib: &AccountBook) -> bool {
        self.kind_with(a.row, a.agent, lib, a.start) == Kind::Api
    }

    /// 号表里不是 `agent` 那一家的号（照号的先后），各照自己那一家拼成判看的那一份。交给判的那一排接在本家的号后面，
    /// 只为让一判认出策略选了别家的号（`decide::turn`）；判 · 顺序 · 推演都只看本家的号。key 表那一行只认会话那一家，别家的号不问它。
    pub fn elsewhere(&self, agent: &str, now: u64) -> Vec<crate::accounts::rotation::rules::Acct> {
        let lib = self.book();
        let tz = crate::common::time::Tz::default();
        self.ids(&lib)
            .filter(|(a, _)| *a != agent)
            .map(|(a, id)| {
                crate::accounts::rotation::rules::Acct::of_fact(
                    a,
                    &self.fact_one(a, &lib, &id, &|_| None, now, &tz),
                )
            })
            .collect()
    }

    fn endpoint(&self, face: &LoginFace) -> Option<TokenEndpoint> {
        match &self.token {
            Some(t) => Some(TokenEndpoint {
                base: t.base.clone(),
                rest: t.rest.clone(),
                deadline: t.deadline,
            }),
            None => TokenEndpoint::of(face, oauth::TOKEN_DEADLINE),
        }
    }

    /// 号 → （配置目录, 账号 0 时的家目录）；号目录只照 [`oauth::store::account_dir`]（账号 0 ⇒ 那一家的共享根照家推）。
    fn dir_of(
        &self,
        agent: &str,
        lib: &AccountBook,
        id: &str,
    ) -> Option<(PathBuf, Option<PathBuf>)> {
        let home = self.home.as_deref()?;
        // 起会话时没说是哪个号（`_`）不是哪一份登录：不拿默认配置目录（账号 0）那份顶。
        let m = self.in_route(lib, agent, id)?;
        let kind = crate::agents::kind_of_route_among(self.registry, agent);
        let dir = oauth::store::account_dir(self.registry, kind, m, Some(home))?;
        Some((dir, m.config_dir.is_none().then(|| home.to_path_buf())))
    }

    /// 号表里 `agent` 那一家的订阅号（路由段，照表里的先后；推不出路由段的不算；按量号 · 目录 key 号不算，
    /// 照 [`oauth::store::kind_of`]：不解出 key，凭据文件戳没变不重读）。
    fn subs_of<'a>(
        &'a self,
        lib: &'a AccountBook,
        agent: &'a str,
    ) -> impl Iterator<Item = String> + 'a {
        lib.accounts
            .iter()
            .filter(move |x| self.route(x) == Some(agent) && !self.kind_said(agent, x, false).key)
            .filter_map(ManifestAccount::route_id)
    }

    /// ★ 这一发实际在用哪个号：请求体里的账号身份恰好对上账号库里**一个**订阅号 ⇒ 那个号的 id
    /// （账号 0 ⇒ `0`）；一个都没对上 · 对上不止一个 · 请求体里没有这一格 · 没建账号库 ⇒ `None`（不猜）。
    /// 每一发都比一次（身份按文件戳缓存）：会话里 `/login` 换了号，下一发就认成新号。
    pub(crate) fn recognize(&self, agent: &str, body: &[u8]) -> Option<String> {
        let face = self.login_face(agent)?;
        let uuid = (face.identity_of_body)(body)?;
        let lib = self.book();
        let mut hit = self
            .subs_of(&lib, agent)
            .filter(|id| self.is_identity(&face, agent, &lib, id, &uuid) == Some(true));
        let one = hit.next()?;
        hit.next().is_none().then_some(one)
    }

    /// ★ 这一发真带的访问令牌是谁的（[`Holder`]）：照那一家换号头里访问令牌那一格（头名 · 前缀）从下游鉴权头取出令牌，
    /// 对着账号库里这一家每个订阅号盘上的访问令牌定长比对（[`SecretKey::matches`]）。令牌只在这里比，不留、不记。
    pub(crate) fn holder(
        &self,
        agent: &str,
        credentials: backend_relay::Credentials<'_>,
        named: &str,
    ) -> Holder {
        let Some(face) = self.login_face(agent) else {
            return Holder::Unsaid;
        };
        let Some(presented) = self
            .swap_heads(agent)
            .iter()
            .filter(|h| h.cell == CredCell::Access)
            .find_map(|h| after_prefix(credentials.get(h.name)?, h.prefix))
            .filter(|t| !t.is_empty())
        else {
            return Holder::Unsaid;
        };
        let Some(lib) = self.book_here() else {
            return Holder::Unsaid;
        };
        let undeclared = named == relay_route_core::UNDECLARED_ACCOUNT_SEGMENT;
        if !undeclared && self.keyed(agent, &lib, named) {
            return Holder::Unsaid;
        }
        // 路由号的令牌读到了（或路由本来就没说是谁）⇒ 谁都对不上时说得出「不是它」。
        let mut named_known = undeclared;
        let mut hits: Vec<String> = Vec::new();
        for id in self.subs_of(&lib, agent) {
            // 号盘上的访问令牌（读不到 ⇒ 这个号说不出）：定长比对，比完就丢。号目录里的长期令牌（起会话注入的那一把）同样认。
            let long = self.dir_of(agent, &lib, &id).and_then(|(dir, _)| {
                match oauth::store::long_token(&dir) {
                    crate::common::own_state::Read::Present(t) => Some(t.matches(presented)),
                    _ => None,
                }
            });
            let disk = self
                .cred_field(agent, &lib, &id, face.access)
                .map(|disk| SecretKey::new(disk).matches(presented));
            let Some(held) = (match (long, disk) {
                (None, None) => None,
                (l, d) => Some(l.unwrap_or(false) || d.unwrap_or(false)),
            }) else {
                continue;
            };
            named_known |= id == named;
            if held {
                hits.push(id);
            }
        }
        match hits.as_slice() {
            _ if hits.iter().any(|h| h == named) => Holder::Is(named.to_string()),
            [one] => Holder::Is(one.clone()),
            [] if !named_known => Holder::Unsaid,
            _ => Holder::Nobody,
        }
    }

    /// ★ 请求体里的账号身份是不是路由写明的号 `named` 的（[`Speaks`]）。
    pub(crate) fn speaks_for(&self, agent: &str, body: &[u8], named: &str) -> Speaks {
        let Some(face) = self.login_face(agent) else {
            return Speaks::Mute;
        };
        let Some(uuid) = (face.identity_of_body)(body) else {
            return Speaks::Mute;
        };
        let Some(lib) = self.book_here() else {
            return Speaks::Mute;
        };
        if self.in_route(&lib, agent, named).is_none() || self.keyed(agent, &lib, named) {
            return Speaks::Mute;
        }
        match self.is_identity(&face, agent, &lib, named, &uuid) {
            Some(true) => Speaks::Yes,
            Some(false) => Speaks::No,
            None => Speaks::Blank,
        }
    }

    /// 号 `id` 盘上登录的账号身份是不是 `uuid`；盘上的身份读不到（没登录 · 文件不在）⇒ `None`。
    fn is_identity(
        &self,
        face: &LoginFace,
        agent: &str,
        lib: &AccountBook,
        id: &str,
        uuid: &str,
    ) -> Option<bool> {
        let (dir, base) = self.dir_of(agent, lib, id)?;
        Some(self.identity(face, &dir, base.as_deref())? == uuid)
    }

    fn identity(&self, face: &LoginFace, dir: &Path, base: Option<&Path>) -> Option<String> {
        let file = (face.identity_file)(dir, base);
        let stamp = Ro::metadata(&file)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        let mut g = self.identities.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((s, who)) = g.get(&file) {
            if stamp.is_some() && *s == stamp {
                return Some(who.clone());
            }
        }
        let who = (face.identity_in)(&file)?;
        g.insert(file, (stamp, who.clone()));
        Some(who)
    }

    /// 订阅号此刻能用的令牌与身份；拿不到 ⇒ 原因码（那一句只进日志，不带令牌）。
    fn login(
        &self,
        own: &Own,
        agent: &str,
        lib: &AccountBook,
        account: &str,
        now: u64,
    ) -> Result<(SecretKey, String), Unready> {
        let face = self.login_face(agent).ok_or(Unready::NeedsLogin)?;
        let (dir, base) = self
            .dir_of(agent, lib, account)
            .ok_or(Unready::NeedsLogin)?;
        // 缺省令牌端点写不出也照样问：凭据里记了出处的号照出处续；两样都没有 ⇒ 那一句照实进日志（`Unusable::CannotRenew`）。
        let ep = self.endpoint(&face);
        // 那一家什么时候让我方续（只在没有活会话用这个号时续的那一家，有会话在用就留给它自己；账号 0 照那一家声明的续或不续）。
        let when = self.when(agent, base.is_some());
        let token = oauth::access_token(
            own,
            &dir,
            &face,
            ep.as_ref(),
            now.saturating_mul(1000),
            account,
            when,
        )
        .map_err(|u| {
            // 续不上已成那个号的事实（`oauth::missed`）：发一件节点，判照新的事实重来；不算号的事实的（`Unusable::is_account_fact`）不发。
            if u.is_account_fact() {
                oauth::missed::save(own);
                self.quota
                    .notify(super::super::rotation::nodes::Source::Login, None);
                // 「需重新登录」那一项可能进了需手动清单。
                (self.ring)();
            }
            match u {
                oauth::Unusable::BaseUntouched => Unready::BaseUntouched,
                _ => Unready::NeedsLogin,
            }
        })?;
        let who = self
            .identity(&face, &dir, base.as_deref())
            .ok_or(Unready::NeedsLogin)?;
        Ok((token, who))
    }

    /// ★ 一个号此刻接不接得上（只读，不续令牌）—— 帧面（[`Self::view`]）只问它，真换号（[`Self::prepare`]）先问它再拿令牌，
    /// 两边同一处判：起会话的号 ⇒ 接得上；按量号 ⇒ key 表里那一行接得上，或它是目录 key 号（[`Reach::Key`]）；订阅号 ⇒ 只认 [`Self::sub_login`] 那一答：
    /// 登录正常、又不在等续令牌再试的那一刻，才接得上。
    pub(super) fn reach(
        &self,
        a: &Turn<'_>,
        lib: &AccountBook,
        account: &str,
    ) -> Result<Reach, Unready> {
        if account == a.start {
            return Ok(Reach::Start);
        }
        match self.kind_with(a.row, a.agent, lib, account) {
            // 先问 key 表：表里有这一行 ⇒ key 表号，号目录里那一把是这一行装表时取的 key，不另当目录 key 号认；表里没有才看目录。
            Kind::Api => match (a.row)(account).map(|r| r.reach) {
                Some(true) => Ok(Reach::Api),
                Some(false) => Err(Unready::NeedsKey),
                None => self
                    .dir_key(a.agent, lib, account)
                    .map(Reach::Key)
                    .ok_or(Unready::NeedsKey),
            },
            Kind::Sub => match self.sub_login_of(a.agent, lib, account, a.now) {
                show::Facts {
                    login: LoginState::Ok,
                    retry_at: None,
                    ..
                } => Ok(Reach::Sub),
                show::Facts {
                    login: LoginState::BaseUntouched,
                    ..
                } => Err(Unready::BaseUntouched),
                _ => Err(Unready::NeedsLogin),
            },
        }
    }

    /// 账号库里 `agent` 那一家的订阅号 `account` 此刻的登录（[`Self::sub_login`]；那一家没有登录面 · 号不在账号库里 ⇒ 要登录）。
    fn sub_login_of(&self, agent: &str, lib: &AccountBook, account: &str, now: u64) -> show::Facts {
        let Some(face) = self.login_face(agent) else {
            return sub_facts(LoginState::NeedsLogin, None);
        };
        let Some((dir, base)) = self.dir_of(agent, lib, account) else {
            return sub_facts(LoginState::NeedsLogin, None);
        };
        let when = self.when(agent, base.is_some());
        self.sub_login(&face, &dir, base.as_deref(), when, now)
    }

    /// ★ 一个订阅号此刻的登录（只读：不续令牌、不拿锁、不写）—— 帧面（[`Self::show_facts`]）、事实（[`Self::fact_one`]）与接不接得上（[`Self::reach`]）
    /// 同问这一处：盘上没有登录 · 读不出账号身份 ⇒ 要登录；那一家不归我方续的账号 0、令牌又快过期 / 过期了（[`oauth::unrenewed_base`]，同拿令牌那一判）
    /// ⇒ [`LoginState::BaseUntouched`]；续令牌被拒过 ⇒ 要登录；一时没续上 ⇒ 正常、带着几点再试（到点之前用不了）；其余 ⇒ 正常。
    fn sub_login(
        &self,
        face: &LoginFace,
        dir: &Path,
        base: Option<&Path>,
        when: oauth::When,
        now: u64,
    ) -> show::Facts {
        // 号目录里放了长期令牌（[`oauth::store::long_token`]）⇒ 不看凭据文件、不看续不上、不看账号 0 续不续：读得出 ＋ 认得出身份 ⇒ 正常；
        // 读不出 ⇒ 接不上（那一句由拿令牌那一下照实进日志），不退回短期凭据那一判。
        match oauth::store::long_token(dir) {
            crate::common::own_state::Read::Present(_) => {
                return match self.identity(face, dir, base) {
                    Some(_) => sub_facts(LoginState::Ok, None),
                    None => sub_facts(LoginState::NeedsLogin, None),
                };
            }
            crate::common::own_state::Read::Unreadable(_) => {
                return sub_facts(LoginState::NeedsLogin, None)
            }
            crate::common::own_state::Read::Absent => {}
        }
        if !matches!(
            oauth::store::read(dir, face),
            oauth::store::Read::Present(_)
        ) || self.identity(face, dir, base).is_none()
        {
            return sub_facts(LoginState::NeedsLogin, None);
        }
        if oauth::unrenewed_base(dir, face, when, now.saturating_mul(1000)) {
            return sub_facts(LoginState::BaseUntouched, None);
        }
        match oauth::missed::missed(dir, face, now) {
            Some(oauth::missed::Unrenewed::Manual) => sub_facts(LoginState::NeedsLogin, None),
            Some(oauth::missed::Unrenewed::RetryAt(t)) => sub_facts(LoginState::Ok, Some(t)),
            None => sub_facts(LoginState::Ok, None),
        }
    }

    /// 备好走 `account` 的这一发（起会话的号 ⇒ [`Go::Start`]）。
    pub(super) fn prepare(
        &self,
        own: &Own,
        a: &Turn<'_>,
        lib: &AccountBook,
        account: &str,
    ) -> Result<Go, Unready> {
        let rewrite = |who: &str| -> Result<Option<Vec<u8>>, Unready> {
            let face = self.login_face(a.agent).ok_or(Unready::UnsureBody)?;
            match (face.rewrite_identity)(a.body, who) {
                IdentityCell::Absent => Ok(None),
                IdentityCell::Rewritten(b) => Ok(Some(b)),
                IdentityCell::Unsure => Err(Unready::UnsureBody),
            }
        };
        match self.reach(a, lib, account)? {
            Reach::Start => Ok(Go::Start),
            Reach::Api => Ok(Go::Api {
                account: account.to_string(),
                body: rewrite("")?,
            }),
            Reach::Key(key) => Ok(match self.key_head(a.agent) {
                Some(head) => key_go(account, head, self.swap_heads(a.agent), &key, rewrite("")?),
                None => Go::Start,
            }),
            Reach::Sub => {
                let swap = self.swap_heads(a.agent);
                let mut login = || {
                    let (token, who) = self.login(own, a.agent, lib, account, a.now)?;
                    Ok((token, rewrite(&who)?))
                };
                let field = |f: &str| self.cred_field(a.agent, lib, account, f);
                swap_go(account, swap, &mut login, &field)
            }
        }
    }

    /// 这个号凭据文件里那一家登录那一节点名的一格（串）；读不到 · 不是串 ⇒ `None`。
    fn cred_field(
        &self,
        agent: &str,
        lib: &AccountBook,
        account: &str,
        field: &str,
    ) -> Option<String> {
        let face = self.login_face(agent)?;
        let (dir, _) = self.dir_of(agent, lib, account)?;
        match oauth::store::read(&dir, &face) {
            oauth::store::Read::Present(m) => m
                .get(face.section)?
                .get(field)?
                .as_str()
                .map(str::to_string),
            _ => None,
        }
    }

    /// 这个号上一次续令牌没成、此刻还作数（[`oauth::missed`]）。
    fn missed(
        &self,
        agent: &str,
        lib: &AccountBook,
        account: &str,
        now: u64,
    ) -> Option<oauth::missed::Unrenewed> {
        let face = self.login_face(agent)?;
        let (dir, _) = self.dir_of(agent, lib, account)?;
        // 号目录里放了长期令牌 ⇒ 不续，续不上那一本（照凭据文件记的）对它不作数（同 [`Self::sub_login`]）。
        if !matches!(
            oauth::store::long_token(&dir),
            crate::common::own_state::Read::Absent
        ) {
            return None;
        }
        oauth::missed::missed(&dir, &face, now)
    }

    /// ★ 上游回这个号的一发的码（中转原样交进来）：401（令牌不被上游认）⇒ 记成要重新登录（[`oauth::missed::upstream_refused`]），
    /// [`Self::sub_login`] 照它判；429 · 5xx 不在这里记（被拒到几点 · 上游出错照额度账那一路）。不是 `agent` 那一家的订阅号 ⇒ 不记。
    /// 新记上的那一下（之前没记着要重新登录）⇒ 落盘（[`oauth::missed::save`]）、发一件 `Login` 节点、敲需手动的铃（同续令牌被拒那一路）。
    pub(super) fn heard(&self, own: &Own, agent: &str, account: &str, status: u16) {
        if status != 401 {
            return;
        }
        let lib = self.book();
        // 账号库说是按量号 · 目录 key 号不是要重新登录的那一种（只在 key 表里有行的号这里认不出，手里没有 key 表）。
        if self.keyed(agent, &lib, account) {
            return;
        }
        let Some(face) = self.login_face(agent) else {
            return;
        };
        let Some((dir, base)) = self.dir_of(agent, &lib, account) else {
            return;
        };
        if oauth::missed::upstream_refused(&dir, &face, self.when(agent, base.is_some())) {
            oauth::missed::save(own);
            self.quota
                .notify(super::super::rotation::nodes::Source::Login, None);
            (self.ring)();
        }
    }

    /// 账号库里续令牌被拒、要重新登录的那几个号（需手动清单列它们）。
    pub fn needs_relogin(&self, agent: &str, now: u64) -> Vec<String> {
        let lib = self.book();
        self.subs_of(&lib, agent)
            .filter(|id| {
                self.missed(agent, &lib, id, now) == Some(oauth::missed::Unrenewed::Manual)
            })
            .collect()
    }

    /// 一个号显示态与事实要的几格：种类 · 登录（只读，不续令牌；续令牌被拒过 ⇒ 要重新登录）· 续令牌一时没成时几点再试（订阅号照 [`Self::sub_login`]）。
    pub fn show_facts(
        &self,
        agent: &str,
        lib: &AccountBook,
        account: &str,
        row: &dyn Fn(&str) -> Option<KeyRow>,
        now: u64,
    ) -> show::Facts {
        match self.kind_with(row, agent, lib, account) {
            // 起会话时没说是哪个号：是哪一份登录说不准 ⇒ 登录照起它的那个会话（它自己发得出去）。
            Kind::Sub if account == relay_route_core::UNDECLARED_ACCOUNT_SEGMENT => {
                sub_facts(LoginState::Ok, None)
            }
            Kind::Sub => self.sub_login_of(agent, lib, account, now),
            Kind::Api => show::Facts {
                kind: Kind::Api,
                login: if row(account).is_some_and(|r| r.reach)
                    || self
                        .in_route(lib, agent, account)
                        .is_some_and(|m| self.kind_said(agent, m, false).dir_key)
                {
                    LoginState::Ok
                } else {
                    LoginState::NeedsKey
                },
                retry_at: None,
            },
        }
    }

    /// ★ 这台这一家每个号此刻的事实（`rotation-facts` 与判 · 推演同用这一处；只读：不续令牌、不记）。号照账号库的先后。
    pub fn facts(
        &self,
        agent: &str,
        row: &dyn Fn(&str) -> Option<KeyRow>,
        now: u64,
        tz: &crate::common::time::Tz,
    ) -> Vec<crate::accounts::quota::facts::Fact> {
        let lib = self.book();
        self.ids(&lib)
            .filter(|(a, _)| *a == agent)
            .map(|(_, id)| self.fact_one(agent, &lib, &id, row, now, tz))
            .collect()
    }

    /// 一个号的事实（不在账号库里的号也拼得出：开会话用的号没说是哪个号时）。
    pub fn fact_one(
        &self,
        agent: &str,
        lib: &AccountBook,
        id: &str,
        row: &dyn Fn(&str) -> Option<KeyRow>,
        now: u64,
        tz: &crate::common::time::Tz,
    ) -> crate::accounts::quota::facts::Fact {
        let key = self.window_key(agent);
        let when = |t: u64| {
            crate::common::time::fmt_at(
                i64::try_from(t).unwrap_or(i64::MAX),
                i64::try_from(now).unwrap_or(i64::MAX),
                tz,
            )
        };
        let o = self.quota.entry(agent, id);
        let rate = |name: &str| o.as_ref().and_then(|o| o.rate(name, now));
        let per_pct = |name: &str| o.as_ref().and_then(|o| o.tokens_per_pct(name, now));
        let load = |name: &str| o.as_ref().and_then(|o| o.load(name, now));
        let shown = self.show_facts(agent, lib, id, row, now);
        let fact = crate::accounts::quota::facts::fact_of(
            id,
            o.as_ref(),
            shown.kind,
            shown.login,
            shown.retry_at,
            now,
            &key,
            &crate::accounts::quota::facts::Measured {
                rate: &rate,
                per_pct: &per_pct,
                load: &load,
            },
            &when,
        );
        // 上游上一回说这号确定用不了（余额 · key 不认）⇒ 事实照它说；再看 key 表那一行是不是本地号（只点名用）。
        let fact = crate::accounts::quota::facts::with_settled(fact, self.quota.settled(agent, id));
        crate::accounts::quota::facts::with_local(fact, row(id).is_some_and(|r| r.local))
    }

    /// ★ 号换窗的历史交给策略的那两样（判 · 试跑拼完 `Acct` 同问这一处）：周窗重置时剩几点 · 开窗取整往哪边；
    /// 照 [`crate::accounts::quota::facts::pick`] 此刻挑的周窗 · 5 小时窗的原名问额度账，账上没这个号 ⇒ 照旧空着。
    pub fn with_past(
        &self,
        agent: &str,
        all: &mut [crate::accounts::rotation::rules::Acct],
        now: u64,
    ) {
        let slot = self.slot(agent);
        for x in all {
            let Some(o) = self.quota.entry(agent, &x.id) else {
                continue;
            };
            let reading = crate::accounts::quota::facts::current(&o, now).reading;
            let name = |s: &str| {
                crate::accounts::quota::facts::pick(&reading, s, now, &slot).map(|w| w.name.clone())
            };
            x.past = crate::accounts::rotation::rules::Past {
                weekly_left_at_reset: name(cmd_wire::accounts::quota::SLOT_7D)
                    .map(|n| o.weekly_left_at_reset(&n))
                    .unwrap_or_default(),
                grid_up: name(cmd_wire::accounts::quota::SLOT_5H).and_then(|n| {
                    o.window_grid(
                        &n,
                        crate::common::time::key_secs(cmd_wire::accounts::quota::SLOT_5H)?,
                    )
                }),
            };
        }
    }
}

/// 订阅号的那几格（[`Hop::sub_login`] 的答）。
fn sub_facts(login: LoginState, retry_at: Option<u64>) -> show::Facts {
    show::Facts {
        kind: Kind::Sub,
        login,
        retry_at,
    }
}

/// [`Hop::reach`] 的答：接得上的是哪一种。
pub(super) enum Reach {
    Start,
    Api,
    /// 目录 key 号：带着那把 key（只在备料那一下用）。
    Key(SecretKey),
    Sub,
}

/// 中转按 [`Go`] 发：起会话的号走那张决策表；按量号照它那一行；订阅号换上它的令牌（上游 ＝ 这一家的默认上游）。
pub(crate) fn dispatch_go(
    table: &RoutingTable,
    upstreams: &super::Upstreams,
    mode: Mode,
    key: &RouteKey,
    names: &[&str],
    go: Go,
    act: &mut dyn FnMut(Destination<'_>),
) {
    let agent = key.seg1.as_str();
    match go {
        Go::Start => super::decide(table, upstreams, mode, key, names, act),
        Go::Api { account, body } => match table.lookup(agent, &account) {
            Some(row) => super::dispatch_auth(row, &account, body.as_deref(), act),
            None => super::decide(table, upstreams, mode, key, names, act),
        },
        Go::Sub {
            account,
            heads,
            strip,
            body,
        } => {
            // 剥的名单：鉴权头全集并上这一发要写的几个头名与只剥不写的那几个（同名的下游头一条不留）。
            let mut clear: Vec<&'static str> = super::headers_to_clear().to_vec();
            for n in heads.iter().map(|(n, _)| n).chain(strip.iter()) {
                if !clear.iter().any(|c| c.eq_ignore_ascii_case(n)) {
                    clear.push(*n);
                }
            }
            // 上游照这一发最后带的头名挑：下游的 − 剥的 ＋ 写的。
            let sent: Vec<&str> = names
                .iter()
                .copied()
                .filter(|n| !clear.iter().any(|c| c.eq_ignore_ascii_case(n)))
                .chain(heads.iter().map(|(n, _)| *n))
                .collect();
            let Some(upstream) = upstreams.of(agent, &sent) else {
                return super::decide(table, upstreams, mode, key, names, act);
            };
            let values: Vec<(&'static str, String)> = heads
                .iter()
                .map(|(name, v)| {
                    let value = match v {
                        HeadValue::Token { prefix, token } => super::header_value(prefix, token),
                        HeadValue::Plain(s) => s.clone(),
                    };
                    (*name, value)
                })
                .collect();
            let write: Vec<(&'static str, &str)> =
                values.iter().map(|(n, v)| (*n, v.as_str())).collect();
            act(Destination::Substitute {
                upstream,
                auth: AuthSwap {
                    clear: &clear,
                    write: &write,
                },
                body: body.as_deref(),
                tag: &account,
            });
        }
        Go::Hold { reply } => act(Destination::Reply {
            status: reply.status,
            reason: "at-limit",
            headers: &reply.headers,
            body: &reply.body,
        }),
    }
}

// 只给测试用的那几样（号表里的一行）：本包判据与上层判据（`test-support`）共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../../tests/backend/accounts/relay/rotate_support.rs"]
#[expect(
    clippy::disallowed_methods,
    reason = "测试档夹具在沙箱家目录里写替身家的凭据（同各包测试段放开碰盘）"
)]
pub mod test_support;

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/rotate_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/dispatch_tests.rs"]
mod dispatch_tests;
