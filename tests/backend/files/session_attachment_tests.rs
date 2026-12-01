//! `files/commit/session_attachment.rs` 的行为判据 —— 聊天附件的落 · 撤 · 清 · 开传前那一问。
//! 全部在本机临时目录上真跑（一个假的 `home` 带暂存区 ＋ 一个会话工作目录）。

use super::*;
use crate::common::staging::PART_SUFFIX;
use crate::files::commit::STAGING_DIR;
use crate::platform::fs::Face;
use cmd_wire::files::{Sha256Expect, Sha256Hex};

/// 假 home（带暂存区）＋ 会话工作目录。
fn rig(tag: &str) -> (PathBuf, PathBuf) {
    let base = test_home::scratch(tag);
    let home = base.join("home");
    let cwd = base.join("work");
    std::fs::create_dir_all(home.join(STAGING_DIR)).expect("建暂存区");
    std::fs::create_dir_all(&cwd).expect("建工作目录");
    (home, cwd)
}

const KEY: &str = "0123456789abcdef0123456789abcdef";
/// 2026-10-23 15:29:00 UTC。
const AT: i64 = 1_792_769_340;

fn sha(b: &[u8]) -> String {
    crate::files::write::content_sha256(b)
}

fn stage(home: &Path, key: &str, bytes: &[u8]) {
    std::fs::write(
        home.join(STAGING_DIR).join(format!("{key}{PART_SUFFIX}")),
        bytes,
    )
    .expect("摆暂存件");
}

fn req(name: &str, body: &[u8]) -> SessionAttachmentCommitReq {
    SessionAttachmentCommitReq {
        sid: cmd_wire::Sid::try_from("0b3f9a52-1111-4222-8333-444455556666".to_string())
            .expect("合形的 sid"),
        key: KEY.to_string(),
        name: name.to_string(),
        bytes: body.len() as u64,
        chunks: None,
        expect: Sha256Expect {
            sha256: Sha256Hex(sha(body)),
        },
    }
}

fn utc() -> crate::common::time::Tz {
    crate::common::time::Tz::default()
}

/// ★ 落一份：进 `.ccm-attach/<编号>/<原名>`，编号是那一刻的月日时分 ＋ 摘要前四位；`.gitignore` 只一行 `*`；回的路径 · 摘要 · 种类对得上。
#[test]
fn a_committed_attachment_lands_in_its_own_numbered_dir_with_the_ignore_file() {
    let (home, cwd) = rig("land");
    let body = b"\x89PNG fake bytes".to_vec();
    stage(&home, KEY, &body);
    let got = commit(
        &Face::issue(),
        &home,
        &cwd,
        req("login narrow.png", &body),
        AT,
        &utc(),
    )
    .expect("落成");
    let tail = &sha(&body)[..4];
    assert_eq!(got.id, format!("1023-1529-{tail}"));
    assert_eq!(
        got.rel,
        format!(".ccm-attach/1023-1529-{tail}/login narrow.png")
    );
    let landed = cwd.join(&got.rel);
    assert_eq!(std::fs::read(&landed).expect("读落点"), body);
    assert_eq!(PathBuf::from(&got.path), landed);
    assert_eq!(got.sha256.0, sha(&body));
    assert_eq!(got.bytes, body.len() as u64);
    assert_eq!(got.class, cmd_wire::files::FileClass::Image);
    assert_eq!(
        std::fs::read_to_string(cwd.join(".ccm-attach/.gitignore")).expect("读忽略规则"),
        "*\n"
    );
    assert!(
        !home
            .join(STAGING_DIR)
            .join(format!("{KEY}{PART_SUFFIX}"))
            .exists(),
        "暂存件被消耗"
    );
}

