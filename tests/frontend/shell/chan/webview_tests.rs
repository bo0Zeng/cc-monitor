//! 通道 · webview 那一侧（`chan/webview.rs`）的判据 —— 合成句柄 ＋ 真 `router::settle`。
//!
//! | 性质 | 判据 |
//! |---|---|
//! | 载荷原样（含非 UTF-8 字节），`origin` / `op` 原样到句柄 | [`payload_origin_and_op_reach_the_backend_verbatim`] |
//! | 第 1 跳超时 ⇒ `Hop{1 wait, Unknown, Overrun}` ＋ 句柄的撤单手柄被拨下 | [`a_backend_that_never_answers_is_bounded_by_left`] |
//! | 句柄的错误原样过线（不在这一跳改层） | [`backend_errors_pass_through_unchanged`] |
//! | 交回 webview 的失败形状 == 金标准（TS 那侧解的是同一份文件） | [`the_fail_shape_equals_the_golden_file_the_ts_side_decodes`] |
//! | 交回 webview 的失败带通道那一句（`chan::said`） | [`the_fail_carries_the_channel_sentence`] |
//! | 期限已过 ⇒ 不碰句柄，答 `Hop{0 write, NotSent, Overrun}` | [`an_expired_budget_never_reaches_the_backend`] |
//! | 能力事实里每个做不到的操作带本机后端写好的那一句，原样出 | [`every_unavailable_op_carries_the_backends_sentence_verbatim`] |
//! | 「能不能回落」的收拢 == 金标准（TS 那侧 `provablyNotSent` 判的是同一份文件） | [`the_fallback_rule_equals_the_golden_file_the_ts_side_judges`] |
//!
//! 买不到：真 Tauri IPC 那一跳（`#[tauri::command]` 的实参反序列化、`Response` 的字节交付）——
//! 那一跳要一个活的 webview，红线内起不来；这里证的是它之后的全部。

use super::super::router::Backends;
use super::super::wire::{
    Body, CallError, CancelToken, Cursor, HopFault, HopId, Item, Kind, Op, Origin, OursFault,
    PeerFault, Reach,
};
use super::{call_via, fail, offer_view, Fail};
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use std::sync::Mutex;
use std::time::Duration;

/// 句柄看见的一次 `call`：`(origin, op, payload, view, cancel)`。
type Seen = (
    String,
    String,
    Vec<u8>,
    Option<serde_json::Value>,
    CancelToken,
);

/// 合成句柄：按 `op` 演三种对端 —— 回声 · 永不回答 · 说「不行」。
#[derive(Default)]
struct Fake {
    seen: Mutex<Vec<Seen>>,
}

impl Backends for Fake {
    fn call(
        &self,
        origin: Origin,
        op: Op,
        payload: Body,
        view: Option<serde_json::Value>,
        _left: Duration,
        cancel: CancelToken,
    ) -> BoxFuture<'static, Result<Body, CallError>> {
        self.seen.lock().unwrap().push((
            origin.to_string(),
            op.0.clone(),
            payload.0.clone(),
            view,
            cancel,
        ));
        match op.0.as_str() {
            "echo" => Box::pin(async move { Ok(payload) }),
            "hang" => Box::pin(futures::future::pending()),
            "refuse" => Box::pin(async {
                Err(CallError::Peer {
                    why: PeerFault::Refused {
                        body: Body(br#"{"code":"no","said":"\xe4\xb8\x8d\xe8\xa1\x8c"}"#.to_vec()),
                    },
                })
            }),
            _ => Box::pin(async {
                Err(CallError::Hop {
                    at: HopId {
                        idx: 1,
                        tag: "open",
                    },
                    reach: Reach::NotSent,
                    why: HopFault::Unreachable,
                })
            }),
        }
    }

    fn subscribe(&self, _o: Origin, _k: Kind, _f: Option<Cursor>) -> BoxStream<'static, Item> {
        Box::pin(futures::stream::empty())
    }
}

