//! `files/extract.rs` 的行为判据（连建链接那一下：`land_link` 住写面 `files/write.rs`，解压 · 复制目录 · 改名一条链接都调它）。
//! 要求：「复制**链接本身**（目标文本原样）」——
//! 建链接那一下只住这里，链接自己那条路径先过路径解析、目标文本不解不判。

use super::*;
use crate::platform::fs::Face;

fn temp_root(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ccm-fl-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&p).ok();
    std::fs::create_dir_all(&p).expect("建临时根");
    p
}

/// 建成：目标文本逐字节原样（相对 · 根外绝对都原样）；链接自己的路径越根 ⇒ `refused`、根外一个字节没多；已在 ⇒ `io_failed`、已在的那份没动。
#[test]
#[cfg(unix)]
fn a_link_lands_with_its_target_text_verbatim_and_only_under_the_root() {
    let base = temp_root("land");
    let root = base.join("r");
    std::fs::create_dir(&root).expect("根");
    for (rel, to) in [("rel", "../x/y"), ("abs", "/etc/passwd")] {
        let at =
            land_link(&Face::issue(), &root, Path::new(rel), Path::new(to)).expect("建链接被拒");
        assert_eq!(at, root.canonicalize().expect("根").join(rel));
        assert_eq!(
            std::fs::read_link(root.join(rel)).expect("读"),
            Path::new(to)
        );
    }
    let e = land_link(&Face::issue(), &root, Path::new("../esc"), Path::new("x"))
        .expect_err("越根的链接建成了");
    assert_eq!(e.code(), "refused", "{e:?}");
    assert!(
        std::fs::symlink_metadata(base.join("esc")).is_err(),
        "根外多了一条"
    );
    std::fs::write(root.join("keep"), b"K").expect("铺");
    let e = land_link(&Face::issue(), &root, Path::new("keep"), Path::new("x"))
        .expect_err("盖掉了已在的");
    assert_eq!(e.code(), "io_failed", "{e:?}");
    assert_eq!(std::fs::read(root.join("keep")).expect("keep"), b"K");
    std::fs::remove_dir_all(&base).ok();
}

// ════════════════════════════════════════════════════════════════════════════
//  解压（Q3）。；「每一条先过路径解析（挡 zip-slip：`..` / 绝对路径 /
//  链接出根），撞名就问；支持 zip · tar · tar.gz · tgz，其余格式说『不认这种包』」。
// ════════════════════════════════════════════════════════════════════════════

/// 一条手铺的 tar 条目：名字原样写进头（绕开 `Builder` 自己的路径检查 —— 坏包就是要这样的名字）。
enum TarItem<'a> {
    Dir(&'a [u8]),
    File(&'a [u8], &'a [u8], u32),
    Sym(&'a [u8], &'a [u8]),
    Hard(&'a [u8], &'a [u8]),
    Fifo(&'a [u8]),
}

fn tar_bytes(items: &[TarItem<'_>]) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    for it in items {
        let mut h = tar::Header::new_gnu();
        let (name, kind, body, mode, link): (&[u8], tar::EntryType, &[u8], u32, Option<&[u8]>) =
            match it {
                TarItem::Dir(n) => (n, tar::EntryType::Directory, b"", 0o755, None),
                TarItem::File(n, body, m) => (n, tar::EntryType::Regular, body, *m, None),
                TarItem::Sym(n, to) => (n, tar::EntryType::Symlink, b"", 0o777, Some(to)),
                TarItem::Hard(n, to) => (n, tar::EntryType::Link, b"", 0o644, Some(to)),
                TarItem::Fifo(n) => (n, tar::EntryType::Fifo, b"", 0o644, None),
            };
        {
            let g = h.as_gnu_mut().expect("gnu 头");
            g.name[..name.len()].copy_from_slice(name);
            if let Some(to) = link {
                g.linkname[..to.len()].copy_from_slice(to);
            }
        }
        h.set_entry_type(kind);
        h.set_mode(mode);
        h.set_size(body.len() as u64);
        h.set_cksum();
        b.append(&h, body).expect("写 tar 条目");
    }
    b.into_inner().expect("tar 收尾")
}

fn gz(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).expect("gz");
    e.finish().expect("gz 收尾")
}

