//! 中转口的门（`door.rs`）的纯判据：进门三问逐形 · 三种拒法两两可分 · 钥匙不打出值。
//!
//! 守的要求：`INVARIANTS §48.1a`（中转口的钥匙），逐字一句：「过了才剥掉那一段交给路由（`/s/` 与 `/t/` 一样要过）
//! ⇒ 「钥匙对、表里没这一行」仍是 **404**，与 403 **可分**；三种拒法各带一句说得清是哪一问的话。」
//! 钥匙文件那一半（住址 / 权限 / 跨重起不变）在后端 `key_tests.rs`；走真 socket 的那一半在后端 `server_tests.rs` 的 `rk1_*` 那几条。

use super::*;
use crate::http1;

/// 判据用的那一把（形状合法、一眼认得出是测试值；与后端 `key_tests::TEST_KEY` 同值）。
const TEST_KEY: &str = "7e577e577e577e577e577e577e577e577e577e577e577e577e577e577e577e57";

/// 判据用的那把只许直通的钥匙（门只比对、不派生；派生在后端 `relay/key.rs::pass_of`）。
const TEST_PASS_KEY: &str = "7a557a557a557a557a557a557a557a557a557a557a557a557a557a557a557a55";

impl Keys {
    /// 判据用：[`TEST_KEY`] ＋ [`TEST_PASS_KEY`] 的比对口（门只认比对口；定长比对在宿主那一侧的钥匙类型里，不归本层测）。
    fn for_tests() -> Keys {
        Keys {
            full: Box::new(|s| s == TEST_KEY),
            pass: Box::new(|s| s == TEST_PASS_KEY),
            route: Box::new(|seg, rest| seg == TEST_ROUTE_KEY && rest.starts_with("/s/a/b/")),
        }
    }
}

/// 用一段请求头原文造 `RequestHead`（走生产段那一份解析，不手搓结构体）。
fn head(raw: &str) -> RequestHead {
    http1::parse_request(raw.as_bytes()).unwrap_or_else(|| panic!("夹具请求头不成形：{raw:?}"))
}

fn req(target: &str, headers: &str) -> RequestHead {
    head(&format!("POST {target} HTTP/1.1\r\n{headers}\r\n"))
}

const LOOP: &str = "Host: 127.0.0.1:8788\r\n";

/// 真 key 比对口：谁都不认（只问路径里那几把的判据用它）。
fn no_bearer(_: &str, _: &str) -> bool {
    false
}

/// 判据用的路由钥匙：只对 `/s/a/b/…` 那一条路由成立（比对口在宿主那一侧照路由派生）。
const TEST_ROUTE_KEY: &str = "40a740a740a740a740a740a740a740a740a740a740a740a740a740a740a740a7";

/// 路由钥匙：门把钥匙段与剥掉它之后的目标一起交给路由那一口；它只认那一条 `/s/` 路由 ⇒ 别的路由拿它进不去。
#[test]
fn a_route_key_opens_only_its_own_route() {
    let k = Keys::for_tests();
    assert_eq!(
        admit(
            &req(&format!("/{TEST_ROUTE_KEY}/s/a/b/v1/responses"), LOOP),
            &k,
            &no_bearer
        ),
        Verdict::Pass("/s/a/b/v1/responses".into(), Scope::All)
    );
    for other in ["/s/a/c/v1/responses", "/t/a/b/v1/responses"] {
        assert_eq!(
            admit(
                &req(&format!("/{TEST_ROUTE_KEY}{other}"), LOOP),
                &k,
                &no_bearer
            ),
            Verdict::BadKey,
            "{other}：路由钥匙开了别的路"
        );
    }
}

