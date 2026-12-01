//! 中转口钥匙的读盘那一半（`relay/key.rs`）：钥匙文件的住址 / 权限 / 跨重起不变 / 坏了就换 · 只由宿主调。
//!
//! 守的要求：`INVARIANTS §48.1a`（中转口的钥匙）。进门三问那一半的纯判据住中转那一份（`door_tests.rs`）；
//! 走真 socket 的那一半（403/421 与 404 真可分 · 对的钥匙真转发 · 钥匙不出现在日志 / tee / argv / env / 上游）住 `server_tests.rs` 的 `rk1_*` 那几条。

use super::*;
// 判据用的那一把与夹具家目录（本包与上层的判据共用）住 `test_support`。
use crate::relay::test_support::{seed_test_home, test_key, TEST_KEY};

/// 只许直通那一把是派生的：同一把根钥匙恒得同一把 · 形状合法 · 不等于根钥匙 · 换一把根钥匙就换一把；
/// 插地址（`keyed_with_key_on_disk`）用的就是它，盘上没有第二份文件。
#[test]
fn the_pass_key_is_derived_from_the_root_and_never_stored() {
    let a = test_key();
    let p1 = pass_of(&a);
    assert_eq!(plain(&p1), plain(&pass_of(&a)), "同一把根钥匙派生出两把");
    assert!(relay_route_core::key_shape_ok(plain(&p1)));
    assert_ne!(plain(&p1), plain(&a), "派生出来的就是根钥匙本身");
    let b = key_from_text(&"b".repeat(64)).unwrap();
    assert_ne!(plain(&pass_of(&b)), plain(&p1), "换了根钥匙，派生的却没变");
    let home = std::env::temp_dir().join(format!("ccm-pass-derive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    seed_test_home(&home);
    let url = "http://127.0.0.1:8788/t/codex/_";
    assert_eq!(
        keyed_with_key_on_disk(&home, url).as_deref(),
        Some(format!("http://127.0.0.1:8788/{}/t/codex/_", plain(&p1)).as_str())
    );
    assert_eq!(pass_key_on_disk(&home).as_deref(), Some(plain(&p1)));
    assert!(
        home.join(relay_route_core::KEY_FILE_REL).is_file(),
        "根钥匙不在盘上"
    );
    assert!(
        !home.join(".cc-monitor").join("relay-pass-key").exists(),
        "只许直通那一把落了盘"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// ⑤ 钥匙文件：第一次铸（64 位小写十六进制 · `0600`）→ 第二次读回**同一把**（跨重起不变）；
///    坏文件（空 / 短 / 非十六进制 / 大写）⇒ 换一把新的、形状合法。
#[test]
fn the_key_file_is_minted_once_private_and_read_back_across_restarts() {
    let home = std::env::temp_dir().join(format!(
        "ccm-rk1-door-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&home).expect("建夹具家目录");
    // 写句柄的家目录那一根就是这个夹具家目录：钥匙落在它底下的 `.cc-monitor/relay-key`。
    let own = crate::platform::fs::Own::issue_at(&home);
    let p = home.join(".cc-monitor").join("relay-key");
    assert!(!p.exists(), "夹具家目录一开始不该有钥匙");

    let (first, verdict) = ensure_key(&own).expect("第一次铸");
    assert_eq!(
        verdict,
        creds_core::perm::Verdict::OwnerOnly,
        "铸出来的那一份只给本人"
    );
    let on_disk = std::fs::read_to_string(&p).expect("读回");
    assert_eq!(on_disk, plain(&first), "盘上就是那一把");
    assert!(
        relay_route_core::key_shape_ok(plain(&first)),
        "形状：{}",
        first.len()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&p).expect("stat").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "钥匙文件必须只给本人");
    }
    let (again, _) = ensure_key(&own).expect("第二次");
    assert_eq!(
        plain(&again),
        plain(&first),
        "重起中转必须读回同一把（端口固定 ⇒ 活会话靠它）"
    );

    for junk in [
        "",
        "abc",
        &"z".repeat(64),
        &plain(&first).to_ascii_uppercase(),
    ] {
        std::fs::write(&p, junk).expect("写坏文件");
        let (fresh, _) = ensure_key(&own).expect("坏文件 ⇒ 换一把");
        assert!(
            relay_route_core::key_shape_ok(plain(&fresh)),
            "换出来的形状要对"
        );
        assert_ne!(plain(&fresh), junk, "坏的那一份不许被认下");
        assert_eq!(std::fs::read_to_string(&p).expect("读回"), plain(&fresh));
    }
    // 两次铸出来的不是同一把（随机数真在转）。
    std::fs::write(&p, "").expect("清空");
    let (a, _) = ensure_key(&own).expect("a");
    std::fs::write(&p, "").expect("清空");
    let (b, _) = ensure_key(&own).expect("b");
    assert!(!a.same_secret(&b), "两次铸出同一把 —— 随机源是死的");
    // 临时文件都挪走了（本进程那一个临时名不在盘上）。
    let tmp = p
        .parent()
        .expect("父")
        .join(format!("relay-key.{}.tmp", std::process::id()));
    assert!(!tmp.exists(), "临时文件留在盘上了：{}", tmp.display());
    let _ = std::fs::remove_dir_all(&home);
}

/// §15：钥匙文件与凭据文件同一套判法 —— 宽了照实说（随钥匙交回 ＋ 中转起来时印的那几行），不拒、不自己改权限。
#[cfg(unix)]
#[test]
fn a_too_wide_key_file_is_reported_not_refused_nor_fixed() {
    use std::os::unix::fs::PermissionsExt;
    let home = std::env::temp_dir().join(format!("ccm-rk-perm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("建夹具家目录");
    let own = crate::platform::fs::Own::issue_at(&home);
    let (first, _) = ensure_key(&own).expect("铸");
    let p = home.join(".cc-monitor").join("relay-key");
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).expect("放宽");
    let (again, verdict) = ensure_key(&own).expect("宽了也照样交钥匙");
    assert!(again.same_secret(&first), "宽了不换钥匙");
    let mode = std::fs::metadata(&p).expect("stat").permissions().mode() & 0o777;
    assert_eq!(mode, 0o644, "不自己改权限");
    let creds_core::perm::Verdict::TooWide { how, fix } = &verdict else {
        panic!("0644 该判过宽：{verdict:?}")
    };
    let mut out = Vec::new();
    assert_eq!(
        crate::relay::listen::announce_key_perm(&verdict, &mut out),
        2
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        format!("[relay] key file permissions too wide: {how}\n[relay] how to fix: {fix}\n")
    );
    let mut out = Vec::new();
    assert_eq!(
        crate::relay::listen::announce_key_perm(&creds_core::perm::Verdict::OwnerOnly, &mut out),
        0
    );
    assert!(out.is_empty());
    let _ = std::fs::remove_dir_all(&home);
}

/// 家目录解析不出来（写句柄没有家目录那一根）⇒ 拒（上层据此**拒绝起**，不猜一个路径去写）、盘上一个字节不落。
#[test]
fn no_home_means_no_key() {
    let data = std::env::temp_dir().join(format!("ccm-rk1-nohome-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("建夹具目录");
    assert!(ensure_key(&crate::platform::fs::Own::issue_data_at(&data)).is_err());
    assert!(
        !data.join(".cc-monitor").exists() && !data.join("relay-key").exists(),
        "没有家目录也落了东西"
    );
    let _ = std::fs::remove_dir_all(&data);
}

/// ⑦ 本模块铸的长度与共享 crate 认的钥匙形状对得上（异源：铸法是 `KEY_BYTES` 算出来的，形状闸是 crate 里写死的 64）。
#[test]
fn the_minted_key_length_matches_the_shared_key_shape() {
    assert_eq!(2 * KEY_BYTES, 64, "铸的长度与共享 crate 的形状闸不一致");
    assert!(
        relay_route_core::key_shape_ok(TEST_KEY),
        "夹具钥匙过不了共享的形状闸"
    );
}

/// 要求：读 / 铸钥匙文件那一半只由宿主调（`relay/listen.rs` 绑上口之后 `ensure_key`）；中转只收宿主交进来的 `Keys`。
///
/// 中转那一份是另一个 crate，够不着本模块（编译器挡着）。后端这一侧：`key` 是 `relay` 的**私有**子模块 ⇒
/// 只有 `relay/` 那几份够得着它；那几份的生产段里（`key.rs` 自己除外）读盘三件的 `(文件, 名字) → 次数` == 宿主那两处（两向）；
/// `mod key;` 仍是私有（人群的前提）。正控：往一份副本里塞一处 `key::read_key` 数得出。
#[test]
fn the_key_files_disk_half_is_called_only_by_the_host() {
    use std::collections::BTreeMap;
    const DISK_HALF: &[&str] = &["read_key", "ensure_key"];
    let words_in = |prod: &str| -> BTreeMap<&'static str, usize> {
        let ident = |c: char| c.is_alphanumeric() || c == '_';
        let mut out = BTreeMap::new();
        for w in DISK_HALF {
            let n = prod
                .match_indices(w)
                .filter(|(i, _)| {
                    !prod[..*i].chars().next_back().is_some_and(ident)
                        && !prod[i + w.len()..].chars().next().is_some_and(ident)
                })
                .count();
            if n > 0 {
                out.insert(*w, n);
            }
        }
        out
    };
    let repo = guard_core::addr::repo_root();
    let mut got = BTreeMap::new();
    for (p, src) in
        guard_core::scan_tree_excluding(&guard_core::addr::relay_host_root(), &["rs"], &[])
    {
        let mut norm = PathBuf::new();
        for c in p.components() {
            match c {
                std::path::Component::ParentDir => {
                    norm.pop();
                }
                std::path::Component::CurDir => {}
                other => norm.push(other),
            }
        }
        let rel = norm
            .strip_prefix(&repo)
            .unwrap_or(&norm)
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "src/backend/relay/key.rs" {
            continue;
        }
        for (w, n) in words_in(&guard_core::addr::production_side_of(&p, &src)) {
            got.insert((rel.clone(), w), n);
        }
    }
    let want = BTreeMap::from([(("src/backend/relay/listen.rs".to_string(), "ensure_key"), 1)]);
    assert_eq!(
        got, want,
        "钥匙读盘那一半（读 · 铸）只许宿主 `listen.rs` 绑上口之后调；中转只收宿主交进来的 `Keys`"
    );
    let mod_rs = std::fs::read_to_string(guard_core::addr::relay_host_root().join("mod.rs"))
        .expect("读 relay/mod.rs");
    guard_core::pin_line(&guard_core::production_code(&mod_rs), "mod key;")
        .unwrap_or_else(|e| panic!("`key` 不再是 relay 的私有子模块 ⇒ 本条的人群前提不成立：{e}"));
    let planted = "fn f(p: &std::path::Path) {\n    let _ = super::key::read_key(p);\n}\n";
    assert_eq!(words_in(planted), BTreeMap::from([("read_key", 1)]));
}

/// 钥匙文件的住址照家目录自己的写法拼：Windows 形的家拼出来全是 `\`（需手动浮层里照这一份显示）。
#[test]
fn the_key_file_path_uses_the_home_directorys_own_separator() {
    let win = key_path(std::path::Path::new(r"C:\Users\user"));
    assert_eq!(
        win.to_string_lossy(),
        r"C:\Users\user\.cc-monitor\relay-key"
    );
    let unix = key_path(std::path::Path::new("/home/user"));
    assert_eq!(
        unix,
        std::path::Path::new("/home/user/.cc-monitor/relay-key")
    );
}

/// 路由钥匙：`/s/` 地址插的是那一条路由从根钥匙派生的那一把（不是根钥匙、不落盘），门上只给它开那一条 `/s/` 路由；
/// 别的号 · `/t/` 拿它都进不去。
#[test]
fn a_substitute_url_carries_its_own_route_key_and_the_door_opens_only_that_route() {
    let home = std::env::temp_dir().join(format!("ccm-route-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    seed_test_home(&home);
    let url = "http://127.0.0.1:8788/s/codex/acct-c";
    let keyed = keyed_with_key_on_disk(&home, url).expect("插得上");
    let seg = keyed
        .strip_prefix("http://127.0.0.1:8788/")
        .and_then(|r| r.split('/').next())
        .expect("钥匙段")
        .to_string();
    assert_ne!(seg, TEST_KEY, "`/s/` 地址里插的是根钥匙");
    assert!(relay_route_core::key_shape_ok(&seg));
    assert_eq!(
        route_key_on_disk(&home, url).as_deref(),
        Some(seg.as_str()),
        "shell 那一行与 exec 插的不是同一把"
    );
    let check = route_check(test_key());
    assert!(
        check(&seg, "/s/codex/acct-c/v1/responses"),
        "那一条路由不认它"
    );
    assert!(!check(&seg, "/s/codex/acct-d/v1/responses"), "别的号也认它");
    assert!(!check(&seg, "/t/codex/acct-c/v1/responses"), "`/t/` 也认它");
    assert!(
        !check(TEST_KEY, "/s/codex/acct-c/v1/responses"),
        "根钥匙当路由钥匙认了"
    );
    let _ = std::fs::remove_dir_all(&home);
}
