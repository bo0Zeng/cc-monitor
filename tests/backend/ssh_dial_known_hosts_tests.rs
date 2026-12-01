//! 信哪把主机钥匙的规矩（拨号核心 `known_hosts.rs`）：一台一行写全部地址 · 任一地址命中都算 · 首见才追加 · 忘掉删这台全部 · 散列行照 OpenSSH 认 · 待核的指纹。

use super::*;

fn ep(host: &str, port: u16) -> Endpoint {
    Endpoint {
        host: host.to_string(),
        port,
    }
}

fn key(seed: u8) -> String {
    let k = russh::keys::PrivateKey::from(
        russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&[seed; 32]),
    );
    let line = k.public_key().to_openssh().unwrap();
    line.split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn host_names_follow_openssh_and_one_line_names_every_address() {
    assert_eq!(host_pattern("pi.local", 22), "pi.local");
    assert_eq!(host_pattern("192.0.2.1", 2222), "[192.0.2.1]:2222");
    assert_eq!(host_pattern("[::1]", 2200), "[::1]:2200");
    let m = [ep("a", 22), ep("b", 2222), ep("a", 22)];
    assert_eq!(names(&m), "a,[b]:2222");
}

/// 首见追加一行写全部地址；之后用这台任一地址都读得回那一把；别的台不算；再记（哪怕换了一把）不动。
#[test]
fn first_seen_appends_once_and_any_address_reads_it_back() {
    let m = [ep("a", 22), ep("b", 2222)];
    let t = remembered("other ssh-rsa AAAA\n", &m, &key(1)).unwrap();
    assert_eq!(t, format!("other ssh-rsa AAAA\na,[b]:2222 {}\n", key(1)));
    for one in [ep("a", 22), ep("b", 2222)] {
        let got = known(&t, std::slice::from_ref(&one));
        assert_eq!(got.len(), 1, "{one:?}");
        assert_eq!(
            got[0].to_openssh().unwrap().split_whitespace().nth(1),
            key(1).split_whitespace().nth(1)
        );
    }
    assert!(known(&t, &[ep("b", 22)]).is_empty(), "口不同是另一台");
    assert!(known(&t, &[ep("c", 22)]).is_empty());
    assert_eq!(
        remembered(&t, &[ep("b", 2222)], &key(2)),
        None,
        "有行就不动"
    );
}

/// 忘掉删这台的全部行（几种类型几行都删），别的台留着；没有可删的 ⇒ 不写。
#[test]
fn forgetting_drops_every_line_of_that_machine_only() {
    let t = format!("a {}\n[a]:2 {}\nb {}\n", key(1), key(2), key(3));
    let m = [ep("a", 22), ep("a", 2)];
    assert_eq!(forgotten(&t, &m).unwrap(), format!("b {}\n", key(3)));
    assert_eq!(forgotten(&format!("b {}\n", key(3)), &m), None);
    assert_eq!(forgotten(&format!("a {}\n", key(1)), &m).unwrap(), "");
}

/// 注释 · 标记行不算这台的钥匙；`|` 开头却不是 `|1|盐|摘要` 那一形的也不算。
#[test]
fn comments_markers_and_malformed_hashes_are_not_keys() {
    let t = format!(
        "# a {k}\n@revoked a {k}\n|1|abc= {k}\n|2|x|y {k}\n",
        k = key(1)
    );
    assert!(known(&t, &[ep("a", 22)]).is_empty());
}

/// OpenSSH `ssh-keygen -H` 现写出来的两行（主机 `a` 与 `[b]:2222`，同一把 ed25519），原样抄进来：
/// 拿 OpenSSH 自己算的那一形钉住，不拿本 crate 的算法自证。
const HASHED_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDQsv2glYYT5ROe4g3nudvYifaM3UcKiuwBO2qnJ88Jp";
const HASHED_A: &str = "|1|y5sTsb+sNpnfp6XLm/eYeWRG8N4=|NvNvHHLbRTA3rXdkrx5nHMlQZiw=";
const HASHED_B2222: &str = "|1|WirzDc5SCKMIGfz13CHjB9k5R+M=|gMpiNGN+Z8kyVoKtPDnEsJ2zdw4=";

fn hashed_text() -> String {
    format!("{HASHED_A} {HASHED_KEY}\n{HASHED_B2222} {HASHED_KEY}\n")
}

fn body(k: &russh::keys::PublicKey) -> String {
    k.to_openssh()
        .unwrap()
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

/// 终端 `ssh` 在 `HashKnownHosts yes` 下写的散列行：这台任一地址都认得回那一把；口不同 · 别的名字不认。
#[test]
fn hashed_lines_read_back_for_that_machine_only() {
    let t = hashed_text();
    for one in [ep("a", 22), ep("b", 2222)] {
        let got = known(&t, std::slice::from_ref(&one));
        assert_eq!(got.len(), 1, "{one:?}");
        assert_eq!(body(&got[0]), HASHED_KEY);
    }
    assert_eq!(known(&t, &[ep("a", 22), ep("b", 2222)]).len(), 2);
    assert!(known(&t, &[ep("a", 2222)]).is_empty(), "口不同是另一台");
    assert!(known(&t, &[ep("b", 22)]).is_empty());
    assert!(known(&t, &[ep("c", 22)]).is_empty());
}

/// 盐读不出（不是 base64）· 摘要被改过一个字 · 缺摘要 ⇒ 不认。
#[test]
fn broken_salt_or_digest_is_not_this_machine() {
    let bad_salt = format!("|1|!!!!|NvNvHHLbRTA3rXdkrx5nHMlQZiw= {HASHED_KEY}\n");
    let bad_digest =
        format!("|1|y5sTsb+sNpnfp6XLm/eYeWRG8N4=|NvNvHHLbRTA3rXdkrx5nHMlQZiQ= {HASHED_KEY}\n");
    let no_digest = format!("|1|y5sTsb+sNpnfp6XLm/eYeWRG8N4= {HASHED_KEY}\n");
    for t in [bad_salt, bad_digest, no_digest] {
        assert!(known(&t, &[ep("a", 22)]).is_empty(), "{t}");
    }
}

/// 这台已有散列行 ⇒ 不再追加明文行（同终端认同一份库，不出两份说法）。
#[test]
fn hashed_line_counts_as_already_remembered() {
    assert_eq!(remembered(&hashed_text(), &[ep("a", 22)], &key(2)), None);
}

/// 忘掉这台连它的散列行一起删，别台的散列行 · 明文行留着。
#[test]
fn forgetting_drops_hashed_lines_of_that_machine_too() {
    let t = format!("{}c {}\n", hashed_text(), key(3));
    assert_eq!(
        forgotten(&t, &[ep("a", 22)]).unwrap(),
        format!("{HASHED_B2222} {HASHED_KEY}\nc {}\n", key(3))
    );
    assert_eq!(
        forgotten(&t, &[ep("a", 22), ep("b", 2222)]).unwrap(),
        format!("c {}\n", key(3))
    );
}
