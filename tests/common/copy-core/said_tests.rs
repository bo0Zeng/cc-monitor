//! `copy_core::said`：那一句与原话分开带；原话空 ⇒ 不带；拼进别的句子时只出那一句。

use super::*;

#[test]
fn the_raw_text_rides_beside_the_sentence_and_never_inside_it() {
    let s = Said::with_raw("写入远端失败 · 原因不明".into(), "夹具原话");
    assert_eq!(s.raw.as_deref(), Some("夹具原话"));
    assert_eq!(s.to_string(), "写入远端失败 · 原因不明");
    assert_eq!(Said::with_raw("x".into(), "  ").raw, None);
    assert_eq!(Said::from("x".to_string()).raw, None);
}

#[test]
fn the_code_rides_through_every_reshape() {
    let s = Said::new("io_failed", "x").wrap(|s| format!("外 · {s}"));
    assert_eq!(s.code.as_deref(), Some("io_failed"));
    assert_eq!(s.said, "外 · x");
    assert_eq!(Said::from("x").code, None);
}

#[test]
fn an_outer_layer_names_the_code_and_adds_the_raw_text() {
    let s = Said::from("x").coded("bad_args").and_raw(Some("原话"));
    assert_eq!(s.code.as_deref(), Some("bad_args"));
    assert_eq!(s.said, "x");
    assert_eq!(s.raw.as_deref(), Some("原话"));
    assert_eq!(
        s.clone().coded("io_failed").code.as_deref(),
        Some("io_failed")
    );
    assert_eq!(s.clone().and_raw(Some("  ")).raw.as_deref(), Some("原话"));
    assert_eq!(
        s.and_raw(Some("再一层")).raw.as_deref(),
        Some("原话\n再一层")
    );
}

#[test]
fn retelling_moves_the_old_sentence_into_the_raw_text() {
    let s = Said::new("io_failed", "下层那句").retold("那一句".into());
    assert_eq!(s.said, "那一句");
    assert_eq!(s.raw.as_deref(), Some("下层那句"));
    assert_eq!(s.code.as_deref(), Some("io_failed"));
    let kept = Said::with_raw("下层那句".into(), "原话").retold("那一句".into());
    assert_eq!(kept.raw.as_deref(), Some("原话"));
}

#[test]
fn data_rides_beside_the_code() {
    let s = Said::new("plan_conflict", "x")
        .with_data(serde_json::json!({"k": 1}))
        .wrap(|s| s.to_string());
    assert_eq!(s.data, Some(serde_json::json!({"k": 1})));
}

#[test]
fn new_names_the_code_before_the_sentence() {
    let s = Said::new("bad_args", "x".to_string());
    assert_eq!(s.code.as_deref(), Some("bad_args"));
    assert_eq!(s.said, "x");
    let s = Said::new("io_failed", "y".to_string());
    assert_eq!(s.code.as_deref(), Some("io_failed"));
    assert_eq!(s.said, "y");
}

/// 换一个码 ⇒ 原来那个码的 `data` 不跟着走（形状归那个码）；那一句 · 原话 · 写好的详情照带。
#[test]
fn recoding_drops_the_old_codes_data_and_keeps_the_rest() {
    let s = Said::new("stale", "x")
        .and_raw(Some("r"))
        .with_written("w".into())
        .with_data(serde_json::json!({"k": 1}))
        .recoded("io_failed");
    assert_eq!(s.code.as_deref(), Some("io_failed"));
    assert_eq!(
        (
            s.said.as_str(),
            s.raw.as_deref(),
            s.written.as_deref(),
            s.data
        ),
        ("x", Some("r"), Some("w"), None)
    );
}

/// 那一格只收一串的复制详情：别台写好的在 ⇒ 照它、原话那一项它没有才补进去；不在 ⇒ 原话；两样都没有 ⇒ 不带。
#[test]
fn the_copy_detail_prefers_the_written_one_and_adds_the_raw_once() {
    use crate::detail::{Detail, Label};
    let written = Detail::new().item(Label::Code, "stale").render();
    let s = Said::new("stale", "x")
        .and_raw(Some("r"))
        .with_written(written.clone());
    assert_eq!(
        s.copy_detail().as_deref(),
        Some(format!("{written}\n原话：r").as_str())
    );
    let had = Detail::new().item(Label::Raw, "theirs").render();
    let s = Said::new("stale", "x")
        .and_raw(Some("mine"))
        .with_written(had.clone());
    assert_eq!(s.copy_detail(), Some(had));
    let s = Said::new("stale", "x").and_raw(Some("r"));
    assert_eq!(s.copy_detail().as_deref(), Some("r"));
    assert_eq!(Said::new("stale", "x").copy_detail(), None);
}

/// 定码只一处（`Said::new`）：收一句，也收已带原话的整份 `Said` —— 外层的码换掉里层的，那一句 · 原话照带。
#[test]
fn new_takes_a_whole_said_and_names_its_code() {
    let s = Said::new("bad_args", Said::with_raw("x".into(), "r").coded("failed"));
    assert_eq!(s.code.as_deref(), Some("bad_args"));
    assert_eq!((s.said.as_str(), s.raw.as_deref()), ("x", Some("r")));
}

/// 契约错交整份 `Said`：那一句只有「请求格式不对」（不夹控制字符、不夹诊断），英文诊断进原话，码由调用处定。
#[test]
fn a_contract_error_is_a_whole_said_with_the_diagnostic_as_raw() {
    let s = malformed_said("missing `to` (string)");
    assert_eq!(s.said, crate::copy_text("beContract.malformed.say", &[]));
    assert!(
        !s.said.chars().any(char::is_control),
        "那一句夹了控制字符：{:?}",
        s.said
    );
    assert_eq!(s.raw.as_deref(), Some("missing `to` (string)"));
    assert_eq!(s.code, None);
}
