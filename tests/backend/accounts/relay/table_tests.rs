use super::*;
use backend_relay::base_of;
use creds_core::store;

/// 判据里这些行挂在谁名下。**名字刻意不是任何一家真 agent** —— 本文件量的是
/// 「键有两段」这件事本身，与哪家是登记过的无关（那一格在下面单独量）。
const AGENT: &str = "agent-under-test";

fn base(u: &str) -> Base {
    base_of(u).expect("夹具的 base 应当解析得了")
}

/// 每一行都挂在 `agent` 名下、没写 `base_url` 的取 `default`（装表收的那一口：一行归哪一家 · 那一家的默认上游）。
fn at(agent: &'static str, default: &str) -> impl Fn(&str) -> Option<(&'static str, Base)> {
    let b = base(default);
    move |_| Some((agent, b.clone()))
}

fn entries(raw: &str) -> Vec<AccountEntry> {
    store::read_accounts(&store::parse(raw).expect("夹具应当可解析"))
}

/// ★★ 装表这一步**认得两条账号，各带各的上游与各自的 key**。
#[test]
fn two_accounts_land_in_two_rows_each_with_its_own_upstream_and_key() {
    let (t, bad, _) = build(
        entries(
            r#"{"accounts":{
                    "acct-a":{"api_key":"KEY-A","base_url":"https://a.invalid"},
                    "acct-b":{"api_key":"KEY-B"}
                }}"#,
        ),
        &at(AGENT, "https://default.invalid"),
    );
    assert!(bad.is_empty(), "不该有装不进去的行：{:?}", bad.len());
    assert_eq!(t.len(), 2);

    let a = t.lookup(AGENT, "acct-a").expect("A 应当查得到");
    let b = t.lookup(AGENT, "acct-b").expect("B 应当查得到");
    // ★★ **反空真排最前**：两行的 key 必须**不同**，
    //    否则下面「各用各的」整族断言恒真。
    assert_ne!(
        a.key().expect("A").expose_for_auth_header(),
        b.key().expect("B").expose_for_auth_header(),
        "两行的 key 一样 —— 下面整族断言在空转"
    );
    // ★ 同理：两行的**端点**也必须不同（要判的就是每行端点不一样）。
    assert_ne!(
        a.base().host_header(),
        b.base().host_header(),
        "两行的端点一样 —— 「端点跟着行走」那一向量不到"
    );
    // 期望值全是**手写字面量**。
    assert_eq!(a.base().host_header(), "a.invalid");
    assert_eq!(a.key().expect("A 有 key").expose_for_auth_header(), "KEY-A");
    // 没写 `base_url` 的那条用**默认上游** —— 这不是回落，是这一行的字段取默认值。
    assert_eq!(b.base().host_header(), "default.invalid");
    assert_eq!(b.key().expect("B 有 key").expose_for_auth_header(), "KEY-B");
}

/// ★★★ **`KH2` 在这一层的那一半**：查不到就是查不到，**没有任何一行会被顶上来**。
#[test]
fn an_account_that_is_not_in_the_table_resolves_to_nothing() {
    let (t, _, _) = build(
        entries(r#"{"accounts":{"acct-a":{"api_key":"KEY-A"}}}"#),
        &at(AGENT, "https://default.invalid"),
    );
    // 分母 = 我列出的这 4 个不存在的 id。
    for miss in ["acct-b", "default", "", "ACCT-A"] {
        assert!(
            t.lookup(AGENT, miss).is_none(),
            "{miss:?} 不在表里，却查到了一行 —— 那就是回落"
        );
    }
    // ★ 非空对照承重：同一张表、同一把尺子，**存在**的那一条查得到。
    assert!(t.lookup(AGENT, "acct-a").is_some(), "这把尺子是瞎的");
}

/// **进不了表的两形，都要出声**，而且不许静默回落。
#[test]
fn a_row_that_cannot_be_reached_or_cannot_be_parsed_is_rejected_out_loud() {
    let (t, bad, _) = build(
        entries(
            r#"{"accounts":{
                    "bad.id":{"api_key":"K1"},
                    "ok-id":{"api_key":"K2","base_url":"ftp://nope"},
                    "good":{"api_key":"K3"}
                }}"#,
        ),
        &at(AGENT, "https://default.invalid"),
    );
    // ★★ **承重的那条排最前**：排在 `assert_eq!(t.len(), 1)` 后面的话，
    //    坏了只会红在那条上，**这一句一次都不被求值**。
    assert!(
        t.lookup(AGENT, "ok-id").is_none(),
        "打错的端点回落到了默认上游 —— 那比 404 坏得多"
    );
    // 同族的另一半：id 装不下的那条也不许在表里。
    assert!(
        t.lookup(AGENT, "bad.id").is_none(),
        "id 当不了路由段的那条进了表"
    );

    assert_eq!(t.len(), 1, "只有 `good` 该进表");
    assert!(t.lookup(AGENT, "good").is_some());
    assert_eq!(bad.len(), 2, "两条都该被说出去：{}", bad.len());
    let ids: Vec<&str> = bad.iter().map(|r| r.id.as_str()).collect();
    assert!(ids.contains(&"bad.id"), "id 装不下那条没被说出去");
    assert!(ids.contains(&"ok-id"), "base_url 坏那条没被说出去");
}

