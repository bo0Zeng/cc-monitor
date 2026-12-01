//! 要求：公钥推送进本机后端（`pubkey-push`），写 `authorized_keys` 只经那台后端（不在就没成）。
//! 判校验 · 规划 · 只问那台 · 被写那台经文件管理面落地。
use super::*;
use crate::control::sessions::launch::aliases::test_support::HomeDoor;
use serde_json::{json, Value};
use std::sync::Mutex;

// 线上那一份入参经 typed 那一处收（同分派），再交本体；回包写成线上那一份（判据照线上形比）。
async fn answer_push(
    args: &Value,
    reach: &dyn Reach,
    read_pub: &(dyn Fn(&str) -> Result<String, crate::common::said::Said> + Send + Sync),
) -> Result<Value, crate::common::said::Said> {
    let req: PubkeyPushReq = crate::wire::typed::take(args).map_err(|f| f.coded("bad_args"))?;
    super::answer_push(&req, reach, read_pub)
        .await
        .map(|r| serde_json::to_value(r).unwrap())
}

fn answer_add(d: &dyn Door, args: &Value) -> Result<Value, crate::common::said::Said> {
    let req: KeyAddReq = crate::wire::typed::take(args).map_err(|f| f.coded("bad_args"))?;
    super::answer_add(d, &req).map(|r| serde_json::to_value(r).unwrap())
}

/// 替身那一条路：记下问了哪台、交了什么；那台答什么由判据定。
struct FakeReach {
    /// 那台答的结局，或问它没问成的那一码那一句。
    answer: Result<PushOutcome, (&'static str, &'static str)>,
    added: Mutex<Vec<(String, String)>>,
}

impl FakeReach {
    /// 那台后端在，答 `outcome`。
    fn answering(outcome: PushOutcome) -> FakeReach {
        FakeReach {
            answer: Ok(outcome),
            added: Mutex::new(Vec::new()),
        }
    }

    /// 那台后端不在：问它就回问不到那一句（码 `unreachable`，同 `remote_ask` 查无那一台）。
    fn unanswered() -> FakeReach {
        FakeReach::failing("unreachable", NOT_THERE)
    }

    /// 问它没问成：下层交上来的是 `code` 那一码、`said` 那一句。
    fn failing(code: &'static str, said: &'static str) -> FakeReach {
        FakeReach {
            answer: Err((code, said)),
            added: Mutex::new(Vec::new()),
        }
    }
}

const NOT_THERE: &str = "那台后端不在";

impl Reach for FakeReach {
    fn ask_add<'a>(
        &'a self,
        machine: &'a str,
        key: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<PushOutcome, crate::common::said::Said>>
                + Send
                + 'a,
        >,
    > {
        self.added
            .lock()
            .unwrap()
            .push((machine.to_string(), key.to_string()));
        let answer = self.answer.map_err(|(code, s)| match code {
            // 空码 ＝ 下层那一份不带码（回包不是 JSON 那一类）。
            "" => crate::common::said::Said::from(s.to_string()),
            _ => crate::common::said::Said::new(code, s.to_string()),
        });
        Box::pin(async move { answer })
    }
}

