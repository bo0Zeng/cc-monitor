//! 策略设置的声明：后端只照格的种类校验形状与范围，不认格的意思；分段上刷一截是纯算术。

use super::*;
use serde_json::json;

/// 一天里的分钟写成界面交来的那种字（`H:MM`）。
fn hm(m: u64) -> String {
    format!("{}:{:02}", m / 60, m % 60)
}

/// 样例「离重置近的权重高」那一份声明（用量上限 · 上限类型 · 权重容差 · 强制切换阈值 · 耗尽后启用 · 启用延迟 · 单次用量上限）：五种格都在里面。
fn full_form() -> Vec<Cell> {
    super::super::script::parse(super::super::samples::of(1))
        .expect("读得懂")
        .head
        .form
}

fn codes(form: &[Cell], v: serde_json::Value) -> Vec<(String, &'static str)> {
    check(form, &v)
        .into_iter()
        .map(|b| (b.cell, b.code))
        .collect()
}

/// ★ 一份合声明的设置收得下；每种格各错一处 ⇒ 恰好那一格、那一个码；分排那一格没有了（`row` ⇒ `unknown`）。
#[test]
fn each_kind_of_cell_is_checked_by_its_shape_only() {
    let f = full_form();
    let kinds: Vec<Kind> = f.iter().map(|c| c.kind).collect();
    for k in [
        Kind::Percent,
        Kind::Minutes,
        Kind::Toggle,
        Kind::Choice,
        Kind::DaySegments,
    ] {
        assert!(kinds.contains(&k), "{k:?}");
    }
    let ok = json!({
        "caps": {"5h": [{"from": 0, "to": 600, "v": 80}, {"from": 600, "to": 1440, "v": 0}]},
        "capKind": "hard",
        "close": 25,
        "force": null,
        "accounts": [
            {"start": true},
            {"id": "lab", "fallback": true, "delay": 30, "stint": 20, "capKind": "soft", "caps": {"7d": []}},
            {"id": "team", "stint": null},
            {"id": "api", "fallback": false},
        ],
    });
    assert_eq!(codes(&f, ok), []);
    for (v, want) in [
        (json!({"close": 160}), ("close", "range")),
        (json!({"close": "x"}), ("close", "type")),
        (json!({"close": null}), ("close", "type")),
        (json!({"capKind": "mid"}), ("capKind", "of")),
        (json!({"delay": 5}), ("delay", "unknown")),
        (json!({"nope": 1}), ("nope", "unknown")),
        (
            json!({"caps": {"5h": [{"from": 0, "to": 2000, "v": 1}]}}),
            ("caps.5h[0]", "range"),
        ),
        (json!({"caps": {"1h": []}}), ("caps.1h", "unknown")),
        (
            json!({"caps": {"5h": [{"from": 0, "to": 600, "v": 1}, {"from": 500, "to": 700, "v": 1}]}}),
            ("caps.5h[1]", "overlap"),
        ),
        (
            json!({"accounts": [{"id": "a", "delay": 1.5}]}),
            ("accounts[0].delay", "type"),
        ),
        (
            json!({"accounts": [{"id": "a", "stint": 101}]}),
            ("accounts[0].stint", "range"),
        ),
        (
            json!({"accounts": [{"id": "a", "fallback": 1}]}),
            ("accounts[0].fallback", "type"),
        ),
        (
            json!({"accounts": [{"id": "a", "close": 1}]}),
            ("accounts[0].close", "unknown"),
        ),
        (
            json!({"accounts": [{"id": "a", "row": 1}]}),
            ("accounts[0].row", "unknown"),
        ),
        (
            json!({"accounts": [{"id": "a"}, {"id": "a"}]}),
            ("accounts[1]", "dup"),
        ),
        (
            json!({"accounts": [{"start": false}]}),
            ("accounts[0]", "account"),
        ),
        (
            json!({"accounts": [{"id": "../x"}]}),
            ("accounts[0]", "account"),
        ),
    ] {
        assert_eq!(codes(&f, v.clone()), [(want.0.to_string(), want.1)], "{v}");
    }
    assert_eq!(codes(&f, json!([1])), [(String::new(), "type")]);
}