/// 凭据文件的**旧形**（顶层一把 key）装出来是一条 id 逐字是 `default` 的行，
/// 用默认上游 —— **别的 id 一律查不到**。
#[test]
fn the_legacy_single_key_file_becomes_exactly_one_reachable_row() {
    let (t, bad, _) = build(
        entries(r#"{"api_key":"LEGACY"}"#),
        &at(AGENT, "https://api.example.invalid"),
    );
    // ★★ **承重的那条排最前**：它是「**有名字的行**，不是默认行」
    //    这句话的全部内容。
    assert!(
        t.lookup(AGENT, "anything-else").is_none(),
        "别的账号段也查到了那一行 —— 那它就成了「默认行」，正是 `KH2` 禁的回落"
    );
    assert!(bad.is_empty());
    assert_eq!(t.len(), 1);
    let row = t
        .lookup(AGENT, store::LEGACY_ACCOUNT_ID)
        .expect("default 应当查得到");
    assert_eq!(row.base().host_header(), "api.example.invalid");
    assert_eq!(
        row.key().expect("有 key").expose_for_auth_header(),
        "LEGACY"
    );
}

/// **行在、但这一行没配 key** —— 合法状态（订阅那一档），`lookup` 查得到、`key()` 是 `None`。
///
/// 这一条与上面那条 `an_account_that_is_not_in_the_table_resolves_to_nothing`
/// **是两件事**，件计划逐字要求它们分开。
#[test]
fn a_row_can_exist_and_still_have_no_key_of_its_own() {
    let (t, bad, _) = build(
        entries(r#"{"accounts":{"sub-only":{"base_url":"https://sub.invalid"}}}"#),
        &at(AGENT, "https://default.invalid"),
    );
    assert!(bad.is_empty());
    let row = t.lookup(AGENT, "sub-only").expect("行应当在");
    assert!(row.key().is_none(), "这一行不该有 key");
    assert_eq!(row.base().host_header(), "sub.invalid");
    // ★ 没写 `auth_style` 的那一行落到默认 ⇒ 一份旧文件的行为一个字节不变。
    assert_eq!(row.auth_style(), AuthStyle::DEFAULT);
}

/// ★★★ 鉴权头形状**跟着行走**，两行各是各的。
///
/// # 反空真排最前
///
/// 两行的形状必须**不同** —— 一样的话「跟着行走」这一向根本量不到。
#[test]
fn each_row_carries_its_own_auth_style_and_a_missing_one_means_the_default() {
    let (t, bad, _) = build(
        entries(
            r#"{"accounts":{
                    "as-xapikey":{"api_key":"K1","auth_style":"x-api-key"},
                    "as-default":{"api_key":"K2"},
                    "as-local":{"base_url":"http://127.0.0.1:11434/v1","auth_style":"none"}
                }}"#,
        ),
        &at(AGENT, "https://default.invalid"),
    );
    assert!(bad.is_empty(), "不该有装不进去的行：{}", bad.len());
    assert_eq!(t.len(), 3);

    let x = t.lookup(AGENT, "as-xapikey").expect("x-api-key 那一行");
    let d = t.lookup(AGENT, "as-default").expect("没写的那一行");
    let l = t.lookup(AGENT, "as-local").expect("本地那一行");
    // ★★ 反空真：三行的形状两两不同（否则下面整族断言恒真）。
    assert_ne!(x.auth_style(), d.auth_style());
    assert_ne!(x.auth_style(), l.auth_style());
    assert_ne!(d.auth_style(), l.auth_style());
    // 期望值是**手写字面量**。
    assert_eq!(x.auth_style(), AuthStyle::XApiKey);
    assert_eq!(d.auth_style(), AuthStyle::DEFAULT);
    assert_eq!(l.auth_style(), AuthStyle::NoAuth);
    // ★ 本地那一行的三样**同时**成立：无鉴权 · 自定义 host:port/path · 明文回环。
    assert!(l.key().is_none(), "本地那一行不该有 key");
    assert_eq!(l.base().host_header(), "127.0.0.1:11434");
    assert_eq!(l.base().upstream_target("/v1/messages"), "/v1/v1/messages");
}

/// ★★★ **认不出的 `auth_style` 不许被悄悄当成默认**；不发头的那一行带着 key（号目录里给那一家看、免得弹登录的那一格）照进表，
/// 这一行上去的请求一个鉴权头都不带（客户端那份也摘掉）。
///
/// # 单断在这里是承重的
///
/// 认不出那一条有一格**只有它红**的夹具行，而不是一格「全都坏」的行 —— 后者只买得到目录级塌陷。
#[test]
fn a_row_whose_auth_style_makes_no_sense_is_rejected_out_loud() {
    let (t, bad, _) = build(
        entries(
            r#"{"accounts":{
                    "typo":{"api_key":"K1","auth_style":"bearerr"},
                    "no-auth":{"api_key":"K2","auth_style":"none"},
                    "good":{"api_key":"K3","auth_style":"bearer"}
                }}"#,
        ),
        &at(AGENT, "https://default.invalid"),
    );
    assert!(
        t.lookup(AGENT, "typo").is_none(),
        "认不出的 auth_style 被回落成默认了 —— 症状是一条查不出来的 401"
    );
    assert_eq!(bad.len(), 1, "只该拒认不出的那一行");
    assert_eq!(bad[0].id, "typo");
    assert_eq!(bad[0].why, WHY_AUTH_STYLE_UNKNOWN.as_str());
    assert!(t.lookup(AGENT, "good").is_some(), "这把尺子是瞎的");
    assert!(
        t.lookup(AGENT, "no-auth").is_some(),
        "不发头的那一行带着 key 就被拒了 —— 那一格只是给那一家看、免得弹登录的"
    );
    assert_eq!(
        ask(
            &t,
            &upstreams_without_env(),
            Mode::Substitute,
            AGENT,
            "no-auth"
        ),
        Said::Substitute("default.invalid".to_string(), None),
        "不发头的那一行上去的请求带了鉴权头"
    );
}