/// 一个 zip：`(名字, Some(正文) | None=目录, 链接目标)`，一律 Stored（测试不依赖压缩那一支）。
fn zip_bytes(items: &[(&str, Option<&[u8]>, Option<&str>)]) -> Vec<u8> {
    use std::io::Write as _;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .unix_permissions(0o640);
    for (name, body, link) in items {
        match (body, link) {
            (_, Some(to)) => w.add_symlink(*name, *to, o).expect("zip 链接"),
            (Some(b), None) => {
                w.start_file(*name, o).expect("zip 文件");
                w.write_all(b).expect("zip 写");
            }
            (None, None) => w.add_directory(*name, o).expect("zip 目录"),
        }
    }
    w.finish().expect("zip 收尾").into_inner()
}

fn plant(dir: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(dir.join(name), bytes).expect("铺包");
}

/// ★ tar.gz 整包解对：目录 · 文件（逐字节 ＋ rwx 位）· 包里的链接（照原样）· 硬链接（落成拷贝）· `./` 前缀剥掉 · 没写出来的上级补上；
/// 应答的几个数与手算相等；`.tgz` 同一条路。
#[test]
#[cfg(unix)]
fn a_tar_gz_lands_whole_with_bytes_modes_links_and_implied_parents() {
    use std::os::unix::fs::PermissionsExt as _;
    let base = temp_root("tgz");
    let body = tar_bytes(&[
        TarItem::Dir(b"./top/"),
        TarItem::File(b"./top/a.txt", b"hello", 0o751),
        TarItem::File(b"top/deep/er/b.bin", b"\x00\x01\x02", 0o600),
        TarItem::Sym(b"top/ln", b"a.txt"),
        TarItem::Hard(b"top/hard", b"top/a.txt"),
    ]);
    for name in ["p.tar.gz", "q.TGZ"] {
        plant(&base, name, &gz(&body));
        let into = format!("{name}.out");
        let got = extract(&Face::issue(), &base, Path::new(name), Path::new(&into))
            .expect("干净的包被拒了");
        assert_eq!(
            (got.files, got.dirs, got.links, got.bytes),
            (3, 3, 1, 5 + 3 + 5),
            "条数 / 字节数与手算不等"
        );
        let d = base.join(&into).join("top");
        assert_eq!(std::fs::read(d.join("a.txt")).expect("a"), b"hello");
        assert_eq!(
            std::fs::read(d.join("deep/er/b.bin")).expect("b"),
            b"\x00\x01\x02"
        );
        assert_eq!(std::fs::read(d.join("hard")).expect("hard"), b"hello");
        let mode = |p: &Path| std::fs::metadata(p).expect("md").permissions().mode() & 0o777;
        assert_eq!(mode(&d.join("a.txt")), 0o751);
        assert_eq!(mode(&d.join("deep/er/b.bin")), 0o600);
        assert_eq!(
            std::fs::read_link(d.join("ln")).expect("ln"),
            Path::new("a.txt")
        );
    }
    std::fs::remove_dir_all(&base).ok();
}

/// ★ zip 整包解对（含目录条目 · 没写出来的上级 · 链接 · 反斜杠分隔）。
#[test]
#[cfg(unix)]
fn a_zip_lands_whole() {
    let base = temp_root("zip");
    plant(
        &base,
        "z.zip",
        &zip_bytes(&[
            ("d/", None, None),
            ("d/x.txt", Some(b"X"), None),
            ("e\\f\\y.txt", Some(b"YY"), None),
            ("d/ln", None, Some("x.txt")),
        ]),
    );
    let got = extract(&Face::issue(), &base, Path::new("z.zip"), Path::new("z"))
        .expect("干净的 zip 被拒了");
    assert_eq!((got.files, got.dirs, got.links, got.bytes), (2, 3, 1, 3));
    assert_eq!(std::fs::read(base.join("z/d/x.txt")).expect("x"), b"X");
    assert_eq!(std::fs::read(base.join("z/e/f/y.txt")).expect("y"), b"YY");
    assert_eq!(
        std::fs::read_link(base.join("z/d/ln")).expect("ln"),
        Path::new("x.txt")
    );
    std::fs::remove_dir_all(&base).ok();
}