/// ★ 格的种类只有五种：`row` 那种读不进来（声明里写了 ⇒ 这份策略读不懂）。
#[test]
fn a_row_cell_is_not_a_kind_any_more() {
    let r: Result<Cell, _> =
        serde_json::from_value(json!({"key": "row", "kind": "row", "scope": "each", "label": "x"}));
    assert!(r.is_err());
}

/// 声明本身：键重 · 占号列表那一格 · 选项空 · `inherit` 不在每号那一层 ⇒ 读文件那一下就拒。
#[test]
fn a_bad_form_is_refused_when_the_file_is_read() {
    let mut f = full_form();
    assert!(check_form(&f).is_ok());
    f.push(f[0].clone());
    assert!(check_form(&f).is_err());
    let mut f = full_form();
    f[0].key = ACCOUNTS.into();
    assert!(check_form(&f).is_err());
    let mut f = full_form();
    let i = f
        .iter()
        .position(|c| c.kind == Kind::Choice)
        .expect("有一格选项");
    f[i].choices.clear();
    assert!(check_form(&f).is_err());
    let mut f = full_form();
    let i = f.iter().position(|c| c.inherit).expect("有一格跟总体");
    f[i].scope = Scope::All;
    assert!(check_form(&f).is_err());
}

/// ★ 说明写法：样例合规；标签里写了第二人称或讲结构的字 ⇒ 不合规（设置照样能用）。
#[test]
fn second_person_or_structure_words_in_labels_are_flagged() {
    for n in 0..3 {
        let f = super::super::script::parse(super::super::samples::of(n))
            .expect("读")
            .head
            .form;
        assert!(!words_bad(&f), "样例 {n}");
    }
    for bad in ["你的上限", "参数", "Your limit"] {
        let mut f = full_form();
        f[0].label = super::super::script::Text::One(bad.into());
        assert!(words_bad(&f), "{bad}");
    }
}

/// ★ 分段上刷一截（`seg` 那一意图的算术）：刷进去、跨午夜拆两截、连着一样的并成一段。
#[test]
fn painting_a_span_splits_merges_and_wraps() {
    assert_eq!(day_paint(&[], 1200, 1380, 0.0), [(1200, 1380, 0.0)]);
    assert_eq!(
        day_paint(&[(0, 1440, 80.0)], 1320, 1440, 50.0),
        [(0, 1320, 80.0), (1320, 1440, 50.0)]
    );
    assert_eq!(
        day_paint(&[(0, 600, 80.0), (600, 1440, 0.0)], 600, 900, 80.0),
        [(0, 900, 80.0), (900, 1440, 0.0)]
    );
    assert_eq!(
        day_paint(&[(0, 1440, 80.0)], 1320, 120, 50.0),
        [(0, 120, 50.0), (120, 1320, 80.0), (1320, 1440, 50.0)],
        "from > to ⇒ 跨午夜两截"
    );
}

/// ★ 放进一截不并（改第 at 段用）：别的段只让出那一截——整段盖住的没了、落在中间的拆两半、跨边界的两边各削一截；
/// 跟新值一样的邻段照旧分开。结果排好、不重叠。
#[test]
fn cutting_in_a_span_only_clips_the_others() {
    let three = [(0, 240, 50.0), (240, 780, 70.0), (780, 1440, 90.0)];
    assert_eq!(
        day_cut_in(&three, 200, 800, 90.0),
        [(0, 200, 50.0), (200, 800, 90.0), (800, 1440, 90.0)],
        "跨两段边界、整段盖住中间那段；同值邻段不并"
    );
    assert_eq!(
        day_cut_in(&[(0, 1440, 80.0)], 600, 900, 80.0),
        [(0, 600, 80.0), (600, 900, 80.0), (900, 1440, 80.0)],
        "落在一段中间 ⇒ 那段拆两半"
    );
    assert_eq!(day_cut_in(&three, 600, 600, 1.0), three, "空的一截不放");
}

