//! dump（形状 9，照 pb 0.8.1 的字段表写的合成那一份）⇒ 成品：倒过来的边与文件 · id 对到会话 · 收的值从领域表来 ·
//! 顶层进度与行尾短词照它数 · 待定 · 权力范围带交接说明 · 校验四样 · 「编号 标题」后端拼 · refs 的下标换成 UTF-16。

use super::*;
use crate::plan::fixture::{as_json, dump, dump_broken, who, MAIN, STRANGER, SUB};
use serde_json::json;

/// 成品的线上那一份（判据按键看）。
struct Made {
    doc: Value,
}

fn make(doc: &Value, who: WhoPort) -> Made {
    Made {
        doc: as_json(&super::make(doc, who, "r0".into(), 0)),
    }
}

fn made() -> Made {
    make(&dump("/w"), &who)
}

/// 照字段读：pb 多出来的、我们不认得的字段（顶上 · 仓 · 块 · 格 · 边里）一概放过，成品跟没有它们时一样；形状号更高也一样。
#[test]
fn unknown_fields_and_a_higher_shape_leave_the_product_unchanged() {
    let mut d = dump("/w");
    d["shape"] = json!(12);
    d["brand_new"] = json!({"x": [1, 2]});
    d["repos"][0]["brand_new"] = json!(true);
    d["repos"][0]["scopes"][1]["brand_new"] = json!("?");
    d["repos"][0]["pending_scopes"][0]["brand_new"] = json!(null);
    node_mut(&mut d, "A1")["brand_new"] = json!(3);
    node_mut(&mut d, "A1")["edges"]["brand_new"] = json!([]);
    assert_eq!(make(&d, &who).doc, made().doc);
}

/// 块的名字照那一块自己的标题（形状 9 起 `scopes[].title`）；没有标题 ⇒ 退回根格的标题。
#[test]
fn a_block_is_named_by_its_own_title_then_by_its_root_cell() {
    let name = |m: &Made| m.doc["slices"][0]["blocks"][1]["said"]["name"].clone();
    assert_eq!(name(&made()), "做乙功能");
    let mut d = dump("/w");
    d["repos"][0]["scopes"][1]
        .as_object_mut()
        .unwrap()
        .remove("title");
    assert_eq!(name(&make(&d, &who)), "乙功能");
}

fn cell<'a>(doc: &'a Value, id: &str) -> &'a Value {
    cell_in(doc, 0, id)
}

fn cell_in<'a>(doc: &'a Value, slice: usize, id: &str) -> &'a Value {
    doc["slices"][slice]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("没有 {id}"))
}

fn node_mut<'a>(d: &'a mut Value, id: &str) -> &'a mut Value {
    d["repos"][0]["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["id"] == id)
        .unwrap()
}

/// 整份 dump 里没有 agent_view（点到一格再 `--node` 取）：成品也不带。
#[test]
fn the_product_carries_no_agent_view() {
    assert!(!made().doc.to_string().contains("agent_view"));
}

/// 顶上照形状 9 的键：`current_repo` ⇒ `repo` · `auto_continue` ⇒ `auto`；片从 `repos[]` 来。
#[test]
fn the_top_keys_come_from_shape_seven() {
    let m = made();
    assert_eq!(m.doc["repo"], "alpha");
    assert_eq!(m.doc["auto"], false);
    let mut d = dump("/w");
    d["auto_continue"] = json!(true);
    d["current_repo"] = json!("beta");
    let m2 = make(&d, &who);
    assert_eq!(m2.doc["auto"], true);
    assert_eq!(m2.doc["slices"][0]["current"], false);
    assert_eq!(m2.doc["slices"][1]["current"], true);
    let names: Vec<&str> = m.doc["slices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["alpha", "beta"]);
}

/// 只收 permanent 那一种图：排期的节点不进格、不进倒排、不进 coveredBy，「编号 标题」照样进 `labels`。
#[test]
fn schedule_nodes_are_not_cells_but_keep_their_labels() {
    let m = made();
    let ids: Vec<&str> = m.doc["slices"][0]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(!ids.iter().any(|i| i.starts_with('P')), "{ids:?}");
    assert_eq!(ids.len(), 15);
    assert_eq!(cell(&m.doc, "A1")["pointedBy"]["to"], json!([]));
    assert_eq!(cell(&m.doc, "A2")["coveredBy"], json!(["A4"]));
    assert_eq!(m.doc["slices"][0]["labels"]["P3"], "P3 划出");
}

#[test]
fn edges_pointing_at_a_cell_are_indexed_backwards() {
    let m = made();
    assert_eq!(cell(&m.doc, "A1-1")["pointedBy"]["after"], json!(["A1-2"]));
    assert_eq!(
        cell(&m.doc, "A1-1")["pointedBy"]["with"],
        json!(["A1-3", "A1-4"])
    );
    assert_eq!(cell(&m.doc, "A1-2")["edges"]["after"], json!(["A1-1"]));
}

/// 文件照 `file_check` 给码（present · uncommitted · missing · empty · invalid ⇒ ok · uncommitted · missing · empty · broken）；同一份文件两格声明 ⇒ 各自写出另一格。
#[test]
fn files_carry_their_check_code_and_who_else_declares_them() {
    let m = made();
    assert_eq!(
        cell(&m.doc, "A1-1")["files"][0],
        json!({"path": "src/read.txt", "stateCode": "ok", "checkText": copy_core::copy_text("plan.fileState.ok", &[]), "note": "3 字", "alsoBy": []})
    );
    assert_eq!(cell(&m.doc, "A1-2")["files"][0]["stateCode"], "empty");
    assert_eq!(cell(&m.doc, "A1-3")["files"][0]["stateCode"], "broken");
    // 那一格写的字由后端照码写好（界面照抄，不认码）。
    assert_eq!(
        cell(&m.doc, "A1-3")["files"][0]["checkText"],
        copy_core::copy_text("plan.fileState.broken", &[])
    );
    assert_eq!(cell(&m.doc, "A1-3")["files"][0]["note"], "是个目录");
    // 改了没提交 · 没跟踪（pb 0.7 的 uncommitted）：自己一码、自己一句；哪一种 · 多长是 pb 那一句。
    let uncommitted = m.doc["slices"][0]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["files"].as_array().unwrap())
        .find(|f| f["path"] == "tests/b.txt")
        .unwrap();
    assert_eq!(
        uncommitted,
        &json!({"path": "tests/b.txt", "stateCode": "uncommitted", "checkText": copy_core::copy_text("plan.fileState.uncommitted", &[]),
               "note": "没跟踪 · 4 个字符", "alsoBy": []})
    );
    assert_eq!(cell(&m.doc, "A7")["files"][0]["stateCode"], "missing");
    assert_eq!(
        cell(&m.doc, "A7")["files"][0]["note"],
        Value::Null,
        "missing 的空串不当一句话"
    );
    assert_eq!(cell(&m.doc, "A2")["files"][0]["alsoBy"], json!(["A2-1"]));
    for (w, c) in [
        ("present", "ok"),
        ("missing", "missing"),
        ("empty", "empty"),
        ("invalid", "broken"),
        ("uncommitted", "uncommitted"),
    ] {
        assert_eq!(as_json(&file_code(Some(w))), json!(c));
    }
    assert_eq!(file_code(Some("在")), None, "0.3.8 的中文原话不再认");
}

