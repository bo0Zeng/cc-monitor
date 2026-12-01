//! （TOCTOU）：「能用原子原语闭合的都闭合 —— 不覆盖改名用 `renameat2(RENAME_NOREPLACE)`、新建用 `O_EXCL`、复制先写同目录临时件再 `RENAME_NOREPLACE`、全程 `O_NOFOLLOW`」。
//!
//! 每一条闭合各造一次竞争：在「判过」与「动手」之间插进别人的东西（同名文件 / 换成链接），断言不盖、不跟。
//! 插的口是各函数的 `between`（生产传空）或直接喂「解析之后被换掉」的那个路径。
//! 买不到：退回先看后改那一支（要一块不认 `RENAME_NOREPLACE` 的盘：NFS / 部分 FUSE）· 真并发的时序 · Windows 臂。

use super::*;
use crate::platform::fs::Face;

fn temp_root(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ccm-toctou-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&p).ok();
    std::fs::create_dir_all(&p).expect("建临时目标根");
    p
}

/// 这一趟留下的暂存旁名（`.<名>.ccm-<tag>-<pid>-<序>.part`，序号取到那个计数器此刻的值）。
fn leftovers(dir: &Path, name: &str, tag: &str, seq: &std::sync::atomic::AtomicU64) -> Vec<String> {
    let upto = seq.load(std::sync::atomic::Ordering::Relaxed);
    (0..upto)
        .map(|n| format!(".{name}.ccm-{tag}-{}-{n}.part", std::process::id()))
        .filter(|n| std::fs::symlink_metadata(dir.join(n)).is_ok())
        .collect()
}

