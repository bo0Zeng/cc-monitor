//! 录语义：切步 · 参数 · 命中 · `sop.md` · 回放找目标 · 模板 · 编号 · 录制的名单与投给谁（假眼前 ＋ 喂 RFB 输入消息，不要真 X）；
//! 真屏那一段（`need=screen`）：屏上一个带无障碍树的小程序，持有录三步、换位置回放、去掉一个按钮回放停在第 2 步。

use crate::hands::cut::{Cut, Eyes, Sight};
use crate::hands::replay::{self, Hand, Hit, Replayed, Why};
use crate::hands::step::{Action, Anchor, Dir, Hands, Param, Selector, Step, Target};
use crate::hands::template::{self, Found, Frame};
use crate::hands::tree::{self, Rect, Tree, Widget, Window};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

// ───────────────────────── 夹具 ─────────────────────────

fn win() -> Window {
    Window {
        app: "demo".into(),
        title: "hands-demo".into(),
        rect: Rect {
            x: 0,
            y: 0,
            w: 400,
            h: 300,
        },
    }
}

fn w(role: &str, name: &str, r: [i32; 4], depth: u16) -> Widget {
    Widget {
        role: role.into(),
        name: name.into(),
        rect: r.into(),
        window: win(),
        path: format!("frame「hands-demo」/{role}「{name}」"),
        depth,
        interactive: role != "label",
        ..Widget::default()
    }
}

fn demo_tree() -> Tree {
    Tree {
        adapter: tree::ATSPI.into(),
        widgets: vec![
            w("frame", "hands-demo", [0, 0, 400, 300], 1),
            w("push button", "Alpha", [10, 10, 100, 30], 3),
            w("push button", "Beta", [10, 50, 100, 30], 3),
            w("text", "Note", [10, 90, 200, 30], 3),
            w("list item", "Red", [10, 130, 100, 20], 4),
        ],
    }
}

/// 假眼前：交回此刻那棵树（判据中途改它）。
#[derive(Clone)]
struct FakeEyes(Arc<Mutex<Tree>>);

impl Eyes for FakeEyes {
    async fn look(&mut self, _at: Option<(i32, i32)>) -> Sight {
        Sight {
            tree: self.0.lock().unwrap().clone(),
            frame: Frame::default(),
            window_at: None,
        }
    }
}

fn ptr(x: u16, y: u16, mask: u8) -> Vec<u8> {
    let mut v = vec![5, mask];
    v.extend_from_slice(&x.to_be_bytes());
    v.extend_from_slice(&y.to_be_bytes());
    v
}

fn key(sym: u32, down: bool) -> Vec<u8> {
    let mut v = vec![4, u8::from(down), 0, 0];
    v.extend_from_slice(&sym.to_be_bytes());
    v
}

fn qemu_key(sym: u32, down: bool) -> Vec<u8> {
    let mut v = vec![255, 0, 0, u8::from(down)];
    v.extend_from_slice(&sym.to_be_bytes());
    v.extend_from_slice(&30u32.to_be_bytes());
    v
}

fn cut(t: Tree) -> (Cut<FakeEyes>, Arc<Mutex<Tree>>) {
    let shared = Arc::new(Mutex::new(t));
    (Cut::new(FakeEyes(shared.clone()), "s1", 1, 0), shared)
}

async fn click_at(c: &mut Cut<FakeEyes>, x: u16, y: u16, at: i64) {
    c.feed(&ptr(x, y, 0), at).await;
    c.feed(&ptr(x, y, 1), at).await;
    c.feed(&ptr(x, y, 0), at + 50).await;
}

async fn type_text(c: &mut Cut<FakeEyes>, s: &str, at: i64) {
    for ch in s.chars() {
        c.feed(&key(ch as u32, true), at).await;
        c.feed(&key(ch as u32, false), at).await;
    }
}

fn focus(t: &Arc<Mutex<Tree>>, name: &str) {
    for x in t.lock().unwrap().widgets.iter_mut() {
        x.focused = x.name == name;
    }
}

fn sel(s: &Step) -> &str {
    s.target
        .selector
        .as_ref()
        .map(|s| s.name.as_str())
        .unwrap_or("")
}

