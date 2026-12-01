//! 上游选择那一层（`Accounts`）自己的判据：锁的持有范围 · 默认上游照交进来的注册表读。认号的判据在 `recognize_tests.rs`。

use super::*;
use backend_relay::{Ask, Mode, RouteKey};
use std::sync::mpsc;

fn ask(body: &[u8]) -> Ask<'_> {
    Ask {
        method: "POST",
        path: "/v1/messages",
        label: "",
        origin: None,
        body,
        heads: &[],
        credentials: comms_outward::Credentials::default(),
    }
}

/// 一发卡在 `act` 里（连上游连得慢 · 写请求体写不动，都在 `act` 里）时凭据文件被改了，
/// 下一发照常拿到去处、看到的是新表 —— 不排在卡住那一发后面。
///
/// 修之前：`resolve` 握着表的读锁跑 `act`；下一发先重载，要写锁 ⇒ 等到卡住那一发的 `act` 返回，
/// 而 std 的 `RwLock` 有写者在等时新读者也进不来 ⇒ 所有中转请求一起卡住。
#[test]
fn a_request_stuck_inside_act_does_not_hold_up_a_reload_or_the_next_request() {
    let dir = test_home::scratch("reload");
    let path = dir.join("creds.json");
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    // 手写那份文件里的行不在任何账号库里 ⇒ 归缺省那一家（`claude-code`）。
    let file_agent = "claude-code";
    let (empty, _, _) = table::build(Vec::new(), &|_| None);
    let accounts = std::sync::Arc::new(
        Accounts::new(empty, upstreams, crate::platform::fs::Own::for_tests())
            .reloading_from(Reload::new(path.clone(), None, Vec::new())),
    );
    let key = RouteKey {
        seg1: file_agent.to_string(),
        seg2: "acct".to_string(),
    };

    // 第一发：进了 `act` 就停住，等第二发拿到去处才出来（兜底等到墙钟上限）。
    // ⇒ 不量快慢，只看先后：第二发是不是在第一发还卡在 `act` 里的时候就答到了。
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let first = {
        let accounts = std::sync::Arc::clone(&accounts);
        let key = key.clone();
        std::thread::spawn(move || {
            let mut answered_meanwhile = false;
            accounts.resolve(Mode::Substitute, &key, &ask(b"{}"), &mut |_| {
                let _ = entered_tx.send(());
                answered_meanwhile = done_rx.recv_timeout(guard_core::wall::CEILING).is_ok();
            });
            answered_meanwhile
        })
    };
    entered_rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("第一发没进到 act");

    // 改凭据文件（人手写一份 · 只给属主读写）。
    std::fs::write(&path, b"{\"api_key\":\"sk-ant-RELOAD-WHILE-STUCK\"}").expect("写夹具");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("改权限");
    }

    // 第二发：另一线程发。
    let second = {
        let accounts = std::sync::Arc::clone(&accounts);
        let key = key.clone();
        std::thread::spawn(move || {
            accounts.resolve(Mode::Substitute, &key, &ask(b"{}"), &mut |_| {
                let _ = done_tx.send(());
            });
        })
    };
    let answered_meanwhile = first.join().expect("第一发");
    second.join().expect("第二发");
    assert!(
        answered_meanwhile,
        "第一发卡在 act 里时，第二发拿不到去处：重载排在卡住那一发的读锁后面"
    );
    // 非空对照：第二发确实重载了（看到的是新表，不是靠没重载才快）。
    assert_eq!(accounts.table().len(), 1, "第二发没换上新表");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 默认上游照交进来的注册表读：替身家两家 ⇒ 两家都登记、各照自己那个旋钮取默认上游。
#[test]
fn the_default_upstreams_follow_the_registry_handed_in() {
    let row =
        |kind: &'static str, route_id: &'static str, env: &'static str| crate::agents::Adapter {
            upstream: Some(crate::agents::DefaultUpstream {
                route_id,
                env,
                ..crate::agents::fake::upstream::UPSTREAM
            }),
            ..crate::agents::fake::family_row(kind, "CCM_UP_DIR", kind, true, || None)
        };
    let two = [
        row("upa", "upa-route", "CCM_UPA_URL"),
        row("upb", "upb-route", "CCM_UPB_URL"),
    ];
    let get = |k: &str| match k {
        "CCM_UPA_URL" => Some("https://upa.invalid".to_string()),
        "CCM_UPB_URL" => Some("https://upb.invalid".to_string()),
        _ => None,
    };
    let up = Upstreams::from_env_among(&two, &get).expect("起得来");
    for (route, url) in [
        ("upa-route", "https://upa.invalid"),
        ("upb-route", "https://upb.invalid"),
    ] {
        let want = UpstreamPick::parse(
            crate::agents::Fallback::One("https://unused.invalid"),
            Some(url),
        )
        .expect("解析得了");
        assert_eq!(
            up.of(route, &[]),
            Some(want.for_names(&[])),
            "{route} 没照那一家的旋钮取默认上游"
        );
    }
    assert!(!up.has("upc-route"), "没交进来的那一家也登记了");
}