#[tokio::test]
async fn payload_origin_and_op_reach_the_backend_verbatim() {
    let fake = Fake::default();
    // 含非 UTF-8 字节与 NUL：载荷在这一跳不许被当成文本。
    let payload = vec![0u8, 0xff, 0xfe, b'{', b'}', 0x80];
    let got = call_via(
        &fake,
        Origin::named("devbox"),
        "echo".into(),
        payload.clone(),
        Some(serde_json::json!({"omit": {"record": ["results.*.patch"]}})),
        Duration::from_secs(5),
    )
    .await
    .expect("回声句柄不该失败");
    assert_eq!(got.0, payload, "载荷在 webview 那一跳被改了字节");
    let seen = fake.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, "devbox", "origin 没原样到句柄");
    assert_eq!(seen[0].1, "echo", "op 没原样到句柄");
    assert_eq!(seen[0].2, payload, "句柄看见的载荷与发出的不同");
    assert_eq!(
        seen[0].3,
        Some(serde_json::json!({"omit": {"record": ["results.*.patch"]}})),
        "出口声明没原样到句柄"
    );
}

#[tokio::test]
async fn a_backend_that_never_answers_is_bounded_by_left() {
    let fake = Fake::default();
    let started = std::time::Instant::now();
    let err = call_via(
        &fake,
        Origin::named("<local>"),
        "hang".into(),
        Vec::new(),
        None,
        Duration::from_millis(80),
    )
    .await
    .expect_err("永不回答的句柄必须在 left 内被截断");
    assert_eq!(
        err,
        CallError::Hop {
            at: HopId {
                idx: 1,
                tag: "wait"
            },
            reach: Reach::Unknown,
            why: HopFault::Overrun,
        },
        "第 1 跳超时的形状不对（那张表：Hop{{1 wait, Unknown, Overrun}}）"
    );
    // 上界不是「永远」：给 80ms；句柄永不回答，没截断就等到兜底上限、撞这一道。
    assert!(started.elapsed() < guard_core::wall::CEILING, "没被截断");
    let seen = fake.seen.lock().unwrap();
    assert!(
        seen[0].4.is_cancelled(),
        "超时了却没拨句柄的撤单手柄 —— 对端撤活那一下（尽力）丢了"
    );
}

/// 主界面那一侧期限早已过（`left = 0`）⇒ 句柄一下都不碰（一个字节都不发）、回 `Hop{0 write, NotSent, Overrun}`；
/// 那一句照「已超时 · 未执行」由壳写（与别的失败同一条路）。
#[tokio::test]
async fn an_expired_budget_never_reaches_the_backend() {
    let fake = Fake::default();
    let err = call_via(
        &fake,
        Origin::named("devbox"),
        "echo".into(),
        b"{}".to_vec(),
        None,
        Duration::ZERO,
    )
    .await
    .expect_err("期限已过还回了成功");
    assert_eq!(
        err,
        CallError::Hop {
            at: HopId {
                idx: 0,
                tag: "write"
            },
            reach: Reach::NotSent,
            why: HopFault::Overrun,
        }
    );
    assert!(fake.seen.lock().unwrap().is_empty(), "期限已过还交给了句柄");
}

#[tokio::test]
async fn backend_errors_pass_through_unchanged() {
    let fake = Fake::default();
    let refused = call_via(
        &fake,
        Origin::named("devbox"),
        "refuse".into(),
        Vec::new(),
        None,
        Duration::from_secs(5),
    )
    .await
    .expect_err("说「不行」的句柄");
    assert!(
        matches!(
            refused,
            CallError::Peer {
                why: PeerFault::Refused { .. }
            }
        ),
        "对端的「不行」在这一跳被改了层：{refused:?}"
    );
    let unreachable = call_via(
        &fake,
        Origin::named("devbox"),
        "other".into(),
        Vec::new(),
        None,
        Duration::from_secs(5),
    )
    .await
    .expect_err("没有通道");
    assert_eq!(
        unreachable,
        CallError::Hop {
            at: HopId {
                idx: 1,
                tag: "open"
            },
            reach: Reach::NotSent,
            why: HopFault::Unreachable,
        }
    );
}

/// 金标准住址：TS 那侧（`tests/comms/inward/chan.vitest.ts`）读**同一份文件**解回三层 —— 两侧不各写一份字面量。
const GOLDEN: &str = "tests/__fixtures__/chan-webview-fail.golden.json";