/// 同一分钟、同一份内容、两个暂存键再落一次 ⇒ 换尾巴，两份各一个目录、都在。
#[test]
fn the_same_file_twice_in_one_minute_gets_two_dirs() {
    let (home, cwd) = rig("twice");
    let body = b"same".to_vec();
    stage(&home, KEY, &body);
    let a = commit(&Face::issue(), &home, &cwd, req("a.txt", &body), AT, &utc()).expect("头一份");
    stage(&home, OTHER_KEY, &body);
    let again = SessionAttachmentCommitReq {
        key: OTHER_KEY.to_string(),
        ..req("a.txt", &body)
    };
    let b = commit(&Face::issue(), &home, &cwd, again, AT, &utc()).expect("第二份");
    assert_ne!(a.id, b.id);
    assert!(cwd.join(&a.rel).is_file() && cwd.join(&b.rel).is_file());
}

const OTHER_KEY: &str = "fedcba9876543210fedcba9876543210";

/// ★ 提交带键：头一回其实落好了、回执丢了，同一个暂存键再交一次（暂存件已被头一回用掉）⇒ 原样回头一回那份结局、不另建编号目录；
/// 换了钟（隔了一分钟才重交）也一样。
#[test]
fn committing_the_same_key_again_answers_the_first_landing() {
    let (home, cwd) = rig("again");
    let body = b"once".to_vec();
    stage(&home, KEY, &body);
    let first =
        commit(&Face::issue(), &home, &cwd, req("a.txt", &body), AT, &utc()).expect("头一回");
    let again = commit(
        &Face::issue(),
        &home,
        &cwd,
        req("a.txt", &body),
        AT + 60,
        &utc(),
    )
    .expect("同键再交");
    assert_eq!(again, first);
    // 隔一分钟另建的话，编号是 15:30 那一个（尾巴同摘要前四位）。
    let later = format!("1023-1530-{}", &sha(&body)[..4]);
    assert!(
        !cwd.join(".ccm-attach").join(&later).exists(),
        "同键再交另建了 {later}"
    );
    assert_eq!(std::fs::read(cwd.join(&first.rel)).expect("读落点"), body);
}

/// 结局簿只回还对得上的那一份：记着的那一份已撤掉 ⇒ 不回一个不在的路径（照新的一趟落）；同键不同内容（摘要不同）⇒ 不当重放。
#[test]
fn a_recorded_landing_is_replayed_only_while_it_still_matches() {
    let (home, cwd) = rig("again-gone");
    stage(&home, KEY, b"one");
    let first = commit(
        &Face::issue(),
        &home,
        &cwd,
        req("a.txt", b"one"),
        AT,
        &utc(),
    )
    .expect("头一回");
    assert!(drop_one(&Face::issue(), &cwd, &first.id).expect("撤"));
    stage(&home, KEY, b"one");
    let after_drop = commit(
        &Face::issue(),
        &home,
        &cwd,
        req("a.txt", b"one"),
        AT,
        &utc(),
    )
    .expect("撤过之后同键再交");
    assert!(cwd.join(&after_drop.rel).is_file(), "回了一个不在的路径");
    stage(&home, KEY, b"two");
    let other = commit(
        &Face::issue(),
        &home,
        &cwd,
        req("b.txt", b"two"),
        AT,
        &utc(),
    )
    .expect("同键不同内容");
    assert_ne!(other.id, after_drop.id);
    assert_eq!(std::fs::read(cwd.join(&other.rel)).expect("读落点"), b"two");
}

/// 结局簿跟编号目录一起清：过了七天的那几条在下一次落的时候删掉，结局簿那一格本身不当成用户的东西、也不算进附件目录的用量。
#[test]
fn the_sweep_also_forgets_week_old_keys() {
    let (home, cwd) = rig("keys-sweep");
    stage(&home, KEY, b"k");
    commit(&Face::issue(), &home, &cwd, req("k.txt", b"k"), AT, &utc()).expect("落成");
    let book = cwd.join(".ccm-attach/.keys");
    assert!(book.join(KEY).is_file(), "没记进结局簿");
    assert_eq!(dir_usage(&cwd), 1);
    let on_disk = std::fs::metadata(book.join(KEY))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    sweep(
        &Face::issue(),
        &cwd,
        on_disk + STALE_SECS + 1,
        "1023-1529-0000",
    );
    assert!(!book.join(KEY).exists(), "过了七天的那一条没清");
    assert!(book.is_dir());
}

