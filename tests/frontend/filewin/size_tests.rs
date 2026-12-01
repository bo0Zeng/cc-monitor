//! `filewin/size.rs` 的判据 —— **窗口上的「算大小」**。
//!
//! 要求：「复制目录 · 批量复制 · 跨机复制 · **算目录大小** · 解压 ——『在那台机器上就地做』的这一类还没有命令」
//! ＋ 用户「我能连 ssh 对机器文件进行什么操作，后端就应该能进行什么操作」＋「我觉得要零流量」。
//! 一项那一句由那台写好（`said`，后端 `files/size.rs::said` 钉它的样子），窗口只摆。
//!
//! | 判据 | 钉的那一形 | 两侧异源在哪 |
//! |---|---|---|
//! | [`a_reply_missing_any_field_is_a_loud_failure`] | 应答少任何一格 ⇒ 失败且点名那一格（不补 0） | 字段表手写 |
//! | [`the_outcome_is_the_backends_said_lines_in_order`] | 结局逐项摆回包的 `said`，没问成的带原话 | 期望手写 |
//! | [`size_on_the_menu_walks_to_the_wire_for_each_picked_item`] | 选两项点「算大小」⇒ 线上恰两行 `files-size`、路径逐格相等；一项被拒 ⇒ 结局里带原话、另一项摆那台写的那一句 | 实得是合成后端真收到的 · 那一句是合成后端编的 |

use super::*;
use crate::find::testing::{window_on, wire_up, Declared, FakeBackend};

/// 一份 `files-size` 回包（JSON）先按回包类型解（`ask_typed` 那一步），再摊成那一项：缺一格就是解不出。
fn sized_from_reply(d: &serde_json::Value) -> Result<Sized, String> {
    crate::source::reply_of::<cmd_wire::files::SizeReq>(d.clone()).map(super::sized_from_reply)
}

fn full() -> serde_json::Value {
    serde_json::json!({
        "path": "/srv/a", "bytes": 2048, "size_text": "2.0 KB", "files": 3, "dirs": 2, "links": 1,
        "other": 0, "skipped_mounts": 4, "unreadable_dirs": 5, "said": "那台写的那一句",
    })
}

#[test]
fn a_reply_missing_any_field_is_a_loud_failure() {
    assert!(sized_from_reply(&full()).is_ok());
    for k in [
        "bytes",
        "size_text",
        "files",
        "dirs",
        "links",
        "skipped_mounts",
        "unreadable_dirs",
        "said",
    ] {
        let mut m = full();
        m.as_object_mut().unwrap().remove(k);
        sized_from_reply(&m).expect_err(&format!("少了 `{k}` 竟然解析成功"));
    }
}

#[test]
fn the_outcome_is_the_backends_said_lines_in_order() {
    let s = sized_from_reply(&full()).unwrap();
    assert_eq!(s.said, "那台写的那一句");
    let mut other = full();
    other["said"] = "第二句".into();
    let t = sized_from_reply(&other).unwrap();
    assert_eq!(
        outcome_text(&[Ok(s), Err(("x".into(), "原话".into())), Ok(t)]),
        [
            "那台写的那一句".to_string(),
            copy_core::copy_text(
                "rsFilewinSize.outcome.failed",
                &[("name", "x"), ("why", "原话")]
            ),
            "第二句".to_string(),
        ]
        .join(copy_core::copy_static!("kit.text.sep"))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn size_on_the_menu_walks_to_the_wire_for_each_picked_item() {
    use crate::select::{Action, Intent};
    let wired = wire_up(
        "w5-size",
        FakeBackend::new(&["files-size"], Declared::default()),
    )
    .await;
    let mut w = window_on(&wired, "/srv");
    let row = |name: &str, is_dir: bool| -> crate::source::Listed {
        crate::source::Row {
            name: name.into(),
            path: format!("/srv/{name}"),
            is_dir,
            size: 0,
            lossy_name: false,
        }
        .into()
    };
    *w.listing.rows.lock().unwrap() = vec![row("data", true), row("refuse-me", true)];
    w.apply_intent(Intent::SelectAll, 0.0, None);
    assert!(
        crate::find::testing::perform_now_async(&mut w, Action::Size).await,
        "算大小没起来：{:?}",
        w.key_notice()
    );
    for _ in guard_core::wall::rounds() {
        if size_board(&w).rounds() > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(size_board(&w).rounds(), 1, "到兜底上限那一摞还没回话");
    let sent: Vec<serde_json::Value> = wired
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r["cmd"] == "files-size")
        .map(|r| r["args"].clone())
        .collect();
    assert_eq!(
        sent,
        vec![
            serde_json::json!({"path": "/srv/data"}),
            serde_json::json!({"path": "/srv/refuse-me"}),
        ]
    );
    let said = outcome_text(&size_board(&w).last().expect("没有结局"));
    // 合成后端编的那一句（「量过 <路径>」）原样摆出来：窗口没自己拼。
    assert!(said.starts_with("量过 /srv/data"), "{said}");
    assert!(
        said.contains(&copy_core::copy_text(
            "rsFilewinSize.outcome.failed",
            &[("name", "refuse-me"), ("why", "")]
        )) && said.contains("这个路径读不到：PermissionDenied"),
        "被拒那一项没带原话：{said}"
    );
}

/// 这个窗口最近起的那一摞算大小的看板（「进度」表里那一行的）。
fn size_board(w: &crate::shell::FileWindow) -> SizeBoard {
    w.progress
        .jobs()
        .into_iter()
        .rev()
        .find_map(|j| match j.trip {
            crate::progress::Trip::Size { board, .. } => Some(board),
            _ => None,
        })
        .unwrap_or_default()
}
