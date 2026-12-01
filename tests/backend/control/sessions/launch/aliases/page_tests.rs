//! 设置窗那一页的五条命令（`profiles-read` · `-resolve` · `-impact` · `-bases` · `-write`）：
//! 合并只问 `profile::resolve`，界面拿到的是成品（每格标签 · 值的说法 · 来自哪一段 · 被谁盖掉 · 「等于」那一行）。
//! 「等于」那一行要帧面宿主那一份（`faces::sessions::launch::profiles_face::preview_resolved`，同 `ccm @名 -- --ccm-print`）、金样里的码集合要命令表
//! ⇒ 整份挂主 crate（`tests/backend/cross/assets.rs`）：控制面是独立的包、够不到上层。

use crate::control::sessions::launch::aliases::page::{self, *};
use crate::control::sessions::launch::aliases::test_support::HomeDoor;
use crate::control::sessions::launch::aliases::{self as aliases, profile};
use crate::platform::shell::dialect::Shell;
use copy_core::copy_text;
use serde_json::{json, Value};
use std::path::PathBuf;

// 五口经帧面那一跳：入参按类型收（同 `typed::take`），回包成 `Value`（同 `spec::wire`）——下面的判据照线上那一形读。
// 本地这几个同名函数盖住 `page::*` 里那几个。
type Wired = Result<Value, crate::common::said::Said>;

fn taken<R: serde::de::DeserializeOwned>(args: &Value) -> Result<R, crate::common::said::Said> {
    crate::wire::typed::take(args).map_err(|f| crate::common::said::Said::new("bad_args", f.said))
}

fn wired<T: serde::Serialize>(got: Result<T, crate::common::said::Said>) -> Wired {
    got.map(|v| serde_json::to_value(v).unwrap())
}

fn read_with(
    d: &HomeDoor,
    args: &Value,
    tmux: Option<bool>,
    tz: &crate::common::time::Tz,
) -> Wired {
    let crate::wire::typed::NoArgs {} = taken(args)?;
    wired(page::read_with(d, tmux, tz))
}

fn answer_resolve(d: &HomeDoor, args: &Value) -> Wired {
    wired(page::answer_resolve(
        d,
        &taken(args)?,
        crate::faces::sessions::launch::profiles_face::preview_resolved,
    ))
}

fn answer_impact(d: &HomeDoor, args: &Value) -> Wired {
    wired(page::answer_impact(d, &taken(args)?))
}

fn answer_bases(d: &HomeDoor, args: &Value) -> Wired {
    wired(page::answer_bases(d, &taken(args)?))
}

fn answer_write(d: &HomeDoor, args: &Value) -> Wired {
    wired(page::answer_write(d, &taken(args)?))
}

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tmp(tag: &str, profiles: Option<&str>) -> Tmp {
    let d = test_home::scratch(tag);
    std::fs::create_dir_all(d.join(aliases::links::bin_rel())).unwrap();
    std::fs::write(d.join(aliases::links::bin_rel()).join("ccm"), "").unwrap();
    if let Some(t) = profiles {
        std::fs::write(d.join(relay_route_core::PROFILES_REL), t).unwrap();
    }
    Tmp(d)
}

impl Tmp {
    fn door(&self) -> HomeDoor {
        HomeDoor(self.0.clone())
    }
    fn text(&self) -> String {
        std::fs::read_to_string(self.0.join(relay_route_core::PROFILES_REL)).unwrap()
    }
}

const BOOK: &str = "\
# 我的配置
[cc]
cwd-if = [[\"~\", \"~/projects/notes\"]]

[cct]
from = \"cc\"   # tmux 版
ccm-tmux = true

[teamcct]
from = \"cct\"
account = \"team\"

[workcct]
from = \"cct\"
account = \"work\"

[pcc]
base = true
cwd = \"/srv/p\"
";

/// BOOK 里那一段 cc 的表单，启动器给绝对路径：直路的「等于」那一行照这台 `PATH` 找启动器，给绝对路径判据不随这台装没装 claude 漂移。
fn cc_on_sh() -> Value {
    json!({"name": "cc", "cwdIf": [{"at": "~", "to": "~/projects/notes"}], "launcher": "/bin/sh"})
}

fn read(t: &Tmp) -> Value {
    read_with(&t.door(), &json!({}), Some(true), &Default::default()).expect("profiles-read")
}

fn prof<'a>(r: &'a Value, name: &str) -> &'a Value {
    r["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("{name} 不在清单里"))
}

#[test]
fn read_gives_each_section_its_own_items_with_lines_and_the_shared_labels() {
    let t = tmp("read", Some(BOOK));
    let r = read(&t);
    assert!(r["rev"].is_string());
    let b = prof(&r, "teamcct");
    assert_eq!(b["from"], "cct");
    assert_eq!(b["usable"], true);
    assert!(b["problem"].is_null());
    assert_eq!(b["own"][0]["key"], "account");
    assert_eq!(b["own"][0]["slot"], "account");
    assert_eq!(b["own"][0]["vals"], json!(["team"]));
    assert_eq!(b["own"][0]["line"], 11);
    // 树里那一行的摘要与表单、合并表同一套词：标签「账号」＋ 值。
    let label = copy_text("beProfile.slot.account", &[]);
    assert_eq!(
        b["said"],
        copy_text("beProfile.said.slot", &[("label", &label), ("val", "team")])
    );
    // 表单回填：自己写的那几格有值，没写的继承（null）。
    assert_eq!(
        b["form"]["account"],
        json!({"kind": "account", "name": "team"})
    );
    assert!(b["form"]["tmux"].is_null());
    let p = prof(&r, "pcc");
    assert_eq!(p["form"]["account"], json!({"kind": "base"}));
    assert_eq!(p["form"]["cwd"], "/srv/p");
}

#[test]
fn a_broken_section_and_those_based_on_it_are_unusable_with_the_line_others_stay_usable() {
    let broken = BOOK.replace("account = \"team\"", "tmux-sise = \"200x50\"");
    let t = tmp("broken", Some(&broken));
    let r = read(&t);
    let b = prof(&r, "teamcct");
    assert_eq!(b["usable"], false);
    let said = b["problem"]["message"].as_str().unwrap();
    assert!(said.contains("tmux-sise"), "{said}");
    assert_eq!(b["problem"]["line"], 11);
    // 终端里敲 teamcct 得到的是同一句（ccm 也走 resolve）。
    let book = profile::parse_book(&broken);
    let ccm_said = profile::resolve(&book, "teamcct", &[]).unwrap_err();
    assert_eq!(said, ccm_said);
    assert_eq!(prof(&r, "workcct")["usable"], true);
    assert!(r["fileProblem"].is_null());
}

#[test]
fn a_toml_syntax_error_is_one_file_problem_with_its_line_and_no_sections() {
    let t = tmp("syntax", Some("[cc]\ncwd = \"/x\"\n[cct\nfrom = \"cc\"\n"));
    let r = read(&t);
    assert_eq!(r["profiles"], json!([]));
    assert_eq!(r["fileProblem"]["line"], 3);
    assert!(r["fileProblem"]["message"].is_string());
    // 解析器原话进复制详情（原话那一项），句子里没有。
    let detail = r["fileProblem"]["detail"]
        .as_str()
        .expect("有原话 ⇒ 有详情");
    assert!(detail.contains("profiles-read"), "{detail}");
    assert!(
        !r["fileProblem"]["message"]
            .as_str()
            .unwrap()
            .contains("expected"),
        "{r}"
    );
}

#[test]
fn with_no_file_read_lists_the_builtin_ones_and_writes_nothing() {
    let t = tmp("empty", None);
    let r = read(&t);
    assert!(r["rev"].is_null(), "配置文件不在");
    assert!(r["rev"].is_null());
    let names: Vec<&str> = r["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["cc", "cct", "cch"]);
    assert_eq!(prof(&r, "cct")["from"], "cc");
    assert!(prof(&r, "cct")["drop"].is_null(), "内置的不给删");
    assert_eq!(
        prof(&r, "cct")["badge"],
        copy_text("beSessionCommands.scope.builtin", &[])
    );
    assert!(!t.0.join(relay_route_core::PROFILES_REL).exists());
}
#[test]
fn a_name_that_clashes_with_a_program_on_path_is_a_function_and_says_why() {
    let t = tmp("kind", Some(BOOK));
    let r = read(&t);
    for p in r["profiles"].as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        let fun = aliases::wants_function(name, Shell::Posix);
        assert_eq!(p["kind"], if fun { "function" } else { "link" }, "{name}");
        assert_eq!(p["functionWhy"].is_string(), fun, "{name}");
    }
}

fn row<'a>(r: &'a Value, key: &str, from: &str) -> &'a Value {
    r["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["key"] == key && x["from"] == from)
        .unwrap_or_else(|| panic!("没有 {key} 来自 {from} 的那一行：{}", r["rows"]))
}