/// 归谁：`assignee` ⇒ owner（要改它说给的那一位）· `signer` 照旧 · `children_in` ⇒ block；都对到会话。
#[test]
fn assignee_and_signer_are_resolved_to_sessions() {
    let m = made();
    let owner = &cell(&m.doc, "A2-1")["owner"];
    assert_eq!(owner["kind"], "subagent");
    assert_eq!(owner["sid"], MAIN);
    assert_eq!(owner["id"], SUB);
    assert_eq!(owner["face"]["life"]["activity"], "needs_you");
    assert_eq!(owner["needs"], "approve");
    // 名字后端写好交出去（界面照画，不按码取字、不截 id）：子 agent ⇒「{父会话} 的 agent」；会话本身 ⇒ 那条会话的标题。
    assert_eq!(
        owner["label"],
        copy_core::copy_text("plan.who.sub", &[("session", "甲会话")])
    );
    assert_eq!(cell(&m.doc, "A1-2")["owner"]["label"], "甲会话");
    assert_eq!(cell(&m.doc, "A2-1")["signer"]["id"], SUB);
    // 划出的根节点：底下归它自己那个权力范围，元数据写在上一级 ⇒ signer 是上一级的负责人。
    assert_eq!(cell(&m.doc, "A2")["block"], "P3");
    assert_eq!(cell(&m.doc, "A2")["owner"]["id"], SUB);
    assert_eq!(cell(&m.doc, "A2")["signer"]["id"], MAIN);
    assert_eq!(cell(&m.doc, "A1-2")["block"], "project");
    assert_eq!(cell_in(&m.doc, 1, "B1")["owner"], Value::Null);
    let mut d = dump("/w");
    node_mut(&mut d, "A1-2")["signer"] = json!(STRANGER);
    assert_eq!(
        make(&d, &who).doc["slices"][0]["cells"][2]["signer"]["kind"],
        "unknown"
    );
}

/// 收的值从领域表来（软件：update 规则加 · 去的「已签收」）；类许记它才算活：测试 · 验收记录 · 规矩 · 原话 · 待定 都是 `null`。
#[test]
fn the_done_value_comes_from_the_table_and_only_its_kinds_count() {
    let m = made();
    let sl = &m.doc["slices"][0];
    assert_eq!(cell(&m.doc, "A1-1")["statusCode"], "done");
    assert_eq!(cell(&m.doc, "A1-2")["statusCode"], "open");
    assert_eq!(cell(&m.doc, "A1")["statusCode"], "open");
    for id in ["A1-3", "A1-4", "A1-5", "A3", "A4", "A5", "A6", "A6-1"] {
        assert_eq!(cell(&m.doc, id)["statusCode"], Value::Null, "{id}");
    }
    // 没签收的：A1 · A1-2 · A7（A2 等收下也算没签收）。
    assert_eq!(sl["openCells"], 4);
    // 顶层算活的：A1 · A2 · A7。
    assert_eq!(sl["progress"], json!({"done": 0, "of": 3}));
    // 表里换一个值来加 · 去 ⇒ 照那个值数（本族不写死「已签收」）。
    let mut d = dump("/w");
    for r in d["repos"][0]["rules"].as_array_mut().unwrap() {
        if r["arg"] == "已签收" {
            r["arg"] = json!("decided");
        }
    }
    let m2 = make(&d, &who);
    assert_eq!(cell(&m2.doc, "A6")["statusCode"], "done");
    assert_eq!(cell(&m2.doc, "A5")["statusCode"], "open");
    // 研究：表里没有加 · 去的值 ⇒ 没有进度，谁都不算活。
    let beta = &m.doc["slices"][1];
    assert_eq!(beta["progress"], Value::Null);
    assert_eq!(beta["openCells"], 0);
    assert_eq!(cell_in(&m.doc, 1, "B1-1")["statusCode"], Value::Null);
}

