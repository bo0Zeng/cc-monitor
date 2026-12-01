use super::*;
use crate::source::parent_dir;
use crate::source::Row;

/// 判据读目录视图状态用的那几件（生产那一份里没有它们；本模块挂在 `shell` 底下，读得到私有字段）。
impl FileWindow {
    /// 不带种子建一个目录视图，并当场列一趟。
    pub(crate) fn new(source: Source, cwd: String, rt: Option<tokio::runtime::Handle>) -> Self {
        let w = Self::seeded(source, cwd, rt, Vec::<Listed>::new());
        w.reload();
        w
    }

    /// 现在高亮着哪一行的名字（`None` = 没有）。
    pub(crate) fn reveal_name(&self) -> Option<&str> {
        self.reveal.as_ref().map(|r| r.name.as_str())
    }

    /// 关整个窗口时会打断的头一件：手上那一份（没改过的文本不算）· 「进度」表里还在跑的那几趟。
    pub(crate) fn work_reason(&self) -> Option<String> {
        self.held_reason()
            .or_else(|| self.progress.running_titles().into_iter().next())
    }

    /// 摆着的框里那一句「为什么没做成」。
    pub(crate) fn prompt_error(&self) -> Option<String> {
        self.prompt_failure().map(|f| f.said)
    }

    /// 地址栏现在是不是在手输。
    pub(crate) fn address_editing(&self) -> Option<&str> {
        self.addr_edit.as_deref()
    }

    /// 正摆着的那个框（改名 · 新建 · 改权限）。
    pub(crate) fn write_prompt(&self) -> Option<&WritePrompt> {
        self.write_prompt.as_ref()
    }

    /// 同 [`Self::write_prompt`]，可改（就地那一格里正在编辑的字）。
    pub(crate) fn write_prompt_mut(&mut self) -> Option<&mut WritePrompt> {
        self.write_prompt.as_mut()
    }

    /// 就地那一趟当作已发出、带着 `f` 回来（下一帧 `settle_inline` 收）。
    pub(crate) fn land_inline_failure(&mut self, f: crate::source::Failed) {
        self.inline_busy = true;
        self.inline_gen += 1;
        *self.inline_done.lock().unwrap() = Some((self.inline_gen, Err(f)));
    }

    /// 再 Ctrl 点上这几个名字（选中态本体那一口，同点击走的那一个）。
    pub(crate) fn pick_also(&mut self, names: &[&str]) {
        let rows = self.listing.rows.lock().unwrap().clone();
        for n in names {
            if let Some(k) = rows.iter().position(|r| r.name == *n) {
                self.selection.click(&rows, k, egui::Modifiers::COMMAND);
            }
        }
    }

    /// 打开着的那一份（可改：摆「盘上被改过」那一形用）。
    pub(crate) fn editing_mut(&mut self) -> Option<&mut crate::editor::Pane> {
        self.editing.as_mut()
    }

    /// 编辑框里那些字（替敲键改它；编辑面那个 `TextEdit` 直接拿 `Pane::text`，是同一个 `String`）。
    pub(crate) fn editing_text_mut(&mut self) -> Option<&mut String> {
        self.editing.as_mut().map(|p| &mut p.text)
    }

    /// 关窗那一问摆着吗。
    pub(crate) fn asking_discard(&self) -> bool {
        self.asking_discard
    }

    /// 编辑面查找栏那一格（界面直接拿 `Pane::find`，是同一格）。没开编辑面 ⇒ `None`。
    pub(crate) fn find_bar_mut(&mut self) -> Option<&mut crate::editor::FindBar> {
        self.editing.as_mut().map(|p| &mut p.find)
    }

    /// 摆着的那个右键菜单。
    pub(crate) fn menu(&self) -> Option<&MenuAt> {
        self.menu.as_ref()
    }

    /// 搜索范围：`true` ＝ 整台机器，`false` ＝ 当前目录以下（界面上是状态行那个下拉）。
    pub(crate) fn set_search_whole(&mut self, on: bool) {
        self.search_whole = on;
    }

    /// 按内容搜那个框里的字（生产那一侧直接改字段）。
    pub(crate) fn set_grep_query(&mut self, q: &str) {
        self.search_content = true;
        self.grep_query = q.to_string();
    }

    /// 搜索框里现在是什么。
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// 正摆着的那个「复制为」框。
    pub(crate) fn copy_prompt(&self) -> Option<&CopyPrompt> {
        self.copy_prompt.as_ref()
    }

    /// 系统存盘框开着时要下的那一项。
    pub(crate) fn pull_want(&self) -> Option<&(Vec<u8>, String)> {
        self.pull_want.as_ref()
    }
}

/// 真窗口在第一帧上写下的字体裁决（`window` 里的 `FONT_VERDICT`），真开窗的判据读回来。
#[cfg(not(windows))]
fn font_verdict() -> Option<FontState> {
    FONT_VERDICT.lock().unwrap().clone()
}

/// 合成那台远端的名字（窗口只拿名字；名字由本机后端的机器表算，判据在后端 `machines_tests`）。
fn synth_cfg(label: &str) -> String {
    String::from(label)
}

/// 实景台架那两份 worker 与它们的父判据**共用的**那台合成远端的名字。
///
/// 🔴 抽成一个常量是承重的：父判据拿它算出期望的窗口标题、worker 拿它开窗，
/// 两处各写一份字面量时「标题里含那个名字」这一比会在两处一起改错时**恒真**。
#[cfg(not(windows))]
const XVFB_ORIGIN: &str = "xvfb-origin";

fn names(w: &FileWindow) -> Vec<String> {
    w.listing
        .rows
        .lock()
        .unwrap()
        .iter()
        .map(|r| r.name.clone())
        .collect()
}

/// 远端源拿不到运行时就**出声**，不假装列了个空目录。
#[test]
fn a_remote_window_without_a_runtime_says_so_instead_of_showing_an_empty_dir() {
    let w = FileWindow::new(
        Source::remote(synth_cfg("synthetic-origin")),
        "/tmp".into(),
        None,
    );
    assert!(w.listing.rows.lock().unwrap().is_empty());
    let e = w.listing.error.lock().unwrap().clone();
    assert!(e.is_some(), "没有运行时却没报错 —— 那是静默的空列表");
}

/// `Source::label()` 是窗口标题的来源：远端那一侧就是它配置里的名字。
#[test]
fn a_remote_source_is_titled_by_its_label() {
    assert_eq!(Source::remote(synth_cfg("tagged")).label(), "tagged");
    // 「`label` 为空时回退到 `host`」那一半是拨号核心 `Host::name` 的契约：
    //   后端 `machines_tests::every_row_carries_the_name_the_backend_computed` 钉。
}

// ════════════════════════════════════════════════════════════════════════
// 第二刀 · ② 那条链：**列它的目录 → 能往下走 → 退得回来**
// ════════════════════════════════════════════════════════════════════════

/// 🔴 **「能往下走、退得回来」这件事有判据了。**
///
/// # ⚠ 买不到「进去之后列的是 `sub` 的内容」那一格读数
///
/// 窗口只看远端，而远端列目录**跑不了真的**（本仓红线不许起真连接）⇒「进去之后列的是 `sub` 的内容，
/// 不是上一层留下的」那一格的**读数买不到**。
///
/// ⇒ 换成 [`FileWindow::seeded`]（那个构造器正是为「屏幕上先有行」存在的），
/// 本条钉的是**换目录这件事本身**：点开一个目录 ⇒ `cwd` 换成那一行的路径；
/// 退一级 ⇒ `cwd` 换回来（`parent_dir` 那条纯函数有自己的判据，住 `source_tests`）。
/// ⚠ 「换了目录上一屏要被清掉」由 `changing_directory_clears_the_previous_rows_...`
/// 单独钉 —— 别读成本条还在判列表内容。
#[test]
fn double_clicking_a_directory_walks_into_it_and_up_walks_back() {
    let mut w = remote_window_with_rows("/srv/data", vec![dir_row("sub"), file_row("f.txt")]);
    assert_eq!(names(&w), vec!["sub", "f.txt"]);

    // `sub` 是第 0 行（目录在前）。点开它。
    assert!(w.activate(0), "点开一个目录却没换目录");
    assert_eq!(w.cwd, "/srv/data/sub");

    // 退回上一级。
    w.navigate_up();
    assert_eq!(w.cwd, "/srv/data");
}

/// 指向目录的链接（`/bin` 这一形）：双击与回车都进得去；指向文件的链接照旧不进。
#[test]
fn a_symlink_to_a_directory_walks_in_on_activate_and_enter() {
    let window = || {
        let link = |name: &str, to_dir: bool| crate::source::Listed {
            link: true,
            link_dir: to_dir,
            class: if to_dir {
                cmd_wire::files::FileClass::Folder
            } else {
                cmd_wire::files::FileClass::Other
            },
            ..crate::source::Listed::plain(file_row(name))
        };
        FileWindow::seeded(
            Source::remote(synth_cfg("r")),
            "/srv/data".to_string(),
            None,
            vec![link("bin", true), link("conf", false)],
        )
    };
    let mut w = window();
    assert!(!w.activate(1), "指向文件的链接被当成目录进了");
    assert_eq!(w.cwd, "/srv/data");
    assert!(w.activate(0), "双击指向目录的链接没进去");
    assert_eq!(w.cwd, "/srv/data/bin");
    // 回车：光标落在第一行再按 Enter。
    let mut w = window();
    w.apply_intent(
        crate::select::Intent::Edge {
            end: false,
            extend: false,
        },
        0.0,
        None,
    );
    crate::find::testing::seed_menu(&mut w);
    assert!(
        w.apply_intent(crate::select::Intent::Open, 0.0, None),
        "回车没进去：{:?}",
        w.key_notice()
    );
    assert_eq!(w.cwd, "/srv/data/bin");
}

/// 点一个**文件**：什么都不做。
///
/// ⚠ 这不是「还没做完」的占位 —— 文件那一侧（预览/编辑/下载）明确不做，
/// 而「点了文件把 cwd 换成那个文件的路径」会让下一趟 `read_dir` 报错，
/// 屏幕上出现一条莫名其妙的红字。⇒ 明确的不动。
#[test]
fn clicking_a_file_does_nothing_rather_than_cd_into_it() {
    let mut w = remote_window_with_rows("/srv/data", vec![dir_row("sub"), file_row("f.txt")]);
    let before = w.cwd.clone();
    // 第 1 行是 `f.txt`（目录在前 ⇒ 第 0 行是 `sub`）。
    assert!(!w.activate(1), "点文件竟然换了目录");
    assert_eq!(w.cwd, before);
    assert!(w.listing.error.lock().unwrap().is_none());
    // 越界也不许 panic（列表随时可能刚被刷短）。
    assert!(!w.activate(999));
}

/// 到顶了就停住 —— 不许一路 `..` 走出文件系统。
#[test]
fn walking_up_from_the_top_stays_at_the_top() {
    assert_eq!(parent_dir("/"), "/");
    assert_eq!(parent_dir("/a"), "/");

    let mut w = FileWindow::new(Source::remote(synth_cfg("r")), "/".into(), None);
    w.navigate_up();
    assert_eq!(w.cwd, "/", "从根再往上走，路径变了");
}

/// 🔴 **换目录必须把上一个目录的行清掉。**
///
/// 失效形状是真的：远端 A 慢、B 快 ⇒ 路径栏写着 B、列表里是 A 的文件，
/// 而用户会对着 B 的路径删 A 的东西。
#[test]
fn changing_directory_clears_the_previous_rows_instead_of_leaving_them_up() {
    // 起点是**先播好的一屏** ⇒ 列表非空；再换一个目录（没有运行时 ⇒ 列不出来）。
    // 本条要的从来只是「屏幕上先有行」⇒ 用 `seeded`。
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    assert!(!w.listing.rows.lock().unwrap().is_empty());

    w.navigate_to("/somewhere/else".into());
    assert!(
        w.listing.rows.lock().unwrap().is_empty(),
        "换了目录还留着上一个目录的 {} 行",
        w.listing.rows.lock().unwrap().len()
    );
    assert!(
        w.listing.error.lock().unwrap().is_some(),
        "列不出来却既没有行也没有错 —— 那是静默的空目录"
    );
}

/// 🔴 **迟到的那一份不许盖掉新目录的内容。**
///
/// 判 [`store_if_current`] 本体（它正是生产那条路上**唯一**写 `rows` 的地方）：
/// 号对 ⇒ 落盘、回 `true`；号过期 ⇒ 丢掉、回 `false`，而且**一个字节都不改**。
#[test]
fn a_late_answer_from_the_directory_we_left_is_thrown_away() {
    let l = Listing::default();
    let row = |n: &str| {
        Listed::plain(Row {
            name: n.to_string(),
            path: format!("/x/{n}"),
            is_dir: false,
            size: 0,
            lossy_name: false,
        })
    };

    // A 出发（拿到号 0）。
    let a = l.start();
    // 人在 A 回来之前换到了 B。
    l.invalidate();
    let b = l.start();
    assert_ne!(a, b, "换目录之后号没变 —— 那这条判据与生产都在空转");

    // B 先回来。
    assert!(l.inflight.load(std::sync::atomic::Ordering::SeqCst) > 0);
    assert!(store_if_current(&l, b, Ok(vec![row("from-B")])));
    // A 迟到。
    assert!(
        !store_if_current(&l, a, Ok(vec![row("from-A")])),
        "过期的那一份居然落盘了"
    );

    // 相等断言：盘上只有 B 的东西。
    assert_eq!(
        l.rows
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.name.clone())
            .collect::<Vec<_>>(),
        vec!["from-B".to_string()]
    );
    // 在飞数收干净了 ⇒ 转圈图标不会永远转着。
    assert!(!l.is_loading(), "两趟都回来了，还说在加载");
}

/// 反空真：号对的时候它**真的**会落盘（否则上面那条「回 false」毫无意义）。
#[test]
fn the_epoch_guard_is_not_just_refusing_everything() {
    let l = Listing::default();
    let mine = l.start();
    assert!(store_if_current(&l, mine, Ok(Vec::new())));
    assert!(l.error.lock().unwrap().is_none());

    let mine = l.start();
    assert!(store_if_current(&l, mine, Err("炸了".into())));
    assert_eq!(
        l.error.lock().unwrap().clone().map(|f| f.said),
        Some("炸了".to_string())
    );
}

/// 「正在列」这件事要看得见 —— 否则远端慢的时候屏幕上是一个空列表，
/// 与「这个目录真的是空的」长得一模一样。
#[test]
fn a_listing_in_flight_is_visible_as_loading() {
    let l = Listing::default();
    assert!(!l.is_loading());
    let mine = l.start();
    assert!(l.is_loading(), "开了一趟却不说在加载");
    store_if_current(&l, mine, Ok(Vec::new()));
    assert!(!l.is_loading());
}

// ════════════════════════════════════════════════════════════════════════
// 第二刀 · ③ `§5.4d` 在窗口这一侧接得上吗
// ════════════════════════════════════════════════════════════════════════

/// 拖进来的本机路径 → 一组上传：**落点就是当前目录**，那一组记的是这一台（断开那一行写它）。
#[test]
fn dropped_paths_become_one_upload_group_into_the_current_directory() {
    let here = Source::remote(synth_cfg("r"));
    let job = crate::transfer::upload_job(
        &here.origin(),
        &["/home/u/a.txt".to_string(), "/home/u/dir/b.bin".to_string()],
        "/srv/data",
        None,
    )
    .unwrap();
    assert_eq!(job.machine, cmd_wire::Machine::named(here.label()));
    let cmd_wire::files::batch::BatchOrder::TransferCopy(req) = job.order else {
        panic!("上传那一组不是两台之间搬");
    };
    assert_eq!(req.to_dir, cmd_wire::files::WirePath::from("/srv/data"));
    assert_eq!(req.items.len(), 2);
}

/// 接不上就**出声**：没有运行时 ⇒ 不许静默吞掉一摞文件。
#[test]
fn a_drop_with_no_runtime_says_so_instead_of_swallowing_the_files() {
    let mut w = FileWindow::new(Source::remote(synth_cfg("r")), "/srv/data".into(), None);
    *w.listing.error.lock().unwrap() = None;
    assert!(
        !w.start_drop(&["/home/u/a.txt".to_string()], None),
        "没有运行时却说起得来"
    );
    assert!(
        w.listing.error.lock().unwrap().is_some(),
        "一摞文件被吞了，屏幕上一句话都没有"
    );
}

/// 传完一趟要重列目录（新文件得出现），而且**只重列一次**。
#[test]
fn finishing_a_drop_round_triggers_exactly_one_reload() {
    // ⚠ 本条要的只是「有一个窗口」⇒ 用 `seeded`。
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    assert!(!w.settle_trips(), "一趟都没跑却说要重列");
    let (_, up) = adopt_upload(&mut w);
    assert!(!w.settle_trips(), "还在传就重列了");
    ended(
        &up,
        &[cmd_wire::files::batch::ItemState::Done],
        "已上传 1 项",
    );
    assert!(w.settle_trips(), "跑完一趟却不重列");
    assert!(!w.settle_trips(), "同一趟重列了第二次");
}

// ════════════════════════════════════════════════════════════════════════
// 第三刀 · 零流量复制在窗口这一侧接得上吗
// ════════════════════════════════════════════════════════════════════════

/// 造一个「看着某个远端目录、列表里有几行」的窗口。**不起连接**
/// （`host` 是 `.invalid`，而且这几条一次 `reload` 都不触发远端那一支）。
/// 手上那一屏补上合成后端给的种类与门（照真列表那样）。
fn gate_all(w: &FileWindow) {
    for r in w.listing.rows.lock().unwrap().iter_mut() {
        *r = crate::find::testing::gated(r.clone());
    }
}

fn remote_window_with_rows(cwd: &str, rows: Vec<Row>) -> FileWindow {
    let mut w = FileWindow::seeded(Source::remote(synth_cfg("r")), cwd.to_string(), None, rows);
    gate_all(&w);
    *w.listing.error.lock().unwrap() = None;
    w.tally = crate::rows::RenderTally::default();
    w
}

fn file_row(name: &str) -> Row {
    Row {
        name: name.to_string(),
        path: format!("/srv/data/{name}"),
        is_dir: false,
        size: 9,
        lossy_name: false,
    }
}

/// 只选中第 `i` 行（键盘那一路：Home 到第 0 行，再往下走 `i` 步）。
fn pick_row(w: &mut FileWindow, i: usize) {
    w.apply_intent(
        crate::select::Intent::Edge {
            end: false,
            extend: false,
        },
        0.0,
        None,
    );
    for _ in 0..i {
        w.apply_intent(
            crate::select::Intent::Step {
                by: 1,
                extend: false,
            },
            0.0,
            None,
        );
    }
}

/// 真走一趟右键菜单：右键名字是 `row_name` 的那一行 ⇒ 菜单摆出来 ⇒ 真点菜单上写着 `label` 的那一项。
fn menu_pick(ctx: &egui::Context, w: &mut FileWindow, row_name: &str, label: &str) {
    let mut t = 0.0;
    let mut paint = |w: &mut FileWindow, ev: Vec<egui::Event>| {
        t += 0.1;
        crate::copy::testing::painted_text(ctx, egui::vec2(1280.0, 800.0), t, ev, |ui| {
            w.frame_body(ui)
        })
    };
    let _ = paint(w, Vec::new());
    let painted = paint(w, Vec::new());
    let at = crate::copy::testing::rects_of(&painted, row_name);
    assert_eq!(at.len(), 1, "这一帧上没有那一行「{row_name}」：{painted:?}");
    let pos = at[0].center();
    let _ = paint(w, vec![egui::Event::PointerMoved(pos)]);
    let right = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    let _ = paint(w, vec![right(true), right(false)]);
    // 菜单照本机后端那一份成品摆：等它回来（一帧一帧跑）。
    for _ in guard_core::wall::rounds() {
        if w.menu().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        let _ = paint(w, Vec::new());
    }
    assert!(w.menu().is_some(), "右键那一行没摆出菜单");
    let painted = paint(w, Vec::new());
    let items = crate::copy::testing::rects_of(&painted, label);
    assert_eq!(items.len(), 1, "菜单上没有「{label}」：{painted:?}");
    let at = items[0].center();
    let _ = paint(w, vec![egui::Event::PointerMoved(at)]);
    let _ = paint(w, crate::rows::testing::click_at(at));
}

/// 🔴 菜单 / 键盘那一下「复制」→ 窗口摆出「复制为」框，摆的是选中的那一行。
#[test]
fn a_copy_from_the_menu_puts_up_the_rename_box_for_that_row() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin"), file_row("b.bin")]);
    assert!(w.copy_prompt().is_none(), "什么都没点就摆出了框");
    assert!(
        !crate::find::testing::perform_now(&mut w, crate::select::Action::Copy),
        "没选中却说摆出来了"
    );

    pick_row(&mut w, 1);
    assert!(
        crate::find::testing::perform_now(&mut w, crate::select::Action::Copy),
        "第 1 行的复制点了，框却没摆出来"
    );
    let p = w.copy_prompt().expect("框不见了");
    // 相等断言，逐项：摆的是**那一行**、目标落在**当前目录**、缺省名「副本」插在扩展名前面。
    assert_eq!(p.from, "/srv/data/b.bin");
    assert_eq!(p.src_name, "b.bin");
    assert_eq!(p.dir, "/srv/data");
    assert_eq!(p.new_name, "b 副本.bin");
}

/// 目录 · 有损名 · 越界下标 —— 三档都**不摆框**（第二道闸，防「按钮没了、调用还在」）。
#[test]
fn directories_lossy_names_and_out_of_range_rows_put_up_nothing() {
    let dir = Row {
        name: "adir".into(),
        path: "/srv/data/adir".into(),
        is_dir: true,
        size: 0,
        lossy_name: false,
    };
    let lossy = Row {
        name: "\u{FFFD}odd".into(),
        path: "/srv/data/\u{FFFD}odd".into(),
        is_dir: false,
        size: 1,
        lossy_name: true,
    };
    let mut w = remote_window_with_rows("/srv/data", vec![dir, lossy]);
    // 有损名那一行做不做得了只照成品（`perform` 那一道，本机后端照原行判）；`begin_copy` 自己不再判。
    assert!(!w.begin_copy(99), "越界下标也摆出了框（或者 panic 了）");
    assert!(w.copy_prompt().is_none());
    // 目录**摆得出**「复制为」框了（后端 `recursive: true`），框里记着「源是目录」
    //   ⇒ 那一趟线上与文件同形，后端按源判、整棵复制（`workspace_tests::copy_across_takes_the_whole_selection_and_a_directory_goes_recursive`）。
    assert!(w.begin_copy(0), "目录摆不出「复制为」框");
    assert!(
        w.copy_prompt().is_some_and(|p| p.is_dir),
        "目录那一件没标成目录"
    );
}

/// 「复制为」框里敲的名字窗口不判（空 · 带 `/` · 与源同名都由那台判，`single`）：每一个都走到「起一组」那一步
/// （这个窗口没有运行时 ⇒ 停在那一支、说那一句、框留着）。
#[test]
fn the_copy_box_hands_any_typed_name_to_the_far_side() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    pick_row(&mut w, 0);
    assert!(crate::find::testing::perform_now(
        &mut w,
        crate::select::Action::Copy
    ));
    for typed in ["", "   ", "sub/a.bin", "a.bin", "a.bin.copy"] {
        w.copy_prompt.as_mut().unwrap().new_name = typed.to_string();
        assert!(!w.confirm_copy(None), "没有运行时却说起得来");
        let e = w.prompt_error().expect("没出声");
        assert!(no_runtime(&e), "「{typed}」在窗口这一侧就被挡了：{e}");
        assert!(w.copy_prompt().is_some(), "没起来，框却收掉了");
    }
    w.cancel_copy();
    assert!(w.copy_prompt().is_none());
}

