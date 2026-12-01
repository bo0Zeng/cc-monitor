//! 认号：`/t/` 这一发记给哪个号（[`Accounts::recognized`]）—— 起会话那个号与进不进池子照来处那份上游描述，
//! 再照真带的令牌，再照请求体身份。`Accounts` 本体与 `resolve` 那张决策表在 `relay/mod.rs`。

use super::{rotate, session_upstream, Accounts};
use backend_relay::{Ask, Mode, RouteKey};

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/recognize_tests.rs"]
mod tests;

/// 认出的号不是路由写的号，凭的是什么（[`Accounts::tell`] 那一行 warn 照它说）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MismatchBy {
    /// 路由号盘上的身份读不到，请求体里的身份认出是别的号。
    Blank,
    /// 请求体里的账号身份对不上路由号。
    Body,
    /// 这一发带的令牌对不上路由号。
    Token,
}

impl Accounts {
    /// ★ 起会话的号（路由第 2 段）**只在这一处**定 —— 轮换的起始号、额度账记在谁名下、换号记录都跟着它。
    /// `/t/` 每一发都照它真带的凭据认号，不只地址里是 `_` 的那几发：
    /// 下游原样带上来的令牌是谁的，这一发用的就是谁的额度（一个进程拿 b 的令牌、走 d 的路由时，回包头是 b 的）。
    /// 先照令牌（[`rotate::Hop::holder`]），令牌说不出再照请求体里的账号身份（[`rotate::Hop::recognize`]）：
    /// - 认出一个号、与地址里写的不同 ⇒ 当作地址里写的就是它，另记一行 warn（路由号与实际号，不带令牌；只在认出的号或原因变了的那一下，[`Accounts::tell`]）；
    /// - 带了令牌、说得出不是路由号又认不出是谁 · 有身份、账号库里谁都对不上 ⇒ 当作 `_`（不记给地址里写的号）；
    /// - 两样都说不出（没带令牌、请求体里也没有身份这一格）⇒ 照地址里写的。
    ///
    /// `/s/` 不认：那一形的鉴权由表里那一行代入，号就是地址里写的那个。
    ///
    /// 一起交回起会话那一刻进不进池子（真 ＝ 照常轮换）与点没点号钉住（真 ＝ 首见时钉在起会话那个号上，[`rotate::Hop::pin_new`]），同出 [`session_upstream::bound`]；
    /// 再一起交回这一发带的令牌是不是账号库里这一家某个订阅号盘上那一把（`/t/` 上 [`rotate::Hop::holder`] 答 `Is`，
    /// 换号许不许照它判，[`Accounts::may_swap`]；令牌只比这一次）。
    pub(super) fn recognized(
        &self,
        mode: Mode,
        key: &RouteKey,
        ask: &Ask<'_>,
    ) -> (RouteKey, bool, bool, bool) {
        // 先不知道会话号的那一家：起会话那个号与进不进池子照这一发的来处那份上游描述（[`session_upstream::bound`]）。
        let bind = crate::agents::bind_among(
            crate::agents::REGISTRY,
            crate::agents::kind_of_route(&key.seg1).as_str(),
        );
        let (key, rotate, pin) = match self.own.root() {
            Some(data) => {
                let b = session_upstream::bound(
                    data.as_path(),
                    bind,
                    &key.seg2,
                    ask.origin.map(|o| o.token.as_str()),
                );
                (
                    RouteKey {
                        seg1: key.seg1.clone(),
                        seg2: b.account,
                    },
                    b.rotate,
                    b.pin,
                )
            }
            None => (key.clone(), true, false),
        };
        let (key, holds) = self.by_credentials(mode, &key, ask);
        (key, rotate, holds, pin)
    }

    /// [`Self::recognized`] 照真带的凭据认号的那一半（起会话的号已照来处定好）；连同令牌是不是池子里一个号的。
    fn by_credentials(&self, mode: Mode, key: &RouteKey, ask: &Ask<'_>) -> (RouteKey, bool) {
        let (Mode::Passthrough, Some(h)) = (mode, self.hop.as_ref()) else {
            return (key.clone(), false);
        };
        let holder = h.holder(&key.seg1, ask.credentials, &key.seg2);
        let holds = matches!(holder, rotate::Holder::Is(_));
        (self.by_holder(h, holder, key, ask), holds)
    }

