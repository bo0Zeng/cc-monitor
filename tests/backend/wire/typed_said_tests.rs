//! 下层那份失败经 typed 错误枚举原样过去：别台已写好的复制详情（`Said::written`）不在这一层丢、不被当原话再包一层；
//! 原话照旧进原话、不上那一句。

use crate::common::said::Said;
use crate::wire::typed::{of_fail, Codes as _};

crate::wire::typed::codes! {
    enum Outer {
        IoFailed = "io_failed",
        Gone = "gone",
    }
}

/// 那台写好的那一份复制详情（夹具：只是一串记号，不是真文案）。
const WRITTEN: &str = "detail-written-by-that-machine";

fn lower(code: &str) -> Said {
    crate::common::said::Said::new(code, "lower-said").with_written(WRITTEN.to_string())
}

/// 投出去那一份的 `detail`（帧面应答 · CLI 信封都经 `failed_said`）。
fn shipped(s: Said) -> String {
    let code = cmd_wire::failed::Failed::code_or_fallback(s.code.clone());
    crate::wire::detail::failed_said(Some("probe"), &code, s).detail
}

#[test]
fn a_written_detail_passes_a_code_the_table_has() {
    let s = of_fail(lower("gone"), Outer::IoFailed).into_said();
    assert_eq!(
        (s.code.as_deref(), s.said.as_str()),
        (Some("gone"), "lower-said")
    );
    assert_eq!(s.written.as_deref(), Some(WRITTEN), "那台写好的详情照带");
    assert_eq!(shipped(s), WRITTEN, "投出去照抄那一份，不按这台重写");
}

#[test]
fn a_written_detail_passes_a_code_the_table_lacks() {
    let s = of_fail(lower("not_dir"), Outer::IoFailed).into_said();
    assert_eq!(
        (s.code.as_deref(), s.said.as_str()),
        (Some("io_failed"), "lower-said")
    );
    assert_eq!(s.written.as_deref(), Some(WRITTEN), "落兜底那一格也照带");
    // 落兜底那一格把下层的码与那一句记进原话：写好的那一份没有原话 ⇒ 投出去补进它的「原话」那一项。
    let raw = s.raw.clone().expect("下层的码没进原话");
    assert_eq!(
        shipped(s),
        copy_core::detail::Detail::parse(WRITTEN)
            .insert(copy_core::detail::Label::Raw, &raw)
            .render()
    );
}

/// 那台写好的那一份没有「原话」那一项、这边有原话 ⇒ 投出去补进它的「原话」那一项（同 `Said::copy_detail`）；
/// 那一份已有原话 ⇒ 照它，这边的不再补。
#[test]
fn a_written_detail_ships_with_the_raw_it_lacks() {
    let raw = "ENOENT (os error 2)";
    let s = lower("gone").and_raw(Some(raw));
    let want = s.copy_detail().expect("有写好的详情");
    assert!(want.contains(raw), "{want}");
    assert_eq!(shipped(s), want, "投出去没补上这边的原话");
    let had = copy_core::detail::Detail::parse(WRITTEN)
        .insert(copy_core::detail::Label::Raw, "theirs")
        .render();
    let s = crate::common::said::Said::new("gone", "lower-said")
        .with_written(had.clone())
        .and_raw(Some(raw));
    assert_eq!(shipped(s), had, "那一份已有原话却又补了一份");
}

#[test]
fn raw_stays_raw_and_off_the_sentence() {
    let s = of_fail(
        crate::common::said::Said::new("gone", "lower-said").and_raw(Some("ENOENT (os error 2)")),
        Outer::IoFailed,
    )
    .into_said();
    assert_eq!(s.said, "lower-said");
    assert_eq!(s.raw.as_deref(), Some("ENOENT (os error 2)"));
    assert_eq!(s.written, None);
}

#[test]
fn the_fallback_does_not_carry_the_lower_codes_data() {
    let s = of_fail(
        lower("not_dir").with_data(serde_json::json!({"shape": "not_dir"})),
        Outer::IoFailed,
    )
    .into_said();
    assert_eq!(s.code.as_deref(), Some("io_failed"));
    assert_eq!(s.data, None, "下层那个码的 data 不跟着换了码的那一份出去");
}