// ════════════════════════════════════════════════════════════════════════
// 🔴**实景**：那条路走完之后，窗口真的起来了
// ════════════════════════════════════════════════════════════════════════
//
// # 这一格此前记的是「判不了」，而那个判断**框大了一格**
//
// 「那个 egui 窗口真的出现在屏幕上 —— **判不动**。
// 本机没有图形会话 ⇒ `eframe::run_native` 在这台机器上必然失败。
// **缺一台有图形会话的机器。**」而同一份文件的 `§八` 那四趟读数
// （17 945 帧 / 29 秒）**本来就是在 Xvfb 上打的** —— 「有画面的机器」一直在手上。
//
// ⇒ 本段把「窗口真的被 X 服务器映射出来了」变成判据。台架与它逐格买不到什么
// 住 `xvfb_rig` 那份文件的头注（真 GPU / 字体回落 / DPI / 合成器 **四样都买不到**）。
//
// # 🔴 这一段刻意分成三条判据，各钉一件
//
// | 判据 | 它钉的那一形 | 少了它会怎样 |
// |---|---|---|
// | `the_native_window_really_comes_up_on_a_real_graphics_session` | 有画面的机器上，那条路真的把一个窗口摆到屏幕上，而且事件循环干净退出 | 「起不来」与「起来了」分不开 |
// | `a_window_that_cannot_come_up_comes_back_as_a_reason_not_a_silent_ok` | **阴性对照**：没有 X 服务器时那条路回的是一句**非空的原因** | 上一条可能恒真（一条永远回 `Ok` 的假实现照样绿） |
// | `opening_a_window_again_is_a_new_process_and_it_really_comes_up` | 🔴**第二趟、第三趟开窗都成功**（一趟一个进程，pid 互不相同） | 那正是旧形态的病：第二趟被一个**进程级**标志挡回去，而且此前是静默的 |
//
// ⚠ 前两条各跑一趟自己的子进程；第三条要**三趟**，而第一条用的就是那三趟里的头一趟
// （`scenario_trips` / `scenario_a`）—— 理由是 winit 一个进程只许一个事件循环，
// 一趟子进程只量得到一趟实景开窗 ⇒ 「第二趟开窗」在实景里的量法只能是再起一个进程。
// 🔴 那一条的头注里留着旧那条性质（「同进程第二趟不许是静默成功」）为什么退役。

/// 这个窗口在窗口树里的认法：标题里那几个字。
///
/// ⚠ 刻意**不**跟生产那句标题逐字对：那是把一段文案抄成第二份。
/// 判「是不是我们这个窗口」靠 `Source::label()`（生产那个函数）在标题里出现。
#[cfg(not(windows))]
const WINDOW_NEEDLE: &str = XVFB_ORIGIN;

/// 等一条线程上的 `run_native` 收场，回 `(裁决, 原因)`。
///
/// 🔴 **裁决是四态不是两态**：`ok` / `err` / `panic` / `timeout`。
/// 合成两态就会把「那条线程炸了」与「它规规矩矩回了个错」揉在一起，
/// 而那两样在「上层接不接得住」这件事上不一样：`Err` 装得下一句话，
/// panic 只落在那条线程的 stderr 上。
#[cfg(not(windows))]
fn join_verdict(
    h: std::thread::JoinHandle<Result<(), copy_core::said::Said>>,
) -> (&'static str, String) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(h.join());
    });
    match rx.recv_timeout(guard_core::wall::CEILING) {
        Ok(Ok(Ok(()))) => ("ok", String::new()),
        Ok(Ok(Err(e))) => ("err", e.logged()),
        Ok(Err(p)) => {
            let why = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_string()))
                .unwrap_or_default();
            ("panic", why)
        }
        Err(_) => ("timeout", String::new()),
    }
}

/// **实景工作面**：在一台真 X 服务器上把这个窗口开起来，量那几样东西。
///
/// ⚠ 它挂着 `#[ignore]` —— 平时 `cargo test` 里它是 `ignored`（终端上看得见，
/// 不会冒充一条绿），只由它的父判据在**自己一个子进程**里点起来。
#[cfg(not(windows))]
#[test]
#[ignore = "实景工作面：由 the_native_window_really_comes_up_on_a_real_graphics_session 在它自己的进程里点起来"]
fn xvfb_worker_opens_a_real_window() {
    use crate::rows::testing::xvfb;
    let display = xvfb::child_display();
    // 🔴 **种子是合成的几行**：窗口只看远端，没有本机目录树那一侧。
    //    ⚠ 这**不减读数**：`open_detached_seeded` 从来就不列目录（种子是给它的），
    //      这一格买的是「窗口真的起来了 ＋ 标题 ＋ 几何 ＋ 循环干净退出」。
    let cwd = "/srv/xvfb-open".to_string();
    let rows = vec![dir_row("sub"), file_row("f.txt")];
    xvfb::emit("a.seed_rows", rows.len());

    // 🔴**印出自己的 pid**：「一趟一个进程」那条判据靠它做反空真锚
    //    （三趟的 pid 互不相同 ⇒ 那三份读数真是三个进程各自量的，
    //     不是同一趟输出被读了三遍）。
    xvfb::emit("a.pid", std::process::id());
    let h = open_detached_seeded(
        Source::remote(synth_cfg(XVFB_ORIGIN)),
        cwd.clone(),
        None,
        None,
        crate::find::testing::shown_of(&rows),
        None,
        None,
        Vec::new(),
        None,
        Some(crate::theme::testing::default_theme()),
    );

    let ids = xvfb::wait_for_windows(&display, WINDOW_NEEDLE);
    xvfb::emit("a.window_count", ids.len());
    if let Some(id) = ids.first() {
        xvfb::emit(
            "a.window_name",
            xvfb::xdotool_on(&display, &["getwindowname", id]).unwrap_or_default(),
        );
        match xvfb::geometry(&display, id) {
            Ok(g) => {
                xvfb::emit("a.window_w", g.w);
                xvfb::emit("a.window_h", g.h);
            }
            Err(e) => xvfb::emit("a.window_w", format!("几何问不到：{e}")),
        }
        // 字体在后台载入：等这扇窗复核过再关（下面读的正是那份裁决）。
        for () in guard_core::wall::rounds() {
            if matches!(font_verdict(), Some(FontState::Checked(_))) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // 🔴〔X1 2026-09-24 修根因〕关窗改成**像窗口管理器那样请它关**
        //    （`WM_DELETE_WINDOW`，住 `xvfb::close_like_a_wm`），不再 `xdotool windowclose`。
        //
        // # 🪦 上一版这里的登记（2026-09-21「满盘约 1/4 在飘」）是怎么结案的
        //
        // 上一版逐字登记了两句互相矛盾的话，并明说「没有读数能判哪句对」：
        // 「`windowclose` 走的是协议消息（优雅）」对「失效链第一步是硬销毁」。
        // 后来读了 `xprop` 看到 winit 列了 `WM_DELETE_WINDOW`，
        // 于是**推断** `windowclose` 发的是 ClientMessage、判「硬销毁」不成立。
        // 🔴 **那条推断是错的** —— 它推的是 xdotool 的实现，没量 xdotool 实际发了什么。
        // X1 现打：拿 `xev`（它也列了 `WM_DELETE_WINDOW`）当靶子跑本机那版
        // `xdotool windowclose`（3.20160805），`xev` 收到的是 `UnmapNotify` ＋ `DestroyNotify`，
        // **零条 ClientMessage** ⇒ **它是 `XDestroyWindow`，硬销毁。**
        //
        // 硬销毁之后逐趟分类（本工作面单跑，各 80 趟，读数全文住「Xvfb 抖动」）：
        // **干净退出 0/240 · 线程 panic（进程活着，上一版父判据放行）≈ 九成 ·
        // 进程 abort（父判据红）≈ 一成**，环境负载 ~50 与加压到 ~108 两档红率不可分
        // （8/80 · 10/80 · 8/80）⇒ **不是负载下的时序，是台架那一锤本身每趟都弄坏 winit**；
        // 「抖」的只是那一下 panic 落在 winit 持锁的那一段（⇒ 毒锁 ⇒ 析构再 panic ⇒ abort）
        // 还是不持锁的那一段（⇒ 只是线程 panic）。
        //
        // ⇒ 读数 `a.close_sent` 是这一条消息**服务器收下了**（不是窗口已经关了；
        //   关没关干净由下面 `a.run_native` 说了算，父判据判它恒为 `ok`）。
        xvfb::emit(
            "a.close_sent",
            match xvfb::close_like_a_wm(&display, id) {
                Ok(()) => "ok".to_string(),
                Err(e) => e.replace('\n', " "),
            },
        );
    }
    let (verdict, why) = join_verdict(h);
    xvfb::emit("a.run_native", verdict);
    xvfb::emit("a.reason_len", why.chars().count());
    xvfb::emit("a.reason", why.replace('\n', " "));

    // ── 字体：**装字体那一步真的接在开窗这条路上吗** ────────────────
    // 🔴 扫源码买不到这一条。09-20 栽过的那一形逐字：源码扫描那条与行为那条
    //    买的不是同一样东西 —— 前者看不见「按钮接没接到方法上」。
    //    这里读的是**真窗口在自己第一帧上**写下的那份裁决。
    match font_verdict() {
        None => xvfb::emit("a.font_state", "never-checked"),
        Some(FontState::NotInstalled) => xvfb::emit("a.font_state", "not-installed"),
        Some(FontState::Pending(_)) => xvfb::emit("a.font_state", "pending"),
        Some(FontState::Checked(None)) => xvfb::emit("a.font_state", "checked-ok"),
        Some(FontState::Checked(Some(note))) => {
            xvfb::emit("a.font_state", "checked-note");
            xvfb::emit("a.font_note", note.replace('\n', " "));
        }
    }

    let _ = (cwd, rows);
}

/// **实景工作面（阴性对照）**：`DISPLAY` 指着一台**不存在**的 X 服务器。
#[cfg(not(windows))]
#[test]
#[ignore = "实景工作面（阴性对照）：由 a_window_that_cannot_come_up_comes_back_as_a_reason_not_a_silent_ok 点起来"]
fn xvfb_worker_opens_with_no_x_server_at_all() {
    use crate::rows::testing::xvfb;
    let display = xvfb::child_display();
    assert!(
        xvfb::xdotool_on(&display, &["getdisplaygeometry"]).is_err(),
        "阴性对照的前提没建立：{display} 上**真有**一台 X 服务器 —— \
         这一格判不了（它要的正是「一台都没有」）"
    );
    // 种子换成合成的几行（同 `xvfb_worker_opens_a_real_window` 那条理由）。
    let h = open_detached_seeded(
        Source::remote(synth_cfg(XVFB_ORIGIN)),
        "/srv/xvfb-nodisp".to_string(),
        None,
        None,
        crate::find::testing::shown_of(&[file_row("f.txt")]),
        None,
        None,
        Vec::new(),
        None,
        None,
    );
    let (verdict, why) = join_verdict(h);
    xvfb::emit("n.run_native", verdict);
    xvfb::emit("n.reason_len", why.chars().count());
    xvfb::emit("n.reason", why.replace('\n', " "));
}

/// 实景子进程的读数 —— 🔴**一趟变三趟。**
///
/// # 为什么是三趟，而且是三个**进程**
///
/// 上一版这里只跑一趟，另用「同一个进程里换一条线程再开一趟」去量第二趟。
/// 今天生产那条路是**一个窗口一个进程**
/// ⇒ 「第二趟开窗」这件事在实景里的量法只能是**再起一个进程**。
/// 而这台架本来就是这么起进程的（`run_scenario` 每趟一个新进程）
/// ⇒ 把同一个工作面在**同一台 Xvfb** 上跑三趟，就是那道题的读数。
///
/// ⚠ **它与生产的差别，如实写清**：生产起的是 `cc-monitor-filewin`
/// （本包第二个 `[[bin]]`），台架里起的是**判据自己这个测试二进制**。
/// 两者跑的是**同一个函数**（`open_detached_seeded`，那也是
/// `filewin::proc::child_main` 唯一调的东西）⇒ 「窗口那一侧」是同一份代码；
/// 不同的是**谁在托管它**。为什么不直接起那份 `[[bin]]`：门禁那一格逐字跑
/// `cargo test --workspace --lib` ——**`--lib` 不构建 bin**
/// ⇒ 那份二进制在门禁里根本不存在，照它写的判据会在门禁上恒红。
/// ⇒ 「那份 bin 真的托管了窗口进程的躯体」由 `proc_tests` 的源码型判据买，
///   「一趟一个进程、pid 互不相同」由 `proc_tests` 真起进程买（拿一个替身二进制），
///   「第二、第三趟窗口真的摆上屏幕」由本台架买。**三格分开，各自说清买到什么。**
///
/// ⚠ 三趟**顺序跑、共用一台 Xvfb**：并行起三个 egui 进程会让窗口树里同时有三个
/// 命中标题的窗口，而 `wait_for_windows` 回的是**全部**命中 ⇒ 相等断言当场没法写。
#[cfg(not(windows))]
fn scenario_trips() -> &'static [crate::rows::testing::xvfb::ChildRun; 3] {
    use crate::rows::testing::xvfb;
    static RUNS: std::sync::OnceLock<[xvfb::ChildRun; 3]> = std::sync::OnceLock::new();
    RUNS.get_or_init(|| {
        // 🔴拿独占闸 —— 逐条理由住 `xvfb::exclusive`。
        let _guard = xvfb::exclusive();
        xvfb::require_toolbox("「点了那颗按钮之后窗口真的起来了」");
        let screen = xvfb::Screen::start()
            .unwrap_or_else(|e| panic!("起不了 Xvfb ⇒ 这一格判不了，不是过了：{e}"));
        let mut go = || {
            xvfb::run_scenario(
                screen.display(),
                "shell::tests::xvfb_worker_opens_a_real_window",
            )
        };
        [go(), go(), go()]
    })
}

/// **第一趟**那份读数 —— 原有那两条判据（正题 ＋ 字体）按它写的，一个字没动。
#[cfg(not(windows))]
fn scenario_a() -> &'static crate::rows::testing::xvfb::ChildRun {
    &scenario_trips()[0]
}

/// 🔴 **「点了那颗按钮之后，窗口真的起来了」—— 这一格从此有人看着了。**
///
/// 生产那条路一个字节没动（`open_detached_seeded` 里那趟 `eframe::run_native`）；
/// 变的只是它跑在一台**真 X 服务器**上，而判据从**窗口树**里把结果读回来。
///
/// # 它买到的（逐条）
///
/// - 那条路真的让 X 服务器**映射出恰好一个窗口**（相等断言，不是「至少一个」）。
/// - 那个窗口是**我们这一个**：标题里含生产那个 `Source::label()` 的输出。
/// - 窗口有**非零面积**（一个 0×0 的窗口在窗口树里照样数得到）。
/// - 那个窗口是**真的映射到屏幕上**的那一档（`--onlyvisible`）——
///   一个「建了却没摆出来」的窗口不算。
///
/// # ⚠ 它买不到的（逐条，别读宽）
///
/// - **真 GPU / 字体回落 / DPI / 合成器四样一个都买不到**（Xvfb 软渲染、
///   无窗口管理器、恒 96 dpi）。逐格住台架头注。
/// - **它不量帧时也不量内存** —— 那些数是另一个分母，
///   不许拿这一趟去替换或「订正」。
/// - **Windows 一趟没跑过**（本族整条 `cfg(not(windows))`）。
/// - **「用户在旧面板上点那颗按钮」那一跳不在这一格里** —— 那一跳由
///   jsdom 那条与包装层那两条钉着（刀 1／刀 2）。
///   这一格接的是它下游那一段：命令进来之后窗口起没起来。
/// - ⚠ **「用户点窗口那个关闭按钮，事件循环干净退出」只买到 Xvfb 那一半**：
///   台架今天替窗口管理器发那条 `WM_DELETE_WINDOW`（`xvfb::close_like_a_wm`），
///   本判据判 `a.run_native == ok`（上一版这里只印不判，因为那把锤子是硬销毁）。
///   **买不到**真窗口管理器那一层：真桌面上窗口会被 reparent 进一层框，
///   winit 算位置走的是另一种几何 ⇒ 真桌面上关窗干不干净，本机仍然判不了。
/// - **窗口里面的交互这一格买不到**：生产那个窗口没有可观测出口（判据读不到它的
///   `tally`），而生产那棵树不许改。那一维由 `rows` 那一格买 ——
///   同一条 `run_native` 路、同一个生产行画函数，见
///   `a_real_pointer_click_on_a_row_comes_back_as_that_row`。
#[cfg(not(windows))]
#[test]
fn the_native_window_really_comes_up_on_a_real_graphics_session() {
    let run = scenario_a();
    run.must_have_passed("「窗口真的起来了」");

    assert_eq!(
        run.reading("a.window_count"),
        "1",
        "有画面的机器上开了一趟窗，窗口树里却数到 {} 个标题含 `{WINDOW_NEEDLE}` 的窗口 —— \
         0 就是没起来（此前这一支没人看着）",
        run.reading("a.window_count")
    );
    let name = run.reading("a.window_name");
    // 🔴 标题里那个串与 worker 那一侧**同一个来源**（同一个常量喂同一个
    //    `Source::label()`）—— 两处各写一份字面量的话，这一比会变成恒真。
    let label = Source::remote(synth_cfg(XVFB_ORIGIN)).label();
    assert!(
        name.contains(&label),
        "窗口标题是 {name:?}，里面没有 `Source::label()` 给的 {label:?} —— \
         数到的那个窗口多半不是我们这一个"
    );
    for (k, what) in [("a.window_w", "宽"), ("a.window_h", "高")] {
        let v: u32 = run
            .reading(k)
            .parse()
            .unwrap_or_else(|_| panic!("{what}读不出整数：{}", run.reading(k)));
        assert!(v > 0, "窗口{what}是 {v} —— 一个 0 像素的窗口照样能被数到");
    }
    // 🔴关窗那一维**从「只印不判」变成判据**。
    //    上一版不判的理由是「那把锤子是硬销毁，判它就得把 panic 钉成期望值」；
    //    锤子换成了窗口管理器那一条请求（`xvfb::close_like_a_wm`）⇒ 期望值就是干净收场。
    //    ⚠ 先判「消息送到了」再判「收场干净」：前者不成立时后者红的原因会被读错。
    assert_eq!(
        run.reading("a.close_sent"),
        "ok",
        "那条 `WM_DELETE_WINDOW` 没送到 X 服务器 —— 下面那条「干净收场」此刻判的不是关窗"
    );
    assert_eq!(
        run.reading("a.run_native"),
        "ok",
        "窗口管理器请它关之后，事件循环没有干净收场：裁决 `{}`（{}）。\n\
         `panic` 且原因含 `BadWindow`／`TranslateCoordinates` = 有人又在它还活着时把窗口硬拆了\
         （`xdotool windowclose` 在本机那一版就是 `XDestroyWindow`，逐条住「Xvfb 抖动」）；\
         `timeout` = 那条消息 winit 没认（原子或事件布局不对，先看 `x11_wire_tests`）",
        run.reading("a.run_native"),
        run.reading("a.reason")
    );
    // 反空真：喂进去的那一屏真的有行（否则上面全是在量一个空窗）。
    let seed: usize = run.reading("a.seed_rows").parse().unwrap_or(0);
    assert!(seed > 0, "喂给窗口的那一屏是空的 —— 这一趟量的是一个空窗");

    // 🔴 **字体**：真窗口在它自己的第一帧上复核过，而且没有话要说。
    //    这一条买的是「装字体那一步**接在了 `open_detached_seeded` 上**」——
    //    `fonts_tests.rs` 那一摞全在自己造的 `Context` 上跑，**看不见接没接上**。
    assert_eq!(
        run.reading("a.font_state"),
        "checked-ok",
        "真窗口的字体裁决是 `{}`{} —— `checked-ok` 之外每一形都意味着窗口上的中文是豆腐块：\
         `never-checked` / `not-installed` = 装字体那一步没接在开窗路上；\
         `pending` = 接上了但第一帧没复核；`checked-note` = 复核过、真有缺字",
        run.reading("a.font_state"),
        {
            let n = run.reading("a.font_note");
            if n.is_empty() {
                String::new()
            } else {
                format!("（{n}）")
            }
        }
    );
}

/// 🔴 **阴性对照**：起不来的时候，那条路回的是一句**非空的原因**。
///
/// 没有这一条，上面那条可能恒真 —— 一个「永远回 `Ok(())`、什么都不做」的假实现
/// 在上面那几条里除了窗口数之外全都会绿，而
/// ／`§9.1` 记的那条教训（「编得过、跑得动、什么都不做」）
/// 正是这一族最常见的失效形状。
///
/// ⚠ 它买的是**壳那一层**：`open_detached_seeded` 的回值里装着原因。
/// **买不到**「那句原因走到了用户眼前」—— 入口那条命令把这个句柄丢掉了，
/// 见下面那条判据的头注。
#[cfg(not(windows))]
#[test]
fn a_window_that_cannot_come_up_comes_back_as_a_reason_not_a_silent_ok() {
    use crate::rows::testing::xvfb;
    xvfb::require_toolbox("「窗口起不来要出声」那条阴性对照");
    // 刻意给一个**没有任何 X 服务器**的号：台架起的屏号由服务器从 0 往上挑，到不了这么高。
    let run = xvfb::run_scenario(
        ":65000",
        "shell::tests::xvfb_worker_opens_with_no_x_server_at_all",
    );
    run.must_have_passed("「窗口起不来要出声」那条阴性对照");

    let verdict = run.reading("n.run_native");
    assert_ne!(
        verdict, "ok",
        "没有任何 X 服务器，那条路却回了 `Ok(())` —— 那是一条**静默成功**：\
         「窗口没起来」与「起来了」在回值上分不开"
    );
    let n: usize = run.reading("n.reason_len").parse().unwrap_or(0);
    assert!(
        n > 0,
        "裁决是 {verdict}，而原因是**空的** —— 一句空话与没有话在屏幕上分不开。原文：{}",
        run.reading("n.reason")
    );
    assert_eq!(
        verdict, "err",
        "裁决是 {verdict} 而不是 `err` —— panic／超时那两形上层**接不住**：\
         `open_detached_seeded` 回的是 `Result`，panic 只落在那条线程的 stderr 上"
    );
}

