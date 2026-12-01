//! **一帧落到哪**：本机那条流与本机后端转来的各台那几条同一处分派，分两层（两层是线程决定的，不是两份实现）：
//! - [`route`]：读的那一头就地交、从不阻塞的那几种（应答 · 测试连接 · 一组进度 · 本机的活卡成品 · 终端画面；测试连接 · 活卡 · 终端画面直接交会话流句柄）；
//!   有序的那几种回 [`Ordered`]。
//! - [`apply`]：有序的那几种交会话账（`session_book`）与内容收口（[`LineIntake`]），同一条流上的先后原样保留。
//!
//! 本机两条读循环调 [`route`]、经 `local_lines` 送 [`Ordered`]；收的那一头（`consume`）把别台转来的那一行解开、再调 [`route`]，两路都调 [`apply`]。

use super::*;
use crate::event_replay::EventReplay;
use crate::session_book::In as BookIn;
use cmd_wire::frame as wire;
use std::sync::Arc;

/// 有序的那几种：交会话账与内容收口，先后就是意义。
#[derive(Debug)]
pub(crate) enum Ordered {
    /// 本机后端转来的别台那条流上的一件（收的那一头按那台分到那一份收口）。
    Relayed(wire::Relayed),
    Line(wire::Line<crate::ui_contract::RecordBody>),
    SessionAdded(wire::SessionAdded),
    SessionPrimed(wire::SessionPrimed),
    SessionStatus(wire::SessionStatus),
    SessionLeft(wire::SessionLeft),
    Overflow(wire::Overflow),
    Changed(wire::Changed),
    SessionsReplayed(wire::SessionsReplayed),
    SessionFileGone(wire::SessionFileGone),
    SessionFileReread(wire::SessionFileReread),
    SessionRuns(wire::SessionRuns),
    SessionBranch(wire::SessionBranch),
    /// 本机那一本里变了的那几条（本机后端折好的，`session_seats`）。
    SessionSeats(wire::SessionSeats),
}