#[test]
fn resolve_lists_every_item_with_label_origin_and_the_overridden_ones_struck() {
    let book = BOOK.replace(
        "[teamcct]\nfrom = \"cct\"\n",
        "[teamcct]\nfrom = \"cct\"\nccm-tmux = \"work\"\n",
    );
    let t = tmp("resolve", Some(&book));
    let r = answer_resolve(&t.door(), &json!({"name": "teamcct"})).unwrap();
    assert_eq!(r["chain"], json!(["cc", "cct", "teamcct"]));
    assert!(row(&r, "cwd-if", "cc")["overriddenBy"].is_null());
    assert_eq!(row(&r, "ccm-tmux", "cct")["overriddenBy"], "teamcct");
    assert!(row(&r, "ccm-tmux", "teamcct")["overriddenBy"].is_null());
    let acct = row(&r, "account", "teamcct");
    assert_eq!(acct["label"], copy_text("beProfile.slot.account", &[]));
    assert_eq!(acct["vals"], json!(["team"]));
    // 「来自哪一段」那一句也是这台写好的（新建框单个页那几格照摆）。
    assert_eq!(
        acct["fromSaid"],
        copy_text("beProfile.merge.from", &[("from", "teamcct")])
    );
    // 「等于」那一行是这台后端算的（同 `ccm @teamcct -- --ccm-print`）：这台没有 team 号 ⇒ 不给行、给 ccm 那一句。
    assert!(r["line"].is_null());
    assert!(r["lineError"].as_str().unwrap().contains("'team'"), "{r}");
    let p = answer_resolve(&t.door(), &json!({"name": "pcc", "edit": {"name": "pcc", "account": {"kind": "base"}, "cwd": "/srv/p", "launcher": "/bin/sh"}})).unwrap();
    let line = p["line"].as_str().unwrap_or_else(|| panic!("{p}"));
    assert!(line.contains("/srv/p"), "{line}");
}

#[test]
fn resolve_takes_the_directory_you_pretend_to_type_in() {
    let t = tmp("at", Some(BOOK));
    let home = answer_resolve(
        &t.door(),
        &json!({"name": "cc", "at": "~", "edit": cc_on_sh()}),
    )
    .unwrap();
    let elsewhere = answer_resolve(
        &t.door(),
        &json!({"name": "cc", "at": "/tmp", "edit": cc_on_sh()}),
    )
    .unwrap();
    let (a, b) = (
        home["line"].as_str().unwrap(),
        elsewhere["line"].as_str().unwrap(),
    );
    assert!(a.contains("notes"), "{a}");
    assert!(!b.contains("notes"), "{b}");
}

#[test]
fn resolve_with_an_unsaved_form_answers_for_the_form_and_writes_nothing() {
    let t = tmp("edit", Some(BOOK));
    let before = t.text();
    let r = answer_resolve(
        &t.door(),
        &json!({"name": "bcct2", "at": "/tmp", "edit": {"name": "bcct2", "from": "cct", "account": {"kind": "base"}, "cwd": "/srv/q"}}),
    )
    .unwrap();
    assert_eq!(r["chain"], json!(["cc", "cct", "bcct2"]));
    assert_eq!(
        row(&r, "base", "bcct2")["said"],
        copy_text("beProfile.val.base", &[])
    );
    let line = r["line"].as_str().unwrap_or_else(|| panic!("{r}"));
    assert!(line.contains("/srv/q"), "{line}");
    assert_eq!(t.text(), before);
}

#[test]
fn impact_names_only_the_children_whose_merged_result_changes_with_before_and_after() {
    let t = tmp("impact", Some(BOOK));
    let r = answer_impact(
        &t.door(),
        &json!({"changes": [{"op": "set", "was": "cct", "form": {"name": "cct", "from": "cc", "tmux": {"mode": "fixed", "name": "work"}}}]}),
    )
    .unwrap();
    let names: Vec<&str> = r["affected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["teamcct", "workcct"]);
    let c = &r["affected"][0]["changes"][0];
    assert_eq!(c["slot"], "tmux");
    assert_eq!(c["before"], copy_text("beProfile.val.tmuxAuto", &[]));
    assert_eq!(
        c["after"],
        copy_text("beProfile.val.tmuxNamed", &[("name", "work")])
    );
}

#[test]
fn bases_lists_only_what_cannot_loop_and_greys_itself() {
    let t = tmp("bases", Some(BOOK));
    let r = answer_bases(&t.door(), &json!({"name": "cct"})).unwrap();
    let pick: Vec<(&str, bool)> = r["bases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["name"].as_str().unwrap(),
                b["selectable"].as_bool().unwrap(),
            )
        })
        .collect();
    // teamcct / workcct 基于 cct ⇒ 选了就成圈，不列；cct 自己灰着。
    // 内置的 cch 基于 cc、不成圈，照列。
    assert_eq!(
        pick,
        [("cc", true), ("cct", false), ("cch", true), ("pcc", true)]
    );
}

fn write(t: &Tmp, changes: Value) -> Result<Value, crate::common::said::Said> {
    let rev = read(t)["rev"].clone();
    answer_write(&t.door(), &json!({"changes": changes, "ifRev": rev}))
}

