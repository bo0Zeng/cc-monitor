//! `files/upload_chunks.rs` 的行为判据。
//! 要求：「不一致 ⇒ 这台的上传改走后端链路分块写（`files-stage-chunk` 那一族）」。
//! 块形拼成暂存件之后走的是与 SFTP 那条路**同一条**提交（整份摘要核 · 改名上位）；线上那一臂（`chunks` 参数）的接线判据住
//! `commit_tests::the_commit_face_assembles_chunks_when_asked`。

use super::*;
use crate::platform::fs::Face;

fn home(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("ccm-uc-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&p).ok();
    std::fs::create_dir_all(p.join(".cc-monitor")).expect("铺家");
    std::fs::create_dir_all(p.join("dst")).expect("铺目标");
    p
}

fn sha(b: &[u8]) -> String {
    crate::files::content_sha256(b)
}

fn stage(h: &Path, key: &str, parts: &[&[u8]]) {
    for (i, b) in parts.iter().enumerate() {
        crate::files::commit::stage_chunk(&Face::issue(), h, key, i as u64, b).expect("送块");
    }
}

/// ★ 块拼对 ⇒ 落进目标逐字节相等、块与暂存件都不剩；少一块 / 总长不符 ⇒ 目标一个字节不动、块也收掉。
#[test]
fn chunks_assemble_into_one_commit_and_a_bad_set_lands_nothing() {
    let h = home("ok");
    let key = "a".repeat(32);
    let body: Vec<u8> = (0u8..=255).cycle().take(3000).collect();
    stage(&h, &key, &[&body[..1000], &body[1000..2500], &body[2500..]]);
    assemble_part(&Face::issue(), &h, &key, 3, 3000).expect("拼块被拒");
    crate::files::commit::commit_upload(
        &Face::issue(),
        &h,
        &key,
        &h.join("dst"),
        "f.bin",
        false,
        &sha(&body),
    )
    .expect("拼好之后的提交被拒");
    assert_eq!(std::fs::read(h.join("dst/f.bin")).expect("目标"), body);
    let staging = h.join(crate::files::commit::STAGING_DIR);
    for n in [
        format!("{key}.part"),
        format!("{key}.0.chunk"),
        format!("{key}.2.chunk"),
    ] {
        assert!(
            std::fs::symlink_metadata(staging.join(&n)).is_err(),
            "{n} 还在"
        );
    }
    // 反：说 3 块只送了 2 块 ⇒ 拒，目标不在，块收掉。
    let key2 = "b".repeat(32);
    stage(&h, &key2, &[b"xx", b"yy"]);
    let e = assemble_part(&Face::issue(), &h, &key2, 3, 4).expect_err("少一块却拼成了");
    assert_eq!(e.code(), "io_failed", "{e:?}");
    assert!(
        std::fs::symlink_metadata(h.join("dst/g.bin")).is_err(),
        "目标被写了"
    );
    assert!(
        std::fs::symlink_metadata(staging.join(format!("{key2}.0.chunk"))).is_err(),
        "块没收"
    );
    assert!(
        std::fs::symlink_metadata(staging.join(format!("{key2}.part"))).is_err(),
        "半份暂存件留着"
    );
    std::fs::remove_dir_all(&h).ok();
}

/// ★ 边拼边删：每拷完一块那一块就不在了（暂存区不叠两份），下一块还在；拼时交出的摘要就是整份摘要。
#[test]
fn each_chunk_is_gone_once_copied_and_the_digest_comes_out_of_the_same_pass() {
    let h = home("drop");
    let key = "c".repeat(32);
    let body: Vec<u8> = (0u8..=250).cycle().take(4000).collect();
    stage(&h, &key, &[&body[..1000], &body[1000..3000], &body[3000..]]);
    let staging = h.join(crate::files::commit::STAGING_DIR);
    let mut seen = Vec::new();
    let got = assemble(&Face::issue(), &h, &key, 3, 4000, &mut |seq| {
        let at =
            |s: u64| std::fs::symlink_metadata(staging.join(format!("{key}.{s}.chunk"))).is_ok();
        seen.push((seq, at(seq), at(seq + 1)));
    })
    .expect("拼块被拒");
    assert_eq!(
        seen,
        [(0, false, true), (1, false, true), (2, false, false)],
        "拷完的那一块还在（暂存区叠了两份）"
    );
    assert_eq!(got, sha(&body));
    std::fs::remove_dir_all(&h).ok();
}

/// ★ 提交带着拼时的摘要就不再读暂存件：拼完之后暂存件被改了一个字节，照拼时摘要比照样落（比的是拼时那一份）。
/// 没有拼时摘要（SFTP 腿写进来的那一形）⇒ 读一遍算，改坏的回 `stale`、暂存件删掉、目标不动。
#[test]
fn a_commit_with_the_assembled_digest_does_not_read_the_staged_file_again() {
    let h = home("known");
    let key = "d".repeat(32);
    let body = b"hello chunked world".to_vec();
    stage(&h, &key, &[&body[..5], &body[5..]]);
    let known = assemble_part(&Face::issue(), &h, &key, 2, body.len() as u64)
        .expect("拼块被拒")
        .expect("这一趟拼的该交摘要");
    let part = h
        .join(crate::files::commit::STAGING_DIR)
        .join(format!("{key}.part"));
    let mut bent = std::fs::read(&part).unwrap();
    bent[0] ^= 1;
    std::fs::write(&part, &bent).unwrap();
    crate::files::commit::commit_upload_with(
        &Face::issue(),
        &h,
        &key,
        &h.join("dst"),
        "f.bin",
        false,
        &sha(&body),
        Some(&known),
    )
    .expect("带着拼时摘要的提交被拒（又读了一遍暂存件）");
    assert_eq!(std::fs::read(h.join("dst/f.bin")).unwrap(), bent);

    let sftp = "e".repeat(32);
    let part = h
        .join(crate::files::commit::STAGING_DIR)
        .join(format!("{sftp}.part"));
    std::fs::write(&part, &bent).unwrap();
    let e = crate::files::commit::commit_upload(
        &Face::issue(),
        &h,
        &sftp,
        &h.join("dst"),
        "g.bin",
        false,
        &sha(&body),
    )
    .expect_err("改坏的暂存件提交成了");
    assert_eq!(e.code(), "stale", "{e:?}");
    assert!(std::fs::symlink_metadata(&part).is_err(), "坏的暂存件留着");
    assert!(
        std::fs::symlink_metadata(h.join("dst/g.bin")).is_err(),
        "目标被写了"
    );
    std::fs::remove_dir_all(&h).ok();
}

/// ★ 拼到一半进程没了：半份 `.part` 在、块 0 已删 ⇒ 当「已拼好」不再拼（不交摘要），提交读一遍核出对不上 ⇒ `stale`、
/// 删掉它、目标不动；剩下的块一并收掉。
#[test]
fn a_half_assembled_part_is_caught_at_commit_and_dropped() {
    let h = home("half");
    let key = "f".repeat(32);
    let body = b"0123456789abcdef".to_vec();
    stage(&h, &key, &[&body[..4], &body[4..9], &body[9..]]);
    let staging = h.join(crate::files::commit::STAGING_DIR);
    std::fs::write(staging.join(format!("{key}.part")), &body[..4]).unwrap();
    std::fs::remove_file(staging.join(format!("{key}.0.chunk"))).unwrap();
    let known =
        assemble_part(&Face::issue(), &h, &key, 3, body.len() as u64).expect("已拼好那一支被拒");
    assert_eq!(known, None, "没拼的那一趟不该交摘要");
    for s in [1, 2] {
        assert!(
            std::fs::symlink_metadata(staging.join(format!("{key}.{s}.chunk"))).is_err(),
            "剩下的块 {s} 没收"
        );
    }
    let e = crate::files::commit::commit_upload_with(
        &Face::issue(),
        &h,
        &key,
        &h.join("dst"),
        "h.bin",
        false,
        &sha(&body),
        known.as_deref(),
    )
    .expect_err("半份暂存件提交成了");
    assert_eq!(e.code(), "stale", "{e:?}");
    assert!(
        std::fs::symlink_metadata(staging.join(format!("{key}.part"))).is_err(),
        "半份暂存件留着"
    );
    assert!(
        std::fs::symlink_metadata(h.join("dst/h.bin")).is_err(),
        "目标被写了"
    );
    std::fs::remove_dir_all(&h).ok();
}