/// 🔴🔴 **第二趟、第三趟开窗都成功** —— 一趟一个进程。
///
/// winit 一个进程只许一个事件循环 ⇒ 同一进程里第二次开窗必然失败；「关掉就销毁」与「关掉之后还能再打开」
/// 只在**每开一个窗口起一个独立进程**下同时成立（逐条推理住 `crate::proc` 头注）。
/// 「失败时那句原因非空」由 `proc_tests` 买（当场死掉的**进程**回一句非空的原因），本条不买它。
///
/// ══════════════════════════════════════════════════════════════════════
/// # 它买到什么（逐条）
/// ══════════════════════════════════════════════════════════════════════
///
/// - **三趟各自把恰好一个窗口摆到屏幕上**（相等断言，`--onlyvisible` 那一档）。
///   🔴 **第二趟与第三趟是这一条的全部价值**：旧形态下它们恒是 0。
/// - **三趟是三个进程**（pid 互不相同）—— 反空真锚：少了它，同一份输出被读三遍
///   也会让上面三条一起绿。
///
/// ══════════════════════════════════════════════════════════════════════
/// # ⚠ 它买不到什么（逐条，别读宽）
/// ══════════════════════════════════════════════════════════════════════
///
/// - **台架里托管窗口的是判据自己这个二进制，不是 `cc-monitor-filewin`**
///   （理由住 `scenario_trips`：门禁那一格 `--lib`，不构建 bin）。
///   ⇒ 它买的是「**一个进程一个窗口这件事成立**」，不是「那份发版二进制跑得起来」。
/// - **真 GPU / 字体回落 / DPI / 合成器四样一个都买不到**（台架头注逐条）。
/// - 关窗那一锤用窗口管理器那一条请求（不是 `xdotool windowclose` 那种替 winit 拆窗）⇒ **三趟都判退出码 0 ＋ 收场 `ok`**（④）。
#[cfg(not(windows))]
#[test]
fn opening_a_window_again_is_a_new_process_and_it_really_comes_up() {
    let trips = scenario_trips();
    let counts: Vec<String> = trips.iter().map(|r| r.reading("a.window_count")).collect();
    let pids: Vec<String> = trips.iter().map(|r| r.reading("a.pid")).collect();
    let codes: Vec<Option<i32>> = trips.iter().map(|r| r.code).collect();
    println!("  三趟现打：窗口数 {counts:?} · pid {pids:?} · 退出码 {codes:?}");

    // ① 反空真锚**排在最前**：三趟真是三个进程。
    //    塌了的话（同一份输出读三遍 / `OnceLock` 只跑了一趟），下面三条会一起假绿。
    let uniq: std::collections::BTreeSet<&String> = pids.iter().collect();
    assert_eq!(
        uniq.len(),
        3,
        "三趟只来自 {} 个不同的进程（pid {pids:?}）—— 下面那几条此刻在空转",
        uniq.len()
    );

    // ② 🔴 正题：**每一趟都恰好一个窗口，第二趟第三趟也是。**
    for (i, c) in counts.iter().enumerate() {
        assert_eq!(
            c,
            "1",
            "第 {} 趟开窗，窗口树里数到 {c} 个标题含 `{WINDOW_NEEDLE}` 的窗口。\n\
             0 = 那一趟**没起来**。🔴 第二／第三趟是 0 就说明「一趟一个进程」没成立：\
             那正是旧形态的病（winit 的进程级事件循环标志把第二趟挡回去）。\n\
             三趟读数：{counts:?}",
            i + 1
        );
    }

    // ③ 三趟都**干净收场**：退出码 0 ＋ `run_native == ok`。
    let verdicts: Vec<String> = trips.iter().map(|r| r.reading("a.run_native")).collect();
    assert_eq!(
        (codes.clone(), verdicts.clone()),
        (vec![Some(0); 3], vec!["ok".to_string(); 3]),
        "三趟里有一趟没有干净收场。退出码 {codes:?} · 裁决 {verdicts:?}。\n\
         `None` = 进程被信号打死（winit 在析构里二次 panic ⇒ abort）；\
         `panic` = 窗口被人硬拆了。逐条住「Xvfb 抖动」"
    );
}

/// 🔴 **进程 DPI 归属〔09-24 改写〕：窗口进程里没有 Tauri ⇒ winit 自己设 DPI。**
///
/// 论证与四格现打读数住 `shell/window.rs` 头注（2026-09-20，本机那台 Win11 虚拟机的真桌面）。
/// 承重的是「起 `tao` = 否」那两行：
/// - `dpi_aware=true` ⇒ `UNAWARE` → `PER_MONITOR_AWARE_V2`；
/// - `dpi_aware=false` ⇒ **全程 `UNAWARE`**（没有别人替它设 ⇒ 高 DPI 下整窗发糊）。
///
/// 窗口进程里没有 Tauri、没有别人替它设；只钉**值**、不钉**前提**的话，会一直绿着守一个错值。
/// ⇒ 两半、两侧异源：
///
/// ① **值**：那一句是 `with_dpi_aware(builder, true)`，恰好一行（`pin_line`）；`false` 零命中。
/// ② **前提**：这个 hook 在生产上只经一条链被用到 ——
///    `main.rs`（窗口进程入口，本包那个 `[[bin]]`）→ `cc_monitor_filewin::run` → `proc::child_main` → `shell::window::open_detached_seeded` → `any_thread_hook`，
///    每个符号的「生产段里提到它的文件」集合与期望**两向相等**；且链上两份文件的生产段里
///    一个 `tauri` / `tao` 都没有。哪天有人在 monitor 进程里开这个窗口（集合多一个文件），
///    ② 先红 —— 逼他回来重答「这个进程的 DPI 归谁」，而不是让 ① 静静地守着一个过期的值。
///
/// ⚠ **诚实边界**：Windows 分支在本机被 `cfg` 掉，`cargo test` 执行不到它 ⇒ ① 只能读源码；
/// 「那一句在真 Windows 上真的把进程设成 V2」要真机（买不到）。
#[test]
fn the_window_process_owns_its_dpi_because_no_tauri_lives_there() {
    // `any_thread_hook` 住窗口包的平台层 `platform.rs`（平台 cfg 只许住那里）。
    let shell = guard_core::production_code(include_str!(
        "../../../src/frontend/filewin/src/platform.rs"
    ));
    // ① 值。
    guard_core::pin_line(
        &shell,
        "EventLoopBuilderExtWindows::with_dpi_aware(builder, true);",
    )
    .unwrap_or_else(|e| {
        panic!(
            "{e}\n⇒ `any_thread_hook` 的 Windows 分支不再把 DPI 交给 winit 自己设。\n\
             窗口进程里没有 Tauri ⇒ 那一格若是 `false`，四格读数第 2 行说它全程 `UNAWARE`。"
        )
    });
    assert!(
        !shell.contains("with_dpi_aware(builder, false)"),
        "`with_dpi_aware(builder, false)` 回来了 —— 那是同进程时代的处置（Tauri 先设）。\n\
         窗口进程独立之后它让整个窗口 DPI 不感知。真要改回去，先让 ② 那条前提变真。"
    );

    // ② 前提：谁在生产段里提到这条链上的每一个符号。
    // 窗口独立成包：人群是 monitor 那棵 ＋ 本包这棵（入口 `main.rs` 住这里；键带包名前缀，
    //    免得与 monitor 那一侧同名的 `filewin/proc.rs` 撞）；链多了一跳 `cc_monitor_filewin::run`（本包 `lib.rs`）。
    let monitor_src = guard_core::addr::repo_root().join("src/frontend/shell/src");
    let own_src = guard_core::addr::filewin_src_root();
    let files: Vec<(String, String)> = guard_core::scan_tree_excluding(&monitor_src, &["rs"], &[])
        .into_iter()
        .map(|(p, raw)| {
            // 按模块住址认：monitor 人群声明带进来的兄弟包（通信层 `comms-inward` 等）认作 `<包名>/…`。
            (guard_core::module_address(&monitor_src, &p), raw)
        })
        .chain(
            guard_core::scan_tree_excluding(&own_src, &["rs"], &[])
                .into_iter()
                .map(|(p, raw)| {
                    let rel = guard_core::module_address(&own_src, &p);
                    (format!("cc-monitor-filewin/{rel}"), raw)
                }),
        )
        .map(|(rel, raw)| (rel, guard_core::production_code(&raw)))
        .collect();
    // 反空真：整棵树扫塌了的话，下面每个集合都会是空集而「与期望相等」只会在期望也空时成立 ——
    // 期望全非空，所以塌了会红；这一行只是让红的时候说人话。
    assert!(
        files.len() > 50,
        "只扫到 {} 份 `.rs` —— 扫描坏了，本条此刻在空转",
        files.len()
    );
    let mentioned_by = |sym: &str| -> std::collections::BTreeSet<String> {
        files
            .iter()
            .filter(|(_, prod)| guard_core::contains_word(prod, sym))
            .map(|(rel, _)| rel.clone())
            .collect()
    };
    let set = |xs: &[&str]| -> std::collections::BTreeSet<String> {
        xs.iter().map(|s| s.to_string()).collect()
    };
    for (sym, want) in [
        (
            "any_thread_hook",
            set(&[
                "cc-monitor-filewin/platform.rs",
                "cc-monitor-filewin/shell/window.rs",
            ]),
        ),
        (
            "open_detached_seeded",
            set(&[
                "cc-monitor-filewin/shell/window.rs",
                "cc-monitor-filewin/proc.rs",
            ]),
        ),
        (
            "child_main",
            set(&["cc-monitor-filewin/proc.rs", "cc-monitor-filewin/lib.rs"]),
        ),
        // 只有本包那个 `[[bin]]` 入口提到本包的 crate 名；monitor 那一侧一份都不提（`contract_crate_guard` 的「前端包」那一类同钉）。
        ("cc_monitor_filewin", set(&["cc-monitor-filewin/main.rs"])),
    ] {
        assert_eq!(
            mentioned_by(sym),
            want,
            "生产段里提到 `{sym}` 的文件集合变了。\n\
             这条链是「文件窗口只在它自己的进程里开」的全部证据 —— 而 `any_thread_hook` 那一句\n\
             `with_dpi_aware(builder, true)` 正是建在这条前提上的（这个进程里没有 Tauri 替它设 DPI）。\n\
             多了一个文件 ⇒ 多半是有人在别的进程里开这个窗口：先回去重答「那个进程的 DPI 归谁」。"
        );
    }
    for rel in [
        "cc-monitor-filewin/proc.rs",
        "cc-monitor-filewin/lib.rs",
        "cc-monitor-filewin/main.rs",
    ] {
        let window_proc_prod = &files
            .iter()
            .find(|(r, _)| r == rel)
            .unwrap_or_else(|| panic!("`{rel}` 不在扫描结果里 —— 搬家了？"))
            .1;
        for word in ["tauri", "tao"] {
            assert!(
                !guard_core::contains_word(window_proc_prod, word),
                "`{rel}` 的生产段里出现了 `{word}` —— 窗口进程里有了 Tauri / tao，\n\
                 那 `any_thread_hook` 就又回到了「一个进程两个 DPI 主人」那一格（`shell/window.rs` 头注四格表下半）。"
            );
        }
    }
}

// ════════════════════════════════════════════════════════════════════════
// 🔴：那四条写操作接在这一侧
// ════════════════════════════════════════════════════════════════════════

/// 一行**目录**（第五刀起目录也能改名/删除/改权限，只是不能复制）。
///
/// ⚠导航那两条判据现在也吃它：本机侧退役之前它们走的是
/// 本机一棵真目录树（那棵树自带一个真目录），今天走 `seeded` ＋ 这一行。
fn dir_row(name: &str) -> Row {
    Row {
        name: name.to_string(),
        path: format!("/srv/data/{name}"),
        is_dir: true,
        size: 0,
        lossy_name: false,
    }
}

fn lossy_row() -> Row {
    Row {
        name: "\u{FFFD}odd".into(),
        path: "/srv/data/\u{FFFD}odd".into(),
        is_dir: false,
        size: 1,
        lossy_name: true,
    }
}

/// 🔴 菜单 / 键盘那一下「改名」「权限」→ 窗口接到选中的那一行上。
#[test]
fn a_write_from_the_menu_reaches_the_right_row() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin"), dir_row("sub")]);
    assert!(w.write_prompt().is_none(), "什么都没点就摆出了框");
    assert!(
        !crate::find::testing::perform_now(&mut w, crate::select::Action::Rename),
        "没选中却说接上了一跳"
    );

    // 改名：第 1 行（那是个**目录** —— 目录也能改名；排序目录在前 ⇒ 它在第 0 行）。
    let i = w
        .listing
        .rows
        .lock()
        .unwrap()
        .iter()
        .position(|r| r.name == "sub")
        .unwrap();
    pick_row(&mut w, i);
    assert!(
        crate::find::testing::perform_now(&mut w, crate::select::Action::Rename),
        "目录那一行的改名点了，框却没摆出来"
    );
    let p = w.write_prompt().expect("框不见了").clone();
    assert_eq!(p.src_name, "sub");
    assert_eq!(p.dir, "/srv/data");
    assert_eq!(p.text, "sub", "改名那个框没预填原名");
    assert_eq!(
        p.to_ops().unwrap_err().is_empty(),
        false,
        "预填原名之后直接确定应当被拒（没有要改的东西）"
    );

    // 权限：文件那一行。
    w.cancel_write();
    let j = w
        .listing
        .rows
        .lock()
        .unwrap()
        .iter()
        .position(|r| r.name == "a.bin")
        .unwrap();
    pick_row(&mut w, j);
    assert!(crate::find::testing::perform_now(
        &mut w,
        crate::select::Action::Chmod
    ));
    let p = w.write_prompt().expect("框不见了").clone();
    assert_eq!(p.src_name, "a.bin");
    assert_eq!(p.text, "", "权限那个框预填了东西 —— 那必然是猜的");
}

/// 🔴 **删除不经那个框** —— 它直接起一摞，确认那一步归「一次问完」。
///
/// 这个窗口没接通道 ⇒ 问不到成品、起不来，而它必须**出声**（不许静默吞掉一次删除）；接上了 ⇒ 那一摞起了。
#[test]
fn a_delete_click_goes_straight_to_the_batch_and_says_so_when_it_cannot_run() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    pick_row(&mut w, 0);
    assert!(
        !w.perform(crate::select::Action::Delete, None),
        "没接通道却说起得来"
    );
    assert!(
        w.write_prompt().is_none(),
        "删除竟然摆出了一个「叫什么名字」的框"
    );
    assert_eq!(
        w.key_notice(),
        Some(NO_LINE.as_str()),
        "一次删除被吞了，屏幕上一句话都没有"
    );
    let _ = crate::find::testing::wire_menu(&mut w, "fw-delete-click");
    assert!(crate::find::testing::perform_now(
        &mut w,
        crate::select::Action::Delete
    ));
    assert!(w.write_prompt().is_none());
}

/// 有损名 · 越界下标 —— **两档都不接**（第二道闸，防「按钮没了、调用还在」）。
#[test]
fn a_lossy_name_or_an_out_of_range_row_is_refused_by_the_second_gate() {
    let mut w = remote_window_with_rows("/srv/data", vec![lossy_row()]);
    for i in [0usize, 99] {
        assert!(!w.begin_rename(i), "第 {i} 行竟然摆出了改名框");
        assert!(!w.begin_chmod_rows(&[i]), "第 {i} 行竟然摆出了权限框");
        assert!(!w.delete_picked(&[i], None), "第 {i} 行竟然起了一摞删除");
    }
    assert!(w.write_prompt().is_none());
}

/// 🔴 输入不合法 ⇒ **框留着 ＋ 出声**，不静默收掉（同 `confirm_copy` 那一条）。
#[test]
fn an_impossible_input_keeps_the_write_box_up_and_says_why() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    assert!(w.begin_mkdir());
    for bad in ["", "   ", "sub/x", "..", "."] {
        *w.listing.error.lock().unwrap() = None;
        w.write_prompt.as_mut().unwrap().text = bad.to_string();
        assert!(!w.confirm_write(None), "「{bad}」这个名字竟然起得来");
        assert!(
            w.write_prompt().is_some(),
            "「{bad}」被拒了，框却收掉了 —— 用户会以为它做了"
        );
        // 原因说在框里；列表上方那一行被框的暗底盖着，不往那儿写。
        assert!(
            w.prompt_error().is_some() && w.listing.error.lock().unwrap().is_none(),
            "「{bad}」被拒了，原因没说在框里"
        );
    }
    // 反空真：换一个能用的名字，它就不再卡在「名字不合法」这一支上
    //（这个窗口没有运行时 ⇒ 它卡在下一支，而那一支说的是另一件事）。
    w.write_prompt.as_mut().unwrap().text = "newdir".to_string();
    assert!(!w.confirm_write(None), "没有运行时却说起得来");
    let e = w.prompt_error().unwrap();
    assert!(
        no_runtime(&e),
        "合法名字被当成不合法挡了：{e} —— 那上面那几条买的就不是「输入」这一维"
    );
    w.cancel_write();
    assert!(w.write_prompt().is_none());
    assert!(w.prompt_error().is_none(), "框收掉了，框里那句还留着");
}

/// 一摞写操作跑完要重列目录（新目录要出现、删掉的要消失），而且**只重列一次**。
#[test]
fn finishing_a_write_round_triggers_exactly_one_reload() {
    // ⚠ 同上那两条：换了构造器，判的没变。
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    assert!(!w.settle_finished_writes(), "一摞都没跑却说要重列");
    w.write_board
        .finish(crate::writeops::WriteOutcome::default());
    assert!(w.settle_finished_writes(), "跑完一摞却不重列");
    assert!(!w.settle_finished_writes(), "同一摞重列了第二次");
}

// 这里原来有一条「被围栏挡住那句话真的被画在窗口上」（从 egui 这一帧的 galley 里把那句话读回来）。
//   用户「文件管理器全部都可以改. 不需要任何围栏」⇒ 那句话与画它的那一段一起删了，靶子不在，这一条随之退役。

/// 🔴 **命中那一摞交不出任何一个下标** —— 那三条写胶水索引的是另一摞东西。
///
/// # 它接的是 `rows::show_hit_rows` 头注那条纪律
///
/// 第四刀靠的是「那个函数不画可点控件」；第五刀行上多了三颗**写**按钮
/// ⇒ 代价从「复制到错的地方」升级成「**删错东西**」，于是换成了**类型**
/// （命中那一摞的收数口是 `HitTally`，里面没有「谁被点了」这个字段）。
///
/// 本条真跑一帧**生产那个** `frame_body`（搜索框里有字 ⇒ 走命中那一支），
/// 断言两件事：① 命中真的画出来了（行数 > 0，不是空转）；
/// ② `tally` 逐字节等于默认值 ⇒ 那三条胶水这一帧接不到任何东西。
#[test]
fn the_hit_list_can_never_hand_the_window_a_row_index() {
    let ctx = egui::Context::default();
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin"), dir_row("sub")]);
    // 先在搜索框里打一段字 ⇒ `showing_hits()` 为真。
    crate::find::testing::type_into_search(&ctx, &mut w, "bin");
    assert!(w.showing_hits(), "搜索框里没字，下面判的就是目录列表那一支");
    let _ = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    // 命中那一摞这一帧画了几行（喂一份合成命中）。
    let hits: Vec<crate::rows::HitRow> = (0..5)
        .map(|i| crate::rows::HitRow {
            name: format!("h{i}.bin"),
            location: "deep/dir".into(),
            ..Default::default()
        })
        .collect();
    let mut t = crate::rows::HitTally::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        ..Default::default()
    };
    let out = ctx.run_ui(input, |ui| {
        crate::rows::show_hit_rows(
            ui,
            &hits,
            Default::default(),
            None,
            crate::rows::HitTail::End,
            &mut t,
        )
    });
    out.drop_without_applying_deltas();
    assert_eq!(t.rows_materialized, 5, "命中一行都没画 —— 下面那一比在空转");
    // ⇒ 而这一趟**一个下标都没交出来**：`HitTally` 里压根没有那种字段。
    //   与目录列表那一支对照（那一支交得出来）—— 那正是这一条要分开的两件事。
    let mut rt = crate::rows::RenderTally::default();
    let rows = vec![Listed::plain(file_row("a.bin"))];
    let out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        },
        |ui| {
            crate::rows::testing::show_file_rows(
                ui,
                &rows,
                &mut rt,
                Some(0.0),
                None,
                None,
                &crate::rows::Columns::default(),
            )
        },
    );
    out.drop_without_applying_deltas();
    assert_eq!(rt.rows_materialized, 1);
    // 🔴 生产那一帧走命中那一支时，`tally` 逐字节就是默认值。
    assert_eq!(
        w.tally,
        crate::rows::RenderTally::default(),
        "走命中那一支的那一帧，`tally` 里竟然有东西 —— 那三条写胶水就会拿那个下标\
         去索引 `listing.rows`（另一摞东西）"
    );
    assert!(
        w.hits_tally.rows_materialized > 0 || w.hits_tally.total_rows == 0,
        "命中那一摞的收数口没接上"
    );
}

/// 起一摞真的走 `writeops::run_writes`，而**不是**在窗口里另写一套确认流。
///
/// ⚠ 判源码是代理。
/// 买的是：多选长出来那天，它自动落在「一次问完」那条路上。
#[test]
fn the_window_starts_a_batch_through_the_shared_three_step_function() {
    let prod = shell_module_production_code();
    assert_eq!(
        prod.matches("writeops::run_writes(").count(),
        1,
        "`writeops::run_writes(` 在 `shell` 模块生产段里不是恰好一处 —— \
         多了就是长出了第二条确认流，少了就是这一条被绕过了"
    );
    // 落点（根可以是当前目录的字节，有损名全寻址；交回应答与码）各恰好一处：`run_writes` 的 `apply` 里走
    //   `apply_all`（删除 · 改权限一组一条命令）；就地那一格走 `apply_remote_coded`（新建 · 改名：敲的名字原样交那台判）。
    assert_eq!(
        prod.matches("writeops::apply_all(").count(),
        1,
        "批量那一条的落点不是恰好一处"
    );
    assert_eq!(
        prod.matches("writeops::apply_remote_coded(").count(),
        1,
        "就地那一格的落点不是恰好一处"
    );
    // 🔴 窗口自己**不许**直接调那四条池命令 —— 它们只许经 `apply_remote_coded` 走。
    for banned in [
        "transfer_relay::sftp_mkdir",
        "transfer_relay::sftp_delete",
        "transfer_relay::sftp_rename",
        "transfer_relay::sftp_chmod",
    ] {
        assert!(
            !prod.contains(banned),
            "`shell.rs` 直接调了 `{banned}` —— 那条路绕开了 `run_writes` 的围栏与「一次问完」"
        );
    }
}