/// 第一层：就地交的那几种交掉（回 `None`），有序的那几种回 `Some`。`client` ＝ 这条连接的客户端（应答按 `id` 交回请求方）。
/// 只开在本机那条流上的那几种（测试连接 · 转来的别台）从别台来 ⇒ 照实说、丢；hello 只在接上那一刻来，流中间再来 ⇒ 照实说、丢。
pub(crate) fn route(
    origin: &crate::origin::Origin,
    client: Option<&crate::inbound_client::InboundClient>,
    frame: Frame,
) -> Option<Ordered> {
    let at = origin.to_string();
    let local = origin.is_local();
    match frame {
        Frame::Hello(_) => tracing::warn!("[{at}] 流中间来了 hello，丢掉"),
        Frame::Relayed(r) if local => return Some(Ordered::Relayed(r)),
        Frame::Relayed(r) => {
            tracing::warn!(
                "[{at}] 别台那条流上又套着一件转来的（{}），丢掉",
                r.machine()
            )
        }
        f @ (Frame::Reply(_) | Frame::Cancelled(_)) => match client {
            Some(c) => {
                resident_client::client::deliver_answer(c, f);
            }
            None => tracing::warn!("[{at}] 还没握手就来了应答，丢掉"),
        },
        // 测试连接在本机常驻后端里跑：那一格原样交会话流句柄（`probe-progress/<票>`，界面严格收）。
        Frame::Probe(p) if local => to_replay(|r| r.on_probe(&p.ticket, p.cell.to_string())),
        Frame::Probe(_) => {
            tracing::warn!("[{at}] 远端后端发来了只开在本机后端上的帧（测试连接），丢掉")
        }
        // 一组复制 · 删除 · 改权限的进度：按票交给订了它的那扇文件窗口（没人订就丢）。
        Frame::FilesBatch(b) => {
            let ticket = b.ticket.clone();
            crate::files_batch_relay::deliver(&ticket, body_without(&b, "ticket"))
        }
        // 本机的活卡成品（本机后端在这条连接的发件箱之后折好的那一处，`live_now`）原样交会话流句柄（`session-live-card`；不进内容通道）。
        // 别台的由本机后端折好、经 `relayed` 的 `live` 转来（收的那一头交）。原样的 op 两边都不再来。
        Frame::LiveNow(l) if local => to_replay(|r| r.on_live_now(origin, l)),
        Frame::LiveNow(_) => {
            tracing::warn!("[{at}] 别台流上来了一格本机才发的活卡成品，丢掉")
        }
        Frame::LiveCard(_) => {
            tracing::warn!("[{at}] 活卡原样来了（该是本机后端折好的成品），丢掉")
        }
        // 本机那一本里变了的那几条（本机后端折好、紧跟折进它的那一帧）：与会话帧同一条流上的先后。
        Frame::SessionSeats(s) if local => return Some(Ordered::SessionSeats(s)),
        Frame::SessionSeats(_) => {
            tracing::warn!("[{at}] 别台流上来了一格本机才发的会话成品，丢掉")
        }
        // 这条连接上的未读：本机后端折进那一条整条、紧跟着交（本机那一台 `session_seats` · 别台 `relayed` 的 `seats`），账照整条换；原样这一帧不另交。
        Frame::SessionUnread(_) => {}
        // 终端实时预览：一屏 / 收尾 ⇒ 交会话流句柄，订了这台 `terminal-screen/<票>` 的那条订阅收。
        Frame::TerminalScreen(s) => {
            to_replay(|r| r.on_terminal_screen(origin, &s.ticket, body_without(&s, "ticket")))
        }
        Frame::TerminalFollowEnd(e) => {
            to_replay(|r| r.on_terminal_screen(origin, &e.ticket, body_without(&e, "ticket")))
        }
        Frame::Line(l) => return Some(Ordered::Line(l)),
        Frame::SessionAdded(f) => return Some(Ordered::SessionAdded(f)),
        Frame::SessionPrimed(f) => return Some(Ordered::SessionPrimed(f)),
        Frame::SessionStatus(f) => return Some(Ordered::SessionStatus(f)),
        Frame::SessionLeft(f) => return Some(Ordered::SessionLeft(f)),
        Frame::Overflow(f) => return Some(Ordered::Overflow(f)),
        Frame::Changed(f) => return Some(Ordered::Changed(f)),
        Frame::SessionsReplayed(f) => return Some(Ordered::SessionsReplayed(f)),
        Frame::SessionFileGone(f) => return Some(Ordered::SessionFileGone(f)),
        Frame::SessionFileReread(f) => return Some(Ordered::SessionFileReread(f)),
        Frame::SessionRuns(f) => return Some(Ordered::SessionRuns(f)),
        Frame::SessionBranch(f) => return Some(Ordered::SessionBranch(f)),
    }
    None
}

/// 就地交的那几种（活卡 · 测试连接 · 终端画面）交进程里那一份会话流句柄；还没装 ⇒ 界面也还没在订，丢。
fn to_replay(f: impl FnOnce(&EventReplay)) {
    if let Some(r) = crate::event_replay::host() {
        f(&r);
    }
}

/// 帧体去掉一格（票）的文本：转交给订了那张票的订阅（格体由界面严格收）。
fn body_without<T: serde::Serialize>(body: &T, key: &str) -> String {
    let mut v = serde_json::to_value(body).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove(key);
    }
    v.to_string()
}