// ───────────────────────── 切步 · 参数 · 命中 ─────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn two_clicks_and_typing_cut_into_three_steps_with_the_text_as_a_param() {
    let (mut c, t) = cut(demo_tree());
    click_at(&mut c, 20, 20, 1000).await;
    click_at(&mut c, 20, 60, 2000).await;
    click_at(&mut c, 20, 100, 3000).await;
    focus(&t, "Note");
    type_text(&mut c, "hi", 4000).await;
    c.finish(5000).await;
    let h = &c.hands;
    let shape: Vec<(String, &str)> = h
        .steps
        .iter()
        .map(|s| {
            (
                serde_json::to_value(&s.action).unwrap()["do"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                sel(s),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            ("click".into(), "Alpha"),
            ("click".into(), "Beta"),
            ("click".into(), "Note"),
            ("type".into(), "Note"),
        ]
    );
    assert_eq!(
        h.steps[3].action,
        Action::Type {
            text: "{Note}".into()
        }
    );
    assert_eq!(
        h.params,
        vec![Param {
            name: "Note".into(),
            value: "hi".into(),
            step: 4
        }]
    );
    assert!(h.closed);
    assert_eq!(h.adapter, tree::ATSPI);
    assert_eq!(h.steps[1].wait.after_ms, 1000, "离上一步多久");
}

#[tokio::test(flavor = "current_thread")]
async fn two_clicks_on_one_spot_within_400ms_become_one_double() {
    let (mut c, _) = cut(demo_tree());
    click_at(&mut c, 20, 20, 1000).await;
    click_at(&mut c, 22, 21, 1300).await;
    assert_eq!(c.hands.steps.len(), 1);
    assert!(matches!(c.hands.steps[0].action, Action::Double { .. }));
    // 隔得久 ⇒ 两步。
    click_at(&mut c, 20, 20, 3000).await;
    assert_eq!(c.hands.steps.len(), 2);
    // 离开 4 像素以外 ⇒ 不并。
    click_at(&mut c, 30, 25, 3100).await;
    assert_eq!(c.hands.steps.len(), 3);
}

#[tokio::test(flavor = "current_thread")]
async fn moving_far_while_pressed_is_a_drag_with_its_end_target() {
    let (mut c, _) = cut(demo_tree());
    c.feed(&ptr(20, 20, 1), 1000).await;
    c.feed(&ptr(20, 60, 1), 1100).await;
    c.feed(&ptr(20, 60, 0), 1200).await;
    let s = &c.hands.steps[0];
    assert_eq!(sel(s), "Alpha");
    match &s.action {
        Action::Drag { to } => assert_eq!(to.selector.as_ref().unwrap().name, "Beta"),
        a => panic!("不是 drag：{a:?}"),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn wheel_ticks_in_one_direction_merge_into_one_scroll() {
    let (mut c, _) = cut(demo_tree());
    for i in 0..3 {
        c.feed(&ptr(50, 50, 16), 1000 + i).await;
        c.feed(&ptr(50, 50, 0), 1000 + i).await;
    }
    c.feed(&ptr(50, 50, 8), 2000).await;
    c.feed(&ptr(50, 50, 0), 2000).await;
    let a: Vec<&Action> = c.hands.steps.iter().map(|s| &s.action).collect();
    assert_eq!(
        a,
        vec![
            &Action::Scroll {
                down: true,
                steps: 3
            },
            &Action::Scroll {
                down: false,
                steps: 1
            }
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn typing_then_enter_is_a_type_then_a_keys_and_ctrl_combos_are_keys() {
    let (mut c, t) = cut(demo_tree());
    focus(&t, "Note");
    type_text(&mut c, "ab", 1000).await;
    c.feed(&key(0xff0d, true), 1100).await;
    c.feed(&key(0xff0d, false), 1100).await;
    c.feed(&key(0xffe3, true), 1200).await;
    c.feed(&key(0x61, true), 1200).await;
    c.feed(&key(0x61, false), 1200).await;
    c.feed(&key(0xffe3, false), 1200).await;
    // QEMU 扩展键照按键录。
    c.feed(&qemu_key(0x7a, true), 1300).await;
    c.feed(&qemu_key(0x7a, false), 1300).await;
    c.finish(2000).await;
    let a: Vec<&Action> = c.hands.steps.iter().map(|s| &s.action).collect();
    assert_eq!(
        a,
        vec![
            &Action::Type {
                text: "{Note}".into()
            },
            &Action::Keys {
                keys: "enter".into()
            },
            &Action::Keys {
                keys: "ctrl+a".into()
            },
            &Action::Type {
                text: "{Note-2}".into()
            },
        ]
    );
    assert_eq!(c.hands.params[1].value, "z");
}

#[tokio::test(flavor = "current_thread")]
async fn clicking_a_list_item_records_a_select_with_the_item_as_a_param() {
    let (mut c, _) = cut(demo_tree());
    click_at(&mut c, 20, 135, 1000).await;
    assert_eq!(
        c.hands.steps[0].action,
        Action::Select {
            item: "{Red}".into()
        }
    );
    assert_eq!(c.hands.params[0].value, "Red");
}

#[tokio::test(flavor = "current_thread")]
async fn typing_into_an_unnamed_field_names_the_params_text1_text2() {
    let mut t = demo_tree();
    t.widgets.push(w("text", "", [10, 200, 200, 30], 3));
    let (mut c, shared) = cut(t);
    for x in shared.lock().unwrap().widgets.iter_mut() {
        x.focused = x.name.is_empty() && x.role == "text";
    }
    type_text(&mut c, "one", 1000).await;
    c.feed(&key(0xff09, true), 1100).await;
    type_text(&mut c, "two", 1200).await;
    c.finish(2000).await;
    let names: Vec<&str> = c.hands.params.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["text1", "text2"]);
    // 没名字的控件：锚点是同一窗口里最近的带名字的那一个。
    let a = c.hands.steps[0].target.anchor.as_ref().expect("有锚点");
    assert_eq!(a.text, "Red");
}

#[test]
fn hit_takes_the_deepest_then_the_smallest() {
    let mut t = demo_tree();
    t.widgets.push(w("panel", "inner", [0, 0, 300, 200], 3));
    assert_eq!(t.hit(20, 20).unwrap().name, "Alpha", "同深取小的");
    assert_eq!(t.hit(350, 250).unwrap().name, "hands-demo");
    assert!(t.hit(500, 500).is_none());
}

#[test]
fn a_listed_row_reads_number_role_name_box_marks() {
    let mut x = w("push button", "OK", [1, 2, 3, 4], 2);
    x.marks.insert("data-src".into(), "a.ts:9".into());
    assert_eq!(
        tree::row(7, &x),
        "#7 push button 「OK」 [1,2,3,4] data-src=a.ts:9 window=hands-demo"
    );
}

// ───────────────────────── sop.md ─────────────────────────

fn recorded() -> Hands {
    let mut h = Hands {
        screen: "s1".into(),
        n: 3,
        adapter: tree::ATSPI.into(),
        closed: true,
        params: vec![Param {
            name: "Note".into(),
            value: "hi".into(),
            step: 2,
        }],
        ..Hands::default()
    };
    let st = |n: u32, t: Target, a: Action| Step {
        n,
        at_ms: 0,
        window: win(),
        target: t,
        action: a,
        effect: Default::default(),
        wait: Default::default(),
    };
    let named = |role: &str, name: &str| Target {
        selector: Some(Selector {
            role: role.into(),
            name: name.into(),
            path: String::new(),
        }),
        rect: Rect {
            x: 123,
            y: 456,
            w: 78,
            h: 91,
        },
        ratio: Some([0.25, 0.5]),
        ..Target::default()
    };
    h.steps = vec![
        st(
            1,
            named("push button", "Alpha"),
            Action::Click {
                button: Default::default(),
            },
        ),
        st(
            2,
            named("text", "Note"),
            Action::Type {
                text: "{Note}".into(),
            },
        ),
        st(
            3,
            Target {
                template: Some("t9.png".into()),
                ratio: Some([0.5, 0.5]),
                ..Target::default()
            },
            Action::Click {
                button: Default::default(),
            },
        ),
    ];
    h
}

#[test]
fn sop_has_a_skill_head_names_controls_and_no_coordinates() {
    let md = crate::hands::sop::render(&recorded());
    let lines: Vec<&str> = md.lines().collect();
    assert_eq!(lines[0], "---");
    assert_eq!(lines[1], "name: screen-s1-3");
    assert!(lines[2].starts_with("description: "), "{md}");
    assert_eq!(lines[3], "---");
    assert!(md.contains("Alpha") && md.contains("Note"), "{md}");
    for n in ["123", "456", "0.25"] {
        assert!(!md.contains(n), "sop 里出现了坐标 {n}：{md}");
    }
    let by_pos = copy_core::copy_text("beScreens.sop.byPosition", &[]);
    let step3 = lines
        .iter()
        .find(|l| l.starts_with("3. "))
        .expect("第 3 步那一行");
    assert!(
        step3.contains(&by_pos) && step3.contains("t9.png"),
        "{step3}"
    );
    assert!(md.contains("`{Note}`"), "参数表：{md}");
}

// ───────────────────────── 回放找目标 ─────────────────────────

fn sight(t: Tree) -> Sight {
    Sight {
        tree: t,
        frame: Frame::default(),
        window_at: None,
    }
}

fn sel_target(role: &str, name: &str) -> Target {
    Target {
        selector: Some(Selector {
            role: role.into(),
            name: name.into(),
            path: String::new(),
        }),
        ratio: Some([0.1, 0.1]),
        ..Target::default()
    }
}

#[test]
fn find_uses_the_one_match_and_stops_on_two_or_none() {
    let t = demo_tree();
    match replay::find(
        &sight(t.clone()),
        &sel_target("push button", "Beta"),
        None,
        None,
    ) {
        Hit::One { x, y, .. } => assert_eq!((x, y), (60, 65)),
        h => panic!("{h:?}"),
    }
    let mut two = t.clone();
    two.widgets
        .push(w("push button", "Beta", [200, 50, 100, 30], 3));
    two.widgets.last_mut().unwrap().path = "elsewhere".into();
    assert_eq!(
        replay::find(&sight(two), &sel_target("push button", "Beta"), None, None),
        Hit::Many
    );
    // 有选择器的步：找不到也不落到比例坐标。
    assert_eq!(
        replay::find(&sight(t), &sel_target("push button", "Gamma"), None, None),
        Hit::None
    );
}

#[test]
fn find_falls_back_to_marks_then_anchor() {
    let mut t = demo_tree();
    t.widgets[2].marks.insert("id".into(), "beta-btn".into());
    let mut want = sel_target("push button", "Renamed");
    want.marks.insert("id".into(), "beta-btn".into());
    assert!(matches!(
        replay::find(&sight(t.clone()), &want, None, None),
        Hit::One { x: 60, y: 65, .. }
    ));
    // 锚点：Alpha 下方 40 像素那一个。
    let mut by_anchor = sel_target("push button", "Renamed");
    by_anchor.anchor = Some(Anchor {
        text: "Alpha".into(),
        dir: Dir::Below,
        dx: 0,
        dy: 40,
    });
    assert!(matches!(
        replay::find(&sight(t), &by_anchor, None, None),
        Hit::One { x: 60, y: 65, .. }
    ));
}

#[test]
fn a_target_without_widget_or_template_uses_the_ratio_in_its_window() {
    let t = Target {
        ratio: Some([0.5, 0.5]),
        ..Target::default()
    };
    let wnd = Window {
        rect: Rect {
            x: 100,
            y: 100,
            w: 200,
            h: 100,
        },
        ..Window::default()
    };
    assert!(matches!(
        replay::find(&sight(Tree::default()), &t, None, Some(&wnd)),
        Hit::One { x: 200, y: 150, .. }
    ));
}

/// 假的那块屏：交回此刻的树、记下做了的动作；`held` 为真时一直不交回。
struct FakeHand {
    tree: Tree,
    acts: Vec<crate::act::Act>,
    held: bool,
}

impl Eyes for FakeHand {
    async fn look(&mut self, _at: Option<(i32, i32)>) -> Sight {
        sight(self.tree.clone())
    }
}

impl Hand for FakeHand {
    async fn act(&mut self, a: &crate::act::Act) -> Result<(), copy_core::said::Said> {
        self.acts.push(a.clone());
        Ok(())
    }
    async fn changed(&mut self, _within_ms: u64) -> bool {
        false
    }
    fn held(&self) -> bool {
        self.held
    }
    async fn wait_free(&mut self, _within_ms: u64) -> bool {
        !self.held
    }
    async fn window_named(&mut self, _title: &str) -> Option<Window> {
        None
    }
    fn template(&self, _file: &str) -> Option<Frame> {
        None
    }
    async fn shot(&mut self) -> String {
        "shot.png".into()
    }
}

fn fake(tree: Tree) -> FakeHand {
    FakeHand {
        tree,
        acts: Vec::new(),
        held: false,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn replay_does_the_steps_with_the_params_given() {
    let mut h = fake(demo_tree());
    let mut params = BTreeMap::new();
    params.insert("Note".to_string(), "bye".to_string());
    let got = replay::run(&mut h, &recorded(), &params, None, Some(2))
        .await
        .unwrap();
    assert_eq!(got, Replayed::Done { steps: 2 });
    use crate::act::{Act, Button};
    assert_eq!(
        h.acts,
        vec![
            Act::Click {
                x: 60,
                y: 25,
                button: Button::Left,
                double: false
            },
            // Note 没焦点：先点它，再打参数的值。
            Act::Click {
                x: 110,
                y: 105,
                button: Button::Left,
                double: false
            },
            Act::Type("bye".into()),
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn replay_stops_at_the_missing_step_with_candidates_and_does_not_click_elsewhere() {
    let mut t = demo_tree();
    t.widgets.retain(|x| x.name != "Beta");
    let mut h = fake(t);
    let mut rec = recorded();
    rec.steps[1] = Step {
        target: sel_target("push button", "Beta"),
        action: Action::Click {
            button: Default::default(),
        },
        ..rec.steps[1].clone()
    };
    let got = replay::run(&mut h, &rec, &BTreeMap::new(), None, None)
        .await
        .unwrap();
    match got {
        Replayed::Stuck {
            step,
            why,
            shot,
            widgets,
            candidates,
        } => {
            assert_eq!((step, why), (2, Why::NotFound));
            assert_eq!(shot, "shot.png");
            assert!(
                widgets.iter().any(|r| r.contains("「Alpha」")),
                "{widgets:?}"
            );
            assert!(
                candidates[0].contains("push button 「Alpha」"),
                "{candidates:?}"
            );
        }
        r => panic!("没停：{r:?}"),
    }
    assert_eq!(h.acts.len(), 1, "只做了第 1 步：{:?}", h.acts);
}

#[tokio::test(flavor = "current_thread")]
async fn replay_select_finds_the_item_by_the_param_value() {
    let mut t = demo_tree();
    t.widgets
        .push(w("list item", "Blue", [10, 160, 100, 20], 4));
    let mut h = fake(t);
    let rec = Hands {
        params: vec![Param {
            name: "Red".into(),
            value: "Red".into(),
            step: 1,
        }],
        steps: vec![Step {
            n: 1,
            at_ms: 0,
            window: win(),
            target: sel_target("list item", "Red"),
            action: Action::Select {
                item: "{Red}".into(),
            },
            effect: Default::default(),
            wait: Default::default(),
        }],
        ..Hands::default()
    };
    let mut p = BTreeMap::new();
    p.insert("Red".to_string(), "Blue".to_string());
    replay::run(&mut h, &rec, &p, None, None).await.unwrap();
    assert!(
        matches!(h.acts[0], crate::act::Act::Click { x: 60, y: 170, .. }),
        "{:?}",
        h.acts
    );
}

#[tokio::test(flavor = "current_thread")]
async fn replay_rejects_unknown_params_and_pauses_while_held() {
    let mut h = fake(demo_tree());
    let mut p = BTreeMap::new();
    p.insert("nope".to_string(), "x".to_string());
    let e = replay::run(&mut h, &recorded(), &p, None, None)
        .await
        .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    h.held = true;
    let got = replay::run(&mut h, &recorded(), &BTreeMap::new(), Some(2), None)
        .await
        .unwrap();
    assert_eq!(got, Replayed::Paused { step: 2 });
    assert!(h.acts.is_empty());
}

// ───────────────────────── 模板 ─────────────────────────

/// 一张 200×100 的灰底画面，在 (x, y) 画一个 20×20 的棋盘块。
fn canvas_with(blocks: &[(i32, i32)]) -> Frame {
    let (w, h) = (200, 100);
    let mut rgb = vec![128u8; (w * h * 3) as usize];
    for &(bx, by) in blocks {
        for y in 0..20 {
            for x in 0..20 {
                let v = if (x / 4 + y / 4) % 2 == 0 { 0 } else { 255 };
                let at = (((by + y) * w + bx + x) * 3) as usize;
                rgb[at..at + 3].copy_from_slice(&[v, 255 - v, v / 2]);
            }
        }
    }
    Frame { w, h, rgb }
}

#[test]
fn a_template_is_found_once_twice_or_not_and_flat_ones_are_not_kept() {
    let one = canvas_with(&[(60, 40)]);
    let tpl = one.crop(56, 36, 28, 28);
    assert!(!tpl.flat());
    assert_eq!(template::find(&one, &tpl), Found::One(70, 50));
    assert_eq!(
        template::find(&canvas_with(&[(60, 40), (140, 40)]), &tpl),
        Found::Many
    );
    assert_eq!(template::find(&canvas_with(&[]), &tpl), Found::None);
    assert!(
        template::around(&canvas_with(&[]), 100, 50).is_none(),
        "太平的不存"
    );
    let png = template::encode(&tpl).unwrap();
    assert_eq!(template::decode(&png).unwrap(), tpl);
}

#[test]
fn ocr_tsv_lines_join_into_text_widgets() {
    let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t10\t30\t12\t90\tHello\n\
5\t1\t1\t1\t1\t2\t45\t10\t30\t12\t90\tworld\n\
5\t1\t1\t1\t2\t1\t10\t40\t12\t12\t90\t开\n\
5\t1\t1\t1\t2\t2\t22\t40\t12\t12\t90\t始\n";
    let ws = crate::hands::canvas::parse_tsv(tsv);
    let got: Vec<(&str, [i32; 4])> = ws
        .iter()
        .map(|x| (x.name.as_str(), x.rect.into()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("Hello world", [10, 10, 65, 12]),
            ("开始", [10, 40, 24, 12])
        ]
    );
    assert!(ws.iter().all(|x| x.role == "text"));
}

// ───────────────────────── 落盘 · 名单 · 编号 ─────────────────────────

#[test]
fn saved_hands_list_one_row_each_and_record_who_got_them() {
    let (own, data) = crate::hold_tests::sandbox("hands-list");
    // 屏的家（开屏时建 `hands/`；这里不起屏，照那个样子建）。
    std::fs::create_dir_all(data.join("screens/s1/hands")).unwrap();
    let mut a = recorded();
    a.n = 1;
    let mut b = recorded();
    b.n = 2;
    b.closed = false;
    crate::hands::save(&own, "s1", &mut a, &mut Vec::new()).unwrap();
    crate::hands::save(
        &own,
        "s1",
        &mut b,
        &mut vec![("t1.png".into(), canvas_with(&[(0, 0)]))],
    )
    .unwrap();
    let rows = crate::hands::list(&own, "s1", None);
    assert_eq!(rows.iter().map(|r| r.n).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(rows[0].params, ["Note"]);
    assert!(
        rows[0].sop_path.ends_with("hands/1/sop.md"),
        "{}",
        rows[0].sop_path
    );
    assert_eq!(crate::hands::list(&own, "s1", Some(2)).len(), 1);
    assert!(data.join("screens/s1/hands/2/t1.png").exists());
    // 收好了、还没投的只有第 1 份；记上投给谁之后就不再列。
    assert_eq!(
        crate::hands::undelivered(&own, "s1")
            .iter()
            .map(|r| r.n)
            .collect::<Vec<_>>(),
        [1]
    );
    crate::hands::mark_delivered(&own, "s1", 1, crate::hands::step::NOBODY).unwrap();
    assert!(crate::hands::undelivered(&own, "s1").is_empty());
    assert_eq!(
        crate::hands::list(&own, "s1", Some(1))[0].delivered,
        "nobody"
    );
}

#[test]
fn a_number_from_the_last_look_turns_into_its_box_center() {
    let (own, data) = crate::hold_tests::sandbox("hands-look");
    let dir = data.join("screens/s1/hands");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("look.json"),
        r#"[{"n":1,"rect":[0,0,10,10]},{"n":2,"rect":[100,50,40,20]}]"#,
    )
    .unwrap();
    assert_eq!(crate::hands::point_of(&own, "s1", "#2"), Some((120, 60)));
    assert_eq!(crate::hands::point_of(&own, "s1", "#9"), None);
    assert_eq!(crate::hands::point_of(&own, "s1", "2"), None);
}

// ───────────────────────── 真屏（need=screen）─────────────────────────

/// 屏上那个带无障碍树的小程序：窗口「hands-demo」里两个按钮 Alpha · Beta（点了不抢焦点）、一个叫 Note 的输入框（一开始就有焦点）；
/// 插入符不闪（屏上没有自己会变的东西）。
/// 点一下印 `click <名>`，输入框变了印 `text <字>`；命令行里给的名字的按钮不建。
const DEMO_APP: &str = r#"
import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
Gtk.Settings.get_default().set_property("gtk-cursor-blink", False)
skip = sys.argv[1:]
w = Gtk.Window(title="hands-demo")
w.set_default_size(320, 240)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
def clicked(b):
    print("click " + b.get_label(), flush=True)
for name in ["Alpha", "Beta"]:
    if name in skip:
        continue
    b = Gtk.Button(label=name)
    b.set_focus_on_click(False)
    b.connect("clicked", clicked)
    box.pack_start(b, False, False, 0)
e = Gtk.Entry()
e.get_accessible().set_name("Note")
e.connect("changed", lambda x: print("text " + x.get_text(), flush=True))
box.pack_start(e, False, False, 0)
w.add(box)
w.connect("destroy", Gtk.main_quit)
w.show_all()
e.grab_focus()
Gtk.main()
"#;

/// 带 GTK 3 绑定的那个 python（PATH 上那个没有 ⇒ 系统自带的那个）；都没有 ⇒ `None`。
fn gtk_python() -> Option<&'static str> {
    ["python3", "/usr/bin/python3"].into_iter().find(|py| {
        std::process::Command::new(py)
            .args([
                "-c",
                "import gi; gi.require_version('Gtk', '3.0'); from gi.repository import Gtk",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    })
}

/// 起小程序，交回它与它一行一行的输出。
fn start_app(
    facts: &crate::home::Facts,
    script: &std::path::Path,
    home: &std::path::Path,
    skip: &[&str],
) -> (std::process::Child, std::sync::mpsc::Receiver<String>) {
    use std::io::BufRead;
    let mut c = std::process::Command::new(gtk_python().expect("有带 GTK 的 python"))
        .arg(script)
        .args(skip)
        .env("DISPLAY", format!(":{}", facts.display))
        .env("XAUTHORITY", &facts.xauth)
        .env("DBUS_SESSION_BUS_ADDRESS", &facts.bus)
        .env("GTK_MODULES", "gail:atk-bridge")
        .env("GDK_BACKEND", "x11")
        .env("HOME", home)
        .env_remove("NO_AT_BRIDGE")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .expect("起小程序");
    let out = c.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    (c, rx)
}

/// 等小程序印出 `want`（期限 `guard_core::wall::CEILING`）；交回这期间印的每一行。
fn heard(rx: &std::sync::mpsc::Receiver<String>, want: &str) -> Vec<String> {
    let until = std::time::Instant::now() + guard_core::wall::CEILING;
    let mut got = Vec::new();
    while let Some(wait) = until.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(wait) {
            Ok(l) => {
                let done = l == want;
                got.push(l);
                if done {
                    return got;
                }
            }
            Err(_) => break,
        }
    }
    panic!("小程序没印 {want}：{got:?}");
}

/// 等树里出现 `name` 那个控件，交回它的框心。
async fn wait_widget(own: &crate::platform::fs::Own, id: &str, name: &str) -> Option<(u16, u16)> {
    let mut live = crate::hands::Live::new(own, id).expect("屏在");
    let until = std::time::Instant::now() + guard_core::wall::CEILING;
    while std::time::Instant::now() < until {
        let s = live.look(None).await;
        if let Some(x) = s
            .tree
            .widgets
            .iter()
            .find(|x| x.name == name && x.role.contains("button"))
        {
            let (cx, cy) = x.rect.center();
            return Some((cx as u16, cy as u16));
        }
        let _ = crate::look::wait_stable(own, id, 300, 2_000).await;
    }
    None
}

/// 判据看不到树时印的那一串：连没连上、根底下几个程序、各自几个窗口。
#[cfg(target_os = "linux")]
async fn atspi_probe(session_bus: &str) -> String {
    use crate::hands::atspi::Atspi;
    let Some(a) = Atspi::connect(session_bus).await else {
        return "无障碍总线连接失败".into();
    };
    let Some(root) = a
        .proxy("org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root")
        .await
    else {
        return "根建不起来".into();
    };
    let apps = match root.get_children().await {
        Ok(v) => v,
        Err(e) => return format!("根的子节点问不到：{e}"),
    };
    let mut out = format!("根底下 {} 个：", apps.len());
    for app in apps {
        let dest = app.name_as_str().unwrap_or("").to_string();
        let path = app.path_as_str().to_string();
        match a.proxy(&dest, &path).await {
            Some(p) => {
                let name = p.name().await.map_err(|e| e.to_string());
                let kids = p
                    .get_children()
                    .await
                    .map(|v| v.len())
                    .map_err(|e| e.to_string());
                let st = match p.get_children().await {
                    Ok(v) if !v.is_empty() => match a
                        .proxy(v[0].name_as_str().unwrap_or(""), v[0].path_as_str())
                        .await
                    {
                        Some(w) => {
                            format!("{:?} {:?}", w.get_role_name().await, w.get_state().await)
                        }
                        None => "窗口建不起来".into(),
                    },
                    _ => String::new(),
                };
                out.push_str(&format!(" [{dest}{path} {name:?} 窗口 {kids:?} {st}]"));
            }
            None => out.push_str(&format!(" [{dest}{path} 建不起来]")),
        }
    }
    out
}

/// 带无障碍树的真屏那几条一条一条跑：两块屏同时走 AT-SPI，机器忙时取一棵树会过 `ATSPI_WITHIN_MS`、落到画布。
static ATSPI_SCREEN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 持有者那一条：握手 ＋ 照给的消息一条一条送，每条后面可等小程序印一行。
async fn send(viewer: &mut tokio::io::DuplexStream, msg: &[u8]) {
    use tokio::io::AsyncWriteExt;
    viewer.write_all(msg).await.unwrap();
    viewer.flush().await.unwrap();
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn a_held_session_records_three_steps_replays_after_a_move_and_stops_where_a_button_is_gone()
{
    let _one = ATSPI_SCREEN.lock().await;
    if crate::rig::skip("录制与回放") {
        return;
    }
    if gtk_python().is_none() {
        eprintln!("跳过 录制与回放：这台的 python3 没有 GTK 3 的绑定");
        return;
    }
    let (own, data) = crate::hold_tests::sandbox("hands-live");
    let live = crate::rig::open(&own, "hands1", 640, 480);
    let facts = crate::home::find(&own, "hands1").expect("列得出");
    if facts.bus.is_empty() {
        eprintln!("跳过 录制与回放：这台没有 dbus-daemon，起不了无障碍总线");
        return;
    }
    let script = data.join("demo.py");
    std::fs::write(&script, DEMO_APP).unwrap();
    let app_home = data.join("app-home");
    std::fs::create_dir_all(&app_home).unwrap();

    let (mut app, rx) = start_app(&facts, &script, &app_home, &[]);
    let Some(alpha) = wait_widget(&own, "hands1", "Alpha").await else {
        let mut l = crate::hands::Live::new(&own, "hands1").unwrap();
        let s = l.look(None).await;
        let probe = std::process::Command::new("dbus-send")
            .args([
                &format!("--bus={}", facts.bus),
                "--print-reply",
                "--dest=org.a11y.Bus",
                "/org/a11y/bus",
                "org.a11y.Bus.GetAddress",
            ])
            .output()
            .map(|o| {
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                )
            })
            .unwrap_or_default();
        let tree_probe = atspi_probe(&facts.bus).await;
        if tree_probe == "无障碍总线连接失败" {
            let _ = app.kill();
            eprintln!("跳过 录制与回放：这台起不来无障碍总线");
            return;
        }
        panic!(
            "树里一直没有 Alpha：{tree_probe} · 适配 {} · {} 个控件 {:?} · 问无障碍总线：{probe} · 小程序退了吗 {:?}",
            s.tree.adapter,
            s.tree.widgets.len(),
            s.tree.widgets.iter().take(10).map(|w| (&w.role, &w.name)).collect::<Vec<_>>(),
            app.try_wait()
        );
    };
    let beta = wait_widget(&own, "hands1", "Beta").await.expect("Beta");
    // 看一眼：控件清单从 AT-SPI 来，按编号点的就是那个框的中心。
    let seen = crate::hands::look(&own, "hands1").await.expect("看一眼");
    assert_eq!(seen.adapter, tree::ATSPI);
    let row = seen
        .rows
        .iter()
        .find(|r| r.contains("「Alpha」"))
        .expect("清单里有 Alpha");
    let num = row.split_whitespace().next().unwrap();
    assert_eq!(crate::hands::point_of(&own, "hands1", num), Some(alpha));

    // 人持有：经开 · 对拷（带录制）送握手、两下点击、一段字，再断开 ＝ 交回。
    let (gate, server) = crate::attach::open(&own, "hands1", true)
        .await
        .expect("持有");
    let (mut viewer, far) = tokio::io::duplex(1 << 22);
    let (r, w) = tokio::io::split(far);
    let (own2, id2) = (own.clone(), "hands1".to_string());
    let pump = tokio::spawn(async move {
        let rec = crate::attach::Record {
            own: &own2,
            id: &id2,
        };
        crate::attach::pump_recorded(r, w, server, gate, Some(rec)).await
    });
    let mut hs = b"RFB 003.008\n".to_vec();
    hs.extend_from_slice(&[1, 1]);
    send(&mut viewer, &hs).await;
    for (x, y, name) in [(alpha.0, alpha.1, "Alpha"), (beta.0, beta.1, "Beta")] {
        send(&mut viewer, &ptr(x, y, 0)).await;
        send(&mut viewer, &ptr(x, y, 1)).await;
        send(&mut viewer, &ptr(x, y, 0)).await;
        let rx_ref = &rx;
        let want = format!("click {name}");
        tokio::task::block_in_place(|| heard(rx_ref, &want));
    }
    for c in "hi".chars() {
        send(&mut viewer, &key(c as u32, true)).await;
        send(&mut viewer, &key(c as u32, false)).await;
    }
    tokio::task::block_in_place(|| heard(&rx, "text hi"));
    drop(viewer);
    pump.await.unwrap().ok();
    let _ = app.kill();
    let _ = app.wait();

    let h = crate::hands::read(&own, "hands1", 1).expect("录下了第 1 份");
    assert!(h.closed);
    let names: Vec<&str> = h.steps.iter().map(sel).collect();
    assert_eq!(names, ["Alpha", "Beta", "Note"], "{:#?}", h.steps);
    assert!(h.steps.iter().all(|s| s.target.selector.is_some()));
    assert_eq!(
        h.steps[2].action,
        Action::Type {
            text: "{Note}".into()
        }
    );
    assert_eq!(
        h.params,
        vec![Param {
            name: "Note".into(),
            value: "hi".into(),
            step: 3
        }]
    );
    let sop = std::fs::read_to_string(data.join("screens/hands1/hands/1/sop.md")).unwrap();
    for s in &h.steps {
        let r = s.target.rect;
        assert!(
            !sop.contains(&format!("{},{}", r.x, r.y)),
            "sop 里有坐标：{sop}"
        );
    }

    // 换一个窗口位置再回放 ⇒ 做完同样三步。
    let (mut app, rx) = start_app(&facts, &script, &app_home, &[]);
    wait_widget(&own, "hands1", "Alpha").await.expect("Alpha");
    let moved = std::process::Command::new("xdotool")
        .args([
            "search",
            "--onlyvisible",
            "--name",
            "^hands-demo$",
            "windowmove",
            "250",
            "180",
        ])
        .env("DISPLAY", format!(":{}", facts.display))
        .env("XAUTHORITY", &facts.xauth)
        .status()
        .expect("xdotool");
    assert!(moved.success());
    let mut after = alpha;
    for _ in 0..20 {
        after = wait_widget(&own, "hands1", "Alpha").await.expect("Alpha");
        if after != alpha {
            break;
        }
        let _ = crate::look::wait_stable(&own, "hands1", 300, 2_000).await;
    }
    assert_ne!(after, alpha, "窗口挪了");
    let got = crate::hands::replay(&own, "hands1", 1, &BTreeMap::new(), None, None)
        .await
        .expect("回放");
    assert_eq!(got, Replayed::Done { steps: 3 });
    tokio::task::block_in_place(|| heard(&rx, "click Alpha"));
    tokio::task::block_in_place(|| heard(&rx, "click Beta"));
    tokio::task::block_in_place(|| heard(&rx, "text hi"));
    let _ = app.kill();
    let _ = app.wait();

    // 去掉第二个按钮再回放 ⇒ 停在第 2 步、附候选，小程序只收到第 1 步那一下。
    let (mut app, rx) = start_app(&facts, &script, &app_home, &["Beta"]);
    wait_widget(&own, "hands1", "Alpha").await.expect("Alpha");
    let got = crate::hands::replay(&own, "hands1", 1, &BTreeMap::new(), None, None)
        .await
        .expect("回放");
    match got {
        Replayed::Stuck {
            step,
            why,
            candidates,
            ..
        } => {
            assert_eq!((step, why), (2, Why::NotFound));
            assert!(!candidates.is_empty(), "附候选");
        }
        r => panic!("没停在第 2 步：{r:?}"),
    }
    let _ = app.kill();
    let _ = app.wait();
    let lines: Vec<String> = rx.try_iter().collect();
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.starts_with("click"))
            .collect::<Vec<_>>(),
        ["click Alpha"],
        "{lines:?}"
    );

    let _ = crate::life_tests::stop_vnc_and_check_shm(live);
    // sop.md 用控件名说（字取文案表）。
    assert!(
        guard_core::contains_word(&sop, "Alpha") && guard_core::contains_word(&sop, "Beta"),
        "{sop}"
    );
}

#[test]
fn a_step_on_a_widget_never_falls_back_to_the_template() {
    let frame = canvas_with(&[(60, 40), (140, 40)]);
    let tpl = canvas_with(&[(60, 40)]).crop(56, 36, 28, 28);
    let s = Sight {
        tree: demo_tree(),
        frame: frame.clone(),
        window_at: None,
    };
    let mut gone = sel_target("push button", "Gamma");
    gone.template = Some("t1.png".into());
    assert_eq!(
        replay::find(&s, &gone, Some(&tpl), None),
        Hit::None,
        "控件没了 ⇒ 没找到，不去点像的地方"
    );
    // 没有选择器的步（画布）照模板找：两处像 ⇒ 不止一个。
    let canvas = Target {
        template: Some("t1.png".into()),
        ratio: Some([0.5, 0.5]),
        ..Target::default()
    };
    let s = Sight {
        tree: Tree::default(),
        frame,
        window_at: None,
    };
    assert_eq!(replay::find(&s, &canvas, Some(&tpl), None), Hit::Many);
}

#[tokio::test(flavor = "current_thread")]
async fn a_second_button_while_one_is_held_does_not_cut_a_step() {
    let (mut c, _) = cut(demo_tree());
    c.feed(&ptr(20, 20, 1), 1000).await;
    c.feed(&ptr(20, 20, 1 | 4), 1050).await;
    c.feed(&ptr(20, 20, 1), 1100).await;
    assert!(c.hands.steps.is_empty(), "右键松开不收左键那一下");
    c.feed(&ptr(20, 20, 0), 1150).await;
    assert_eq!(c.hands.steps.len(), 1);
    assert!(matches!(
        c.hands.steps[0].action,
        Action::Click {
            button: crate::hands::step::Button::Left
        }
    ));
}

#[tokio::test(flavor = "current_thread")]
async fn wheel_ticks_in_two_places_are_two_steps_and_shift_joins_a_combo() {
    let (mut c, _) = cut(demo_tree());
    c.feed(&ptr(20, 20, 16), 1000).await;
    c.feed(&ptr(20, 20, 0), 1000).await;
    c.feed(&ptr(300, 250, 16), 1100).await;
    c.feed(&ptr(300, 250, 0), 1100).await;
    assert_eq!(c.hands.steps.len(), 2, "两处各滚一下是两步");
    c.feed(&key(0xffe1, true), 1200).await;
    c.feed(&key(0xff09, true), 1200).await;
    c.feed(&key(0xff09, false), 1200).await;
    c.feed(&key(0xffe1, false), 1200).await;
    assert_eq!(
        c.hands.steps[2].action,
        Action::Keys {
            keys: "shift+tab".into()
        }
    );
}

#[test]
fn a_param_value_holding_another_placeholder_is_not_filled_again() {
    let mut v = BTreeMap::new();
    v.insert("a".to_string(), "{b}".to_string());
    v.insert("b".to_string(), "x".to_string());
    assert_eq!(crate::hands::step::fill("{a}-{b}-{c}", &v), "{b}-x-{c}");
}

#[tokio::test(flavor = "current_thread")]
async fn the_double_and_drag_lines_sit_at_4_pixels_and_400ms() {
    // 离上一下 4 像素、隔 400 毫秒 ⇒ 还算双击；5 像素 · 401 毫秒 ⇒ 各是一步。
    let (mut c, _) = cut(demo_tree());
    click_at(&mut c, 20, 20, 1000).await;
    click_at(&mut c, 24, 24, 1400).await;
    assert_eq!(c.hands.steps.len(), 1);
    let (mut c, _) = cut(demo_tree());
    click_at(&mut c, 20, 20, 1000).await;
    click_at(&mut c, 25, 20, 1100).await;
    assert_eq!(c.hands.steps.len(), 2, "5 像素外不并");
    let (mut c, _) = cut(demo_tree());
    click_at(&mut c, 20, 20, 1000).await;
    click_at(&mut c, 20, 20, 1401).await;
    assert_eq!(c.hands.steps.len(), 2, "401 毫秒不并");
    // 按下到放开挪了 4 像素还是点击，5 像素就是拖。
    let (mut c, _) = cut(demo_tree());
    c.feed(&ptr(20, 20, 1), 1000).await;
    c.feed(&ptr(24, 20, 0), 1050).await;
    assert!(matches!(c.hands.steps[0].action, Action::Click { .. }));
    c.feed(&ptr(20, 60, 1), 2000).await;
    c.feed(&ptr(25, 60, 0), 2050).await;
    assert!(matches!(c.hands.steps[1].action, Action::Drag { .. }));
}

// ───────────────────────── 真屏：screen-act 回效果 ─────────────────────────

/// 动一下、再取焦点（同 `screen-act` 的本体拼法）。
async fn act_seen(
    own: &crate::platform::fs::Own,
    id: &str,
    a: crate::act::Act,
) -> (crate::act::Seen, Option<String>) {
    let seen = crate::act::act_seen(own, id, &a, None).await.expect("动了");
    (seen, crate::hands::focus(own, id).await)
}

fn blank_click() -> crate::act::Act {
    crate::act::Act::Click {
        x: 600,
        y: 460,
        button: crate::act::Button::Left,
        double: false,
    }
}

/// 清单那一行的编号（`#3`）。
fn num_of(row: &str) -> &str {
    row.split_whitespace().next().unwrap()
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn an_act_answers_what_changed_and_where_the_focus_landed() {
    let _one = ATSPI_SCREEN.lock().await;
    if crate::rig::skip("动一下回效果") {
        return;
    }
    if gtk_python().is_none() {
        eprintln!("跳过 动一下回效果：这台的 python3 没有 GTK 3 的绑定");
        return;
    }
    let (own, data) = crate::hold_tests::sandbox("acted-live");
    let live = crate::rig::open(&own, "acted1", 640, 480);
    let facts = crate::home::find(&own, "acted1").expect("列得出");
    if facts.bus.is_empty() {
        eprintln!("跳过 动一下回效果：这台没有 dbus-daemon，起不了无障碍总线");
        return;
    }
    let look_json = data.join("screens/acted1/hands/look.json");

    // 还没有程序：树里一个窗口都没有 ⇒ 画布那一种，不给焦点；点空处画面不变（指针挪了不算）。
    let (seen, focus) = act_seen(&own, "acted1", blank_click()).await;
    assert_eq!(focus, None);
    assert_eq!(seen.changed, None, "点空处画面不变");
    assert!(seen.settled);
    assert!(!look_json.exists(), "没 look 过、没有焦点 ⇒ 不建 look.json");

    let script = data.join("demo.py");
    std::fs::write(&script, DEMO_APP).unwrap();
    let app_home = data.join("app-home");
    std::fs::create_dir_all(&app_home).unwrap();
    let (mut app, rx) = start_app(&facts, &script, &app_home, &[]);
    if wait_widget(&own, "acted1", "Alpha").await.is_none() {
        let _ = app.kill();
        if atspi_probe(&facts.bus).await == "无障碍总线连接失败" {
            eprintln!("跳过 动一下回效果：这台起不来无障碍总线");
            return;
        }
        panic!("树里一直没有 Alpha");
    }

    // 没 look 过：点一下 Note（窗口成了活动窗口、焦点在 Note），焦点那一行从 #1 起，look.json 只这一项。
    let note_at = {
        let mut l = crate::hands::Live::new(&own, "acted1").unwrap();
        let s = l.look(None).await;
        let (x, y) = s
            .tree
            .widgets
            .iter()
            .find(|w| w.name == "Note")
            .unwrap_or_else(|| panic!("树里有 Note：{:?}", s.tree.widgets))
            .rect
            .center();
        (x as u16, y as u16)
    };
    let click_note = crate::act::Act::Click {
        x: note_at.0,
        y: note_at.1,
        button: crate::act::Button::Left,
        double: false,
    };
    let (_, focus) = act_seen(&own, "acted1", click_note.clone()).await;
    let Some(focus) = focus else {
        let mut l = crate::hands::Live::new(&own, "acted1").unwrap();
        let s = l.look(None).await;
        panic!(
            "Note 有焦点：适配 {} · {:?}",
            s.tree.adapter,
            s.tree
                .widgets
                .iter()
                .map(|w| (&w.role, &w.name, w.focused))
                .collect::<Vec<_>>()
        );
    };
    assert!(
        focus.starts_with("#1 ") && focus.contains("「Note」"),
        "{focus}"
    );
    let first: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&look_json).unwrap()).unwrap();
    assert_eq!(first.as_array().map(Vec::len), Some(1), "{first}");

    // look 一次：编号以它为准。
    let looked = crate::hands::look(&own, "acted1").await.expect("看一眼");
    let row = |name: &str| {
        looked
            .rows
            .iter()
            .find(|r| r.contains(&format!("「{name}」")))
            .cloned()
            .unwrap_or_else(|| panic!("清单里有 {name}：{:?}", looked.rows))
    };
    let (note, alpha) = (row("Note"), row("Alpha"));

    // 再点一下已有焦点、空着的 Note：画面一点没变（点窗口外会让窗口失去活动、标题栏变色，那是真变）。
    let (seen, focus) = act_seen(&own, "acted1", click_note).await;
    assert_eq!(seen.changed, None, "再点已有焦点的空输入框，画面不变");
    assert!(seen.settled, "画面稳下来了");
    let focus = focus.expect("Note 有焦点");
    assert_eq!(num_of(&focus), num_of(&note), "{focus} · {note}");
    assert!(focus.contains("「Note」"), "{focus}");

    let (seen, focus) = act_seen(&own, "acted1", crate::act::Act::Type("hi".into())).await;
    heard(&rx, "text hi");
    let note_box = {
        let mut l = crate::hands::Live::new(&own, "acted1").unwrap();
        let s = l.look(None).await;
        s.tree
            .widgets
            .iter()
            .find(|w| w.name == "Note")
            .expect("树里有 Note")
            .rect
    };
    let changed = seen.changed.expect("打了字，画面变了");
    assert!(
        note_box.contains(changed.x as i32, changed.y as i32)
            && note_box.contains(
                (changed.x + changed.width - 1) as i32,
                (changed.y + changed.height - 1) as i32
            ),
        "变的那一块落在 Note 的框里：{changed:?} · {note_box:?}"
    );
    assert!(
        focus.as_deref().is_some_and(|f| f.contains("「Note」")),
        "{focus:?}"
    );

    let (_, focus) = act_seen(&own, "acted1", crate::act::Act::Keys("tab".into())).await;
    let focus = focus.expect("Tab 之后有焦点");
    assert!(focus.contains("「Alpha」"), "{focus}");
    assert_eq!(num_of(&focus), num_of(&alpha), "{focus} · {alpha}");

    // 焦点那个框不在 look.json 里：接在最大号后面补一项，已有的号不动，补上的号折得回它的框心。
    let kept = r#"[{"n":1,"rect":[0,0,1,1]},{"n":7,"rect":[2,2,1,1]}]"#;
    std::fs::write(&look_json, kept).unwrap();
    let (_, focus) = act_seen(&own, "acted1", crate::act::Act::Keys("shift".into())).await;
    let focus = focus.expect("Alpha 有焦点");
    assert!(
        focus.starts_with("#8 ") && focus.contains("「Alpha」"),
        "{focus}"
    );
    let now: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(&look_json).unwrap()).unwrap();
    let was: Vec<serde_json::Value> = serde_json::from_str(kept).unwrap();
    assert_eq!(now.len(), 3, "{now:?}");
    assert_eq!(now[..2], was[..], "已有的号原样");
    let alpha_box = {
        let mut l = crate::hands::Live::new(&own, "acted1").unwrap();
        let s = l.look(None).await;
        s.tree
            .widgets
            .iter()
            .find(|w| w.name == "Alpha" && w.role.contains("button"))
            .expect("树里有 Alpha")
            .rect
    };
    let (cx, cy) = alpha_box.center();
    assert_eq!(
        crate::hands::point_of(&own, "acted1", "#8"),
        Some((cx as u16, cy as u16))
    );

    let _ = app.kill();
    let _ = app.wait();
    let _ = crate::life_tests::stop_vnc_and_check_shm(live);
}
