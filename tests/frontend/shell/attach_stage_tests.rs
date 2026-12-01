//! `attach_stage.rs` 的判据 —— 壳只把那一份字节放进本机暂存区、回那条路径（分块 · 问那台都是本机后端的事）；
//! 没成说是哪一步、为什么（壳命令那一形 `Failed` 的那一句与原话），不说笼统的「程序出错」。
//!
//! | 判据 | 钉的那一形 |
//! |---|---|
//! | [`the_bytes_land_in_the_staging_area_under_a_key_named_part`] | 落在暂存区里、名字是 `<键>.part`、字节原样、只给本人；暂存区不在就建 |
//! | [`a_key_already_there_is_not_overwritten`] | 同一个键再写 ⇒ 拒，已在的那一份原样 |
//! | [`raw_bytes_in_the_request_body_land_byte_for_byte`] | 请求体是原样字节 ⇒ 回暂存区里那一份，0..255 都原样 |
//! | [`a_body_that_is_not_raw_bytes_says_the_bytes_did_not_arrive_as_bytes`] | 请求体是 JSON（IPC 退到 postMessage 那一形）⇒ 文案表 `rsAttachStage.stage.notBytes` 那一句，不写盘 |
//! | [`a_staging_area_that_cannot_be_made_says_which_path_and_why`] | 暂存区建不起来 ⇒「写入失败 · <路径> · <原因>」，系统原话进详情 |
//! | [`no_home_says_so`] | 找不到家目录 ⇒ 那一句，不写盘 |

use super::{put_into, stage};
use copy_core::copy_text;
use tauri::ipc::InvokeBody;

fn staging(tag: &str) -> std::path::PathBuf {
    let at = test_home::sandbox_root()
        .join(format!("attach-stage-{tag}"))
        .join(".cc-monitor")
        .join("staging");
    let _ = std::fs::remove_dir_all(&at);
    at
}

#[test]
fn the_bytes_land_in_the_staging_area_under_a_key_named_part() {
    let dir = staging("land");
    let key = "ab".repeat(16);
    let at = put_into(&dir, &key, b"hello").expect("写得进");
    assert_eq!(at.parent(), Some(dir.as_path()), "落在暂存区里");
    assert_eq!(at.file_name().unwrap(), format!("{key}.part").as_str());
    assert_eq!(std::fs::read(&at).unwrap(), b"hello");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&at).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "只给本人");
    }
}

#[test]
fn a_key_already_there_is_not_overwritten() {
    let dir = staging("again");
    let key = "cd".repeat(16);
    put_into(&dir, &key, b"first").expect("头一次写得进");
    assert!(
        put_into(&dir, &key, b"second").is_err(),
        "同一个键再写 ⇒ 拒"
    );
    assert_eq!(
        std::fs::read(dir.join(format!("{key}.part"))).unwrap(),
        b"first"
    );
}

#[test]
fn raw_bytes_in_the_request_body_land_byte_for_byte() {
    let dir = staging("raw");
    let bytes: Vec<u8> = (0..=255u8).chain(0..=255u8).collect();
    let key = "ef".repeat(16);
    let at = stage(&InvokeBody::Raw(bytes.clone()), Some(dir.clone()), &key).expect("写得进");
    assert_eq!(at, dir.join(format!("{key}.part")));
    assert_eq!(std::fs::read(&at).unwrap(), bytes);
}

#[test]
fn a_body_that_is_not_raw_bytes_says_the_bytes_did_not_arrive_as_bytes() {
    let dir = staging("json");
    let key = "01".repeat(16);
    let body = InvokeBody::Json(serde_json::json!([1, 2, 3]));
    let s = stage(&body, Some(dir.clone()), &key).expect_err("JSON 那一形不收");
    assert_eq!(s.said, copy_text("rsAttachStage.stage.notBytes", &[]));
    assert!(!dir.exists(), "不写盘");
}

#[test]
fn a_staging_area_that_cannot_be_made_says_which_path_and_why() {
    let base = staging("blocked");
    // 暂存区的上一级是一份普通文件 ⇒ 暂存区建不起来。
    let parent = base.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(parent.parent().unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&parent);
    std::fs::write(&parent, b"not a dir").unwrap();
    let key = "23".repeat(16);
    let s = stage(&InvokeBody::Raw(b"x".to_vec()), Some(base.clone()), &key).expect_err("建不起来");
    let path = base.display().to_string();
    assert!(
        s.said.starts_with(&copy_text(
            "reason.fs.writeFailed",
            &[("path", &path), ("why", "")]
        )),
        "说写哪一份：{}",
        s.said
    );
    assert!(
        s.raw.as_deref().is_some_and(|r| !r.trim().is_empty()),
        "系统原话进详情"
    );
    std::fs::remove_file(&parent).unwrap();
}

#[test]
fn no_home_says_so() {
    let s = stage(&InvokeBody::Raw(b"x".to_vec()), None, &"45".repeat(16)).expect_err("没有家");
    assert_eq!(s.said, copy_text("rsConfig.write.noHome", &[]));
}