// 钥匙都是真解得开的公钥（为判据生成的一次性钥匙，私钥没留；DSA · sk 两把是 `ssh-key` 判据里的公开样例公钥）。
const KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICHqidHmce+wAnuw7D3Ycwda4guxwCobentLc4agyEvZ t@ed25519";
/// [`KEY`] 的主体。
const KEY_BODY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAICHqidHmce+wAnuw7D3Ycwda4guxwCobentLc4agyEvZ";
/// 另一把 ed25519。
const KEY_OTHER: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAID/mhlLtZUECqbC0QLGiyEWVNoejRHuOGHXoVthIIN3o t@e2";
const KEY_ECDSA: &str = "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBNHvXxMTnUlzumISyizetK8QQ0cIGNNUNZQ2QwECicVi+J4pNpwRW427MsinmJ+kUo4YP2DeJiEG4Thj/fRDcHk= t@ecdsa";
const KEY_RSA: &str = "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAAAgQDB0m5dABch6V9IaMWuveL5T7e7YdqVQRSTVNsl4dQdEEKBkdZHfA0OnMFbZF4R4NSY2XIp8DUim75CzU8dgZmztrUkFNkZeSH0ajLVHpR/lDiAjLrJvhkXaTQIV/gimNQlM2G2Y1In1CGAxp1OEcn5YYTfajaJZIOcD9EwgzG5IQ== t@rsa";
const KEY_SK_ED25519: &str = "sk-ssh-ed25519@openssh.com AAAAGnNrLXNzaC1lZDI1NTE5QG9wZW5zc2guY29tAAAAICFo/k5LU8863u66YC9eUO2170QduohPURkQnbLa/dczAAAABHNzaDo= t@sk";
const KEY_SK_ECDSA: &str = "sk-ecdsa-sha2-nistp256@openssh.com AAAAInNrLWVjZHNhLXNoYTItbmlzdHAyNTZAb3BlbnNzaC5jb20AAAAIbmlzdHAyNTYAAABBBIELQJ2DgvaX1yQlKFokfWM2suuaCFI2qp0eJodHyg6O4ifxc3XpRKd1OS8dNYQtE/YjdXSrA+AOnMF5ns2Nkx4AAAAEc3NoOg== t@sk";
/// 已弃用的 DSA：解得开，也不收。
const KEY_DSS: &str = "ssh-dss AAAAB3NzaC1kc3MAAACBANw9iSUO2UYhFMssjUgW46URqv8bBrDgHeF8HLBOWBvKuXF2Rx2J/XyhgX48SOLMuv0hcPaejlyLarabnF9F2V4dkpPpZSJ+7luHmxEjNxwhsdtg8UteXAWkeCzrQ6MvRJZHcDBjYh56KGvslbFnJsGLXlI4PQCyl6awNImwYGilAAAAFQCJGBU3hZf+QtP9Jh/nbfNlhFu7hwAAAIBHObOQioQVRm3HsVb7mOy3FVKhcLoLO3qoG9gTkd4KeuehtFAC3+rckiX7xSCnE/5BBKdL7VP9WRXac2Nlr9Pwl3e7zPut96wrCHt/TZX6vkfXKkbpUIj5zSqfvyNrWKaYJkfzwAQwrXNS1Hol676Ud/DDEn2oatdEhkS3beWHXAAAAIBgQqaz/YYTRMshzMzYcZ4lqgvgmA55y6v0h39e8HH2A5dwNS6sPUw2jyna+le0dceNRJifFld1J+WYM0vmquSr11DDavgEidOSaXwfMvPPPJqLmbzdtT16N+Gij9U9STQTHPQcQ3xnNNHgQAStzZJbhLOVbDDDo5BO7LMUALDfSA== t@dss";
/// [`KEY`] 的证书（一次性 CA 签的）：证书不收。
const KEY_CERT: &str = "ssh-ed25519-cert-v01@openssh.com AAAAIHNzaC1lZDI1NTE5LWNlcnQtdjAxQG9wZW5zc2guY29tAAAAIEj4bTeFie8hv81fsPm1NxM+Jz3uAYEKWt4RWFpIqqDgAAAAICHqidHmce+wAnuw7D3Ycwda4guxwCobentLc4agyEvZAAAAAAAAAAAAAAABAAAAAXgAAAAAAAAAAAAAAAD//////////wAAAAAAAACCAAAAFXBlcm1pdC1YMTEtZm9yd2FyZGluZwAAAAAAAAAXcGVybWl0LWFnZW50LWZvcndhcmRpbmcAAAAAAAAAFnBlcm1pdC1wb3J0LWZvcndhcmRpbmcAAAAAAAAACnBlcm1pdC1wdHkAAAAAAAAADnBlcm1pdC11c2VyLXJjAAAAAAAAAAAAAAAzAAAAC3NzaC1lZDI1NTE5AAAAIDmz9qXKWcg54fXJ7f0VswHY/j/fDjjSXaRhUjdVeHwoAAAAUwAAAAtzc2gtZWQyNTUxOQAAAEBIzNLZnWPBH0U/6HuoZahvXIztxPjH/a07Siph+DR/xmApJV0eJHjjh8Q5lhEqSYtcqtNX1SkuZr3xNSOg5bMG t@cert";

/// 线上那一码：本体交上来的那一份经 `pubkey-push` 的码表投出去（同 [`PubkeyPush`] 的处理器）。
fn wire_code(err: crate::common::said::Said) -> Option<String> {
    use crate::wire::typed::Codes;
    crate::wire::typed::of_fail_with(PushErr::Failed)(err)
        .into_said()
        .code
}

