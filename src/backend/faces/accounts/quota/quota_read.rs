//! **`quota-read` 的成品**（有类型的一份）：每个出过数的号一条 ＝ 那一条账的原数 ＋ 显示态 ＋ 写好的几行 · 「5h 那一格」· 开窗那一判；
//! 没出过数的号一条 ＝ 种类 · 登录 · 写好的几行 · 开窗那一判；顶上 ＝ 读答三态 · 那一句 · 号名 / 位名表。
//!
//! 时刻字逐格按一把钟写（[`TextClock`]）：按看的那一台的时区（请求信封的 `tz`，缺了按 UTC），金样按 UTC。
//! 账上的原数只在后端里用来写行（不上线）；每号几行与开窗那一判照显示态算（`faces/accounts/quota/quota_rows.rs`，唯一的行模型）。

use crate::agents::QuotaReading;
use crate::common::cells::{Tone, Words};
use crate::common::time::TextClock;
use crate::faces::accounts::quota::quota_rows::{self, Stamp, Written};
use backend_accounts::quota::facts::Kind;
use backend_accounts::quota::ledger::ReadState;
use backend_accounts::quota::name_words::{account_text_of, is_candidate, names};
use backend_accounts::quota::show::QuotaShow;
use backend_accounts::rotation::rules::decide::{WarmVerdict, WarmWhy};
pub(crate) use cmd_wire::accounts::quota::{
    AccountHead, Candidate, QuotaAccount, QuotaRead, QuotaUnseen, UnseenHead, UnseenUsage, Verdict,
    SLOT_5H,
};

/// 出过数的一个号交进出口的样子（时刻字还没写）。`agent` 是账上记的路由名，出口换成线上的 kind。
pub struct Seen {
    pub agent: String,
    pub account: String,
    pub seen_at: u64,
    pub reading: QuotaReading,
    pub show: QuotaShow,
    /// 开窗那一判（accounts 照这个号的事实判好的，`rules::decide::warm_verdict`）。
    pub warm: WarmVerdict,
}

/// 没出过数的一个号交进出口的样子：那一截 ＋ 开窗那一判。
pub struct Unseen {
    pub head: UnseenHead,
    pub warm: WarmVerdict,
}

/// 顶上那几格交进出口的样子。
pub struct Base {
    pub state: ReadState,
    pub reason: Option<String>,
    pub detail: Option<String>,
    pub path: Option<String>,
    pub now: u64,
    /// 此刻发得出去的号（家, 号名）：号按（家, 号名）认，两家同名的号各算各的。
    pub usable: Vec<(String, String)>,
    /// （（家, 号名）, 几点回来）。
    pub earliest: Option<((String, String), u64)>,
}

/// 出过数的一个号 ⇒ 成品那一条（照这台的注册表认家，[`account_of_among`]）。
pub fn account_of(s: Seen, clock: &TextClock) -> QuotaAccount {
    account_of_among(crate::agents::REGISTRY, s, clock)
}

/// [`account_of`] 的本体：路由名照交进来的注册表认家（[`reply_of_among`] 交它手里那一张）；号名的字照 `name_words`，不归这一格。
fn account_of_among(
    registry: &[crate::agents::Adapter],
    s: Seen,
    clock: &TextClock,
) -> QuotaAccount {
    let mut show = s.show;
    quota_rows::written(&mut show, s.reading.resets_at, clock);
    show.stamp(clock);
    let w = Written {
        seen_at_text: clock.text(s.seen_at),
        reading_reset_text: s
            .reading
            .resets_at
            .map(|t| Words(quota_rows::reset_at_text(t, clock))),
        overage: backend_accounts::quota::show::overage_of(
            &s.reading,
            show.kind,
            u64::try_from(clock.now).unwrap_or(0),
        ),
        unread_text: show
            .unread
            .as_ref()
            .map(|u| quota_rows::unread_text(u, u64::try_from(clock.now).unwrap_or(0))),
    };
    let agent =
        crate::agents::AgentKind::new(crate::agents::kind_of_route_among(registry, &s.agent));
    let rows = quota_rows::seen_block(agent.as_str(), &s.account, &mut show, &w);
    let sampled = quota_rows::sampled_text(&w);
    let warm = quota_rows::warm_of(s.warm, Some(&show), clock);
    QuotaAccount {
        head: AccountHead {
            agent,
            account: s.account,
            show: show.wire(),
        },
        rows,
        sampled,
        warm,
    }
}

/// 没出过数的一个号 ⇒ 成品那一条。
pub(crate) fn unseen_of(mut u: Unseen, clock: &TextClock) -> QuotaUnseen {
    u.head.usage = quota_rows::unseen_usage(u.head.kind);
    QuotaUnseen {
        rows: quota_rows::unseen_block(&u.head),
        warm: quota_rows::warm_of(u.warm, None, clock),
        head: u.head,
    }
}

