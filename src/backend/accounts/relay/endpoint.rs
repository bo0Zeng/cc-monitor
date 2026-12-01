//! **起会话那一发走哪、注入什么** —— 上游选择出的两份成品。
//!
//! | 口 | 答什么 | 谁问 |
//! |---|---|---|
//! | [`relay_for_exec`] | 这个号这一发指到哪个中转地址（或不指；地址不随会话变，不带会话段；怎么交给那一家由它的注入格定）· 不在时拒还是直连 | `ccm` 在最终 exec 那一处（`control/sessions/launch/ccm/plan.rs`）；别名预览走 [`relay_for_preview`] |
//! | [`optin_report_at`] | 直接敲的那一家也走中转：这台那份用户级设置文件里写没写、对不对 ＋ 要贴的那条地址（后端只读、不写那份文件） | 「待办」那一件（`footprint/chores/gather.rs`） |
//!
//! 起会话只有 `ccm` 一处：环境、中转地址由那台机器上的 `ccm` 自己定，界面只交一行 `ccm …`。
//!
//! # 人群只有一份：[`super::file_face::rows_at`]
//!
//! 「表里有哪几行」= `table::build` 真收进表的那几行（与中转装表同一个函数）。`accounts-list` 并表（每号的徽章）、
//! `ccm` 起会话两处读的都是它。
//!
//! # 决策表
//!
//! | # | 情况 | 答 |
//! |---|---|---|
//! | ① | named 账号推出的 id 在表里 | `/s/<agent>/<id>`，中转不在 ⇒ **拒**（非它不可） |
//! | ② | 全量注入开关关着（默认） | 不注入 |
//! | ③ | agent 没在适配层登记默认上游 | 不注入（注进去每一发都被中转拒，对用户与起不来同形） |
//! | ④ | `/t/` 标签：named ⇒ id；账号 0 ⇒ [`BASE_ACCOUNT_SEGMENT`]；没表态 ⇒ [`UNDECLARED_ACCOUNT_SEGMENT`]；推不出 id ⇒ 不注入 | —— |
//! | ⑤ | 标签与表里某一行同名 | 不注入（只剩账号 0 · 没表态这两种标签撞上表里同名一行时落到这里；中转的 `/t/` 已不看那一行，注入了也去默认上游，这一格现在只让它们不进中转：没有活卡、不换号） |
//! | ⑥ | 其余 | `/t/<agent>/<标签>`，中转不在 ⇒ **直连**（有它更好） |
//!
//! 地址里没有会话段：会话 id 归 claude 自己，中转从它请求里自带的头认会话（`relay::Destinations::stream_label_headers`）。
//!
//! ① 与 ⑥ 的降级刻意不同（`whenDown`）：① 非它不可，⑥ 有它更好。
//!
//! 上游是用户自己的（`own_upstream`：继承来的上游地址不是我们那一形）⇒ ① ⑤ 不成立（表里的行与它无关），恒落到 ⑥：
//! 中转按那条会话的上游描述直通到用户的地址，中转不在 ⇒ 直连用户的地址。

use crate::agents::{SettingsBaseUrl, SettingsEnvFace};
use copy_core::copy_text;
use relay_route_core::{base_url, RouteMode, PORT, UNDECLARED_ACCOUNT_SEGMENT};

/// 账号 0（不注入 `CLAUDE_CONFIG_DIR` 那一档）在 `/t/` 路由里的账号段。只是标签（`/t/` 从不查它的 key）。
pub(crate) const BASE_ACCOUNT_SEGMENT: &str = acct_core::BARE_ACCOUNT;

/// 起会话时说的是哪个号（线上 `account`：`{"kind":"named","configDir":…}` · `{"kind":"base"}` · 缺席 / `null`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchAccount {
    /// 一个具名账号（`configDir` 的末段目录名就是表里的 id，规则住 `acct-core`）。
    Named { config_dir: String },
    /// 账号 0。
    Base,
    /// 调用方没表态。
    Undeclared,
}

/// 中转不在时怎么办。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WhenDown {
    /// 拒绝起会话（`/s/`：这个号只有经中转换上第三方 key 才发得出去）。
    Refuse,
    /// 照旧直连、不注入（`/t/`：过中转只为拿到流）。
    Direct,
}