#[test]
fn the_fail_shape_equals_the_golden_file_the_ts_side_decodes() {
    let cases: Vec<(&str, CallError)> = vec![
        (
            "hop",
            CallError::Hop {
                at: HopId {
                    idx: 1,
                    tag: "wait",
                },
                reach: Reach::Unknown,
                why: HopFault::Overrun,
            },
        ),
        (
            "unsupported",
            CallError::Peer {
                why: PeerFault::Unsupported,
            },
        ),
        (
            "refused",
            CallError::Peer {
                why: PeerFault::Refused {
                    body: Body(br#"{"code":"no"}"#.to_vec()),
                },
            },
        ),
        ("ours", OursFault::Misuse.into()),
    ];
    let mut got = serde_json::Map::new();
    for (name, e) in cases {
        got.insert(
            name.to_string(),
            wire_of(fail(&Origin::named("devbox"), "op", e)),
        );
    }
    let got = serde_json::Value::Object(got);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let want: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join(GOLDEN))
            .unwrap_or_else(|e| panic!("读不到 {GOLDEN}：{e}")),
    )
    .expect("金标准不是 JSON");
    assert_eq!(
        got, want,
        "交回 webview 的失败形状与金标准不同 —— TS 那侧按金标准解，两边会各说各的。\n\
         真改了线上形状就重打金标准，并同拍改 `src/comms/inward/chan.ts` 的解码"
    );
}

#[test]
fn a_blank_origin_never_reaches_a_backend() {
    // `chan_call` 用 `Origin::route` 那道闸挡空白名；这里钉那道闸对三种空白都说不。
    for blank in ["", " ", "\t"] {
        assert!(
            Origin::named(blank.to_string()).route("chan_call").is_err(),
            "空白名 {blank:?} 过了闸"
        );
    }
    let _ = OursFault::Misuse; // 挡下时回的那一层（见 `chan_call`）
}

// ════════════════════════════════════════════════════════════════════════════
// `subscribe` 那一半：流里的格在 webview 这一跳上的样子
//
// （`Item` 五个变体；「`Gap` 必须在流里的原位」）· `§3.3.0`「载荷是不透明字节」。
// ════════════════════════════════════════════════════════════════════════════

/// 金标准住址：TS 那侧（`tests/comms/inward/chan.vitest.ts`）读**同一份文件**解回 `Item` —— 两侧不各写一份字面量。
const ITEMS_GOLDEN: &str = "tests/__fixtures__/chan-webview-items.golden.json";