/// ★★★ **明文 http 只许连回环**。
///
/// ⚠ 分母 = 我列出的这 4 形（2 形该拒、2 形该放）。它**不是**「所有明文写法」。
#[test]
fn a_plaintext_upstream_is_only_allowed_on_loopback() {
    let (t, bad, _) = build(
        entries(
            r#"{"accounts":{
                    "off-loopback":{"api_key":"K1","base_url":"http://1.2.3.4/v1"},
                    "private-lan":{"api_key":"K2","base_url":"http://192.0.2.1:8000/v1"},
                    "on-loopback":{"api_key":"K3","base_url":"http://127.0.0.1:11434/v1"},
                    "tls-anywhere":{"api_key":"K4","base_url":"https://1.2.3.4/v1"}
                }}"#,
        ),
        &at(AGENT, "https://default.invalid"),
    );
    // ★★ 承重的排最前：明文 + 非回环的两条**一条都不许进表**。
    assert!(
        t.lookup(AGENT, "off-loopback").is_none(),
        "明文 http 打到公网地址进了表 —— 那一行的 key 会明着过网线"
    );
    assert!(
        t.lookup(AGENT, "private-lan").is_none(),
        "内网也不是回环：那把 key 仍然明着过网线，只是网线短一点"
    );
    // ★ 非空对照（两格，各自单断）：回环上的明文放行，非回环上的 TLS 也放行
    //   ⇒ 本条判的是「明文 **且** 非回环」这个合，不是其中任一个。
    assert!(
        t.lookup(AGENT, "on-loopback").is_some(),
        "回环上的明文被拒了 —— 那把本地部署这一格整个关掉了"
    );
    assert!(
        t.lookup(AGENT, "tls-anywhere").is_some(),
        "TLS 打到公网被拒了 —— 本条把 `裁-1` 反过来读了"
    );
    assert_eq!(t.len(), 2);
    for id in ["off-loopback", "private-lan"] {
        let r = bad
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("{id} 没被说出去"));
        assert_eq!(r.why, WHY_PLAINTEXT_OFF_LOOPBACK.as_str());
    }
}

/// ★★ **能用但行为与默认不同的行要出声** —— 那是 [`Note`] 这个类型的全部意义。
///
/// # 它治的是最阴的那一格
///
/// 路径前缀是**承重的、会改变字节**，而它错了的时候（前缀与客户端路径头一段重了）
/// 上游给的是一个 404 ——「配错了」与「上游挂了」同形。
/// ⇒ 装表那一刻就把这件事说出来，别等它变成一条查不出来的 404。
#[test]
fn a_row_that_still_works_but_behaves_differently_gets_a_note() {
    let (t, bad, notes) = build(
        entries(
            r#"{"accounts":{
                    "plain":{"api_key":"K1"},
                    "prefixed":{"api_key":"K2","base_url":"https://gw.invalid/anthropic"},
                    "xapikey":{"api_key":"K3","auth_style":"x-api-key"}
                }}"#,
        ),
        &at(AGENT, "https://default.invalid"),
    );
    assert!(bad.is_empty(), "这三条都该进表：{}", bad.len());
    assert_eq!(t.len(), 3);

    let of = |id: &str| -> Vec<&'static str> {
        notes
            .iter()
            .filter(|n| n.id == id)
            .map(|n| n.what)
            .collect()
    };
    // ★★ **反空真排最前**：什么都没配特别的那一行**一条 note 都不该有**
    //    —— 没有这一格，「出声了」可能只是因为它对每一行都出声。
    assert!(
        of("plain").is_empty(),
        "默认那一行也出声了 ⇒ 全是噪音：{:?}",
        of("plain")
    );
    assert_eq!(of("prefixed"), vec![NOTE_PATH_PREFIX.as_str()]);
    assert_eq!(of("xapikey"), vec![NOTE_AUTH_STYLE_X_API_KEY.as_str()]);
    assert_eq!(notes.len(), 2, "note 的条数不对：{}", notes.len());
}