/// 号目录里放一份 Claude 那一家存 key 的那一格（`.claude.json` 顶层 `primaryApiKey`）；key 是造的。
fn put_dir_key(acct: &std::path::Path, key: &str) {
    std::fs::write(
        acct.join(".claude.json"),
        serde_json::json!({"primaryApiKey": key, "hasCompletedOnboarding": true}).to_string(),
    )
    .expect("夹具");
}

/// 一份 key 表（数据目录里那一份，只给属主读写）＋ 一个号（Claude 那一家，号目录 `<根>/accts/w`）。答（数据目录, 号目录, 账号库）。
fn row_with_dir(
    tag: &str,
) -> (
    std::path::PathBuf,
    std::path::PathBuf,
    acct_core::AccountBook,
) {
    let root = test_home::scratch(tag);
    let data = root.join("data");
    let acct = root.join("accts").join("w");
    std::fs::create_dir_all(&data).expect("夹具");
    std::fs::create_dir_all(&acct).expect("夹具");
    let table = data.join(creds::APIKEY_FILE_NAME);
    std::fs::write(
        &table,
        r#"{"accounts":{"w":{"api_key":"sk-made-up-in-table"}}}"#,
    )
    .expect("夹具");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&table, std::fs::Permissions::from_mode(0o600)).expect("改权限");
    }
    let book = acct_core::AccountBook {
        accounts: vec![acct_core::ManifestAccount {
            name: "w".into(),
            config_dir: Some(acct.display().to_string()),
            ..Default::default()
        }],
    };
    (data, acct, book)
}

/// ★ key 表那一行换上游头用的 key 只从号目录里那一家存 key 的那一格取（Claude Code：`.claude.json` 的 `primaryApiKey`），
/// key 表里那一格不算；号目录里没有 ⇒ 这一行没 key（原样转发）。key 是造的。
#[test]
fn a_rows_key_is_the_one_in_its_account_directory() {
    let (data, acct, book) = row_with_dir("dirkeyrow");
    put_dir_key(&acct, "sk-made-up-in-dir");
    let d = data.display().to_string();
    let get = |k: &str| (k == relay_route_core::DATA_DIR_ENV).then(|| d.clone());
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let (table, _) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    let row = table.lookup("claude-code", "w").expect("那一行进了表");
    assert!(
        row.key().is_some_and(|k| k.matches("sk-made-up-in-dir")),
        "那一行的 key 不是号目录里那一把"
    );
    std::fs::remove_file(acct.join(".claude.json")).expect("夹具");
    let (table, _) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    assert!(
        table
            .lookup("claude-code", "w")
            .expect("那一行还在")
            .key()
            .is_none(),
        "号目录里没有 key，却用了 key 表里那一格"
    );
}

/// ★ 号目录里那一家存 key 的那份文件换了 ⇒ 热重载看得见（不只看 key 表那一份）；没动 ⇒ 不重读。key 是造的。
#[test]
fn a_key_changed_in_the_account_directory_triggers_a_reload() {
    let (data, acct, book) = row_with_dir("dirkeyreload");
    put_dir_key(&acct, "sk-made-up-in-dir");
    let d = data.display().to_string();
    let get = |k: &str| (k == relay_route_core::DATA_DIR_ENV).then(|| d.clone());
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let (_, source) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    let (path, stamp, keys) = source.expect("推得出那份文件在哪");
    let r = Reload::new(path, stamp, keys);
    assert!(r.seen_is(&r.now()), "什么都没动就要重读");
    put_dir_key(&acct, "sk-made-up-in-dir-the-second-one");
    assert!(!r.seen_is(&r.now()), "号目录里换了 key，重载没看见");
}

