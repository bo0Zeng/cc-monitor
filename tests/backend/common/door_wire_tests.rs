//! 够用户文件的那扇门（`common/door.rs` 那几样）对这台文件管理面的每一问、每一种结局：换形前后逐字节不许变。
//! 换形之前用旧代码（按名找命令、JSON 进 JSON 出）跑出来、钉成字面量（临时目录换 `<D>`）；没有重写开关。
//! 只在 POSIX 跑（链接 · 权限位那几问 Windows 上是另一套结局）。
//! 复制换成一组一条（10-14）时有意改了两格：目标已在那一句换成「同名 {n} 项」（整组先探、有同名一项不做）；「不带 recursive 复制目录」那一问删了（目录按源判，整棵复制）。
use crate::common::door::*;
use crate::control::sessions::launch::aliases::test_support::HomeDoor;

#[cfg(unix)]
#[test]
fn every_door_answer_keeps_its_bytes() {
    let base = std::env::temp_dir().join(format!(
        "ccm-door-wire-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|x| x.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&base).unwrap();
    let b = base.display().to_string();
    let d = HomeDoor(base.clone());
    let mut got: Vec<String> = Vec::new();
    let mut note = |what: &str, v: String| got.push(format!("{what} = {v}"));
    note("home", format!("{:?}", home(&d)));
    note("peek absent", format!("{:?}", peek(&d, &b, "a.txt")));
    note("peek no parent", format!("{:?}", peek(&d, &b, "no/a.txt")));
    let landed = |r: Result<Landed, Refused>| {
        format!(
            "{:?}",
            r.map(|l| (l.path, l.changed, l.created, l.backup.is_some()))
        )
    };
    note(
        "put new",
        landed(put(&d, &b, "a.txt", "one", None, false, false)),
    );
    note(
        "put same",
        landed(put(&d, &b, "a.txt", "one", Some("one"), false, false)),
    );
    note(
        "put backup",
        landed(put(&d, &b, "a.txt", "two", Some("one"), true, false)),
    );
    note(
        "put stale",
        landed(put(&d, &b, "a.txt", "x", Some("WRONG"), false, false)),
    );
    note(
        "put no parent",
        landed(put(&d, &b, "p/q/a.txt", "x", None, false, false)),
    );
    note(
        "put parents",
        landed(put(&d, &b, "p/q/a.txt", "x", None, false, true)),
    );
    note("peek present", format!("{:?}", peek(&d, &b, "a.txt")));
    note(
        "stat file",
        format!("{:?}", stat_kind(&d, &format!("{b}/a.txt"))),
    );
    note("stat dir", format!("{:?}", stat_kind(&d, &b)));
    note(
        "stat absent",
        format!("{:?}", stat_kind(&d, &format!("{b}/none"))),
    );
    note("mkdir", format!("{:?}", mkdir(&d, &b, "d")));
    note("mkdir again", format!("{:?}", mkdir(&d, &b, "d")));
    note("mkdir no parent", format!("{:?}", mkdir(&d, &b, "x/y")));
    note("copy", format!("{:?}", copy(&d, &b, "a.txt", "d/b.txt")));
    note(
        "copy again",
        format!("{:?}", copy(&d, &b, "a.txt", "d/b.txt")),
    );
    note("copy dir tree", format!("{:?}", copy(&d, &b, "d", "e")));
    note("link", format!("{:?}", link(&d, &b, "d/l", "a.txt")));
    note("link again", format!("{:?}", link(&d, &b, "d/l", "a.txt")));
    note(
        "stat link",
        format!("{:?}", stat_kind(&d, &format!("{b}/d/l"))),
    );
    note(
        "rename",
        format!("{:?}", rename(&d, &b, "d/b.txt", "d/c.txt")),
    );
    note(
        "rename absent",
        format!("{:?}", rename(&d, &b, "d/b.txt", "d/z.txt")),
    );
    note("chmod", format!("{:?}", chmod(&d, &b, "a.txt", 0o600)));
    note(
        "chmod absent",
        format!("{:?}", chmod(&d, &b, "none", 0o600)),
    );
    note(
        "delete stale",
        format!("{:?}", delete(&d, &b, "a.txt", "WRONG")),
    );
    note("delete", format!("{:?}", delete(&d, &b, "a.txt", "two")));
    note(
        "delete gone",
        format!("{:?}", delete(&d, &b, "a.txt", "two")),
    );
    note(
        "rmdir not empty",
        format!("{:?}", delete_empty_dir(&d, &b, "d")),
    );
    note(
        "remove flat dir",
        format!("{:?}", remove(&d, &b, "d", false)),
    );
    note("remove tree", format!("{:?}", remove(&d, &b, "d", true)));
    note("remove absent", format!("{:?}", remove(&d, &b, "d", true)));
    note("mkdir empty", format!("{:?}", mkdir(&d, &b, "m")));
    note("rmdir", format!("{:?}", delete_empty_dir(&d, &b, "m")));
    note("rmdir gone", format!("{:?}", delete_empty_dir(&d, &b, "m")));
    note(
        "edit parents",
        format!(
            "{:?}",
            edit(&d, &b, "r/s/t.txt", false, true, |t| Ok(
                (t.is_none()).then(|| "new".to_string())
            ))
            .map(|e| match e {
                Edited::Unchanged => "unchanged".to_string(),
                Edited::Written(l) => format!("written {} {}", l.path, l.created),
            })
        ),
    );
    // 别名那边直接问的两样：那个目录里我们放的链接（`files-ls` ＋ `files-stat` 的 `link_target`）。
    let bin = crate::control::sessions::launch::aliases::links::bin_rel();
    let _ = std::fs::create_dir_all(base.join(bin));
    std::fs::write(base.join(bin).join("ccm"), "").unwrap();
    std::os::unix::fs::symlink(
        crate::control::sessions::launch::aliases::links::target(),
        base.join(bin).join("x"),
    )
    .unwrap();
    std::os::unix::fs::symlink("elsewhere", base.join(bin).join("y")).unwrap();
    note(
        "ours",
        format!(
            "{:?}",
            crate::control::sessions::launch::aliases::links::ours(&d, &b)
        ),
    );
    note(
        "ours absent",
        format!(
            "{:?}",
            crate::control::sessions::launch::aliases::links::ours(&d, &format!("{b}/none"))
        ),
    );
    let _ = std::fs::remove_dir_all(&base);
    let got = got.join("\n").replace(&*b, "<D>");
    assert_eq!(got, DOOR_WIRE, "\n{got}");
}

const DOOR_WIRE: &str = r#"home = Ok("<D>")
peek absent = Ok(Peeked { path: "<D>/a.txt", text: None })
peek no parent = Err(Said { code: Some("refused"), said: "解析 <D>/no 失败 · 路径不存在", raw: None, data: None, written: None })
put new = Ok(("<D>/a.txt", true, true, false))
put same = Ok(("<D>/a.txt", false, false, false))
put backup = Ok(("<D>/a.txt", true, false, true))
put stale = Err(Stale("<D>/a.txt · 已被其他程序修改 · 未写入 · 刷新后再试"))
put no parent = Err(Peer(Said { code: Some("refused"), said: "解析 <D>/p/q 失败 · 路径不存在", raw: None, data: None, written: None }))
put parents = Ok(("<D>/p/q/a.txt", true, true, false))
peek present = Ok(Peeked { path: "<D>/a.txt", text: Some("two") })
stat file = Ok(Some("file"))
stat dir = Ok(Some("dir"))
stat absent = Ok(None)
mkdir = Ok(())
mkdir again = Err("写入失败 · <D>/d · 已存在")
mkdir no parent = Err("解析 <D>/x 失败 · 路径不存在")
copy = Ok(())
copy again = Err("同名 1 项")
copy dir tree = Ok(())
link = Ok(())
link again = Err("写入失败 · <D>/d/l · 已存在")
stat link = Ok(None)
rename = Ok(())
rename absent = Err("重命名失败 · 路径不存在 · <D>/d/b.txt → <D>/d/z.txt")
chmod = Ok(())
chmod absent = Err("解析 <D>/none 失败 · 路径不存在")
delete stale = Err(Stale("<D>/a.txt · 已被其他程序修改 · 未删除 · 刷新后再试"))
delete = Ok(())
delete gone = Err(Stale("<D>/a.txt 已不在 · 未删除 · 刷新后再试"))
rmdir not empty = Err(Stale("<D>/d 非空 · 此处只删空目录 · 未删除"))
remove flat dir = Err("删除失败 · <D>/d · 原因不明")
remove tree = Ok(())
remove absent = Err("读取失败 · <D>/d · 路径不存在")
mkdir empty = Ok(())
rmdir = Ok(())
rmdir gone = Err(Stale("<D>/m 已不在 · 未删除"))
edit parents = Ok("written <D>/r/s/t.txt true")
ours = Ok(["x"])
ours absent = Ok([])"#;

/// 读改写一直撞上别人在写（每一趟读完盘上又变）⇒ 试满 [`EDIT_ATTEMPTS`] 趟停下：那一句只说结局与次数，
/// 最后一次被拒那一句只在原话（`Said.raw`）里、投出去进复制详情，不进那一句。
#[cfg(unix)]
#[test]
fn an_edit_that_keeps_losing_the_race_says_so_and_keeps_the_last_word_for_the_detail() {
    let base = std::env::temp_dir().join(format!(
        "ccm-door-race-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|x| x.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&base).unwrap();
    let b = base.display().to_string();
    let d = HomeDoor(base.clone());
    let file = base.join("a.txt");
    std::fs::write(&file, "0").unwrap();
    let mut n = 0;
    let e = edit(&d, &b, "a.txt", false, false, |_| {
        n += 1;
        std::fs::write(&file, format!("other {n}")).unwrap();
        Ok(Some(format!("mine {n}")))
    })
    .expect_err("一直撞上别人写却成了");
    let (said, raw) = (e.said, e.raw);
    assert!(
        copy_core::copy_matches_with(
            "beAssets.door.editGaveUp",
            &[("attempts", &EDIT_ATTEMPTS.to_string())],
            &said
        ),
        "不是「持续变动 ×n」那一句：{said}"
    );
    let raw = raw.expect("最后一次被拒的原话没跟着走（复制详情里会没有它）");
    assert!(!said.contains(&raw), "原话进了句子：{said}");
    assert!(
        raw.contains("a.txt"),
        "跟着走的不是最后一次被拒的那一句：{raw}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// 只答家目录与读的门：家目录的线上字节原样交出（或照给的那一份拒），读照给的那一份拒；别的问一律不该走到。
struct Canned {
    home: Result<Vec<u8>, crate::common::said::Said>,
    peek: crate::common::said::Said,
}

/// 家目录照这几个字节答、读一律拒的门。
fn bytes_home(home: Vec<u8>) -> Canned {
    Canned {
        home: Ok(home),
        peek: crate::common::said::Said::from("peek-refused"),
    }
}

impl Door for Canned {
    fn home(
        &self,
        _: cmd_wire::files::HomeReq,
    ) -> Result<cmd_wire::files::FilesPathReply, crate::common::said::Said> {
        self.home.clone().map(|b| cmd_wire::files::FilesPathReply {
            path: b.as_slice().into(),
        })
    }
    fn stat(
        &self,
        _: cmd_wire::files::StatReq,
    ) -> Result<cmd_wire::files::StatReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn ls(
        &self,
        _: cmd_wire::files::LsReq,
    ) -> Result<cmd_wire::files::LsReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn peek(
        &self,
        _: cmd_wire::files::FilesPeekReq,
    ) -> Result<cmd_wire::files::FilesPeekReply, crate::common::said::Said> {
        Err(self.peek.clone())
    }
    fn put(
        &self,
        _: cmd_wire::files::FilesPutReq,
    ) -> Result<cmd_wire::files::FilesPutReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn delete(
        &self,
        _: cmd_wire::files::FilesDeleteReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn copy(
        &self,
        _: cmd_wire::files::FilesCopyReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn mkdir(
        &self,
        _: cmd_wire::files::FilesMkdirReq,
    ) -> Result<cmd_wire::files::FilesPathReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn link(
        &self,
        _: cmd_wire::files::FilesLinkReq,
    ) -> Result<cmd_wire::files::FilesPathReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn rename_to(
        &self,
        _: cmd_wire::files::FilesRenameReq,
    ) -> Result<cmd_wire::files::FilesPathReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
    fn chmod(
        &self,
        _: cmd_wire::files::FilesChmodReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, crate::common::said::Said> {
        unreachable!("只问家目录与读")
    }
}

/// 家目录名不是 UTF-8 ⇒ 门那一问照实拒（「主目录名不是合法 UTF-8」那一句），不按替换符拼出一个不存在的家；是 UTF-8 的照原样交。
#[cfg(unix)]
#[test]
fn a_home_that_is_not_utf8_is_refused_as_such_not_mangled() {
    let bad = b"/h/caf\xe9".to_vec();
    let e = home(&bytes_home(bad))
        .expect_err("非 UTF-8 的家被有损拼成了字")
        .said;
    assert!(!e.contains('\u{FFFD}'), "拒的那一句里带着替换符：{e}");
    assert!(
        copy_core::copy_matches_with("beAssets.door.homeNotUtf8", &[], &e),
        "不是「主目录名不是合法 UTF-8」那一句：{e}"
    );
    assert_eq!(
        home(&bytes_home("/h/café".as_bytes().to_vec())).as_deref(),
        Ok("/h/café")
    );
    assert!(home(&bytes_home(Vec::new())).is_err(), "说不出家却交了一个");
}

/// 问家 · 读那一步被门拒 ⇒ 门那一侧的那一份整份交回（码 · 那一句 · 原话），不只剩那一句；读改写在读那一步停下也一样。
#[test]
fn a_refused_home_or_read_hands_back_the_doors_whole_said() {
    use crate::common::said::Said;
    let refusal =
        |what: &str| Said::new("io_failed", format!("{what}-said")).and_raw(Some("EACCES"));
    let d = Canned {
        home: Err(refusal("home")),
        peek: refusal("peek"),
    };
    assert_eq!(home(&d), Err(refusal("home")), "问家那一步的码 · 原话丢了");
    assert_eq!(
        peek(&d, "/h", "a.txt").map(|p| p.path),
        Err(refusal("peek")),
        "读那一步的码 · 原话丢了"
    );
    let e = edit(&d, "/h", "a.txt", false, false, |_| {
        Ok(Some("x".to_string()))
    })
    .expect_err("读不了却改成了");
    assert_eq!(e, refusal("peek"), "读改写在读那一步停下，码 · 原话丢了");
}

/// 资产目录扫这台时问「有没有账号库」、扩展页问用户级 MCP 住哪：家名不是 UTF-8 ⇒ 照字节拼、照实带，找得到那个家底下的账号库，
/// 共用那一份也落在那个家底下（有损拼出来的那一串指不到它）。家说不出 ⇒ 没有。
#[cfg(unix)]
#[test]
fn a_library_under_a_home_that_is_not_utf8_is_found_by_its_bytes() {
    use crate::accounts::manage::mcp_share_exec::store_path_in;
    use std::os::unix::ffi::OsStrExt;
    let base = std::env::temp_dir().join(format!("ccm-door-home-bytes-{}", std::process::id()));
    let home = base.join(std::ffi::OsStr::from_bytes(b"caf\xe9"));
    let accts = crate::platform::paths::home_join(&home, relay_route_core::ACCOUNTS_DIR_REL);
    std::fs::create_dir_all(&accts).unwrap();
    std::fs::write(
        accts.join(relay_route_core::ACCOUNTS_MANIFEST_NAME),
        r#"{"version":1,"accounts":[]}"#,
    )
    .unwrap();
    let shared = crate::assets::asset_catalog::shared_mcp_at(Some(&home));
    let store = store_path_in(&home);
    let _ = std::fs::remove_dir_all(&base);
    assert!(shared, "非 UTF-8 的家底下的账号库没找到");
    assert_eq!(
        store,
        Some(crate::platform::paths::home_join(
            &home,
            relay_route_core::ACCOUNTS_MCP_REL
        ))
    );
    assert!(!crate::assets::asset_catalog::shared_mcp_at(None));
}