/// 摘要对不上 ⇒ 不落、刚建的编号目录也删掉（附件目录里只剩那份 `.gitignore`）。
#[test]
fn a_corrupt_stage_leaves_no_numbered_dir_behind() {
    let (home, cwd) = rig("corrupt");
    stage(&home, KEY, b"actual");
    let err = commit(
        &Face::issue(),
        &home,
        &cwd,
        req("a.txt", b"expected"),
        AT,
        &utc(),
    )
    .expect_err("摘要不等该拒");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(err.code.clone()),
        "stale"
    );
    let tried = format!("1023-1529-{}", &sha(b"expected")[..4]);
    assert!(cwd.join(".ccm-attach/.gitignore").is_file());
    assert!(
        !cwd.join(".ccm-attach").join(&tried).exists(),
        "没落成，刚建的编号目录 {tried} 该删掉"
    );
}

/// 单份超上限 ⇒ 开传前那一问就拒，落的那一下也拒（`too_big`），盘上零新增。
#[test]
fn an_oversized_file_is_refused_before_and_at_commit() {
    let (home, cwd) = rig("big");
    let items = [AttachItem {
        name: "dataset.zip".into(),
        bytes: MAX_ONE_BYTES.bytes + 1,
        dir: false,
    }];
    let v = check(&cwd, &items);
    assert_eq!(v[0].why, Some(AttachRefused::TooBig));
    assert!(v[0].said.is_some());
    let mut r = req("dataset.zip", b"x");
    r.bytes = MAX_ONE_BYTES.bytes + 1;
    let err = commit(&Face::issue(), &home, &cwd, r, AT, &utc()).expect_err("该拒");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(err.code.clone()),
        "too_big"
    );
    assert!(!cwd.join(".ccm-attach").exists());
}

/// 开传前那一问：目录 ⇒ `is_dir`；第 11 份 ⇒ `too_many`；合计过 100 MB 的那一份 ⇒ `too_much`；不收的不占份数与总量。
#[test]
fn the_check_answers_each_item_in_order_against_the_message_limits() {
    let (_home, cwd) = rig("check");
    let mb = 1024 * 1024;
    let mut items = vec![AttachItem {
        name: "assets".into(),
        bytes: 0,
        dir: true,
    }];
    for i in 0..9 {
        items.push(AttachItem {
            name: format!("f{i}"),
            bytes: 10 * mb,
            dir: false,
        });
    }
    items.push(AttachItem {
        name: "over".into(),
        bytes: 20 * mb,
        dir: false,
    });
    items.push(AttachItem {
        name: "tenth".into(),
        bytes: mb,
        dir: false,
    });
    items.push(AttachItem {
        name: "eleventh".into(),
        bytes: 1,
        dir: false,
    });
    let got: Vec<Option<AttachRefused>> = check(&cwd, &items).into_iter().map(|v| v.why).collect();
    let mut want = vec![Some(AttachRefused::IsDir)];
    want.extend(std::iter::repeat_n(None, 9));
    want.extend([
        Some(AttachRefused::TooMuch),
        None,
        Some(AttachRefused::TooMany),
    ]);
    assert_eq!(got, want);
}