/// ① 钥匙那一问：对的过、剥得干净；没有 / 错 / 前缀 / 多一截 / 大小写翻转 / 空段 ⇒ `BadKey`。
/// （绝对形式 `POST http://…` 到不了门：`http1::parse_request` 先拒，下游拿 400。）
#[test]
fn only_the_exact_key_as_the_first_segment_gets_in() {
    let k = Keys::for_tests();
    let good = format!("/{TEST_KEY}/s/claude-code/acctA/sid/v1/messages?beta=true");
    assert_eq!(
        admit(&req(&good, LOOP), &k, &no_bearer),
        Verdict::Pass(
            "/s/claude-code/acctA/sid/v1/messages?beta=true".into(),
            Scope::All
        ),
        "对的钥匙必须过，且只剥掉钥匙那一段"
    );
    assert_eq!(
        admit(
            &req(
                &format!("/{TEST_KEY}/t/claude-code/0/sid/v1/messages"),
                LOOP
            ),
            &k,
            &no_bearer
        ),
        Verdict::Pass("/t/claude-code/0/sid/v1/messages".into(), Scope::All),
        "`/t/` 同样先过门"
    );
    let upper = TEST_KEY.to_ascii_uppercase();
    let wrong = format!("{}0", &TEST_KEY[..TEST_KEY.len() - 1]);
    for bad in [
        "/s/claude-code/acctA/sid/v1/messages".to_string(), // 没钥匙（今天的老形状）
        "/t/claude-code/0/sid/v1/messages".to_string(),
        format!("/{wrong}/s/claude-code/acctA/sid/v1/messages"), // 错一个字符
        format!("/{}/s/a/b/c/v1", &TEST_KEY[..32]),              // 前缀
        format!("/{TEST_KEY}0/s/a/b/c/v1"),                      // 多一截
        format!("/{upper}/s/a/b/c/v1"),                          // 大小写
        "//s/claude-code/acctA/sid/v1/messages".to_string(),     // 空段（钥匙文件不在时的展开形）
        format!("/{TEST_KEY}"),                                  // 只有钥匙、后面没有路径
    ] {
        assert_eq!(
            admit(&req(&bad, LOOP), &k, &no_bearer),
            Verdict::BadKey,
            "{bad:?} 不该过门"
        );
    }
}

/// ①′ 两把钥匙：全权那一把过门是 `All`、直通那一把过门是 `Passthrough`（剥法一样）；
/// 直通那一把打 `/s/`（代入凭据）⇒ 403 `key-scope`，打 `/t/` 照过；全权那一把两种都过。
/// 钥匙只认路径第一段：带在请求头里的不认（那一形随「自家 provider」退场）。
#[test]
fn the_pass_key_gets_in_but_only_for_passthrough_routes() {
    use crate::Mode as RouteMode;
    let k = Keys::for_tests();
    let t = "/t/codex/_/responses";
    assert_eq!(
        admit(&req(&format!("/{TEST_PASS_KEY}{t}"), LOOP), &k, &no_bearer),
        Verdict::Pass(t.into(), Scope::Passthrough)
    );
    assert_eq!(
        admit(&req(&format!("/{TEST_KEY}{t}"), LOOP), &k, &no_bearer),
        Verdict::Pass(t.into(), Scope::All)
    );
    assert_eq!(
        admit(
            &req(t, &format!("{LOOP}X-Cc-Monitor-Key: {TEST_KEY}\r\n")),
            &k,
            &no_bearer
        ),
        Verdict::BadKey,
        "请求头里的钥匙不认"
    );
    let refused =
        scope_refusal(Scope::Passthrough, RouteMode::Substitute).expect("直通钥匙打 /s/ 要拒");
    assert_eq!((refused.0, refused.1), (FORBIDDEN, "key-scope"));
    assert_eq!(
        scope_refusal(Scope::Passthrough, RouteMode::Passthrough),
        None
    );
    assert_eq!(scope_refusal(Scope::All, RouteMode::Substitute), None);
    assert_eq!(scope_refusal(Scope::All, RouteMode::Passthrough), None);
}

/// ③ `Origin` 那一问：带了就拒，**不管值是什么**、不管钥匙对不对（排在钥匙之前）。
#[test]
fn any_origin_header_is_refused_before_the_key_is_looked_at() {
    let k = Keys::for_tests();
    let good = format!("/{TEST_KEY}/s/claude-code/acctA/sid/v1/messages");
    for o in [
        "Origin: https://evil.example\r\n",
        "origin: null\r\n",
        "ORIGIN: http://127.0.0.1:8788\r\n",
    ] {
        assert_eq!(
            admit(&req(&good, &format!("{LOOP}{o}")), &k, &no_bearer),
            Verdict::Browser,
            "{o:?}"
        );
    }
}