    /// [`Self::by_credentials`] 照令牌（`holder`，已比过）再照请求体身份认号。
    fn by_holder(
        &self,
        h: &rotate::Hop,
        holder: rotate::Holder,
        key: &RouteKey,
        ask: &Ask<'_>,
    ) -> RouteKey {
        let undeclared = relay_route_core::UNDECLARED_ACCOUNT_SEGMENT;
        let by_token = match holder {
            rotate::Holder::Is(id) => Some(id),
            rotate::Holder::Nobody => Some(undeclared.to_string()),
            rotate::Holder::Unsaid => None,
        };
        if let Some(id) = by_token {
            if id == key.seg2 {
                self.tell(key, None, MismatchBy::Token);
                return key.clone();
            }
            if key.seg2 != undeclared {
                self.tell(key, Some(&id), MismatchBy::Token);
            }
            return RouteKey {
                seg1: key.seg1.clone(),
                seg2: id,
            };
        }
        let seen = if key.seg2 == undeclared {
            h.recognize(&key.seg1, ask.body)
        } else {
            let speaks = h.speaks_for(&key.seg1, ask.body, &key.seg2);
            // 身份就是路由写的号 ⇒ 照路由，上次认出的号也忘掉（之后再对不上照样说一行）。
            if speaks == rotate::Speaks::Yes {
                self.tell(key, None, MismatchBy::Body);
                return key.clone();
            }
            // 令牌说不出、请求体也无从比（没有身份格 · 按量号 …）⇒ 照路由。
            if speaks == rotate::Speaks::Mute {
                return key.clone();
            }
            let seen = match h.recognize(&key.seg1, ask.body) {
                Some(id) if id != key.seg2 => id,
                // 路由号自己的身份读不到、也认不出别的号 ⇒ 照路由（认出的变回路由号，上次认出的忘掉）。
                _ if speaks == rotate::Speaks::Blank => {
                    self.tell(key, None, MismatchBy::Blank);
                    return key.clone();
                }
                _ => undeclared.to_string(),
            };
            let why = if speaks == rotate::Speaks::Blank {
                MismatchBy::Blank
            } else {
                MismatchBy::Body
            };
            self.tell(key, Some(&seen), why);
            Some(seen)
        };
        match seen {
            Some(id) => RouteKey {
                seg1: key.seg1.clone(),
                seg2: id,
            },
            None => key.clone(),
        }
    }

    /// 路由写的号 `key` 这一发认出的是 `seen`（`None` ＝ 就是路由号）：认出的号或原因跟上次不一样才打一行 warn（不带令牌）；
    /// 三种原因各一句（[`MismatchBy`]）。
    fn tell(&self, key: &RouteKey, seen: Option<&str>, why: MismatchBy) {
        let mut told = self.told.lock().unwrap_or_else(|e| e.into_inner());
        let k = (key.seg1.clone(), key.seg2.clone());
        let Some(seen) = seen else {
            told.remove(&k);
            return;
        };
        if told.get(&k).is_some_and(|(s, w)| s == seen && *w == why) {
            return;
        }
        told.insert(k, (seen.to_string(), why));
        drop(told);
        match why {
            MismatchBy::Blank => tracing::warn!(
                "[rotate] 路由写的号 {} 盘上的账号身份读不到，请求体里的身份认出是 {seen}：照 {seen} 记",
                key.seg2
            ),
            MismatchBy::Body => tracing::warn!(
                "[rotate] 路由写的号 {} 与请求体里的账号身份对不上：照 {seen} 记",
                key.seg2
            ),
            MismatchBy::Token => tracing::warn!(
                "[rotate] 路由写的号 {} 与这一发带的令牌对不上：照 {seen} 记",
                key.seg2
            ),
        }
    }
}