/// 🔴🔴 **整条链一趟走完**：真点一下会话文件那一行的「删除」→ 问一次 → 答做 → 后端真收到 `files-delete`。
///
/// 用户「文件管理器全部都可以改. 不需要任何围栏」⇒ 同一行、同一次真点击必须**走到后端**。
///
/// # 它是这一摞里唯一一条**不跳任何一跳**的判据
///
/// 别的几条各钉一段：`rows_tests` 钉「点得到」、`shell_tests` 钉那三条胶水、
/// `writeops_tests` 钉三段的顺序。**而「它们真的串在一起」此前谁都没在看** ——
/// 那正是本仓那条「判据不在执行链上就等于不存在」（波 β 现打：`frame_body`
/// 被剥出来之前，这个窗口每一帧真正画的那段代码一条判据都没有）。
///
/// 本条走的是生产那一条：
/// `frame_body` → `show_file_rows`（真合成右键）→ `RenderTally::menu_clicked`
/// → `apply_menu_click` → 菜单（真点「删除」那一项）→ `perform` → `start_writes` → `run_writes`
/// → 一次问完 → `apply_remote_coded` → `WriteBoard::finish_with`。
///
/// # 为什么它不需要一条真连接（而仍然是真读数）
///
/// 喂的那一行是一条会话记录（`projects/<proj>/<sid>.jsonl`）；写面走通道，挂的是一台合成后端
/// （它声明了 `files-delete`、只记下收到了什么、不落盘）⇒ 断的是「那一行真的上了线、上的是哪条命令」。
///
/// ⚠ 买不到：真机上鼠标点得到（本机无图形会话，喂的是合成事件）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_real_click_on_delete_walks_the_whole_chain_even_on_a_session_file() {
    let delete_label = copy_core::copy_text("history.menu.delete", &[]);
    let jsonl = "/home/u/.claude/projects/dash-proj/abc-123.jsonl";
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("e2e-fence")),
        "/home/u/.claude/projects/dash-proj".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![Row {
            name: "abc-123.jsonl".into(),
            path: jsonl.into(),
            is_dir: false,
            size: 12,
            lossy_name: false,
        }],
    );
    assert!(w.rt.is_some(), "这一条要一个运行时，否则它卡在另一支上");
    // 写面走通道 ⇒ 挂一台合成后端（它声明了 `files-delete`）。
    // 本条证的是它**上了线**。
    let wired = crate::find::testing::wire_up(
        "e2e-fence",
        crate::find::testing::FakeBackend::new(
            &["files-delete"],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    w.attach_line(wired.line.clone());
    let ctx = egui::Context::default();

    // 第一帧：建字体图集 ＋ 让上一帧的 widget 表有内容（命中测试按上一帧做）。
    let _ = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    let painted = crate::copy::testing::painted_text(
        &ctx,
        egui::vec2(1280.0, 800.0),
        0.1,
        Vec::new(),
        |ui| w.frame_body(ui),
    );
    let names = crate::copy::testing::rects_of(&painted, "abc-123.jsonl");
    assert_eq!(
        names.len(),
        1,
        "这一帧上没有那一行 —— `frame_body` 走的是命中那一支？"
    );
    let pos = names[0].center();
    // 第二帧：移到那一行上；第三帧：真右键 ⇒ 菜单摆出来。
    let paint = |w: &mut FileWindow, t: f64, ev: Vec<egui::Event>| {
        crate::copy::testing::painted_text(&ctx, egui::vec2(1280.0, 800.0), t, ev, |ui| {
            w.frame_body(ui)
        })
    };
    let _ = paint(&mut w, 0.2, vec![egui::Event::PointerMoved(pos)]);
    let right = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    let _ = paint(&mut w, 0.3, vec![right(true), right(false)]);
    for _ in guard_core::wall::rounds() {
        if w.menu().is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let _ = paint(&mut w, 0.35, Vec::new());
    }
    assert!(w.menu().is_some(), "右键那一行没摆出菜单");
    let painted = paint(&mut w, 0.4, Vec::new());
    let items = crate::copy::testing::rects_of(&painted, delete_label.as_str());
    assert_eq!(
        items.len(),
        1,
        "菜单上没有「{}」：{painted:?}",
        delete_label.as_str()
    );
    let at = items[0].center();
    let _ = paint(&mut w, 0.5, vec![egui::Event::PointerMoved(at)]);
    let _ = paint(&mut w, 0.6, crate::rows::testing::click_at(at));

    // 那一摞是异步跑的 ⇒ 先等那一问摆出来（**不靠睡一个猜出来的时长**：等那个可观测的状态）。
    for _ in guard_core::wall::rounds() {
        if w.write_board.is_asking() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        w.write_board.is_asking(),
        "点了会话文件那一行的「删除」，那一问没摆出来 —— 有东西在问答之前把它拦了，\
         或者菜单那一跳断了（`apply_menu_click` / `perform` 没接上）"
    );
    assert_eq!(
        w.write_board
            .asking()
            .iter()
            .map(|o| o.label())
            .collect::<Vec<_>>(),
        vec![copy_core::copy_text(
            "rsFilewinWriteops.op.rm",
            &[("path", &jsonl)]
        )],
        "摆到人面前的不是那一件"
    );
    assert!(w.write_board.settle(true), "答复没送出去");
    for _ in guard_core::wall::rounds() {
        if w.write_board.rounds() > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let out = w
        .write_board
        .last()
        .expect("答了「做」，那一摞一趟都没跑完");
    assert_eq!(
        (out.asked, out.ok, out.skipped),
        (1, 1, 0),
        "🔴 会话文件那一件没有做成，实得 {out:?}"
    );
    assert!(out.failed.is_empty(), "实得 {:?}", out.failed);
    // 线上真到了一行，而且恰是那一条命令。
    assert_eq!(
        wired.cmds(),
        ["files-delete"],
        "会话文件那一件没有上线（或者上的不是 `files-delete`）"
    );
}

// ════════════════════════════════════════════════════════════════════════
// 🔴〔**整摞退役 2026-09-23**〕「本机」那颗按钮
// ════════════════════════════════════════════════════════════════════════
//
// 这里原来有 3 条判据，钉的是「点一下『本机』还回得来」那条往返
// （以及它当初修掉的那扇单向门）。整个本机侧删了
// ⇒ 3 条随功能一起走了。存在过什么 · 那条白名单原文，
// **完整记述只有一份**，住 `src/frontend/filewin/src/source.rs` 的头注（「只有远端一侧」那一节）。
//
// ⚠ **随它们一起走掉的检出力，如实点名**（三条各自独占的那一刀）：
// ⑤「没有来处也报回去成功了」· ③「按钮恒画 ⇒ 画了点了没反应」·
// ④「只摘掉界面那颗按钮、函数留着」。
// 这三刀今天**打不到任何东西** —— 靶子（那一对函数与那颗按钮）不在了，
// 不是「判据少了三条、缺陷还在」。
//
// ⚠ 而**方法**留下来了，并且这里又用了一遍：一条判据挣不挣得到它的位子，
// 看的是「有没有只有它才红的那一刀」；而一条判据该不该删，看的是
// **它的靶子还在不在** —— 两个问题不一样，混起来就会把真判据当兼容债删掉。
//
// ════════════════════════════════════════════════════════════════════════
// 🔴往外拖 —— 菜单上「下载」到窗口那两问
// ════════════════════════════════════════════════════════════════════════

/// 🔴🔴 **整条链一趟走完**：右键那一行、真点菜单上「下载」→ 系统存盘框被要起来（记下要下的是哪一项）。
///
/// 判的是**接上了**：`frame_body` → `show_file_rows` → `RenderTally::menu_clicked` → `apply_menu_click` → 菜单
/// → `perform` → `begin_pull` → `start_pick`，一跳不跳（建窗缺省的选择框 `picker::none()` 答「没选」⇒ 什么都不起）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_real_click_on_download_asks_the_system_save_box() {
    use crate::download::DOWNLOAD_LABEL;
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("pull-e2e")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![Row {
            name: "报表.csv".into(),
            path: "/srv/data/报表.csv".into(),
            is_dir: false,
            size: 4096,
            lossy_name: false,
        }],
    );
    assert!(w.pull_want().is_none(), "什么都没点就要了存盘框");
    // 菜单成品问本机后端：接一台合成后端（它只答那一问）。
    let wired = crate::find::testing::wire_up(
        "pull-e2e",
        crate::find::testing::FakeBackend::new(&[], crate::find::testing::Declared::default()),
    )
    .await;
    w.attach_line(wired.line.clone());
    let ctx = egui::Context::default();
    menu_pick(&ctx, &mut w, "报表.csv", DOWNLOAD_LABEL.as_str());
    assert_eq!(
        w.pull_want().cloned(),
        Some((
            "/srv/data/报表.csv".as_bytes().to_vec(),
            "报表.csv".to_string()
        )),
        "真点了「下载」，存盘框要下的不是被点那一行"
    );
    // 🔴 **一个字节都没动**：存盘框还没答，传输一趟都没起。
    assert!(w.progress.jobs().is_empty(), "还在选落点，传输就起来了");
}

// ════════════════════════════════════════════════════════════════════════
// 🔴改一份远端文本 —— 行上那颗「编辑」到编辑面
// ════════════════════════════════════════════════════════════════════════

/// 🔴🔴 **整条链一趟走完**：真点一下行上那颗「编辑」→ 那趟读真的发出去了。
///
/// 一路：`frame_body` → `show_file_rows` → `RenderTally::menu_clicked` →
/// `apply_menu_click` → 菜单「编辑」→ `perform` → `begin_edit`。
///
/// 🔴**本条从「发出去了」升级成「读到了」**：读那一问换成经通道问后端
/// （`files-read-text`）之后，合成后端（真回环口、真钥匙、真 `dial`）答得了它 ⇒ 链子一直走到
/// 编辑面立起来；线上那一行的参数逐格读回（`path` 原样 · `max_bytes` == 窗口那个上限）。
/// 第九刀那一版读走 SFTP、断开（`.invalid`），只买得到「那一趟发出去了」。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_real_click_on_edit_fires_the_read() {
    use crate::editor::EDIT_LABEL;
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("edit-e2e")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![Row {
            name: "app.conf".into(),
            path: "/srv/data/app.conf".into(),
            is_dir: false,
            size: 2048,
            lossy_name: false,
        }],
    );
    gate_all(&w);
    let wired = crate::find::testing::wire_up(
        "edit-e2e",
        crate::find::testing::FakeBackend::new(
            &[crate::editor::CMD_READ_TEXT],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    w.attach_line(wired.line.clone());
    assert!(w.editing().is_none(), "什么都没点就有编辑面了");
    assert!(w.edits.open_pending().is_none());
    let ctx = egui::Context::default();
    menu_pick(&ctx, &mut w, "app.conf", EDIT_LABEL.as_str());
    // 那一趟**发出去了** —— 要么还在飞，要么已经到货、等编辑面来取。
    for _ in guard_core::wall::rounds() {
        if w.edits.open_pending().is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        w.edits.open_pending().is_some(),
        "真点了「{EDIT_LABEL}」，那趟读一次都没发出去 —— 胶水那一跳断了",
        EDIT_LABEL = EDIT_LABEL.as_str()
    );
    // 等它到货，然后编辑面真的立起来，内容就是后端那一趟交回来的。
    for _ in guard_core::wall::rounds() {
        if w.edits.arrived() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(w.settle_opened_edits(), "读的那一趟没到货");
    let p = w.editing().expect("读到了却没立起编辑面");
    assert_eq!(
        p.text, "text of /srv/data/app.conf",
        "编辑面里的不是后端交回来的那份"
    );
    assert_eq!(
        wired.log.lock().unwrap().clone(),
        vec![serde_json::json!({
            "cmd": crate::editor::CMD_READ_TEXT,
            "args": {
                "path": "/srv/data/app.conf",
                "max_bytes": 8 * 1024 * 1024,
            },
            "at": "edit-e2e",
        })],
        "线上那一行不是「那一行的路径 ＋ 窗口的编辑上限」"
    );
}

/// 🔴 **太大的那一行：一颗按钮都不画，而点这一行也不会发往返 —— 但会出声。**
///
/// 这是那一问（「超了怎么办」）在窗口上的落点判据。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_oversized_row_never_asks_the_remote_and_still_says_why() {
    use crate::editor::EDIT_LABEL;
    let big = 8 * 1024 * 1024 + 1;
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("edit-big")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![Row {
            name: "huge.log".into(),
            path: "/srv/data/huge.log".into(),
            is_dir: false,
            size: big,
            lossy_name: false,
        }],
    );
    gate_all(&w);
    let ctx = egui::Context::default();
    let _ = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    let painted = crate::copy::testing::painted_text(
        &ctx,
        egui::vec2(1600.0, 800.0),
        0.1,
        Vec::new(),
        |ui| w.frame_body(ui),
    );
    // 反空真：这一帧真的画了那一行。
    assert!(
        crate::copy::testing::painted_contains(&painted, "huge.log"),
        "这一帧连那一行都没画 —— 本条此刻是空真的"
    );
    assert_eq!(
        crate::copy::testing::rects_of(&painted, EDIT_LABEL.as_str()).len(),
        0,
        "超上限那一行上画出了「{EDIT_LABEL}」—— 那是一颗死按钮",
        EDIT_LABEL = EDIT_LABEL.as_str()
    );

    // 而**直接调那条路**（多选长出来那天会走到）也要：不发往返 ＋ 出声（那一句照选中它时的成品）。
    pick_row(&mut w, 0);
    crate::find::testing::seed_menu(&mut w);
    assert!(!w.begin_edit(0, None), "超上限那一行竟然发了那趟读");
    assert!(w.edits.open_pending().is_none(), "一趟都不该发");
    assert!(w.edits.opening().is_none());
    let e = w
        .listing
        .error
        .lock()
        .unwrap()
        .clone()
        .expect("拒了却一个字都没说 —— 那与「点了没反应」同形")
        .said;
    assert!(
        copy_core::copy_matches_with("beFilesOpen.edit.tooBig", &[("over", "1")], &e),
        "那句话没说超出多少：{e}"
    );
    assert!(e.contains("huge.log"), "没说是哪一行：{e}");
}

/// 🔴 **改了没存就关 ⇒ 先问。** 「不静默丢弃」。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_a_dirty_pane_asks_before_throwing_the_typing_away() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("edit-dirty")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        Vec::<Row>::new(),
    );
    // 直接把编辑面立起来（读那一跳由上面那条判据钉）。
    w.edits.deliver(crate::editor::Arrived::Text {
        path: "/srv/data/app.conf".into(),
        name: "app.conf".into(),
        text: "a=1\n".into(),
        sha256: crate::find::testing::fake_sha256(""),
        cap: 8 * 1024 * 1024,
    });
    assert!(w.settle_opened_edits(), "到货了却没立起编辑面");
    assert!(w.editing().is_some());
    assert!(!w.editing().unwrap().dirty());

    // 没改过 ⇒ 直接关得掉。
    assert!(w.close_edit(), "没改过却关不掉");
    assert!(w.editing().is_none());
    assert!(!w.asking_discard());

    // 再开一次、改一改 ⇒ 关不掉，那一问摆出来。
    w.edits.deliver(crate::editor::Arrived::Text {
        path: "/srv/data/app.conf".into(),
        name: "app.conf".into(),
        text: "a=1\n".into(),
        sha256: crate::find::testing::fake_sha256(""),
        cap: 8 * 1024 * 1024,
    });
    assert!(w.settle_opened_edits());
    *w.editing_text_mut().expect("编辑面不见了") = "a=2\n".into();
    assert!(w.editing().unwrap().dirty());
    assert!(!w.close_edit(), "改了没存却直接关掉了 —— 用户敲的东西没了");
    assert!(w.asking_discard(), "关不掉，却也没问");
    assert!(w.editing().is_some(), "问着的时候编辑面就没了");

    // 答「先别关」⇒ 问收掉、面留着、那些字还在。
    w.keep_editing();
    assert!(!w.asking_discard());
    assert_eq!(
        w.editing().unwrap().text,
        "a=2\n",
        "答了「先别关」却把字弄丢了"
    );

    // 答「丢掉」⇒ 真关掉。
    assert!(!w.close_edit());
    w.discard_edit();
    assert!(w.editing().is_none());
    assert!(!w.asking_discard());
}

/// 立起一份编辑面（不经后端：直接交到货那一格）。
fn editing_window(name: &str, text: String) -> FileWindow {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("edit-long")),
        "/srv/data".to_string(),
        None,
        Vec::<Row>::new(),
    );
    w.edits.deliver(crate::editor::Arrived::Text {
        path: format!("/srv/data/{name}"),
        name: name.into(),
        text,
        sha256: crate::find::testing::fake_sha256(""),
        cap: 8 * 1024 * 1024,
    });
    assert!(w.settle_opened_edits(), "到货了却没立起编辑面");
    w
}

/// 跑几帧 `frame_body`，回最后一帧画出来的文字与编辑面那一块（正文那个滚动区）的矩形。
fn editor_frames(
    ctx: &egui::Context,
    w: &mut FileWindow,
    screen: egui::Vec2,
    n: usize,
) -> (Vec<crate::copy::testing::PaintedText>, egui::Rect) {
    let mut painted = Vec::new();
    for _ in 0..n {
        // 时钟只往前走（滚动带动画，倒着走就永远滚不到）。
        let t = ctx.input(|i| i.time) + 0.5;
        painted =
            crate::copy::testing::painted_text(ctx, screen, t, Vec::new(), |ui| w.frame_body(ui));
    }
    assert!(w.editing().is_some(), "编辑面那一块没立起来");
    // 正文那个滚动区：编辑页头条之下、窗口底边之上（编辑页摆满它那一栏，`frame_body` 拿到的就是整屏）。
    let head =
        crate::copy::testing::rects_of(&painted, &copy_text("rsFilewinShell.editor.save", &[]));
    let top = head.first().map_or(0.0, |r| r.bottom());
    (
        painted,
        egui::Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(screen.x, screen.y)),
    )
}

/// 🔴 **长文件不把编辑页撑出窗口**：普通路径（几千行）· 大文件模式（全文过线 / 一行过线、长行不折）·
/// 大窗口与缩小的窗口，几形里正文都只画在窗口里（在编辑面里滚），头条上「保存」画在窗口里、恰好一颗。
#[test]
fn a_long_file_scrolls_inside_an_editor_that_stays_inside_the_window() {
    let long: String = (0..3000).map(|i| format!("line {i}\n")).collect();
    let big_total: String = (0..12_000)
        .map(|i| format!("{{\"id\":{i},\"tags\":[\"alpha\",\"beta\"]}}\n"))
        .collect();
    let big_line = "0123456789".repeat(4_000);
    assert!(
        crate::bigfile::judge(&long).is_none(),
        "普通路径那一形进了大文件模式"
    );
    assert!(crate::bigfile::judge(&big_total).is_some_and(|w| w.total_over()));
    assert!(crate::bigfile::judge(&big_line).is_some_and(|w| w.line_over()));
    let save = copy_text("rsFilewinShell.editor.save", &[]);
    for screen in [egui::vec2(1280.0, 800.0), egui::vec2(640.0, 400.0)] {
        let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, screen);
        for (name, text) in [
            ("long.rs", long.clone()),
            ("dump.jsonl", big_total.clone()),
            ("one.min.js", big_line.clone()),
        ] {
            let mut w = editing_window(name, text);
            let ctx = egui::Context::default();
            let (painted, area) = editor_frames(&ctx, &mut w, screen, 4);
            assert!(
                whole.contains_rect(area),
                "{name} 在 {screen:?} 的窗口里：编辑面 {area:?} 出了窗口"
            );
            // 正文那几段字（行号槽 ＋ 正文 / 大文件模式那几行）的可见部分都在窗口里：长文件在面里滚，不撑大编辑页。
            for (t, r) in painted.iter().filter(|(t, _)| t.len() > 200) {
                assert!(
                    r.top() >= area.top() - 1.0,
                    "{name}：正文画到了头条上面（{t:.20}… 在 {r:?}）"
                );
            }
            for label in [&save] {
                let at = crate::copy::testing::rects_of(&painted, label);
                assert_eq!(at.len(), 1, "{name}：「{label}」画了 {} 次", at.len());
                assert!(
                    whole.contains_rect(at[0]),
                    "{name} 在 {screen:?} 的窗口里：「{label}」画在窗口外 {:?}",
                    at[0]
                );
            }
        }
    }
}

/// 🔴 **查找跳到视野外 ⇒ 正文跟着滚过去**（普通路径；大文件模式自己跟光标，由 `bigfile_tests` 钉）。
#[test]
fn a_find_hit_below_the_view_scrolls_the_text_to_it() {
    let n = 3000;
    let long: String = (0..n).map(|i| format!("line {i}\n")).collect();
    let mut w = editing_window("long.rs", long);
    let ctx = egui::Context::default();
    let screen = egui::vec2(1280.0, 800.0);
    let (painted, area) = editor_frames(&ctx, &mut w, screen, 4);
    let galley = |p: &[crate::copy::testing::PaintedText]| {
        p.iter()
            .find(|(t, _)| t.starts_with("line 0\n"))
            .map(|(_, r)| *r)
            .expect("正文那一份没画")
    };
    let before = galley(&painted);
    assert!(before.top() >= area.top(), "还没找就已经滚走了");
    w.find_bar_mut().unwrap().needle = format!("line {}", n - 2);
    assert!(w.find_in_editor(&ctx, false), "那一行没找到");
    let (painted, area) = editor_frames(&ctx, &mut w, screen, 3);
    let after = galley(&painted);
    let row = after.height() / n as f32;
    let hit_y = after.top() + (n - 2) as f32 * row;
    assert!(
        hit_y >= area.top() && hit_y <= area.bottom(),
        "找到的那一行在 y={hit_y}，编辑面是 {area:?} —— 没滚过去"
    );
}

/// 线上记下的那几行里，命令是 `cmd` 的有几行。
fn sent(log: &crate::find::testing::WireLog, cmd: &str) -> usize {
    log.lock()
        .unwrap()
        .iter()
        .filter(|l| l["cmd"] == cmd)
        .count()
}

