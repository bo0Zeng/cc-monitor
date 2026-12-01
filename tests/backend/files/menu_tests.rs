//! 桌面那一份菜单成品（`files-menu`）：哪一种选中给哪几组 · 每项的字 · 灰着的为什么 · 十四件每件此刻的样子。期望照文案表的键现取。

use super::*;
use cmd_wire::files::{FileClass as C, FileKind, Gate, Gates, PreviewGate, WirePath};
use copy_core::copy_text;

fn gates() -> Gates {
    Gates {
        preview: PreviewGate::No(String::new()),
        view: None,
        edit: Gate::Cap(1),
    }
}

/// `files-ls` 的一行（菜单只读种类 · 链接 · 名字 · 门那几格；别的格照真行的形填）。
fn file(name: &str, class: C) -> LsEntry {
    let at = WirePath(format!("/x/{name}").into_bytes());
    LsEntry {
        path: at.clone(),
        name: WirePath(name.as_bytes().to_vec()),
        kind: FileKind::File,
        size: Some(1),
        size_text: None,
        mtime_secs: None,
        mtime_text: None,
        mtime_full: None,
        link_dir: None,
        link_to: None,
        class,
        type_text: String::new(),
        gates: Some(gates()),
        shown: at,
        hidden: false,
    }
}

fn dir(name: &str) -> LsEntry {
    LsEntry {
        kind: FileKind::Dir,
        size: None,
        gates: None,
        ..file(name, C::Folder)
    }
}

/// 指向目录的链接。
fn dir_link(name: &str) -> LsEntry {
    LsEntry {
        kind: FileKind::Symlink,
        link_dir: Some(true),
        gates: None,
        ..file(name, C::Folder)
    }
}

fn ask(picked: Vec<LsEntry>) -> DeskMenu {
    desk_menu(&FilesMenuReq {
        picked,
        here: Here::default(),
        plan: None,
        modes: None,
    })
}

fn items(m: &DeskMenu) -> Vec<Vec<Item>> {
    m.groups
        .iter()
        .map(|g| g.iter().map(|e| e.item).collect())
        .collect()
}

fn why(m: &DeskMenu, a: Action) -> Option<String> {
    m.act(a).expect("十四件每件一行").why.clone()
}

/// ★ 三个文件多选：三组（下载 · 复制到另一台 · 复制到另一栏｜算大小 · 改权限｜删除），字带「3 项」；改名不在表里 ⇒ 说一次只改一个。
#[test]
fn three_files_get_the_many_menu_with_counted_words() {
    let m = ask(vec![
        file("a.txt", C::Text),
        file("b.txt", C::Text),
        file("c.txt", C::Text),
    ]);
    use Action as A;
    assert_eq!(
        items(&m),
        vec![
            vec![
                Item::Act(A::Download),
                Item::Act(A::CrossCopy),
                Item::Act(A::Across)
            ],
            vec![Item::Act(A::Size), Item::Act(A::Chmod)],
            vec![Item::Act(A::Delete)],
        ]
    );
    let n = [("n", "3")];
    let texts: Vec<Vec<String>> = m
        .groups
        .iter()
        .map(|g| g.iter().map(|e| e.text.clone()).collect())
        .collect();
    assert_eq!(
        texts,
        vec![
            vec![
                copy_text("rsFilewinSelect.label.downloadMany", &n),
                copy_text("rsFilewinSelect.label.crossMany", &n),
                copy_text("rsFilewinWorkspace.drag.hint", &n),
            ],
            vec![
                copy_text("rsFilewinSize.label.size", &[]),
                copy_text("rsFilewinSelect.menu.chmod", &[]),
            ],
            vec![copy_text("rsFilewinSelect.menu.deleteMany", &n)],
        ]
    );
    assert!(m.groups.iter().flatten().all(|e| e.why.is_none()));
    assert_eq!(
        why(&m, A::Rename),
        Some(copy_text("rsFilewinSelect.refusal.renameOne", &n))
    );
    assert_eq!(why(&m, A::Download), None);
    let order: Vec<Action> = m.acts.iter().map(|s| s.action).collect();
    assert_eq!(order, Action::ALL.to_vec());
}

/// ★ 单选的那一份归某一格：删除那组前多一组，只有一项「在计划里看」，字带那一格的标题。
#[test]
fn a_planned_pick_gets_the_plan_group_before_delete() {
    let m = desk_menu(&FilesMenuReq {
        picked: vec![file("a.txt", C::Text)],
        here: Here::default(),
        plan: Some("读数那一格".into()),
        modes: None,
    });
    let g = &m.groups[m.groups.len() - 2];
    assert_eq!(
        g,
        &vec![DeskEntry {
            item: Item::InPlan,
            text: copy_text("rsFilewinPlan.menu.open", &[("title", "读数那一格")]),
            why: None,
        }]
    );
    assert_eq!(m.groups.last().unwrap()[0].item, Item::Act(Action::Delete));
    assert_eq!(
        m.groups.last().unwrap()[0].text,
        copy_text("history.menu.delete", &[])
    );
}