/// 状态原样一值一项带笔数，后端另写一行字（同 `pb render`）；依据它的照给。
#[test]
fn state_values_come_with_counts_a_text_line_and_evidence_links() {
    let m = made();
    assert_eq!(
        cell(&m.doc, "A1-1")["state"],
        json!([{"value": "已签收", "count": 2}])
    );
    assert_eq!(cell(&m.doc, "A1-1")["stateLine"], "已签收 2");
    assert_eq!(cell(&m.doc, "A1-1")["evidencedBy"], json!(["A1-4"]));
    assert_eq!(cell(&m.doc, "A2-1")["stateLine"], "已签收");
    assert_eq!(cell(&m.doc, "A1-2")["stateLine"], Value::Null);
    assert_eq!(cell_in(&m.doc, 1, "B1-1")["stateLine"], "支持");
    assert_eq!(
        state_line(&[
            PlanState {
                value: "已签收".into(),
                count: 1
            },
            PlanState {
                value: "decided".into(),
                count: 3
            }
        ])
        .as_deref(),
        Some(
            format!(
                "已签收{}{} 3",
                copy_core::copy_text("kit.text.sep", &[]),
                copy_core::copy_text("bePlan.state.decided", &[])
            )
            .as_str()
        ),
        "pb 的协议值写成字；领域表自己登的值照原样"
    );
}

/// 行尾短词：叶子没签 · 底下 d/m · 交回等上一级（pending set 的代号 `source_delegated`）· 待定没人定。
#[test]
fn short_words_say_why_a_node_is_not_signed() {
    let m = made();
    let short = |k: &str, a: &[(&str, &str)]| copy_core::copy_text(k, a);
    assert_eq!(
        cell(&m.doc, "A1-2")["whyShort"],
        json!({"text": short("plan.whyShort.nosign", &[]), "wait": false})
    );
    assert_eq!(
        cell(&m.doc, "A1")["whyShort"],
        json!({"text": short("plan.whyShort.inside", &[("done", "1"), ("of", "2")]), "wait": false})
    );
    assert_eq!(
        cell(&m.doc, "A2")["whyShort"],
        json!({"text": short("plan.whyShort.upper", &[]), "wait": true})
    );
    assert_eq!(cell(&m.doc, "A1-1")["whyShort"], Value::Null);
    assert_eq!(
        cell(&m.doc, "A1-3")["whyShort"],
        Value::Null,
        "不算活的没有原因"
    );
    // 待定：还没 decided ⇒ 标出来、短词「待人定」；定了的不标。
    assert_eq!(cell(&m.doc, "A5")["undecided"], true);
    assert_eq!(
        cell(&m.doc, "A5")["whyShort"],
        json!({"text": short("plan.whyShort.undecided", &[]), "wait": false})
    );
    assert_eq!(cell(&m.doc, "A6")["undecided"], false);
    assert_eq!(cell(&m.doc, "A6")["whyShort"], Value::Null);
    // 交回那一条执行不了的原因不是「等上一级」⇒ 不标等收下。
    let mut d = dump("/w");
    d["repos"][0]["pending_sets"][1]["blocked_code"] = json!("rule");
    assert_eq!(
        cell(&make(&d, &who).doc, "A2")["whyShort"],
        json!({"text": short("plan.whyShort.inside", &[("done", "1"), ("of", "1")]), "wait": false})
    );
}

/// 权力范围从 `scopes[]` 来：根节点 · 负责人 · 站位 · 划出那一项还在不在 · 交接说明（不带认领码）· 给不了的原因；还没建的进 `unbuiltBlocks`。
#[test]
fn scopes_come_through_with_their_handoff() {
    let m = made();
    let b = &m.doc["slices"][0]["blocks"];
    assert_eq!(b[0]["id"], "project");
    assert_eq!(b[0]["cells"], json!(["project"]));
    assert_eq!(b[0]["owner"]["sid"], MAIN);
    assert_eq!(b[0]["at"], "A1-2");
    assert_eq!(b[0]["inside"], Value::Null, "project 不是图上的一格");
    assert!(b[0]["handoff"]
        .as_str()
        .unwrap()
        .contains("pb claim project <认领码>"));
    assert_eq!(b[1]["id"], "P3");
    assert_eq!(b[1]["cells"], json!(["A2"]));
    assert_eq!(b[1]["phase"], "回看");
    assert_eq!(b[1]["listed"], true);
    assert_eq!(b[1]["inside"], json!({"done": 1, "of": 1}));
    assert_eq!(b[1]["handoffError"], Value::Null);
    let beta = &m.doc["slices"][1]["blocks"][0];
    assert_eq!(beta["handoff"], Value::Null);
    assert!(beta["handoffError"]
        .as_str()
        .unwrap()
        .contains("pb repo beta"));
    assert_eq!(
        m.doc["slices"][0]["unbuiltBlocks"],
        json!([{"id": "P5", "cells": ["A7"]}])
    );
}

