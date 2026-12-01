//! 中转口的**门**〔`INVARIANTS §48.1a` 中转口的钥匙〕：钥匙的形状与进门三问（纯判定：只看请求头与钥匙，不读网络、不读盘）。
//!
//! 钥匙住哪、谁铸、怎么落盘是后端的事（`src/backend/relay/key.rs`，绑上口之后读回或铸好，经 `Relay::new` 交进来）。
//!
//! # 为什么要有这扇门（缺口，不是取舍）
//!
//! 中转听的是回环 TCP，而回环 TCP **没有权限位**：同机任何进程 —— 别的 OS 用户、
//! 浏览器里一张网页向 `127.0.0.1` 发的请求 —— 连得上它。门开着的时候，谁走 `/s/<agent>/<账号>/…`
//! 就能让中转代入那一行的凭据去打上游。路由键第三段（会话 id / nonce）**不是**认证：它是公开可铸的标签。
//!
//! # 进门三问（[`admit`]，顺序固定，都在读请求体之前）
//!
//! 1. 带 `Origin` ⇒ [`Verdict::Browser`]（**403**）—— 浏览器发的请求一律带它；claude CLI 现打不带；
//! 2. `Host` 不是回环字面量（或没有、或不止一个）⇒ [`Verdict::NotLoopbackHost`]（**421**，防 DNS rebinding）；
//! 3. 钥匙不对 ⇒ [`Verdict::BadKey`]（**403**）；段的形状先过 `relay_route_core::key_shape_ok`，再交宿主递进来的比对口（[`KeyCheck`]；宿主用 `creds_core::SecretKey::matches` 造，定长时间）。
//!    钥匙在路径第一段；`/s/` 路由路径里没有钥匙段时，看 `Authorization: Bearer` 里那一串：交给真 key 比对口（[`admit`] 的第三格，
//!    中转从上游选择那里问来递进来：是不是这条路由那个号号目录里那一把 key），答对 ⇒ [`Verdict::PassBearerKey`]，放行方摘掉那个头再往下走。
//!    门上有三把（[`Keys`]）：全权那一把（根钥匙，[`Scope::All`]；地址里不插它）· 只许直通那一把（[`Scope::Passthrough`]）·
//!    各条 `/s/` 路由的路由钥匙（只开它自己那一条，过门算 [`Scope::All`]）；这三把只在路径第一段里认，放进头里不认。
//!
//! 过了才剥掉 `/<钥匙>`，余下的交给 `route::parse`（一字不改）⇒ 表里没这一行仍是 **404**，与 403 可分。
//! 路由认出来之后再问一句 [`scope_refusal`]：直通那一把打 `/s/`（代入凭据）⇒ **403** `key-scope`。
//!
//! # 为什么要派生的两种（只许直通 · 路由钥匙）
//!
//! 有的家的上游地址只能经命令行参数交给它（argv 同机别的用户读得到），也会被它原样写进自己的日志。
//! `/t/` 插只许直通那一把：进门范围随下游鉴权头交给上游选择（`Credentials::pass_key_only`），只许直通进门的那一发只在它带的令牌
//! 就是池子里某个号盘上那一把时才换号，否则不代入凭据、请求得自己带登录头 ⇒ 漏了，别人顶多拿我们的中转转发**他自己**的请求、往活卡里塞几段假流。
//! `/s/` 用那一条路由的路由钥匙：漏了只开那一条路由，碰不到别的号；但那一条路由本身能被拿去代入那个号的 key
//! ⇒ 它不进参数：地址进环境变量的那一家照字面插进地址；地址只能进参数的那一家（Codex），地址里不带钥匙，
//! 那一家照号目录里自己的 key（只本人可读）发 `Authorization: Bearer`，门拿它问真 key 比对口、放行方摘掉。
//! 拿得到那把 key 的进程本来就能直打上游，经本机回环交给中转没有多一处暴露。
//!
//! # ⚠ 诚实边界
//!
//! - 钥匙挡的是「**读不到那个钥匙文件**的人」。能读你家目录（root、你自己的进程、你起的 agent）的，本来就能以你的身份跑东西。
//! - 文件在中转跑着的时候被人删掉 / 改掉 ⇒ 中转手里那一把与盘上对不上，新会话每一发 403（出声，不静默）；重起中转就好。