/// ★ S5（Rust 那一半）：每个 `Item` 变体交回 webview 的形状 == 金标准（体按 UTF-8 原样成字符串，不解析）。
#[test]
fn the_item_shapes_equal_the_golden_file_the_ts_side_decodes() {
    use super::{webview_item, Delivery};
    use crate::chan::wire::By;
    let items = vec![
        Item::Frame {
            seq: 7,
            body: Body(br#"{"line":{"x":1}}"#.to_vec()),
        },
        Item::Gap {
            from_seq: 8,
            to_seq: Some(12),
        },
        // 知道丢了、不知道丢到哪
        Item::Gap {
            from_seq: 13,
            to_seq: None,
        },
        Item::Unseen {
            at: HopId {
                idx: 1,
                tag: "open",
            },
            why: HopFault::Unreachable,
        },
        Item::Seen { from: None },
        Item::Seen {
            from: Some(Cursor(vec![1, 2])),
        },
        Item::Closed {
            by: By::Peer(Body(br#"{"code":"no-such-stream"}"#.to_vec())),
        },
        Item::Closed {
            by: By::Ours(OursFault::Broken),
        },
    ];
    let got = serde_json::to_value(Delivery {
        sub: 3,
        items: items.into_iter().map(webview_item).collect(),
    })
    .expect("可序列化");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let want: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join(ITEMS_GOLDEN))
            .unwrap_or_else(|e| panic!("读不到 {ITEMS_GOLDEN}：{e}")),
    )
    .expect("金标准不是 JSON");
    assert_eq!(
        got,
        want,
        "交回 webview 的格与金标准不同 —— TS 那侧按金标准解，两边会各说各的。现打：\n{}",
        serde_json::to_string_pretty(&got).unwrap()
    );
}

/// ★ S5：体不是 UTF-8（这一跳是文本，过不来）⇒ 那一格换成 `Closed{Ours(Broken)}`，不猜、不有损替换。
#[test]
fn a_body_that_is_not_utf8_becomes_broken_not_lossy() {
    use super::{webview_item, WebviewItem};
    use crate::chan::wire::By;
    for i in [
        Item::Frame {
            seq: 0,
            body: Body(vec![0xff, 0xfe]),
        },
        Item::Closed {
            by: By::Peer(Body(vec![0xc3])),
        },
    ] {
        assert_eq!(
            webview_item(i),
            WebviewItem::ClosedByOurs {
                why: OursFault::Broken
            }
        );
    }
}

/// ★★**F14 那条「能不能证明没发出去」的规则两份实现对拍**：Rust `backend_route::provably_not_sent`
/// == TS `ipc/chan-caller.ts::provablyNotSent`，跨语言金样 `tests/__fixtures__/reach-collapse.golden.json`。
///
/// 守的要求：（面 A「断开时怎么办」）与 `backend_route` 头注那条分界线逐字
/// 「**能不能证明这条命令根本没发出去**」——
/// 同一条规则在 TS 那一侧另有一份（`src/frontend/ui/ipc/chan-caller.ts::provablyNotSent`，读的是 webview 这一跳上线后的分层错误，不是 inbound 的枚举）。
/// 两份一漂，后果就是 F14 记的那一形：一次「后端已键入但应答超时」被判成可回落 ⇒ 载荷第二次键入正在跑的 claude。
///
/// 异源：本侧把 inbound 的**每一种**失败（外加「没有控制通道」）经生产的 `layer_call_error` / `layer_no_channel`
/// 分层、经生产的 [`fail`] 序列化成 webview 那一跳的线上形状，「没发出去」取自生产的 `provably_not_sent`
/// —— 产出 == 金样；TS 那侧用生产的 `decodeFail` 解同一份、`provablyNotSent` 判。
#[test]
fn the_fallback_rule_equals_the_golden_file_the_ts_side_judges() {
    use crate::backend_route::{layer_call_error, layer_no_channel, provably_not_sent};
    use crate::inbound_client::CallError as Inbound;
    let cases: Vec<(&str, Inbound)> = vec![
        (
            "unsupported",
            Inbound::Unsupported {
                cmd: "kill".into(),
                offered: vec![],
            },
        ),
        ("too_many_pending", Inbound::TooManyPending),
        ("disconnected", Inbound::Disconnected),
        (
            "timeout",
            Inbound::Timeout {
                after: Duration::from_secs(10),
                withdraw: crate::chan::wire::Withdraw::Asked,
            },
        ),
        ("cancelled", Inbound::Cancelled),
        (
            "remote_refused",
            Inbound::Remote(cmd_wire::failed::Failed {
                code: "wrong_owner".into(),
                said: "m".into(),
                detail: String::new(),
                data: None,
            }),
        ),
    ];
    let mut rows = vec![serde_json::json!({
        "case": "no_channel",
        "fail": wire_of(fail(&Origin::named("devbox"), "op", layer_no_channel(1))),
        // `client_for` 回 None ⇒ `backend_route::no_channel`（一个字节都没发）。
        "provablyNotSent": true,
    })];
    for (name, e) in cases {
        let error = layer_call_error(&e, 1).error;
        let not_sent = provably_not_sent(&error);
        rows.push(serde_json::json!({
            "case": name,
            "fail": wire_of(fail(&Origin::named("devbox"), "op", error)),
            "provablyNotSent": not_sent,
        }));
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let golden: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("tests/__fixtures__/reach-collapse.golden.json"))
            .expect("读不到 reach-collapse 金样"),
    )
    .expect("金样不是 JSON");
    assert_eq!(
        serde_json::Value::Array(rows),
        golden["rows"],
        "Rust 那条「能不能回落」的收拢与金样对不上 —— TS 那侧（`provablyNotSent`）按金样判，两份会各说各的。\n\
         真改了规则就重打金样，并同拍改 `src/frontend/ui/ipc/chan-caller.ts::provablyNotSent`"
    );
}