/// 决策表的结局（不含「中转在不在」—— 那是另一件事实，[`relay_with`] 另探）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Endpoint {
    /// 不注入。
    None,
    /// 注入这个地址。
    Inject {
        url: String,
        when_down: WhenDown,
        /// `/s/` 那一格的表 id（给调用方说拒绝理由时点名）；`/t/` 为 `None`。
        account: Option<String>,
    },
}

/// ★★ **决策表的唯一实现**（纯函数）。`routed` = 这台表里有哪几行（[`super::file_face::RoutedRows`]，照号的 id）；
/// `registered` = 这一家 agent 在适配层登记了默认上游没有。
/// `own_upstream` = 这条会话的上游是用户自己的（继承来的上游地址不是我们那一形；中转按那条会话的上游描述走过去）。
pub(crate) fn decide_launch(
    agent: &str,
    account: &LaunchAccount,
    own_upstream: bool,
    all_sessions: bool,
    port: u16,
    routed: &[String],
    registered: bool,
) -> Endpoint {
    // 上游是用户自己的 ⇒ 表里的行与这条会话无关（鉴权是用户网关的，中转按描述走过去、不查表）⇒ ① ⑤ 两格都不成立。
    let has_row = |id: &str| !own_upstream && routed.iter().any(|r| r == id);
    let id = match account {
        LaunchAccount::Named { config_dir } => acct_core::apikey_account_id_of_dir(config_dir),
        LaunchAccount::Base | LaunchAccount::Undeclared => None,
    };
    // ①
    if let Some(id) = id.as_deref().filter(|id| has_row(id)) {
        return match base_url(port, RouteMode::Substitute, agent, id) {
            Some(url) => Endpoint::Inject {
                url,
                when_down: WhenDown::Refuse,
                account: Some(id.to_string()),
            },
            // 表里的行都过了段闸（装表那一步同一个谓词）、agent 是登记过的那一家 ⇒ 走不到；走到了也不拼一条会 404 的地址。
            None => Endpoint::None,
        };
    }
    // ② ③
    if !all_sessions || !registered {
        return Endpoint::None;
    }
    // ④
    let label = match account {
        LaunchAccount::Named { .. } => match id.as_deref() {
            Some(id) => id,
            None => return Endpoint::None,
        },
        LaunchAccount::Base => BASE_ACCOUNT_SEGMENT,
        LaunchAccount::Undeclared => UNDECLARED_ACCOUNT_SEGMENT,
    };
    // ⑤
    if has_row(label) {
        return Endpoint::None;
    }
    // ⑥（标签当不了路由段 ⇒ 拼不出 ⇒ 不注入：「有它更好」不为它拒绝起会话）
    match base_url(port, RouteMode::Passthrough, agent, label) {
        Some(url) => Endpoint::Inject {
            url,
            when_down: WhenDown::Direct,
            account: None,
        },
        None => Endpoint::None,
    }
}

/// 全量注入开关的环境变量（`/t/` 那几格）：默认开，`=0` 才关。读的是**起 agent 那个进程**（`ccm`）自己的环境。
pub(crate) const ALL_SESSIONS_ENV: &str = "CCM_RELAY_ALL_SESSIONS";

/// [`ALL_SESSIONS_ENV`] 的值 ⇒ 开没开（缺席 / 其余任何值 ⇒ 开）。
pub(crate) fn all_sessions_on(get: &dyn Fn(&str) -> Option<String>) -> bool {
    get(ALL_SESSIONS_ENV).is_none_or(|v| v != "0")
}

/// 同机中转住的口：常驻后端被交的那个（`crate::platform::child_env::RELAY_PORT`）；没交 / 认不出 ⇒ 默认口。
pub fn relay_port(get: &dyn Fn(&str) -> Option<String>) -> u16 {
    get(crate::platform::child_env::RELAY_PORT)
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p != 0)
        .unwrap_or(PORT)
}

/// ★ key 表里归 `agent` 那一家（路由名）的那几行（照中转装表那一判 [`super::families`]，账号库 `book`）：
/// 起会话只认本家的行，别家的号拿来起这一家不注入 `/s/`。
pub(crate) fn rows_for(
    registry: &[crate::agents::Adapter],
    book: Option<&acct_core::AccountBook>,
    ids: &[String],
    agent: &str,
) -> Vec<String> {
    let family = super::families(registry, book);
    ids.iter()
        .filter(|id| family(id) == Some(agent))
        .cloned()
        .collect()
}