/// 第二层：有序的那一件交会话账与内容收口。
/// 会话离开（`session_left`）先冲残批：它说的「离开了」必须排在这个会话的行之后。
pub(crate) async fn apply(
    origin: &crate::origin::Origin,
    item: Ordered,
    intake: &mut LineIntake,
    replay: &Arc<EventReplay>,
) {
    let host_label = origin.to_string();
    let at = host_label.to_string();
    if matches!(item, Ordered::SessionLeft(_)) {
        intake.flush().await;
    }
    match item {
        // 转来的那一件由收的那一头按那台分走，不进某一台的收口。
        Ordered::Relayed(r) => tracing::warn!(
            "[{at}] 转来的一件（{}）落到了某一台的收口里，丢掉",
            r.machine()
        ),
        Ordered::Line(l) => {
            intake
                .line(JsonlLine {
                    session_id: l.session_id,
                    path: std::path::PathBuf::from(l.path),
                    seq: l.seq,
                    record: l.record,
                    cwd: l.cwd,
                    end: Some(l.byte_offset),
                    rid: l.rid,
                    catch_up: false,
                    cells: l.cells,
                })
                .await
        }
        Ordered::SessionAdded(meta) => {
            let sid = meta.sid.clone();
            tracing::info!("session-added: [{host_label}] sid={sid} → 成品交出口");
            told(at, Frame::SessionAdded(meta));
        }
        // 读完了：有记录文件就排旁路快照（队列按 sid 幂等）。
        Ordered::SessionPrimed(p) => intake.announced(&p.sid, p.path, p.lines),
        Ordered::SessionStatus(s) => {
            tracing::info!(
                "session-status: [{at}] sid={} life={:?} → 成品交出口",
                s.sid,
                s.face.life
            );
            told(at, Frame::SessionStatus(s));
        }
        Ordered::SessionLeft(s) => {
            // 内容流的边界：摘排队中的快照、给在途的打取消标记、续点作废；去向（`face.life`）原样交出口。
            let sid = &s.sid;
            tracing::info!("session-left: [{host_label}] sid={sid} → {:?}", s.face.life);
            intake.removed(sid);
            told(at, Frame::SessionLeft(s));
        }
        Ordered::Overflow(o) => on_overflow(origin, &o),
        Ordered::Changed(c) => {
            let topic = serde_json::to_value(c.topic())
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            replay.changed(origin, &topic, body_without(&c, "topic"));
        }
        Ordered::SessionsReplayed(r) => {
            tracing::info!("sessions-replayed: [{at}] 活会话清单报完了 → 成品交出口");
            told(at, Frame::SessionsReplayed(r));
        }
        Ordered::SessionFileGone(g) => {
            intake
                .notice(&g.session_id, &g.path, FileChange::Gone, &g.said.0, None)
                .await;
            told(at, Frame::SessionFileGone(g));
        }
        Ordered::SessionFileReread(r) => {
            let change = match r.why {
                wire::RereadWhy::Truncated => FileChange::Truncated,
                wire::RereadWhy::Rewritten => FileChange::Rewritten,
            };
            intake
                .notice(&r.session_id, &r.path, change, &r.said.0, Some(r.lines))
                .await;
            told(at, Frame::SessionFileReread(r));
        }
        Ordered::SessionRuns(runs) => told(at, Frame::SessionRuns(runs)),
        Ordered::SessionBranch(b) => crate::session_book::feed(BookIn::Branch {
            origin: origin.clone(),
            sid: b.sid,
            path: b.path,
            at: b.at,
            off: b.off,
            runs: b.runs,
            sum: b.sum,
        }),
        Ordered::SessionSeats(seats) => {
            crate::session_book::feed(BookIn::Seats { origin: at, seats })
        }
    }
}

/// 会话帧原样交会话账（交界面那一路；整条由那台后端折好的成品换，这一侧不折）。
fn told(origin: String, frame: Frame) {
    crate::session_book::feed(BookIn::Told { origin, frame });
}

/// 那台管道拥塞丢过帧：日志 ＋ 告诉用户（那台写的那一句原样带上，前面排机器名）。
/// 丢了会话状态那一类的，那台紧跟着在同一条连接上整份重报，这里不判、不重接。
fn on_overflow(origin: &crate::origin::Origin, o: &wire::Overflow) {
    tracing::warn!("stream_source [{origin}] overflow: {}", o.said.0);
    crate::ui_error::tell(crate::ui_error::UiError::Overflow {
        host: host_label(origin),
        said: o.said.0.clone(),
    });
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/shell/stream_source/frame_dispatch_shape.rs"]
mod frame_dispatch_shape;

#[cfg(test)]
#[path = "../../../../../tests/frontend/shell/stream_source/dispatch_handoff_tests.rs"]
mod dispatch_handoff_tests;