/// 交回 webview 的失败去掉「那一句」与「复制详情」两格（详情带时刻；那一句随文案表变，[`the_fail_carries_the_channel_sentence`] 另判），金样只收线上形状。
/// 详情每一层都必须非空（有详情才出按钮，通道这一跳的失败都该有）。
fn wire_of(f: Fail) -> serde_json::Value {
    let mut v = serde_json::to_value(f).expect("可序列化");
    let o = v.as_object_mut().expect("失败是一个对象");
    o.remove("said").expect("失败交回 webview 必须带 said");
    let detail = o
        .remove("detail")
        .and_then(|d| d.as_str().map(str::to_string))
        .expect("失败交回 webview 必须带 detail");
    assert!(
        !detail.trim().is_empty() || v["err"] == "Refused",
        "detail 是空的：{v}"
    );
    v
}

/// 交回主界面的失败带着通道那一句（`chan::said`，全产品一份），称呼的是问的那台。
#[test]
fn the_fail_carries_the_channel_sentence() {
    let cases: Vec<CallError> = vec![
        CallError::Hop {
            at: HopId {
                idx: 1,
                tag: "wait",
            },
            reach: Reach::Unknown,
            why: HopFault::Overrun,
        },
        CallError::Peer {
            why: PeerFault::Refused {
                body: Body(r#"{"code":"no","said":"不行"}"#.as_bytes().to_vec()),
            },
        },
        OursFault::Broken.into(),
    ];
    for origin in [Origin::named("devbox"), Origin::local()] {
        for e in &cases {
            let want = super::super::said::said(e, &origin);
            let got = serde_json::to_value(fail(&origin, "op", e.clone())).expect("可序列化");
            assert!(!want.trim().is_empty(), "{e:?}");
            assert_eq!(got["said"], want, "{e:?} @ {}", origin);
        }
    }
}

#[test]
fn every_unavailable_op_carries_the_backends_sentence_verbatim() {
    let gap = |op: &str, code: &str, said: &str| cmd_wire::frame::Unavailable {
        command: op.into(),
        code: code.into(),
        said: said.into(),
    };
    let offer = super::super::wire::Offer::new(
        ["a", "b", "free"].map(String::from).to_vec(),
        vec![
            gap("a", "no_tmux", "后端写的第一句"),
            gap("b", "odd_new_code", "后端写的第二句"),
        ],
    );
    let v = offer_view(&offer);
    assert_eq!(
        v.unavailable,
        [
            ("a".into(), "no_tmux".into(), "后端写的第一句".into()),
            ("b".into(), "odd_new_code".into(), "后端写的第二句".into()),
        ]
    );
}

// ════════════════════════════════════════════════════════════════════════════
// 「流」：一条流一条 Channel（合成句柄 ＋ 假 Channel）
// ════════════════════════════════════════════════════════════════════════════

/// 句柄那一侧：开 `ok` ⇒ 造一对、自己留一端（`far`），交另一端；开 `refuse` ⇒ 说不行。
#[derive(Default)]
struct StreamFake {
    far: Mutex<Option<super::super::wire::StreamEnd>>,
}

impl Backends for StreamFake {
    fn call(
        &self,
        _o: Origin,
        _op: Op,
        _p: Body,
        _v: Option<serde_json::Value>,
        _l: Duration,
        _c: CancelToken,
    ) -> BoxFuture<'static, Result<Body, CallError>> {
        Box::pin(async { Err(OursFault::Misuse.into()) })
    }
    fn subscribe(&self, _o: Origin, _k: Kind, _f: Option<Cursor>) -> BoxStream<'static, Item> {
        Box::pin(futures::stream::empty())
    }
    fn stream(
        &self,
        _o: Origin,
        op: Op,
        _p: Body,
        _l: Duration,
        _c: CancelToken,
    ) -> BoxFuture<'static, Result<super::super::wire::StreamEnd, CallError>> {
        if op.0 == "refuse" {
            return Box::pin(async {
                Err(CallError::Peer {
                    why: PeerFault::Refused {
                        body: Body(br#"{"code":"no_screen","said":"x","detail":""}"#.to_vec()),
                    },
                })
            });
        }
        let (mine, theirs) = super::super::wire::pair(1 << 16);
        *self.far.lock().unwrap() = Some(mine);
        Box::pin(async move { Ok(theirs) })
    }
}