/// 这台 key 表里归 `agent` 那一家的行（[`rows_for`]；账号库由调用方读好交进来，上游选择不认账号库管理）。
fn rows_here(agent: &str, book: Option<&acct_core::AccountBook>) -> Vec<String> {
    rows_for(
        crate::agents::REGISTRY,
        book,
        &super::file_face::machine_rows().ids,
        agent,
    )
}

/// **ccm 在最终 exec 那一处问的那一句**：这一发指到哪个中转地址（不带钥匙；`None` = 不注入）。
/// ccm 是一次性进程，中转住同机的常驻后端里 ⇒「在不在」= 这台家目录下的钥匙读得到，且回环口连得上（断开立刻被拒，不等）。
/// 钥匙那一格先判：口上的是别人（同机另一个用户）的中转时，这个用户没有那一把，当它不在。
/// `book` ＝ 这台的账号库（key 表那一行归哪一家照它认，[`rows_for`]）。
pub fn relay_for_exec(
    agent: &str,
    account: &LaunchAccount,
    own_upstream: bool,
    book: Option<&acct_core::AccountBook>,
) -> Result<Option<String>, String> {
    let get = |k: &str| std::env::var(k).ok();
    relay_with(
        agent,
        account,
        own_upstream,
        all_sessions_on(&get),
        relay_port(&get),
        &rows_here(agent, book),
        &|port, url| {
            keyed_for_exec(url, &get).is_some()
                && egress::open(egress::here(), "127.0.0.1", port, None).is_ok()
        },
    )
}

/// key 表号起会话时随 `/s/` 地址一起交给那一家的模型名映射：环境（名, 值）· 垫在透传之前的参数。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelLaunch {
    pub env: Vec<(String, String)>,
    pub args: Vec<String>,
}

/// ★ 一行的模型名映射 ⇒ 那一家的本家格式（唯一一处拼；格式只住适配层那一格 `agents::ModelFace`）。那一家没有的档不出。
pub fn models_for(
    registry: &[crate::agents::Adapter],
    kind: &str,
    models: &creds_core::store::Models,
) -> ModelLaunch {
    let mut out = ModelLaunch::default();
    let Some(face) = crate::agents::models_among(registry, kind) else {
        return out;
    };
    let names = models.slots();
    for (slot, write) in face.slots() {
        let Some(name) = names.iter().find(|(k, _)| *k == slot).and_then(|(_, v)| *v) else {
            continue;
        };
        match write {
            Some(crate::agents::ModelWrite::Env(vars)) => out
                .env
                .extend(vars.iter().map(|v| (v.to_string(), name.to_string()))),
            Some(crate::agents::ModelWrite::Args(f)) => out.args.extend(f(name)),
            None => {}
        }
    }
    out
}

/// **ccm 在最终 exec 那一处问的那一句**（同 [`relay_for_exec`]）：这个号在这台 key 表里那一行的模型名映射，照 `kind` 那一家拼好。
/// 不是具名号 · 表里没有那一行 · 一档没写 ⇒ 空。ccm 只在注入了 `/s/` 地址时照它设。
pub fn models_for_exec(kind: &str, account: &LaunchAccount) -> ModelLaunch {
    let LaunchAccount::Named { config_dir } = account else {
        return ModelLaunch::default();
    };
    let Some(id) = acct_core::apikey_account_id_of_dir(config_dir) else {
        return ModelLaunch::default();
    };
    super::file_face::machine_key_path()
        .map(|p| super::file_face::key_facts_at(&p))
        .and_then(|facts| facts.into_iter().find(|f| f.id == id))
        .map_or_else(ModelLaunch::default, |f| {
            models_for(crate::agents::REGISTRY, kind, &f.models)
        })
}

/// 渲那一行时 `/t/` 地址插的只许直通那一把（这台家目录下根钥匙派生的那一个；`ccm/plan.rs` 照它写那一行）。只读。
pub fn pass_key_for_shell(home: &std::path::Path) -> Option<String> {
    backend_relay::pass_key_on_disk(home)
}