/// ★★ zip-slip 与别的坏形：每一形**整趟拒、一个字节都没建**（落点目录也不在）、根外一个字节没多。
#[test]
#[cfg(unix)]
fn every_escaping_or_special_entry_refuses_the_whole_archive_and_builds_nothing() {
    let base = temp_root("slip");
    let root = base.join("r");
    std::fs::create_dir(&root).expect("根");
    let tars: Vec<(&str, Vec<u8>)> = vec![
        (
            "up",
            tar_bytes(&[
                TarItem::File(b"ok.txt", b"1", 0o644),
                TarItem::File(b"../evil", b"E", 0o644),
            ]),
        ),
        (
            "mid-up",
            tar_bytes(&[TarItem::File(b"a/../../evil", b"E", 0o644)]),
        ),
        (
            "abs",
            tar_bytes(&[TarItem::File(b"/tmp/evil", b"E", 0o644)]),
        ),
        (
            "link-out",
            tar_bytes(&[TarItem::Sym(b"a/ln", b"../../evil")]),
        ),
        ("link-abs", tar_bytes(&[TarItem::Sym(b"ln", b"/etc")])),
        (
            "under-link",
            tar_bytes(&[
                TarItem::Sym(b"ln", b"sub"),
                TarItem::Dir(b"sub/"),
                TarItem::File(b"ln/f", b"E", 0o644),
            ]),
        ),
        (
            "hard-out",
            tar_bytes(&[TarItem::Hard(b"h", b"../../etc/passwd")]),
        ),
        ("fifo", tar_bytes(&[TarItem::Fifo(b"p")])),
        (
            "twice",
            tar_bytes(&[
                TarItem::File(b"f", b"1", 0o644),
                TarItem::File(b"f", b"2", 0o644),
            ]),
        ),
    ];
    for (tag, bytes) in &tars {
        let name = format!("{tag}.tar");
        plant(&root, &name, bytes);
        let e = extract(&Face::issue(), &root, Path::new(&name), Path::new(tag))
            .expect_err(&format!("{tag}：坏包解成了"));
        assert_eq!(
            cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
            "refused",
            "{tag}：{e:?}"
        );
        assert!(
            std::fs::symlink_metadata(root.join(tag)).is_err(),
            "{tag}：落点目录被建了"
        );
    }
    plant(
        &root,
        "bs.zip",
        &zip_bytes(&[("..\\evil", Some(b"E"), None)]),
    );
    let e = extract(&Face::issue(), &root, Path::new("bs.zip"), Path::new("bs"))
        .expect_err("zip 反斜杠上跳解成了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "refused",
        "{e:?}"
    );
    assert!(
        std::fs::symlink_metadata(base.join("evil")).is_err(),
        "根外多了东西"
    );
    assert!(
        std::fs::symlink_metadata(root.join("evil")).is_err(),
        "根里多了东西"
    );
    // 正控：同一个判定放行真实的形（相对链接留在落点里、`./` 起头）。
    plant(
        &root,
        "good.tar",
        &tar_bytes(&[
            TarItem::Dir(b"./a/"),
            TarItem::Sym(b"a/ln", b"../b"),
            TarItem::File(b"b", b"B", 0o644),
        ]),
    );
    extract(
        &Face::issue(),
        &root,
        Path::new("good.tar"),
        Path::new("good"),
    )
    .expect("真实形被拒了");
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 链接目标照落点那一台的读法判：Windows 那一读法下 `\` 是分隔符、盘符 · UNC 是绝对；unix 那一读法下 `\` 只是名字里的字。
#[test]
fn a_link_target_is_judged_by_the_landing_platform_s_path_rules() {
    let at = Path::new("a/ln");
    for bad in [
        &b"..\\..\\evil"[..],
        b"..\\..",
        b"x\\..\\..\\..\\evil",
        b"C:\\Windows",
        b"C:/Windows",
        b"C:evil",
        b"c:",
        b"\\\\srv\\share",
        b"//srv/share",
        b"\\evil",
    ] {
        assert!(
            !link_stays_inside_on(at, bad, true),
            "Windows 那一读法放行了 {:?}",
            String::from_utf8_lossy(bad)
        );
    }
    for good in [&b"..\\b"[..], b"sub\\f", b"..\\x\\..\\y", b"../b"] {
        assert!(
            link_stays_inside_on(at, good, true),
            "Windows 那一读法拒了 {:?}",
            String::from_utf8_lossy(good)
        );
    }
    // unix 那一读法：`\` 是名字里的字，`..\..\evil` 是一个名字（不出界）；`/` 起头照拒。
    assert!(link_stays_inside_on(at, b"..\\..\\evil", false));
    assert!(link_stays_inside_on(at, b"C:evil", false));
    assert!(!link_stays_inside_on(at, b"/etc", false));
    assert!(!link_stays_inside_on(at, b"../../evil", false));
}

/// ★★ 链接套链接：目标途中走过一级不是包里的目录（另一条链接 · 只差大小写的那一条 · 悬空 · 文件）之后又 `..` ⇒ 整趟拒、什么都不建（不管两条谁先出现）。
/// `x/l1 -> ..` 本身在界内（指落点根），`l2 -> x/l1/..` 词法上也在界内，真解析却是落点的上一级。
#[test]
#[cfg(unix)]
fn a_link_whose_target_walks_through_another_link_refuses_the_whole_archive() {
    let base = temp_root("chain");
    let root = base.join("r");
    std::fs::create_dir(&root).expect("根");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "inner-first",
            tar_bytes(&[
                TarItem::Dir(b"x/"),
                TarItem::Sym(b"x/l1", b".."),
                TarItem::Sym(b"l2", b"x/l1/.."),
            ]),
        ),
        (
            "outer-first",
            tar_bytes(&[
                TarItem::Sym(b"l2", b"x/l1/.."),
                TarItem::Dir(b"x/"),
                TarItem::Sym(b"x/l1", b".."),
            ]),
        ),
        (
            "through-down",
            tar_bytes(&[
                TarItem::Sym(b"l1", b"d"),
                TarItem::Dir(b"d/"),
                TarItem::Sym(b"d/l2", b"../l1/.."),
            ]),
        ),
        // 落点不分大小写（macOS · Windows）：`x/l1` 就是包里的 `x/L1`，按字节比认不出 ⇒ 途中那一级不是包里的目录就拒。
        (
            "case-fold",
            tar_bytes(&[
                TarItem::Dir(b"x/"),
                TarItem::Sym(b"x/L1", b".."),
                TarItem::Sym(b"l2", b"x/l1/.."),
            ]),
        ),
        // 途中那一级包里没有（悬空）· 是一份文件 ⇒ 一样拒。
        (
            "dangling-mid",
            tar_bytes(&[TarItem::Sym(b"l2", b"nowhere/../f")]),
        ),
        (
            "file-mid",
            tar_bytes(&[
                TarItem::File(b"f", b"F", 0o644),
                TarItem::Sym(b"l2", b"f/../g"),
            ]),
        ),
    ];
    for (tag, bytes) in &cases {
        let name = format!("{tag}.tar");
        plant(&root, &name, bytes);
        let e = extract(&Face::issue(), &root, Path::new(&name), Path::new(tag))
            .expect_err(&format!("{tag}：链接套链接解成了"));
        assert_eq!(
            cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
            "refused",
            "{tag}：{e:?}"
        );
        assert!(
            std::fs::symlink_metadata(root.join(tag)).is_err(),
            "{tag}：落点目录被建了"
        );
    }
    // 正控：指向另一条链接本身 · 穿过它往下走（后面没有 `..`）· 悬空的照放行。
    plant(
        &root,
        "to-link.tar",
        &tar_bytes(&[
            TarItem::File(b"f", b"F", 0o644),
            TarItem::Sym(b"l1", b"f"),
            TarItem::Sym(b"l2", b"l1"),
            TarItem::Dir(b"d/"),
            TarItem::Sym(b"ld", b"d"),
            TarItem::Sym(b"l3", b"ld/x"),
            TarItem::Sym(b"l4", b"nowhere/y"),
        ]),
    );
    extract(
        &Face::issue(),
        &root,
        Path::new("to-link.tar"),
        Path::new("to-link"),
    )
    .expect("指向链接本身被拒了");
    std::fs::remove_dir_all(&base).ok();
}

/// 落点已在 ⇒ `exists`、已在那一份一个字节不动；认不得的后缀 ⇒ `unsupported`；超条目上限 ⇒ 整趟拒。
#[test]
fn the_three_whole_refusals_touch_nothing() {
    let base = temp_root("refuse");
    plant(
        &base,
        "p.tar",
        &tar_bytes(&[
            TarItem::File(b"f", b"1", 0o644),
            TarItem::File(b"g", b"2", 0o644),
        ]),
    );
    std::fs::create_dir(base.join("p")).expect("铺已在");
    std::fs::write(base.join("p/keep"), b"K").expect("铺");
    let e = extract(&Face::issue(), &base, Path::new("p.tar"), Path::new("p"))
        .expect_err("落点已在却解进去了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "exists",
        "{e:?}"
    );
    assert_eq!(std::fs::read(base.join("p/keep")).expect("keep"), b"K");
    assert!(
        std::fs::symlink_metadata(base.join("p/f")).is_err(),
        "合并进去了"
    );
    plant(&base, "p.rar", b"Rar!");
    let e =
        extract(&Face::issue(), &base, Path::new("p.rar"), Path::new("r")).expect_err("rar 解成了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "unsupported",
        "{e:?}"
    );
    let entries = |n| Caps { entries: n, ..CAPS };
    let e = extract_with(
        &Face::issue(),
        &base,
        Path::new("p.tar"),
        Path::new("c"),
        entries(1),
    )
    .expect_err("超上限却解了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "refused",
        "{e:?}"
    );
    assert!(std::fs::symlink_metadata(base.join("c")).is_err());
    extract_with(
        &Face::issue(),
        &base,
        Path::new("p.tar"),
        Path::new("c"),
        entries(2),
    )
    .expect("上限恰好够却被拒了");
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 执行趟中途失败 ⇒ 这一趟建的**全撤掉**（含落点目录）。注入：zip 第二份的正文改坏一个字节（计划只读头，读到正文才失败）。
#[test]
fn an_extract_that_fails_midway_undoes_everything_it_built() {
    let base = temp_root("undo");
    let mut z = zip_bytes(&[
        ("a/first.txt", Some(b"FIRST-CONTENT"), None),
        ("a/second.txt", Some(b"SECOND-CONTENT"), None),
    ]);
    let at = z
        .windows(14)
        .position(|w| w == b"SECOND-CONTENT")
        .expect("找到正文");
    z[at] ^= 0x20;
    plant(&base, "bad.zip", &z);
    let e = extract(
        &Face::issue(),
        &base,
        Path::new("bad.zip"),
        Path::new("bad"),
    )
    .expect_err("坏正文却解成了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "io_failed",
        "{e:?}"
    );
    assert!(
        e.said
            .contains(copy_core::copy_static!("beFilesExtract.undo.all")),
        "没说回滚：{}",
        e.said
    );
    assert!(
        std::fs::symlink_metadata(base.join("bad")).is_err(),
        "🔴 半截解压留在了盘上"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 撞名就问（线上那一形）：落点「包名去后缀」已在 ⇒ `exists`、一个字节不动；问过之后 `fresh: true` ⇒ 落到第一个不在的 `名 (n)`。
#[test]
fn a_taken_name_answers_exists_and_fresh_takes_the_first_free_number() {
    let base = temp_root("fresh");
    plant(
        &base,
        "p.tar",
        &tar_bytes(&[TarItem::File(b"f", b"1", 0o644)]),
    );
    std::fs::create_dir(base.join("p")).expect("铺已在");
    std::fs::create_dir(base.join("p (2)")).expect("铺已在 2");
    let e = extract_here(&Face::issue(), &base, Path::new("p.tar"), false).expect_err("撞名却没问");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "exists",
        "{e:?}"
    );
    assert!(
        std::fs::symlink_metadata(base.join("p/f")).is_err(),
        "解进了已在的目录"
    );
    let got =
        extract_here(&Face::issue(), &base, Path::new("p.tar"), true).expect("问过之后仍被拒");
    assert_eq!(got.path, base.canonicalize().expect("根").join("p (3)"));
    assert_eq!(std::fs::read(base.join("p (3)/f")).expect("f"), b"1");
    std::fs::remove_dir_all(&base).ok();
}

/// zip 里一条链接的目标文本超过 `LINK_TARGET_MAX_BYTES` ⇒ 整趟拒（不截一半当目标），一个字节都不落盘；恰好到上限 ⇒ 照收。
/// 上限判在计划趟（不落盘）：跑它那台的文件系统建得出多长的链接目标（XFS 只到 1024 字节）不进这条判据。
#[test]
fn a_zip_link_target_over_the_cap_refuses_instead_of_truncating() {
    let base = temp_root("longlink");
    let cap = LINK_TARGET_MAX_BYTES.as_len();
    let at_cap = "a".repeat(cap);
    plant(
        &base,
        "k.zip",
        &zip_bytes(&[("ln", None, Some(at_cap.as_str()))]),
    );
    let p = plan(&base.join("k.zip"), Kind::Zip, CAPS.entries, u64::MAX)
        .expect("恰好到上限的目标被拒了");
    assert_eq!(
        p.entries.get(Path::new("ln")),
        Some(&What::Link(PathBuf::from(&at_cap))),
        "恰好到上限的目标原样进计划"
    );
    let over = "a".repeat(cap + 1);
    plant(
        &base,
        "l.zip",
        &zip_bytes(&[("ln", None, Some(over.as_str()))]),
    );
    let e = plan(&base.join("l.zip"), Kind::Zip, CAPS.entries, u64::MAX)
        .expect_err("超长目标却进了计划");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "refused",
        "{e:?}"
    );
    let e = extract(&Face::issue(), &base, Path::new("l.zip"), Path::new("l"))
        .expect_err("超长目标却解成了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "refused",
        "{e:?}"
    );
    assert!(std::fs::symlink_metadata(base.join("l")).is_err());
    std::fs::remove_dir_all(&base).ok();
}

/// zip 里的链接落盘：建出来是符号链接、指向包里写的目标（短目标，哪种文件系统都建得出）。
#[test]
#[cfg(unix)]
fn a_zip_link_lands_as_a_symlink_to_its_target() {
    let base = temp_root("ziplink");
    plant(&base, "k.zip", &zip_bytes(&[("ln", None, Some("a/b"))]));
    extract(&Face::issue(), &base, Path::new("k.zip"), Path::new("k")).expect("解得出");
    assert_eq!(
        std::fs::read_link(base.join("k/ln")).expect("是符号链接"),
        PathBuf::from("a/b")
    );
    std::fs::remove_dir_all(&base).ok();
}

/// 解出的字节之和超上限 ⇒ 计划趟就整趟拒、一个目录都不建；硬链接落成的拷贝也算进去；恰好够 ⇒ 照解。
#[test]
fn an_archive_that_expands_past_the_byte_cap_refuses_before_building_anything() {
    let base = temp_root("bytes");
    plant(
        &base,
        "p.tar",
        &tar_bytes(&[
            TarItem::File(b"f", &[7u8; 40], 0o644),
            TarItem::Hard(b"h1", b"f"),
            TarItem::Hard(b"h2", b"f"),
        ]),
    );
    let bytes = |floor| Caps {
        ratio: 0,
        floor,
        ..CAPS
    };
    let e = extract_with(
        &Face::issue(),
        &base,
        Path::new("p.tar"),
        Path::new("c"),
        bytes(119),
    )
    .expect_err("超字节上限却解了");
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(e.code.clone()),
        "refused",
        "{e:?}"
    );
    assert!(
        copy_core::copy_matches("beFilesExtract.plan.overBytes", &e.said),
        "{e:?}"
    );
    assert!(
        std::fs::symlink_metadata(base.join("c")).is_err(),
        "拒了还建了落点"
    );
    let got = extract_with(
        &Face::issue(),
        &base,
        Path::new("p.tar"),
        Path::new("c"),
        bytes(120),
    )
    .expect("恰好够却被拒了");
    assert_eq!(got.bytes, 120);
    // 倍数那一格：包本身的大小 × 倍数（地板为 0）。
    let len = std::fs::metadata(base.join("p.tar")).unwrap().len();
    assert!(len >= 120, "夹具的包本身就该比解出的大");
    extract_with(
        &Face::issue(),
        &base,
        Path::new("p.tar"),
        Path::new("d"),
        Caps {
            ratio: 1,
            floor: 0,
            ..CAPS
        },
    )
    .expect("包本身一倍就够却被拒了");
    std::fs::remove_dir_all(&base).ok();
}

/// 执行趟按真写出的字节再判（包里写的大小可以撒谎）：写超了 ⇒ 那一份删掉、剩余额度不动、回超上限那一句。
#[test]
fn landing_a_file_past_what_is_left_deletes_it_and_says_the_cap() {
    let base = temp_root("left");
    let mut left = 5u64;
    let e = land_file(
        &Face::issue(),
        &base,
        Path::new("f"),
        &mut &[1u8; 10][..],
        None,
        &mut left,
    )
    .expect_err("写超了却留下了");
    assert!(
        copy_core::copy_matches("beFilesExtract.plan.overBytes", &e.said),
        "{e:?}"
    );
    assert!(
        std::fs::symlink_metadata(base.join("f")).is_err(),
        "写超的那一份没删"
    );
    assert_eq!(left, 5);
    let n = land_file(
        &Face::issue(),
        &base,
        Path::new("g"),
        &mut &[1u8; 5][..],
        None,
        &mut left,
    )
    .expect("恰好用完却被拒了");
    assert_eq!((n, left), (5, 0));
    std::fs::remove_dir_all(&base).ok();
}

/// 文件管理那一块只引纯工具与平台两层：解压条目拆段用共用的词法小包、暂存区落点经后端 common 取 ⇒
/// 清单的 `[dependencies]` 里没有拨号核心（`ssh-dial`）与中转门牌（`relay-route-core`）。
#[test]
fn the_files_crate_depends_on_neither_the_dial_core_nor_the_relay_contract() {
    let manifest = include_str!("../../../src/backend/files/Cargo.toml");
    let deps: Vec<&str> = manifest
        .split("\n[")
        .find(|s| s.starts_with("dependencies]"))
        .expect("清单里有 [dependencies]")
        .lines()
        .skip(1)
        .filter_map(|l| l.split(['=', '.']).next().map(str::trim))
        .filter(|n| !n.is_empty() && !n.starts_with('#'))
        .collect();
    assert!(deps.contains(&"backend-common"), "本条在空转：{deps:?}");
    for gone in ["ssh-dial", "relay-route-core"] {
        assert!(
            !deps.contains(&gone),
            "`backend-files` 还依赖 `{gone}`：{deps:?}"
        );
    }
}