/// ★ 24 小时条上刷一段那一意图（`day`）没有了：分段只经 `seg` · `same` 改。
#[test]
fn the_day_paint_intent_is_gone() {
    let day = json!({"day": {"key": "caps", "window": "5h", "from": 0, "to": 60, "v": 1}});
    assert!(serde_json::from_value::<RotEdit>(day).is_err());
}

fn cell<'a>(f: &'a [Cell], key: &str) -> &'a Cell {
    f.iter().find(|c| c.key == key).expect(key)
}

/// ★ 继承只在这里解：号那一行有这一格（值是 `null` 也算有）⇒ 自己的；声明说跟总体 ⇒ 总体的（总体也没设 ⇒ 默认）；否则默认。
/// 24 小时条按窗解：那一窗是段组才算设了。
#[test]
fn a_cell_resolves_own_then_all_then_default_and_null_counts_as_set() {
    let f = full_form();
    let s = json!({
        "force": null,
        "capKind": "hard",
        "caps": {"5h": [{"from": 0, "to": 1440, "v": 80}]},
        "accounts": [
            {"start": true, "stint": null, "capKind": "soft", "caps": {"7d": [{"from": 0, "to": 600, "v": 30}]}},
            {"id": "b"},
        ],
    });
    assert_eq!(
        value_of(cell(&f, "force"), &s, None),
        (Value::Null, RotFrom::Own),
        "总体设成空的那一项"
    );
    assert_eq!(
        value_of(cell(&f, "close"), &s, None),
        (json!(0), RotFrom::Default)
    );
    assert_eq!(
        value_of(cell(&f, "stint"), &s, Some(0)),
        (Value::Null, RotFrom::Own),
        "号那一行设成空的那一项"
    );
    assert_eq!(
        value_of(cell(&f, "stint"), &s, Some(1)),
        (Value::Null, RotFrom::Default),
        "不跟总体 ⇒ 默认"
    );
    assert_eq!(
        value_of(cell(&f, "capKind"), &s, Some(0)),
        (json!("soft"), RotFrom::Own)
    );
    assert_eq!(
        value_of(cell(&f, "capKind"), &s, Some(1)),
        (json!("hard"), RotFrom::All)
    );
    assert_eq!(
        value_of(
            cell(&f, "capKind"),
            &json!({"accounts": [{"id": "b"}]}),
            Some(0)
        ),
        (json!("soft"), RotFrom::All),
        "总体也没设 ⇒ 默认，仍是跟总体"
    );
    let caps = cell(&f, "caps");
    assert_eq!(
        day_of(caps, &s, None, "5h"),
        (vec![(0, 1440, 80.0)], RotFrom::Own)
    );
    assert_eq!(
        day_of(caps, &s, None, "7d"),
        (vec![(0, 1440, 100.0)], RotFrom::Default),
        "没设 ⇒ 声明默认那一整段"
    );
    assert_eq!(
        day_of(caps, &s, Some(0), "7d"),
        (vec![(0, 600, 30.0)], RotFrom::Own)
    );
    assert_eq!(
        day_of(caps, &s, Some(0), "5h"),
        (vec![(0, 1440, 80.0)], RotFrom::All),
        "号设了别的窗，这一窗照样跟总体"
    );
    assert_eq!(
        day_of(caps, &s, Some(1), "5h"),
        (vec![(0, 1440, 80.0)], RotFrom::All)
    );
}