/// 渲那一行时 `/s/` 地址插的那一条路由的路由钥匙（这台家目录下根钥匙派生的那一个）。只读。
pub fn route_key_for_shell(home: &std::path::Path, url: &str) -> Option<String> {
    backend_relay::route_key_on_disk(home, url)
}

/// 给人看的那一份（帧命令 `ccm-print` 的别名预览：上屏幕 · 剪贴板 · 手机）：[`pass_key_for_shell`] 那一把只出掩码（`SecretKey::masked`）。
pub fn pass_key_masked(home: &std::path::Path) -> Option<String> {
    pass_key_for_shell(home).map(masked)
}

/// 同 [`pass_key_masked`]：[`route_key_for_shell`] 那一把只出掩码。
pub fn route_key_masked(home: &std::path::Path, url: &str) -> Option<String> {
    route_key_for_shell(home, url).map(masked)
}

fn masked(k: String) -> String {
    creds_core::SecretKey::new(k).masked()
}

/// 渲那一行时这条地址的钥匙段插只许直通那一把（`/t/`）；不是 ⇒ 插那一条路由的路由钥匙（`/s/`，[`route_key_for_shell`]）。
pub fn takes_pass_key(url: &str) -> bool {
    backend_relay::KeyKind::for_url(url) == Some(backend_relay::KeyKind::Pass)
}

/// 这条地址插不插钥匙段（exec 那一刻与 shell 那一行同一判）：`/t/` 两家都插只许直通那一把；`/s/` 地址进环境的那一家插
/// 那一条路由的路由钥匙，地址只能进参数的那一家（`via_args`，Codex）不插 —— 参数同机别的用户读得到、也进它自己的日志，
/// 它照号目录里自己的 key 发 `Authorization: Bearer`，门上照真 key 认（`comms_outward::door`）。
pub fn key_rides_in_address(url: &str, via_args: bool) -> bool {
    !via_args || takes_pass_key(url)
}

/// `ccm` exec 那一刻：一条不带钥匙的中转地址 ⇒ 插上这台盘上那条路由要的那一把（`/t/` 只许直通 · `/s/` 那一条路由的路由钥匙）的那一形。
/// 插钥匙只经中转那一处（`relay::keyed_with_key_on_disk`）；没有家目录 / 钥匙不在 / 地址不是构造口的产物 ⇒ `None`。只读。
pub fn keyed_for_exec(url: &str, get: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let home = crate::platform::paths::home_dir_from(&|k| get(k).map(Into::into))?;
    backend_relay::keyed_with_key_on_disk(&home, url)
}

/// 同上，答的是常驻后端自己（别名预览 `ccm-print`）：中转就在本进程里，读本进程的监听状态。
pub fn relay_for_preview(
    agent: &str,
    account: &LaunchAccount,
    own_upstream: bool,
    book: Option<&acct_core::AccountBook>,
) -> Result<Option<String>, String> {
    let get = |k: &str| std::env::var(k).ok();
    relay_with(
        agent,
        account,
        own_upstream,
        all_sessions_on(&get),
        relay_port(&get),
        &rows_here(agent, book),
        &|port, _| backend_relay::our_relay_listening(port),
    )
}

/// 上两条的本体：人群与「中转在不在」注入（判据喂夹具，不碰真家目录、不连真口）。
/// 非它不可（API 号代入 `/s/`）而没在听 ⇒ `Err(那一句)`；有它更好（`/t/`）而没在听 ⇒ 这一发直连（`None`）。
pub fn relay_with(
    agent: &str,
    account: &LaunchAccount,
    own_upstream: bool,
    all_sessions: bool,
    port: u16,
    routed: &[String],
    listening: &dyn Fn(u16, &str) -> bool,
) -> Result<Option<String>, String> {
    let registered =
        super::Upstreams::from_env(&|k| std::env::var(k).ok()).is_some_and(|u| u.has(agent));
    let decided = decide_launch(
        agent,
        account,
        own_upstream,
        all_sessions,
        port,
        routed,
        registered,
    );
    match decided {
        Endpoint::None => Ok(None),
        Endpoint::Inject { url, .. } if listening(port, &url) => Ok(Some(url)),
        Endpoint::Inject {
            when_down: WhenDown::Refuse,
            account,
            ..
        } => Err(copy_text(
            "rsHistory.relay.downRefused",
            &[
                ("account", &format!("{account:?}")),
                ("where", &copy_core::local_machine()),
                (
                    "why",
                    &copy_text("beUpstreamEndpoint.relay.notListening", &[]),
                ),
            ],
        )),
        Endpoint::Inject {
            when_down: WhenDown::Direct,
            ..
        } => Ok(None),
    }
}