use super::http1::RequestHead;

/// 门拒绝时回的两个状态行。
pub const FORBIDDEN: &str = "403 Forbidden";
pub const MISDIRECTED: &str = "421 Misdirected Request";

/// 宿主递进来的一把钥匙的比对口：递来的一串是不是这一把（只回布尔；定长时间由宿主那一侧的钥匙类型保证）。
/// 门只调它 —— 不碰明文、不认装钥匙的类型（通信层不依赖业务 crate，`C2`）。
pub type KeyCheck = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// 路由钥匙的比对口：（钥匙段, 剥掉它之后的目标）⇒ 是不是那一条路由的那一把（宿主照路由从根钥匙派生；只对它自己那一条 `/s/` 成立）。
pub type RouteCheck = Box<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// 门上的三把钥匙（各是一个比对口）。
pub struct Keys {
    /// 全权：`/s/` 与 `/t/` 都过。
    pub full: KeyCheck,
    /// 只许直通：只过 `/t/`（[`scope_refusal`]）。
    pub pass: KeyCheck,
    /// 路由钥匙：只过它自己那一条 `/s/` 路由（比对口连目标一起看）。
    pub route: RouteCheck,
}

/// 过门的是哪一把。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    Passthrough,
}

/// 钥匙管不管得到这一条路由：直通那一把打 `/s/` ⇒ 拒绝的说法（状态行 · 原因头 · 一句为什么）；其余 ⇒ `None`。
pub fn scope_refusal(
    scope: Scope,
    mode: super::Mode,
) -> Option<(&'static str, &'static str, &'static str)> {
    (scope == Scope::Passthrough && mode == super::Mode::Substitute).then_some((
        FORBIDDEN,
        "key-scope",
        "relay: this relay key only opens passthrough routes (/t/); substitute routes (/s/) need that route's key",
    ))
}

/// 进门三问的结局。
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 过了：剥掉 `/<钥匙>` 之后的目标（交给 `route::parse`）＋ 过门的是哪一把。
    Pass(String, Scope),
    /// 过了，钥匙不在路径里、在 `Authorization: Bearer` 里：那一条 `/s/` 路由那个号自己的 key（地址只能进参数的那一家）。
    /// 目标原样（路径里没有钥匙段可剥）；**放行方要先摘掉那个头**再往下走（上游那一跳的鉴权头由上游选择照那一行写）。
    PassBearerKey(String),
    /// 带 `Origin` —— 浏览器发的。
    Browser,
    /// `Host` 不是回环字面量（或没有 / 不止一个）。
    NotLoopbackHost,
    /// 没钥匙 / 钥匙不对。
    BadKey,
}

impl Verdict {
    /// 拒绝那几格回什么：状态行 ＋ 原因头的值（`server::REASON_HEADER`）＋ 一句为什么。`Pass` ⇒ `None`。
    pub fn refusal(&self) -> Option<(&'static str, &'static str, &'static str)> {
        match self {
            Verdict::Pass(..) | Verdict::PassBearerKey(_) => None,
            Verdict::Browser => Some((
                FORBIDDEN,
                "browser-origin",
                "relay: requests carrying an Origin header are refused (browser pages may not use this port)",
            )),
            Verdict::NotLoopbackHost => Some((
                MISDIRECTED,
                "host-not-loopback",
                "relay: the Host header must be a loopback literal (127.0.0.1 / localhost / [::1])",
            )),
            Verdict::BadKey => Some((
                FORBIDDEN,
                "bad-key",
                "relay: missing or wrong relay key (first path segment)",
            )),
        }
    }
}