/// 号名那一格要不要带是哪一家：`among` 里另有一家同名的号 ⇒ 这一家的叫法（号按（家, 号名）认）；否则 ⇒ 缺。
/// 那一家的叫法照交进来的注册表问 [`crate::agents::family_said_among`]。
pub(crate) fn family_tag(
    registry: &[crate::agents::Adapter],
    agent: &str,
    account: &str,
    among: &[(String, String)],
) -> Option<String> {
    if !among.iter().any(|(a, x)| x == account && a != agent) {
        return None;
    }
    let kind = crate::agents::kind_of_route_among(registry, agent);
    Some(crate::agents::family_said_among(registry, kind))
}

/// 号名那一格（[`account_text_of`]）：要带是哪一家的（[`family_tag`]）⇒ 带上。
pub(crate) fn name_in(
    registry: &[crate::agents::Adapter],
    agent: &str,
    account: &str,
    among: &[(String, String)],
) -> String {
    let name = account_text_of(agent, account);
    match family_tag(registry, agent, account, among) {
        Some(family) => copy_core::copy_text(
            "acct.verdict.ofAgent",
            &[("account", &name), ("agent", &family)],
        ),
        None => name,
    }
}

/// ★「现在还能不能发」那两行（唯一写法）：有号发得出去 ⇒「可发 · n 个号」＋ 哪几个；一个都发不出去 ⇒「均不可发」＋ 最早哪个几点回来（说不出 ⇒ 缺）。
fn verdict_of(
    registry: &[crate::agents::Adapter],
    usable: &[(String, String)],
    earliest: Option<&((String, String), u64)>,
    clock: &TextClock,
) -> Verdict {
    if !usable.is_empty() {
        let sep = copy_core::copy_text("kit.text.sep", &[]);
        let names: Vec<String> = usable
            .iter()
            .map(|(g, a)| name_in(registry, g, a, usable))
            .collect();
        return Verdict {
            text: Words(copy_core::copy_text(
                "acct.verdict.can",
                &[("n", &usable.len().to_string())],
            )),
            sub: Some(Words(names.join(&sep))),
            tone: Tone::Plain,
        };
    }
    let sub = earliest.map(|((agent, account), at)| {
        let account = account_text_of(agent, account);
        let at_text = clock.text(*at).0;
        Words(match clock.rel(*at) {
            Some(rel) => copy_core::copy_text(
                "acct.verdict.earliest",
                &[("account", &account), ("at", &at_text), ("rel", &rel.0)],
            ),
            None => copy_core::copy_text(
                "acct.verdict.earliestAt",
                &[("account", &account), ("at", &at_text)],
            ),
        })
    });
    Verdict {
        text: Words(copy_core::copy_text("acct.verdict.none", &[])),
        sub,
        tone: Tone::Fail,
    }
}

/// ★ 出口：交进来的原数与显示态 ⇒ `quota-read` 的成品（唯一一处；生产与金样都走它）。照这台的注册表（[`reply_of_among`]）。
pub fn reply_of(base: Base, seen: Vec<Seen>, unseen: Vec<Unseen>, clock: &TextClock) -> QuotaRead {
    reply_of_among(crate::agents::REGISTRY, base, seen, unseen, clock)
}

/// [`reply_of`] 的本体：注册表是参数（路由名认家 · 号名旁那一家的叫法都照它；判据拿替身家喂它）。
/// 号名本身的字（`_` · 账号 0 的短形）照 `name_words::account_text_of` 写，那一处读这台的注册表，不归这一格。
pub(crate) fn reply_of_among(
    registry: &[crate::agents::Adapter],
    base: Base,
    seen: Vec<Seen>,
    unseen: Vec<Unseen>,
    clock: &TextClock,
) -> QuotaRead {
    let text = quota_rows::head_text(
        base.state,
        seen.is_empty() && unseen.is_empty(),
        base.reason.as_deref(),
    );
    let candidates = seen
        .iter()
        .map(|s| {
            (
                crate::agents::AgentKind::new(crate::agents::kind_of_route_among(
                    registry, &s.agent,
                )),
                &s.account,
                s.show.kind,
            )
        })
        .chain(
            unseen
                .iter()
                .map(|u| (u.head.agent.clone(), &u.head.account, u.head.kind)),
        )
        .filter(|(_, a, _)| is_candidate(a))
        .map(|(agent, account, kind)| Candidate {
            agent,
            account: account.clone(),
            kind,
        })
        .collect();
    // 账读不懂 ⇒ 每个号都不发（判在 `warm_unreadable`），那一句带上顶上那一句（哪一份 · 为什么）。
    let unreadable = (base.state == ReadState::Unreadable)
        .then(|| text.as_ref().map(|w| w.0.clone()))
        .flatten();
    let warm_over = |mut w: quota_rows::Warm| {
        if let Some(why) = &unreadable {
            w = quota_rows::stamped(quota_rows::warm_unreadable(why, clock.now), clock);
        }
        w
    };
    let verdict = (base.state == ReadState::Present && !(seen.is_empty() && unseen.is_empty()))
        .then(|| verdict_of(registry, &base.usable, base.earliest.as_ref(), clock));
    QuotaRead {
        verdict,
        candidates,
        text,
        state: base.state,
        reason: base.reason,
        detail: base.detail,
        path: base.path,
        now: base.now,
        accounts: seen
            .into_iter()
            .map(|s| account_of_among(registry, s, clock))
            .map(|mut a| {
                a.warm = warm_over(a.warm);
                a
            })
            .collect(),
        unseen: unseen
            .into_iter()
            .map(|u| unseen_of(u, clock))
            .map(|mut u| {
                u.warm = warm_over(u.warm);
                u
            })
            .collect(),
        names: names(),
    }
}

