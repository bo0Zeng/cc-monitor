//! 插件名单（`plugins.json`）：加 · 删 · 各种拒（拒 ⇒ 文件一个字节不变）· 路径挪走了那一行照留。家目录在临时目录里；问插件清单那一手是假的。
use super::*;
use crate::wire::spec::Tier;

const fn mk(name: &'static str) -> Feature {
    Feature {
        name,
        summary: "",
        commands: &[],
        topics: &[],
        products: &[],
        oneshots: &[],
        skills: &[],
        audience: &[],
        cardless: &[],
        hosted: None,
        flows: &[],
        tier: Tier::Core,
        needs: &[],
        start: &[],
        touches: &[],
        record_cells: None,
        need_items: None,
        relay_tap: None,
        title: None,
    }
}

const BUILT_IN: &[Feature] = &[mk("sessions")];

/// 假的问法：插件名就是路径的最后一段。
fn ask_by_file_name(p: &Path) -> Result<Manifest, crate::common::said::Said> {
    let name = p.file_name().unwrap().to_string_lossy();
    Ok(serde_json::from_str(&format!(
        r#"{{"name":"{name}","summary":"s","interface":1,"tier":"optional","needs":[],"life":"on_demand","commands":[],"topics":[],"products":[],"machine_kinds":[],"remote":null,"watch":[],"start":false,"version":"0"}}"#
    ))
    .unwrap())
}

fn ask_fails(_: &Path) -> Result<Manifest, crate::common::said::Said> {
    Err(crate::common::said::Said::with_raw(
        "问不成".into(),
        "Permission denied (os error 13)",
    ))
}

fn add(home: &Path, path: &str, ask: Ask) -> Result<PluginList, PluginsErr> {
    let own = crate::platform::fs::Own::issue_at(home);
    add_in(&own, BUILT_IN, ask, &PluginsAddReq { path: path.into() })
}

fn remove(home: &Path, name: &str) -> Result<PluginList, PluginsErr> {
    let own = crate::platform::fs::Own::issue_at(home);
    remove_in(&own, &PluginsRemoveReq { name: name.into() })
}

fn refused_said(r: Result<PluginList, PluginsErr>) -> String {
    match r {
        Err(PluginsErr::Refused(s)) => s.said,
        other => panic!("该拒却是 {other:?}"),
    }
}

fn on_disk(home: &Path) -> Option<Vec<u8>> {
    std::fs::read(home.join(DOC.rel)).ok()
}

#[test]
fn adding_records_the_name_from_the_manifest_and_returns_the_whole_list() {
    use crate::common::own_state::Read;
    let home = test_home::scratch("plugins-add");
    assert!(matches!(read_list(&home), Read::Absent));
    add(&home, "/opt/a/demo", ask_by_file_name).unwrap();
    let l = add(&home, "/opt/b/other", ask_by_file_name).unwrap();
    let names: Vec<&str> = l.plugins.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["demo", "other"]);
    match read_list(&home) {
        Read::Present(back) => assert_eq!(back, l),
        _ => panic!("写了读不回"),
    }
}

#[test]
fn every_refusal_leaves_the_file_byte_for_byte() {
    let home = test_home::scratch("plugins-refuse");
    add(&home, "/opt/a/demo", ask_by_file_name).unwrap();
    let before = on_disk(&home);
    let cases = [
        (
            add(&home, "/opt/a/demo", ask_by_file_name),
            copy_text("bePlugins.add.pathTaken", &[("path", "/opt/a/demo")]),
        ),
        (
            add(&home, "/opt/z/demo", ask_by_file_name),
            copy_text("bePlugins.add.nameTaken", &[("name", "demo")]),
        ),
        (
            add(&home, "/opt/z/sessions", ask_by_file_name),
            copy_text("bePlugins.add.nameTaken", &[("name", "sessions")]),
        ),
        (
            add(&home, "rel/demo2", ask_by_file_name),
            copy_text("bePlugins.add.relative", &[("path", "rel/demo2")]),
        ),
        (add(&home, "/opt/c/new", ask_fails), "问不成".to_string()),
        (
            remove(&home, "nope"),
            copy_text("bePlugins.remove.unknown", &[("name", "nope")]),
        ),
    ];
    for (got, want) in cases {
        assert_eq!(refused_said(got), want);
    }
    // 问不成那一形：问的那一手交的原话照带进拒的那一份（复制详情里看得到为什么）。
    match add(&home, "/opt/c/raw", ask_fails) {
        Err(PluginsErr::Refused(s)) => assert_eq!(
            (s.said.as_str(), s.raw.as_deref()),
            ("问不成", Some("Permission denied (os error 13)"))
        ),
        other => panic!("该拒却是 {other:?}"),
    }
    assert_eq!(on_disk(&home), before, "拒了却写了");
}