/// 每一份的答都带它是哪一种（照名字判；目录 ⇒ 文件夹）：chip 开传前就画得出类别字，收不收都带。
#[test]
fn each_verdict_carries_the_class_of_its_name() {
    use cmd_wire::files::FileClass as C;
    let (_home, cwd) = rig("check-class");
    let items = [("shot.png", false), ("login.css", false), ("assets", true)].map(|(name, dir)| {
        AttachItem {
            name: name.into(),
            bytes: 1,
            dir,
        }
    });
    let got: Vec<C> = check(&cwd, &items).into_iter().map(|v| v.class).collect();
    assert_eq!(got, vec![C::Image, C::Code, C::Folder]);
    let gone: Vec<C> = check(&cwd.join("nope"), &items[..1])
        .into_iter()
        .map(|v| v.class)
        .collect();
    assert_eq!(gone, vec![C::Image]);
    // 类别字也由这台写好（同文件管理那一列的词），界面照摆。
    let words: Vec<String> = check(&cwd, &items[1..2])
        .into_iter()
        .map(|v| v.class_text)
        .collect();
    assert_eq!(words, vec![copy_text("beFilesKind.label.code", &[])]);
}

/// 工作目录不在 ⇒ 逐份 `no_session`；只读 ⇒ `not_writable`，落的那一下也拒、不回落别处。
#[cfg(unix)]
#[test]
fn a_missing_or_read_only_workdir_is_refused_without_falling_back() {
    let (home, cwd) = rig("ro");
    let one = [AttachItem {
        name: "a".into(),
        bytes: 1,
        dir: false,
    }];
    assert_eq!(
        check(&cwd.join("nope"), &one)[0].why,
        Some(AttachRefused::NoSession)
    );
    test_home::set_dir_mode(&cwd, 0o555);
    assert_eq!(check(&cwd, &one)[0].why, Some(AttachRefused::NotWritable));
    stage(&home, KEY, b"a");
    let err = commit(&Face::issue(), &home, &cwd, req("a", b"a"), AT, &utc()).expect_err("该拒");
    test_home::set_dir_mode(&cwd, 0o755);
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(err.code.clone()),
        "not_writable"
    );
    assert!(!cwd.join(".ccm-attach").exists());
}

/// 撤一份 ⇒ 那个编号目录没了；再撤 ⇒ `false`；编号不合形 ⇒ `bad_args`。
#[test]
fn dropping_removes_the_numbered_dir_and_is_idempotent() {
    let (home, cwd) = rig("drop");
    stage(&home, KEY, b"x");
    let a = commit(&Face::issue(), &home, &cwd, req("a.txt", b"x"), AT, &utc()).expect("落成");
    assert!(drop_one(&Face::issue(), &cwd, &a.id).expect("撤"));
    assert!(!cwd.join(".ccm-attach").join(&a.id).exists());
    assert!(!drop_one(&Face::issue(), &cwd, &a.id).expect("再撤"));
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(
            drop_one(&Face::issue(), &cwd, "../x")
                .expect_err("不合形")
                .code
        ),
        "bad_args"
    );
}

/// 清理：修改时间超过七天的编号目录删掉；别的名字（用户自己放的）· `.gitignore` 一个不碰。
#[test]
fn the_sweep_drops_numbered_dirs_older_than_a_week_and_nothing_else() {
    let (home, cwd) = rig("sweep");
    stage(&home, KEY, b"old");
    let old = commit(
        &Face::issue(),
        &home,
        &cwd,
        req("old.txt", b"old"),
        AT,
        &utc(),
    )
    .expect("落成");
    std::fs::create_dir_all(cwd.join(".ccm-attach/mine")).expect("用户的目录");
    // 那个旧目录的修改时间是盘上真钟落下那一刻；「此刻」往后拨过七天。
    let now_on_disk = std::fs::metadata(cwd.join(".ccm-attach").join(&old.id))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let swept = sweep(
        &Face::issue(),
        &cwd,
        now_on_disk + STALE_SECS + 1,
        "1023-1529-0000",
    );
    assert_eq!(swept, vec![old.id.clone()]);
    assert!(cwd.join(".ccm-attach/mine").is_dir());
    assert!(cwd.join(".ccm-attach/.gitignore").is_file());
}
