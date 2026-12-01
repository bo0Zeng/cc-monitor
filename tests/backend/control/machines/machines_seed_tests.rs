//! 新加一台照用户 `~/.ssh/known_hosts` 记上钥匙（`answer_set_in` 写成之后那一步）：人在终端 `ssh` 里核过的那几把当作已确认，
//! 不再弹首见确认；库里已有这台的行一个字节不动；改已有的 · 忘掉之后再改都不补；吊销过的不收；库写不进去不连累机器表那一次。
//! 家目录都在临时目录里，用户那份 known_hosts 是假文件。
use super::*;
use serde_json::json;

fn scratch(tag: &str) -> PathBuf {
    let d = test_home::scratch(tag);
    std::fs::create_dir_all(d.join(".cc-monitor")).unwrap();
    std::fs::create_dir_all(d.join(".ssh")).unwrap();
    d
}

fn set(home: &Path, v: Value) -> Result<MachinesSet, MachinesSetErr> {
    let own = crate::wire::spec::EndOwn::for_tests(Own::issue_at(home));
    let edits: MachinesEdits = serde_json::from_value(json!({ "edits": v })).unwrap();
    answer_set_in(Some(home), &own, &edits)
}

fn insert(label: &str, host: &str) -> Value {
    json!({ "op": "insertin", "where": [{ "fields": ["label", "host"], "equals": label }],
            "value": { "label": label, "host": host, "user": "pi", "port": 22 } })
}

/// `(算法 base64, 指纹)`。
fn key(seed: u8) -> (String, String) {
    let k = russh::keys::PrivateKey::from(
        russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&[seed; 32]),
    );
    let l = k.public_key().to_openssh().unwrap();
    (
        l.split_whitespace().take(2).collect::<Vec<_>>().join(" "),
        ssh_dial::known_hosts::fingerprint(k.public_key()),
    )
}

fn user_kh(home: &Path, text: &str) {
    std::fs::write(home.join(".ssh/known_hosts"), text).unwrap();
}

fn ours(home: &Path) -> Option<String> {
    std::fs::read_to_string(home.join(".cc-monitor/known_hosts")).ok()
}

/// ★ 新加一台、用户那份有它（任一地址）的钥匙 ⇒ 库里照这台全部地址记上那几把，`hostKeys` 带出指纹；吊销过的那一把不记。
#[test]
fn a_new_machine_takes_the_keys_the_user_already_checked_in_ssh() {
    let home = scratch("seed-new");
    let (k1, f1) = key(1);
    let (k2, f2) = key(2);
    let (k3, _) = key(3);
    user_kh(
        &home,
        &format!("g.lan {k1}\n[192.0.2.5]:2222 {k2}\ng.lan {k3}\n@revoked * {k3}\nelse {k3}\n"),
    );
    let mut a = insert("gpu", "g.lan");
    a["value"]["addresses"] = json!(["192.0.2.5:2222"]);
    let done = set(&home, json!([a])).unwrap();
    assert_eq!(
        done.machines.host_keys.get("gpu"),
        Some(&vec![f1, f2]),
        "回包里没带出记上的指纹"
    );
    let lib = ours(&home).expect("库没建");
    assert_eq!(
        lib,
        format!("g.lan,[192.0.2.5]:2222 {k1}\ng.lan,[192.0.2.5]:2222 {k2}\n")
    );
    assert!(!lib.contains(&k3), "吊销过的那一把记进去了");
    let _ = std::fs::remove_dir_all(&home);
}

/// 库里原有这台的行 ⇒ 一个字节不动（不盖、不并）；用户那份没有这台 · 不在 ⇒ 库不建。
#[test]
fn existing_trust_is_never_touched_and_nothing_is_written_without_a_user_key() {
    let home = scratch("seed-keep");
    let (k1, _) = key(1);
    let (k9, _) = key(9);
    std::fs::write(
        home.join(".cc-monitor/known_hosts"),
        format!("g.lan {k9}\n"),
    )
    .unwrap();
    user_kh(&home, &format!("g.lan {k1}\n"));
    set(&home, json!([insert("gpu", "g.lan")])).unwrap();
    assert_eq!(
        ours(&home),
        Some(format!("g.lan {k9}\n")),
        "库里原有的那一行被动了"
    );
    let _ = std::fs::remove_dir_all(&home);

    let home = scratch("seed-none");
    user_kh(&home, &format!("other.lan {k1}\n"));
    set(&home, json!([insert("gpu", "g.lan")])).unwrap();
    std::fs::remove_file(home.join(".ssh/known_hosts")).unwrap();
    set(&home, json!([insert("pi", "pi.lan")])).unwrap();
    assert_eq!(ours(&home), None, "用户那份没有这台却建了库");
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ 只补这一次新加的：改一台已有的不补；先忘掉那台的钥匙、再改它也不补（忘掉是人要重新核）。
#[test]
fn editing_or_forgetting_an_existing_machine_never_reseeds() {
    let home = scratch("seed-edit");
    let (k1, _) = key(1);
    set(&home, json!([insert("gpu", "g.lan")])).unwrap();
    assert_eq!(ours(&home), None);
    user_kh(&home, &format!("g.lan {k1}\n"));
    let edit = json!([{ "op": "setin", "where": [{ "fields": ["label", "host"], "equals": "gpu" }],
                        "field": "user", "value": "root" }]);
    set(&home, edit.clone()).unwrap();
    assert_eq!(ours(&home), None, "改一台已有的也补了");
    // 忘掉：库里有那一把 ⇒ forget 删掉 ⇒ 再改 ⇒ 不补回来。
    std::fs::write(
        home.join(".cc-monitor/known_hosts"),
        format!("g.lan {k1}\n"),
    )
    .unwrap();
    let own = crate::wire::spec::EndOwn::for_tests(Own::issue_at(&home));
    answer_forget_in(
        Some(&home),
        &own,
        &HostKeysForgetReq {
            machine: cmd_wire::Machine::named("gpu".to_string()),
        },
    )
    .unwrap();
    let edit = json!([{ "op": "setin", "where": [{ "fields": ["label", "host"], "equals": "gpu" }],
                        "field": "user", "value": "pi" }]);
    set(&home, edit).unwrap();
    assert_eq!(ours(&home).as_deref(), Some(""), "忘掉之后再改又补回来了");
    let _ = std::fs::remove_dir_all(&home);
}

/// 库写不进去（那一格被一个目录占着）⇒ `machines-set` 照常成、机器表写上了、库里没有那几行。
#[test]
fn a_library_that_cannot_be_written_does_not_fail_the_table_write() {
    let home = scratch("seed-blocked");
    let (k1, _) = key(1);
    user_kh(&home, &format!("g.lan {k1}\n"));
    std::fs::create_dir_all(home.join(".cc-monitor/known_hosts")).unwrap();
    let done = set(&home, json!([insert("gpu", "g.lan")])).expect("库写不进去连累了机器表");
    assert_eq!(done.machines.hosts.len(), 1);
    assert_eq!(answer_read_in(Some(&home)).hosts.len(), 1, "机器表没写上");
    assert!(home.join(".cc-monitor/known_hosts").is_dir());
    let _ = std::fs::remove_dir_all(&home);
}