#[test]
fn write_set_changes_only_that_section_and_keeps_hand_comments() {
    let t = tmp("set", Some(BOOK));
    write(
        &t,
        json!([{"op": "set", "was": "teamcct", "form": {"name": "teamcct", "from": "cct", "account": {"kind": "account", "name": "q"}}}]),
    )
    .unwrap();
    let now = t.text();
    assert!(
        guard_core::pin_line(&now, "# 我的配置").is_ok()
            && guard_core::contains_word(&now, "# tmux 版"),
        "{now}"
    );
    assert_eq!(now, BOOK.replace("account = \"team\"", "account = \"q\""));
}

#[test]
fn write_rename_moves_the_section_in_place_and_children_follow() {
    let t = tmp("rename", Some(BOOK));
    write(
        &t,
        json!([{"op": "set", "was": "cct", "form": {"name": "tt", "from": "cc", "tmux": {"mode": "auto"}}}]),
    )
    .unwrap();
    let now = t.text();
    let book = profile::parse_book(&now);
    let order: Vec<&str> = book.profiles.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(order, ["cc", "tt", "teamcct", "workcct", "pcc"]);
    assert_eq!(book.find("teamcct").unwrap().from.as_deref(), Some("tt"));
    assert!(guard_core::contains_word(&now, "# tmux 版"), "{now}");
}

/// 盖着内置的那一段（`cct`）删了回到内置、不问 ⇒ 这一条用一段只属于用户的基段（`mt`）。
fn own_base() -> String {
    BOOK.replace("[cct]", "[mt]")
        .replace("from = \"cct\"", "from = \"mt\"")
}

#[test]
fn removing_a_base_needs_a_choice_and_each_choice_does_what_it_says() {
    let t = tmp("remove", Some(own_base().as_str()));
    // 删它要先处置的那几段（基于它的）由后端算好随读回给出。
    assert_eq!(
        prof(&read(&t), "mt")["drop"]["kids"],
        json!(["teamcct", "workcct"])
    );
    let e = write(&t, json!([{"op": "remove", "name": "mt"}])).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("refused"));
    assert_eq!(t.text(), own_base());

    write(
        &t,
        json!([{"op": "remove", "name": "mt", "children": "reparent"}]),
    )
    .unwrap();
    let on_disk = t.text();
    let b = profile::parse_book(&on_disk);
    assert!(b.find("mt").is_none());
    assert_eq!(b.find("teamcct").unwrap().from.as_deref(), Some("cc"));

    let t = tmp("cascade", Some(own_base().as_str()));
    write(
        &t,
        json!([{"op": "remove", "name": "mt", "children": "cascade"}]),
    )
    .unwrap();
    let names: Vec<String> = profile::parse_book(&t.text())
        .profiles
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["cc", "pcc"]);
}

#[test]
fn a_stale_rev_writes_nothing() {
    let t = tmp("stale", Some(BOOK));
    let r = answer_write(
        &t.door(),
        &json!({"changes": [{"op": "remove", "name": "pcc"}], "ifRev": "0-0000000000000000"}),
    );
    assert_eq!(r.unwrap_err().code.as_deref(), Some("stale"));
    assert_eq!(t.text(), BOOK);
}

/// 「上次 cc-monitor 写过之后有人改过」只后端判：写的那一下记下写出去的样子，读的时候比对。
#[test]
fn edited_at_says_the_file_changed_after_cc_monitor_last_wrote_it() {
    let t = tmp("edited", Some(BOOK));
    let r = read(&t);
    assert!(r["editedAt"].is_null(), "cc-monitor 没写过 ⇒ 不说：{r}");
    assert!(r.get("modified").is_none(), "修改时间不再出线：{r}");
    let w = write(&t, json!([{"op": "remove", "name": "pcc"}])).unwrap();
    assert!(w.get("modified").is_none(), "{w}");
    assert!(read(&t)["editedAt"].is_null(), "刚写过 ⇒ 不说");
    let note: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(t.0.join(relay_route_core::PROFILES_WRITTEN_REL)).unwrap(),
    )
    .unwrap();
    assert_eq!(
        note.as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["rev".to_string()]),
        "盘上那张小记录只记写出去的那一版：{note}"
    );
    std::fs::write(
        t.0.join(relay_route_core::PROFILES_REL),
        format!("{}# 手加的一行\n", t.text()),
    )
    .unwrap();
    let at = read(&t)["editedAt"].clone();
    assert!(
        at.as_str().is_some_and(|s| s.contains(':')),
        "手改过 ⇒ 给好显示的时刻：{at}"
    );
    write(&t, json!([{"op": "remove", "name": "workcct"}])).unwrap();
    assert!(read(&t)["editedAt"].is_null(), "再经这里存一次 ⇒ 不说");
}

#[test]
fn a_write_may_fix_the_broken_section_but_may_not_break_another() {
    let broken = BOOK.replace("account = \"team\"", "tmux-sise = \"200x50\"");
    let t = tmp("fix", Some(&broken));
    // 别的段照样能改（teamcct 坏着不挡）。
    write(
        &t,
        json!([{"op": "set", "was": "pcc", "form": {"name": "pcc", "cwd": "/srv/q"}}]),
    )
    .unwrap();
    // 改坏的那一段：按条目改会覆盖那一项 ⇒ 存了就修好。
    write(
        &t,
        json!([{"op": "set", "was": "teamcct", "form": {"name": "teamcct", "from": "cct", "account": {"kind": "account", "name": "team"}}}]),
    )
    .unwrap();
    assert!(
        read(&t)["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["usable"] == true),
        "{}",
        t.text()
    );
    // 改出新的坏处（基于一个不存在的）⇒ 拒、一个字节不写。
    let before = t.text();
    let e = write(
        &t,
        json!([{"op": "set", "was": "pcc", "form": {"name": "pcc", "from": "nope"}}]),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("refused"));
    assert_eq!(t.text(), before);
}

/// 改一段内置的 ⇒ 用户文件里多一段同名的盖过它；删那一段 ⇒ 回到内置；内置那一段本身删不了、改不了名。
#[test]
fn editing_a_builtin_writes_an_overriding_section_and_removing_it_restores_the_builtin() {
    let t = tmp("builtin-edit", None);
    let mut form = prof(&read(&t), "cc")["form"].clone();
    form["cwd"] = json!("/w");
    write(&t, json!([{"op": "set", "was": "cc", "form": form}])).unwrap();
    assert_eq!(names_in(&t.text()), ["cc"]);
    let r = read(&t);
    // 盖着内置的：「删」那一格写「还原成内置」、不带要先处置的（基于它的内置那几条照旧基于回到内置的那一条）。
    assert_eq!(
        prof(&r, "cc")["drop"],
        json!({"label": copy_text("beProfile.drop.restore", &[]), "kids": [], "restores": true})
    );
    assert!(prof(&r, "cct")["drop"].is_null());
    // 盖着内置的那一段删掉：基于它的内置那几条照旧基于回到内置的那一条，不问怎么处置。
    write(&t, json!([{"op": "remove", "name": "cc"}])).unwrap();
    assert!(names_in(&t.text()).is_empty());
    assert!(
        prof(&read(&t), "cc")["drop"].is_null(),
        "删掉盖着的那段后 cc 回到内置"
    );
    let before = t.text();
    let e = write(&t, json!([{"op": "remove", "name": "cch"}])).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("refused"));
    let mut form = prof(&read(&t), "cch")["form"].clone();
    form["name"] = json!("hh");
    let e = write(&t, json!([{"op": "set", "was": "cch", "form": form}])).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("refused"));
    assert_eq!(t.text(), before);
}