/// ★ 改设置交意图：设一格 · 改分段（照此刻生效的那组改、写成那一行自己的；删空 ⇒ 删那一窗、那一行全空 ⇒ 删那一格回到跟总体）·
/// 拖号牌（排到落点前头）· 加 · 移出 · 不动；行号越界 · 不是 24 小时条 ⇒ 入参不对。
#[test]
fn an_edit_is_applied_where_the_form_says() {
    let f = full_form();
    let s = json!({"caps": {"5h": [{"from": 0, "to": 1440, "v": 80}]},
                   "accounts": [{"start": true}, {"id": "a"}, {"id": "b", "delay": 5}]});
    let ap = |e: RotEdit| apply(&f, &s, &e);
    let seg = |row: Option<usize>, at: Option<usize>, g: Option<(u64, u64, f64)>| RotEdit::Seg {
        key: "caps".into(),
        row,
        window: "5h".into(),
        at,
        seg: g.map(|(from, to, v)| RotSeg {
            from: hm(from),
            to: hm(to),
            v,
        }),
    };
    let painted = ap(seg(Some(1), None, Some((0, 600, 50.0)))).expect("ok");
    assert_eq!(
        painted["accounts"][1]["caps"],
        json!({"5h": [{"from": 0, "to": 600, "v": 50}, {"from": 600, "to": 1440, "v": 80}]}),
        "照跟着的总体那组刷"
    );
    assert_eq!(painted["caps"], s["caps"], "总体没动");
    let once = apply(&f, &painted, &seg(Some(1), Some(1), None)).expect("ok");
    let erased = apply(&f, &once, &seg(Some(1), Some(0), None)).expect("ok");
    assert_eq!(
        erased["accounts"][1],
        json!({"id": "a"}),
        "删空 ⇒ 回到跟总体"
    );
    let total = ap(seg(None, Some(0), None)).expect("ok");
    assert_eq!(total["caps"], json!({}), "总体那一格刷空只删那一窗");
    assert_eq!(
        ap(RotEdit::Set {
            key: "force".into(),
            row: None,
            v: Value::Null
        })
        .expect("ok")["force"],
        Value::Null
    );
    assert_eq!(
        ap(RotEdit::Set {
            key: "delay".into(),
            row: Some(2),
            v: json!(9)
        })
        .expect("ok")["accounts"][2]["delay"],
        json!(9)
    );
    let ids = |v: Value| -> Vec<Value> {
        v["accounts"]
            .as_array()
            .expect("排")
            .iter()
            .map(|r| r.get("id").cloned().unwrap_or(json!("start")))
            .collect()
    };
    assert_eq!(
        ids(ap(RotEdit::Move { from: 2, to: 0 }).expect("ok")),
        [json!("b"), json!("start"), json!("a")]
    );
    assert_eq!(
        ids(ap(RotEdit::Move { from: 0, to: 2 }).expect("ok")),
        [json!("a"), json!("start"), json!("b")]
    );
    assert_eq!(
        ids(ap(RotEdit::Add {
            account: "c".into()
        })
        .expect("ok")),
        [json!("start"), json!("a"), json!("b"), json!("c")]
    );
    assert_eq!(
        ids(ap(RotEdit::Remove { row: 0 }).expect("ok")),
        [json!("a"), json!("b")]
    );
    for bad in [
        RotEdit::Remove { row: 3 },
        RotEdit::Move { from: 0, to: 3 },
        RotEdit::Set {
            key: "delay".into(),
            row: Some(7),
            v: json!(1),
        },
        RotEdit::Seg {
            key: "close".into(),
            row: None,
            window: "5h".into(),
            at: None,
            seg: Some(RotSeg {
                from: "0".into(),
                to: "1".into(),
                v: 1.0,
            }),
        },
        RotEdit::Seg {
            key: "caps".into(),
            row: None,
            window: "5h".into(),
            at: None,
            seg: Some(RotSeg {
                from: "0".into(),
                to: "25:00".into(),
                v: 1.0,
            }),
        },
    ] {
        assert!(apply(&f, &s, &bad).is_err(), "{bad:?}");
    }
}

