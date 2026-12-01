//! 命令栏「上传」那颗按钮的判据（直接弹系统选文件框）。
//!
//! - 🔴 **挂载那一跳在执行链上**：真跑 `frame_body` ＋ 命令栏，合成一次点击点在画出来的「上传」上 ⇒ 选择框被问；
//!   选到的那一份走拖入那一条（真回环 ＋ 合成本机后端上逐步读回：一组寻址本机的 `files-batch-run`、同名那一问在帧里 ⇒
//!   冲突框照摆、人答覆盖 ⇒ 同一张票交 `files-batch-answer`；窗口自己一次 `files-stat` 都不问、一次提交都不发）。
//!
//! ⚠ 买不到：真弹框（选择框是注入的假的）；真图形会话上的一次真点击（这里是合成事件）。

use super::*;

/// 假选择框：恒答那一份本机文件。
struct One(std::path::PathBuf);

impl crate::picker::Picker for One {
    fn pick(&self, _kind: crate::picker::PickKind) -> crate::picker::PickFuture {
        let p = self.0.clone();
        Box::pin(async move { Some(vec![p]) })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clicking_upload_picks_a_file_and_runs_the_drop_path_over_the_channel() {
    use crate::copy::testing::rects_of;
    let (mut w, log) = crate::transfer::tests::one_line_window_with(Default::default(), true);
    let machine = w.source.label();
    let local = std::env::temp_dir().join(format!("ccm-f7c-upbtn-{}", std::process::id()));
    w.picker = std::sync::Arc::new(One(local.clone()));
    let ctx = egui::Context::default();
    let painted = |w: &mut crate::shell::FileWindow, ev: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events: ev,
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| crate::chrome::testing::pane_with_chrome(ui, w));
        let p = crate::copy::testing::text_in_frame(&out);
        out.drop_without_applying_deltas();
        p
    };
    // ① 第一帧：命令栏上那颗「上传」画出来了。
    let first = painted(&mut w, Vec::new());
    let at = rects_of(&first, UPLOAD_LABEL.as_str());
    assert_eq!(at.len(), 1, "命令栏上「上传」不是恰好一颗：{at:?}");
    // ② 点它 ⇒ 系统选文件框（注入的）答那一份 ⇒ 下一帧接上、走拖入那一条。
    let _ = painted(&mut w, crate::rows::testing::click_at(at[0].center()));
    let asking = tokio::time::timeout(guard_core::wall::CEILING, async {
        loop {
            let ask = w.my_trips().into_iter().find_map(|j| match j.trip {
                crate::progress::Trip::Batch { board, .. } if board.is_asking() => Some(board),
                _ => None,
            });
            if let Some(b) = ask {
                return b;
            }
            let _ = painted(&mut w, Vec::new());
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("同名那一问没摆出来 —— 没走拖入那一条");
    assert_eq!(
        asking.asking(),
        Some(crate::transfer::tests::said_ask()),
        "冲突框摆的不是帧里那一问"
    );
    assert!(asking.answer(Some(cmd_wire::files::batch::Decide::Overwrite), false));
    use crate::transfer::tests::{CMD_ANSWER, CMD_RUN};
    let sent = |log: &std::sync::Mutex<Vec<(String, String, serde_json::Value)>>| -> Vec<(String, serde_json::Value)> {
        log.lock()
            .unwrap()
            .iter()
            .filter(|(_, s, _)| s.starts_with("files-batch") || s.starts_with("transfer") || s.starts_with("files-commit") || s == "files-stat")
            .map(|(o, s, v)| (format!("{o} {s}"), v.clone()))
            .collect()
    };
    tokio::time::timeout(guard_core::wall::CEILING, async {
        while sent(&log).len() < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("答完冲突框没交答");
    let got = sent(&log);
    let local_s = local.to_string_lossy().into_owned();
    assert_eq!(
        got.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>(),
        [
            format!("{} {CMD_RUN}", cmd_wire::LOCAL),
            format!("{} {CMD_ANSWER}", cmd_wire::LOCAL)
        ],
        "窗口不再自己探同名、不提交：一组一条交本机后端，答过冲突框交一条答"
    );
    assert_eq!(
        got[0].1["job"],
        serde_json::json!({
            "machine": machine,
            "order": { "cmd": "transfer-copy", "args": {
                "from": cmd_wire::LOCAL, "to": machine, "items": [{"path": local_s}], "to_dir": "/srv",
            }},
        })
    );
    assert_eq!(
        got[1].1,
        serde_json::json!({ "ticket": got[0].1["ticket"], "answer": "overwrite" }),
        "答没带同一张票"
    );
}