/// 🔴 **读着一份时再开一份：不发第二趟、说为什么**（后到的那一份会把正在改的那一份换掉）。
/// 读完了还没落进编辑面的那一刻同样不发。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_open_while_one_is_still_reading_is_not_sent() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("edit-race")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![file_row("a.txt"), file_row("b.txt")],
    );
    let wired = crate::find::testing::wire_up(
        "edit-race",
        crate::find::testing::FakeBackend::new(
            &[crate::editor::CMD_READ_TEXT],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    let side = crate::find::testing::SideRt::new();
    w.rt = Some(side.handle());
    w.attach_line(wired.line.clone());
    side.idle().await;
    // a.txt 那一趟还在路上。
    w.edits.begin_open("/srv/data/a.txt");
    assert!(!w.begin_edit(1, None), "a.txt 还在读，b.txt 那一趟竟然发了");
    let e = w
        .listing
        .error
        .lock()
        .unwrap()
        .clone()
        .expect("拒了却没说")
        .said;
    assert!(e.contains("/srv/data/a.txt"), "没说在等哪一份：{e}");
    // 读完了、还没落进编辑面那一刻：同样不发。
    w.edits.deliver(crate::editor::Arrived::Text {
        path: "/srv/data/a.txt".into(),
        name: "a.txt".into(),
        text: "a\n".into(),
        sha256: crate::find::testing::fake_sha256(""),
        cap: 8 * 1024 * 1024,
    });
    assert!(
        !w.begin_edit(1, None),
        "a.txt 到货还没落地，b.txt 那一趟竟然发了"
    );
    // 两次都拒在同步段里：没起往返（见 `SideRt`），线上也没有。
    assert_eq!(side.in_flight(), 0, "回了「没发」却起了一趟往返");
    assert_eq!(sent(&wired.log, crate::editor::CMD_READ_TEXT), 0);
    assert!(w.settle_opened_edits());
    assert_eq!(w.editing().unwrap().path, "/srv/data/a.txt");
}

/// 🔴 **一趟存还在路上时再存：不发第二趟**（第二趟带的是旧摘要，回来就是一场假冲突）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_save_while_one_is_in_flight_is_not_sent() {
    let mut w = editing_window("app.conf", "a=1\n".into());
    w.rt = tokio::runtime::Handle::try_current().ok();
    let wired = crate::find::testing::wire_up(
        "edit-save-race",
        crate::find::testing::FakeBackend::new(
            &["files-write-text"],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    w.attach_line(wired.line.clone());
    *w.editing_text_mut().unwrap() = "a=2\n".into();
    let side = crate::find::testing::SideRt::new();
    w.rt = Some(side.handle());
    side.idle().await;
    w.edits.begin_save("/srv/data/app.conf");
    assert!(!w.save_edit(None), "上一趟还在路上，又存了一趟");
    assert!(!w.overwrite_edit(None), "上一趟还在路上，又覆盖了一趟");
    assert_eq!(side.in_flight(), 0, "回了「没发」却起了一趟往返");
    assert_eq!(sent(&wired.log, "files-write-text"), 0);
}

/// 🔴 **编辑面里 Ctrl+S ＝ 保存**：真喂一帧按键，线上真出去一趟写。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ctrl_s_in_the_editor_saves() {
    let mut w = editing_window("app.conf", "a=1\n".into());
    w.rt = tokio::runtime::Handle::try_current().ok();
    let wired = crate::find::testing::wire_up(
        "edit-ctrl-s",
        crate::find::testing::FakeBackend::new(
            &["files-write-text"],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    w.attach_line(wired.line.clone());
    *w.editing_text_mut().unwrap() = "a=2\n".into();
    let ctx = egui::Context::default();
    let _ = editor_frames(&ctx, &mut w, egui::vec2(1280.0, 800.0), 2);
    let key = egui::Event::Key {
        key: egui::Key::S,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    let _ =
        crate::copy::testing::painted_text(&ctx, egui::vec2(1280.0, 800.0), 9.0, vec![key], |ui| {
            w.frame_body(ui)
        });
    for _ in guard_core::wall::rounds() {
        if w.edits.saved() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        sent(&wired.log, "files-write-text"),
        1,
        "按了 Ctrl+S 却没存"
    );
}

fn key_ev(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// 跑一帧 `frame_body`（时钟往前走半秒），喂这几个事件。
fn step(ctx: &egui::Context, w: &mut FileWindow, events: Vec<egui::Event>) {
    let t = ctx.input(|i| i.time) + 0.5;
    let _ = crate::copy::testing::painted_text(ctx, egui::vec2(1280.0, 800.0), t, events, |ui| {
        w.frame_body(ui)
    });
}

/// 🔴 **框认 Esc 与回车**：新建目录那个框摆出来就能直接打字，回车 ＝「确定」（这里没有运行时，
/// 确定之后那一步当场出声 ⇒ 读得到它真走到了确定）；改名那个框按 Esc ＝「取消」。
#[test]
fn prompts_take_enter_to_confirm_and_escape_to_cancel() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.txt")]);
    let ctx = egui::Context::default();
    assert!(w.begin_mkdir());
    step(&ctx, &mut w, Vec::new());
    step(&ctx, &mut w, Vec::new());
    step(&ctx, &mut w, vec![egui::Event::Text("newdir".into())]);
    assert_eq!(
        w.write_prompt().map(|p| p.text.as_str()),
        Some("newdir"),
        "框摆出来了却打不进字"
    );
    step(&ctx, &mut w, vec![key_ev(egui::Key::Enter)]);
    assert_eq!(
        w.prompt_error(),
        Some(copy_text("rsFilewinShell.writes.noRuntime", &[])),
        "回车没走到「确定」"
    );
    w.cancel_write();
    *w.listing.error.lock().unwrap() = None;
    assert!(w.begin_rename(0));
    step(&ctx, &mut w, Vec::new());
    step(&ctx, &mut w, Vec::new());
    assert!(w.write_prompt().is_some());
    step(&ctx, &mut w, vec![key_ev(egui::Key::Escape)]);
    assert!(w.write_prompt().is_none(), "按了 Esc 框还在");
    assert!(
        w.listing.error.lock().unwrap().is_none(),
        "取消却做了点什么"
    );
}

/// 🔴 **Esc 从不关编辑页**：Esc 只收查找条；关这一页走 × / Ctrl+W（[`FileWindow::close_edit`]）——
/// 没改过 ⇒ 关掉；改了没存 ⇒ 先问「关闭 x · 未保存」，在那一问上按 Esc ＝「取消」（字一个不少）。
#[test]
fn escape_never_closes_the_editor_and_closing_a_dirty_one_asks_first() {
    let ctx = egui::Context::default();
    let mut w = editing_window("app.conf", "a=1\n".into());
    w.find_open = true;
    step(&ctx, &mut w, Vec::new());
    step(&ctx, &mut w, Vec::new());
    step(&ctx, &mut w, vec![key_ev(egui::Key::Escape)]);
    assert!(!w.find_open, "Esc 没收查找条");
    step(&ctx, &mut w, vec![key_ev(egui::Key::Escape)]);
    assert!(w.editing().is_some(), "按 Esc 把编辑页关了");
    assert!(w.close_edit(), "没改过，关不掉");
    let mut w = editing_window("app.conf", "a=1\n".into());
    *w.editing_text_mut().unwrap() = "a=2\n".into();
    step(&ctx, &mut w, Vec::new());
    assert!(!w.close_edit(), "改了没存却直接关了");
    assert!(w.asking_discard(), "改了没存，关的时候没问");
    step(&ctx, &mut w, Vec::new());
    let painted = crate::copy::testing::painted_text(
        &ctx,
        egui::vec2(1280.0, 800.0),
        99.0,
        Vec::new(),
        |ui| w.frame_body(ui),
    );
    for label in [
        copy_text("rsFilewinShell.editor.unsaved", &[("name", "app.conf")]),
        copy_text("kit.dialog.cancel", &[]),
        copy_text("rsFilewinShell.editor.discard", &[]),
        copy_text("rsFilewinShell.editor.save", &[]),
    ] {
        assert!(
            crate::copy::testing::painted_contains(&painted, &label),
            "那一问上没有「{label}」"
        );
    }
    step(&ctx, &mut w, vec![key_ev(egui::Key::Escape)]);
    assert!(!w.asking_discard(), "在那一问上按 Esc 没收掉问");
    assert_eq!(
        w.editing().map(|p| p.text.as_str()),
        Some("a=2\n"),
        "字丢了"
    );
}

/// 存失败 ⇒ 那句原话画在编辑面上，**而用户敲的东西一个字都不少**。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_save_shows_the_reason_and_keeps_the_text() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("edit-fence")),
        "/srv/refuse".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        Vec::<Row>::new(),
    );
    // 存那一趟走后端写面（`files-write-text`）。合成后端对 `root` 里带 `refuse` 的
    //   一律按围栏那一档拒（`refused`）—— 本条要的是「拒了 ⇒ 原话画上、字不丢」。
    let wired = crate::find::testing::wire_up(
        "edit-fence",
        crate::find::testing::FakeBackend::new(
            &["files-write-text"],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    w.attach_line(wired.line.clone());
    let jsonl = "/srv/refuse/s.jsonl";
    w.edits.deliver(crate::editor::Arrived::Text {
        path: jsonl.into(),
        name: "s.jsonl".into(),
        text: "{}\n".into(),
        sha256: crate::find::testing::fake_sha256(""),
        cap: 8 * 1024 * 1024,
    });
    assert!(w.settle_opened_edits());
    *w.editing_text_mut().unwrap() = "改坏它\n".into();

    // 真发一趟存 —— 后端那一侧当场拒。
    assert!(w.save_edit(None), "那趟存一次都没发出去");
    for _ in guard_core::wall::rounds() {
        if w.edits.saved() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(w.settle_saved_edits(), "存的结局到货了却没落进那一份上");
    let p = w.editing().expect("存失败之后编辑面不见了");
    match p.last_save.clone() {
        Some(Err(why)) => assert!(
            why.contains("refuse write") && !why.contains("refused"),
            "拒的不是后端那一句，或错误码上了屏：{why}"
        ),
        other => panic!("往一条受保护路径上存，结局却是 {other:?}"),
    }
    // 🔴 一个字都不少，而且**还是 dirty**（远端那份没变）。
    assert_eq!(p.text, "改坏它\n", "存失败把用户敲的东西弄掉了");
    assert!(p.dirty(), "存失败之后却说已经存好了");
}

// ════════════════════════════════════════════════════════════════════════
// 🔴「就是这个文件」—— 高亮 ＋ 滚进视野
// ════════════════════════════════════════════════════════════════════════

fn many_rows(n: usize) -> Vec<Row> {
    (0..n)
        .map(|i| Row {
            name: format!("f{i:06}.txt"),
            path: format!("/srv/data/f{i:06}.txt"),
            is_dir: false,
            size: 10,
            lossy_name: false,
        })
        .collect()
}

/// 🔴🔴 **偏移是算出来的，而虚拟滚动没塌。**
///
/// # 它钉的是立的那条纪律
///
/// 那一节逐字：「**「egui 扛得住」这句话的主语是 `show_rows`，不是 egui**」——
/// 对照组是不虚拟的 `ScrollArea::show` 在 10 万行上 **83.6 ms/帧（12 fps）**。
///
/// 「滚到第 N 行」最直观的写法是 `scroll_to_rect`，而它要**那一行这一帧真的被画出来**
/// ⇒ 虚拟滚动下只能先把全部行都画出来 —— 那正是那条纪律禁的事。
/// ⇒ 偏移 = `下标 × 行高`，O(1)。
///
/// **本条同时钉两件**：① 那个偏移对；② 这一帧**物化的行数远小于总数**
/// （虚拟滚动还活着）。少了 ② 这一条会在有人改成 `scroll_to_rect` 那天照样绿。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn revealing_a_deep_row_scrolls_by_arithmetic_without_materialising_everything() {
    let n = 20_000usize;
    let target = 17_777usize;
    let rows = many_rows(n);
    let want = rows[target].name.clone();
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("reveal-deep")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        rows,
    );
    // 下标那一半是纯的：现扫出来就是 `target`。
    let got = crate::rows::reveal_index(&w.listing.rows.lock().unwrap(), &want)
        .expect("那一行明明在这一摞里");
    assert_eq!(got, target, "下标不对");

    let ctx = egui::Context::default();
    // 🔴 **热身帧要排在 `set_reveal` 之前**，而这一条是量具的性质、不是生产的：
    //    `find::testing::frame_text` 末尾调 `out.drop_without_applying_deltas()`
    //    ⇒ 那一帧的状态增量被丢掉，`ScrollArea` 记住的偏移**不会传到下一帧**。
    //    热身排在前面的话，那唯一一次「滚」就在热身帧里被消化掉，
    //    而下一帧的滚动位置回到 0 ⇒ 第 17 777 行没被物化、也就不会高亮
    //    （现打：实得 `revealed_row = None`）。
    //    ⚠ 生产里 egui 正常应用增量 ⇒ 偏移会留着。**这是量具的边界，别读成缺陷。**
    let _ = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    w.set_reveal(&want);
    assert_eq!(w.reveal_name(), Some(want.as_str()));
    let _ = crate::copy::testing::painted_text(
        &ctx,
        egui::vec2(1600.0, 800.0),
        0.1,
        Vec::new(),
        |ui| w.frame_body(ui),
    );

    // 只报读数（同 `scale_f2` 那套「report-only」先例）：它是「虚拟滚动还活着」
    // 这件事的具体数，比一句散文有用。现打：total=20000 materialized=35。
    println!(
        "〔现打〕total={} materialized={} first={} last={} revealed={:?}",
        w.tally.total_rows,
        w.tally.rows_materialized,
        w.tally.first_row,
        w.tally.last_row,
        w.tally.revealed_row
    );
    // ① 高亮落在**那一行**上。
    assert_eq!(
        w.tally.revealed_row,
        Some(target),
        "高亮没落在第 {target} 行（实得 {:?}）",
        w.tally.revealed_row
    );
    // ② 🔴 虚拟滚动还活着 —— 这一帧物化的行数远小于 20 000。
    assert_eq!(w.tally.total_rows, n);
    assert!(
        w.tally.rows_materialized < 200,
        "这一帧物化了 {} 行（共 {n}）—— 虚拟滚动塌了。\n\
         ★ 那不是「慢一点」：现打，不虚拟的 `ScrollArea::show` \
         在 10 万行上是 83.6 ms/帧（12 fps）。\n\
         ⇒ 检查有没有人把「滚到某一行」改成了 `scroll_to_rect`（它要那一行先被画出来）",
        w.tally.rows_materialized
    );
    // ③ 那一行真的在物化区间里（否则「高亮了」是在一个没画的行上）。
    assert!(
        w.tally.first_row <= target && target < w.tally.last_row,
        "第 {target} 行不在这一帧的物化区间 [{}, {}) 里 —— 滚过去了吗？",
        w.tally.first_row,
        w.tally.last_row
    );
}

/// 🔴 **阴性对照**：没给 reveal ⇒ 哪一行都不高亮。
///
/// 少了它，上一条可以靠「恒高亮第一行」之类的实现全绿。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_reveal_no_row_is_highlighted() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("reveal-none")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        many_rows(50),
    );
    assert!(w.reveal_name().is_none());
    let ctx = egui::Context::default();
    let _ = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    let _ = crate::copy::testing::painted_text(
        &ctx,
        egui::vec2(1600.0, 800.0),
        0.1,
        Vec::new(),
        |ui| w.frame_body(ui),
    );
    assert_eq!(w.tally.revealed_row, None, "没给 reveal 却高亮了某一行");
    // 反空真：这一帧真的画了行（否则上面那一比是空真的）。
    assert!(w.tally.rows_materialized > 0);
}

/// **只滚一次。** 每帧都滚等于把用户自己的滚动按住了。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_jump_happens_once_not_every_frame() {
    let rows = many_rows(100);
    let want = rows[42].name.clone();
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("reveal-once")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        rows,
    );
    w.set_reveal(&want);
    // 🔴 步距**由调用方给**（它要 `ui` 才拿得到行间距，理由住 `rows::row_pitch`）。
    //    这里喂一个合成步距，判的是「乘对了」而不是「间距是多少」。
    let pitch = 21.0f32;
    match w.take_reveal_offset(pitch) {
        Some(Ok(y)) => assert_eq!(y, 42.0 * pitch, "偏移不是「下标 × 步距」"),
        other => panic!("第一次就该给出偏移，实得 {other:?}"),
    }
    // 第二次起不再给 —— 而**高亮还在**（两半刻意分开，见 `Reveal` 头注）。
    assert!(w.take_reveal_offset(pitch).is_none(), "每帧都在滚");
    assert!(w.take_reveal_offset(pitch).is_none());
    assert_eq!(w.reveal_name(), Some(want.as_str()), "滚过之后高亮也没了");
}

/// 🔴 那一行**不在这个目录里** ⇒ 出声，而且**把高亮撤掉**。
///
/// 两半都要：静默什么都不做与「跳过去了」在屏幕上同形；
/// 而留着高亮等于在屏幕上标一个不存在的东西（下一次重列时它会去命中一个同名的别人）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reveal_target_that_is_gone_says_so_and_drops_the_highlight() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("reveal-gone")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        many_rows(10),
    );
    w.set_reveal("这个文件不在这儿.txt");
    match w.take_reveal_offset(21.0) {
        Some(Err(why)) => {
            assert!(
                why.contains("这个文件不在这儿.txt"),
                "没说是哪个文件：{why}"
            );
            assert!(
                copy_core::copy_matches("rsFilewinShell.reveal.gone", &why),
                "没给出可能的原因：{why}"
            );
        }
        other => panic!("那一行不在这一摞里，却没出声：{other:?}"),
    }
    assert!(w.reveal_name().is_none(), "找不到那一行，高亮却还挂着");
}

/// 换目录 ⇒ 高亮清掉。
///
/// 🔴 留着的后果具体：新目录里**恰好同名**的另一个文件会被高亮，
/// 而用户会以为那就是他要找的那个。
///
/// ⚠ 一个窗口的机器**一辈子只有一台**，没有「换机器」那条路。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn navigating_away_drops_the_highlight() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("reveal-nav")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        many_rows(10),
    );
    w.set_reveal("f000003.txt");
    assert!(w.reveal_name().is_some());
    w.navigate_to("/srv/other".into());
    assert!(w.reveal_name().is_none(), "换了目录高亮还挂着");
}

// 「当场就死了」不再被报成成功那三条（`early_failure` 两个方向 · 起进程的结果不许丢）随 monitor 那一侧的 `early_failure` /
//   `open_in_new_process` 留在 `tests/frontend/shell/filewin/proc_tests.rs`。

// ════════════════════════════════════════════════════════════════════════
// 🔴〔补齐五项 2026-09-23〕排序下拉 · 面包屑 · 在此打开终端
// ════════════════════════════════════════════════════════════════════════

fn sized_row(name: &str, size: u64) -> Row {
    Row {
        name: name.to_string(),
        path: format!("/srv/data/{name}"),
        is_dir: false,
        size,
        lossy_name: false,
    }
}

/// 换档当场重列一趟（先后由后端排；号 +1，路上那一趟作废）；同一档再点一次什么都不做。
#[test]
fn picking_a_sort_relists_right_away() {
    let mut w = remote_window_with_rows("/srv/data", vec![sized_row("a", 1), sized_row("b", 300)]);
    let by_size = crate::source::Sort {
        by: crate::source::SortBy::Size,
        reverse: false,
    };
    let before = w.listing.epoch.load(std::sync::atomic::Ordering::SeqCst);
    assert!(w.set_sort(by_size), "换到另一档该回 true");
    assert!(
        w.listing.epoch.load(std::sync::atomic::Ordering::SeqCst) > before,
        "换了档却没重列"
    );
    assert_eq!(w.sort, by_size);
    assert!(!w.set_sort(by_size), "同一档再点一次不该算「换了」");
}

/// 窗口的框上真画出了那几样：「终端」· 面包屑每一段 · 表头带当前那一列的箭头。
///
/// ⚠ 判的是**这一帧画出来的文字**（生产那个工具条 ＋ 正文），不是源码里有没有那几个字面量。
#[test]
fn the_chrome_really_paints_breadcrumbs_the_terminal_button_and_the_sorted_header() {
    let mut w = remote_window_with_rows("/srv/data/子目录", vec![file_row("x")]);
    // 点表头会重列一趟：接一台收下就不答的 ⇒ 停在「回包未到」（没通道那一支是问不成，箭头跟着作废）。
    let side = crate::find::testing::SideRt::new();
    crate::find::testing::hold_silent(&mut w, &side);
    let ctx = egui::Context::default();
    // 那台答了一趟（头里 `by` ＝ 名称、A 在前）⇒ 表头照它画箭头。
    let land = |w: &mut FileWindow, by| {
        let mine = w.listing.start();
        assert!(store_listed_if_current(
            &w.listing,
            mine,
            Ok(crate::find::testing::reply_of_rows(
                &[file_row("x")],
                cmd_wire::files::LsHead {
                    by,
                    ..crate::find::testing::plain_head(1)
                },
            )),
        ));
    };
    land(&mut w, crate::source::SortBy::Name);
    let _ = crate::chrome::testing::frame(&ctx, &mut w, Vec::new());
    let painted: Vec<String> = crate::chrome::testing::frame(&ctx, &mut w, Vec::new())
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    let name = crate::rows::column_label(crate::source::SortBy::Name);
    let up = format!("{name} {}", egui_phosphor::regular::CARET_UP);
    for want in [
        copy_core::copy_static!("mobDrawer.item.terminal"),
        "srv",
        "data",
        "子目录",
        up.as_str(),
    ] {
        assert!(
            painted.iter().any(|t| t == want),
            "这一帧上没有「{want}」。画出来的是：{painted:?}"
        );
    }
    // 换一列：回包未到箭头不动；那台答了「按类型」⇒ 箭头跟着走（读的是回包头，不是一个写死的串、也不是本窗记的那一列）。
    w.click_header(crate::source::SortBy::Type);
    let paint = |w: &mut FileWindow| -> Vec<String> {
        crate::chrome::testing::frame(&ctx, w, Vec::new())
            .into_iter()
            .map(|(t, _)| t)
            .collect()
    };
    let ty = format!(
        "{} {}",
        crate::rows::column_label(crate::source::SortBy::Type),
        egui_phosphor::regular::CARET_UP
    );
    let painted = paint(&mut w);
    assert!(
        painted.iter().any(|t| *t == up) && !painted.iter().any(|t| *t == ty),
        "回包未到箭头就挪了：{painted:?}"
    );
    land(&mut w, crate::source::SortBy::Type);
    let painted = paint(&mut w);
    assert!(painted.iter().any(|t| *t == ty));
    assert!(!painted.iter().any(|t| *t == up), "旧那一列的箭头还画着");
}

/// 🔴 **没有运行时的窗口点「在此打开终端」：出声，而且那句话画在窗口上**（不是静默什么都不发生）。
#[test]
fn opening_a_terminal_with_no_runtime_says_so_on_the_window() {
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    assert_eq!(w.term_notice(), None);
    assert!(!w.open_terminal_here(None), "没有运行时却说发出去了");
    let said = w.term_notice().expect("没有运行时，却一句话都没留下");
    let ctx = egui::Context::default();
    let _ = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    let painted = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    assert!(
        painted.iter().any(|t| t == &said),
        "那句话没画出来：{painted:?}"
    );
}

// 「在此打开终端」拼那一串的两条判据（三种形状 · 当前目录的形式与拒绝集）随拼法搬去本机后端：
//   `tests/backend/dial_terminal_tests.rs::the_open_terminal_command_keeps_its_three_shapes` ·
//   `::the_open_terminal_cwd_passes_real_names_and_refuses_what_quote_cannot_hold`（期望串一个字没改）。

// ════════════════════════════════════════════════════════════════════════
// 编辑器存盘 CAS（stale 让用户选「仍然覆盖 / 丢掉重开」）
// 要求：「读的那一刻与写的那一刻之间被别人改了 ⇒ stale，一个字节不写」。
// ════════════════════════════════════════════════════════════════════════

/// 真点一颗按钮（按它画出来的字找位置）：先一帧建 widget 表，再移过去，再点。
fn click_label(ctx: &egui::Context, w: &mut FileWindow, label: &str, t0: f64) {
    let _ = crate::find::testing::frame_text(ctx, w, Vec::new());
    let painted =
        crate::copy::testing::painted_text(ctx, egui::vec2(1280.0, 800.0), t0, Vec::new(), |ui| {
            w.frame_body(ui)
        });
    let at = crate::copy::testing::rects_of(&painted, label);
    assert_eq!(at.len(), 1, "这一帧上「{label}」不是恰好一颗：{at:?}");
    let pos = at[0].center();
    let _ = crate::copy::testing::painted_text(
        ctx,
        egui::vec2(1280.0, 800.0),
        t0 + 0.1,
        vec![egui::Event::PointerMoved(pos)],
        |ui| w.frame_body(ui),
    );
    let _ = crate::copy::testing::painted_text(
        ctx,
        egui::vec2(1280.0, 800.0),
        t0 + 0.2,
        crate::rows::testing::click_at(pos),
        |ui| w.frame_body(ui),
    );
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    for _ in guard_core::wall::rounds() {
        if f() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("到兜底上限还没等到：{what}");
}

/// ★★ **E §E11 那一形**：窗口开着一份文件 → 别人（机器页写别名块 / agent）在这期间写了它 → 回窗口存
/// ⇒ **不盖**：stale、编辑框一个字不动、盘上还是别人那一份、摆出「仍然覆盖」「丢掉改动，重新打开」两颗按钮；
/// 真点「仍然覆盖」⇒ 先重读拿此刻那一份的摘要再存 ⇒ 盘上 == 我的字、不再 dirty；
/// 再来一次、真点「丢掉改动，重新打开」⇒ 编辑框换成盘上此刻那一份。
/// 合成后端按 CAS 答（`find_testing::FakeBackend::cas`），走真通道、真点击。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_over_a_file_someone_else_changed_asks_instead_of_overwriting() {
    use crate::editor::{OVERWRITE_LABEL, REOPEN_LABEL};
    let path = "/srv/data/app.conf";
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("edit-cas")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![Row {
            name: "app.conf".into(),
            path: path.into(),
            is_dir: false,
            size: 20,
            lossy_name: false,
        }],
    );
    gate_all(&w);
    let be = crate::find::testing::FakeBackend::new(
        &["files-read-text", "files-write-text"],
        crate::find::testing::Declared::default(),
    );
    let disk = be.disk.clone();
    disk.lock().unwrap().insert(path.into(), "a=1\n".into());
    let wired = crate::find::testing::wire_up("edit-cas", be).await;
    w.attach_line(wired.line.clone());
    let ctx = egui::Context::default();

    assert!(w.begin_edit(0, None), "打开那一趟没发出去");
    until("打开到货", || w.edits.arrived()).await;
    assert!(w.settle_opened_edits());
    *w.editing_text_mut().unwrap() = "a=2\n".into();

    // 别人在这期间写了。
    disk.lock()
        .unwrap()
        .insert(path.into(), "a=1\nalias x=y\n".into());
    assert!(w.save_edit(None));
    until("存的结局到货", || w.edits.saved()).await;
    assert!(w.settle_saved_edits());
    {
        let p = w.editing().expect("stale 之后编辑面不见了");
        assert!(p.stale, "盘上被改过了，却没摆出让人选的那一步");
        assert_eq!(p.text, "a=2\n", "stale 把用户敲的字弄丢了");
        assert!(p.dirty());
        match p.last_save.clone() {
            Some(Err(why)) => assert!(why.contains("被改过"), "那句话没说清：{why}"),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        disk.lock().unwrap()[path],
        "a=1\nalias x=y\n",
        "stale 却盖掉了别人那一份"
    );

    // 真点「仍然覆盖」。
    click_label(&ctx, &mut w, &OVERWRITE_LABEL, 1.0);
    until("覆盖那一趟的结局", || w.edits.saved()).await;
    assert!(w.settle_saved_edits());
    let p = w.editing().unwrap();
    assert_eq!(p.last_save, Some(Ok(())), "仍然覆盖没存成");
    assert!(!p.stale && !p.dirty());
    assert_eq!(
        disk.lock().unwrap()[path],
        "a=2\n",
        "点了仍然覆盖，盘上不是我的字"
    );
    let cmds = wired.cmds();
    assert_eq!(
        cmds,
        vec![
            "files-read-text",
            "files-write-text",
            "files-read-text",
            "files-write-text"
        ],
        "仍然覆盖不是「先重读拿摘要、再带它存」"
    );

    // 再撞一次 stale，这回真点「丢掉改动，重新打开」。
    *w.editing_text_mut().unwrap() = "a=3\n".into();
    disk.lock().unwrap().insert(path.into(), "theirs\n".into());
    assert!(w.save_edit(None));
    until("第三趟存的结局", || w.edits.saved()).await;
    assert!(w.settle_saved_edits());
    assert!(w.editing().unwrap().stale);
    assert!(!w.edits.arrived());
    click_label(&ctx, &mut w, &REOPEN_LABEL, 2.0);
    until("重新打开到货", || w.edits.arrived()).await;
    assert!(w.settle_opened_edits());
    let p = w.editing().expect("重新打开之后编辑面不见了");
    assert_eq!(p.text, "theirs\n", "重新打开之后编辑框不是盘上此刻那一份");
    assert!(!p.stale && !p.dirty());
    assert_eq!(disk.lock().unwrap()[path], "theirs\n", "丢掉重开却动了盘");
}