/// ★ 改第 at 段只动那一段：别的段原样留着，跟新值一样的邻段也不并进来（段数不变、往下照号改得到）。
#[test]
fn editing_one_segment_keeps_the_others() {
    let f = full_form();
    let three = json!([{"from": 0, "to": 240, "v": 50}, {"from": 240, "to": 780, "v": 70},
                       {"from": 780, "to": 1440, "v": 90}]);
    let s = json!({"caps": {"5h": three}});
    let edit = |at: usize, from: &str, to: &str, v: f64| RotEdit::Seg {
        key: "caps".into(),
        row: None,
        window: "5h".into(),
        at: Some(at),
        seg: Some(RotSeg {
            from: from.into(),
            to: to.into(),
            v,
        }),
    };
    for v in [60.0, 90.0, 50.0] {
        let once = apply(&f, &s, &edit(1, "04:00", "13:00", v)).expect("ok");
        let want = json!([{"from": 0, "to": 240, "v": 50}, {"from": 240, "to": 780, "v": v as i64},
                          {"from": 780, "to": 1440, "v": 90}]);
        assert_eq!(
            once["caps"]["5h"], want,
            "改第 1 段为 {v}：三段还在、头尾原样"
        );
        let twice = apply(&f, &once, &edit(2, "13:00", "24:00", 80.0)).expect("第 2 段还在");
        assert_eq!(
            twice["caps"]["5h"][2],
            json!({"from": 780, "to": 1440, "v": 80})
        );
    }
    let wrap = apply(&f, &s, &edit(1, "22:00", "02:00", 90.0)).expect("ok");
    assert_eq!(
        wrap["caps"]["5h"],
        json!([{"from": 0, "to": 120, "v": 90}, {"from": 120, "to": 240, "v": 50},
               {"from": 780, "to": 1320, "v": 90}, {"from": 1320, "to": 1440, "v": 90}]),
        "跨午夜：两截各自放回，别的段只让出那两截"
    );
    assert!(check(&f, &wrap).is_empty(), "改完的分段过得了校验");
    assert_eq!(
        apply(&f, &s, &edit(3, "01:00", "02:00", 1.0)),
        Err("no segment 3".into()),
        "at 越界 ⇒ 入参不对"
    );
}

/// 这一组的意图都不问账号库：号都当在库里。
fn apply(form: &[Cell], settings: &Value, edit: &RotEdit) -> Result<Value, String> {
    super::apply(form, settings, edit, &|_| true)
}

/// ★ 恢复默认：那一格的键从那一行（或总体）删掉，别的键不动；分段那一格整格删（几窗一起）；本来就没设 ⇒ 原样。
/// `v: null` 不是恢复默认（可空的那一格设成空的那一项）。清掉库里没有的号：开会话的号那一行 · 库里有的照留、照原先后。
#[test]
fn a_cell_goes_back_to_default_and_missing_accounts_are_pruned() {
    let f = full_form();
    let s = json!({"caps": {"5h": [{"from": 0, "to": 1440, "v": 80}]}, "force": 20,
                   "accounts": [{"start": true}, {"id": "gone", "delay": 1}, {"id": "a", "delay": 5, "caps": {"5h": [], "7d": []}}, {"id": "b"}]});
    let reset = |key: &str, row: Option<usize>| {
        apply(
            &f,
            &s,
            &RotEdit::Reset {
                key: key.into(),
                row,
            },
        )
        .expect("ok")
    };
    let a = reset("delay", Some(2));
    assert_eq!(
        a["accounts"][2],
        json!({"id": "a", "caps": {"5h": [], "7d": []}})
    );
    assert_eq!(a["accounts"][1], s["accounts"][1], "别的行不动");
    assert_eq!(
        reset("caps", Some(2))["accounts"][2],
        json!({"id": "a", "delay": 5})
    );
    let top = reset("force", None);
    assert!(top.get("force").is_none() && top["caps"] == s["caps"]);
    assert_eq!(reset("delay", Some(3)), s, "没设过 ⇒ 原样");
    assert!(apply(
        &f,
        &s,
        &RotEdit::Reset {
            key: "delay".into(),
            row: Some(9)
        }
    )
    .is_err());
    let here = |id: &str| id != "gone";
    let pruned = super::apply(&f, &s, &RotEdit::Prune {}, &here).expect("ok");
    assert_eq!(
        pruned["accounts"],
        json!([{"start": true}, {"id": "a", "delay": 5, "caps": {"5h": [], "7d": []}}, {"id": "b"}])
    );
    assert_eq!(pruned["caps"], s["caps"]);
}