/// ★ 做不了的为什么：选中里有指向目录的链接 ⇒ 下载 · 复制到另一台灰着说哪几项（菜单那一项 · acts 同一句；搬运整棵不跟这种链接）；
/// 什么都没选 ⇒ 每件都说先选中一项，菜单是对这个目录的那几项。
#[test]
fn the_why_of_each_grey_one_is_written_once() {
    let m = ask(vec![dir_link("ln"), dir("docs"), file("a.txt", C::Text)]);
    let said = copy_text("rsFilewinSelect.why.dirLinkCross", &[("names", "ln")]);
    for a in [Action::Download, Action::CrossCopy] {
        let entry = m
            .groups
            .iter()
            .flatten()
            .find(|e| e.item == Item::Act(a))
            .unwrap();
        assert_eq!(entry.why, Some(said.clone()), "{a:?}");
        assert_eq!(why(&m, a), Some(said.clone()), "{a:?}");
    }

    let none = ask(vec![]);
    let first = copy_text("rsFilewinChrome.command.pickFirst", &[]);
    assert!(none
        .acts
        .iter()
        .all(|s| s.why.as_deref() == Some(first.as_str())));
    assert_eq!(
        items(&none),
        vec![
            vec![Item::Mkdir, Item::NewFile, Item::Upload],
            vec![Item::Term]
        ]
    );
    assert_eq!(
        none.groups[0][0].text,
        copy_text("rsFilewinWriteops.inline.newDir", &[])
    );
}

/// ★ 此刻做不到的：那台断着 ⇒ 除了进目录、要碰那台的都灰着说离线（对这个目录的那几项也是）；那台说做不到改权限 ⇒ 改权限说这台不支持。
#[test]
fn what_the_machine_cannot_do_now_is_greyed_with_its_reason() {
    let off = Here {
        offline: Some(Cut::Machine),
        unavailable: vec![],
    };
    let ro = Some(copy_text("link.machine.readOnly", &[]));
    let m = desk_menu(&FilesMenuReq {
        picked: vec![dir("d")],
        here: off.clone(),
        plan: None,
        modes: None,
    });
    assert_eq!(why(&m, Action::Open), None);
    assert_eq!(why(&m, Action::Rename), ro);
    let here = desk_menu(&FilesMenuReq {
        picked: vec![],
        here: off,
        plan: None,
        modes: None,
    });
    assert!(here.groups.iter().flatten().all(|e| e.why == ro));
    let no_chmod = desk_menu(&FilesMenuReq {
        picked: vec![file("a", C::Text)],
        here: Here {
            offline: None,
            unavailable: vec!["files-chmod".into()],
        },
        plan: None,
        modes: None,
    });
    assert_eq!(
        why(&no_chmod, Action::Chmod),
        Some(copy_text("rsFilewinShell.menu.unavailableHere", &[]))
    );
}

/// 表里没有这一件、而这一份本来就做不了它 ⇒ 说这一份做不了的那一句（具体的），不说「表里没有」那一句：
/// 一份二进制按回车（编辑）说编辑门那一句；指向目录的链接按下载 · 复制到另一台说「指向目录的链接不能下载或复制到另一台」那一句。
#[test]
fn a_specific_reason_wins_over_not_in_the_table() {
    let mut bin = file("a.bin", C::Archive);
    bin.gates = Some(Gates {
        edit: Gate::No("not text".into()),
        ..gates()
    });
    let m = ask(vec![bin]);
    assert!(
        !items(&m)
            .iter()
            .flatten()
            .any(|i| *i == Item::Act(Action::Edit)),
        "前提：压缩包那一种的表里没有编辑"
    );
    assert_eq!(why(&m, Action::Edit).as_deref(), Some("not text"));
    let m = ask(vec![dir_link("ln")]);
    for a in [Action::Download, Action::CrossCopy] {
        assert!(
            !items(&m).iter().flatten().any(|i| *i == Item::Act(a)),
            "前提：指向目录的链接那一种的表里没有 {a:?}"
        );
        assert_eq!(
            why(&m, a),
            Some(copy_text(
                "rsFilewinSelect.why.dirLinkCross",
                &[("names", "ln")]
            ))
        );
    }
}

/// ★ 目录下载得了、复制得到另一台（搬运整棵）：单选一个目录，第一组是 打开 · 下载 · 复制到另一台 · 复制，都不灰；
/// 多选里含目录也一样。
#[test]
fn a_dir_can_be_downloaded_and_copied_across_machines() {
    use Action as A;
    let m = ask(vec![dir("docs")]);
    assert_eq!(
        items(&m)[0],
        vec![
            Item::Act(A::Open),
            Item::Act(A::Download),
            Item::Act(A::CrossCopy),
            Item::Act(A::Copy)
        ]
    );
    assert!(m.groups.iter().flatten().all(|e| e.why.is_none()));
    assert_eq!(why(&m, A::Download), None);
    assert_eq!(why(&m, A::CrossCopy), None);
    let many = ask(vec![dir("docs"), file("a.txt", C::Text), dir("src")]);
    assert_eq!(why(&many, A::Download), None);
    assert_eq!(why(&many, A::CrossCopy), None);
}