/// 改权限那个框：没有运行时 / 没有通道 ⇒ 那一趟**当场**落没接上那一句（框上说出来，不静默、不猜），不预填、没有标题。
#[test]
fn gp1_a_chmod_box_without_a_line_says_it_has_no_line() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    assert_eq!(w.mode_probe.readout(), None, "还没摆框就有了现值");
    assert!(w.begin_chmod_rows(&[0]), "权限框没摆出来");
    assert_eq!(
        w.mode_probe.readout(),
        Some(crate::writeops::ModeReadout {
            title: String::new(),
            line: crate::shell::NO_LINE.to_string(),
            prefill: None,
            modes: vec![None],
        })
    );
    assert_eq!(w.write_prompt().map(|p| p.text.as_str()), Some(""));
}

/// ★ 改权限框的字全照本机后端那一份（合成后端用 `menu_tweak` 编一套自己的字）：窗口逐项读 `files-stat`，带着读到的 `modes` 问 `files-menu`，
/// 框的标题 · 底下那一行 · 预填恰是合成那几句，画出来的框上也是那几句。「复制为」的缺省名同样照回包 `copy_as`。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gp1_the_chmod_box_and_the_copy_as_name_are_what_the_menu_says() {
    use crate::find::testing::{synth_fs, wire_up, Declared, FakeBackend};
    let dir = format!("/srv/ccm-gp1-menu-{}", std::process::id());
    synth_fs::remove_all(&dir);
    let a = format!("{dir}/a.bin");
    synth_fs::write(&a, b"x");
    synth_fs::set_mode(&a, 0o640);
    let mut be = FakeBackend::new(&["files-stat"], Declared::default());
    be.menu_tweak = Some(|m| {
        if let Some(c) = m.chmod.as_mut() {
            c.title = "合成：改它".into();
            c.line = "合成：此刻 640".into();
            c.prefill = Some("600".into());
        }
        if m.copy_as.is_some() {
            m.copy_as = Some("合成：另一名".into());
        }
    });
    let wired = wire_up("gp1-menu", be).await;
    let mut w = crate::find::testing::window_on(&wired, &dir);
    *w.listing.rows.lock().unwrap() = vec![Listed::from(Row {
        name: "a.bin".into(),
        path: a.clone(),
        is_dir: false,
        size: 1,
        lossy_name: false,
    })];
    assert!(w.begin_chmod_rows(&[0]), "权限框没摆出来");
    let mut got = None;
    for _ in guard_core::wall::rounds() {
        got = w.mode_probe.readout();
        if got.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let got = got.expect("到兜底上限框上还没有那一框的字");
    assert_eq!(
        (
            got.title.as_str(),
            got.line.as_str(),
            got.prefill.as_deref()
        ),
        ("合成：改它", "合成：此刻 640", Some("600"))
    );
    let asked = wired
        .menus
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("没问 files-menu");
    assert_eq!(
        asked["modes"],
        serde_json::json!([0o640]),
        "问出去的 modes 不是逐项读回来的"
    );
    // 画一帧：框上恰是那几句，那一栏预填的是回包给的。
    let ctx = egui::Context::default();
    let paint = |w: &mut FileWindow, t: f64| {
        crate::copy::testing::painted_text(&ctx, egui::vec2(1280.0, 800.0), t, Vec::new(), |ui| {
            w.frame_body(ui)
        })
    };
    let _ = paint(&mut w, 0.1);
    let painted = paint(&mut w, 0.2);
    for said in ["合成：改它", "合成：此刻 640"] {
        assert!(
            !crate::copy::testing::rects_of(&painted, said).is_empty(),
            "框上没有「{said}」"
        );
    }
    assert_eq!(w.write_prompt().map(|p| p.text.as_str()), Some("600"));
    w.write_prompt = None;
    // 「复制为」：缺省名照回包。
    w.selection.clear();
    pick_row(&mut w, 0);
    assert!(
        crate::find::testing::perform_now_async(&mut w, crate::select::Action::Copy).await,
        "复制为框没摆出来"
    );
    assert_eq!(
        w.copy_prompt().map(|p| p.new_name.as_str()),
        Some("合成：另一名")
    );
    synth_fs::remove_all(&dir);
}

/// P2⁗：现值那一趟**真上线**：挂一台合成后端（它按合成盘上那一条答 `files-stat`，`mode` 取那一条的权限位），逐项问、按序交回；
/// 不在的那一项 ⇒ `None`（读不到，不猜）。异源：期望的权限位是本测试自己在合成盘上设下去的。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gp1_the_mode_probe_asks_files_stat_per_target_over_the_wire() {
    use crate::find::testing::{synth_fs, wire_up, Declared, FakeBackend};
    let dir = format!("/srv/ccm-gp1-modes-{}", std::process::id());
    synth_fs::remove_all(&dir);
    let a = format!("{dir}/a.bin");
    let b = format!("{dir}/b.bin");
    for (f, m) in [(&a, 0o640_u32), (&b, 0o600)] {
        synth_fs::write(f, b"x");
        synth_fs::set_mode(f, m);
    }
    let wired = wire_up(
        "gp1-modes",
        FakeBackend::new(&["files-stat"], Declared::default()),
    )
    .await;
    let origin = comms_inward::origin::Origin::named(wired.origin.clone());
    let paths: Vec<String> = vec![a, b, format!("{dir}/gone.bin")];
    let got = crate::writeops::probe_modes(&wired.line, &origin, &paths).await;
    assert_eq!(got, vec![Some(0o640), Some(0o600), None]);
    let asked: Vec<String> = wired
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|v| v["cmd"] == "files-stat")
        .map(|v| v["args"]["path"].as_str().unwrap_or("").to_string())
        .collect();
    assert_eq!(asked, paths, "逐项各问一次、按序");
    synth_fs::remove_all(&dir);
}

// ════════════════════════════════════════════════════════════════════════
// 有损名全寻址
// 要求：「有损名的进目录 / 复制 / 下载 / 编辑 —— 窗口的当前目录与这几条用的是整条路径字符串，
// 整条寻址链要换成字节（`source.rs` 头注那一刀）；改名成正常名之后就都能做」。下载那一格按 `§4.1`（SFTP 库寻址不到）维持不做。
// ════════════════════════════════════════════════════════════════════════

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

async fn wait_for(wired: &crate::find::testing::Wired, cmd: &str, n: usize) {
    for _ in guard_core::wall::rounds() {
        if wired.count(cmd) >= n {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("到兜底上限线上还没有第 {n} 条 `{cmd}`：{:?}", wired.cmds());
}

fn last_args(wired: &crate::find::testing::Wired, cmd: &str) -> serde_json::Value {
    wired
        .log
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|r| r["cmd"] == cmd)
        .map(|r| r["args"].clone())
        .unwrap_or_else(|| panic!("线上没有 `{cmd}`"))
}

/// 进一个有损名目录（按字节）⇒ 列目录发 `{"b16": …}`；里面一个有损名文件：算大小 / 读文本 / 复制为 / 删除，
/// 线上的路径（或根 ＋ 尾段）逐格等于手算的字节；上一级按字节回到 `/srv`；有损目录里上传（开单的落点目录）/ 搜索 / 开终端也按字节。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lossy_directory_is_entered_and_everything_inside_is_addressed_by_its_bytes() {
    use crate::find::testing::{window_on, wire_up, Declared, FakeBackend};
    use crate::select::{Action, Intent};
    let wired = wire_up(
        "w5-lossy",
        FakeBackend::new(
            &[
                "files-ls",
                "files-size",
                "files-read-text",
                "files-copy",
                "files-stat",
                "transfer-copy",
                "files-delete",
                "files-index-status",
                "files-browse",
                "files-index-rebuild",
                "files-find",
                filewin_contract::TERMINAL_OPEN_OP,
            ],
            Declared::default(),
        ),
    )
    .await;
    let mut w = window_on(&wired, "/srv");
    let b16 = |b: &[u8]| serde_json::json!({ "b16": hex(b) });
    let dir = Listed {
        raw_name: Some(b"d\xff".to_vec()),
        ..Listed::from(Row {
            name: "d\u{FFFD}".into(),
            path: "/srv/d\u{FFFD}".into(),
            is_dir: true,
            size: 0,
            lossy_name: true,
        })
    };
    *w.listing.rows.lock().unwrap() = vec![dir];
    let before = wired.count("files-ls");
    assert!(w.activate(0), "有损名目录（带字节）进不去");
    assert_eq!(w.cwd_raw.as_deref(), Some(&b"/srv/d\xff"[..]));
    wait_for(&wired, "files-ls", before + 1).await;
    assert_eq!(last_args(&wired, "files-ls")["path"], b16(b"/srv/d\xff"));
    // 先等这一趟列目录的应答落地：它晚到的话会盖掉下面摆进去的那一行（慢的机器上真发生过）。
    for _ in guard_core::wall::rounds() {
        if !w.listing.is_loading() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(!w.listing.is_loading(), "到兜底上限目录还没列完");
    *w.listing.error.lock().unwrap() = None;
    // 里面一个有损名文件。
    let file = Listed {
        raw_name: Some(b"f\xfe".to_vec()),
        ..Listed::from(Row {
            name: "f\u{FFFD}".into(),
            path: "/srv/d\u{FFFD}/f\u{FFFD}".into(),
            is_dir: false,
            size: 3,
            lossy_name: true,
        })
    };
    *w.listing.rows.lock().unwrap() = vec![crate::find::testing::gated(file)];
    w.apply_intent(Intent::SelectAll, 0.0, None);
    // 算大小（菜单上算大小只给目录与多选；这里看的是寻址按字节，直接走那一口）。
    assert!(w.start_sizes(&[0], None), "{:?}", w.key_notice());
    wait_for(&wired, "files-size", 1).await;
    assert_eq!(
        last_args(&wired, "files-size")["path"],
        b16(b"/srv/d\xff/f\xfe")
    );
    // 读文本（编辑）。
    assert!(
        w.begin_edit(0, None),
        "{:?}",
        w.listing.error.lock().unwrap()
    );
    wait_for(&wired, "files-read-text", 1).await;
    assert_eq!(
        last_args(&wired, "files-read-text")["path"],
        b16(b"/srv/d\xff/f\xfe")
    );
    // 复制为（同目录，新名字 g）：一组一项（带票），同名由那台探（缺 `on_exists` ＝ 先探、有同名回 `exists`），窗口自己不问 `files-stat`。
    let stats = wired.count("files-stat");
    assert!(w.begin_copy(0));
    w.copy_prompt.as_mut().unwrap().new_name = "g".into();
    assert!(w.confirm_copy(None));
    wait_for(&wired, "files-copy", 1).await;
    let mut copy = last_args(&wired, "files-copy");
    assert!(copy["ticket"].as_str().is_some(), "复制为没带票：{copy}");
    copy.as_object_mut().unwrap().remove("ticket");
    assert_eq!(
        copy,
        serde_json::json!({ "root": b16(b"/srv/d\xff"), "items": [{ "from": b16(b"f\xfe"), "to": "g" }], "single": true })
    );
    assert_eq!(
        wired.count("files-stat"),
        stats,
        "复制为时窗口又自己探了同名"
    );
    // 删除（写面：根是当前目录的字节）。
    assert!(crate::find::testing::perform_now_async(&mut w, Action::Delete).await);
    for _ in guard_core::wall::rounds() {
        if w.write_board.is_asking() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(w.write_board.settle(true), "删除那一问没摆出来");
    wait_for(&wired, "files-delete", 1).await;
    let mut del = last_args(&wired, "files-delete");
    assert!(del["ticket"].as_str().is_some(), "删一组没带票：{del}");
    del.as_object_mut().unwrap().remove("ticket");
    assert_eq!(
        del,
        serde_json::json!({ "root": b16(b"/srv/d\xff"), "items": [{ "rel": b16(b"f\xfe") }] })
    );
    // 有损目录里上传 / 搜索 / 开终端都按字节做（此前 W5-FILES 出声拒）。
    // 搜索（当前目录以下）：范围与重走的根按字节上线（浏览名单由窗口那一级交，`Workspace::settle_dirs`）。
    w.set_search_whole(false);
    assert!(w.fire_search(None, true), "有损目录里搜索没起来");
    wait_for(&wired, "files-index-rebuild", 1).await;
    assert_eq!(last_args(&wired, "files-find")["under"], b16(b"/srv/d\xff"));
    assert_eq!(
        last_args(&wired, "files-index-rebuild")["path"],
        b16(b"/srv/d\xff")
    );
    // 上传：那一组 `transfer-copy` 的落点目录按字节（同名在那台探，窗口不再自己问 `files-stat`）。
    let stats = wired.count("files-stat");
    assert!(w.start_drop(&["/tmp/up.txt".to_string()], None));
    wait_for(&wired, "transfer-copy", 1).await;
    assert_eq!(
        last_args(&wired, "transfer-copy")["to_dir"],
        b16(b"/srv/d\xff")
    );
    assert_eq!(wired.count("files-stat"), stats, "上传时窗口又自己探了同名");
    // 开终端：窗口只交意图，当前目录按字节交给 monitor 接的那一问（`cd` 那一串的字节形在后端拼，
    //   判据 `tests/backend/dial_terminal_tests.rs::the_open_terminal_cwd_passes_real_names_and_refuses_what_quote_cannot_hold`）。
    assert!(w.open_terminal_here(None), "有损目录里开终端那一问没发出去");
    wait_for(&wired, filewin_contract::TERMINAL_OPEN_OP, 1).await;
    assert_eq!(
        last_args(&wired, filewin_contract::TERMINAL_OPEN_OP),
        serde_json::json!({ "cwd": b16(b"/srv/d\xff") })
    );
    // 上一级：按字节回到 `/srv`（它是合法 UTF-8 ⇒ 字节那一格清掉）。
    w.navigate_up();
    assert_eq!((w.cwd.as_str(), w.cwd_raw.clone()), ("/srv", None));
}

/// 要求：改了显示缩放（或拖到另一块缩放不同的屏）之后，文件窗口再夹一次 —— 按那一刻所在那块屏的工作区。
/// 100% 下开窗：1280×800 点的内框（标题栏 30 点）放不进 1280×712 的工作区 ⇒ 用种子那块夹一次；同一缩放下再来一帧 ⇒ 不动（不跟人抢窗口大小）。
/// 改到 125%：系统照原逻辑尺寸放大（外框 1280×742 点 ＝ 1600×927.5 像素），工作区变成 1280×700（任务栏变高）⇒ 再夹一次、按的是此刻问到的那块；
/// 夹完的外框换回像素落在工作区里（期望手算）。问不到此刻的工作区 ⇒ 不夹（不拿开窗那块屏去拽它）。
#[test]
fn a_rescaled_file_window_is_fitted_again_into_the_work_area_it_is_on_now() {
    use egui::{pos2, vec2, Rect, ViewportCommand};
    let seed = filewin_contract::WorkArea {
        x: 0,
        y: 0,
        w: 1280,
        h: 712,
    };
    let now = filewin_contract::WorkArea {
        x: 0,
        y: 0,
        w: 1280,
        h: 700,
    };
    let mut memo = None;
    let outer = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 830.0));
    let inner = Rect::from_min_size(pos2(0.0, 30.0), vec2(1280.0, 800.0));
    let first = super::fit_step(&mut memo, 1.0, 1.0, outer, inner, Some(seed), |_| {
        panic!("开窗那一次用种子，不问")
    });
    assert_eq!(first.len(), 2, "开窗那一次没夹：{first:?}");
    let again = super::fit_step(&mut memo, 1.0, 1.0, outer, inner, Some(seed), |_| Some(now));
    assert!(again.is_empty(), "同一缩放下又夹了：{again:?}");
    // 改到 125%：外框 / 内框按原逻辑尺寸（点）放大。
    let outer = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 742.0));
    let inner = Rect::from_min_size(pos2(0.0, 30.0), vec2(1280.0, 712.0));
    let mut asked = None;
    let got = super::fit_step(&mut memo, 1.25, 1.25, outer, inner, Some(seed), |at| {
        asked = Some(at);
        Some(now)
    });
    assert_eq!(asked, Some((800, 464)), "该按外框中点（像素）问那块屏");
    let [ViewportCommand::InnerSize(size), ViewportCommand::OuterPosition(at)] = got.as_slice()
    else {
        panic!("改缩放之后该发「缩内框 ＋ 挪外框」两条，实得 {got:?}");
    };
    let chrome = (outer.height() - inner.height()) * 1.25;
    let (w, h) = (size.x * 1.25, size.y * 1.25 + chrome);
    let (x, y) = (at.x * 1.25, at.y * 1.25);
    assert!(x >= 0.0 && y >= 0.0, "外框左上出了工作区：({x},{y})");
    assert!(
        x + w <= 1280.5 && y + h <= 700.5,
        "外框出了工作区：{w}×{h} 于 ({x},{y})"
    );
    // 同一缩放下再来一帧 ⇒ 不动；再改缩放但问不到此刻的工作区 ⇒ 不夹。
    assert!(
        super::fit_step(&mut memo, 1.25, 1.25, outer, inner, Some(seed), |_| Some(
            now
        ))
        .is_empty()
    );
    assert!(super::fit_step(&mut memo, 1.5, 1.5, outer, inner, Some(seed), |_| None).is_empty());
}

/// 要求：文件窗口也夹进工作区。
/// 1.5 倍缩放下一扇 800×620 点的窗（外框左上 (100,50) 点）⇒ 物理 1200×930 放不进 1280×712 的工作区 ⇒
/// 内框缩到 1176×667 像素、外框挪到 (80,0) 像素，换回点（期望手算）；放得下 ⇒ 一条命令都不发。
/// 在执行链上：monitor 算好工作区进种子（`entry.rs`），窗口进程把它交给开窗那一处（`proc.rs`）。
#[test]
fn the_file_window_is_fitted_into_the_work_area_it_was_handed() {
    use egui::{pos2, vec2, Rect, ViewportCommand};
    let work = filewin_contract::WorkArea {
        x: 0,
        y: 0,
        w: 1280,
        h: 712,
    };
    let outer = Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 620.0));
    let inner = Rect::from_min_size(pos2(108.0, 80.0), vec2(784.0, 590.0));
    let got = super::fit_commands(outer, inner, 1.5, work);
    let [ViewportCommand::InnerSize(size), ViewportCommand::OuterPosition(at)] = got.as_slice()
    else {
        panic!("该发「缩内框 ＋ 挪外框」两条，实得 {got:?}");
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    assert!(near(size.x, 784.0) && near(size.y, 667.0 / 1.5), "{size:?}");
    assert!(near(at.x, 80.0 / 1.5) && near(at.y, 0.0), "{at:?}");
    let small = Rect::from_min_size(pos2(10.0, 10.0), vec2(400.0, 300.0));
    assert!(super::fit_commands(small, small, 1.0, work).is_empty());
    let entry = guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/filewin/entry.rs"
    ));
    assert!(
        entry.contains(".and_then(crate::work_area_of)"),
        "开窗入口没把工作区放进种子"
    );
    let proc =
        guard_core::production_code(include_str!("../../../src/frontend/filewin/src/proc.rs"));
    assert!(
        proc.contains("req.work_area,"),
        "窗口进程没把工作区交给开窗那一处"
    );
}