fn names_in(text: &str) -> Vec<String> {
    profile::parse_book(text)
        .profiles
        .into_iter()
        .map(|p| p.name)
        .collect()
}
/// 表单那几格的名字由这里写好交出去（界面不另存一份标签表）：按表单从上到下的顺序，每格 `id` ＋ 文案表里那一句。
#[test]
fn read_carries_the_form_slot_labels_in_form_order() {
    let want: Vec<Value> = [
        "account", "tmux", "cwdIf", "cwd", "agent", "args", "launcher", "tmuxSize", "detach",
        "tab", "tabGroup", "say",
    ]
    .iter()
    .map(|id| json!({"id": id, "label": copy_text(&format!("beProfile.slot.{id}"), &[])}))
    .collect();
    let t = tmp("slots", Some(BOOK));
    assert_eq!(read(&t)["slots"], json!(want));
    // 没有配置文件（空态）时也带着：表单照样要标签。
    let empty = tmp("slots-none", None);
    assert_eq!(read(&empty)["slots"], json!(want));
}

#[test]
fn the_form_slots_cover_exactly_the_profile_keys() {
    let mut keys: Vec<String> = SLOTS
        .iter()
        .flat_map(|s| {
            if s.flags.is_empty() {
                vec![profile::ARGS_KEY.to_string()]
            } else {
                s.flags
                    .iter()
                    .map(|f| f.trim_start_matches('-').to_string())
                    .collect()
            }
        })
        .collect();
    keys.sort();
    let mut want: Vec<String> = profile::PROFILE_FLAGS
        .iter()
        .map(|f| profile::key_of(f).to_string())
        .chain([profile::ARGS_KEY.to_string()])
        .collect();
    want.sort();
    assert_eq!(keys, want);
}

#[test]
fn every_form_round_trips_through_the_file() {
    let t = tmp("roundtrip", Some(BOOK));
    let r = read(&t);
    for p in r["profiles"].as_array().unwrap() {
        if !p["badge"].is_null() {
            continue;
        }
        let f: ProfileForm = serde_json::from_value(p["form"].clone()).unwrap();
        let e = edit_of_form(&f).unwrap();
        let back = profile::parse_book(BOOK);
        let p = back.find(&f.name).unwrap();
        let orig = profile::ProfileEdit {
            name: p.name.clone(),
            from: p.from.clone(),
            agent: p.agent.clone(),
            ccm: p.ccm_words(),
        };
        assert_eq!(e, orig, "{}", f.name);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 跨语言金样（界面 `src/frontend/ui/features/sessions/launch/profiles-reads.ts` 的解码器读同一份）＋ 码集合 == 登记表
// ═══════════════════════════════════════════════════════════════════════════

fn profiles_golden() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../__fixtures__/profiles.golden.json"
    ))
    .unwrap()
}

/// 机器上会变的几格换成占位：家目录 · 「等于」那一行与它的短形（它跟这台的 tmux 会话、账号库、cc-bus 脚本走）。
fn normalized(v: &Value, home: &str) -> Value {
    let mut v: Value = serde_json::from_str(&v.to_string().replace(home, "<HOME>")).unwrap();
    if v.get("line").is_some_and(Value::is_string) {
        v["line"] = json!("<LINE>");
    }
    if v.get("lineShort").is_some_and(Value::is_string) {
        v["lineShort"] = json!("<LINE_SHORT>");
    }
    v
}

/// 五口的成品（夹具：两个号的账号库 · 一份有一段写错的配置文件）== 金样；五口的码集合 == 登记表。
#[test]
fn the_profiles_wire_matches_the_cross_language_golden() {
    let g = profiles_golden();
    let t = tmp("golden", Some(g["book"].as_str().unwrap()));
    let home = t.0.display().to_string();
    let accts = t.0.join(".cc-monitor/accounts");
    std::fs::create_dir_all(&accts).unwrap();
    std::fs::write(
        accts.join("accounts.json"),
        g["manifest"].to_string().replace("<HOME>", &home),
    )
    .unwrap();
    let read = read_with(&t.door(), &json!({}), Some(true), &Default::default()).unwrap();
    let resolve = answer_resolve(&t.door(), &json!({"name": "teamcct", "at": "/tmp"})).unwrap();
    let impact = answer_impact(&t.door(), &g["impactArgs"]).unwrap();
    let bases = answer_bases(&t.door(), &json!({"name": "mycct"})).unwrap();
    let write = answer_write(
        &t.door(),
        &json!({"changes": g["impactArgs"]["changes"], "ifRev": read["rev"]}),
    )
    .unwrap();
    // 现打的那份 ＝ 金样里的夹具原样 ＋ 五口现算的回包 ＋ 登记表里五口的码集合。
    let mut fresh = g.clone();
    for (k, v) in [
        ("readReply", &read),
        ("resolveReply", &resolve),
        ("impactReply", &impact),
        ("basesReply", &bases),
        ("writeReply", &write),
    ] {
        fresh[k] = normalized(v, &home);
    }
    fresh["codes"] = json!(crate::stream::inbound::registry::commands_in(
        crate::stream::inbound::registry::FEATURES
    )
    .filter(|s| s.name.starts_with("profiles-"))
    .map(|s| (s.name.to_string(), s.codes.to_vec()))
    .collect::<std::collections::BTreeMap<_, _>>());
    crate::golden::assert_golden(
        "tests/__fixtures__/profiles.golden.json",
        &format!("{}\n", serde_json::to_string_pretty(&fresh).unwrap()),
        "五口的回包或码集合与金样不一样（界面的解码器读同一份）",
    );
}

/// 读回口的夹具家：照金样的配置文件与账号清单（这台有具名号）；`default` ＝ 把哪个号标成默认（`None` ⇒ 照金样）。
fn read_with_accounts(tag: &str, default: Option<&str>) -> Value {
    let g = profiles_golden();
    let mut manifest = g["manifest"].clone();
    if let Some(d) = default {
        for a in manifest["accounts"].as_array_mut().unwrap() {
            a["isDefault"] = json!(a["name"] == d);
        }
    }
    let t = tmp(tag, Some(g["book"].as_str().unwrap()));
    let home = t.0.display().to_string();
    let accts = t.0.join(".cc-monitor/accounts");
    std::fs::create_dir_all(&accts).unwrap();
    std::fs::write(
        accts.join("accounts.json"),
        manifest.to_string().replace("<HOME>", &home),
    )
    .unwrap();
    read_with(&t.door(), &json!({}), Some(true), &Default::default()).unwrap()
}

/// 每段不带「账号那一形」：两端都不读它（账号页的命令名照 `accounts-list` 每号的 `commands`），5.2.0 起不上线。
#[test]
fn profiles_carry_no_account_shape() {
    let read = read_with_accounts("shape", None);
    let profiles = read["profiles"].as_array().unwrap();
    assert!(!profiles.is_empty(), "夹具里有段");
    for p in profiles {
        assert!(
            p.get("accountShape").is_none(),
            "{} 还带着账号那一形",
            p["name"]
        );
    }
}