/// 编辑器那一份的声明（显示条件 · 同第一窗 · 记号都在里面）。
fn editor_form() -> Vec<Cell> {
    super::super::script::parse(super::super::editor::SOURCE)
        .expect("读得懂")
        .head
        .form
}

/// ★ 显示条件：那一格取这个值才出（号那一行照号那一行的值）；指的不是开关 / 几选一、值它收不下、总体那一格指每号那一格 ⇒ 声明不对。
#[test]
fn a_cell_shows_only_when_the_other_cell_has_that_value() {
    let f = editor_form();
    assert!(check_form(&f).is_ok());
    let s = json!({"accounts": [{"id": "a", "in": "delay"}, {"id": "b"}]});
    let wait = cell(&f, "wait");
    assert!(shown(&f, wait, &s, Some(0)));
    assert!(!shown(&f, wait, &s, Some(1)), "没设 ⇒ 默认那一项，不出");
    assert!(shown(&f, cell(&f, "caps"), &s, Some(1)), "没有条件的照出");
    let bad = |edit: &dyn Fn(&mut Vec<Cell>)| {
        let mut g = editor_form();
        edit(&mut g);
        check_form(&g).is_err()
    };
    let at = |g: &mut Vec<Cell>, k: &str| g.iter().position(|c| c.key == k).expect(k);
    assert!(bad(&|g| {
        let i = at(g, "wait");
        g[i].show_if.as_mut().expect("有条件").v = json!("never");
    }));
    assert!(bad(&|g| {
        let i = at(g, "wait");
        g[i].show_if.as_mut().expect("有条件").key = "caps".into();
    }));
    assert!(bad(&|g| {
        let i = at(g, "smart");
        g[i].show_if = Some(cmd_wire::accounts::rotation::FormShowIf {
            key: "in".into(),
            v: json!("delay"),
        });
    }));
    assert!(bad(&|g| {
        let i = at(g, "in");
        g[i].follow = true;
    }));
}