#[test]
fn the_platform_rename_refuses_an_existing_target_and_moves_onto_an_absent_one() {
    let base = temp_root("prim");
    std::fs::write(base.join("a"), b"A").unwrap();
    std::fs::write(base.join("b"), b"B").unwrap();
    let e = crate::platform::fs::Face::issue()
        .move_noreplace(
            &crate::platform::fs::Resolved::vouch(base.join("a")).unwrap(),
            &crate::platform::fs::Resolved::vouch(base.join("b")).unwrap(),
        )
        .expect_err("目标已在却改成了");
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists, "{e}");
    assert_eq!(std::fs::read(base.join("a")).unwrap(), b"A");
    assert_eq!(std::fs::read(base.join("b")).unwrap(), b"B");
    crate::platform::fs::Face::issue()
        .move_noreplace(
            &crate::platform::fs::Resolved::vouch(base.join("a")).unwrap(),
            &crate::platform::fs::Resolved::vouch(base.join("c")).unwrap(),
        )
        .expect("目标不在却没改成");
    assert_eq!(std::fs::read(base.join("c")).unwrap(), b"A");
    assert!(!base.join("a").exists());
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn a_rename_does_not_clobber_a_file_that_appears_after_the_paths_were_resolved() {
    let base = temp_root("mv");
    std::fs::write(base.join("mine"), b"mine").unwrap();
    let target = base.join("theirs");
    let got = rename_entry_racing(
        &Face::issue(),
        &base,
        Path::new("mine"),
        Path::new("theirs"),
        &mut || {
            std::fs::write(&target, b"theirs").unwrap();
        },
    );
    assert!(matches!(got, Err(WriteRefusal::Exists(_))), "{got:?}");
    assert_eq!(
        std::fs::read(&target).unwrap(),
        b"theirs",
        "判完之后冒出来的那一份被盖了"
    );
    assert_eq!(std::fs::read(base.join("mine")).unwrap(), b"mine", "源没了");
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn a_copy_lands_whole_or_not_at_all_and_does_not_clobber_a_newcomer() {
    let base = temp_root("cp");
    std::fs::write(base.join("src"), b"source bytes").unwrap();
    let target = base.join("dst");
    let mut seen_early = None;
    let got = copy_entry_racing(
        &Face::issue(),
        &base,
        Path::new("src"),
        Path::new("dst"),
        false,
        &mut || {
            seen_early = Some(std::fs::symlink_metadata(&target).is_ok());
            std::fs::write(&target, b"theirs").unwrap();
        },
    );
    assert_eq!(
        seen_early,
        Some(false),
        "字节写满之前目标那一格已经露出来了（半份）"
    );
    assert!(matches!(&got, Err(e) if e.code() == "exists"), "{got:?}");
    assert_eq!(
        std::fs::read(&target).unwrap(),
        b"theirs",
        "写的中途冒出来的那一份被盖了"
    );
    assert_eq!(
        leftovers(&base, "dst", "swap", &SWAP_SEQ),
        Vec::<String>::new(),
        "暂存旁名留下了"
    );
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn a_put_that_expects_absence_does_not_clobber_a_file_that_appears_after_the_check() {
    let base = temp_root("put");
    let target = base.join("new.txt");
    let got = put_text_racing(
        &Face::issue(),
        &base,
        Path::new("new.txt"),
        b"ours",
        None,
        false,
        false,
        &mut || {
            std::fs::write(&target, b"theirs").unwrap();
        },
    );
    assert!(matches!(got, Err(WriteRefusal::Stale(_))), "{got:?}");
    assert_eq!(
        std::fs::read(&target).unwrap(),
        b"theirs",
        "CAS 判完「不在」之后冒出来的那一份被盖了"
    );
    assert_eq!(
        leftovers(&base, "new.txt", "swap", &SWAP_SEQ),
        Vec::<String>::new(),
        "暂存旁名留下了"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// ＋ 盘不认 `RENAME_NOREPLACE` ⇒ 不退回先看后改 —— 普通文件 `link ＋ unlink`，目录拒并出声。
/// `force_link` 模拟那块盘（`EINVAL`）。
#[cfg(unix)]
#[test]
fn a_disk_without_noreplace_moves_files_by_link_and_refuses_directories() {
    let base = temp_root("link");
    std::fs::write(base.join("a"), b"A").unwrap();
    let (_, _, done) = rename_no_clobber(
        &Face::issue(),
        &base,
        Path::new("a"),
        Path::new("b"),
        &mut || {},
        true,
    )
    .expect("路径解析拒了");
    done.expect("普通文件走 link 那一支没改成");
    assert!(!base.join("a").exists(), "源的名字还在");
    assert_eq!(std::fs::read(base.join("b")).unwrap(), b"A");
    // 目标在「解析之后、动手之前」冒出来 ⇒ link 原子失败，不盖、源不动。
    let target = base.join("c");
    let (_, _, done) = rename_no_clobber(
        &Face::issue(),
        &base,
        Path::new("b"),
        Path::new("c"),
        &mut || {
            std::fs::write(&target, b"theirs").unwrap();
        },
        true,
    )
    .expect("路径解析拒了");
    assert_eq!(
        done.expect_err("盖了").kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(
        std::fs::read(&target).unwrap(),
        b"theirs",
        "冒出来的那一份被盖了"
    );
    assert_eq!(std::fs::read(base.join("b")).unwrap(), b"A", "源没了");
    // 目录：没有这条路 ⇒ 拒并出声，一个字节不动。
    std::fs::create_dir(base.join("d")).unwrap();
    let said = rename_no_clobber(
        &Face::issue(),
        &base,
        Path::new("d"),
        Path::new("e"),
        &mut || {},
        true,
    )
    .expect_err("目录被改名了");
    let d = std::fs::canonicalize(base.join("d")).unwrap();
    assert_eq!(
        said,
        copy_text(
            "beFilesWrite.rename.dirNoNoreplace",
            &[("path", &d.display().to_string())]
        )
    );
    assert!(base.join("d").is_dir() && !base.join("e").exists());
    std::fs::remove_dir_all(&base).ok();
}

#[cfg(unix)]
#[test]
fn a_source_swapped_for_a_link_after_resolving_is_not_followed() {
    let base = temp_root("nf");
    let root = base.join("root");
    std::fs::create_dir(&root).unwrap();
    let secret = base.join("secret");
    std::fs::write(&secret, b"outside the root").unwrap();
    // 解析那一刻它是 `root/src` 这份普通文件；动手之前被换成一条指到根外的链接。
    let src = root.join("src");
    std::os::unix::fs::symlink(&secret, &src).unwrap();
    let perms = std::fs::metadata(&secret).unwrap().permissions();
    let got = land(
        &Face::issue(),
        &root,
        Path::new("dst"),
        Content::File(&src),
        Some(perms),
        Was::New,
        &mut || {},
    )
    .map_err(WriteRefusal::from);
    assert!(matches!(&got, Err(e) if e.code() == "io_failed"), "{got:?}");
    assert!(!root.join("dst").exists(), "跟着链接把根外那一份抄进来了");
    assert_eq!(
        leftovers(&root, "dst", "swap", &SWAP_SEQ),
        Vec::<String>::new(),
        "暂存旁名留下了"
    );
    assert!(
        crate::platform::fs::Ro::read_capped_nofollow(
            &src,
            cap_core::Cap {
                bytes: 1024,
                over: cap_core::Over::Reject,
            },
        )
        .is_err(),
        "读那一口跟了链接"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// 判过之后、动手之前，父目录被整个换成一条指向根外的链接：动的仍是判过的那一层（已开的目录句柄），根外那一份不动。
#[test]
#[cfg(unix)]
fn a_parent_swapped_for_a_link_after_resolving_does_not_lead_out_of_the_root() {
    let base = temp_root("swapdir");
    let (root, out) = (base.join("root"), base.join("out"));
    std::fs::create_dir_all(root.join("d")).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(root.join("d/a"), b"in").unwrap();
    std::fs::write(out.join("a"), b"out").unwrap();
    let got = rename_entry_racing(
        &Face::issue(),
        &root,
        Path::new("d/a"),
        Path::new("d/b"),
        &mut || {
            std::fs::rename(root.join("d"), root.join("d.was")).unwrap();
            std::os::unix::fs::symlink(&out, root.join("d")).unwrap();
        },
    );
    assert_eq!(
        std::fs::read(out.join("a")).unwrap(),
        b"out",
        "根外那一份被挪走了：{got:?}"
    );
    assert!(!out.join("b").exists(), "改名落到了根外：{got:?}");
    assert_eq!(
        std::fs::read(root.join("d.was/b")).unwrap(),
        b"in",
        "{got:?}"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// 同一个后端里两个窗口拿着同一份期望值同时存（`which` 选形状 · `second` 是后一个经的那一格）：前一个比过、停在上位之前，
/// 后一个起跑；等它在锁上排着（或已经跑完）再放前一个落。只许成一次：后到的回 `stale`，盘上是前一个写的。
type Save = fn(&Path, &str, &[u8], &mut dyn FnMut()) -> Result<(), WriteRefusal>;

fn two_saves_with_one_expectation(tag: &str, which: Save, second: &'static str) {
    let base = temp_root(tag);
    let target = base.join("f.txt");
    std::fs::write(&target, b"v0").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("f.txt", base.join("via")).unwrap();
    // 只看这一格上排着的（几条判据并行跑，别处的排队不算）。
    let key = held::key_of(&base, Path::new("f.txt"));
    let mut later: Option<std::thread::JoinHandle<Result<(), WriteRefusal>>> = None;
    let first = which(&base, "f.txt", b"first", &mut || {
        let b = base.clone();
        let h = std::thread::spawn(move || which(&b, second, b"second", &mut || {}));
        // 照事件等：后一个在锁上排着，或者（没有锁时）它已经落完。
        while !h.is_finished() && held::waiting_on(&key) == 0 {
            std::thread::yield_now();
        }
        later = Some(h);
    });
    let second = later.expect("前一个没走到上位之前").join().unwrap();
    assert!(first.is_ok(), "前一个：{first:?}");
    assert!(
        matches!(second, Err(WriteRefusal::Stale(_))),
        "后一个该回 stale：{second:?}"
    );
    assert_eq!(
        std::fs::read(&target).unwrap(),
        b"first",
        "后到的盖掉了前一个"
    );
    std::fs::remove_dir_all(&base).ok();
}

fn bytes_form(
    base: &Path,
    rel: &str,
    body: &[u8],
    between: &mut dyn FnMut(),
) -> Result<(), WriteRefusal> {
    put_text_racing(
        &Face::issue(),
        base,
        Path::new(rel),
        body,
        Some(b"v0"),
        false,
        false,
        between,
    )
    .map(|_| ())
}

fn digest_form(
    base: &Path,
    rel: &str,
    body: &[u8],
    between: &mut dyn FnMut(),
) -> Result<(), WriteRefusal> {
    overwrite_text_expecting_racing(
        &Face::issue(),
        base,
        Path::new(rel),
        body,
        &content_sha256(b"v0"),
        between,
    )
    .map(|_| ())
}

#[test]
fn two_byte_form_saves_with_one_expectation_land_once() {
    two_saves_with_one_expectation("cas-bytes", bytes_form, "f.txt");
}

#[test]
fn two_digest_form_saves_with_one_expectation_land_once() {
    two_saves_with_one_expectation("cas-sha", digest_form, "f.txt");
}

/// 一边经链接、一边经它指的那份：锁的键是跟到底的真路径，两边排在同一把锁上。
#[cfg(unix)]
#[test]
fn a_save_through_a_link_and_one_on_its_target_share_one_lock() {
    two_saves_with_one_expectation("cas-link", digest_form, "via");
}
