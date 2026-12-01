//! **起会话时这条会话的上游描述那一份**：接管 agent 原本的出网设置（没有 cc-monitor 时 agent 怎么出网，经 `ccm` 起之后照样怎么出网，
//! 代理在最外层：agent → 中转 → 后端的出网口 → 代理）· 用户自己的上游地址（[`super::plan::Direct::own_upstream`]）。两者可同时有。
//!
//! - 代理变量本身照「其余环境变量」继承（直路照调用方 · tmux 路照那台 tmux 的环境），一个都不剥：agent 别的出网（取网页 · MCP）照旧走代理。
//! - 这一发注入中转、而且设了代理 ⇒ 这一家认的免代理变量（每一形）设成「原来那一份 ＋ 中转口的主机」：模型请求直达中转口，不绕代理。
//!   随中转地址一起设（[`super::plan::Direct::relay_env`]），打印那一行与真跑同一份。
//! - 注入了中转、地址带着来处，而设了代理或上游是用户的 ⇒ 交回这条会话的那一份（[`Taken`]）：exec 之前落成上游描述
//!   （`accounts::relay::session_upstream`），中转按来处照它走代理、把请求发到用户的地址。
//!
//! 认哪几个变量由适配层申报（[`crate::agents::ProxyFace`]）；代理 URL · 免代理表怎么读只在出网口一处（`egress`），这里只认名字、拼表。

use super::plan::{Direct, Plan};
use crate::agents::ProxyFace;

/// 这条会话要留的上游描述那一份：来处 ＋ 继承来的、这一家认的出网设置变量（名, 值）原样 ＋ 用户自己的上游地址。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Taken {
    pub(crate) origin: String,
    pub(crate) egress: Vec<(String, String)>,
    /// 用户自己的上游地址（[`super::plan::Direct::own_upstream`]）。
    pub(crate) base: Option<String>,
    /// 起会话那个号：中转地址路由第 2 段（[`crate::accounts::relay::session_upstream::account_in`]）；没说是哪个号 ⇒ `None`。
    pub(crate) account: Option<String>,
    /// 进不进池子：按来处绑号的那一家带了 `--no-rotation`（[`super::plan::NoRotation::Origin`]）⇒ 假，别的都真。
    pub(crate) rotate: bool,
    /// 钉在起会话那个号（[`Taken::account`]）上：按来处绑号的那一家点了号起新会话（计划里那一形的钉，[`super::plan::PinSid::Origin`]）⇒ 真。
    /// 中转首见这条会话时照它钉。
    pub(crate) pin: bool,
}

/// 计划面入口那一下（`plan_of`）：直路注入了中转、这一家认的代理变量设了 ⇒ 补上免代理那几个变量；
/// 中转地址带着来处、有代理或上游是用户的、或这一家先不知道会话号（`bind` 是 [`crate::agents::Bind::Origin`]：中转按来处读起会话那个号与进不进池子）、
/// 或中转地址拼进了参数（[`super::plan::RelayVia::Args`]：会话归号读不到环境里的中转地址，照这一份认）
/// ⇒ 交回这条会话要留的那一份（exec 之前落盘）。
/// `face` ＝ 这一家申报的变量（没登记 ⇒ `None`）；`get` ＝ 继承来的环境（不继承：别名预览 ⇒ 答什么都没有）。
pub(crate) fn onto(
    plan: &mut Plan,
    face: Option<ProxyFace>,
    bind: Option<crate::agents::Bind>,
    get: &dyn Fn(&str) -> Option<String>,
) -> Option<Taken> {
    let Plan::Direct(d) = plan else {
        return None;
    };
    let url = d.relay.clone()?;
    let egress = face.map_or_else(Vec::new, |f| proxied(d, f, &url, get));
    // 中转地址拼进参数的那一家：会话进程环境里读不到它 ⇒ 总留一份，会话归号据它认「经本机中转」（`session_upstream::relayed`）。
    let spliced = d.relay_via == super::plan::RelayVia::Args;
    if egress.is_empty()
        && d.own_upstream.is_none()
        && bind != Some(crate::agents::Bind::Origin)
        && !spliced
    {
        return None;
    }
    let origin = url
        .rsplit('/')
        .next()
        .and_then(relay_route_core::parse_origin)
        .map(|o| o.token.to_string())?;
    Some(Taken {
        origin,
        egress,
        base: d.own_upstream.clone(),
        account: crate::accounts::relay::session_upstream::account_in(&url),
        rotate: d.no_rotation != Some(super::plan::NoRotation::Origin),
        pin: matches!(&d.pin, Some(p) if p.sid == super::plan::PinSid::Origin),
    })
}

/// 设了代理 ⇒ 免代理那几个变量补上中转口的主机（进 `relay_env`），交回继承来的出网设置变量原样；没设 ⇒ 空、不动。
fn proxied(
    d: &mut Direct,
    face: ProxyFace,
    url: &str,
    get: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let set = |n: &&str| {
        get(n)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(|v| (n.to_string(), v))
    };
    let via: Vec<(String, String)> = face.via.iter().filter_map(set).collect();
    if via.is_empty() {
        return Vec::new();
    }
    let skip: Vec<(String, String)> = face.skip.iter().filter_map(set).collect();
    let Ok(host) = upstream_url_core::parse(url).map(|u| u.host) else {
        return Vec::new();
    };
    let had = skip.first().map_or("", |(_, v)| v.as_str());
    let merged = if had
        .split([',', ' '])
        .any(|h| h.trim().eq_ignore_ascii_case(&host))
    {
        had.to_string()
    } else if had.is_empty() {
        host
    } else {
        format!("{had},{host}")
    };
    for n in face.skip {
        d.relay_env.retain(|(k, _)| k != n);
        d.relay_env.push((n.to_string(), merged.clone()));
    }
    via.into_iter().chain(skip).collect()
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/control/sessions/launch/ccm/egress_tests.rs"]
mod tests;