/// ★ 同第一窗：后面那一窗没另设 ⇒ 同第一窗（第一窗没设 ⇒ 声明默认那一整段）；「另设」把此刻生效的写成自己的，「同」删掉自己的。
/// 一段一行：改第几段先抹掉旧的再刷新的 · 删一段 · 加一段压过它盖住的。
#[test]
fn a_later_window_follows_the_first_and_segments_are_edited_one_by_one() {
    let f = editor_form();
    let caps = cell(&f, "caps");
    let s = json!({"accounts": [{"id": "a", "caps": {"5h": [{"from": 0, "to": 600, "v": 50}, {"from": 600, "to": 1440, "v": 80}]}}, {"id": "b"}]});
    assert_eq!(
        day_of(caps, &s, Some(1), "5h"),
        (vec![(0, 1440, 90.0)], RotFrom::Default)
    );
    assert_eq!(
        day_of(caps, &s, Some(1), "7d"),
        (vec![(0, 1440, 90.0)], RotFrom::Same)
    );
    assert_eq!(day_of(caps, &s, Some(0), "7d").1, RotFrom::Same);
    let ap = |s: &Value, e: RotEdit| apply(&f, s, &e).expect("ok");
    let own = ap(
        &s,
        RotEdit::Same {
            key: "caps".into(),
            row: Some(0),
            window: "7d".into(),
            same: false,
        },
    );
    assert_eq!(
        own["accounts"][0]["caps"]["7d"], s["accounts"][0]["caps"]["5h"],
        "另设 ⇒ 照此刻的写成自己的"
    );
    let back = ap(
        &own,
        RotEdit::Same {
            key: "caps".into(),
            row: Some(0),
            window: "7d".into(),
            same: true,
        },
    );
    assert_eq!(back, s);
    let seg = |at: Option<usize>, g: Option<(u64, u64, f64)>| RotEdit::Seg {
        key: "caps".into(),
        row: Some(0),
        window: "5h".into(),
        at,
        seg: g.map(|(from, to, v)| RotSeg {
            from: hm(from),
            to: hm(to),
            v,
        }),
    };
    let segs = |v: &Value| v["accounts"][0]["caps"]["5h"].clone();
    assert_eq!(
        segs(&ap(&s, seg(Some(0), Some((0, 480, 50.0))))),
        json!([{"from": 0, "to": 480, "v": 50}, {"from": 600, "to": 1440, "v": 80}]),
        "第 0 段缩短：抹掉旧的再刷新的（缩出来那截空着）"
    );
    assert_eq!(
        segs(&ap(&s, seg(Some(1), None))),
        json!([{"from": 0, "to": 600, "v": 50}]),
        "删第 1 段"
    );
    assert_eq!(
        segs(&ap(&s, seg(None, Some((1200, 1380, 0.0))))),
        json!([{"from": 0, "to": 600, "v": 50}, {"from": 600, "to": 1200, "v": 80}, {"from": 1200, "to": 1380, "v": 0}, {"from": 1380, "to": 1440, "v": 80}]),
        "加一段压过它盖住的"
    );
    assert_eq!(
        segs(&ap(
            &json!({"accounts": [{"id": "a"}]}),
            seg(None, Some((1200, 1380, 0.0)))
        )),
        json!([{"from": 0, "to": 1200, "v": 90}, {"from": 1200, "to": 1380, "v": 0}, {"from": 1380, "to": 1440, "v": 90}]),
        "没设的照声明默认那一整段刷"
    );
    assert_eq!(
        segs(&ap(&s, seg(Some(1), Some((1380, 420, 0.0))))),
        json!([{"from": 0, "to": 420, "v": 0}, {"from": 420, "to": 600, "v": 50}, {"from": 1380, "to": 1440, "v": 0}]),
        "跨午夜的一段（23:00 → 07:00）刷两截"
    );
    assert!(apply(&f, &s, &seg(Some(5), None)).is_err());
    assert!(apply(&f, &s, &seg(None, Some((600, 600, 1.0)))).is_err());
}

/// ★ 分段交来的是原样的字，钟点只在这里认一种：`20:30` · `2030` · `20` · `9` 都认，`24:00` ⇒ 一整天的末尾；
/// 小时过 24 · 分钟过 59 · 过了 24:00 · 空 · 不是数 ⇒ 不认（那一段不改）。
#[test]
fn the_clock_words_are_read_in_one_place() {
    for (text, want) in [
        ("20:30", Some(1230)),
        ("2030", Some(1230)),
        ("20", Some(1200)),
        ("9", Some(540)),
        (" 7:05 ", Some(425)),
        ("24:00", Some(1440)),
        ("0", Some(0)),
        ("24:30", None),
        ("25", None),
        ("2061", None),
        ("", None),
        ("ab", None),
        ("20:3", None),
    ] {
        assert_eq!(day_minute(text), want, "{text:?}");
    }
    let f = full_form();
    let s = json!({"caps": {"5h": [{"from": 0, "to": 1440, "v": 80}]}});
    let seg = |from: &str, to: &str| RotEdit::Seg {
        key: "caps".into(),
        row: None,
        window: "5h".into(),
        at: None,
        seg: Some(RotSeg {
            from: from.into(),
            to: to.into(),
            v: 0.0,
        }),
    };
    assert_eq!(
        apply(&f, &s, &seg("2000", "23")).expect("ok")["caps"]["5h"],
        json!([{"from": 0, "to": 1200, "v": 80}, {"from": 1200, "to": 1380, "v": 0}, {"from": 1380, "to": 1440, "v": 80}])
    );
    assert!(apply(&f, &s, &seg("20:00", "23:61")).is_err());
    assert!(apply(&f, &s, &seg("", "23")).is_err());
}
