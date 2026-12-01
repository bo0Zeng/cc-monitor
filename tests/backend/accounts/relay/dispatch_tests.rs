//! 中转照备好的去处发（`dispatch_go`）：上游照这一发最后带的头名挑。照生产注册表里 Codex 那一行；令牌 · 账号身份都是造的。

use super::*;
use backend_relay::Mode;

const CODEX: &str = "codex";

/// 照 `go` 发一发（下游带 `names` 那几个头名），交回挑到的上游；不是换头那一发 ⇒ `None`。
fn upstream_of(go: Go, names: &[&str]) -> Option<backend_relay::Base> {
    let table = RoutingTable::build(std::iter::empty());
    let ups = super::super::Upstreams::from_env(&|_| None).expect("内置默认");
    let key = RouteKey {
        seg1: CODEX.to_string(),
        seg2: "k".to_string(),
    };
    let mut seen = None;
    dispatch_go(&table, &ups, Mode::Passthrough, &key, names, go, &mut |d| {
        if let Destination::Substitute { upstream, .. } = d {
            seen = Some(upstream.clone());
        }
    });
    seen
}

/// 那一家访问令牌那一格（造的）。
fn bearer(token: &str) -> (&'static str, HeadValue) {
    (
        "Authorization",
        HeadValue::Token {
            prefix: "Bearer ",
            token: SecretKey::new(token.to_string()),
        },
    )
}

/// ★ 目录 key 号起的会话（下游不带 `ChatGPT-Account-ID`）换到订阅号、写上它 ⇒ 挑 `https://chatgpt.com/backend-api/codex`，
/// 不是 API 那一支（订阅号的令牌不发到 API 端点）。
#[test]
fn a_session_started_on_a_key_moving_to_a_subscription_goes_to_the_subscription_upstream() {
    let go = Go::Sub {
        account: "s".to_string(),
        heads: vec![
            bearer("made-up-sub-token"),
            (
                "ChatGPT-Account-ID",
                HeadValue::Plain("made-up-account".to_string()),
            ),
        ],
        strip: Vec::new(),
        body: None,
    };
    assert_eq!(
        upstream_of(go, &["Authorization", "thread-id"]).expect("该是换头那一发"),
        backend_relay::base_of("https://chatgpt.com/backend-api/codex").expect("base")
    );
}

/// 反过来（订阅号起的会话换到目录 key 号）：剥掉的账号身份头当没带 ⇒ 挑 API 那一支。
#[test]
fn a_session_started_on_a_subscription_moving_to_a_key_goes_to_the_api_upstream() {
    let go = Go::Sub {
        account: "k".to_string(),
        heads: vec![bearer("sk-made-up-key")],
        strip: vec!["ChatGPT-Account-ID"],
        body: None,
    };
    assert_eq!(
        upstream_of(go, &["Authorization", "ChatGPT-Account-ID", "thread-id"])
            .expect("该是换头那一发"),
        backend_relay::base_of("https://api.openai.com/v1").expect("base")
    );
}