/// 「新会话接手」那一格由后端判，只放码（字照旧在 handoff · handoffError）：
/// 划出了、没有负责人 ⇒ open；负责人那条会话停了 ⇒ open；交接说明拿不到 ⇒ no_line；负责人在跑 ⇒ running；
/// 负责人对不上这台的会话 ⇒ unsure（说不清停没停，不给）；划出那一项删了 ⇒ merging。
#[test]
fn each_scope_says_whether_a_new_session_may_take_it_over() {
    let takeover = |d: &Value, who: WhoPort, slice: usize, block: usize| {
        make(d, who).doc["slices"][slice]["blocks"][block]["takeover"].clone()
    };
    let d = dump("/w");
    // 负责人在跑（夹具里 MAIN · SUB 都活着、在等你）⇒ 不出。
    assert_eq!(takeover(&d, &who, 0, 0), "running");
    assert_eq!(takeover(&d, &who, 0, 1), "running");
    // 没有负责人、交接说明拿不到 ⇒ 出不了，写为什么。
    assert_eq!(takeover(&d, &who, 1, 0), "no_line");
    // 划出了、没有负责人 ⇒ 出，开口那句是 handoff。
    let mut free = dump("/w");
    free["repos"][0]["scopes"][1]["assignee"] = Value::Null;
    assert_eq!(takeover(&free, &who, 0, 1), "open");
    // 负责人那条会话停了（子 agent 看父会话）⇒ 出。
    let ended = |id: &str| match who(id) {
        crate::plan::Whose::Session { sid, title, .. } => crate::plan::Whose::Session {
            sid,
            title,
            live: None,
        },
        crate::plan::Whose::Subagent {
            parent,
            parent_title,
            ..
        } => crate::plan::Whose::Subagent {
            parent,
            parent_title,
            live: None,
        },
        w => w,
    };
    assert_eq!(takeover(&d, &ended, 0, 1), "open");
    assert_eq!(takeover(&d, &ended, 0, 0), "open");
    // 负责人对不上这台 ⇒ 说不清。
    let mut stranger = dump("/w");
    stranger["repos"][0]["scopes"][1]["assignee"] = json!(STRANGER);
    assert_eq!(takeover(&stranger, &who, 0, 1), "unsure");
    // 划出那一项删了 ⇒ 不出（就算没有负责人）。
    free["repos"][0]["scopes"][1]["listed"] = json!(false);
    assert_eq!(takeover(&free, &who, 0, 1), "merging");
}

/// 还没执行的 sets：一片一张（带加 · 去与 pb 的原因、代号）· 每格自己写的那几条。
#[test]
fn pending_sets_carry_op_reason_and_code() {
    let m = made();
    let sl = &m.doc["slices"][0];
    assert_eq!(
        sl["pendingSets"][0],
        json!({"source": "A1-5", "target": "A1-2", "said": "已签收", "blockedReason": null}),
        "上线的是写好的那一笔；pb 的值与加 · 去只留在后端判原因"
    );
    assert!(sl["pendingSets"][1]["blockedReason"]
        .as_str()
        .unwrap()
        .contains("还划出着"));
    assert_eq!(
        cell(&m.doc, "A1-5")["sets"],
        json!([{"target": "A1-2", "value": "已签收", "op": "add"}])
    );
    assert_eq!(cell(&m.doc, "A1-2")["sets"], json!([]));
    let mut d = dump("/w");
    node_mut(&mut d, "A1-5")["edges"]["sets"][0]["op"] = json!("remove");
    assert_eq!(cell(&make(&d, &who).doc, "A1-5")["sets"][0]["op"], "remove");
    let mut d = dump("/w");
    let p = &mut d["repos"][0]["pending_sets"][0];
    p["op"] = json!("remove");
    p["value"] = json!("decided");
    assert_eq!(
        make(&d, &who).doc["slices"][0]["pendingSets"][0]["said"],
        json!(copy_core::copy_text(
            "bePlan.state.removeValue",
            &[("value", &copy_core::copy_text("bePlan.state.decided", &[]))]
        )),
        "去一笔、协议值：都由后端写成字"
    );
}

/// 校验三样：读不成的几处（哪一份 · 第几行 · 为什么）· 判不了的节点 · 不通过（该哪个权力范围改）。
#[test]
fn the_check_carries_read_errors_unparsed_nodes_and_failures() {
    let m = made();
    let c = &m.doc["slices"][0]["check"];
    assert_eq!(c["unreadable"][0]["file"], ".planned-build/alpha/图.md");
    assert_eq!(c["unreadable"][0]["line"], 71);
    assert_eq!(c["unparsed"], json!(["A8"]));
    assert_eq!(c["red"][0]["rule"], "边指着图上的节点");
    assert_eq!(c["red"][0]["block"], "project");
    assert!(c["red"][0]["what"].as_str().unwrap().contains("A9"));
    assert_eq!(
        c["red"][0]["refs"],
        json!([{"start": 0, "end": 4, "ids": ["A1-2"]}])
    );
}

/// 无主文件：`paths` 照给；仓库读不出 ⇒ `paths` null、`why` 是 pb 的 `error`。
#[test]
fn unowned_files_and_why_they_cannot_be_told() {
    let m = made();
    assert_eq!(
        m.doc["slices"][0]["unowned"],
        json!({"paths": ["src/stray.txt"], "why": null})
    );
    assert_eq!(
        m.doc["slices"][1]["unowned"],
        json!({"paths": null, "why": "仓库 beta 不在盘上"})
    );
}