/// 这台有号 ⇒ 起始表单的账号那一格是号表里的第一个号：不是「不选号」，也不是默认号（夹具把第二个号标成默认）。
#[test]
fn the_start_form_picks_the_first_account_when_there_are_some() {
    let read = read_with_accounts("start-acct", Some("team"));
    assert_eq!(
        read["accounts"],
        json!(["work", "team"]),
        "号表照账号库的顺序"
    );
    assert_eq!(
        read["start"]["account"],
        json!({"kind": "account", "name": "work"})
    );
}

/// 别名表单 tmux 那一格旁的提示要的事实：这台有没有 tmux（与「文件与数据」· 起新会话框同一个判法），原样带着、不在这里猜。
#[test]
fn the_read_carries_whether_this_machine_has_tmux() {
    let t = tmp("tmux-fact", None);
    for v in [Some(true), Some(false), None] {
        assert_eq!(
            read_with(&t.door(), &json!({}), v, &Default::default()).unwrap()["tmux"],
            json!(v)
        );
    }
}

/// 「在哪起」那几句（托管终端照自动取名那一形铸名）：撞名那半句照 `ccm_line::tmux_steps_aside` 选（起会话取名真照它走，`plan_tests` 那条按真取到的名字对拍）。
#[test]
fn the_tmux_naming_sentences_follow_the_one_step_aside_rule() {
    use crate::ccm_line::{tmux_steps_aside, TmuxNaming};
    let t = tmp("tmux-naming", None);
    let read = read_with(&t.door(), &json!({}), Some(true), &Default::default()).unwrap();
    let step = copy_text("beProfile.tmuxNaming.stepAside", &[]);
    let keep = copy_text("beProfile.tmuxNaming.keep", &[]);
    let rows = read["tmuxNaming"].as_array().expect("tmuxNaming 该是一列");
    let modes: Vec<&str> = rows.iter().map(|r| r["mode"].as_str().unwrap()).collect();
    assert_eq!(modes, ["auto", "fixed", "base", "hosted"]);
    for (row, n) in rows.iter().zip([
        TmuxNaming::Auto,
        TmuxNaming::Fixed,
        TmuxNaming::Base,
        TmuxNaming::Auto,
    ]) {
        let text = row["text"].as_str().unwrap();
        let (want, not) = if tmux_steps_aside(n) {
            (&step, &keep)
        } else {
            (&keep, &step)
        };
        assert!(
            text.contains(want.as_str()) && !text.contains(not.as_str()),
            "{n:?}：{text}"
        );
    }
}

/// ★ 一批改动按顺序在同一份正在改的配置上判：后一条看得见前一条（新增 `cc` ＋ 新增基于它的 `cct` ＋ 把现有一段改成基于 `cct`，一次写成）；
/// `profiles-impact` 同一批照样算得出来。
#[test]
fn a_batch_sees_its_own_earlier_changes() {
    let t = tmp(
        "batch",
        Some("[pcc]\nbase = true\n\n[side]\naccount = \"work\"\n"),
    );
    let batch = json!([
        {"op": "set", "was": null, "form": {"name": "cc"}},
        {"op": "set", "was": null, "form": {"name": "cct", "from": "cc", "tmux": {"mode": "auto"}}},
        {"op": "set", "was": "side", "form": {"name": "side", "from": "cct", "account": {"kind": "account", "name": "work"}}},
    ]);
    answer_impact(&t.door(), &json!({"changes": batch.clone()}))
        .expect("profiles-impact 拒了引用本批新增段的那一批");
    write(&t, batch).expect("profiles-write 拒了引用本批新增段的那一批");
    let on_disk = t.text();
    let book = profile::parse_book(&on_disk);
    let from = |n: &str| {
        book.find(n)
            .unwrap_or_else(|| panic!("{n} 没写进去"))
            .from
            .clone()
    };
    assert_eq!(from("cc"), None);
    assert_eq!(from("cct").as_deref(), Some("cc"));
    assert_eq!(from("side").as_deref(), Some("cct"));
}