#[test]
fn removing_drops_that_row_and_a_moved_program_stays_listed() {
    let home = test_home::scratch("plugins-remove");
    // 那几条路径盘上都没有（假问法不看盘）：名单照留，只由 `plugins-remove` 删。
    add(&home, "/opt/gone/demo", ask_by_file_name).unwrap();
    add(&home, "/opt/gone/other", ask_by_file_name).unwrap();
    let l = remove(&home, "demo").unwrap();
    assert_eq!(l.plugins.len(), 1);
    assert_eq!(l.plugins[0].name, "other");
    assert_eq!(l.plugins[0].path, "/opt/gone/other");
}

thread_local! {
    /// 这一条判据的家目录（问的那一手是 `fn` 指针、带不进闭包，经它递）。
    static ASK_HOME: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
    /// 问的那一下家目录锁拿不拿得到：`None` ＝ 没问过。
    static LOCK_FREE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// 问了几回。
    static ASKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// 问的那一下试拿家目录锁（不等）：拿得到 ⇒ 记下、放掉；拿不到 ⇒ 记下。
fn lock_free_now() -> bool {
    let home = ASK_HOME.with(|h| h.borrow().clone()).expect("先设家目录");
    let own = crate::platform::fs::Own::issue_at(&home);
    let dir = own.home_dir().unwrap();
    own.ensure_dir(&dir).unwrap();
    let free = own.try_lock(&dir).unwrap().is_some();
    LOCK_FREE.with(|c| c.set(Some(free)));
    free
}

fn ask_probing_the_lock(p: &Path) -> Result<Manifest, crate::common::said::Said> {
    ASKED.with(|c| c.set(c.get() + 1));
    lock_free_now();
    ask_by_file_name(p)
}

/// 问的那几秒里别处加了同一路径（锁拿得到才加；拿不到不套着加：套着加会等自己放锁、卡死）。
fn ask_while_someone_adds_the_same_path(p: &Path) -> Result<Manifest, crate::common::said::Said> {
    if lock_free_now() {
        let home = ASK_HOME.with(|h| h.borrow().clone()).unwrap();
        add(&home, &p.display().to_string(), ask_by_file_name).unwrap();
    }
    ask_by_file_name(p)
}

fn at_home(home: &Path) {
    ASK_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    LOCK_FREE.with(|c| c.set(None));
    ASKED.with(|c| c.set(0));
}

#[test]
fn asking_for_the_manifest_does_not_hold_the_home_lock() {
    let home = test_home::scratch("plugins-ask-unlocked");
    at_home(&home);
    add(&home, "/opt/a/demo", ask_probing_the_lock).unwrap();
    assert_eq!(
        LOCK_FREE.with(|c| c.get()),
        Some(true),
        "起程序问清单那一下还攥着家目录锁"
    );
}

#[test]
fn a_row_added_while_asking_is_seen_under_the_lock_and_refused() {
    let home = test_home::scratch("plugins-ask-race");
    at_home(&home);
    let got = add(&home, "/opt/r/demo", ask_while_someone_adds_the_same_path);
    assert_eq!(
        LOCK_FREE.with(|c| c.get()),
        Some(true),
        "问的那一下锁不该被攥着"
    );
    assert_eq!(
        refused_said(got),
        copy_text("bePlugins.add.pathTaken", &[("path", "/opt/r/demo")])
    );
    match read_list(&home) {
        crate::common::own_state::Read::Present(l) => assert_eq!(l.plugins.len(), 1),
        _ => panic!("别处那一行该在"),
    }
}

#[test]
fn a_path_already_listed_is_refused_without_starting_the_program() {
    let home = test_home::scratch("plugins-no-ask");
    add(&home, "/opt/a/demo", ask_by_file_name).unwrap();
    at_home(&home);
    let got = add(&home, "/opt/a/demo", ask_probing_the_lock);
    assert_eq!(
        refused_said(got),
        copy_text("bePlugins.add.pathTaken", &[("path", "/opt/a/demo")])
    );
    assert_eq!(ASKED.with(|c| c.get()), 0, "路径已在还起了程序");
}