/// 「复制到另一栏」：右键那几组只给多选，命令栏那一颗对单项照样做（寻址得到就行）⇒ 单选一份文件、一个目录，它都不灰。
#[test]
fn across_is_open_for_a_single_pick_too() {
    assert!(!items(&ask(vec![file("a.txt", C::Text)]))
        .iter()
        .flatten()
        .any(|i| *i == Item::Act(Action::Across)));
    assert_eq!(
        why(&ask(vec![file("a.txt", C::Text)]), Action::Across),
        None
    );
    assert_eq!(why(&ask(vec![dir("sub")]), Action::Across), None);
}

/// 带着逐项读回来的权限位问 ⇒ 改权限框的标题 · 底下那一行 · 预填随菜单交（手机那一框同一份字）。
fn chmod_of(picked: Vec<LsEntry>, modes: Vec<Option<u32>>) -> Option<ChmodAsk> {
    desk_menu(&FilesMenuReq {
        picked,
        here: Here::default(),
        plan: None,
        modes: Some(modes),
    })
    .chmod
}

/// ★ 改权限框三形：各项一样 ⇒ 说现值、预填；不一样 ⇒ 说不一样、不预填；有一项读不到 ⇒ 说读不到、不预填。
/// 一项 ⇒ 标题带名字；几项 ⇒ 按件数。没给 `modes` · 那台做不到改权限 ⇒ 不交。
#[test]
fn the_chmod_box_rides_on_the_menu_when_modes_are_given() {
    let one = chmod_of(vec![file("a.sh", C::Text)], vec![Some(0o644)]).expect("一项给了现值却没交");
    assert_eq!(
        one,
        ChmodAsk {
            title: copy_text("rsFilewinWriteops.heading.chmodOne", &[("name", "a.sh")]),
            line: copy_text("rsFilewinWriteops.mode.now", &[("mode", "644")]),
            prefill: Some("644".into()),
        }
    );
    let many = |modes| chmod_of(vec![file("a", C::Text), dir("d")], modes).expect("几项没交");
    let mixed = many(vec![Some(0o644), Some(0o755)]);
    assert_eq!(
        mixed.title,
        copy_text("rsFilewinSelect.label.chmodMany", &[("n", "2")])
    );
    assert_eq!(mixed.line, copy_text("rsFilewinWriteops.mode.mixed", &[]));
    assert_eq!(mixed.prefill, None);
    let gone = many(vec![Some(0o644), None]);
    assert_eq!(
        gone.line,
        copy_text("rsFilewinWriteops.mode.unreadable", &[])
    );
    assert_eq!(gone.prefill, None);

    assert_eq!(
        ask(vec![file("a", C::Text)]).chmod,
        None,
        "没给 modes 却交了"
    );
    let cannot = desk_menu(&FilesMenuReq {
        picked: vec![file("a", C::Text)],
        here: Here {
            offline: None,
            unavailable: vec!["files-chmod".into()],
        },
        plan: None,
        modes: Some(vec![Some(0o644)]),
    });
    assert_eq!(cannot.chmod, None, "改权限做不了却交了框");
}

/// ★ 「复制为」的缺省名：文件「副本」插在扩展名前（`a.tar.gz` 只拆最后一个点）；没有点 · 点打头 · 目录接在整个名字后；多选不交。
#[test]
fn the_copy_as_name_keeps_the_extension_last() {
    let named = |stem: &str, ext: &str| {
        format!(
            "{}{ext}",
            copy_text("rsFilewinCopy.suggest.name", &[("stem", stem)])
        )
    };
    let of = |e: LsEntry| ask(vec![e]).copy_as;
    // 期望手写：「副本」紧贴扩展名、中间没有空格。
    assert_eq!(of(file("n1.txt", C::Text)).as_deref(), Some("n1 副本.txt"));
    assert_eq!(
        of(file("a.tar.gz", C::Archive)),
        Some(named("a.tar", ".gz"))
    );
    assert_eq!(of(file("Makefile", C::Text)), Some(named("Makefile", "")));
    assert_eq!(of(file(".bashrc", C::Text)), Some(named(".bashrc", "")));
    assert_eq!(of(dir("v1.2")), Some(named("v1.2", "")));
    assert_eq!(
        ask(vec![file("a", C::Text), file("b", C::Text)]).copy_as,
        None
    );
    assert_eq!(ask(vec![]).copy_as, None);
}