/// ★★ **非默认的每一个鉴权头形状都有话说**，默认那个不说。
///
/// 它把「哪个是默认」这件事的住址钉在 `AuthStyle::DEFAULT` 上：
/// 默认值哪天换了，本条会去核新的那个不出声、旧的那个开始出声。
/// ⚠ 它**不**证明那几句话是对的（散文没人机检），只证明「一个都没漏、也没有两个共用一句」。
#[test]
fn every_auth_style_other_than_the_default_gets_announced() {
    assert!(
        note_for_auth_style(AuthStyle::DEFAULT).is_none(),
        "默认那个形状也出声 ⇒ 每一行都会印一句，那是噪音不是信号"
    );
    let mut said: Vec<&'static str> = Vec::new();
    for s in AuthStyle::ALL.iter().copied() {
        if s == AuthStyle::DEFAULT {
            continue;
        }
        let what =
            note_for_auth_style(s).unwrap_or_else(|| panic!("{s:?} 是非默认形状，却一个字都不说"));
        said.push(what);
    }
    // 反空真：真的走过至少一个非默认成员。
    assert!(!said.is_empty(), "闭集里只有默认那一个 —— 本条在空转");
    let n = said.len();
    said.sort();
    said.dedup();
    assert_eq!(said.len(), n, "有两个形状共用了同一句话：{said:?}");
}

// ════════════════════════════════════════════════════════════════════════════
//  表的键是 agent ＋ 账号 · 默认上游每 agent 一行 · 未登记直接拒
// ════════════════════════════════════════════════════════════════════════════
//
// 期望值一律**手写字面量**（`"claude-code"` · `"CCM_AGENT_UPSTREAM_CLAUDE_CODE"` · 那条官方 URL 的主机名），
// 不拿被测的 `Upstreams::file_agent` / 适配层那一格（`agents::Adapter::upstream`）去算 —— 拿被测那一格写期望值再拿它去读，
// 两侧同源，恒真。

use super::super::{decide, Upstreams};
use backend_relay::{Destination, Mode, RouteKey};

/// 问一次生产段那张决策表，把答案压成一个好比对的形状。
#[derive(Debug, PartialEq, Eq)]
enum Said {
    /// `(状态行, 原因头)`〔两格同是 404，靠原因头分开〕。
    Refuse(&'static str, &'static str),
    Passthrough(String),
    /// `(上游主机, 要写的那个头值)`。
    Substitute(String, Option<String>),
}

fn ask(t: &RoutingTable, u: &Upstreams, mode: Mode, seg1: &str, seg2: &str) -> Said {
    ask_naming(t, u, mode, seg1, seg2, &[])
}

/// 同上，这一发带着 `names` 这几个头（只有名字）。
fn ask_naming(
    t: &RoutingTable,
    u: &Upstreams,
    mode: Mode,
    seg1: &str,
    seg2: &str,
    names: &[&str],
) -> Said {
    let key = RouteKey {
        seg1: seg1.to_string(),
        seg2: seg2.to_string(),
    };
    let mut out = None;
    decide(t, u, mode, &key, names, &mut |d| {
        out = Some(match d {
            Destination::Refuse { status, reason, .. } => Said::Refuse(status, reason),
            Destination::Reply { status, .. } => panic!("决策表不该答现成回包：{status}"),
            Destination::Passthrough { upstream, .. } => Said::Passthrough(upstream.host_header()),
            Destination::Substitute { upstream, auth, .. } => Said::Substitute(
                upstream.host_header(),
                auth.write.first().map(|(_, v)| v.to_string()),
            ),
        });
    });
    out.expect("上游选择一次都没答")
}

/// 注册表里没有的一家（手写，不随哪家登没登记变）。
const UNREGISTERED: &str = "agent-unregistered";

/// 没有任何环境变量时那一份（每家取内置默认）。
fn upstreams_without_env() -> Upstreams {
    Upstreams::from_env(&|_| None).expect("内置默认必须解析得了")
}

/// ★★★ **表的键是 agent ＋ 账号**：同一个账号 id 挂在两家名下 = **两行**，各带各的上游与 key；
/// 第三家拿同一个 id 来查 ⇒ **查不到**（`/s/` 回 404，一个字节不发上游）。
///
/// `lookup` 只收账号的话，这里的三问会拿到**同一行**：claude 的 3 号与 codex 的 3 号成了一个东西。
#[test]
fn the_same_account_id_under_two_agents_is_two_rows_and_a_third_agent_finds_neither() {
    let a = base("https://a.invalid");
    let b = base("https://b.invalid");
    let t = RoutingTable::build([
        (
            "agent-one".to_string(),
            "3".to_string(),
            a,
            Some(creds_core::SecretKey::new("KEY-ONE")),
            AuthStyle::DEFAULT,
        ),
        (
            "agent-two".to_string(),
            "3".to_string(),
            b,
            Some(creds_core::SecretKey::new("KEY-TWO")),
            AuthStyle::DEFAULT,
        ),
    ]);
    // 反空真排最前：两行真的是两行（不是后一行把前一行盖掉了）。
    assert_eq!(
        t.len(),
        2,
        "同一个账号 id 在两家名下只剩一行 ⇒ 键里没有 agent"
    );

    let u = upstreams_without_env();
    assert_eq!(
        ask(&t, &u, Mode::Substitute, "agent-one", "3"),
        Said::Substitute("a.invalid".into(), Some("Bearer KEY-ONE".into()))
    );
    assert_eq!(
        ask(&t, &u, Mode::Substitute, "agent-two", "3"),
        Said::Substitute("b.invalid".into(), Some("Bearer KEY-TWO".into())),
        "第二家拿到的不是它自己那一行 ⇒ 表仍然只按账号查"
    );
    // ★ 最坏失效形态的那一格：第三家（今天它就是 codex 的位置）拿同一个 id ⇒ 404，不是「借一行」。
    assert_eq!(
        ask(&t, &u, Mode::Substitute, "agent-three", "3"),
        Said::Refuse("404 Not Found", "no-account-row"),
        "第三家查到了别家的 3 号 ⇒ 那就是「拿 A 的 key 发 B 的请求」"
    );
}

