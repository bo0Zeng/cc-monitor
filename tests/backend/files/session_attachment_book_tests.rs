//! 附件结局簿那一格：先写旁名 `.<键>.part` 再改名，半路没了读不到半份；清过期连旁名一起清。

use super::*;
use cmd_wire::files::{Sha256Expect, Sha256Hex};

const KEY: &str = "0123456789abcdef0123456789abcdef";

/// 一个会话工作目录（附件目录与结局簿已建）· 一份落好的附件 · 那一回的入参与回包。
fn rig(
    tag: &str,
) -> (
    PathBuf,
    PathBuf,
    SessionAttachmentCommitReq,
    SessionAttachmentCommitReply,
) {
    let cwd = test_home::scratch(tag).join("work");
    std::fs::create_dir_all(&cwd).unwrap();
    let root = ensure_root(&Face::issue(), &cwd).unwrap();
    let rel = format!("{DIR}/a1/a.txt");
    std::fs::create_dir_all(cwd.join(DIR).join("a1")).unwrap();
    std::fs::write(cwd.join(&rel), b"abc").unwrap();
    let sha = Sha256Hex(crate::files::write::content_sha256(b"abc"));
    let req = SessionAttachmentCommitReq {
        sid: cmd_wire::Sid::try_from("0b3f9a52-1111-4222-8333-444455556666".to_string()).unwrap(),
        key: KEY.into(),
        name: "a.txt".into(),
        bytes: 3,
        chunks: None,
        expect: Sha256Expect {
            sha256: sha.clone(),
        },
    };
    let reply = SessionAttachmentCommitReply {
        id: "a1".into(),
        name: "a.txt".into(),
        path: cwd.join(&rel).display().to_string(),
        rel,
        bytes: 3,
        sha256: sha,
        class: crate::common::file_class::class_of_name(b"a.txt", false),
    };
    (cwd, root, req, reply)
}

fn names(dir: &Path) -> Vec<String> {
    test_home::list(dir)
}

/// 记过的那一格读得回原样，结局簿里只有 `<键>` 那一份、不留旁名。
#[test]
fn a_recorded_key_reads_back_and_leaves_no_side_file() {
    let (cwd, root, req, reply) = rig("att-book-ok");
    record(&Face::issue(), &root, KEY, &reply);
    assert_eq!(recorded(&cwd, &req), Some(reply));
    assert_eq!(names(&root.join(KEYS)), [KEY]);
}

/// 上回半路留下了旁名 ⇒ 这一回照样记上，结局簿里只剩 `<键>` 那一份。
#[test]
fn a_leftover_side_file_does_not_block_the_next_record() {
    let (cwd, root, req, reply) = rig("att-book-again");
    std::fs::write(root.join(KEYS).join(part_name(KEY)), b"{\"half").unwrap();
    record(&Face::issue(), &root, KEY, &reply);
    assert_eq!(recorded(&cwd, &req), Some(reply));
    assert_eq!(names(&root.join(KEYS)), [KEY]);
}

/// 半路没了只剩旁名（`.<键>.part`）⇒ 读成没记过；清过期那一下连过期的旁名一起清。
#[test]
fn a_leftover_side_file_reads_as_unrecorded_and_is_swept_when_stale() {
    let (cwd, root, req, reply) = rig("att-book-part");
    let side = root.join(KEYS).join(part_name(KEY));
    std::fs::write(&side, &serde_json::to_vec(&reply).unwrap()[..10]).unwrap();
    assert_eq!(recorded(&cwd, &req), None);
    forget_stale_keys(
        &Face::issue(),
        &root,
        crate::common::time::now_secs() + STALE_SECS + 60,
    );
    assert!(!side.exists(), "过期的旁名没清掉");
}