/// 中转地址拆成「`http://主机:口/`」与「`/s/…` 那一截」两半（钥匙段插在中间）。不是构造口的产物 ⇒ `None`。
pub fn base_url_halves(base_url: &str) -> Option<(&str, &str)> {
    if !relay_route_core::base_url_shape_ok(base_url) {
        return None;
    }
    let rest = base_url.strip_prefix("http://")?;
    let at = "http://".len() + rest.find('/')?;
    Some((&base_url[..=at], &base_url[at..]))
}

/// 那份设置文件里的地址和现在该贴的那一条比，是哪一态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptinState {
    /// 贴过，且等于现在那一条。
    Installed,
    /// 是我们那一形（回环 ＋ 钥匙段 ＋ 我们的路由），但不等于现在那一条（钥匙 / 端口 / 路由换了）。
    Stale,
    /// 没写。
    Absent,
    /// 写了别的上游地址（不是我们那一形）。
    Other,
    /// 读不了 / 读不懂 ⇒ 装没装说不清。
    Unreadable,
}

impl OptinState {
    pub fn name(self) -> &'static str {
        match self {
            OptinState::Installed => "installed",
            OptinState::Stale => "stale",
            OptinState::Absent => "absent",
            OptinState::Other => "other",
            OptinState::Unreadable => "unreadable",
        }
    }
}

/// 一条地址是不是我们那一形（带钥匙段的、或没带钥匙段的构造口产物）。读者：设置文件判态 · `ccm` 不继承别的号的中转地址。
pub fn ours(url: &str) -> bool {
    relay_route_core::split_keyed_base_url(url).is_some()
        || relay_route_core::base_url_shape_ok(url)
}

/// ★ 判态（纯函数）：读出来的那一格 × 现在该贴的那一条（`None` ＝ 生成不了）。
pub(crate) fn optin_state(found: &SettingsBaseUrl, expected: Option<&str>) -> OptinState {
    match found {
        SettingsBaseUrl::Unreadable(_) => OptinState::Unreadable,
        SettingsBaseUrl::Unset => OptinState::Absent,
        SettingsBaseUrl::Set(u) if Some(u.as_str()) == expected => OptinState::Installed,
        SettingsBaseUrl::Set(u) if ours(u) => OptinState::Stale,
        SettingsBaseUrl::Set(_) => OptinState::Other,
    }
}

/// 一家「直接敲的也走中转」此刻的样子（「待办」那一件读它）。
pub struct OptinReport {
    pub state: OptinState,
    pub source: std::path::PathBuf,
    /// 要贴的那条地址（带钥匙）；已装或生成不了 ⇒ `None`。
    pub url: Option<String>,
}

/// 这一家的 [`OptinReport`]（家目录 · 那一家 · 表 · 已登记都是参数，判据喂夹具；「待办」按这台现取）。
pub fn optin_report_at(
    home: &std::path::Path,
    agent: &str,
    face: &SettingsEnvFace,
    routed: &[String],
    registered: bool,
) -> OptinReport {
    let (file, found) = (face.read)(home);
    let expected = match decide_launch(
        agent,
        &LaunchAccount::Undeclared,
        false,
        true,
        PORT,
        routed,
        registered,
    ) {
        // 这一发恒是 `/t/` ⇒ 插的是只许直通那一把，全权那一把不出后端。
        Endpoint::Inject { url, .. } => backend_relay::keyed_with_key_on_disk(home, &url),
        Endpoint::None => None,
    };
    let current = expected.as_deref();
    let state = optin_state(&found, current);
    let url = (state != OptinState::Installed)
        .then_some(current)
        .flatten()
        .map(str::to_string);
    OptinReport {
        state,
        source: file,
        url,
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/endpoint_tests.rs"]
mod tests;