/// 假 Channel：收到的每条消息记下，另经一根管子交给判据等。
fn fake_channel() -> (
    std::sync::Arc<dyn Fn(super::ToView) -> bool + Send + Sync>,
    tokio::sync::mpsc::UnboundedReceiver<super::ToView>,
) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    (std::sync::Arc::new(move |m| tx.send(m).is_ok()), rx)
}

async fn msg(rx: &mut tokio::sync::mpsc::UnboundedReceiver<super::ToView>) -> super::ToView {
    tokio::time::timeout(guard_core::wall::CEILING, rx.recv())
        .await
        .expect("兜底上限内 Channel 上来了一条")
        .expect("Channel 那头没了")
}

fn credit_of(m: &super::ToView) -> u64 {
    match m {
        super::ToView::Said(v) => v["credit"]
            .as_u64()
            .unwrap_or_else(|| panic!("该是额度：{v}")),
        other => panic!("该是额度：{other:?}"),
    }
}

#[tokio::test]
async fn a_stream_opens_with_a_credit_and_carries_bytes_both_ways_on_one_channel() {
    let fake = StreamFake::default();
    let (send, mut rx) = fake_channel();
    super::stream_via(
        &fake,
        "main",
        Origin::local(),
        "ok".into(),
        b"{}".to_vec(),
        Duration::from_secs(5),
        1024,
        7,
        send,
    )
    .await
    .expect("开成");
    let granted = credit_of(&msg(&mut rx).await);
    assert!(granted > 0, "头一条是给 webview 的额度");
    let mut far = fake.far.lock().unwrap().take().unwrap();
    // webview → 句柄。
    super::stream_bytes("main", 7, b"up".to_vec());
    assert_eq!(
        far.rx.recv().await,
        Some(super::super::wire::Piece::Bytes(Body(b"up".to_vec())))
    );
    // 句柄 → webview（额度 1024 之内）。
    far.tx.send(Body(b"down".to_vec())).await.unwrap();
    assert_eq!(
        msg(&mut rx).await,
        super::ToView::Bytes(b"down".to_vec()),
        "字节原样，不过 JSON"
    );
    // webview 写来的 2 字节读走了 ⇒ 还 webview 2 字节额度（同一条 Channel 上）。
    assert_eq!(credit_of(&msg(&mut rx).await), 2, "读走多少还多少");
    // webview 给的额度到得了这一份 `Flows`：一开始给的 1024 用掉 4，再给 0 之外的也照收（不越界、不关）。
    super::stream_credit("main", 7, 1);
    far.tx.shut(Ok(()));
    assert_eq!(
        msg(&mut rx).await,
        super::ToView::Said(serde_json::json!({ "end": null })),
        "句柄好好关 ⇒ 恰好一条好好关了"
    );
    assert!(rx.try_recv().is_err(), "之后再没有");
}

#[tokio::test]
async fn a_stream_ended_with_a_reason_says_it_with_the_fail_shape() {
    let fake = StreamFake::default();
    let (send, mut rx) = fake_channel();
    super::stream_via(
        &fake,
        "main",
        Origin::local(),
        "ok".into(),
        b"{}".to_vec(),
        Duration::from_secs(5),
        1024,
        8,
        send,
    )
    .await
    .expect("开成");
    credit_of(&msg(&mut rx).await);
    let far = fake.far.lock().unwrap().take().unwrap();
    far.tx.shut(Err(OursFault::Broken.into()));
    let super::ToView::Said(m) = msg(&mut rx).await else {
        panic!("结束该是那一小段 JSON");
    };
    let fail = &m["end"];
    assert_eq!(fail["err"], serde_json::json!({"Ours": "Broken"}), "{fail}");
    assert!(fail["said"].as_str().is_some_and(|s| !s.is_empty()));
}