/// ③ `Host` 那一问：回环三形（可带口、大小写不敏感）放行；别的、缺、重复 ⇒ `NotLoopbackHost`。
#[test]
fn only_a_loopback_literal_host_gets_in() {
    let k = Keys::for_tests();
    let good = format!("/{TEST_KEY}/s/claude-code/acctA/sid/v1/messages");
    for h in [
        "127.0.0.1",
        "127.0.0.1:8788",
        "localhost",
        "LOCALHOST:8788",
        "[::1]",
        "[::1]:8788",
    ] {
        assert!(host_header_is_loopback_literal(h), "{h:?} 是回环字面量");
        assert!(
            matches!(
                admit(&req(&good, &format!("Host: {h}\r\n")), &k, &no_bearer),
                Verdict::Pass(..)
            ),
            "{h:?}"
        );
    }
    for h in [
        "evil.example",
        "evil.example:8788",
        "127.0.0.1.evil.example",
        "localhost.evil.example:8788",
        "127.0.0.2",
        "0.0.0.0:8788",
        "[::1].evil",
        "127.0.0.1:",
        "127.0.0.1:99999",
        "127.0.0.1:80:80",
        "",
    ] {
        assert!(!host_header_is_loopback_literal(h), "{h:?} 不是回环字面量");
        assert_eq!(
            admit(&req(&good, &format!("Host: {h}\r\n")), &k, &no_bearer),
            Verdict::NotLoopbackHost,
            "{h:?}"
        );
    }
    assert_eq!(
        admit(&req(&good, ""), &k, &no_bearer),
        Verdict::NotLoopbackHost,
        "没有 Host"
    );
    assert_eq!(
        admit(
            &req(&good, "Host: 127.0.0.1\r\nHost: evil.example\r\n"),
            &k,
            &no_bearer
        ),
        Verdict::NotLoopbackHost,
        "两个 Host"
    );
}

/// 拒绝那几格：三种结局的（状态行, 说法）两两不同；`Pass` 没有拒绝的说法。
#[test]
fn the_three_refusals_are_distinct_faces() {
    let faces: Vec<_> = [Verdict::Browser, Verdict::NotLoopbackHost, Verdict::BadKey]
        .iter()
        .map(|v| v.refusal().expect("拒绝那几格都有说法"))
        .collect();
    assert_eq!(faces[0].0, FORBIDDEN);
    assert_eq!(faces[1].0, MISDIRECTED);
    assert_eq!(faces[2].0, FORBIDDEN);
    // 原因头的值手写：两个 403 靠它分开。
    let reasons: Vec<_> = faces.iter().map(|f| f.1).collect();
    assert_eq!(reasons, ["browser-origin", "host-not-loopback", "bad-key"]);
    let whys: std::collections::BTreeSet<_> = faces.iter().map(|f| f.2).collect();
    assert_eq!(whys.len(), 3, "三句为什么必须两两不同：{faces:?}");
    assert_eq!(Verdict::Pass("/".into(), Scope::All).refusal(), None);
}

/// 形状闸在门这一侧：路径第一段长得不像钥匙（短 / 大写 / 非十六进制）⇒ `BadKey`，比对口一次都不问；
/// 形状对的才交给比对口（这里的比对口来者都认，好让「闸没拦」看得见）。
#[test]
fn the_shape_gate_runs_before_the_key_checks() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let asked = Arc::new(AtomicUsize::new(0));
    let (a, b, c) = (asked.clone(), asked.clone(), asked.clone());
    let yes = Keys {
        full: Box::new(move |_| {
            a.fetch_add(1, Ordering::SeqCst);
            true
        }),
        pass: Box::new(move |_| {
            b.fetch_add(1, Ordering::SeqCst);
            true
        }),
        route: Box::new(move |_, _| {
            c.fetch_add(1, Ordering::SeqCst);
            true
        }),
    };
    for seg in ["abc", &TEST_KEY.to_ascii_uppercase(), &"z".repeat(64)] {
        assert_eq!(
            admit(&req(&format!("/{seg}/s/a/b/c/v1"), LOOP), &yes, &no_bearer),
            Verdict::BadKey,
            "{seg:?} 形状不对，不许过门"
        );
    }
    assert_eq!(asked.load(Ordering::SeqCst), 0, "形状不对的段交给了比对口");
    assert_eq!(
        admit(
            &req(&format!("/{TEST_KEY}/s/a/b/c/v1"), LOOP),
            &yes,
            &no_bearer
        ),
        Verdict::Pass("/s/a/b/c/v1".into(), Scope::All)
    );
    assert_eq!(asked.load(Ordering::SeqCst), 3, "形状对的段三把都要问");
}