/// ★ 账号库那份清单也在热重载的名单里：后加一个号（号目录改了）⇒ 下一发重读，不等 key 表自己变。
#[test]
fn a_change_to_the_account_book_triggers_a_reload() {
    let (data, _acct, book) = row_with_dir("bookreload");
    let home = data.parent().expect("夹具的根").join("home");
    let manifest = crate::platform::paths::home_join(&home, relay_route_core::ACCOUNTS_DIR_REL)
        .join(relay_route_core::ACCOUNTS_MANIFEST_NAME);
    std::fs::create_dir_all(manifest.parent().expect("账号库那一层")).expect("夹具");
    std::fs::write(&manifest, r#"{"version":1,"accounts":[]}"#).expect("夹具");
    let (d, h) = (data.display().to_string(), home.display().to_string());
    let get = |k: &str| match k {
        relay_route_core::DATA_DIR_ENV => Some(d.clone()),
        "HOME" | "USERPROFILE" => Some(h.clone()),
        _ => None,
    };
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let (_, source) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    let (path, stamp, keys) = source.expect("推得出那份文件在哪");
    let r = Reload::new(path, stamp, keys);
    assert!(r.seen_is(&r.now()), "什么都没动就要重读");
    std::fs::write(
        &manifest,
        r#"{"version":1,"accounts":[{"name":"late","configDir":"/x/late"}]}"#,
    )
    .expect("改账号库");
    assert!(!r.seen_is(&r.now()), "账号库变了，重载没看见");
}

/// ★ 真 key 比对口（`key_opens`）：只认那个号那一行的 key（号目录里那一格）—— 对 ⇒ 开；错的 · 别的号的路由 ·
/// key 表里那一格（不算）⇒ 不开；号目录里没有 key 的那一行谁都不开。key 是造的。
#[test]
fn the_real_key_check_opens_only_with_that_accounts_own_key() {
    let (data, acct, book) = row_with_dir("keyopens");
    put_dir_key(&acct, "sk-made-up-in-dir");
    let d = data.display().to_string();
    let get = |k: &str| (k == relay_route_core::DATA_DIR_ENV).then(|| d.clone());
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let (table, _) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    let accounts = Accounts::new(table, upstreams, crate::platform::fs::Own::for_tests());
    let route = |acct: &str| RouteKey {
        seg1: "claude-code".to_string(),
        seg2: acct.to_string(),
    };
    assert!(
        accounts.key_opens(&route("w"), "sk-made-up-in-dir"),
        "那个号自己的 key 没开门"
    );
    for wrong in [
        "sk-made-up-in-dir-x",
        "sk-made-up-in-table",
        "",
        "sk-made-up-in-di",
    ] {
        assert!(!accounts.key_opens(&route("w"), wrong), "{wrong:?} 开了门");
    }
    assert!(
        !accounts.key_opens(&route("other"), "sk-made-up-in-dir"),
        "表里没有的号开了门"
    );
    std::fs::remove_file(acct.join(".claude.json")).expect("夹具");
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let (table, _) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    let keyless = Accounts::new(table, upstreams, crate::platform::fs::Own::for_tests());
    assert!(
        !keyless.key_opens(&route("w"), "sk-made-up-in-table"),
        "号目录里没有 key 的那一行开了门"
    );
}

/// ★ 真 key 比对口照 `resolve` 同一步先看要不要重读：key 表换了（那一行没了）⇒ 下一问照新表答，旧的 key 不再开。key 是造的。
#[test]
fn the_real_key_check_follows_a_reloaded_table() {
    let (data, acct, book) = row_with_dir("keyopensreload");
    put_dir_key(&acct, "sk-made-up-in-dir");
    let d = data.display().to_string();
    let get = |k: &str| (k == relay_route_core::DATA_DIR_ENV).then(|| d.clone());
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let (table, source) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    let (path, stamp, keys) = source.expect("推得出那份文件在哪");
    let accounts = Accounts::new(table, upstreams, crate::platform::fs::Own::for_tests())
        .reloading_from(Reload::new(path.clone(), stamp, keys));
    let route = RouteKey {
        seg1: "claude-code".to_string(),
        seg2: "w".to_string(),
    };
    assert!(
        accounts.key_opens(&route, "sk-made-up-in-dir"),
        "那个号自己的 key 没开门"
    );
    std::fs::write(&path, r#"{"accounts":{}}"#).expect("改 key 表");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("改权限");
    }
    assert!(
        !accounts.key_opens(&route, "sk-made-up-in-dir"),
        "key 表里那一行没了，旧的 key 还开着门"
    );
}

/// ★ 真 key 比对口：两个号各有自己的 key ⇒ 拿另一个号的 key 打这个号的路由不开。key 是造的。
#[test]
fn another_accounts_key_does_not_open_this_accounts_route() {
    let (data, acct_w, mut book) = row_with_dir("keyopenstwo");
    put_dir_key(&acct_w, "sk-made-up-for-w");
    let acct_v = acct_w.parent().expect("号目录那一层").join("v");
    std::fs::create_dir_all(&acct_v).expect("夹具");
    put_dir_key(&acct_v, "sk-made-up-for-v");
    book.accounts.push(acct_core::ManifestAccount {
        name: "v".into(),
        config_dir: Some(acct_v.display().to_string()),
        ..Default::default()
    });
    let table = data.join(creds::APIKEY_FILE_NAME);
    std::fs::write(&table, r#"{"accounts":{"w":{},"v":{}}}"#).expect("夹具");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&table, std::fs::Permissions::from_mode(0o600)).expect("改权限");
    }
    let d = data.display().to_string();
    let get = |k: &str| (k == relay_route_core::DATA_DIR_ENV).then(|| d.clone());
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let (table, _) = load_credentials(&get, &upstreams, Some(&book), &mut Vec::new());
    let accounts = Accounts::new(table, upstreams, crate::platform::fs::Own::for_tests());
    let route = |acct: &str| RouteKey {
        seg1: "claude-code".to_string(),
        seg2: acct.to_string(),
    };
    assert!(
        accounts.key_opens(&route("w"), "sk-made-up-for-w"),
        "w 自己的 key 没开 w"
    );
    assert!(
        accounts.key_opens(&route("v"), "sk-made-up-for-v"),
        "v 自己的 key 没开 v"
    );
    assert!(
        !accounts.key_opens(&route("w"), "sk-made-up-for-v"),
        "v 的 key 开了 w 的路由"
    );
    assert!(
        !accounts.key_opens(&route("v"), "sk-made-up-for-w"),
        "w 的 key 开了 v 的路由"
    );
}

// ── 只许直通那一把进门的 `/t/` 一发不换号，除非它带的就是池子里一个号的令牌（审计 08-B1）──────────────

const SWAP_UUID_A: &str = "aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa";
const SWAP_UUID_B: &str = "bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb";
const SWAP_SID: &str = "s-1";

/// 临时家目录：订阅号 a（起会话的号）· b，各有假凭据（访问令牌 `fake-access-of-<号>`）与假身份；
/// 新会话那份策略「照列表先后」、池子里是 a · b，用满为止。续令牌发到本机一个绑着不听的口。
struct SwapHome {
    root: std::path::PathBuf,
}

impl Drop for SwapHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl SwapHome {
    fn new(tag: &str) -> Self {
        let root = test_home::scratch(&format!("pass-door-{tag}"));
        let far = (crate::common::time::now_secs() + 3600) * 1000;
        for (id, uuid) in [("a", SWAP_UUID_A), ("b", SWAP_UUID_B)] {
            let dir = root.join("accts").join(id);
            std::fs::create_dir_all(&dir).expect("mkdir");
            std::fs::write(
                dir.join(".credentials.json"),
                format!(
                    "{{\"claudeAiOauth\":{{\"accessToken\":\"fake-access-of-{id}\",\"refreshToken\":\"fake-refresh\",\"expiresAt\":{far},\"scopes\":[\"user:inference\"]}}}}"
                ),
            )
            .expect("creds");
            std::fs::write(
                dir.join(".claude.json"),
                format!("{{\"oauthAccount\":{{\"accountUuid\":\"{uuid}\"}}}}"),
            )
            .expect("identity");
        }
        let home = Self { root };
        home.adopt_list_policy();
        home
    }

    fn own(&self) -> crate::platform::fs::Own {
        crate::platform::fs::Own::issue_data_at(&self.root)
    }

    fn adopt_list_policy(&self) {
        use crate::accounts::rotation::setup::{samples, script, shelf, uses::Setup};
        let src = samples::of(0);
        let mut head = script::parse(src).expect("读得懂").head;
        head.settings = serde_json::json!({
            "caps": {},
            "capKind": "soft",
            "accounts": [{"start": true}, {"id": "a"}, {"id": "b"}],
        });
        head.tz = Some("UTC".into());
        let text = script::with_head(src, &head).expect("头");
        shelf::write_file(&self.own(), "t-default", &text).expect("写策略");
        Setup::of(std::sync::Arc::new(
            crate::accounts::rotation::RotationStore::at(Some(
                self.root.join(crate::accounts::rotation::FILE_NAME),
            )),
        ))
        .adopt(&self.own(), Some("t-default"))
        .expect("装策略");
    }

    /// 生产段的上游选择，装上换号（账号库是 a · b 两个订阅号，另有一个按量号 k，不在池子里）。
    fn accounts(&self) -> Accounts {
        self.accounts_on(std::sync::Arc::new(Ledger::at(Some(
            self.root.join(crate::accounts::quota::ledger::FILE_NAME),
        ))))
    }

    /// 同 [`Self::accounts`]，额度账记到给的那一本（判据要读它）。
    fn accounts_on(&self, quota: std::sync::Arc<Ledger>) -> Accounts {
        let accts = self.root.join("accts");
        let book: rotate::BookAt = std::sync::Arc::new(move |_| {
            let mut accounts: Vec<_> = ["a", "b"]
                .iter()
                .map(|id| rotate::test_support::book_row(id, Some(accts.join(id)), false))
                .collect();
            accounts.push(rotate::test_support::book_row(
                "k",
                Some(accts.join("k")),
                true,
            ));
            Some(acct_core::AccountBook { accounts })
        });
        let port = crate::refusing_port::refusing_port();
        let hop = rotate::Hop::new(
            std::sync::Arc::new(crate::accounts::rotation::RotationStore::at(Some(
                self.root.join(crate::accounts::rotation::FILE_NAME),
            ))),
            std::sync::Arc::clone(&quota),
            Some(self.root.clone()),
            book,
            rotate::HistoryPorts {
                live: std::sync::Arc::new(std::collections::BTreeSet::new),
                once: std::sync::Arc::new(|_: &str| false),
                ring: std::sync::Arc::new(|| {}),
            },
            Some(crate::accounts::oauth::TokenEndpoint {
                base: backend_relay::base_of(&format!("http://127.0.0.1:{port}")).expect("base"),
                rest: "/v1/oauth/token".into(),
                deadline: std::time::Duration::from_millis(2_000),
            }),
        );
        Accounts::new(
            RoutingTable::build(std::iter::empty()),
            Upstreams::from_env(&|_| None).expect("内置默认"),
            self.own(),
        )
        .recording_to(quota)
        .rotating_with(hop)
    }
}

fn swap_body() -> Vec<u8> {
    let user_id = format!(
        "{{\"device_id\":\"{}\",\"account_uuid\":\"{SWAP_UUID_A}\",\"session_id\":\"{SWAP_SID}\"}}",
        "d".repeat(64)
    );
    serde_json::to_vec(&serde_json::json!({
        "model": "m",
        "messages": [{"role": "user", "content": "你好"}],
        "metadata": {"user_id": user_id},
        "stream": true,
    }))
    .expect("json")
}

/// a 被拒（5 小时窗用满）那一份回包头。
fn a_refused() -> Vec<(String, String)> {
    [
        ("anthropic-ratelimit-unified-status", "rejected"),
        ("anthropic-ratelimit-unified-reset", "4000000000"),
        (
            "anthropic-ratelimit-unified-representative-claim",
            "five_hour",
        ),
        ("anthropic-ratelimit-unified-5h-utilization", "1.02"),
        ("anthropic-ratelimit-unified-5h-reset", "4000000000"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// 这一发答的是什么：原样转发（标签）· 换头（标签 ＋ 写的那个鉴权头值）· 没答（`retry` 不重发）。
#[derive(Debug, PartialEq, Eq)]
enum Went {
    Passthrough(String),
    Swapped(String, String),
    Refused(String),
    NotAgain,
}

fn went(d: Destination<'_>) -> Went {
    match d {
        Destination::Passthrough { tag, .. } => Went::Passthrough(tag.to_string()),
        Destination::Substitute { tag, auth, .. } => Went::Swapped(
            tag.to_string(),
            auth.write
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("authorization"))
                .map(|(_, v)| v.to_string())
                .unwrap_or_default(),
        ),
        Destination::Refuse { reason, .. } | Destination::Reply { reason, .. } => {
            Went::Refused(reason.to_string())
        }
    }
}

/// 起在 a 上的那条会话 a 被拒之后：问 `retry` 一次，再问 `resolve` 一次（会话已换到 b 的话这一发走 b）。
/// `token` ＝ 下游那一发带的访问令牌（`None` ⇒ 不带鉴权头）；`full` ＝ 进门凭的是全权那一把（否则是只许直通那一把）。
fn after_a_is_refused(tag: &str, token: Option<&str>, full: bool) -> (Went, Went) {
    let home = SwapHome::new(tag);
    let accounts = home.accounts();
    let bearer = token.map(|t| format!("Bearer {t}"));
    let pairs: Vec<(&'static str, &str)> = bearer
        .iter()
        .map(|v| ("Authorization", v.as_str()))
        .collect();
    let creds = comms_outward::Credentials::new(&pairs);
    let creds = if full {
        creds
    } else {
        creds.through_pass_key()
    };
    let body = swap_body();
    let ask = Ask {
        method: "POST",
        path: "/v1/messages",
        label: SWAP_SID,
        origin: None,
        body: &body,
        heads: &[],
        credentials: creds,
    };
    let key = RouteKey {
        seg1: "claude-code".to_string(),
        seg2: "a".to_string(),
    };
    let headers = a_refused();
    let mut again = Went::NotAgain;
    accounts.retry(
        Mode::Passthrough,
        &key,
        &ask,
        &backend_relay::Heard {
            tag: "a",
            status: 429,
            headers: &headers,
            body: b"",
        },
        &["a"],
        &mut |d| again = went(d),
    );
    let mut next = Went::NotAgain;
    accounts.resolve(Mode::Passthrough, &key, &ask, &mut |d| next = went(d));
    (again, next)
}

/// ★ 只拿只许直通那一把（Codex `/t/` 插在参数里，同机别的用户读得到）、不带令牌打 `/t/`，伪造一个会话号：
/// 起会话的号被拒也不换号（`retry` 不重发），下一发照起会话的号原样转发 —— 上游收到的鉴权头就是请求自带的那一份，
/// 本机号的凭据一样都不代入。对照：带的就是池子里 a 的令牌 ⇒ 照常换到 b；全权那一把 ⇒ 照常换。
#[test]
fn the_pass_key_alone_never_gets_another_accounts_credentials() {
    assert_eq!(
        after_a_is_refused("pass-no-token", None, false),
        (Went::NotAgain, Went::Passthrough("a".into())),
        "只许直通那一把进门、没带令牌：换号代入了本机号的凭据"
    );
    assert_eq!(
        after_a_is_refused("pass-stranger", Some("not-ours"), false),
        (Went::NotAgain, Went::Passthrough("_".into())),
        "只许直通那一把进门、带的令牌不是池子里的：换号代入了本机号的凭据"
    );
    let b = Went::Swapped("b".into(), "Bearer fake-access-of-b".into());
    assert_eq!(
        after_a_is_refused("pass-holder", Some("fake-access-of-a"), false),
        (
            Went::Swapped("b".into(), "Bearer fake-access-of-b".into()),
            b
        ),
        "带的就是池子里 a 的令牌：该照常换到 b"
    );
    assert_eq!(
        after_a_is_refused("full-no-token", None, true).0,
        Went::Swapped("b".into(), "Bearer fake-access-of-b".into()),
        "全权那一把进门：该照常换到 b"
    );
}

// ══ 按量号的回包：照那一家译的结局记事实、问换号（中转这一侧不认码）═══════════════════

/// 交一发 `observe`：Claude 那一家、号 `k`，回包状态 · 头 · 体照给的（体是中转交的 4xx 小回包那一截）。
fn observed_as(accounts: &Accounts, status: u16, headers: &[(String, String)], body: &[u8]) {
    observed_at(accounts, "/v1/messages", status, headers, body);
}

/// 同 [`observed_as`]，这一发打的是 `POST <path>`。
fn observed_at(
    accounts: &Accounts,
    path: &str,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
) {
    let ask = Ask {
        method: "POST",
        path,
        label: "s-k",
        origin: None,
        body: b"{}",
        heads: &[],
        credentials: comms_outward::Credentials::new(&[]),
    };
    let key = RouteKey {
        seg1: "claude-code".to_string(),
        seg2: "k".to_string(),
    };
    accounts.observe(
        Mode::Passthrough,
        &key,
        &ask,
        &backend_relay::Heard {
            tag: "k",
            status,
            headers,
            body,
        },
    );
}

/// ★ 按量号 k（回包没有额度头）：402 ⇒ 记上余额；再答一发 ⇒ 清掉；401 ⇒ 凭据不认；
/// 不带额度头的 429 `retry-after: 30` ⇒ 被拒到 30 秒后；529 · 502 ⇒ 什么都不记。
#[test]
fn a_metered_reply_is_kept_as_the_outcome_its_family_reads() {
    use crate::agents::Unusable;
    let home = SwapHome::new("metered-outcome");
    let quota = std::sync::Arc::new(Ledger::at(None));
    let accounts = home.accounts_on(std::sync::Arc::clone(&quota));
    let none: Vec<(String, String)> = Vec::new();
    observed_as(&accounts, 402, &none, b"");
    assert_eq!(quota.settled("claude-code", "k"), Some(Unusable::Billing));
    observed_as(&accounts, 200, &none, b"");
    assert_eq!(quota.settled("claude-code", "k"), None, "答了 ⇒ 清掉");
    observed_as(&accounts, 401, &none, b"");
    assert_eq!(
        quota.settled("claude-code", "k"),
        Some(Unusable::Credentials)
    );
    observed_as(&accounts, 200, &none, b"");

    let before = crate::common::time::now_secs();
    observed_as(
        &accounts,
        429,
        &[("retry-after".to_string(), "30".to_string())],
        b"",
    );
    let r = quota.entry("claude-code", "k").expect("记下了").reading;
    assert!(r.refused);
    assert!(r.resets_at.is_some_and(|t| t >= before + 30));
    observed_as(&accounts, 200, &none, b"");
    let r = quota.entry("claude-code", "k").expect("还在").reading;
    assert!(!r.refused, "答了 ⇒ 被拒那一记不再作数");

    let fresh = std::sync::Arc::new(Ledger::at(None));
    let accounts = home.accounts_on(std::sync::Arc::clone(&fresh));
    for status in [529, 502, 500] {
        observed_as(&accounts, status, &none, b"");
    }
    assert_eq!(fresh.settled("claude-code", "k"), None);
    assert!(
        fresh.entry("claude-code", "k").is_none(),
        "不知道 ⇒ 账上什么都不记"
    );
}

/// ★ 需充值只在扣费那一发答了才清：按量号 k 记上需充值之后，数 token 的 200 不清、发消息的 200 才清；
/// key 不认任一端点答了就清（数 token 答了也证明 key 认得）。
#[test]
fn only_a_charged_answer_clears_billing_while_any_answer_clears_a_rejected_key() {
    use crate::agents::Unusable;
    let home = SwapHome::new("metered-charged");
    let quota = std::sync::Arc::new(Ledger::at(None));
    let accounts = home.accounts_on(std::sync::Arc::clone(&quota));
    let none: Vec<(String, String)> = Vec::new();
    observed_as(&accounts, 402, &none, b"");
    assert_eq!(quota.settled("claude-code", "k"), Some(Unusable::Billing));
    observed_at(&accounts, "/v1/messages/count_tokens", 200, &none, b"");
    assert_eq!(
        quota.settled("claude-code", "k"),
        Some(Unusable::Billing),
        "数 token 答了不证明扣得了费"
    );
    observed_at(&accounts, "/v1/messages", 200, &none, b"");
    assert_eq!(quota.settled("claude-code", "k"), None, "发消息答了 ⇒ 清掉");

    observed_as(&accounts, 401, &none, b"");
    assert_eq!(
        quota.settled("claude-code", "k"),
        Some(Unusable::Credentials)
    );
    observed_at(&accounts, "/v1/messages/count_tokens", 200, &none, b"");
    assert_eq!(quota.settled("claude-code", "k"), None, "key 认得了 ⇒ 清掉");
}

/// 起在 a 上的那条会话，答这一发的号 `from` 回 `status`（没有额度头）之后问 `retry` 一次（全权进门、带着 a 的令牌）。
fn retry_after_metered_reply(tag: &str, from: &str, status: u16) -> Went {
    let home = SwapHome::new(tag);
    let accounts = home.accounts();
    let bearer = "Bearer fake-access-of-a".to_string();
    let pairs = [("Authorization", bearer.as_str())];
    let body = swap_body();
    let ask = Ask {
        method: "POST",
        path: "/v1/messages",
        label: SWAP_SID,
        origin: None,
        body: &body,
        heads: &[],
        credentials: comms_outward::Credentials::new(&pairs),
    };
    let key = RouteKey {
        seg1: "claude-code".to_string(),
        seg2: "a".to_string(),
    };
    let heard = backend_relay::Heard {
        tag: from,
        status,
        headers: &[],
        body: b"",
    };
    accounts.observe(Mode::Passthrough, &key, &ask, &heard);
    let mut again = Went::NotAgain;
    accounts.retry(Mode::Passthrough, &key, &ask, &heard, &[from], &mut |d| {
        again = went(d)
    });
    again
}

/// ★ 按量号 k 说确定用不了 · 暂时用不了 ⇒ 问池子重判（同一发重发到池里的号，不再是 k）；不知道（529 · 502）· 答了 ⇒ 不换。
/// 订阅号 a 回同样没有额度头的 402 · 429 ⇒ 不在这一路（短时限流照旧交下去、不记被拒）。
#[test]
fn only_a_settled_or_paused_reply_asks_the_pool_again() {
    let swapped = |w: &Went| matches!(w, Went::Passthrough(t) | Went::Swapped(t, _) if t != "k");
    assert!(swapped(&retry_after_metered_reply("metered-402", "k", 402)));
    assert!(swapped(&retry_after_metered_reply("metered-429", "k", 429)));
    assert_eq!(
        retry_after_metered_reply("metered-529", "k", 529),
        Went::NotAgain
    );
    assert_eq!(
        retry_after_metered_reply("metered-502", "k", 502),
        Went::NotAgain
    );
    assert_eq!(
        retry_after_metered_reply("metered-200", "k", 200),
        Went::NotAgain
    );
    assert_eq!(
        retry_after_metered_reply("sub-402", "a", 402),
        Went::NotAgain
    );
    assert_eq!(
        retry_after_metered_reply("sub-429", "a", 429),
        Went::NotAgain
    );
}

/// ★ 换号 · 记事实问「这个号在 key 表里那一行」时（`row_of`），本地号那一行交出去带着「是本地号」，别的行不带；表里没有 ⇒ `None`。
#[test]
fn row_of_hands_a_local_row_over_as_local() {
    let entries = creds_core::store::read_accounts(
        &creds_core::store::parse(
            r#"{"accounts":{
                "hn":{"base_url":"http://127.0.0.1:18002","auth_style":"none","models":{"main":"fixture-model"}},
                "plain":{"api_key":"sk-FIXTURE-NOT-A-REAL-KEY"}
            }}"#,
        )
        .expect("夹具"),
    );
    let upstreams = Upstreams::from_env(&|_| None).expect("内置默认必须解析得了");
    let family = families(crate::agents::REGISTRY, None);
    let (table, rejected, _) = table::build(entries, &upstreams.placer(&family));
    assert!(rejected.is_empty(), "正控：两行都进了表");
    let accounts = Accounts::new(table, upstreams, crate::platform::fs::Own::for_tests());
    let claude = "claude-code";
    assert_eq!(
        accounts.row_of(claude, "hn"),
        Some(table::KeyRow {
            reach: true,
            local: true
        })
    );
    assert_eq!(accounts.row_of(claude, "plain"), Some(table::KeyRow::REACH));
    assert_eq!(accounts.row_of(claude, "nobody"), None);
}

// ── 按来处绑号的那一家（Codex）点了号起的会话：中转首见那一发先钉在起会话那个号上，再问换号 ──────────────

/// Codex 订阅号 `auth.json` 的访问令牌：一段在 `exp` 过期的假 JWT（头 · 载荷 · 签名三段 base64url，不补位）。
/// 同一个号号目录里那份与发出去那份要逐字相同（认号比的是整串）⇒ 调用方只取一次钟、`exp` 两处共用。
fn codex_token(id: &str, exp: u64) -> String {
    let seg = |b: &[u8]| {
        cmd_wire::b64::b64_encode(b)
            .trim_end_matches('=')
            .replace('+', "-")
            .replace('/', "_")
    };
    format!(
        "{}.{}.{}",
        seg(br#"{"alg":"RS256","typ":"JWT"}"#),
        seg(serde_json::json!({"exp": exp, "sub": id})
            .to_string()
            .as_bytes()),
        seg(b"sig")
    )
}

/// 临时家目录：Codex 订阅号 y · z（各一份假 `auth.json`）；新会话那份策略「照列表先后」、池子里 y 在 z 前（想用 y）；
/// 来处 `0123abcd` 那份上游描述记着起会话的号 z，`pin` 照给的。回中转首见那一发之后账本里这条会话的那一条。
fn codex_session_after_first_sight(
    tag: &str,
    pin: bool,
) -> crate::accounts::rotation::rules::book::Session {
    use crate::accounts::relay::session_upstream::{leave, UpstreamDesc};
    use crate::accounts::rotation::setup::{samples, script, shelf, uses::Setup};
    let root = test_home::scratch(&format!("codex-pin-{tag}"));
    let own = crate::platform::fs::Own::issue_data_at(&root);
    // 令牌的过期时刻只取这一次钟：号目录里那份与这一发带的那份逐字相同，中间隔多久都一样。
    let far = crate::common::time::now_secs() + 86_400;
    let accts = root.join("accts");
    for id in ["y", "z"] {
        let dir = accts.join(id);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let doc = serde_json::json!({
            "auth_mode": "chatgpt",
            "OPENAI_API_KEY": null,
            "tokens": {
                "id_token": codex_token(id, far),
                "access_token": codex_token(id, far),
                "refresh_token": format!("rt-{id}"),
                "account_id": format!("acct-{id}"),
            },
            "last_refresh": "2026-11-01T00:00:00Z",
        });
        std::fs::write(dir.join("auth.json"), doc.to_string()).expect("夹具");
    }
    let src = samples::of(0);
    let mut head = script::parse(src).expect("读得懂").head;
    head.settings = serde_json::json!({
        "caps": {},
        "capKind": "soft",
        "accounts": [{"id": "y"}, {"id": "z"}],
    });
    head.tz = Some("UTC".into());
    let text = script::with_head(src, &head).expect("头");
    shelf::write_file(&own, "t-codex", &text).expect("写策略");
    let store = std::sync::Arc::new(crate::accounts::rotation::RotationStore::at(Some(
        root.join(crate::accounts::rotation::FILE_NAME),
    )));
    Setup::of(std::sync::Arc::clone(&store))
        .adopt(&own, Some("t-codex"))
        .expect("装策略");
    let desc = UpstreamDesc {
        egress: Vec::new(),
        base: None,
        account: Some("z".into()),
        rotate: true,
        pin,
        pid: std::process::id(),
        at: 1,
    };
    leave(&own, "0123abcd", &desc, &|_| true).expect("留得下描述");
    let book: rotate::BookAt = {
        let accts = accts.clone();
        std::sync::Arc::new(move |_| {
            Some(acct_core::AccountBook {
                accounts: ["y", "z"]
                    .iter()
                    .map(|id| acct_core::ManifestAccount {
                        agent: Some("codex".to_string()),
                        ..rotate::test_support::book_row(id, Some(accts.join(id)), false)
                    })
                    .collect(),
            })
        })
    };
    let quota = std::sync::Arc::new(Ledger::at(Some(
        root.join(crate::accounts::quota::ledger::FILE_NAME),
    )));
    let port = crate::refusing_port::refusing_port();
    let hop = rotate::Hop::new(
        std::sync::Arc::clone(&store),
        std::sync::Arc::clone(&quota),
        Some(root.clone()),
        book,
        rotate::HistoryPorts {
            live: std::sync::Arc::new(std::collections::BTreeSet::new),
            once: std::sync::Arc::new(|_: &str| false),
            ring: std::sync::Arc::new(|| {}),
        },
        Some(crate::accounts::oauth::TokenEndpoint {
            base: backend_relay::base_of(&format!("http://127.0.0.1:{port}")).expect("base"),
            rest: "/oauth/token".into(),
            deadline: std::time::Duration::from_millis(2_000),
        }),
    );
    let accounts = Accounts::new(
        RoutingTable::build(std::iter::empty()),
        Upstreams::from_env(&|_| None).expect("内置默认"),
        own,
    )
    .recording_to(quota)
    .rotating_with(hop);
    let origin = comms_outward::RouteOrigin {
        token: "0123abcd".into(),
        parent: None,
    };
    let bearer = format!("Bearer {}", codex_token("z", far));
    let pairs = [("Authorization", bearer.as_str())];
    let ask = Ask {
        method: "POST",
        path: "/responses",
        label: "s-codex",
        origin: Some(&origin),
        body: b"{}",
        heads: &[],
        credentials: comms_outward::Credentials::new(&pairs),
    };
    let key = RouteKey {
        seg1: "codex".to_string(),
        seg2: "z".to_string(),
    };
    accounts.resolve(Mode::Passthrough, &key, &ask, &mut |_| {});
    let s = store
        .now()
        .sessions
        .get("s-codex")
        .cloned()
        .expect("首见该记下这条会话");
    let _ = std::fs::remove_dir_all(&root);
    s
}

/// ★ Codex 点了 z 起新会话（上游描述记着钉、号 z）⇒ 中转首见那一发先钉在 z 上再问换号：开会话的号 · 在用的号是 z，
/// 拖出来的先后第一格是 z（算钉住，策略列表里 y 排在前也不换走，钉住怎么判照 `decide` 那一侧的判据）。描述不钉 ⇒ 不钉、照策略。
#[test]
fn a_codex_session_named_at_launch_stays_on_that_account_from_first_sight() {
    let pinned = codex_session_after_first_sight("on", true);
    assert_eq!(
        (pinned.start.as_str(), pinned.current.as_str()),
        ("z", "z"),
        "钉了却被换走：{pinned:?}"
    );
    assert_eq!(
        pinned.temp.first().map(String::as_str),
        Some("z"),
        "{pinned:?}"
    );
    let free = codex_session_after_first_sight("off", false);
    assert!(free.temp.is_empty(), "没钉却记了先后：{free:?}");
}