/// 「敲 xx 等于」那一格的短形由核心写（`lineShort`：tmux 那一形只写建哪个会话 ＋ 里面跑的是 ccm（交给 agent 的参数照写，ccm 自己的参数省成「…」），直路只写进哪个目录 ＋ 跑什么；
/// 家目录写成 `~`、不加引号）；整条脚本照旧在 `line`（界面放进［复制］）。
#[test]
fn resolve_writes_a_short_form_beside_the_whole_script() {
    let t = tmp("short", Some(BOOK));
    let cct = answer_resolve(&t.door(), &json!({"name": "cct", "at": "/tmp"})).unwrap();
    let short = cct["lineShort"].as_str().unwrap_or_else(|| panic!("{cct}"));
    assert_eq!(
        short,
        "tmux -u new-session -d -s tmp-cc … ccm -- …",
        "tmux 那一形：ccm 自己的那几个参数（--cwd · --ccm-agent · --account · --launcher …）省成「…」"
    );
    assert!(
        cct["line"].as_str().unwrap().contains("send-keys"),
        "整条还在 line：{cct}"
    );
    let cc = answer_resolve(
        &t.door(),
        &json!({"name": "cc", "at": "~", "edit": cc_on_sh()}),
    )
    .unwrap();
    // 没说进哪种终端：直路那一形（进哪个目录 ＋ 跑什么；跑的那个文件照这台 `PATH` 找，只看前半）。
    let short = cc["lineShort"].as_str().unwrap_or_else(|| panic!("{cc}"));
    assert!(short.starts_with("cd ~/projects/notes && "), "{cc}");
    // 托管那一形：建哪个托管终端 ＋ 里面跑的是 ccm。
    let edit = json!({"name": "cch", "from": "cc", "tmux": {"mode": "hosted", "name": ""}});
    let cch = answer_resolve(&t.door(), &json!({"name": "cch", "at": "~", "edit": edit})).unwrap();
    assert_eq!(
        cch["lineShort"], "ccm -- --host-run notes-cc … ccm -- …",
        "{cch}"
    );
    // 算不出 ⇒ 两格都没有。
    let team = answer_resolve(&t.door(), &json!({"name": "teamcct"})).unwrap();
    assert!(
        team["line"].is_null() && team["lineShort"].is_null(),
        "{team}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// 线上字节：界面读的那几形（金样那五份之外），换成 typed 之前用旧代码跑出来钉的字面量
// ═══════════════════════════════════════════════════════════════════════════

/// 帧面那一跳的写法：先成 `Value`、再成串（键按字典序，同 `spec::wire`），家目录换成占位。
fn wire_in(v: &Value, t: &Tmp) -> String {
    serde_json::to_string(v)
        .unwrap()
        .replace(&t.0.display().to_string(), "<HOME>")
}

/// 「写成链接还是终端函数」跟这台 PATH 上有没有同名程序走（金样那一份用不撞名的名字钉）：这几格换成占位。
fn without_path_facts(mut v: Value) -> Value {
    for list in ["profiles"] {
        for p in v[list].as_array_mut().unwrap() {
            for k in ["kind", "functionWhy", "functionLine"] {
                p[k] = json!("<PATH-FACT>");
            }
        }
    }
    v
}

/// 金样那五份之外界面读的几形：没有配置文件（只有内置那几段）· TOML 写坏 ＋ 迁移说明 · 合不下来 · 按未存表单合 ·
/// 改动让别的段合不下来 · 「基于」下拉里的新名字 · 只「知道了」· 盘上被别处改过（`stale`，界面按码认）。
#[test]
fn the_profiles_replies_the_ui_reads_keep_their_wire_bytes() {
    let t = tmp("pin-builtin", None);
    assert_eq!(
        wire_in(&without_path_facts(read(&t)), &t),
        r#"{"accounts":[],"binDir":"<HOME>/.cc-monitor/bin","editedAt":null,"fileProblem":null,"path":"<HOME>/.cc-monitor/profiles.toml","pathShown":"~/.cc-monitor/profiles.toml","profiles":[{"agent":[],"badge":"内置","drop":null,"form":{"account":null,"agent":null,"args":null,"cwd":null,"cwdIf":null,"detach":false,"from":null,"launcher":null,"name":"cc","say":null,"tab":null,"tabGroup":null,"tmux":null,"tmuxSize":null},"from":null,"functionLine":"<PATH-FACT>","functionWhy":"<PATH-FACT>","kind":"<PATH-FACT>","name":"cc","own":[],"problem":null,"said":"当前终端","start":"'<HOME>/.cc-monitor/bin/ccm' @cc","usable":true},{"agent":[],"badge":"内置","drop":null,"form":{"account":null,"agent":null,"args":null,"cwd":null,"cwdIf":null,"detach":false,"from":"cc","launcher":null,"name":"cct","say":null,"tab":null,"tabGroup":null,"tmux":{"mode":"auto","name":""},"tmuxSize":null},"from":"cc","functionLine":"<PATH-FACT>","functionWhy":"<PATH-FACT>","kind":"<PATH-FACT>","name":"cct","own":[{"key":"ccm-tmux","line":0,"slot":"tmux","vals":[]}],"problem":null,"said":"+ tmux · 自动取名","start":"'<HOME>/.cc-monitor/bin/ccm' @cct","usable":true},{"agent":[],"badge":"内置","drop":null,"form":{"account":null,"agent":null,"args":null,"cwd":null,"cwdIf":null,"detach":false,"from":"cc","launcher":null,"name":"cch","say":null,"tab":null,"tabGroup":null,"tmux":{"mode":"hosted","name":""},"tmuxSize":null},"from":"cc","functionLine":"<PATH-FACT>","functionWhy":"<PATH-FACT>","kind":"<PATH-FACT>","name":"cch","own":[{"key":"hosted","line":0,"slot":"tmux","vals":[]}],"problem":null,"said":"+ 托管终端","start":"'<HOME>/.cc-monitor/bin/ccm' @cch","usable":true}],"rev":null,"sets":[],"slots":[{"id":"account","label":"账号"},{"id":"tmux","label":"在哪启动"},{"id":"cwdIf","label":"按目录"},{"id":"cwd","label":"其余进哪"},{"id":"agent","label":"agent"},{"id":"args","label":"传给 agent"},{"id":"launcher","label":"启动器"},{"id":"tmuxSize","label":"tmux 尺寸"},{"id":"detach","label":"启动后不附加"},{"id":"tab","label":"标签页"},{"id":"tabGroup","label":"标签页分组"},{"id":"say","label":"第一句话"}],"start":{"account":{"kind":"base"},"agent":"","args":"","cwd":"","cwdIf":[{"at":"","to":""}],"detach":true,"from":null,"launcher":"","name":"","say":"","tab":"hide","tabGroup":"","tmux":{"mode":"auto","name":""},"tmuxSize":""},"tmux":true,"tmuxNaming":[{"mode":"auto","text":"名字取自工作目录（目录名-cc） · 被占用依次试 -2 -3…\n在会话窗格中运行则就地启动"},{"mode":"fixed","text":"用填的名字 · 被占用则报错退出 · 不重命名"},{"mode":"base","text":"先用填的名字 · 被占用依次试 -2 -3…"},{"mode":"hosted","text":"名字取自工作目录（目录名-cc） · 被占用依次试 -2 -3…\n在 cc-monitor 托管的终端中启动 · cch ls 列出 · cch attach <名> 重新附加"}]}"#
    );

    let t = tmp(
        "pin-syntax",
        Some("[cc]\ncwd = \"/x\"\n[cct\nfrom = \"cc\"\n"),
    );
    let mut r = read(&t);
    assert!(r["fileProblem"]["detail"]
        .as_str()
        .unwrap()
        .contains("profiles-read"));
    r["fileProblem"]["detail"] = json!("<DETAIL>");
    assert_eq!(
        wire_in(&r, &t),
        r#"{"accounts":[],"binDir":"<HOME>/.cc-monitor/bin","editedAt":null,"fileProblem":{"detail":"<DETAIL>","line":3,"message":"配置文件格式错误"},"path":"<HOME>/.cc-monitor/profiles.toml","pathShown":"~/.cc-monitor/profiles.toml","profiles":[],"rev":"33-2c4c3ef6bd89afa9","sets":[],"slots":[{"id":"account","label":"账号"},{"id":"tmux","label":"在哪启动"},{"id":"cwdIf","label":"按目录"},{"id":"cwd","label":"其余进哪"},{"id":"agent","label":"agent"},{"id":"args","label":"传给 agent"},{"id":"launcher","label":"启动器"},{"id":"tmuxSize","label":"tmux 尺寸"},{"id":"detach","label":"启动后不附加"},{"id":"tab","label":"标签页"},{"id":"tabGroup","label":"标签页分组"},{"id":"say","label":"第一句话"}],"start":{"account":{"kind":"base"},"agent":"","args":"","cwd":"","cwdIf":[{"at":"","to":""}],"detach":true,"from":null,"launcher":"","name":"","say":"","tab":"hide","tabGroup":"","tmux":{"mode":"auto","name":""},"tmuxSize":""},"tmux":true,"tmuxNaming":[{"mode":"auto","text":"名字取自工作目录（目录名-cc） · 被占用依次试 -2 -3…\n在会话窗格中运行则就地启动"},{"mode":"fixed","text":"用填的名字 · 被占用则报错退出 · 不重命名"},{"mode":"base","text":"先用填的名字 · 被占用依次试 -2 -3…"},{"mode":"hosted","text":"名字取自工作目录（目录名-cc） · 被占用依次试 -2 -3…\n在 cc-monitor 托管的终端中启动 · cch ls 列出 · cch attach <名> 重新附加"}]}"#
    );

    let lost = BOOK.to_string() + "\n[orphan]\nfrom = \"nope\"\n";
    let t = tmp("pin-lost", Some(&lost));
    assert_eq!(
        wire_in(
            &answer_resolve(&t.door(), &json!({"name": "orphan"})).unwrap(),
            &t
        ),
        r#"{"chain":[],"inherit":[{"said":"继承：未填","slot":"account"},{"said":"继承：未填","slot":"tmux"},{"said":"继承：未填","slot":"cwdIf"},{"said":"继承：未填","slot":"cwd"},{"said":"继承：未填","slot":"agent"},{"said":"继承：未填","slot":"args"},{"said":"继承：未填","slot":"launcher"},{"said":"继承：未填","slot":"tmuxSize"},{"said":"继承：未填","slot":"detach"},{"said":"继承：未填","slot":"tab"},{"said":"继承：未填","slot":"tabGroup"},{"said":"继承：未填","slot":"say"}],"line":null,"lineError":null,"lineShort":null,"problem":"行 22 · orphan 基于的 nope 不存在","rows":[]}"#
    );

    let t = tmp("pin", Some(BOOK));
    let home = t.0.display().to_string();
    let edit = json!({"name": "cct2", "from": "cc", "tmux": {"mode": "base", "name": "w"}, "detach": true});
    let r = answer_resolve(
        &t.door(),
        &json!({"name": "cct", "at": "/tmp", "edit": edit}),
    )
    .unwrap();
    assert_eq!(
        wire_in(&normalized(&r, &home), &t),
        r#"{"chain":["cc","cct2"],"inherit":[{"said":"继承：未填","slot":"account"},{"said":"继承：未填","slot":"tmux"},{"said":"继承：在 ~ 运行时进入 ~/projects/notes（来自 cc）","slot":"cwdIf"},{"said":"继承：未填","slot":"cwd"},{"said":"继承：未填","slot":"agent"},{"said":"继承：未填","slot":"args"},{"said":"继承：未填","slot":"launcher"},{"said":"继承：未填","slot":"tmuxSize"},{"said":"继承：未填","slot":"detach"},{"said":"继承：未填","slot":"tab"},{"said":"继承：未填","slot":"tabGroup"},{"said":"继承：未填","slot":"say"}],"line":"<LINE>","lineError":null,"lineShort":"<LINE_SHORT>","problem":null,"rows":[{"from":"cc","fromSaid":"来自 cc","key":"cwd-if","label":"按目录","overriddenBy":null,"said":"在 ~ 运行时进入 ~/projects/notes","slot":"cwdIf","vals":["~","~/projects/notes"]},{"from":"cct2","fromSaid":"来自 cct2","key":"tmux-base","label":"在哪启动","overriddenBy":null,"said":"tmux · 以 w 为底取名","slot":"tmux","vals":["w"]},{"from":"cct2","fromSaid":"来自 cct2","key":"detach","label":"启动后不附加","overriddenBy":null,"said":"开","slot":"detach","vals":[]}]}"#
    );

    let r = answer_impact(
        &t.door(),
        &json!({"changes": [{"op": "set", "was": "cc", "form": {"name": "cc", "tmuxSize": "bad size"}}]}),
    )
    .unwrap();
    let broke = "cc 写错 · 当前不可用 · 行 3 · tmux-size · --tmux-size 的值 bad size 无效（<宽>x<高> · 正整数 · 例 220x50）";
    assert_eq!(
        wire_in(&r, &t),
        format!(
            r#"{{"affected":[{{"changes":[],"name":"cct","problem":"{broke}"}},{{"changes":[],"name":"cch","problem":"{broke}"}},{{"changes":[],"name":"teamcct","problem":"{broke}"}},{{"changes":[],"name":"workcct","problem":"{broke}"}}]}}"#
        )
    );

    assert_eq!(
        wire_in(
            &answer_bases(&t.door(), &json!({"name": "fresh"})).unwrap(),
            &t
        ),
        r#"{"bases":[{"from":null,"name":"cc","said":"当前终端 · 在 ~ 运行时进入 ~/projects/notes","selectable":true},{"from":"cc","name":"cct","said":"+ tmux · 自动取名","selectable":true},{"from":"cc","name":"cch","said":"+ 托管终端","selectable":true},{"from":"cct","name":"teamcct","said":"账号 team","selectable":true},{"from":"cct","name":"workcct","said":"账号 work","selectable":true},{"from":null,"name":"pcc","said":"当前终端 · 不用账号 · 进 /srv/p","selectable":true},{"from":null,"name":"fresh","said":"","selectable":false}]}"#
    );

    assert_eq!(
        wire_in(&write(&t, json!([])).unwrap(), &t),
        r#"{"reload":null,"rev":"221-66c4ac7d0a5265d6"}"#
    );

    let e = answer_write(
        &t.door(),
        &json!({"changes": [{"op": "remove", "name": "pcc"}], "ifRev": "0-0"}),
    )
    .unwrap_err();
    assert_eq!(
        (e.code.as_deref(), e.said.replace(&home, "<HOME>")),
        (
            Some("stale"),
            "<HOME>/.cc-monitor/profiles.toml · 已被其他程序修改 · 别名未写入".to_string()
        )
    );
}

/// 每段带「在这台终端里起它」那一行：ccm 的绝对路径（家目录下的落点，按这台的 shell 引好）＋ `@名`；
/// 不靠 `PATH` 里有那个目录。
#[cfg(unix)]
#[test]
fn every_profile_says_the_line_that_starts_it_in_a_terminal_here() {
    let t = tmp("start", Some(BOOK));
    let r = read(&t);
    let ccm = t.0.join(relay_route_core::BACKEND_LANDING_REL);
    let want = format!(
        "{} @cct",
        shell_quote_core::posix_quote(&ccm.to_string_lossy())
    );
    assert_eq!(prof(&r, "cct")["start"], json!(want));
    for p in r["profiles"].as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        assert!(
            p["start"].as_str().unwrap().ends_with(&format!(" @{name}")),
            "{p}"
        );
    }
}

#[test]
fn read_carries_the_sets_with_their_rows_and_problems_and_sets_are_not_sections() {
    let text = format!(
        "{BOOK}\n[set.\"工具链开发\"]\nrow = [\n  {{ cwd = \"~/work/pb\", alias = \"cct\", n = 2 }},\n  {{ cwd = \"~/work/cp\", alias = \"cct\", n = 1, tab-group = \"cp\" }},\n]\n\n[set.\"坏的\"]\nrow = [{{ cwd = \"~/a\", alias = \"cct\", n = 0 }}]\n"
    );
    let t = tmp("sets", Some(&text));
    let r = read(&t);
    assert!(
        r["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["name"] != "set"),
        "set 那一节不是一段别名"
    );
    let sets = r["sets"].as_array().expect("profiles-read 带上组");
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[0]["name"], "工具链开发");
    assert_eq!(
        sets[0]["rows"],
        json!([
            {"cwd": "~/work/pb", "alias": "cct", "n": 2, "tabGroup": null, "line": 23},
            {"cwd": "~/work/cp", "alias": "cct", "n": 1, "tabGroup": "cp", "line": 24},
        ])
    );
    assert_eq!(sets[0]["problems"], json!([]));
    assert_eq!(sets[1]["name"], "坏的");
    assert_eq!(sets[1]["problems"][0]["line"], 28);
    assert!(r["fileProblem"].is_null());
}

#[test]
fn write_saves_renames_and_removes_a_set_and_refuses_a_broken_one() {
    let t = tmp("set-write", Some(BOOK));
    let row = json!({"cwd": "~/work/pb", "alias": "cct", "n": 2, "tabGroup": null});
    write(
        &t,
        json!([{"op": "saveSet", "was": null, "set": {"name": "工具链", "rows": [row]}}]),
    )
    .expect("存一组");
    assert!(
        t.text().starts_with(BOOK),
        "别的段一个字节不动：\n{}",
        t.text()
    );
    assert_eq!(read(&t)["sets"][0]["name"], "工具链");
    assert_eq!(read(&t)["sets"][0]["rows"][0]["n"], 2);

    // 改名：旧名不在、新名在，几行照旧。
    write(
        &t,
        json!([{"op": "saveSet", "was": "工具链", "set": {"name": "开发", "rows": [row]}}]),
    )
    .expect("改名");
    let sets = read(&t)["sets"].clone();
    assert_eq!(sets.as_array().unwrap().len(), 1);
    assert_eq!(sets[0]["name"], "开发");

    // 写坏的一组不写：一个字节不动。
    let before = t.text();
    let bad = json!({"cwd": "~/work/pb", "alias": "cct", "n": 0, "tabGroup": null});
    let e = write(
        &t,
        json!([{"op": "saveSet", "was": "开发", "set": {"name": "开发", "rows": [bad]}}]),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("refused"), "{e:?}");
    assert_eq!(t.text(), before);

    // 新建撞上已有的组名 ⇒ 拒。
    let e = write(
        &t,
        json!([{"op": "saveSet", "was": null, "set": {"name": "开发", "rows": [row]}}]),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("refused"), "{e:?}");

    write(&t, json!([{"op": "removeSet", "name": "开发"}])).expect("删一组");
    assert_eq!(read(&t)["sets"], json!([]));
    assert_eq!(t.text().trim_end(), BOOK.trim_end());
}

// ═══════════════════════════════════════════════════════════════════════════
// 别名的两个词：标签页分组（`tab-group`）· 开口那句（`say`）
// ═══════════════════════════════════════════════════════════════════════════

/// 表单两格写进那一段、读回来原样；键就是 ccm 的词（`tab-group` · `say`）。
#[test]
fn the_tab_group_and_say_slots_round_trip_through_the_file() {
    let t = tmp("say-form", Some(BOOK));
    let form = json!({"name": "look", "from": "cct", "tabGroup": "看图", "say": "读 pb 图，回答关于计划的问题"});
    write(&t, json!([{"op": "set", "was": null, "form": form}])).expect("写一段");
    let text = t.text();
    assert!(
        guard_core::contains_word(&text, "tab-group = \"看图\""),
        "{text}"
    );
    assert!(
        guard_core::contains_word(&text, "say = \"读 pb 图，回答关于计划的问题\""),
        "{text}"
    );
    let r = read(&t);
    let back = &prof(&r, "look")["form"];
    assert_eq!(back["tabGroup"], "看图", "{back}");
    assert_eq!(back["say"], "读 pb 图，回答关于计划的问题", "{back}");
}

/// 开口那句只在这一发落在容器里时交给 agent（tmux · 托管）：「等于」那一行（同 `ccm @名 -- --ccm-print`）带它；
/// 直路（没说进哪种终端的那一发）⇒ 不带；透传里已经有那一家自己的 `--`（这一趟给了第一句）⇒ 那一句盖过别名的。
#[test]
fn an_aliases_say_rides_the_line_only_when_it_lands_in_a_container() {
    let t = tmp("say-line", Some(BOOK));
    let say = "读计划图回答问题";
    let line_of_in = |from: &str, args: Option<&str>, hosted: bool| -> String {
        // 启动器给绝对路径：直路那一发照这台 `PATH` 找启动器（见 `cc_on_sh`）。
        let mut edit = json!({"name": "look", "from": from, "say": say, "launcher": "/bin/sh"});
        if let Some(a) = args {
            edit["args"] = json!(a);
        }
        if hosted {
            edit["tmux"] = json!({"mode": "hosted", "name": ""});
        }
        let r = answer_resolve(
            &t.door(),
            &json!({"name": "look", "at": "/tmp", "edit": edit}),
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        r["line"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_string()
    };
    let line_of = |from: &str, args: Option<&str>| line_of_in(from, args, false);
    let tmux = line_of("cct", None);
    assert!(tmux.contains(say), "tmux 那一路带开口那句：{tmux}");
    let hosted = line_of_in("cc", None, true);
    assert!(hosted.contains(say), "托管那一路带开口那句：{hosted}");
    let here = line_of("cc", None);
    assert!(!here.contains(say), "直路不带开口那句：{here}");
    let own = line_of("cct", Some("-- 这一趟自己的那句"));
    assert!(
        own.contains("这一趟自己的那句") && !own.contains(say),
        "{own}"
    );
}

// ── 表单那几格的成品：点「改」那一格的起始值 · 没写的那一格继承来的那一句 ──

/// `profiles-read` 带一份起始表单：点「改」那一格时那一格从它取（账号那一格：这台有号 ⇒ 第一个号，没有 ⇒ 不选号）。
#[test]
fn read_carries_the_start_value_of_each_form_slot() {
    let t = tmp("start", Some(BOOK));
    let r = read(&t);
    assert_eq!(
        r["start"],
        json!({
            "name": "", "from": null, "account": {"kind": "base"}, "tmux": {"mode": "auto", "name": ""},
            "cwdIf": [{"at": "", "to": ""}], "cwd": "", "agent": "", "args": "", "launcher": "", "tmuxSize": "",
            "detach": true, "tab": "hide", "tabGroup": "", "say": ""
        })
    );
}

/// `profiles-resolve` 每格一句「继承什么、来自哪一段」，按表单的格序带全：没人写的 ⇒ 「未填」；
/// 自己盖掉的那一格照样说上面那一段给的（表单里那一格「回到继承」就是它）。
#[test]
fn resolve_says_what_each_slot_inherits_in_form_order() {
    let book = BOOK.replace(
        "[teamcct]\nfrom = \"cct\"\n",
        "[teamcct]\nfrom = \"cct\"\nccm-tmux = \"work\"\n",
    );
    let t = tmp("inherit", Some(&book));
    let slots: Vec<Value> = read(&t)["slots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].clone())
        .collect();
    let r = answer_resolve(&t.door(), &json!({"name": "teamcct", "edit": {"name": "teamcct", "from": "cct", "account": {"kind": "account", "name": "team"}, "tmux": {"mode": "fixed", "name": "work"}}})).unwrap();
    let inherit = r["inherit"].as_array().unwrap_or_else(|| panic!("{r}"));
    assert_eq!(
        inherit
            .iter()
            .map(|i| i["slot"].clone())
            .collect::<Vec<_>>(),
        slots,
        "没按表单的格序带全"
    );
    let said = |slot: &str| {
        inherit.iter().find(|i| i["slot"] == slot).unwrap()["said"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let from = |key: &str, by: &str| {
        copy_text(
            "profilesPage.form.inherit",
            &[
                ("value", row(&r, key, by)["said"].as_str().unwrap()),
                ("from", by),
            ],
        )
    };
    assert_eq!(said("cwdIf"), from("cwd-if", "cc"));
    assert_eq!(
        said("tmux"),
        from("ccm-tmux", "cct"),
        "自己盖掉的那一格也说上面那一段给的"
    );
    assert_eq!(said("cwd"), copy_text("profilesPage.form.inheritNone", &[]));
}