/// 真 key 比对口：（`Authorization: Bearer` 里那一串, 目标）⇒ 是不是这条 `/s/` 路由那个号号目录里那一把 key（只回布尔；
/// 定长比对与「那个号的 key 是哪一把」都在上游选择那一侧，中转问来递给门，`Destinations::key_opens`）。
pub type BearerCheck<'a> = &'a dyn Fn(&str, &str) -> bool;

/// 进门三问。纯函数：只看请求头与钥匙，不读网络、不读盘（`bearer` 是递进来的比对口，门只调它）。
pub fn admit(head: &RequestHead, keys: &Keys, bearer: BearerCheck<'_>) -> Verdict {
    if head
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("origin"))
    {
        return Verdict::Browser;
    }
    let mut hosts = head
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("host"));
    match (hosts.next(), hosts.next()) {
        (Some((_, h)), None) if host_header_is_loopback_literal(h) => {}
        _ => return Verdict::NotLoopbackHost,
    }
    let Some(after) = head.target.strip_prefix('/') else {
        return Verdict::BadKey;
    };
    let (seg, rest) = match after.find('/') {
        Some(i) => (&after[..i], &after[i..]),
        None => (after, ""),
    };
    // 形状闸：这一段长得不像钥匙（空 / 短 / 非小写十六进制）就不交给比对口；`/s/` 路由再看头里那一把。
    if rest.is_empty() || !relay_route_core::key_shape_ok(seg) {
        return bearer_key(head, bearer);
    }
    // 三把都比（各自定长时间），不按先比中哪把提前收工。路由钥匙只对它自己那一条路由成立 ⇒ 过了就是全权（那一条）。
    let full = (keys.full)(seg);
    let pass = (keys.pass)(seg);
    let route = (keys.route)(seg, rest);
    match (full || route, pass) {
        (true, _) => Verdict::Pass(rest.to_string(), Scope::All),
        (false, true) => Verdict::Pass(rest.to_string(), Scope::Passthrough),
        (false, false) => Verdict::BadKey,
    }
}

/// 路径里没有钥匙段的那一问：目标是 `/s/` 路由、`Authorization: Bearer <串>` 恰好一个、串不空、
/// 真 key 比对口答对 ⇒ [`Verdict::PassBearerKey`]；别的 ⇒ [`Verdict::BadKey`]。中转那三把钥匙放在头里不认（只在路径第一段里认）。
fn bearer_key(head: &RequestHead, bearer: BearerCheck<'_>) -> Verdict {
    let target = head.target.as_str();
    if !target.starts_with("/s/") {
        return Verdict::BadKey;
    }
    let mut auths = head
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("authorization"));
    let key = match (auths.next(), auths.next()) {
        (Some((_, v)), None) => v.trim().strip_prefix("Bearer ").map(str::trim),
        _ => None,
    };
    match key {
        Some(k) if !k.is_empty() && bearer(k, target) => Verdict::PassBearerKey(target.to_string()),
        _ => Verdict::BadKey,
    }
}

/// `Host` 那一格是不是回环字面量：`127.0.0.1` · `localhost` · `[::1]`，可带 `:<十进制口>`。大小写不敏感。
/// 防 DNS 重绑，只认三个字面量是设计；与上游那条「这个地址在不在本机」
/// （`upstream_url_core::upstream_is_loopback`，整个 `127/8`）是两个判定，不许并。
pub fn host_header_is_loopback_literal(raw: &str) -> bool {
    let h = raw.trim().to_ascii_lowercase();
    let name = if let Some(r) = h.strip_prefix('[') {
        match r.split_once(']') {
            Some((inner, tail)) if tail.is_empty() || port_ok(tail) => format!("[{inner}]"),
            _ => return false,
        }
    } else {
        match h.rsplit_once(':') {
            Some((n, p)) if port_ok(&format!(":{p}")) => n.to_string(),
            Some(_) => return false,
            None => h.clone(),
        }
    };
    matches!(name.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

fn port_ok(tail: &str) -> bool {
    tail.strip_prefix(':').is_some_and(|p| {
        !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok()
    })
}

#[cfg(test)]
#[path = "../../../tests/comms/outward/door_tests.rs"]
mod door_tests;