#[tokio::test]
async fn the_webview_closing_its_stream_reaches_the_backend() {
    let fake = StreamFake::default();
    let (send, mut rx) = fake_channel();
    super::stream_via(
        &fake,
        "main",
        Origin::local(),
        "ok".into(),
        b"{}".to_vec(),
        Duration::from_secs(5),
        1024,
        9,
        send,
    )
    .await
    .expect("开成");
    credit_of(&msg(&mut rx).await);
    let mut far = fake.far.lock().unwrap().take().unwrap();
    super::stream_shut("main", 9, true);
    assert_eq!(
        far.rx.recv().await,
        Some(super::super::wire::Piece::End(Ok(())))
    );
}

#[tokio::test]
async fn a_refused_stream_comes_back_as_a_fail_with_the_refusal_body() {
    let fake = StreamFake::default();
    let (send, _rx) = fake_channel();
    let f = super::stream_via(
        &fake,
        "main",
        Origin::local(),
        "refuse".into(),
        b"{}".to_vec(),
        Duration::from_secs(5),
        1024,
        10,
        send,
    )
    .await
    .expect_err("拒了");
    let v = serde_json::to_value(&f).unwrap();
    assert_eq!(v["err"], serde_json::json!("Refused"));
    let body: Vec<u8> = serde_json::from_value(v["body"].clone()).unwrap();
    assert_eq!(
        body,
        br#"{"code":"no_screen","said":"x","detail":""}"#.to_vec()
    );
}

#[tokio::test]
async fn a_gone_webview_takes_its_streams_with_it() {
    let fake = StreamFake::default();
    let (send, mut rx) = fake_channel();
    super::stream_via(
        &fake,
        "gone-win",
        Origin::local(),
        "ok".into(),
        b"{}".to_vec(),
        Duration::from_secs(5),
        1024,
        11,
        send,
    )
    .await
    .expect("开成");
    credit_of(&msg(&mut rx).await);
    let mut far = fake.far.lock().unwrap().take().unwrap();
    super::drop_streams("gone-win");
    assert!(
        matches!(
            far.rx.recv().await,
            Some(super::super::wire::Piece::End(Err(CallError::Hop { .. })))
        ),
        "页面没了 ⇒ 句柄那头恰好收一次「断了」"
    );
}

#[tokio::test]
async fn reopening_the_same_id_routes_to_the_new_stream_and_the_old_one_cannot_unhook_it() {
    let fake = StreamFake::default();
    let (send_a, mut rx_a) = fake_channel();
    super::stream_via(
        &fake,
        "re",
        Origin::local(),
        "ok".into(),
        b"{}".to_vec(),
        Duration::from_secs(5),
        1024,
        12,
        send_a,
    )
    .await
    .expect("开成 A");
    credit_of(&msg(&mut rx_a).await);
    let mut far_a = fake.far.lock().unwrap().take().unwrap();
    let (send_b, mut rx_b) = fake_channel();
    super::stream_via(
        &fake,
        "re",
        Origin::local(),
        "ok".into(),
        b"{}".to_vec(),
        Duration::from_secs(5),
        1024,
        12,
        send_b,
    )
    .await
    .expect("开成 B");
    credit_of(&msg(&mut rx_b).await);
    let mut far_b = fake.far.lock().unwrap().take().unwrap();
    assert!(
        matches!(
            far_a.rx.recv().await,
            Some(super::super::wire::Piece::End(Err(_)))
        ),
        "旧的那条被顶掉"
    );
    // 旧那条往 webview 说结束（它的介质那一下）：不许把新那一格摘掉。
    assert!(super::take_own(&("re".to_string(), 12), 0).is_none());
    super::stream_bytes("re", 12, b"to-b".to_vec());
    assert_eq!(
        far_b.rx.recv().await,
        Some(super::super::wire::Piece::Bytes(Body(b"to-b".to_vec()))),
        "同一个编号的字节到新那条"
    );
}