/// 🔴 **整窗缩放**：Ctrl + = 放大一步、Ctrl + - 缩小一步、Ctrl + 0 回 100%、Ctrl + 滚轮按滚的量；
/// 改了就记进视图文件，重开（再读那份文件）还是那个数。
#[test]
fn zoom_keys_and_wheel_change_the_zoom_and_it_survives_a_reopen() {
    let dir = std::env::temp_dir().join(format!("ccm-filewin-zoom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("filewin-view.json");
    let mut ws =
        crate::workspace::Workspace::new(remote_window_with_rows("/l", vec![file_row("a")]));
    ws.memo = crate::workspace::ViewMemo::open(Some(file.clone()));
    assert_eq!(ws.memo.zoom(), 1.0, "没记过却不是 100%");
    let ctx = egui::Context::default();
    let mut t = 0.0;
    // 按一下，再跑一帧（egui 的缩放在下一帧开头才生效）。
    let mut press = |ws: &mut crate::workspace::Workspace, ev: egui::Event| {
        for events in [vec![ev], Vec::new()] {
            t += 1.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                time: Some(t),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| ws.frame(ui))
                .drop_without_applying_deltas();
        }
        ctx.zoom_factor()
    };
    let key = |k: egui::Key| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    assert_eq!(press(&mut ws, key(egui::Key::Equals)), 1.1);
    assert_eq!(press(&mut ws, key(egui::Key::Minus)), 1.0);
    assert_eq!(press(&mut ws, key(egui::Key::Minus)), 0.9);
    assert_eq!(press(&mut ws, key(egui::Key::Num0)), 1.0);
    let z = press(&mut ws, egui::Event::Zoom(1.5));
    assert!((z - 1.5).abs() < 1e-4, "Ctrl + 滚轮没缩放：{z}");
    assert_eq!(
        crate::workspace::ViewMemo::open(Some(file.clone())).zoom(),
        1.5,
        "重开之后不是上次的缩放"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 🔴 **预览开关记住上次的**：没记过 ⇒ 关着；Alt+P 开了 ⇒ 记进视图文件，
/// 重开窗（照那份文件摆）预览开着；再关、再重开 ⇒ 关着。缩放与它同住一份文件，改一样不冲掉另一样。
#[test]
fn the_preview_switch_survives_a_reopen_and_keeps_the_zoom() {
    let dir = std::env::temp_dir().join(format!("ccm-filewin-pvmemo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("filewin-view.json");
    let reopen = || {
        let mut ws =
            crate::workspace::Workspace::new(remote_window_with_rows("/l", vec![file_row("a")]));
        ws.restore_view(crate::workspace::ViewMemo::open(Some(file.clone())));
        ws
    };
    let ctx = egui::Context::default();
    let mut t = 0.0;
    let mut press = |ws: &mut crate::workspace::Workspace, key: egui::Key, modifiers| {
        for events in [
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            Vec::new(),
        ] {
            t += 1.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                time: Some(t),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| ws.frame(ui))
                .drop_without_applying_deltas();
        }
    };
    let mut ws = reopen();
    assert!(ws.preview.is_none(), "没记过却开着预览");
    press(&mut ws, egui::Key::Equals, egui::Modifiers::COMMAND);
    press(&mut ws, egui::Key::P, egui::Modifiers::ALT);
    assert!(ws.preview.is_some(), "Alt+P 没开预览");
    let ws = reopen();
    assert!(ws.preview.is_some(), "重开之后预览没照上次开着");
    assert_eq!(ws.memo.zoom(), 1.1, "记预览把缩放冲掉了");
    let mut ws = reopen();
    press(&mut ws, egui::Key::P, egui::Modifiers::ALT);
    assert!(ws.preview.is_none(), "Alt+P 没关预览");
    let ws = reopen();
    assert!(ws.preview.is_none(), "关了再重开预览却开着");
    assert_eq!(ws.memo.zoom(), 1.1, "记预览把缩放冲掉了");
    let _ = std::fs::remove_dir_all(&dir);
}

// ════════════════════════════════════════════════════════════════════════
// 文件窗口的行为缺陷（同类后台活一次一趟 · 下载可停 · 列表落地 · 框里说原因 · 结局看得到 · 隐藏文件 · 命中不每帧克隆）
// ════════════════════════════════════════════════════════════════════════

/// 一组上传还在跑时再拖一组进来：照样起，是「进度」表里**独立的一行**、另一张票；**停上一组不碰新的这一组**
/// （一组一块看板 —— 此前一类只有一块，只能一次一趟）。下载同理：在下的时候再要下载，照样摆「存到哪儿」。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_trip_of_the_same_kind_runs_beside_the_first_and_leaves_its_stop_alone() {
    let (mut w, log) = crate::transfer::tests::one_line_window(Some(Default::default()));
    assert!(
        w.start_drop(&["/tmp/x/first.bin".to_string()], None),
        "第一组没起来"
    );
    assert!(
        w.start_drop(&["/tmp/x/late.bin".to_string()], None),
        "上一组还在跑，第二组没起来"
    );
    let boards: Vec<crate::batch::BatchBoard> = w
        .progress
        .jobs()
        .into_iter()
        .map(|j| match j.trip {
            crate::progress::Trip::Batch { board, .. } => board,
            _ => panic!("上传那一行不是一组"),
        })
        .collect();
    assert_eq!(boards.len(), 2, "两组上传不是「进度」表里的两行");
    assert_ne!(boards[0].ticket(), boards[1].ticket(), "两组同一张票");
    // 撤的那一手由起跑那一侧装（tokio 那条），装在发出去之前 ⇒ 两组都发出去了再停。
    tokio::time::timeout(guard_core::wall::CEILING, async {
        while log
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, s, _)| s == crate::transfer::tests::CMD_RUN)
            .count()
            < 2
        {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("两组没都发出去");
    assert!(boards[0].stop(), "第一组停不下");
    assert!(boards[0].stopping());
    assert!(!boards[1].stopping(), "停第一组把第二组也停了");
    // 下载：一组在下 ⇒ 菜单 / 键盘再要下载照样起存盘框（这扇窗没有运行时 ⇒ 框起不来、说一句，但要下的那一项记下了）。
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    let (pull, _) = pull_board(&w, "big.iso");
    w.adopt_trip(pull, None, None);
    pick_row(&mut w, 0);
    crate::find::testing::perform_now_async(&mut w, crate::select::Action::Download).await;
    assert!(w.pull_want().is_some(), "在下的时候再要下载，没起存盘框");
}

/// 下载一项那一行（一组）：`name` 那一项从这一台到本机 `/tmp`。
fn pull_board(w: &FileWindow, name: &str) -> (crate::progress::Trip, crate::batch::BatchBoard) {
    let job = crate::download::one_job(
        &w.source.origin(),
        cmd_wire::files::WirePath::from(format!("/srv/{name}").as_str()),
        name,
        &format!("/tmp/{name}"),
    )
    .unwrap();
    let board = crate::batch::BatchBoard::new(job, crate::batch::Kind::Download);
    (
        crate::progress::Trip::Batch {
            board: board.clone(),
            icon: egui_phosphor::regular::DOWNLOAD_SIMPLE,
        },
        board,
    )
}

/// 「进度」表上在下的那一行有「停」：点了 ⇒ 交出停哪一趟、那一组的撤真的拨下去（`files-batch-stop` 那一手）；
/// 下一组是另一块看板，不被上一组的停拦下。
#[test]
fn a_download_in_flight_can_be_stopped_from_its_row_in_the_progress_table() {
    let ctx = egui::Context::default();
    let progress = crate::progress::Progress::default();
    let w = remote_window_with_rows("/srv", Vec::new());
    let (trip, board) = pull_board(&w, "big.iso");
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let sent = sent.clone();
        board.set_stopper(std::sync::Arc::new(move |()| {
            sent.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));
    }
    progress.add(trip, None, None);
    let mut t = 0.0;
    let mut acted = None;
    let mut paint = |ev: Vec<egui::Event>, acted: &mut Option<crate::progress::Act>| {
        t += 0.5;
        crate::copy::testing::painted_text(&ctx, egui::vec2(1280.0, 800.0), t, ev, |ui| {
            if let Some(a) = crate::progress::table_ui(ui, &progress, false).0 {
                *acted = Some(a);
            }
        })
    };
    let _ = paint(Vec::new(), &mut acted);
    let painted = paint(Vec::new(), &mut acted);
    let stop = format!(
        "{} {}",
        egui_phosphor::regular::STOP,
        copy_text("rsFilewinProgress.action.stop", &[])
    );
    let at = crate::copy::testing::rects_of(&painted, &stop);
    assert_eq!(at.len(), 1, "在下的那一行上没有「停」：{painted:?}");
    let pos = at[0].center();
    let _ = paint(vec![egui::Event::PointerMoved(pos)], &mut acted);
    let _ = paint(crate::rows::testing::click_at(pos), &mut acted);
    let Some(crate::progress::Act::Stop(id)) = acted else {
        panic!("点了「停」却没交出停哪一趟：{acted:?}");
    };
    assert!(progress.stop(id));
    assert_eq!(
        sent.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "点了停，这一组的撤没拨下去"
    );
    let (_, next) = pull_board(&w, "next.iso");
    assert!(!next.stopping(), "上一组的停拦下了下一组");
}

/// 列表还在路上时换了排序：换档重列了一趟，出发时那一档的那一屏落地时作废（表头不许指着一列、行却是另一种序）。
#[test]
fn a_listing_that_lands_after_the_sort_changed_is_dropped() {
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    let mine = w.listing.start();
    assert!(w.click_header(crate::source::SortBy::Size));
    let landed = [file_row("a"), file_row("b")];
    assert!(
        !store_listed_if_current(
            &w.listing,
            mine,
            Ok(crate::find::testing::reply_of_rows(
                &landed,
                crate::find::testing::plain_head(2)
            ))
        ),
        "出发时那一档的那一屏落了地"
    );
    assert!(names(&w).is_empty());
}

fn names_of(rows: &[Listed]) -> Vec<String> {
    rows.iter().map(|r| r.name.clone()).collect()
}

/// 同一个目录两趟列表在飞（F5 之后紧接着删了一个文件、删完又列一趟）：后发的先回、先发的后回 ⇒ 先发的那份丢掉，
/// 刚删的文件不被摆回来。
#[test]
fn of_two_listings_of_the_same_directory_only_the_last_one_sent_lands() {
    let l = Listing::default();
    let row = |n: &str| Listed::plain(file_row(n));
    let f5 = l.start();
    let after_delete = l.start();
    assert!(store_if_current(&l, after_delete, Ok(vec![row("kept")])));
    assert!(
        !store_if_current(&l, f5, Ok(vec![row("kept"), row("deleted")])),
        "先发的那一趟后到，把刚删的文件又摆了回来"
    );
    assert_eq!(names_of(&l.rows.lock().unwrap()), vec!["kept"]);
    assert!(!l.is_loading());
}

/// 就地改名填错：原因挂在**那一格下面**，那一格留着；不画到列表上方那一行。
#[test]
fn a_bad_name_is_explained_under_the_cell() {
    let ctx = egui::Context::default();
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.txt")]);
    assert!(w.begin_rename(0));
    w.write_prompt.as_mut().unwrap().text = "sub/b.txt".into();
    assert!(!w.confirm_write(None));
    let why = w.prompt_error().expect("填错了却没说");
    let mut t = 0.0;
    let mut paint = |w: &mut FileWindow| {
        t += 0.5;
        crate::copy::testing::painted_text(&ctx, egui::vec2(1280.0, 800.0), t, Vec::new(), |ui| {
            w.frame_body(ui)
        })
    };
    let _ = paint(&mut w);
    let painted = paint(&mut w);
    let said = crate::copy::testing::rects_of(&painted, &why);
    let cell = crate::copy::testing::rects_of(&painted, "sub/b.txt");
    assert_eq!((said.len(), cell.len()), (1, 1), "{painted:?}");
    assert!(
        said[0].top() >= cell[0].bottom(),
        "原因没挂在那一格下面：原因 {:?} · 那一格 {:?}",
        said[0],
        cell[0]
    );
    assert!(w.write_prompt().is_some(), "填错了，那一格却收掉了");
    assert!(w.listing.error.lock().unwrap().is_none());
}

/// 「进度」表收起着：传完了（成功）⇒ 不自己摊开、状态栏那一颗还在（表里有一行）、没有红点；
/// 有失败 ⇒ 自己摊开、红点亮着；人收起来红点还在，人自己再点开才算看过。
#[test]
fn a_transfer_outcome_is_not_lost_behind_a_collapsed_table() {
    use cmd_wire::files::batch::ItemState;
    let progress = crate::progress::Progress::default();
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    let (trip, pull) = pull_board(&w, "ok.bin");
    progress.add(trip, None, None);
    ended(&pull, &[ItemState::Done], "已复制 1 项");
    progress.settle(0);
    assert!(!progress.is_empty(), "传完了，状态栏上那一颗没了");
    assert!(!progress.is_open(), "成功也自己摊开了");
    assert!(!progress.unseen_fail(), "成功也亮了红点");
    let (_, up) = adopt_upload(&mut w);
    let trip = w
        .progress
        .jobs()
        .into_iter()
        .next()
        .map(|j| j.trip)
        .unwrap();
    progress.add(trip, Some("/srv/data".into()), None);
    ended(&up, &[ItemState::Failed], "上传 1 项 · 失败 ×1");
    progress.settle(0);
    assert!(progress.is_open(), "有失败，那张表却还收着");
    assert!(progress.unseen_fail(), "有失败，状态栏上没有红点");
    progress.set_open(false);
    assert!(progress.unseen_fail(), "收起来红点就没了 —— 失败没人看过");
    progress.set_open(true);
    assert!(!progress.unseen_fail(), "人点开看过了，红点还在");
}

/// 隐藏文件关着时跳到一个隐藏文件：打开显示隐藏文件、照样跳过去、说一句（此前说「它可能刚被删掉或改了名」）。
#[test]
fn revealing_a_hidden_file_shows_hidden_files_instead_of_calling_it_gone() {
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.txt"), file_row(".env")]);
    // 后端那一格（名字点开头算隐藏，同 `files/class.rs::hidden`）。
    for r in w.listing.rows.lock().unwrap().iter_mut() {
        r.hidden = r.name.starts_with('.');
    }
    assert!(w.set_show_hidden(false));
    assert!(names(&w).iter().all(|n| n != ".env"));
    w.set_reveal(".env");
    let got = w.take_reveal_offset(20.0);
    assert!(
        matches!(got, Some(Ok(_))),
        "跳到隐藏文件被说成不在：{got:?}"
    );
    assert!(w.shows_hidden(), "没有打开显示隐藏文件");
    assert_eq!(w.reveal_name(), Some(".env"));
    assert_eq!(
        w.key_notice(),
        Some(copy_text("rsFilewinShell.reveal.hiddenShown", &[("want", ".env")]).as_str())
    );
}

/// 命中几千条：落地一趟才重建一次行（整份克隆那个口子生产段够不着，由可见性守）。
#[test]
fn thousands_of_hits_are_not_cloned_every_frame() {
    let ctx = egui::Context::default();
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    w.query = "x".into();
    // 范围是当前目录以下：每帧都要比一次范围（那一比也不许克隆整份）。
    w.search_whole = false;
    let hits: Vec<crate::find::Hit> = (0..3000)
        .map(|i| crate::find::Hit {
            path: format!("/srv/data/x{i}").into_bytes(),
            ..Default::default()
        })
        .collect();
    let mine = w.search.start();
    crate::find::store_if_current(
        &w.search,
        mine,
        &crate::find::Asked {
            query: "x".into(),
            under: Some(w.cwd_path()),
            ..Default::default()
        },
        crate::find::Round {
            outcome: Some(crate::find::FindOutcome {
                total_hits: hits.len(),
                hits,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let mut t = 0.0;
    let mut paint = |w: &mut FileWindow| {
        t += 0.5;
        crate::copy::testing::painted_text(&ctx, egui::vec2(1280.0, 800.0), t, Vec::new(), |ui| {
            w.frame_body(ui)
        })
    };
    let _ = paint(&mut w);
    let rows = w.hit_rows();
    for _ in 0..5 {
        let _ = paint(&mut w);
    }
    assert!(
        std::sync::Arc::ptr_eq(&rows, &w.hit_rows()),
        "没有新的一趟落地，命中那几千行每帧重拼"
    );
    assert_eq!(rows.len(), 3000);
}

/// 目录里有几项读不出来（后端照数、没列出）：列表上方说一句，与截断那一句同一个位置。
#[test]
fn entries_that_could_not_be_read_are_said() {
    let ctx = egui::Context::default();
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.txt")]);
    let mine = w.listing.start();
    assert!(store_listed_if_current(
        &w.listing,
        mine,
        Ok(crate::find::testing::reply_of_rows(
            &[file_row("a.txt")],
            cmd_wire::files::LsHead {
                unreadable: 3,
                total: 4,
                ..crate::find::testing::plain_head(1)
            },
        )),
    ));
    let painted = crate::copy::testing::painted_text(
        &ctx,
        egui::vec2(1280.0, 800.0),
        0.5,
        Vec::new(),
        |ui| w.frame_body(ui),
    );
    let line = copy_text("rsFilewinShell.frame.unreadable", &[("n", "3")]);
    assert_eq!(
        crate::copy::testing::rects_of(&painted, &line).len(),
        1,
        "{painted:?}"
    );
}

/// 等就地那一趟回来。**带上限，绝不挂死**。
async fn settle_inline_of(w: &mut FileWindow) {
    for _ in guard_core::wall::rounds() {
        if w.settle_inline() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("到兜底上限就地那一趟还没回来");
}

/// 就地改名：名字被占了（后端 `exists`）⇒ 那一格留着、下面说「x 已存在」；
/// 改成了 ⇒ 那一格收掉、选中新名字、回执「已改名为 x」带［撤销］，撤销那一件 ＝ 改回原名；点撤销 ⇒ 那一件真上线、不再出回执。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_inline_rename_says_exists_under_the_cell_or_lands_with_an_undo() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("inline-rename")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![file_row("a.txt")],
    );
    gate_all(&w);
    let wired = crate::find::testing::wire_up(
        "inline-rename",
        crate::find::testing::FakeBackend::new(
            &["files-rename", "files-ls"],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    w.attach_line(wired.line.clone());
    assert!(w.begin_rename(0));
    w.write_prompt.as_mut().unwrap().text = "exists.txt".into();
    assert!(w.confirm_write(None), "合法名字却没发出去");
    settle_inline_of(&mut w).await;
    assert_eq!(
        w.prompt_error().as_deref(),
        Some(&*copy_core::copy_text(
            "addMachine.err.taken",
            &[("name", "exists.txt")]
        )),
        "名字被占了，那一格下面说的不对"
    );
    assert!(w.write_prompt().is_some(), "名字被占了，那一格却收掉了");
    assert!(w.receipt_undo.is_none(), "没改成却给了回执");
    // 换一个名字 ⇒ 改成。
    w.write_prompt.as_mut().unwrap().text = "b.txt".into();
    assert!(w.confirm_write(None));
    settle_inline_of(&mut w).await;
    assert!(w.write_prompt().is_none(), "改成了，那一格还摆着");
    assert_eq!(w.reveal_name(), Some("b.txt"), "新名字没被选中");
    let (text, undo) = w.receipt_undo.take().expect("改成了却没有带撤销的回执");
    assert_eq!(
        text,
        copy_core::copy_text("rsFilewinWriteops.inline.renamed", &[("name", "b.txt")])
    );
    assert_eq!(
        undo,
        vec![WriteOp::Rename {
            from: "/srv/data/b.txt".into(),
            name: "a.txt".into(),
            raw: None
        }]
    );
    let renames = |w: &crate::find::testing::Wired| -> Vec<serde_json::Value> {
        w.log
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r["cmd"] == "files-rename")
            .map(|r| r["args"].clone())
            .collect()
    };
    assert_eq!(renames(&wired).len(), 2);
    // 点撤销 ⇒ 改回去那一件上线（不问），做完不再出回执。
    let before = w.write_board.rounds();
    assert!(w.start_undo(undo, None));
    for _ in guard_core::wall::rounds() {
        if w.write_board.rounds() > before {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        renames(&wired).last(),
        Some(
            &serde_json::json!({ "root": "/srv/data", "from": "b.txt", "to": "a.txt", "single": true })
        ),
        "撤销那一件不是改回原名"
    );
    w.settle_finished_writes();
    assert!(
        w.receipt_undo.is_none() && w.receipt.is_none(),
        "撤销本身又出了回执"
    );
}

/// 改权限直接做（不问）⇒ 回执「已把 x 改成 755」带［撤销］，撤销那一件 ＝ 改回后端回的 `before`。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chmod_is_done_without_asking_and_offers_the_backends_before_as_undo() {
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("chmod-undo")),
        "/srv/data".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![file_row("deploy.sh")],
    );
    let wired = crate::find::testing::wire_up(
        "chmod-undo",
        crate::find::testing::FakeBackend::new(
            &["files-chmod", "files-stat", "files-ls"],
            crate::find::testing::Declared::default(),
        ),
    )
    .await;
    w.attach_line(wired.line.clone());
    assert!(w.begin_chmod_rows(&[0]));
    w.write_prompt.as_mut().unwrap().text = "755".into();
    assert!(w.confirm_write(None));
    for _ in guard_core::wall::rounds() {
        if w.write_board.rounds() >= 1 {
            break;
        }
        assert!(!w.write_board.is_asking(), "改权限又问了一次");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(w.settle_finished_writes());
    let (text, undo) = w.receipt_undo.take().expect("改权限做完没有带撤销的回执");
    assert_eq!(
        text,
        copy_core::copy_text(
            "rsFilewinWriteops.result.chmodOne",
            &[("name", "deploy.sh"), ("mode", "755")]
        )
    );
    assert_eq!(
        undo,
        vec![WriteOp::Chmod {
            path: "/srv/data/deploy.sh".into(),
            mode: "644".into(),
            raw: None
        }]
    );
}

/// 窗口认的「落点名被占了」那个码 == 后端写面登记的那一个（读两侧源码）。
#[test]
fn the_exists_code_is_the_backends_one() {
    let be = include_str!("../../../src/backend/files/write.rs");
    assert!(
        be.contains(&format!(
            "pub const EXISTS: &str = \"{}\";",
            crate::writeops::EXISTS
        )),
        "后端那一侧的码不是 `{}`",
        crate::writeops::EXISTS
    );
}

/// 「起不来，重开这个窗口」那一族（`rsFilewinShell.*.noRuntime`）里的某一句。
fn no_runtime(e: &str) -> bool {
    [
        "save", "edit", "pull", "writes", "copy", "upload", "search", "size",
    ]
    .iter()
    .any(|k| copy_core::copy_matches(&format!("rsFilewinShell.{k}.noRuntime"), e))
}

/// 目录打不开：照画后端写好的那一句（窗口不按码另挑字）＋ 两条出路 ＋［复制详情］；点「回上一级」就往上走、点「回主目录」记下要回家。
#[test]
fn a_directory_that_cannot_be_opened_says_the_backend_sentence_and_offers_the_way_out() {
    let ctx = egui::Context::default();
    let painted_of = |w: &mut FileWindow| -> Vec<String> {
        let _ = crate::chrome::testing::frame(&ctx, w, Vec::new());
        crate::chrome::testing::frame(&ctx, w, Vec::new())
            .into_iter()
            .map(|(t, _)| t)
            .collect()
    };
    let fail = |code: &str| crate::source::Failed {
        code: code.to_string(),
        said: format!("那台写好的一句 · {code}"),
        detail: "原话 · 系统原话".to_string(),
        data: None,
    };
    // 哪几种码给出路（后端 `files-ls` 打不开的那四种）；别的码只说那一句，不给「回上一级」「回主目录」。
    let opens = ["not_found", "denied", "not_dir", "unreadable"];
    for code in opens {
        assert!(crate::source::opens_fail(code), "{code} 该给出路");
    }
    for code in ["bad_args", "io_failed", "unreachable"] {
        assert!(
            !crate::source::opens_fail(code),
            "{code} 不是目录打不开，不该给出路"
        );
    }
    for code in opens {
        let mut w = remote_window_with_rows("/srv/data/gone", vec![]);
        *w.listing.open_fail.lock().unwrap() = Some(fail(code));
        let painted = painted_of(&mut w);
        let said = fail(code).said;
        for want in [
            said.as_str(),
            &copy_text("rsFilewinShell.open.up", &[]),
            &copy_text("rsFilewinShell.open.home", &[]),
        ] {
            assert!(
                painted.iter().any(|t| t == want),
                "{code}：这一帧上没有「{want}」。画出来的是：{painted:?}"
            );
        }
        // 同一颗［复制详情］（图标 ＋ 字，`kit::copy_detail_button`）。
        let copy = copy_text("detail.act.copy", &[]);
        assert!(
            painted.iter().any(|t| t.ends_with(&copy)),
            "{code}：这一帧上没有［复制详情］。画出来的是：{painted:?}"
        );
    }
    let mut w = remote_window_with_rows("/srv/data/gone", vec![]);
    *w.listing.open_fail.lock().unwrap() = Some(fail("not_found"));
    let _ = crate::chrome::testing::frame(&ctx, &mut w, Vec::new());
    crate::chrome::testing::click(&ctx, &mut w, &copy_text("rsFilewinShell.open.up", &[]));
    assert_eq!(w.cwd, "/srv/data", "点了「回上一级」没往上走");
    let mut w = remote_window_with_rows("/srv/data/gone", vec![]);
    *w.listing.open_fail.lock().unwrap() = Some(fail("denied"));
    let _ = crate::chrome::testing::frame(&ctx, &mut w, Vec::new());
    crate::chrome::testing::click(&ctx, &mut w, &copy_text("rsFilewinShell.open.home", &[]));
    assert!(w.want_home, "点了「回主目录」没记下要回家");
}

/// 后端只给了前 N 条：列表上面一条黄条说清楚（N 与总数都在那一句里）＋「按名字搜」，点了焦点进搜索框、搜的是名字。
#[test]
fn a_truncated_listing_says_so_and_offers_search_by_name() {
    let ctx = egui::Context::default();
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    w.listing.truncated.store(true, Ordering::SeqCst);
    w.listing.total.store(123_456, Ordering::SeqCst);
    w.search_content = true;
    let said = copy_text(
        "rsFilewinShell.frame.truncated",
        &[
            ("n", &crate::source::LS_LIMIT.to_string()),
            ("total", "123456"),
        ],
    );
    let _ = crate::chrome::testing::frame(&ctx, &mut w, Vec::new());
    let painted: Vec<String> = crate::chrome::testing::frame(&ctx, &mut w, Vec::new())
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert!(painted.iter().any(|t| *t == said), "没说截断：{painted:?}");
    crate::chrome::testing::click(
        &ctx,
        &mut w,
        &copy_text("rsFilewinShell.frame.searchByName", &[]),
    );
    assert!(!w.search_content, "点了「按名字搜」还停在按内容搜");
    assert!(
        ctx.memory(|m| m.has_focus(egui::Id::new(SEARCH_BOX_ID))),
        "点了「按名字搜」焦点没进搜索框"
    );
}

/// 编辑页那一份打不开（被拒）：编辑面那里说原因 ＋「下载」「重试」，不是空着。
#[test]
fn an_edit_page_that_was_refused_says_why_where_the_text_would_be() {
    let ctx = egui::Context::default();
    let mut w = remote_window_with_rows("/srv/data", vec![file_row("a.bin")]);
    w.edit_tab = true;
    w.edit_refused = Some("这份不是文本".into());
    let _ = crate::chrome::testing::frame(&ctx, &mut w, Vec::new());
    let painted: Vec<String> = crate::chrome::testing::frame(&ctx, &mut w, Vec::new())
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    for want in [
        "这份不是文本".to_string(),
        copy_text("rsFilewinEditPage.action.download", &[]),
        copy_text("front.act.retry", &[]),
    ] {
        assert!(
            painted.iter().any(|t| *t == want),
            "这一帧上没有「{want}」。画出来的是：{painted:?}"
        );
    }
}

/// 一组 · 一摞上传开在这个标签页上（「进度」表里一行，记进这个标签页起的那几趟）。
fn copy_job() -> cmd_wire::files::batch::BatchJob {
    let pair = |f: &str, t: &str| cmd_wire::files::CopyItem {
        from: f.into(),
        to: t.into(),
    };
    cmd_wire::files::batch::BatchJob {
        machine: cmd_wire::Machine::named("devbox"),
        order: cmd_wire::files::batch::BatchOrder::FilesCopy(cmd_wire::files::FilesCopyReq {
            root: cmd_wire::files::WirePath::from("/srv"),
            items: vec![pair("a", "b/a"), pair("b", "b/b")],
            on_exists: None,
            decide: None,
            ticket: None,
            single: None,
        }),
    }
}

fn adopt_batch(w: &mut FileWindow) -> (u64, crate::batch::BatchBoard) {
    let b = crate::batch::BatchBoard::new(copy_job(), crate::batch::Kind::Copy);
    let id = w.adopt_trip(
        crate::progress::Trip::Batch {
            board: b.clone(),
            icon: "",
        },
        Some(w.cwd.clone()),
        None,
    );
    (id, b)
}

fn adopt_upload(w: &mut FileWindow) -> (u64, crate::batch::BatchBoard) {
    let job = crate::transfer::upload_job(
        &w.source.origin(),
        &["/tmp/a.bin".to_string()],
        &w.cwd,
        None,
    )
    .unwrap();
    let board = crate::batch::BatchBoard::new(job, crate::batch::Kind::Upload);
    let id = w.adopt_trip(
        crate::progress::Trip::Batch {
            board: board.clone(),
            icon: egui_phosphor::regular::UPLOAD_SIMPLE,
        },
        Some(w.cwd.clone()),
        None,
    );
    (id, board)
}

fn ended(b: &crate::batch::BatchBoard, states: &[cmd_wire::files::batch::ItemState], said: &str) {
    crate::transfer::tests::land(b, states, said);
}

fn row_state(w: &FileWindow, id: u64) -> crate::progress::State {
    w.progress
        .jobs()
        .into_iter()
        .find(|j| j.id == id)
        .expect("表里没有那一行")
        .state()
}

/// 一组全成了 ⇒ 右下角一句回执（后端拼好的那一行，原样）；有没成的 ⇒ 不出回执（看「进度」表那一行）。上传一摞全成同理（那一行写的是几项）。
#[test]
fn a_group_that_fully_succeeds_says_so_in_a_toast() {
    use cmd_wire::files::batch::ItemState;
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    let mut landed = |w: &mut FileWindow, states: &[ItemState], said: &str| {
        let (_, b) = adopt_batch(w);
        ended(&b, states, said);
        w.receipt = None;
        assert!(w.settle_trips(), "落地了却没收场");
        w.receipt.clone()
    };
    assert_eq!(
        landed(
            &mut w,
            &[ItemState::Done, ItemState::Done],
            "已复制 2 项 → /srv/b"
        ),
        Some("已复制 2 项 → /srv/b".to_string())
    );
    assert_eq!(
        landed(
            &mut w,
            &[ItemState::Done, ItemState::Failed],
            "复制 2 项 · 完成 1 · 跳过 0 · 失败 ×1"
        ),
        None,
        "有没成的也出了回执"
    );
    let (_, up) = adopt_upload(&mut w);
    w.receipt = None;
    ended(&up, &[ItemState::Done, ItemState::Done], "已上传 2 项");
    assert!(w.settle_trips());
    assert_eq!(w.receipt.as_deref(), Some("已上传 2 项"));
    let (_, up) = adopt_upload(&mut w);
    w.receipt = None;
    ended(
        &up,
        &[ItemState::Done, ItemState::Failed],
        "上传 2 项 · 失败 ×1",
    );
    assert!(w.settle_trips());
    assert_eq!(w.receipt, None, "上传有失败的也出了回执");
}

/// 🔴 一趟一个结局：「进度」表那一行说什么，开它的标签页收场就照什么做（回执 · 重列都从那一个结局来，不另判一次）。
/// 一组里一项照答跳过了 ⇒ 表说「成了」⇒ 回执就是后端拼好的那一句；一摞上传中途一件失败 ⇒ 表说「失败」⇒ 不出回执。
/// 同一趟只收一次场。
#[test]
fn the_tab_lands_each_trip_on_the_ending_the_table_shows() {
    use crate::progress::State;
    use cmd_wire::files::batch::ItemState;
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    let (id, b) = adopt_batch(&mut w);
    assert!(!w.settle_trips(), "还在跑就收场了");
    ended(
        &b,
        &[ItemState::Done, ItemState::Skipped],
        "复制 2 项 · 完成 1 · 跳过 1",
    );
    assert!(w.settle_trips());
    assert_eq!(row_state(&w, id), State::Done);
    assert_eq!(
        w.receipt.as_deref(),
        Some("复制 2 项 · 完成 1 · 跳过 1"),
        "表那一行说成了，标签页却没出回执"
    );
    w.receipt = None;
    assert!(!w.settle_trips(), "同一趟收了第二次场");
    assert_eq!(w.receipt, None);

    let (id, up) = adopt_upload(&mut w);
    ended(
        &up,
        &[ItemState::Done, ItemState::Failed],
        "上传 2 项 · 失败 ×1",
    );
    assert!(w.settle_trips());
    assert_eq!(row_state(&w, id), State::Failed);
    assert_eq!(w.receipt, None, "表那一行说失败，标签页却出了成了的回执");
}

/// 🔴 同一个标签页连起两摞上传，先起的那一摞后落地：它的结局照样由这个标签页收（回执 · 重列），
/// 不因为后一摞起了、换了一块看板就丢给窗口那一级、回执没了。
#[test]
fn an_earlier_trip_landing_last_still_lands_on_its_own_tab() {
    let mut w = remote_window_with_rows("/srv/data", Vec::new());
    let (_, first) = adopt_upload(&mut w);
    let (_, second) = adopt_upload(&mut w);
    use cmd_wire::files::batch::ItemState;
    ended(&second, &[ItemState::Done], "已上传 1 项");
    assert!(w.settle_trips());
    assert_eq!(w.receipt.as_deref(), Some("已上传 1 项"));
    w.receipt = None;
    ended(&first, &[ItemState::Done], "已上传 2 项");
    assert!(w.settle_trips(), "先起的那一摞落地了，这个标签页却没收场");
    assert_eq!(
        w.receipt.as_deref(),
        Some("已上传 2 项"),
        "先起的那一摞的回执丢了"
    );
    assert!(!w.has_running_jobs(), "两摞都落地了，标签上还亮着忙点");
}

/// 带记号的那一趟落地：照回包换手上那一份 —— 只盖变了的那几行、按新的先后摆，没变的那几行留着；
/// 下一趟带的是这一份的记号；问不成 ⇒ 手上那一份作废（下一趟不带记号、整份要）。
#[test]
fn a_held_listing_lands_only_what_changed_and_the_next_ask_carries_its_held() {
    use crate::find::testing::{plain_head, reply_of_rows};
    let l = Listing::default();
    let (mine, held) = l.start_held();
    assert_eq!(held, None, "还没列过就带了记号");
    assert!(store_listed_if_current(
        &l,
        mine,
        Ok(reply_of_rows(
            &[file_row("a"), file_row("c")],
            plain_head(2)
        ))
    ));
    // 外面新建了 b：那台只给 b 那一行 ＋ 新的先后（头没变不带）。
    let mut b = reply_of_rows(&[file_row("b")], plain_head(3));
    b.held = cmd_wire::sync::Held("h2".to_string());
    b.whole = false;
    b.order = Some(vec!["a".into(), "b".into(), "c".into()]);
    b.head = None;
    let (mine, held) = l.start_held();
    assert_eq!(
        held,
        Some(cmd_wire::sync::Held("h1".to_string())),
        "重问没带上一趟的记号"
    );
    assert!(store_listed_if_current(&l, mine, Ok(b)));
    assert_eq!(names_of(&l.rows.lock().unwrap()), ["a", "b", "c"]);
    assert_eq!(l.total.load(Ordering::SeqCst), 2, "头没来，截断那几格照旧");
    // 没变 ⇒ 只换记号。
    let same = cmd_wire::sync::Patch {
        held: cmd_wire::sync::Held("h3".to_string()),
        whole: false,
        same: true,
        order: None,
        up: Default::default(),
        head: None,
        seen: Some(cmd_wire::cells::SeenAt {
            at_ms: 7,
            said: cmd_wire::cells::Words("采样于 那台".to_string()),
        }),
    };
    let (mine, held) = l.start_held();
    assert_eq!(held, Some(cmd_wire::sync::Held("h2".to_string())));
    assert!(store_listed_if_current(&l, mine, Ok(same)));
    assert_eq!(
        names_of(&l.rows.lock().unwrap()),
        ["a", "b", "c"],
        "没变却动了那一屏"
    );
    assert_eq!(
        l.seen.lock().unwrap().as_ref().map(|s| s.at_ms),
        Some(7),
        "没变的那一答带的「上次见到」照收（断线条照它摆）"
    );
    // 问不成 ⇒ 作废：手上那一份连同表头箭头（那台上一趟答的）一起。
    assert!(l.caret.lock().unwrap().is_some(), "头来过，箭头该有");
    let (mine, _) = l.start_held();
    assert!(store_listed_if_current(&l, mine, Err("断了".into())));
    assert_eq!(l.start_held().1, None, "问不成之后还带着旧记号");
    assert_eq!(*l.caret.lock().unwrap(), None, "问不成之后箭头还照上一趟画");
}

/// 「打不开」那一句跟判号落在同一处：落一趟打不开那类码的失败 ⇒ 当场记下那一句；
/// 这一趟已经作废（换过目录）⇒ 同一失败不挂到新目录头上；再列成 ⇒ 那一句清掉。
#[test]
fn the_cannot_open_sentence_lands_with_the_epoch_check_and_never_on_a_newer_directory() {
    use crate::find::testing::{plain_head, reply_of_rows};
    let gone = || crate::source::Failed {
        code: "not_found".to_string(),
        said: "那台写好的一句".to_string(),
        detail: "系统原话".to_string(),
        data: None,
    };
    let l = Listing::default();
    let (mine, _) = l.start_held();
    assert!(store_listed_if_current(&l, mine, Err(gone())));
    assert_eq!(
        l.open_fail
            .lock()
            .unwrap()
            .as_ref()
            .map(|f| f.code.as_str()),
        Some("not_found"),
        "打不开那一句没跟这一趟一起落下"
    );
    // 别的码（通道没走通）只说那一句，不记打不开。
    let (mine, _) = l.start_held();
    assert!(store_listed_if_current(&l, mine, Err("断了".into())));
    assert!(
        l.open_fail.lock().unwrap().is_none(),
        "不是打不开却记成打不开"
    );
    // 旧目录那一趟在飞，换了目录（号作废）⇒ 它的打不开不挂到新目录头上。
    let (old, _) = l.start_held();
    l.invalidate();
    assert!(!store_listed_if_current(&l, old, Err(gone())));
    assert!(
        l.open_fail.lock().unwrap().is_none(),
        "旧目录的「打不开」挂到了新目录头上"
    );
    // 打不开之后再列成 ⇒ 那一句清掉。
    let (mine, _) = l.start_held();
    assert!(store_listed_if_current(&l, mine, Err(gone())));
    let (mine, _) = l.start_held();
    assert!(store_listed_if_current(
        &l,
        mine,
        Ok(reply_of_rows(&[file_row("a")], plain_head(1)))
    ));
    assert!(l.open_fail.lock().unwrap().is_none(), "列成了还挂着打不开");
}

/// 整个 `shell` 模块（`shell.rs` ＋ `shell/` 底下按职责拆出去的那几份）的生产段，接成一份：
/// 扫「窗口那一侧某件事只有一处」的判据扫的是这个模块，不是哪一份文件。
pub(crate) fn shell_module_production_code() -> String {
    let root = guard_core::addr::filewin_src_root();
    let mut files = guard_core::scan_tree_excluding(&root.join("shell"), &["rs"], &[]);
    files.push((
        root.join("shell.rs"),
        include_str!("../../../src/frontend/filewin/src/shell.rs").to_string(),
    ));
    assert!(
        files.len() > 1,
        "`shell/` 底下一份都没扫到 —— 本条此刻在空转"
    );
    files
        .iter()
        .map(|(_, raw)| guard_core::production_code(raw))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 复制到另一台：答完那一问 ⇒ 一组寻址本机的 `files-batch-run`（一条 `transfer-copy`：from ＝ 这一台 · to ＝ 落点那台；带票），撤与断开都认本机；
/// 此前寻址源那台、由壳补上源那台转给本机后端（壳不再截传输）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn copying_to_another_machine_is_one_local_transfer_copy_from_this_one() {
    let (mut w, log) = crate::transfer::tests::one_line_window(Default::default());
    *w.listing.rows.lock().unwrap() = vec![Listed::from(Row {
        name: "a.bin".into(),
        path: "/srv/a.bin".into(),
        is_dir: false,
        size: 3,
        lossy_name: false,
    })];
    w.machines = vec!["gpu-01".into()];
    assert!(w.begin_cross_rows(&[0]), "那一问没摆出来");
    w.cross_prompt.as_mut().unwrap().dir = "/home/u/in".into();
    assert!(w.confirm_cross(None), "答完那一问没起来");
    let job = crate::transfer::tests::the_job(&log).await;
    assert_eq!(job["machine"], serde_json::json!(w.source.label()));
    assert_eq!(job["order"]["cmd"], "transfer-copy");
    assert_eq!(
        job["order"]["args"],
        serde_json::json!({
            "from": w.source.label(),
            "to": "gpu-01",
            "items": [{ "path": "/srv/a.bin" }],
            "to_dir": "/home/u/in",
        })
    );
}

/// ★ 多选三项按右键 ⇒ 通道上出现一条 `files-menu`（入参是那三行的原行 ＋ 此刻那台的样子），菜单那几项（项 · 字 · 灰着的为什么）
/// 逐项等于本机后端照那一份入参答的成品（单栏去掉「复制到另一栏」）；窗口与 cc-monitor 断开 ⇒ 菜单只摆断开那一句。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_right_click_on_three_asks_the_local_backend_for_the_menu() {
    use crate::find::testing::{wire_up, Declared, FakeBackend};
    let wired = wire_up("fw-menu-three", FakeBackend::new(&[], Declared::default())).await;
    let rows: Vec<Row> = ["a.txt", "b.txt", "c.txt"]
        .iter()
        .map(|n| Row {
            name: n.to_string(),
            path: format!("/d/{n}"),
            is_dir: false,
            size: 3,
            lossy_name: false,
        })
        .collect();
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("fw-menu-three")),
        "/d".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        rows,
    );
    w.attach_line(wired.line.clone());
    {
        let rows = w.listing.rows.lock().unwrap();
        w.selection.select_all(&rows);
    }
    w.tally.menu_clicked = Some(0);
    assert!(w.apply_menu_click(egui::pos2(100.0, 100.0)));
    for _ in guard_core::wall::rounds() {
        w.settle_menu(None);
        if w.menu().is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let asked = wired.menus.lock().unwrap().clone();
    assert_eq!(asked.len(), 1, "右键那一下没问本机后端要菜单：{asked:?}");
    let req: cmd_wire::files::FilesMenuReq = serde_json::from_value(asked[0].clone()).unwrap();
    assert_eq!(req.picked.len(), 3);
    let want: Vec<Vec<cmd_wire::files::DeskEntry>> = backend_files::menu::desk_menu(&req)
        .groups
        .into_iter()
        .map(|g| {
            g.into_iter()
                .filter(|e| e.item != Item::Act(Action::Across))
                .collect::<Vec<_>>()
        })
        .filter(|g| !g.is_empty())
        .collect();
    assert_eq!(w.menu().expect("成品到了菜单要摆出来").groups, want);

    w.gate.set(crate::source::LinkSeen::Severed);
    w.tally.menu_clicked = Some(1);
    assert!(w.apply_menu_click(egui::pos2(100.0, 100.0)));
    let m = w.menu().expect("断开时右键照样摆一个菜单");
    assert!(m.groups.is_empty());
    assert_eq!(m.note, w.gate.write_refused());
}

/// ★ 本机后端没答成那一份菜单 ⇒ 右键照样摆一个菜单、只说没成的那一句（不干等）；再右键一下 ⇒ 再问一次。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_menu_the_local_backend_could_not_answer_says_why_and_asks_again() {
    use crate::find::testing::{wire_up, Declared, FakeBackend};
    let mut be = FakeBackend::new(&[], Declared::default());
    be.menu_refused = Some("menu said no".into());
    let wired = wire_up("fw-menu-refused", be).await;
    let mut w = FileWindow::seeded(
        Source::remote(synth_cfg("fw-menu-refused")),
        "/d".to_string(),
        tokio::runtime::Handle::try_current().ok(),
        vec![Row {
            name: "a.txt".into(),
            path: "/d/a.txt".into(),
            is_dir: false,
            size: 3,
            lossy_name: false,
        }],
    );
    w.attach_line(wired.line.clone());
    for round in 1..=2 {
        w.tally.menu_clicked = Some(0);
        assert!(w.apply_menu_click(egui::pos2(100.0, 100.0)));
        for _ in guard_core::wall::rounds() {
            w.settle_menu(None);
            if w.menu().is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let m = w.menu().expect("没答成也要摆出一个菜单");
        assert!(m.groups.is_empty());
        assert!(
            m.note
                .as_deref()
                .is_some_and(|n| n.contains("menu said no")),
            "没说没成的那一句：{:?}",
            m.note
        );
        assert_eq!(
            wired.menus.lock().unwrap().len(),
            round,
            "第 {round} 次右键没再问"
        );
    }
}

/// 🔴 两趟问菜单前后脚回来、旧的那一趟晚到：晚到的不许盖掉照最后那一份入参答的成品。
///
/// 选中一变就再问一趟，前一趟还在飞（同一条线上两趟各在一个任务里等，谁先写回不定）。旧的那一趟晚到时
/// 盖掉了新的 ⇒ `current()` 恒 `None`、入参没再变就不再问 ⇒ 菜单不摆、按下的那一键一直等着。
#[test]
fn a_late_answer_to_an_older_ask_does_not_replace_the_current_product() {
    use cmd_wire::files::{FilesMenuReq, Here};
    let req = |plan: Option<&str>| FilesMenuReq {
        picked: Vec::new(),
        here: Here {
            offline: None,
            unavailable: Vec::new(),
        },
        plan: plan.map(str::to_string),
        modes: None,
    };
    let (old, new) = (req(None), req(Some("第一片")));
    let (m_old, m_new) = (
        backend_files::menu::desk_menu(&old),
        backend_files::menu::desk_menu(&new),
    );
    assert_ne!(m_old, m_new, "两份成品一样 —— 下面那一比在空转");

    // 新的先回、旧的晚到。
    let mut now = MenuNow {
        asked: Some(new.clone()),
        ..Default::default()
    };
    now.land(new.clone(), Ok(m_new.clone()));
    now.land(old.clone(), Ok(m_old.clone()));
    assert_eq!(now.current(), Some(&m_new), "晚到的旧成品盖掉了新的");
    assert_eq!(now.latest(), Some(&m_new));

    // 没成那一句同理：新的没成、旧的晚到也没成 ⇒ 说的是新的那一句。
    let mut now = MenuNow {
        asked: Some(new.clone()),
        ..Default::default()
    };
    now.land(new.clone(), Err("新的没成".into()));
    now.land(old.clone(), Err("旧的没成".into()));
    assert_eq!(now.failure(), Some("新的没成"));

    // 新的还没回来时旧的先到：照旧记下（命令栏那几颗的字照它写），但不算此刻这一份。
    let mut now = MenuNow {
        asked: Some(new.clone()),
        ..Default::default()
    };
    now.land(old, Ok(m_old.clone()));
    assert_eq!(now.current(), None);
    assert_eq!(now.latest(), Some(&m_old));
    now.land(new.clone(), Ok(m_new.clone()));
    assert_eq!(now.current(), Some(&m_new));

    // 同一份入参两趟都在飞（往回选回来 · 换线之前那一趟晚到），一趟成、一趟没成，谁先到都一样：
    // 成品算数，不同时说没成那一句。
    for ok_first in [true, false] {
        let mut now = MenuNow {
            asked: Some(new.clone()),
            ..Default::default()
        };
        let (ok, err) = (Ok(m_new.clone()), Err("没成".to_string()));
        if ok_first {
            now.land(new.clone(), ok);
            now.land(new.clone(), err);
        } else {
            now.land(new.clone(), err);
            now.land(new.clone(), ok);
        }
        assert_eq!(now.current(), Some(&m_new), "成品先到 = {ok_first}");
        assert_eq!(now.failure(), None, "成品先到 = {ok_first}：有成品还说没成");
    }
}