/// ★★ 凭据文件装表那条真路（`build`）：每一行挂在**交进来的那一家**名下，别家查不到。
#[test]
fn a_credentials_row_belongs_to_the_family_of_its_account_in_the_book() {
    // 号表：`cx` 是 Codex 的号，`cc` 是 Claude Code 的号（清单没写 agent ⇒ 缺省那一家）；`loose` 不在库里。
    let book = acct_core::AccountBook {
        accounts: vec![
            acct_core::ManifestAccount {
                name: "cx".into(),
                config_dir: Some("/accts/cx".into()),
                agent: Some(crate::agents::codex::AGENT_KIND.into()),
                ..Default::default()
            },
            acct_core::ManifestAccount {
                name: "cc".into(),
                config_dir: Some("/accts/cc".into()),
                ..Default::default()
            },
        ],
    };
    let u = upstreams_without_env();
    let family = crate::accounts::relay::families(crate::agents::REGISTRY, Some(&book));
    let place = u.placer(&family);
    let (t, bad, _) = build(
        entries(
            r#"{"accounts":{"cx":{"api_key":"KEY-X"},"cc":{"api_key":"KEY-C"},"loose":{"api_key":"KEY-L"}}}"#,
        ),
        &place,
    );
    assert!(bad.is_empty(), "{}", bad.len());
    let cx = t
        .lookup("codex", "cx")
        .expect("Codex 的号那一行挂在 codex 名下");
    assert_eq!(
        (cx.base().host.as_str(), cx.base().path.as_str()),
        ("api.openai.com", "/v1"),
        "Codex 的 key 行没写端点 ⇒ 那一家不带头那一支的默认上游"
    );
    assert!(
        t.lookup("claude-code", "cx").is_none(),
        "Codex 的号挂到了 claude-code"
    );
    assert!(t.lookup("claude-code", "cc").is_some());
    assert!(t.lookup("codex", "cc").is_none());
    assert!(
        t.lookup("claude-code", "loose").is_some(),
        "库里没有的 id ⇒ 缺省那一家"
    );
}