fn args() -> Value {
    json!({
        "machine": { "host": "192.0.2.2", "label": "dev", "user": "u", "keyPath": "/k/id_ed25519" },
    })
}

/// ★★ **入口真的净化过公钥吗**（原 `the_push_entry_point_actually_sanitizes_the_key`，audit-0805）：喂一个空公钥 ⇒
/// 那台**问都不问**就被拒（净化第一条就是「公钥为空」）。净化没接上 ⇒ 它会带着空 key 往下走（替身记得到）。
#[tokio::test]
async fn the_push_entry_point_actually_sanitizes_the_key() {
    let r = FakeReach::answering(PushOutcome::Added);
    let err = answer_push(&args(), &r, &|_p| Ok(String::new()))
        .await
        .expect_err("空公钥竟然一路走通了 —— 净化没接上");
    assert!(
        err.said
            .contains(copy_core::copy_static!("rsPubkey.sanitizePublicKey.empty")),
        "拒绝了，但不是净化拒的：{err:?}"
    );
    assert!(
        r.added.lock().unwrap().is_empty(),
        "带着未净化的 key 越过了这一步"
    );
}

/// 🔴 **只问那台**：一律问它 `authorized-keys-add`（带净化过的 key、按那台的名字）；那台答了 ⇒ 那一句照它的结局写；
/// 问不到 ⇒ 那一句照问不到那一句、落到线上是 `offline`（那条命令没出本机）。读的 `.pub` 默认是私钥同名那一份。
/// 不再有往那台写 `authorized_keys` 的 shell 那一臂：问那台的那一条路（[`Reach`]）只有 `ask_add` 这一口（生产里是问那台后端的那一次子命令）。
#[tokio::test]
async fn it_only_ever_asks_that_backend_and_fails_when_it_is_not_there() {
    let read = |p: &str| {
        assert_eq!(p, "/k/id_ed25519.pub", "默认读的不是私钥同名那一份");
        Ok(format!("{KEY}\n"))
    };
    let up = FakeReach::answering(PushOutcome::Already);
    let v = answer_push(&args(), &up, &read).await.unwrap();
    assert_eq!(
        *up.added.lock().unwrap(),
        vec![("dev".to_string(), KEY.to_string())]
    );
    // 那一句后端写好（本来就有 · 带推的那一份），界面照摆；回包只这一格。
    assert_eq!(
        v,
        json!({ "said": copy_text(
            "machineCard.pushKey.already",
            &[("path", "/k/id_ed25519.pub")]
        ) })
    );

    // 那台后端不在（还没装 · 没接上）：照样只问它，问不到就是没成 —— 一次 exec 都不跑（「先装后端」）。
    let gone = FakeReach::unanswered();
    let err = answer_push(&args(), &gone, &read)
        .await
        .expect_err("那台后端不在，推公钥竟然成了");
    assert_eq!(
        *gone.added.lock().unwrap(),
        vec![("dev".to_string(), KEY.to_string())],
        "后端不在也只问那台"
    );
    assert_eq!(err.said, NOT_THERE);
    assert_eq!(
        wire_code(err).as_deref(),
        Some("offline"),
        "问不到那台（命令没出本机），线上不是 offline"
    );
}

/// 🔴 **码表是结局三态**：问那台没问成，那一码照「没发出 · 那台说了 · 不知道」交上线，那一句照下层写的那一句。
/// 发出去之后断了 · 回包解不出 ⇒ `unsure`，不许说成 `failed`（钥匙可能已经写进去了，人会误判那台的授权）。
#[tokio::test]
async fn a_failed_ask_keeps_the_three_states_on_the_wire() {
    let read = |_p: &str| Ok(format!("{KEY}\n"));
    let cases = [
        // 没发出：机器表里没有 · 通道没开起来 · 那台后端不认这条命令。
        ("unreachable", "offline"),
        ("resident_absent", "offline"),
        ("unknown_command", "offline"),
        // 拨号组不出（生产那一条路先组拨号，组不出就换成它）。
        ("offline", "offline"),
        // 发出去了、不知道（回包不是 JSON 的那一份不带码）。
        ("unsure", "unsure"),
        ("", "unsure"),
        ("backend_differs", "unsure"),
        // 那台说了：写盘没成 · 入参被拒（钥匙一定没写）· 不是公钥；跳板不对（一问都没发）照交。
        ("io_failed", "failed"),
        ("bad_args", "failed"),
        ("refused", "refused"),
        ("bad_jump", "bad_jump"),
    ];
    for (lower, wire) in cases {
        let r = FakeReach::failing(lower, "下层那一句");
        let err = answer_push(&args(), &r, &read)
            .await
            .expect_err("问那台没问成，竟然成了");
        assert_eq!(err.said, "下层那一句", "{lower}：那一句没照下层的交");
        assert_eq!(
            wire_code(err).as_deref(),
            Some(wire),
            "下层 `{lower}` 投到线上不是 `{wire}`"
        );
    }
}

