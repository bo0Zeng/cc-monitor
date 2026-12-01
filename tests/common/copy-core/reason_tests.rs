//! 下层 IO 错 → 原因词：常见几种说人话（都在原因词闭集里），其余「原因不明」；原话不在这里（交给复制详情）。

use super::*;
use std::io::ErrorKind as K;

#[test]
fn each_common_io_kind_becomes_a_word_in_the_closed_set_and_the_rest_is_unknown() {
    let rules: serde_json::Value =
        serde_json::from_str(include_str!("../../../src/shared/copy/rules.json")).unwrap();
    let words: Vec<String> = rules["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "C-W8")
        .unwrap()["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap().to_string())
        .collect();
    let cases = [
        (K::PermissionDenied, "reason.io.denied"),
        (K::NotFound, "reason.io.notFound"),
        (K::StorageFull, "reason.io.full"),
        (K::QuotaExceeded, "reason.io.full"),
        (K::ResourceBusy, "reason.io.busy"),
        (K::AddrInUse, "reason.io.busy"),
        (K::AlreadyExists, "beFiles.batch.mintSpent"),
        (K::Unsupported, "machineState.word.unsupported"),
        (K::Other, "reason.io.unknown"),
        (K::Interrupted, "reason.io.unknown"),
    ];
    for (kind, key) in cases {
        let got = io_reason(kind);
        assert_eq!(got, crate::copy_text(key, &[]), "{kind:?}");
        assert!(words.contains(&got), "{kind:?} ⇒「{got}」不在原因词闭集里");
    }
}

#[test]
fn each_standard_sftp_status_becomes_a_word_in_the_closed_set_and_the_rest_is_unknown() {
    let rules: serde_json::Value =
        serde_json::from_str(include_str!("../../../src/shared/copy/rules.json")).unwrap();
    let words: Vec<String> = rules["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "C-W8")
        .unwrap()["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap().to_string())
        .collect();
    // SFTP v3 标准码：2 无此文件 · 3 无权限 · 4 通用失败 · 5 坏报文 · 6 无连接 · 7 连接断 · 8 不支持。
    let cases = [
        (2, "reason.io.notFound"),
        (3, "reason.io.denied"),
        (4, "reason.io.unknown"),
        (5, "reason.code.bug"),
        (6, "reason.link.lost"),
        (7, "reason.link.lost"),
        (8, "machineState.word.unsupported"),
        (99, "reason.io.unknown"),
    ];
    for (code, key) in cases {
        let got = sftp_status_reason(code);
        assert_eq!(got, crate::copy_text(key, &[]), "码 {code}");
        assert!(words.contains(&got), "码 {code} ⇒「{got}」不在原因词闭集里");
    }
}

#[test]
fn a_program_that_is_not_there_is_not_installed_and_other_spawn_errors_read_as_io() {
    let rules: serde_json::Value =
        serde_json::from_str(include_str!("../../../src/shared/copy/rules.json")).unwrap();
    let c_w8 = rules["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "C-W8")
        .unwrap();
    let words: Vec<&str> = c_w8["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect();
    let missing = spawn_reason(K::NotFound);
    assert_eq!(missing, crate::copy_text("reason.spawn.notInstalled", &[]));
    assert!(
        words.contains(&missing.as_str()),
        "「{missing}」不在原因词闭集里"
    );
    for kind in [K::PermissionDenied, K::Other] {
        assert_eq!(spawn_reason(kind), io_reason(kind), "{kind:?}");
    }
}

/// 系统说「不支持这一下」（EOPNOTSUPP / ENOTSUP，Linux 上同一个号 95）⇒「不支持」，不落「原因不明」；
/// 一组里没做成的那一项只带原话，照原话里的错号说同一个词。
#[cfg(any(target_os = "linux", target_os = "android"))]
#[test]
fn an_operation_the_system_does_not_support_reads_unsupported_not_unknown() {
    let want = crate::copy_text("machineState.word.unsupported", &[]);
    assert_eq!(
        io_reason(std::io::Error::from_raw_os_error(95).kind()),
        want
    );
    assert_eq!(
        code_reason("io_failed", Some("Operation not supported (os error 95)")),
        want
    );
}