/// 一行说不出归哪一家（装表那一口答不出）⇒ 出声拒，不回落到哪一家。
#[test]
fn a_row_whose_family_cannot_be_told_is_rejected_out_loud() {
    let (t, bad, _) = build(
        entries(r#"{"accounts":{"acct-a":{"api_key":"KEY-A"}}}"#),
        &|_: &str| None,
    );
    assert_eq!(t.len(), 0);
    assert_eq!(bad.len(), 1);
    assert_eq!(bad[0].why, WHY_NO_FAMILY.as_str());
}

/// ★★★ **默认上游每 agent 一行 ＋ 「未登记直接拒」**：`/t/` ＋ 表里无行 ⇒ **登记过的那家**发到它**自己那一行**，
/// **未登记的**被拒（我们拒的一律 4xx：404 ＋ 原因头 `agent-not-registered`）。两格用同一把尺子量，互为对照。
///
/// 🔴 那个拒绝 **不许**变成「透传到某一家」：那正是那条 🔴 禁的回落。
#[test]
fn passthrough_without_a_row_goes_to_that_agents_own_upstream_and_an_unregistered_agent_is_refused()
{
    let t = RoutingTable::build(std::iter::empty());
    let u = upstreams_without_env();
    assert_eq!(
        ask(&t, &u, Mode::Passthrough, "claude-code", "acct-anything"),
        Said::Passthrough("api.anthropic.com".into()),
        "登记过的那家在 `/t/` 无行时没有发到它自己的默认上游"
    );
    assert_eq!(
        ask(&t, &u, Mode::Passthrough, UNREGISTERED, "acct-anything"),
        Said::Refuse("404 Not Found", "agent-not-registered"),
        "🔴 未登记的 agent 没被拒 ⇒ 它的请求被发到了某一家的上游"
    );
    // `/s/` 无行仍是 404（`§3.1` 第 2 行，一字不改），与 agent 登没登记无关。
    for agent in ["claude-code", UNREGISTERED] {
        assert_eq!(
            ask(&t, &u, Mode::Substitute, agent, "acct-anything"),
            Said::Refuse("404 Not Found", "no-account-row"),
            "{agent}：`/s/` 无行该是 404"
        );
    }
}

/// ★★ **每家一个环境旋钮**，而且它**只盖那一家**。
///
/// 取值器按**手写的变量名**答话 ⇒ 名字写错 / 读错了家，下面当场对不上。
#[test]
fn each_agents_env_knob_overrides_only_that_agents_default() {
    let got = Upstreams::from_env(&|k| {
        (k == "CCM_AGENT_UPSTREAM_CLAUDE_CODE").then(|| "http://127.0.0.1:1/pfx".to_string())
    })
    .expect("回环明文是合法上游");
    let cc = got.of("claude-code", &[]).expect("claude-code 该登记着");
    assert_eq!(cc.host_header(), "127.0.0.1:1");
    assert_eq!(cc.path, "/pfx", "旋钮里那段路径前缀被丢掉了");
    // 非空对照：不设旋钮时是内置默认 —— 证明上面那格不是「恒等于取值器的值」。
    let dflt = upstreams_without_env();
    assert_eq!(
        dflt.of("claude-code", &[]).expect("登记着").host_header(),
        "api.anthropic.com"
    );
    assert_ne!(got, dflt);
    // 认不出 ⇒ `None`（调用方出声退 2），不跳过、不回落。
    assert!(Upstreams::from_env(&|_| Some("ftp://x".to_string())).is_none());
    // 未登记的那家：查不到，不是拿别家的顶上。
    assert!(!got.has(UNREGISTERED));
}

/// ★ 每家一行的默认上游**自己的形状**：家名不重 · 旋钮不重。
/// 那一格住适配层（`agents::Adapter::upstream`），这里读的是上游选择读它的那个唯一入口。
///
/// ⚠ 这是一条**构造期**断言（注册表是一个 `const`），它买的是「加第二家时不会把旋钮抄成同一个」。
#[test]
fn the_per_agent_upstream_table_has_no_duplicate_agent_or_knob() {
    let rows: Vec<_> = crate::agents::default_upstreams(crate::agents::REGISTRY).collect();
    let agents: std::collections::BTreeSet<&str> = rows.iter().map(|a| a.route_id).collect();
    let knobs: std::collections::BTreeSet<&str> = rows.iter().map(|a| a.env).collect();
    assert!(
        !rows.is_empty(),
        "一家都没登记 ⇒ 每一家都未登记，下面几条空转"
    );
    assert_eq!(agents.len(), rows.len(), "同一家登记了两行");
    assert_eq!(
        knobs.len(),
        rows.len(),
        "两家共用一个环境旋钮 ⇒ 盖一家等于盖两家"
    );
}

/// ★ **上游选择的默认上游只来自适配层那一格**（两向集合相等）：
/// 上游选择装出来的「登记了默认上游的家」== 适配层注册表里 `upstream` 那一格填了的家（按路由名）；
/// 适配层里那一格没填的每一家（按注册表逐家问）在上游选择里都查不到。
///
/// 守的要求：「**写死, 跟着适配层**」—— 每家 agent 的默认上游住 `agents::Adapter` 上那一格，上游选择只查它。
/// 异源：左边是上游选择**运行期装出来的表**，右边是适配层注册表（不经 `default_upstreams` 那个入口，直接逐家读 `REGISTRY`）。
/// 另一半（「上游选择里没有第二个默认上游的来源」—— URL 字面量与旧表名的处数）住 `relay::table_guard`。
#[test]
fn the_default_upstreams_come_from_the_adapter_cell_and_nowhere_else() {
    let got = upstreams_without_env();
    let from_selection: std::collections::BTreeSet<&str> = got.by_agent.keys().copied().collect();
    let from_adapter: std::collections::BTreeSet<&str> = crate::agents::REGISTRY
        .iter()
        .filter_map(|a| a.upstream.as_ref().map(|u| u.route_id))
        .collect();
    assert!(
        !from_adapter.is_empty(),
        "适配层一家都没填 —— 下面那条相等空转"
    );
    assert_eq!(
        from_selection, from_adapter,
        "上游选择登记了默认上游的家 ≠ 适配层那一格填了的家 —— 默认上游又有了第二个家"
    );
    for a in crate::agents::REGISTRY {
        if let Some(u) = a.upstream.as_ref() {
            assert_eq!(
                got.by_agent.get(u.route_id),
                crate::accounts::relay::UpstreamPick::parse(u.fallback, None).as_ref(),
                "`{}` 的默认上游不是适配层那一格写的那个",
                u.route_id
            );
        }
    }
    // 手写的那一格（异源于上面的逐家读）：没登记的那家 ⇒ 查不到。
    assert!(
        !got.has(UNREGISTERED),
        "没在适配层登记的一家，上游选择却查得到"
    );
}

/// ★ 按头二选一的默认上游：这一发带那个头（名字不分大小写）⇒ `present`，不带 ⇒ `absent`；配了旋钮 ⇒ 一律旋钮那个。
/// 决策表 `/t/` 无行那一格按这一发的头名取，同一家两种请求落到两个上游。
#[test]
fn a_by_header_default_upstream_picks_by_the_request_s_own_header_names() {
    use crate::agents::Fallback;
    let f = Fallback::ByHeader {
        header: "X-Login-Form",
        present: "https://present.invalid/p",
        absent: "https://absent.invalid/a",
    };
    let pick = crate::accounts::relay::UpstreamPick::parse(f, None).expect("两个都解析得了");
    assert_eq!(
        pick.for_names(&["host", "x-login-form"]).host_header(),
        "present.invalid"
    );
    assert_eq!(
        pick.for_names(&["host", "authorization"]).host_header(),
        "absent.invalid"
    );
    assert_eq!(pick.for_names(&[]).path, "/a");
    let knob = crate::accounts::relay::UpstreamPick::parse(f, Some("http://127.0.0.1:9/k"))
        .expect("回环明文");
    assert_eq!(
        knob.for_names(&["X-Login-Form"]).host_header(),
        "127.0.0.1:9"
    );
    assert_eq!(knob.for_names(&[]).host_header(), "127.0.0.1:9");
    assert!(crate::accounts::relay::UpstreamPick::parse(
        Fallback::ByHeader {
            header: "h",
            present: "ftp://x",
            absent: "https://a.invalid"
        },
        None
    )
    .is_none());

    // 决策表那一格：同一家 `/t/` 无行，带不带那个头各落一边。
    let mut u = upstreams_without_env();
    u.by_agent.insert("agent-two-forms", pick);
    let t = RoutingTable::build(std::iter::empty());
    assert_eq!(
        ask_naming(
            &t,
            &u,
            Mode::Passthrough,
            "agent-two-forms",
            "0",
            &["X-LOGIN-FORM"]
        ),
        Said::Passthrough("present.invalid".into())
    );
    assert_eq!(
        ask_naming(
            &t,
            &u,
            Mode::Passthrough,
            "agent-two-forms",
            "0",
            &["authorization"]
        ),
        Said::Passthrough("absent.invalid".into())
    );
}

// ── 一条 `base_url` 读成中转的 `Base`（`relay::base_of`；装表那一条 `base_if_usable` 用同一份 `base_from` · `shape_said`）──

#[test]
fn parses_the_two_schemes_and_their_default_ports() {
    assert_eq!(
        base_of("https://api.example.com"),
        Ok(Base {
            tls: true,
            host: "api.example.com".to_string(),
            port: 443,
            path: String::new()
        })
    );
    assert_eq!(
        base_of("http://127.0.0.1:18789"),
        Ok(Base {
            tls: false,
            host: "127.0.0.1".to_string(),
            port: 18789,
            path: String::new()
        })
    );
}

#[test]
fn rejects_shapes_it_does_not_understand() {
    // 分母 = 我列出的这 5 形。
    for bad in [
        "ftp://x",
        "api.example.com",
        "https://",
        "://x",
        "https://:443",
    ] {
        assert!(base_of(bad).is_err(), "这一形不该被接受：{bad}");
    }
    // ★ 非空对照排在后面也够（上面几形都是 `Err`，尺子不可能恒 `Err` 还让这一句过）。
    assert!(base_of("https://ok.example").is_ok(), "这把尺子是瞎的");
}

/// ★★★ `base_url` 里那一段路径**装得下**：
/// 不会被 `rest.split('/').next()` 整个丢掉、还照样回 `Some`。
///
/// # 死值验就在这条判据的第一格上
///
/// 第一格逐字是 PM 补充里点名的那个读数：`base_of("https://h:443/v1")`。
/// **改前**它回 `Some(Base{host:"h",port:443})`，`/v1` 静默消失、没有任何东西出声；
/// **改后**那一段留在 `path` 里。⇒ 把 `upstream_url_core::normalize_prefix` 的返回改成
/// 恒 `Ok(String::new())`（形状对、恒答「没有前缀」那张脸），本条当场红。
#[test]
fn the_path_part_of_a_base_url_is_kept_instead_of_being_silently_dropped() {
    // 分母 = 我列出的这 7 形，逐形手写期望值。
    let cases: &[(&str, &str)] = &[
        ("https://h:443/v1", "/v1"),
        ("https://vendor.example/anthropic", "/anthropic"),
        ("http://127.0.0.1:11434/v1", "/v1"),
        ("https://h/openai/v1", "/openai/v1"),
        // 尾随的 `/` 在一个前缀里不携带信息 ⇒ 去掉。
        ("https://h/v1/", "/v1"),
        // 整段就是一个 `/` ⇒ 说的是「根」，等价于没有前缀。
        ("https://h/", ""),
        ("https://h", ""),
    ];
    for (url, want) in cases {
        let b = base_of(url).unwrap_or_else(|e| panic!("{url} 该解析得了：{e:?}"));
        assert_eq!(&b.path, want, "这一形的前缀取错了：{url}");
    }
    // ★ 非空对照承重：这把尺子**分得出**「有前缀」与「没前缀」
    //   （没有这一格，上面那两条 `""` 可能只是因为它恒回空串）。
    assert_ne!(
        base_of("https://h/v1").expect("有前缀那一形").path,
        base_of("https://h").expect("没前缀那一形").path
    );
}

/// **`base_url` 里丢东西要出声** —— 三形各自的理由**不许挤进同一个 `None`**。
#[test]
fn a_base_url_that_carries_things_a_prefix_cannot_carry_says_why() {
    // 分母 = 我列出的这 4 形。
    for bad in [
        "https://h/v1?beta=true",
        "https://h/v1#frag",
        "https://h//v1",
        "https://h:99999/v1",
    ] {
        assert!(base_of(bad).is_err(), "这一形不该被接受：{bad}");
    }
    // ★★ 理由**逐形不同**：四个理由串放进集合去重之后必须还是 4 个。
    //    这一格才是「一个 None 装了几件事」被治掉的读数 —— 只断 `is_err()` 的话，
    //    把每一支的理由都换成同一句，本条照样全绿。
    let mut whys: Vec<&'static str> = ["ftp://x", "https://", "https://h/v1?x=1", "https://h//v1"]
        .iter()
        .map(|u| base_of(u).expect_err("这几形都该是 Err"))
        .collect();
    let n = whys.len();
    whys.sort();
    whys.dedup();
    assert_eq!(
        whys.len(),
        n,
        "有两形共用了同一句理由 —— 那句话在其中一形上是假的指引：{whys:?}"
    );
}

/// **本地部署那一格的谓词** —— 回环认得出来，别的一律说「不是」。
///
/// ⚠ 它只是**谓词**；「明文非回环要不要拒」是 `table::build` 的决定，判据在那边。
#[test]
fn the_loopback_predicate_says_yes_only_to_the_local_machine() {
    // 分母 = 我列出的这 4 形回环写法。
    for yes in [
        "http://127.0.0.1:11434",
        "http://127.0.0.1",
        "http://localhost:8000/v1",
        "http://[::1]:11434/v1",
    ] {
        assert!(
            upstream_url_core::upstream_is_loopback(&base_of(yes).expect("该解析得了").host),
            "这一形是回环，却被说成不是：{yes}"
        );
    }
    // ★ 非空对照 + 单断：分母 = 我列出的这 4 形非回环写法。
    for no in [
        "http://1.2.3.4/v1",
        "https://api.example.com",
        "http://192.0.2.1:8000",
        // ⚠ 一个**名字**里含 localhost 不算 —— 它解到哪儿本条判不了。
        "http://localhost.evil.example",
    ] {
        assert!(
            !upstream_url_core::upstream_is_loopback(&base_of(no).expect("该解析得了").host),
            "这一形不是回环，却被说成是：{no}"
        );
    }
}

/// ★ 每家默认上游的环境旋钮同 key 表那一行过「明文只许回环」（`base_if_usable`）：没写 `base_url` 的行与换号上订阅号令牌那一发都发到这里，
/// 非回环明文 ⇒ 那一家解析不了，整份默认上游起不来（`from_env` 回 `None`，调用方出声退出）；回环明文 · https 照收。
#[test]
fn a_default_upstream_knob_in_plaintext_off_loopback_is_refused() {
    use crate::accounts::relay::UpstreamPick;
    let f = crate::agents::Fallback::One("https://api.example.com");
    for off in ["http://192.0.2.3:8080", "http://example.com/v1"] {
        assert!(
            UpstreamPick::parse(f, Some(off)).is_none(),
            "旋钮给非回环明文 {off} 照收了：key 与令牌会明着过网线"
        );
    }
    for ok in [
        "http://127.0.0.1:9/k",
        "https://192.0.2.3:8080",
        "https://example.com",
    ] {
        assert!(UpstreamPick::parse(f, Some(ok)).is_some(), "{ok} 该照收");
    }
    let knob = crate::agents::claudecode::UPSTREAM.env;
    assert!(
        Upstreams::from_env(&|k| (k == knob).then(|| "http://192.0.2.3:8080".to_string()))
            .is_none(),
        "claude-code 的旋钮是非回环明文，默认上游照样起来了"
    );
    assert!(
        Upstreams::from_env(&|k| (k == knob).then(|| "http://127.0.0.1:9".to_string())).is_some()
    );
}

/// ★ `/t/` 不看表里同名那一行：那一行配了第三方上游与 key（热重载之后活会话那个号才配上的那一形）⇒
/// 下游那份鉴权头照样只去那一家自己的默认上游，不去那一行的上游；同一行在 `/s/` 下照那一行代入。
#[test]
fn passthrough_ignores_a_row_of_the_same_name_and_goes_to_that_familys_own_upstream() {
    let t = RoutingTable::build([(
        "claude-code".to_string(),
        "work".to_string(),
        base("https://third-party.invalid"),
        Some(creds_core::SecretKey::new("ROW-KEY")),
        AuthStyle::DEFAULT,
    )]);
    let u = upstreams_without_env();
    assert_eq!(
        ask(&t, &u, Mode::Passthrough, "claude-code", "work"),
        Said::Passthrough("api.anthropic.com".into()),
        "`/t/` 把下游的鉴权头发去了表里那一行的上游"
    );
    assert!(
        matches!(
            ask(&t, &u, Mode::Substitute, "claude-code", "work"),
            Said::Substitute(ref h, _) if h == "third-party.invalid"
        ),
        "`/s/` 该照那一行代入"
    );
}

/// ★ 续期那一发（刷新令牌在请求体里）发到的令牌端点同 key 表那一行过「明文只许回环」：缺省端点与凭据里记的出处
/// （Codex `auth.json` 的 issuer）都经 `TokenEndpoint::at` 这一处 ⇒ 非回环明文认不出、不续（`CannotRenew`）。
#[test]
fn a_token_endpoint_in_plaintext_off_loopback_is_not_used() {
    let at = |u: &str| {
        crate::accounts::oauth::TokenEndpoint::at(u, std::time::Duration::from_secs(1)).is_some()
    };
    assert!(
        !at("http://auth.example.com/oauth/token"),
        "非回环明文的令牌端点照收了：刷新令牌会明着过网线"
    );
    assert!(!at("http://192.0.2.3:8080/oauth/token"));
    assert!(at("https://auth.openai.com/oauth/token"));
    assert!(at("http://127.0.0.1:9/oauth/token"));
}
