//! **信哪把主机钥匙，规矩只此一处**（读 · 记 · 忘）：一份 OpenSSH known_hosts 的文本，后端与手机同一份规矩。
//! 文件在哪、怎么锁、怎么落盘是宿主的事（[`crate::env::HostKeys`]）；这里只有纯函数。
//!
//! 一台机器一行（记过几种类型就几行）：主机名那一段写这台的**全部地址**（逗号相连，口不是 22 的写 `[地址]:口`），
//! 后面 `算法 base64`。主机名段里含这台任一地址的行都算这台的（终端里的 `ssh` 认同一份）；
//! 终端 `ssh` 写进来的散列行（`|1|盐|摘要`）照 OpenSSH 的读法认，记 · 忘都算它（两边对一行归哪台判得一样）。

use russh::keys::{HashAlg, PublicKey};

use crate::Endpoint;

/// OpenSSH 认的主机名写法：口 22 只写主机，别的口写 `[主机]:口`（IPv6 字面量的方括号先剥掉）。
pub fn host_pattern(host: &str, port: u16) -> String {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if port == 22 {
        bare.to_string()
    } else {
        format!("[{bare}]:{port}")
    }
}

/// 这台全部地址的主机名段（去重保序，逗号相连）。
pub fn names(addrs: &[Endpoint]) -> String {
    let mut out: Vec<String> = Vec::new();
    for a in addrs {
        let p = host_pattern(&a.host, a.port);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out.join(",")
}

/// 主机名段（逗号分开）里有这台任一地址：明文名照字面比，散列名照 [`hashed_hit`]。
fn names_hit(field: &str, addrs: &[Endpoint]) -> bool {
    field.split(',').any(|n| {
        if n.starts_with('|') {
            hashed_hit(n, addrs)
        } else {
            addrs.iter().any(|a| host_pattern(&a.host, a.port) == n)
        }
    })
}

/// 散列过的主机名（`|1|盐|摘要`，OpenSSH `HashKnownHosts` 写的那一形）点的是不是这台：
/// 盐当钥匙，对这台每个地址的主机名写法（[`host_pattern`]）算 HMAC-SHA1，对上一个就是。
/// 别的形（`|2|…`）· 盐或摘要读不出 ⇒ 不是。
fn hashed_hit(name: &str, addrs: &[Endpoint]) -> bool {
    use russh::keys::ssh_encoding::base64::{Base64, Encoding};
    let Some((salt, digest)) = name
        .strip_prefix("|1|")
        .and_then(|rest| rest.split_once('|'))
    else {
        return false;
    };
    let (mut salt_buf, mut digest_buf) = ([0u8; 64], [0u8; 64]);
    let (Ok(salt), Ok(digest)) = (
        Base64::decode(salt, &mut salt_buf),
        Base64::decode(digest, &mut digest_buf),
    ) else {
        return false;
    };
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, salt);
    addrs
        .iter()
        .any(|a| ring::hmac::verify(&key, host_pattern(&a.host, a.port).as_bytes(), digest).is_ok())
}

/// 这一行是这台的一把钥匙。注释 · 标记行（`@…`）不认。
fn is_of(line: &str, addrs: &[Endpoint]) -> bool {
    match line.split_whitespace().next() {
        Some(f) if !f.starts_with(['#', '@']) => names_hit(f, addrs),
        _ => false,
    }
}

/// 这台记过的钥匙（认不出的行丢掉）。
pub fn known(text: &str, addrs: &[Endpoint]) -> Vec<PublicKey> {
    text.lines()
        .filter(|l| is_of(l, addrs))
        .filter_map(|l| {
            let key: Vec<&str> = l.split_whitespace().skip(1).take(2).collect();
            PublicKey::from_openssh(&key.join(" ")).ok()
        })
        .collect()
}

/// 留下 `keep` 认的那几行（空行去掉）⇒ 新文本。
fn kept(text: &str, keep: impl Fn(&str) -> bool) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && keep(l))
        .collect()
}

fn joined(lines: &[&str]) -> String {
    if lines.is_empty() {
        String::new()
    } else {
        lines.join("\n") + "\n"
    }
}

/// 首见：这台一行都没有 ⇒ 追加一行（`key` = 算法 ＋ base64）；有行 ⇒ 不动（`None`）。
/// 记过的都在握手时严格比过了，走到这一步就是那一把，没有「换掉旧行」这件事。
pub fn remembered(text: &str, addrs: &[Endpoint], key: &str) -> Option<String> {
    if text.lines().any(|l| is_of(l, addrs)) {
        return None;
    }
    let line = format!("{} {key}", names(addrs));
    let mut lines = kept(text, |_| true);
    lines.push(&line);
    Some(joined(&lines))
}

/// 忘掉这台：删这台的所有行。没有可删的 ⇒ `None`。
pub fn forgotten(text: &str, addrs: &[Endpoint]) -> Option<String> {
    let lines = kept(text, |l| !is_of(l, addrs));
    (lines.len() != kept(text, |_| true).len()).then(|| joined(&lines))
}

/// 一把钥匙的指纹（`SHA256:…`）。
pub fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

#[cfg(test)]
#[path = "../../../tests/backend/ssh_dial_known_hosts_tests.rs"]
mod tests;