/// 被写那台：经这台自己的文件管理面写 —— 落在 `<home>/.ssh/authorized_keys`（建父目录）、700 / 600；
/// 再加一次同一把 ⇒ `already`、一个字节不写（原 monitor 那一侧「经文件管理面落地」那一格，随实现搬来）。
#[cfg(unix)]
#[test]
fn the_key_lands_through_this_backends_file_face() {
    use std::os::unix::fs::PermissionsExt;
    let home = std::env::temp_dir().join(format!("mig3b-pubkey-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let d = HomeDoor(home.clone());
    let first = answer_add(&d, &json!({ "key": KEY })).expect("第一次");
    let before = std::fs::metadata(home.join(".ssh/authorized_keys"))
        .unwrap()
        .modified()
        .unwrap();
    let second = answer_add(&d, &json!({ "key": KEY })).expect("第二次");
    let after = std::fs::metadata(home.join(".ssh/authorized_keys"))
        .unwrap()
        .modified()
        .unwrap();
    let text = std::fs::read_to_string(home.join(".ssh/authorized_keys")).unwrap();
    let mode = |p: &str| {
        std::fs::metadata(home.join(p))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    let (dm, fm) = (mode(".ssh"), mode(".ssh/authorized_keys"));
    let _ = std::fs::remove_dir_all(&home);
    // 结局（本机后端配带路径那一句用）＋ 写好的那一句（不带路径，手机照摆）。
    assert_eq!(
        (first, second),
        (
            json!({ "outcome": "added", "said": copy_text("mobKeyPush.result.added", &[]) }),
            json!({ "outcome": "already", "said": copy_text("mobKeyPush.result.already", &[]) })
        )
    );
    assert_eq!(text, format!("{KEY}\n"));
    assert_eq!(
        (dm, fm),
        (0o700, 0o600),
        ".ssh 要 700、authorized_keys 要 600"
    );
    assert_eq!(before, after, "第二次是 already，一个字节都不该写");
    assert_eq!(
        answer_add(&d, &json!({ "key": "rm -rf /" }))
            .unwrap_err()
            .code
            .as_deref(),
        Some("refused"),
        "被写那台自己也净化"
    );
}

/// 被写那台已有管理员加了限制的这一把（选项段 · 注释不同 · CRLF）：再推一次 ⇒ `already`，文件一个字节不变，不追加没有限制的那一行。
#[cfg(unix)]
#[test]
fn a_restricted_copy_of_the_key_is_left_alone_on_disk() {
    let home = std::env::temp_dir().join(format!("ccm-pubkey-restricted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    let file = home.join(".ssh/authorized_keys");
    let before = format!(
        "{KEY_OTHER}\r\nrestrict,from=\"192.0.2.0/24\",command=\"/bin/backup --only\" ssh-ed25519 {KEY_BODY} set-by-admin\r\n"
    );
    std::fs::write(&file, &before).unwrap();
    let d = HomeDoor(home.clone());
    let got = answer_add(&d, &json!({ "key": KEY }));
    let after = std::fs::read_to_string(&file).unwrap();
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(
        got.expect("推同一把").get("outcome"),
        Some(&json!("already"))
    );
    assert_eq!(after, before, "已有带限制的这一把，文件却被改了");
}

/// 收的钥匙：ed25519 · ecdsa · rsa · 两种 sk；前后空行 · 空白照取那一行、去首尾空白。
#[test]
fn sanitize_accepts_valid_keys() {
    for k in [KEY, KEY_ECDSA, KEY_RSA, KEY_SK_ED25519, KEY_SK_ECDSA] {
        assert_eq!(
            sanitize_public_key(&format!("{k}\n")).as_deref(),
            Ok(k),
            "{k}"
        );
    }
    assert_eq!(
        sanitize_public_key(&format!("\n  {KEY}  \n\n")).as_deref(),
        Ok(KEY)
    );
    // 没有注释的那一形也收。
    let bare = format!("ssh-ed25519 {KEY_BODY}");
    assert_eq!(sanitize_public_key(&bare).as_deref(), Ok(bare.as_str()));
    // 格与格之间多几个空格：照收，并成一个（注释里的空格照留）。
    assert_eq!(
        sanitize_public_key(&format!("ssh-ed25519   {KEY_BODY}   me at  laptop")).as_deref(),
        Ok(format!("ssh-ed25519 {KEY_BODY} me at  laptop").as_str())
    );
}

#[test]
fn sanitize_rejects_bad_input() {
    use SanitizeKeyErr as E;
    let cases: [(&str, E); 9] = [
        ("", E::Empty),
        ("   \n  \n", E::Empty),
        // 双非空行 → 防第二行注入
        (&format!("{KEY}\n{KEY_OTHER}"), E::Multiline),
        // 控制字符（含 NUL）
        ("ssh-ed25519 AA\0AA x", E::ControlChars),
        // 未知类型（误选私钥 / 任意文本 / 注入尝试）
        ("rm -rf /", E::UnknownType),
        ("-----BEGIN OPENSSH PRIVATE KEY-----", E::UnknownType),
        // 缺主体
        ("ssh-ed25519", E::NoBody),
        // 主体含非法字符
        ("ssh-ed25519 !!! comment", E::BadBody),
        // 字符集对、长得像，却不是一把钥匙（截了一截）。
        ("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5 user@host", E::Unreadable),
    ];
    for (raw, want) in cases {
        assert_eq!(sanitize_public_key(raw), Err(want), "{raw:?}");
    }
}

/// 🔴 只收解得开、又在名单里的：已弃用的 DSA、证书（解得开也不收）、类型名跟主体里写的算法对不上的一律拒（08-S12）。
#[test]
fn sanitize_rejects_dss_certificates_and_mismatched_bodies() {
    use SanitizeKeyErr as E;
    assert_eq!(
        sanitize_public_key(KEY_DSS),
        Err(E::NotAccepted),
        "收了 DSA"
    );
    assert_eq!(
        sanitize_public_key(KEY_CERT),
        Err(E::NotAccepted),
        "收了证书"
    );
    for cert in [
        "ssh-rsa-cert-v01@openssh.com",
        "ecdsa-sha2-nistp256-cert-v01@openssh.com",
        "sk-ssh-ed25519-cert-v01@openssh.com",
    ] {
        // 证书一种都不收（主体不论），说的是「不收」。
        assert_eq!(
            sanitize_public_key(&format!("{cert} {KEY_BODY} x")),
            Err(E::NotAccepted),
            "{cert}"
        );
    }
    // ed25519 的主体挂上 ssh-rsa · ecdsa 的名字：对不上，不写进去。
    assert_eq!(
        sanitize_public_key(&format!("ssh-rsa {KEY_BODY} x")),
        Err(E::Unreadable)
    );
    assert_eq!(
        sanitize_public_key(&format!("ecdsa-sha2-nistp256 {KEY_BODY} x")),
        Err(E::Unreadable)
    );
}

/// 拒的那一句照实说：DSA 与证书说「不收 DSA 与证书」，主体解不开 · 与类型名不符说「公钥主体损坏或与类型名不符」，不借「认不出类型」·「含非法字符」那两句。
#[test]
fn each_refusal_says_its_own_sentence() {
    use SanitizeKeyErr as E;
    let says = |e: E, key: &str| assert_eq!(e.into_said(), copy_core::copy_text(key, &[]), "{e:?}");
    says(E::NotAccepted, "rsPubkey.sanitizePublicKey.notAccepted");
    says(E::Unreadable, "rsPubkey.sanitizePublicKey.unreadable");
    says(E::BadBody, "rsPubkey.sanitizePublicKey.badBody");
    says(E::UnknownType, "rsPubkey.sanitizePublicKey.unknownType");
}

/// 推一把 DSA 钥匙：拒的那一句是「不收 DSA 与证书」，不说成「无法识别的公钥类型」。
#[tokio::test]
async fn pushing_a_dsa_key_says_it_is_not_accepted() {
    let fake_reach = FakeReach::answering(PushOutcome::Added);
    let read = |_p: &str| Ok(format!("{KEY_DSS}\n"));
    let err = answer_push(&args(), &fake_reach, &read)
        .await
        .expect_err("收了 DSA");
    assert_eq!(err.code.as_deref(), Some("refused"));
    assert_eq!(
        err.said,
        copy_core::copy_text("rsPubkey.sanitizePublicKey.notAccepted", &[])
    );
}

/// 并进 `authorized_keys` 的纯规划：末行无换行先补一个 · 空文件 / 不在直接一行 · 同一把（整行相同）不重复。
#[test]
fn authorized_keys_plan_appends_one_whole_line() {
    let k = KEY;
    assert_eq!(
        plan_authorized_keys(None, k),
        (PushOutcome::Added, Some(format!("{k}\n")))
    );
    assert_eq!(
        plan_authorized_keys(Some(""), k),
        (PushOutcome::Added, Some(format!("{k}\n")))
    );
    assert_eq!(
        plan_authorized_keys(Some("ssh-rsa AAAA old"), k),
        (PushOutcome::Added, Some(format!("ssh-rsa AAAA old\n{k}\n"))),
        "末行没换行 ⇒ 先补一个，不许把两把钥匙粘成一行"
    );
    assert_eq!(
        plan_authorized_keys(Some(&format!("a\n{k}\n")), k),
        (PushOutcome::Already, None)
    );
}

/// 🔴 **同一把钥匙按「算法 ＋ 主体」认，不看整行**（08-I10）：那台已有这一把 ⇒ `already`、一个字节不写，
/// 带着管理员加的选项段（限制）的那一行也算 —— 再追加一行不带限制的，等于悄悄把限制放宽了。
/// 注释不同 · 多余空白 · 行尾 `\r` 也是同一把；注释掉的、主体差一个字的、另一把钥匙不算。
#[test]
fn the_same_key_is_found_whatever_surrounds_it() {
    let already = [
        // 选项段：单个词 · 带引号的值 · 引号里有空格和逗号 · 引号里有转义的引号。
        format!("restrict {KEY}\n"),
        format!("from=\"192.0.2.0/24\",no-pty ssh-ed25519 {KEY_BODY} admin-set\n"),
        format!("command=\"echo hi, there\",restrict ssh-ed25519 {KEY_BODY}\n"),
        format!("command=\"say \\\"a b\\\"\" ssh-ed25519 {KEY_BODY} c\n"),
        // `\\` 不是转义、`\"` 是（照 sshd）：引号到 `b"` 才闭合，这一行带着限制生效。
        format!("command=\"a\\\\\" b\" {KEY}\n"),
        // 注释不同 · 没有注释 · 多余空白 · 制表符 · CRLF。
        format!("ssh-ed25519 {KEY_BODY} someone-else@laptop\n"),
        format!("ssh-ed25519 {KEY_BODY}\n"),
        format!("   ssh-ed25519    {KEY_BODY}   t@ed25519   \n"),
        format!("ssh-ed25519\t{KEY_BODY}\tt\n"),
        format!("{KEY_OTHER}\r\n{KEY}\r\n"),
        // 夹在别的行 · 注释行 · 空行中间，末行没换行。
        format!("# admin\n\n{KEY_RSA}\nrestrict,from=\"192.0.2.0/24\" {KEY}"),
    ];
    for text in &already {
        assert_eq!(
            plan_authorized_keys(Some(text), KEY),
            (PushOutcome::Already, None),
            "已有这一把，却要再写：{text:?}"
        );
    }
    // 推来的那一行注释不同 · 没注释，也认得出那台已有的。
    assert_eq!(
        plan_authorized_keys(
            Some(&format!("{KEY}\n")),
            &format!("ssh-ed25519 {KEY_BODY}")
        )
        .0,
        PushOutcome::Already
    );

    // 不算已有 ⇒ 照常追加一整行。
    let mut near = KEY_BODY.to_string();
    let last = near.pop().unwrap();
    near.push(if last == 'Z' { 'Y' } else { 'Z' });
    let not_yet = [
        // 注释掉的那一行不生效。
        format!("# {KEY}\n"),
        format!("#restrict {KEY}\n"),
        // 只当签证书的 CA（拿它直接登录 sshd 不认）：选项名不分大小写。
        format!("cert-authority {KEY}\n"),
        format!("restrict,CERT-AUTHORITY,principals=\"a,b\" {KEY}\n"),
        // sshd 认不出钥匙的行：引号没闭合 · 只有选项 · 分隔是全角空格。
        format!("command=\"x {KEY}\n"),
        "restrict\n".to_string(),
        format!("restrict\u{3000}{KEY}\n"),
        // `\\"` 里后一截 `\"` 是转义的引号（`\\` 不是转义）：引号到行尾没闭合，这一行 sshd 不认。
        format!("command=\"a\\\\\" b {KEY}\n"),
        // 主体只差一个字：另一把。
        format!("ssh-ed25519 {near} t@ed25519\n"),
        // 主体是前缀 · 多了一截：另一把。
        format!("ssh-ed25519 {}\n", &KEY_BODY[..KEY_BODY.len() - 4]),
        format!("ssh-ed25519 {KEY_BODY}AAAA\n"),
        // 同一个主体挂在别的算法名下：不是这一把。
        format!("ssh-rsa {KEY_BODY} t\n"),
        // 另一把钥匙 · 选项段里引号里写着这一把（不是钥匙那一格）。
        format!("{KEY_OTHER}\n"),
        format!("command=\"echo ssh-ed25519 {KEY_BODY}\" {KEY_OTHER}\n"),
    ];
    for text in &not_yet {
        let sep = if text.ends_with('\n') { "" } else { "\n" };
        assert_eq!(
            plan_authorized_keys(Some(text), KEY),
            (PushOutcome::Added, Some(format!("{text}{sep}{KEY}\n"))),
            "不是同一把，却当成已有：{text:?}"
        );
    }
}

/// 应答键集 == 金样 `tests/__fixtures__/pubkey-push.golden.json`（界面 `decodePush` 读同一份）；请求那一格也按金样发得通。
#[tokio::test]
async fn the_push_reply_has_exactly_the_golden_keys() {
    let golden: Value = serde_json::from_str(include_str!(
        "../../../__fixtures__/pubkey-push.golden.json"
    ))
    .unwrap();
    let r = FakeReach::answering(PushOutcome::Added);
    let got = answer_push(&golden["request"], &r, &|_p| Ok(format!("{KEY}\n")))
        .await
        .unwrap();
    let keys = |v: &Value| -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    };
    assert_eq!(keys(&got), keys(&golden["product"]));
    assert_eq!(got, golden["product"]);
}

/// 推公钥「认不出的类型」拒绝体只说「认不出这份公钥的类型」与文件名，不回文件内容（哨兵串）。
#[tokio::test]
async fn push_public_key_unknown_type_omits_sentinel_content_and_reports_file() {
    let sentinel = "SENTINEL_SECRET_TOKEN_PUBKEY_98765";
    let fake_reach = FakeReach::answering(PushOutcome::Added);
    let read = |_p: &str| Ok(format!("{sentinel} foo@bar\n"));
    let err = answer_push(&args(), &fake_reach, &read)
        .await
        .expect_err("应拒绝未知公钥类型");
    assert_eq!(err.code.as_deref(), Some("refused"));
    assert!(
        !err.said.contains(sentinel),
        "拒绝体中泄露了文件内容哨兵串：{}",
        err.said
    );
    assert!(
        err.said.contains("/k/id_ed25519.pub"),
        "拒绝体未包含文件名：{}",
        err.said
    );
    assert!(
        copy_core::copy_matches_with(
            "rsPubkey.pushPublicKey.unknownType",
            &[("path", "/k/id_ed25519.pub")],
            &err.said,
        ),
        "拒绝体未按规范使用文案表：{}",
        err.said
    );
}

/// 私钥框里写的 `~/.ssh/…` 推公钥时读的那份 `.pub` 也按这台家目录展开再读；读不出来那一句里的路径照用户写的。
#[test]
fn the_pub_file_beside_a_tilde_key_path_is_read_under_the_home() {
    let home = std::env::temp_dir().join(format!("ccm-pub-tilde-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::write(home.join(".ssh").join("id_t.pub"), "ssh-ed25519 AAAA t\n").unwrap();
    assert_eq!(
        read_pub_file("~/.ssh/id_t.pub", Some(&home)).map_err(|e| e.said),
        Ok("ssh-ed25519 AAAA t\n".to_string())
    );
    let said = read_pub_file("~/.ssh/nope.pub", Some(&home))
        .unwrap_err()
        .said;
    assert!(
        said.contains("~/.ssh/nope.pub"),
        "报错句里的路径不是用户写的那一形：{said}"
    );
    let _ = std::fs::remove_dir_all(&home);
}