/// 领域与类：叫法从 `edge_labels` 取。stored_in · tool · replaced_by 读了就丢。
#[test]
fn kinds_take_the_shape_seven_keys() {
    let m = made();
    let sl = &m.doc["slices"][0];
    assert_eq!(sl["kinds"][1]["name"], "模块");
    assert_eq!(sl["kinds"][1]["edgeWords"]["with"], "实现");
    assert_eq!(sl["kinds"][1]["values"], json!(["已签收", "decided"]));
    let names: Vec<&str> = m.doc["domains"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["研究", "软件"]);
    assert_eq!(m.doc["domains"][1]["kinds"][2]["edgeWords"]["to"], "测");
    let text = m.doc.to_string();
    for k in [
        "edge_labels",
        "replaced_by",
        "pending_sets",
        "covered_by",
        "plan_only",
        "blocked_reason",
        "evidenced_by",
        "stored_in",
        "\"tool\"",
        "in_scopes",
    ] {
        assert!(!text.contains(k), "{k}");
    }
}

/// 先后是 pb 照 after 排好的：顶层与每一格的子照 pb 给的先后进成品，后端不按编号重排。
#[test]
fn top_and_children_keep_pbs_after_order() {
    let mut d = dump("/w");
    d["repos"][0]["top_level"] = json!(["A7", "A2", "A1", "A3", "A4", "A5", "A6"]);
    // 子倒过来给（不是编号的先后）。
    let kids: Vec<Value> = node_mut(&mut d, "A1")["children"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .cloned()
        .collect();
    node_mut(&mut d, "A1")["children"] = json!(kids);
    let m = make(&d, &who);
    assert_eq!(
        m.doc["slices"][0]["top"],
        json!(["A7", "A2", "A1", "A3", "A4", "A5", "A6"])
    );
    assert_eq!(cell(&m.doc, "A1")["children"], json!(kids));
    assert_eq!(cell(&m.doc, "A7")["edges"]["after"], json!(["A2"]));
    assert_eq!(cell(&m.doc, "A2")["pointedBy"]["after"], json!(["A7"]));
}

/// 审图（pb 的 `repos[].audits`）一份一项、照 pb 的先后：agent 按的对到会话，人按的那一句后端写；
/// 审哪（带编号 ⇒「编号 标题」那一棵 · 不带 ⇒ 改过的几个）与结果（报了几条 · 起不了为什么）后端写好。没有审图的那一片 ⇒ 空。
#[test]
fn audits_come_one_per_report_with_who_and_their_words() {
    let t = |k: &str, a: &[(&str, &str)]| copy_core::copy_text(k, a);
    let m = made();
    let a = &m.doc["slices"][0]["audits"];
    assert_eq!(a.as_array().unwrap().len(), 2);
    assert_eq!(
        a[0]["file"],
        ".planned-build/.临时/审图/alpha/20260101-080000-人.md"
    );
    assert_eq!(a[0]["by"], "person");
    assert_eq!(a[0]["who"], Value::Null);
    assert_eq!(a[0]["tree"], "A1");
    assert_eq!(a[0]["due"], 6);
    assert_eq!(a[0]["status"], "done");
    assert_eq!(a[0]["check"], 1);
    // 报了几条 · 起不了为什么只拼进结果那一句，不上线。
    for k in ["findings", "failedReason", "inBlocks"] {
        assert!(a[0].get(k).is_none(), "{k}");
    }
    assert_eq!(a[0]["said"]["by"], t("plan.audit.person", &[]));
    assert_eq!(
        a[0]["said"]["what"],
        t("plan.audit.tree", &[("cell", "A1 甲功能")])
    );
    assert_eq!(a[0]["said"]["result"], t("plan.audit.done", &[("n", "3")]));
    assert_eq!(a[1]["by"], "agent");
    assert_eq!(a[1]["who"]["kind"], "subagent");
    assert_eq!(a[1]["who"]["sid"], MAIN);
    assert_eq!(a[1]["said"]["by"], Value::Null);
    assert_eq!(a[1]["tree"], Value::Null);
    assert_eq!(a[1]["status"], "failed");
    assert_eq!(a[1]["said"]["what"], t("plan.audit.changed", &[("n", "2")]));
    assert_eq!(
        a[1]["said"]["result"],
        t("plan.audit.failed", &[("why", "审图 agent 起不来")])
    );
    // 还没写完的 · 审整个仓库的。
    let mut d = dump("/w");
    d["repos"][0]["audits"][0]["status"] = json!("unfinished");
    d["repos"][0]["audits"][0]["tree"] = json!("project");
    d["repos"][0]["audits"][0]["findings"] = Value::Null;
    let m2 = make(&d, &who);
    let a2 = &m2.doc["slices"][0]["audits"][0];
    assert_eq!(a2["said"]["result"], t("plan.audit.unfinished", &[]));
    assert_eq!(a2["said"]["what"], t("plan.audit.whole", &[]));
    assert_eq!(m.doc["slices"][1]["audits"], json!([]));
}

/// 每格带画哪一种（`look`）与右端那一句（`end`：状态那一行 ＋ 原因短词，用分隔连好）：两端照摆，不另判。
#[test]
fn every_cell_carries_its_look_and_end_line() {
    let m = made();
    let sep = copy_core::copy_text("kit.text.sep", &[]);
    let short = |k: &str, a: &[(&str, &str)]| copy_core::copy_text(k, a);
    assert_eq!(cell(&m.doc, "A1-1")["look"], "done");
    assert_eq!(cell(&m.doc, "A1-1")["end"], "已签收 2");
    assert_eq!(cell(&m.doc, "A1-2")["look"], "open");
    assert_eq!(
        cell(&m.doc, "A1-2")["end"],
        short("plan.whyShort.nosign", &[])
    );
    assert_eq!(
        cell(&m.doc, "A5")["look"],
        "undecided",
        "待定没人定另画一种"
    );
    assert_eq!(
        cell(&m.doc, "A6")["look"],
        "none",
        "类不许记收的值 ⇒ 不算活"
    );
    assert_eq!(cell(&m.doc, "A1-3")["look"], "none");
    let mut d = dump("/w");
    node_mut(&mut d, "A1")["state"] = json!([{"value": "decided", "count": 1}]);
    assert_eq!(
        cell(&make(&d, &who).doc, "A1")["end"],
        format!(
            "{}{sep}{}",
            short("bePlan.state.decided", &[]),
            short("plan.whyShort.inside", &[("done", "1"), ("of", "2")])
        ),
        "状态那一行与原因都有 ⇒ 用分隔连"
    );
    assert_eq!(cell_in(&m.doc, 1, "B1-1")["end"], "支持");
}

/// 状态那一节什么都没有时那一句（`quiet`）：算活、底下有格 ⇒ 状态跟着底下走；别的 ⇒ 没记状态。
/// 记着值 · 有指着它没执行的 sets ⇒ 不出（那一节有东西可摆）。
#[test]
fn a_cell_with_nothing_in_its_state_says_why() {
    let m = made();
    let t = |k: &str| copy_core::copy_text(k, &[]);
    assert_eq!(cell(&m.doc, "A1")["quiet"], t("plan.state.inner"));
    assert_eq!(
        cell(&m.doc, "A3")["quiet"],
        t("plan.state.none"),
        "不算活的"
    );
    assert_eq!(cell(&m.doc, "A1-1")["quiet"], Value::Null, "记着值");
    assert_eq!(cell(&m.doc, "A1-2")["stateLine"], Value::Null);
    assert_eq!(
        cell(&m.doc, "A1-2")["quiet"],
        Value::Null,
        "有指着它没执行的 sets"
    );
    // 同一格把那一条 sets 拿掉 ⇒ 没记状态。
    let mut d = dump("/w");
    d["repos"][0]["pending_sets"] = json!([]);
    assert_eq!(
        cell(&make(&d, &who).doc, "A1-2")["quiet"],
        t("plan.state.none")
    );
}

/// covers：写的照给，coveredBy 是 pb 算的（只留图上的格）。
#[test]
fn every_cell_carries_its_covers() {
    let m = made();
    assert_eq!(cell(&m.doc, "A3")["covers"], json!(["A1"]));
    assert_eq!(cell(&m.doc, "A4")["covers"], json!(["project"]));
    assert_eq!(cell(&m.doc, "A1-2")["coveredBy"], json!(["A3", "A4"]));
}

/// 凡出现编号界面一律写「编号 标题」：后端拼好一张表（图上每个节点 ＋ 归档里的）。
#[test]
fn every_slice_has_a_label_per_id_built_by_the_backend() {
    let m = made();
    let labels = &m.doc["slices"][0]["labels"];
    assert_eq!(labels["A1"], "A1 甲功能");
    assert_eq!(labels["A2-1"], "A2-1 乙的一半");
    assert_eq!(labels.as_object().unwrap().len(), 17);
    let mut d = dump("/w");
    d["repos"][0]["archived"] =
        json!([{"id": "A9", "title": "旧的", "kind": "能力", "replaced_by": "A7"}]);
    let m = make(&d, &who);
    assert_eq!(m.doc["slices"][0]["labels"]["A9"], "A9 旧的");
    let mut d = dump("/w");
    node_mut(&mut d, "A1")["title"] = json!("");
    assert_eq!(make(&d, &who).doc["slices"][0]["labels"]["A1"], "A1");
}

/// pb 的 `start · end` 按 Unicode 码位；界面（JS）按 UTF-16 下标切 ⇒ 后端换好。
#[test]
fn ref_offsets_are_turned_from_code_points_into_utf16_units() {
    assert_eq!(utf16_at("ab", 1), 1);
    assert_eq!(utf16_at("😀A1", 1), 2);
    assert_eq!(utf16_at("x", 9), 1, "越界停在末尾");
    let m = made();
    assert_eq!(
        cell(&m.doc, "A1")["refs"]["body"],
        json!([{"start": 2, "end": 4, "ids": ["A3"]}, {"start": 15, "end": 21, "ids": ["A1-1", "A1-2"]}])
    );
    let mut d = dump("/w");
    node_mut(&mut d, "A1")["body"] = json!("😀照 A3 的公约");
    node_mut(&mut d, "A1")["refs"]["body"] = json!([{"start": 3, "end": 5, "ids": ["A3"]}]);
    d["repos"][0]["check"]["failures"][0]["message"] = json!("😀A1-2 --to--> A9");
    d["repos"][0]["check"]["failures"][0]["refs"] =
        json!([{"start": 1, "end": 5, "ids": ["A1-2"]}]);
    let m = make(&d, &who);
    let r = &cell(&m.doc, "A1")["refs"]["body"][0];
    assert_eq!((r["start"].as_u64(), r["end"].as_u64()), (Some(4), Some(6)));
    let red = &m.doc["slices"][0]["check"]["red"][0]["refs"][0];
    assert_eq!(
        (red["start"].as_u64(), red["end"].as_u64()),
        (Some(2), Some(6))
    );
}

#[test]
fn a_broken_slice_comes_out_as_name_domain_and_pbs_reason() {
    let m = make(&dump_broken("/w"), &who);
    let sl = &m.doc["slices"][0];
    assert_eq!(sl["name"], "alpha");
    assert_eq!(sl["error"], "图.md 第 3 行：元数据缺 id");
    assert_eq!(sl["bare"], true);
    assert_eq!(sl["cells"], json!([]));
    assert_eq!(sl["labels"], json!({}));
    assert_eq!(sl["openCells"], 0);
    assert_eq!(sl["unowned"], json!({"paths": null, "why": null}));
}

/// 会话头那一枚标要的反查表：会话 ⇒ 它负责的那个权力范围。自己负责的压过子 agent 替它负责的。
#[test]
fn by_session_maps_each_owner_session_to_its_scope_preferring_its_own_claim() {
    let m = made();
    let sep = copy_text("kit.text.sep", &[]);
    let top = copy_text("plan.head.top", &[]);
    let said = |name: &str, phase: &str| {
        let mark = ["alpha", name, phase].join(&sep);
        json!({"name": name, "mark": mark})
    };
    assert_eq!(
        m.doc["bySession"],
        json!({MAIN: {"slice": "alpha", "block": "project", "cell": "project", "title": null, "top": true, "phase": "开发", "at": "A1-2", "via": "session",
                      "said": said(&top, "开发")}})
    );
    let mut d = dump("/w");
    d["repos"][0]["scopes"][0]["assignee"] = Value::Null;
    assert_eq!(
        make(&d, &who).doc["bySession"][MAIN],
        json!({"slice": "alpha", "block": "P3", "cell": "A2", "title": "乙功能", "top": false, "phase": "回看", "at": "A2-1", "via": "subagent",
               "said": said("做乙功能", "回看")})
    );
    let mut d = dump("/w");
    for b in [0, 1] {
        d["repos"][0]["scopes"][b]["assignee"] = json!(STRANGER);
    }
    assert_eq!(make(&d, &who).doc["bySession"], json!({}));
}

/// 时刻由后端写成给人看的字（界面照抄）；权力范围的 `at`（站在哪一格的编号）不是时刻 ⇒ 不添。
#[test]
fn time_fields_get_their_text_beside_them_and_cell_ids_do_not() {
    let now = 1_767_323_400_000_i64; // 2026-01-02T03:10:00Z
    let ms = |d: i64| u64::try_from(now - d).unwrap();
    let mut r = super::make(&dump("/w"), &who, "r0".into(), ms(60_000));
    r.stale = Some(cmd_wire::plan::PlanStale {
        said: Some("x".into()),
        raw: None,
        since: ms(86_400_000),
    });
    r.slices[0].cells[1].returned = Some(cmd_wire::plan::PlanReturned {
        at: ms(3_600_000),
        at_text: None,
        to: None,
        state: "returned".into(),
        by: None,
        child: None,
    });
    let mut shanghai = r.clone();
    with_time_texts(&mut r, now, &Default::default());
    let v = as_json(&r);
    let read_at = |t: &str| copy_core::copy_text("plan.overview.readAt", &[("time", t)]);
    assert_eq!(
        r.slices[0].said.read_at.as_deref(),
        Some(read_at("03:09").as_str()),
        "读到的时刻只拼进那一句，不另成一格"
    );
    assert!(v.get("readAtText").is_none());
    assert!(
        r.slices[0]
            .said
            .strip
            .as_deref()
            .is_some_and(|s| s.contains("01-01 03:10")),
        "读不成那一份的时刻写进那一句：{:?}",
        r.slices[0].said.strip
    );
    assert!(
        v["stale"].get("sinceText").is_none(),
        "那一刻的字只拼进那一句，不上线"
    );
    assert_eq!(v["slices"][0]["cells"][1]["returned"]["atText"], "02:10");
    // 审图按的那一刻（pb 原样是带时区的 ISO 8601）照看的那一台写。
    assert_eq!(v["slices"][0]["audits"][0]["said"]["at"], "01-01 08:00");
    assert!(v["slices"][0]["blocks"][1].get("atText").is_none());
    shanghai.read_at = u64::try_from(now).unwrap();
    with_time_texts(
        &mut shanghai,
        now,
        &crate::common::time::Tz::named("Asia/Shanghai").unwrap(),
    );
    assert_eq!(
        shanghai.slices[0].said.read_at.as_deref(),
        Some(read_at("11:10").as_str())
    );
}

/// 计划成品顶上也带上次读数那一格（同足迹「最近见到」那一格的形），与读到那一句同一把钟写。
#[test]
fn the_plan_product_carries_the_last_read_cell() {
    let at_ms = 1_767_232_980_000_u64;
    let mut v = super::make(
        &json!({}),
        &|_: &str| crate::plan::Whose::Unknown,
        "r".into(),
        at_ms,
    );
    with_time_texts(
        &mut v,
        1_767_233_000_000,
        &crate::common::time::Tz::named("Asia/Shanghai").unwrap(),
    );
    assert_eq!(
        serde_json::to_value(&v).unwrap()["seen"],
        json!({"atMs": at_ms, "said": copy_core::copy_text("beLastSeen.said.sampled", &[("time", "10:03")])})
    );
}

/// 每片的仓库位置照 pb 给的 `path`（相对工作区根），不拿名字补；读不成的也带；只做计划照 `plan_only`。
#[test]
fn every_slice_carries_pbs_repo_path_and_plan_only_as_given() {
    assert_eq!(made().doc["slices"][0]["path"], "repos/alpha");
    assert_eq!(made().doc["slices"][1]["path"], "beta");
    let at = make(&crate::plan::fixture::dump_at("/w", "x/y"), &who);
    assert_eq!(at.doc["slices"][0]["path"], "x/y");
    assert_eq!(
        make(&dump_broken("/w"), &who).doc["slices"][0]["path"],
        "repos/alpha"
    );
    let mut d = dump("/w");
    d["repos"][0].as_object_mut().unwrap().remove("path");
    assert_eq!(make(&d, &who).doc["slices"][0]["path"], Value::Null);
    assert_eq!(made().doc["slices"][0]["docsOnly"], false);
    assert_eq!(made().doc["slices"][1]["docsOnly"], true);
}

/// pb 那一句读不成的原因不是字：照它的原文写进 `error`，那一片照常出。
#[test]
fn a_reason_that_is_not_text_still_comes_through_as_its_raw_words() {
    let mut d = dump_broken("/w");
    d["repos"][0]["error"] = json!({"line": 3});
    d["domains"][0]["error"] = json!(7);
    let m = super::make(&d, &who, "r0".into(), 0);
    assert_eq!(m.slices[0].error.as_deref(), Some(r#"{"line":3}"#));
    assert!(m.slices[0].bare);
    assert_eq!(m.slices[1].name, "beta");
    assert_eq!(m.domains[0].error.as_deref(), Some("7"));
}

/// ★ 块的根格由后端标出（`rootOf` ＝ 那一块的编号），块根那一行写成整句「块根那句 · 负责人名字 · 阶段」：两端照摆，不自己找块、不拼。
/// `project` 的根格与不是根格的 ⇒ 两样都 `null`。
#[test]
fn a_block_root_cell_names_its_block_and_carries_the_whole_line() {
    let m = super::make(&dump("/w"), &who, "r0".into(), 0);
    let sl = &m.slices[0];
    let c = |id: &str| sl.cells.iter().find(|c| c.id == id).expect("那一格");
    let sep = copy_text("kit.text.sep", &[]);
    assert_eq!(c("A2").root_of.as_deref(), Some("P3"));
    let want = [
        copy_text("plan.cell.blockRoot", &[("block", &sl.labels["A2"])]),
        copy_text("plan.who.sub", &[("session", "甲会话")]),
        "回看".to_string(),
    ]
    .join(&sep);
    assert_eq!(c("A2").said.block_root.as_deref(), Some(want.as_str()));
    let kid = c("A2").children.first().cloned().expect("A2 底下一格");
    for id in ["A1", kid.as_str()] {
        assert_eq!(c(id).root_of, None, "{id} 不是根格");
        assert_eq!(c(id).said.block_root, None, "{id} 不是根格");
    }
    // 那一块没有负责人 ⇒ 整句里没有那一段。
    let mut d = dump("/w");
    d["repos"][0]["scopes"][1]["assignee"] = serde_json::Value::Null;
    let m = super::make(&d, &who, "r0".into(), 0);
    let sl = &m.slices[0];
    let a2 = sl.cells.iter().find(|c| c.id == "A2").unwrap();
    let want = [
        copy_text("plan.cell.blockRoot", &[("block", &sl.labels["A2"])]),
        "回看".to_string(),
    ]
    .join(&sep);
    assert_eq!(a2.said.block_root.as_deref(), Some(want.as_str()));
}

/// ★ 「谁」那张脸的终端几格照它住的那一处判：与历史清单同一个口（`SessionFace::listed`），不写死「住哪判不出」。
/// 住在 tmux 里 ⇒ 接得进、看得了，句柄跟着走；名单里不挂它 ⇒ 照实说说不清；子 agent 照父会话住的那一处。
#[test]
fn the_who_face_says_where_the_session_lives() {
    use crate::plan::{Live, Whose};
    use crate::wire::{Allow, CanView, SessionContainer, TermOpen};
    let tmux = SessionContainer::Tmux {
        terminal: Some("t1".into()),
    };
    let at = |housed: Option<SessionContainer>| {
        move |id: &str| {
            let live = Some(Live {
                activity: Some(crate::agents::SessionActivity::Idle),
                needs: None,
                housed: housed.clone(),
            });
            match id {
                MAIN => Whose::Session {
                    sid: MAIN.into(),
                    title: "甲会话".into(),
                    live,
                },
                SUB => Whose::Subagent {
                    parent: MAIN.into(),
                    parent_title: "甲会话".into(),
                    live,
                },
                _ => Whose::Unknown,
            }
        }
    };
    let housed = at(Some(tmux.clone()));
    for id in [MAIN, SUB] {
        let w = super::who_of(Some(id), &housed).unwrap();
        assert_eq!(w.face.can.attach, Allow::Yes, "{id}");
        assert_eq!(
            w.face.can.view,
            CanView::Yes {
                said: crate::common::cells::Words(copy_core::copy_text("beTerminal.go.here", &[])),
                open: TermOpen::Attach {
                    terminal: Some("t1".into())
                },
            },
            "{id}"
        );
        // 与清单那一路同一个口造的同一张脸。
        assert_eq!(
            w.face,
            <crate::wire::SessionFace as crate::wire::SessionFaceExt>::listed(
                &crate::wire::WireLife::Live {
                    activity: Some(crate::agents::SessionActivity::Idle)
                },
                Some(&tmux)
            ),
            "{id}"
        );
    }
    let unknown = at(None);
    let w = super::who_of(Some(MAIN), &unknown).unwrap();
    assert_eq!(
        w.face.can.attach,
        Allow::No {
            why: crate::common::cells::Words(copy_core::copy_text("beTerminal.why.unclear", &[]))
        }
    );
}
