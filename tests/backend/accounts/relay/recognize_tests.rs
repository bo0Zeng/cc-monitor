//! 认号（`Accounts::recognized`）的判据：`/t/` 每一发照来处 · 真带的令牌 · 请求体身份认是哪个号。

use super::super::*;
use backend_relay::{Ask, Mode, RouteKey};

// ── `/t/` 每一发都按请求体里的账号身份认号（路由写明了号也核一次）─────────────────
//
// 替身：一个临时家（账号库里订阅号 b · d，各一份假身份）· 只在内存与临时目录里的额度账与轮换账本 ·
// 回包头由判据自己编（不连上游：`resolve` 交出去处、`observe` 收这一份回包头）。

const UUID_B: &str = "bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb";
const UUID_D: &str = "dddddddd-5555-4555-8555-dddddddddddd";
const UUID_NOBODY: &str = "99999999-4444-4444-8444-999999999999";
const AGENT: &str = "claude-code";
const SID: &str = "s-1";
/// 假令牌（只住临时家里的假凭据文件，不是任何真号的）。
const TOKEN_B: &str = "fake-access-token-of-b-0123456789";
const TOKEN_D: &str = "fake-access-token-of-d-0123456789";
const TOKEN_NOBODY: &str = "fake-access-token-of-nobody-01234";
/// 凭据的过期时刻：远在将来（不触发续令牌）。
const FAR_MS: u64 = 9_000_000_000_000;

struct Home {
    root: std::path::PathBuf,
}

impl Home {
    fn new(tag: &str) -> Self {
        let root = test_home::scratch(&format!("whose-{tag}"));
        for (id, uuid, token) in [("b", UUID_B, TOKEN_B), ("d", UUID_D, TOKEN_D)] {
            let dir = root.join("accts").join(id);
            std::fs::create_dir_all(&dir).expect("mkdir");
            std::fs::write(
                dir.join(".claude.json"),
                format!("{{\"oauthAccount\":{{\"accountUuid\":\"{uuid}\"}}}}"),
            )
            .expect("identity");
            std::fs::write(
                dir.join(".credentials.json"),
                format!(
                    "{{\"claudeAiOauth\":{{\"accessToken\":\"{token}\",\"refreshToken\":\"r-{id}\",\"expiresAt\":{FAR_MS}}}}}"
                ),
            )
            .expect("creds");
        }
        Self { root }
    }

    /// 号 `id` 盘上的凭据删掉（令牌读不到）。
    fn drop_creds(&self, id: &str) {
        std::fs::remove_file(self.root.join("accts").join(id).join(".credentials.json"))
            .expect("rm creds");
    }

    fn own(&self) -> crate::platform::fs::Own {
        crate::platform::fs::Own::issue_data_at(&self.root)
    }

    fn rotation_path(&self) -> std::path::PathBuf {
        self.root.join(crate::accounts::rotation::FILE_NAME)
    }

    /// 生产段的上游选择：空表 · 换号装上（账号库 b · d，续令牌只发本机一个关掉的口）· 额度账落在这个家里。
    fn accounts(&self) -> (Accounts, std::sync::Arc<Ledger>) {
        self.accounts_with(&[])
    }

    /// 同 [`Home::accounts`]，`api` 里的号在账号库里是按量号。
    fn accounts_with(&self, api: &[&str]) -> (Accounts, std::sync::Arc<Ledger>) {
        let api: Vec<String> = api.iter().map(|s| s.to_string()).collect();
        use crate::accounts::relay::rotate::{test_support::book_row, HistoryPorts, Hop};
        let quota = std::sync::Arc::new(Ledger::at(Some(
            self.root.join(crate::accounts::quota::ledger::FILE_NAME),
        )));
        let accts = self.root.join("accts");
        let hop = Hop::new(
            std::sync::Arc::new(crate::accounts::rotation::RotationStore::at(Some(
                self.rotation_path(),
            ))),
            std::sync::Arc::clone(&quota),
            Some(self.root.clone()),
            std::sync::Arc::new(move |_| {
                Some(acct_core::AccountBook {
                    accounts: ["b", "d"]
                        .iter()
                        .map(|id| book_row(id, Some(accts.join(id)), api.iter().any(|a| a == id)))
                        .collect(),
                })
            }),
            HistoryPorts {
                live: std::sync::Arc::new(std::collections::BTreeSet::new),
                once: std::sync::Arc::new(|_: &str| false),
                ring: std::sync::Arc::new(|| {}),
            },
            Some(dead_token_endpoint()),
        );
        let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
        let accounts = Accounts::new(
            RoutingTable::build(std::iter::empty()),
            upstreams,
            self.own(),
        )
        .recording_to(std::sync::Arc::clone(&quota))
        .rotating_with(hop);
        (accounts, quota)
    }