/// 判据用的「那个号自己的 key」（造的；只对 `/s/a/b/…` 那一条路由成立）。
const TEST_REAL_KEY: &str = "sk-made-up-for-route-a-b";

/// 判据用的真 key 比对口：只认 [`TEST_REAL_KEY`] 开 `a/b` 那个号（定长比对在上游选择那一侧，不归本层测）。
/// 不看是 `/s/` 还是 `/t/`：那一判归门（`/t/a/b` 拿这把 key 进不去，钉的就是门那一判）。
fn real_key_of_a_b(presented: &str, target: &str) -> bool {
    presented == TEST_REAL_KEY && target.get(2..).is_some_and(|t| t.starts_with("/a/b/"))
}

/// ★ 地址只能进参数的那一家（Codex）走 `/s/` 时地址里没有钥匙段，它照号目录里自己的 key 发 `Authorization: Bearer`：
/// 门把头里那一串连同目标交给真 key 比对口，答对 ⇒ 过（要摘头那一形）；
/// 错的 key · 别的路由 · `/t/` · 头里没有 · 不止一个头 ⇒ 都不过。
#[test]
fn the_accounts_own_key_in_the_bearer_header_opens_only_its_own_route() {
    let k = Keys::for_tests();
    let bearer = |key: &str| format!("{LOOP}Authorization: Bearer {key}\r\n");
    assert_eq!(
        admit(
            &req("/s/a/b/v1/responses", &bearer(TEST_REAL_KEY)),
            &k,
            &real_key_of_a_b
        ),
        Verdict::PassBearerKey("/s/a/b/v1/responses".into())
    );
    for (target, key) in [
        ("/s/a/b/v1/responses", "sk-made-up-wrong"),
        ("/s/a/c/v1/responses", TEST_REAL_KEY),
        ("/t/a/b/v1/responses", TEST_REAL_KEY),
    ] {
        assert_eq!(
            admit(&req(target, &bearer(key)), &k, &real_key_of_a_b),
            Verdict::BadKey,
            "{target} 带头里那一串进了门"
        );
    }
    assert_eq!(
        admit(&req("/s/a/b/v1/responses", LOOP), &k, &real_key_of_a_b),
        Verdict::BadKey
    );
    let twice = format!(
        "{}Authorization: Bearer {TEST_REAL_KEY}\r\n",
        bearer(TEST_REAL_KEY)
    );
    assert_eq!(
        admit(&req("/s/a/b/v1/responses", &twice), &k, &real_key_of_a_b),
        Verdict::BadKey,
        "两个鉴权头进了门"
    );
}

/// ★ 头里只认那个号自己的 key：路由钥匙 · 全权 · 直通那三把放在头里一律不过（它们只在路径第一段里认）。
#[test]
fn the_relay_keys_in_the_bearer_header_open_nothing() {
    let k = Keys::for_tests();
    let bearer = |key: &str| format!("{LOOP}Authorization: Bearer {key}\r\n");
    for key in [TEST_ROUTE_KEY, TEST_KEY, TEST_PASS_KEY] {
        assert_eq!(
            admit(
                &req("/s/a/b/v1/responses", &bearer(key)),
                &k,
                &real_key_of_a_b
            ),
            Verdict::BadKey,
            "头里的中转钥匙进了门"
        );
    }
}