/// 格目录里 `quota_read` 那一件的样本（登在 `registry/accounts.rs` 的 `products`）。
pub fn specimens() -> Vec<crate::faces::cells_catalog::Specimen> {
    vec![crate::faces::cells_catalog::node_of(&specimen())]
}

/// 格目录与出参对拍的样本：用真出口造（每个可缺的格都填上、每个列表都不空）。
pub(crate) fn specimen() -> QuotaRead {
    use crate::agents::QuotaStatus;
    use backend_accounts::quota::ledger::Source;
    use backend_accounts::quota::show::{LoginState, QuotaState, SlotShow, WindowShow};
    let clock = TextClock::new(1_000, &crate::common::time::Tz::default());
    let show = QuotaShow {
        kind: Kind::Sub,
        state: QuotaState::Refused,
        stale: false,
        unread: None,
        limiting: Some(SLOT_5H.into()),
        slots: vec![SlotShow {
            slot: SLOT_5H.into(),
            pct: Some(1),
            resets_at: Some(2_000),
            full: true,
            text: Words("1%".into()),
            tone: Tone::Plain,
            per_pct_text: Some(Words("p".into())),
            window: "five_hour".into(),
        }],
        login: LoginState::Ok,
        windows: vec![WindowShow {
            name: "five_hour".into(),
            key: Some(SLOT_5H.into()),
            pct: Some(1),
            resets_at: Some(2_000),
            resets_at_text: None,
            resets_at_rel_text: None,
            seen_at: 2_000,
            from: Source::Headers,
            tokens_per_pct: Some(25_000),
            per_pct_text: Some(Words("p".into())),
            lapsed: None,
            full: false,
            near: false,
            tone: Tone::Plain,
            row: None,
        }],
        usage: backend_accounts::quota::show::Usage {
            slot: Some(SLOT_5H.into()),
            window: Some(Words(SLOT_5H.into())),
            value: Words("1%".into()),
            reset: None,
            text: Words("5h 1%".into()),
            tone: Tone::Plain,
        },
    };
    let mut r = reply_of(
        Base {
            state: ReadState::Present,
            reason: Some("r".into()),
            detail: Some("d".into()),
            path: Some("/q".into()),
            now: 1_000,
            usable: vec![("agent".into(), "a".into())],
            earliest: Some((("agent".into(), "a".into()), 2_000)),
        },
        vec![Seen {
            agent: "agent".into(),
            account: "a".into(),
            seen_at: 2_000,
            reading: QuotaReading {
                status: Some(QuotaStatus::Allowed),
                refused: false,
                limiting: Some("five_hour".into()),
                resets_at: Some(2_000),
                windows: vec![crate::agents::QuotaWindow {
                    name: "five_hour".into(),
                    used: Some(0.01),
                    resets_at: Some(2_000),
                    warned_at: Some(0.5),
                }],
                overage: Some(crate::agents::QuotaOverage {
                    status: Some(QuotaStatus::Rejected),
                    resets_at: Some(2_000),
                    disabled: Some("off".into()),
                    in_use: false,
                }),
            },
            show,
            warm: WarmVerdict::Wait {
                until: Some(2_000),
                why: WarmWhy::Ticking,
            },
        }],
        vec![Unseen {
            head: UnseenHead {
                agent: crate::agents::AgentKind::new("agent"),
                account: "b".into(),
                kind: Kind::Sub,
                login: LoginState::NeedsLogin,
                usage: UnseenUsage {
                    slot: Some(SLOT_5H.into()),
                    window: Some(Words(SLOT_5H.into())),
                    value: Words("v".into()),
                    text: Words("5h v".into()),
                    tone: Tone::Plain,
                },
            },
            warm: WarmVerdict::Wait {
                until: None,
                why: WarmWhy::Login,
            },
        }],
        &clock,
    );
    // 真出口在这一份里给不出的那一格（读不出 · 一个号都没有时才有的那一句）：样本照类型填上。
    r.text = Some(Words("t".into()));
    r
}