    fn session(&self) -> crate::accounts::rotation::rules::book::Session {
        crate::accounts::rotation::RotationStore::at(Some(self.rotation_path()))
            .now()
            .sessions[SID]
            .clone()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// 续令牌一律发到这里：本机一个刚关掉的口，绝不发到那一家的真端点。
fn dead_token_endpoint() -> crate::accounts::oauth::TokenEndpoint {
    let port =
        std::net::TcpListener::bind(std::net::SocketAddr::new(crate::common::net::LOOPBACK, 0))
            .and_then(|l| l.local_addr())
            .expect("bind")
            .port();
    crate::accounts::oauth::TokenEndpoint {
        base: backend_relay::base_of(&format!("http://127.0.0.1:{port}")).expect("base"),
        rest: "/v1/oauth/token".into(),
        deadline: std::time::Duration::from_millis(2_000),
    }
}

/// 请求体：`uuid` ＝ 账号身份那一格（`None` ⇒ 没有这一格）。
fn body_of(uuid: Option<&str>) -> Vec<u8> {
    let mut v = serde_json::json!({
        "model": "m",
        "messages": [{"role": "user", "content": "你好"}],
        "stream": true,
    });
    if let Some(uuid) = uuid {
        let user_id = format!(
            "{{\"device_id\":\"{}\",\"account_uuid\":\"{uuid}\",\"session_id\":\"{SID}\"}}",
            "d".repeat(64)
        );
        v["metadata"] = serde_json::json!({ "user_id": user_id });
    }
    serde_json::to_vec(&v).expect("json")
}

/// 走 `/t/<家>/<route>/…` 发一发（不带令牌）。
fn send(accounts: &Accounts, route: &str, body: &[u8]) -> String {
    send_with(accounts, route, body, None)
}

/// 走 `/t/<家>/<route>/…` 发一发：问去处 ⇒ 记下标签 ⇒ 交一份带 5 小时与周窗的回包头。回这一发的标签。
/// `token`：下游那一发鉴权头里带的访问令牌（`None` ⇒ 不带鉴权头）。
fn send_with(accounts: &Accounts, route: &str, body: &[u8], token: Option<&str>) -> String {
    let key = RouteKey {
        seg1: AGENT.to_string(),
        seg2: route.to_string(),
    };
    let bearer = token.map(|t| format!("Bearer {t}"));
    let creds: Vec<(&'static str, &str)> = bearer
        .iter()
        .map(|v| ("Authorization", v.as_str()))
        .collect();
    let ask = Ask {
        method: "POST",
        path: "/v1/messages",
        label: SID,
        origin: None,
        body,
        heads: &[],
        credentials: comms_outward::Credentials::new(&creds),
    };
    let mut tag = None;
    accounts.resolve(Mode::Passthrough, &key, &ask, &mut |d| {
        if let comms_outward::Destination::Passthrough { tag: t, .. } = d {
            tag = Some(t.to_string());
        }
    });
    let tag = tag.expect("直通的一发交的是原样转发");
    let h = |k: &str, v: &str| (k.to_string(), v.to_string());
    let headers = [
        h("anthropic-ratelimit-unified-status", "allowed"),
        h(
            "anthropic-ratelimit-unified-representative-claim",
            "five_hour",
        ),
        h("anthropic-ratelimit-unified-5h-utilization", "0.1"),
        h("anthropic-ratelimit-unified-5h-reset", "4000000000"),
        h("anthropic-ratelimit-unified-7d-utilization", "0.27"),
        h("anthropic-ratelimit-unified-7d-reset", "4000600000"),
    ];
    accounts.observe(
        Mode::Passthrough,
        &key,
        &ask,
        &comms_outward::Heard {
            tag: &tag,
            status: 200,
            headers: &headers,
            body: b"",
        },
    );
    tag
}

/// 额度账上这个号有哪几格窗口（没这个号 ⇒ 空）。
fn windows_of(quota: &Ledger, account: &str) -> Vec<String> {
    quota
        .entry(AGENT, account)
        .map(|o| o.reading.windows.iter().map(|w| w.name.clone()).collect())
        .unwrap_or_default()
}

/// ① 拿 b 的令牌走 d 的路由（请求体身份是 b）⇒ 这一发记给 b：b 有这一格周窗，d 名下没有；标签与起始号都是 b。
#[test]
fn a_request_routed_as_d_but_carrying_b_is_booked_under_b() {
    let home = Home::new("b-on-d");
    let (accounts, quota) = home.accounts();
    let tag = send(&accounts, "d", &body_of(Some(UUID_B)));
    assert_eq!(tag, "b");
    assert!(windows_of(&quota, "b").contains(&"seven_day".to_string()));
    assert!(
        windows_of(&quota, "d").is_empty(),
        "{:?}",
        windows_of(&quota, "d")
    );
    assert_eq!(home.session().start, "b");
    // 事实那一头：d 自己的回包从没带过 7d ⇒ d 不被当成有周窗（11-18 11:21 j → r 那一判就是一格别号的 7d 记到了 j 名下）。
    let now = crate::common::time::now_secs();
    let fact = |id: &str| {
        crate::accounts::quota::facts::fact_of(
            id,
            quota.entry("claude-code", id).as_ref(),
            crate::accounts::quota::facts::Kind::Sub,
            crate::accounts::quota::show::LoginState::Ok,
            None,
            now,
            &crate::agents::claudecode::quota::key_of,
            &crate::accounts::quota::facts::Measured {
                rate: &|_| None,
                per_pct: &|_| None,
                load: &|_| None,
            },
            &|t| t.to_string(),
        )
    };
    let d = fact("d");
    assert!(d.windows.iter().all(|w| w.key != "7d"), "{d:?}");
    let b = fact("b");
    assert!(b.windows.iter().any(|w| w.key == "7d"), "{b:?}");
}

/// ② 路由 d、身份也是 d ⇒ 记给 d（同今天）。
#[test]
fn a_request_routed_as_d_carrying_d_is_booked_under_d() {
    let home = Home::new("d-on-d");
    let (accounts, quota) = home.accounts();
    assert_eq!(send(&accounts, "d", &body_of(Some(UUID_D))), "d");
    assert!(windows_of(&quota, "d").contains(&"seven_day".to_string()));
    assert!(windows_of(&quota, "b").is_empty());
}

/// ③ 路由 d、身份在账号库里谁都对不上 ⇒ 不记给 d（记在「未指定账号」名下）。
#[test]
fn a_request_routed_as_d_carrying_a_stranger_is_not_booked_under_d() {
    let home = Home::new("nobody-on-d");
    let (accounts, quota) = home.accounts();
    let tag = send(&accounts, "d", &body_of(Some(UUID_NOBODY)));
    assert_eq!(tag, relay_route_core::UNDECLARED_ACCOUNT_SEGMENT);
    assert!(
        windows_of(&quota, "d").is_empty(),
        "{:?}",
        windows_of(&quota, "d")
    );
}

/// ④ 路由 d、不带令牌、请求体里也没有身份这一格 ⇒ 照路由记给 d（两样凭据都没有，只能信路由）。
#[test]
fn a_request_routed_as_d_without_an_identity_cell_stays_under_d() {
    let home = Home::new("absent-on-d");
    let (accounts, quota) = home.accounts();
    assert_eq!(send(&accounts, "d", &body_of(None)), "d");
    assert!(windows_of(&quota, "d").contains(&"seven_day".to_string()));
}

/// ⑤ 会话不轮换、路由 d、身份 b ⇒ 轮换账本上起始号与在用号都是 b，换号记录里没有「d 换到 b」那一笔；接着的几发照旧走 b。
#[test]
fn a_session_routed_as_d_carrying_b_starts_on_b_without_a_fake_swap() {
    let home = Home::new("start-b");
    let (accounts, _quota) = home.accounts();
    for _ in 0..2 {
        assert_eq!(send(&accounts, "d", &body_of(Some(UUID_B))), "b");
    }
    let s = home.session();
    assert_eq!((s.start.as_str(), s.current.as_str()), ("b", "b"));
    let log = serde_json::to_string(&s.log).expect("json");
    assert!(!log.contains("\"d\""), "换号记录里出现了 d：{log}");
}

/// ⑥ 路由 d、d 盘上的身份读不到（没登录 · 文件不在）⇒ 说不出 d 是谁，照路由记给 d，不当成「对不上」记到未指定账号。
#[test]
fn a_request_routed_as_d_whose_own_identity_is_unreadable_stays_under_d() {
    let home = Home::new("d-unreadable");
    std::fs::remove_file(home.root.join("accts").join("d").join(".claude.json")).expect("rm");
    let (accounts, quota) = home.accounts();
    assert_eq!(send(&accounts, "d", &body_of(Some(UUID_NOBODY))), "d");
    assert!(windows_of(&quota, "d").contains(&"seven_day".to_string()));
}

/// ⑦ 路由 d、d 盘上的身份读不到、请求体身份是 b（认得出）⇒ 记给 b：说不出路由号是谁，不等于信路由。
#[test]
fn a_request_routed_as_d_whose_own_identity_is_unreadable_but_carrying_b_is_booked_under_b() {
    let home = Home::new("b-on-unreadable-d");
    std::fs::remove_file(home.root.join("accts").join("d").join(".claude.json")).expect("rm");
    let (accounts, quota) = home.accounts();
    assert_eq!(send(&accounts, "d", &body_of(Some(UUID_B))), "b");
    assert!(windows_of(&quota, "d").is_empty());
}

// ── `/t/` 照那一发真带的令牌认号（令牌先于请求体身份）──────────────────────────

/// ⑩ 拿 b 的令牌走 d 的路由、请求体里没有身份格（11-10 那一发的形）⇒ 记给 b，d 名下没有周窗。
#[test]
fn a_request_routed_as_d_carrying_b_token_without_identity_is_booked_under_b() {
    let home = Home::new("tok-b-on-d");
    let (accounts, quota) = home.accounts();
    assert_eq!(
        send_with(&accounts, "d", &body_of(None), Some(TOKEN_B)),
        "b"
    );
    assert!(windows_of(&quota, "b").contains(&"seven_day".to_string()));
    assert!(
        windows_of(&quota, "d").is_empty(),
        "{:?}",
        windows_of(&quota, "d")
    );
    assert_eq!(home.session().start, "b");
}

/// ⑪ 令牌是 b 的、请求体身份说是 d ⇒ 照令牌记给 b（额度跟着鉴权走，不跟着身份格走）。
#[test]
fn the_token_outranks_the_identity_cell() {
    let home = Home::new("tok-over-body");
    let (accounts, quota) = home.accounts();
    assert_eq!(
        send_with(&accounts, "d", &body_of(Some(UUID_D)), Some(TOKEN_B)),
        "b"
    );
    assert!(windows_of(&quota, "d").is_empty());
}

/// ⑫ 令牌是 d 的、路由 d ⇒ 记给 d（对照：认得出就照实记）。
#[test]
fn a_request_routed_as_d_carrying_d_token_is_booked_under_d() {
    let home = Home::new("tok-d-on-d");
    let (accounts, quota) = home.accounts();
    assert_eq!(
        send_with(&accounts, "d", &body_of(None), Some(TOKEN_D)),
        "d"
    );
    assert!(windows_of(&quota, "d").contains(&"seven_day".to_string()));
    assert!(windows_of(&quota, "b").is_empty());
}

/// ⑬ 带了令牌、账号库里谁的令牌都对不上（d 的读得到、不是它）⇒ 记 `_`，不照路由猜是 d。
#[test]
fn a_token_recognized_by_nobody_is_booked_as_undeclared() {
    let home = Home::new("tok-nobody");
    let (accounts, quota) = home.accounts();
    let undeclared = relay_route_core::UNDECLARED_ACCOUNT_SEGMENT;
    assert_eq!(
        send_with(&accounts, "d", &body_of(Some(UUID_D)), Some(TOKEN_NOBODY)),
        undeclared
    );
    assert!(windows_of(&quota, "d").is_empty());
}

/// ⑭ 带了令牌、谁都对不上、路由号 d 盘上的令牌读不到 ⇒ 说不出不是 d，照请求体身份那一条（身份是 d ⇒ 记给 d）。
#[test]
fn an_unreadable_route_token_falls_back_to_the_identity_cell() {
    let home = Home::new("tok-d-unreadable");
    home.drop_creds("d");
    let (accounts, quota) = home.accounts();
    assert_eq!(
        send_with(&accounts, "d", &body_of(Some(UUID_D)), Some(TOKEN_NOBODY)),
        "d"
    );
    assert!(windows_of(&quota, "d").contains(&"seven_day".to_string()));
}

/// ⑯ 路由没说是谁（`_`）、带的是 b 的令牌 ⇒ 记给 b。
#[test]
fn an_undeclared_route_carrying_b_token_is_booked_under_b() {
    let home = Home::new("tok-b-on-undeclared");
    let (accounts, quota) = home.accounts();
    let undeclared = relay_route_core::UNDECLARED_ACCOUNT_SEGMENT;
    assert_eq!(
        send_with(&accounts, undeclared, &body_of(None), Some(TOKEN_B)),
        "b"
    );
    assert!(windows_of(&quota, "b").contains(&"seven_day".to_string()));
}

/// ⑰ 鉴权头不是那一家放访问令牌的形状（前缀对不上）⇒ 令牌说不出，照请求体身份（d）。
#[test]
fn an_auth_header_of_another_shape_falls_back_to_the_identity_cell() {
    let home = Home::new("tok-other-shape");
    let (accounts, _quota) = home.accounts();
    let key = RouteKey {
        seg1: AGENT.to_string(),
        seg2: "d".to_string(),
    };
    let body = body_of(Some(UUID_D));
    let basic = format!("Basic {TOKEN_B}");
    let creds = [("Authorization", basic.as_str())];
    let ask = Ask {
        method: "POST",
        path: "/v1/messages",
        label: SID,
        origin: None,
        body: &body,
        heads: &[],
        credentials: comms_outward::Credentials::new(&creds),
    };
    assert_eq!(
        accounts.recognized(Mode::Passthrough, &key, &ask).0.seg2,
        "d"
    );
}

/// ⑱ 同一把令牌对上两个号：路由号在里面 ⇒ 路由号；路由没说是谁 ⇒ 认不出是谁，记 `_`。
#[test]
fn a_token_held_by_two_accounts_is_the_route_or_nobody() {
    let home = Home::new("tok-twice");
    std::fs::write(
        home.root.join("accts").join("d").join(".credentials.json"),
        format!("{{\"claudeAiOauth\":{{\"accessToken\":\"{TOKEN_B}\",\"refreshToken\":\"r-d\",\"expiresAt\":{FAR_MS}}}}}"),
    )
    .expect("creds");
    let (accounts, _quota) = home.accounts();
    let undeclared = relay_route_core::UNDECLARED_ACCOUNT_SEGMENT;
    assert_eq!(
        send_with(&accounts, "d", &body_of(None), Some(TOKEN_B)),
        "d"
    );
    assert_eq!(
        send_with(&accounts, undeclared, &body_of(None), Some(TOKEN_B)),
        undeclared
    );
}

/// ⑲ 路由号是按量号（鉴权是 key）⇒ 不照令牌认，照路由。
#[test]
fn an_api_key_route_is_not_told_by_token() {
    let home = Home::new("tok-api-route");
    let (accounts, _quota) = home.accounts_with(&["d"]);
    let key = RouteKey {
        seg1: AGENT.to_string(),
        seg2: "d".to_string(),
    };
    let body = body_of(None);
    let bearer = format!("Bearer {TOKEN_B}");
    let creds = [("Authorization", bearer.as_str())];
    let ask = Ask {
        method: "POST",
        path: "/v1/messages",
        label: SID,
        origin: None,
        body: &body,
        heads: &[],
        credentials: comms_outward::Credentials::new(&creds),
    };
    assert_eq!(
        accounts.recognized(Mode::Passthrough, &key, &ask).0.seg2,
        "d"
    );
}

/// ⑮ 令牌只在进程里比：认号那几行 warn 里没有令牌，换号账本与额度账落的盘上也没有。
#[test]
fn the_token_never_reaches_a_log_line_or_the_disk() {
    let home = Home::new("tok-secret");
    let (accounts, _quota) = home.accounts();
    let lines = test_meters::heard(|| {
        send_with(&accounts, "d", &body_of(None), Some(TOKEN_B));
        send_with(&accounts, "d", &body_of(None), Some(TOKEN_NOBODY));
    });
    assert!(
        lines.iter().any(|l| l.contains("路由写的号")),
        "非空对照：认号那一行该说了：{lines:?}"
    );
    for l in &lines {
        assert!(
            !l.contains(TOKEN_B) && !l.contains(TOKEN_NOBODY),
            "令牌进了日志：{l}"
        );
    }
    for f in [
        home.rotation_path(),
        home.root.join(crate::accounts::quota::ledger::FILE_NAME),
    ] {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(!text.is_empty(), "非空对照：{f:?} 该落了盘");
        assert!(
            !text.contains(TOKEN_B) && !text.contains(TOKEN_NOBODY),
            "令牌落了盘：{f:?}"
        );
    }
}

/// 这一段里「路由写的号」那几行 warn（别的 warn 不算）。
fn said_about_route(f: impl FnOnce()) -> Vec<String> {
    test_meters::heard(f)
        .into_iter()
        .filter(|l| l.contains("路由写的号"))
        .collect()
}

/// ⑧ 同一个号连发几次身份对不上 ⇒ warn 只一行；认出的号变了（b ⇒ 谁都对不上）再一行。
#[test]
fn a_mismatch_is_warned_once_and_again_only_when_the_recognized_account_changes() {
    let home = Home::new("warn-once");
    let (accounts, _quota) = home.accounts();
    let lines = said_about_route(|| {
        for _ in 0..3 {
            send(&accounts, "d", &body_of(Some(UUID_B)));
        }
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("对不上"), "{lines:?}");
    let lines = said_about_route(|| {
        for _ in 0..2 {
            send(&accounts, "d", &body_of(Some(UUID_NOBODY)));
        }
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    let undeclared = relay_route_core::UNDECLARED_ACCOUNT_SEGMENT;
    assert!(lines[0].contains("对不上"), "{lines:?}");
    assert!(
        lines[0].contains(&format!("照 {undeclared} 记")),
        "{lines:?}"
    );
    // 中间一发没有身份格（盲区，照路由）不算认出的变了：再拿 b 的身份来，b 那一行已说过就不再说。
    let lines = said_about_route(|| {
        send(&accounts, "d", &body_of(Some(UUID_B)));
        send(&accounts, "d", &body_of(None));
        send(&accounts, "d", &body_of(Some(UUID_B)));
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    // 对上了一发（身份就是 d）⇒ 上次认出的忘掉：之后再拿 b 的身份来，照样再说一行。
    let lines = said_about_route(|| {
        send(&accounts, "d", &body_of(Some(UUID_D)));
        send(&accounts, "d", &body_of(Some(UUID_B)));
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
}

/// ⑨ 两种原因各一句：路由号盘上的身份读不到（认出是 b）不说成「对不上」。
#[test]
fn an_unreadable_route_identity_is_said_apart_from_a_mismatch() {
    let home = Home::new("warn-unreadable");
    std::fs::remove_file(home.root.join("accts").join("d").join(".claude.json")).expect("rm");
    let (accounts, _quota) = home.accounts();
    let lines = said_about_route(|| {
        for _ in 0..2 {
            send(&accounts, "d", &body_of(Some(UUID_B)));
        }
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("读不到"), "{lines:?}");
    assert!(!lines[0].contains("对不上"), "{lines:?}");
    // 中间一发认不出谁（照路由记给 d）⇒ 认出的变回路由号；再拿 b 的身份来，再说一行。
    let lines = said_about_route(|| {
        send(&accounts, "d", &body_of(Some(UUID_NOBODY)));
        send(&accounts, "d", &body_of(Some(UUID_B)));
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    // d 登录上了（身份读得到、不是 b）：认出的还是 b，原因换了 ⇒ 再说一行「对不上」。
    std::fs::write(
        home.root.join("accts").join("d").join(".claude.json"),
        format!("{{\"oauthAccount\":{{\"accountUuid\":\"{UUID_D}\"}}}}"),
    )
    .expect("identity");
    let lines = said_about_route(|| {
        for _ in 0..2 {
            send(&accounts, "d", &body_of(Some(UUID_B)));
        }
    });
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("对不上"), "{lines:?}");
}
