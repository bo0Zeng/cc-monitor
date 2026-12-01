//! 名单台：新连接没带过此刻那份 ⇒ 报一次、带过 ⇒ 不报 · 名单没变不报 · 连着改几次只报到最新那份、按序 · 报失败不记成已报 · 应答 `from[]` 交宿主 ·
//! 读清单的宿主交回手上那份（attach 行与报的那一问同一个读法）。替身后端只认 `stream-watch`。
use super::*;
use crate::client::{park, BackendHello};
use tokio::io::AsyncBufReadExt;

fn hello() -> BackendHello {
    let shape = |c: &str| cmd_wire::shapes::shape_of(c).expect("typed 命令");
    crate::attach::Hello::parse(&format!(
        r#"{{"kind":"hello","build_id":"b","host_arch":"x86_64","commands":["cancel","stream-watch"],"shapes":{{"cancel":"{}","stream-watch":"{}"}}}}"#,
        shape("cancel"),
        shape("stream-watch")
    ))
    .expect("hello")
    .witness()
}

/// 替身那一头收到的每一问的入参；`froms` ＝ 每答一次取一份（没有 ⇒ 空）；`hold` 有值 ⇒ 每答之前等一个放行；
/// `fails` ＝ 头几问答失败。
#[derive(Default)]
struct Peer {
    asks: Mutex<Vec<serde_json::Value>>,
    froms: Mutex<Vec<serde_json::Value>>,
    hold: Option<Arc<Notify>>,
    fails: Mutex<usize>,
}

/// 一条替身连接：答 `stream-watch`（交回 `from`）。
fn link(peer: &Arc<Peer>) -> Arc<InboundClient> {
    let (mine, theirs) = tokio::io::duplex(64 * 1024);
    let client = park(mine).into_client(hello());
    let (c, p) = (Arc::clone(&client), Arc::clone(peer));
    tokio::spawn(async move {
        let mut r = tokio::io::BufReader::new(theirs);
        let mut line = String::new();
        while r.read_line(&mut line).await.unwrap_or(0) > 0 {
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            line.clear();
            if v["cmd"] != "stream-watch" {
                continue;
            }
            p.asks.lock().unwrap().push(v["args"].clone());
            if let Some(h) = &p.hold {
                h.notified().await;
            }
            let failed = {
                let mut n = p.fails.lock().unwrap();
                let failed = *n > 0;
                *n = n.saturating_sub(1);
                failed
            };
            if failed {
                c.route_reply(
                    v["id"].as_str().unwrap(),
                    false,
                    Some("internal".into()),
                    None,
                    None,
                    None,
                );
                continue;
            }
            let from = {
                let mut f = p.froms.lock().unwrap();
                if f.is_empty() {
                    serde_json::json!([])
                } else {
                    f.remove(0)
                }
            };
            c.route_reply(
                v["id"].as_str().unwrap(),
                true,
                None,
                None,
                None,
                Some(serde_json::json!({ "from": from })),
            );
        }
    });
    client
}

fn set(xs: &[&str]) -> BTreeSet<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

fn sids(a: &serde_json::Value) -> serde_json::Value {
    a["sids"].clone()
}

/// 让发送任务 · 替身那一头跑完手上的（单线程运行时：数圈数，不看钟）。
async fn settle() {
    for _ in 0..256 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_new_link_is_told_only_what_its_attach_line_did_not_carry() {
    let peer = Arc::new(Peer::default());
    let desk = Desk::new(|_| vec![], |_| {});
    desk.set(set(&["s1"]), set(&[]));
    // 没有 attach 行的载体（stdio）：接上即报。
    desk.up(&link(&peer), None);
    settle().await;
    assert_eq!(peer.asks.lock().unwrap().len(), 1);
    assert_eq!(
        sids(&peer.asks.lock().unwrap()[0]),
        serde_json::json!(["s1"])
    );
    // 名单没变、连接没换 ⇒ 不报。
    desk.set(set(&["s1"]), set(&[]));
    settle().await;
    assert_eq!(peer.asks.lock().unwrap().len(), 1, "没变不报");
    // 新连接的 attach 行带过此刻那份 ⇒ 不报。
    let carried = desk.ask_for_attach();
    assert_eq!(carried.sids, vec!["s1".to_string()]);
    desk.up(&link(&peer), Some(&carried));
    settle().await;
    assert_eq!(peer.asks.lock().unwrap().len(), 1, "attach 行带过的不再问");
    // 握手中名单变了（attach 行写出之后、接上之前）⇒ 接上后补报一次、是最新那份。
    let carried = desk.ask_for_attach();
    desk.set(set(&["s1", "s2"]), set(&[]));
    desk.up(&link(&peer), Some(&carried));
    settle().await;
    let asks = peer.asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 2, "{asks:?}");
    assert_eq!(sids(&asks[1]), serde_json::json!(["s1", "s2"]));
}

/// 连着改三次、第一问还没答 ⇒ 至多再报一次、是最新那份；按序（同一台只一个发送任务）。
#[tokio::test(start_paused = true)]
async fn quick_changes_end_on_the_latest_and_never_overtake() {
    let gate = Arc::new(Notify::new());
    let peer = Arc::new(Peer {
        hold: Some(Arc::clone(&gate)),
        ..Default::default()
    });
    let desk = Desk::new(|_| vec![], |_| {});
    desk.up(&link(&peer), None);
    settle().await;
    assert_eq!(peer.asks.lock().unwrap().len(), 1, "接上即报（空名单）");
    desk.set(set(&["a"]), set(&[]));
    desk.set(set(&["a", "b"]), set(&[]));
    desk.set(set(&["a", "b", "c"]), set(&[]));
    settle().await;
    assert_eq!(
        peer.asks.lock().unwrap().len(),
        1,
        "第一问没答之前不发第二问"
    );
    gate.notify_one();
    settle().await;
    gate.notify_one();
    settle().await;
    let asks = peer.asks.lock().unwrap().clone();
    assert_eq!(
        asks.iter().map(sids).collect::<Vec<_>>(),
        vec![serde_json::json!([]), serde_json::json!(["a", "b", "c"])],
        "中间那几份不发"
    );
}

/// 报失败一次 ⇒ 不记成已报：同一份再要报（`set_and_hear`）照样再问一次、交回那一趟的 `from[]`；报成了才记上。
#[tokio::test(start_paused = true)]
async fn a_failed_report_is_not_counted_as_told() {
    let peer = Arc::new(Peer {
        fails: Mutex::new(1),
        ..Default::default()
    });
    peer.froms
        .lock()
        .unwrap()
        .push(serde_json::json!([{ "sid": "a", "path": "/p/a.jsonl", "seq": 3 }]));
    let desk = Desk::new(|_| vec![], |_| {});
    desk.set(set(&["a"]), set(&[]));
    desk.up(&link(&peer), None);
    settle().await;
    assert_eq!(peer.asks.lock().unwrap().len(), 1, "接上即报，这一问答失败");
    let heard = desk.set_and_hear(set(&["a"]), set(&[]));
    settle().await;
    let asks = peer.asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 2, "报失败的那份没记成已报：再报一次");
    assert_eq!(sids(&asks[1]), serde_json::json!(["a"]));
    assert_eq!(
        heard.await.unwrap(),
        vec![WatchFrom {
            sid: "a".into(),
            path: "/p/a.jsonl".into(),
            seq: 3
        }]
    );
    let again = desk.set_and_hear(set(&["a"]), set(&[]));
    settle().await;
    assert_eq!(again.await.unwrap(), vec![]);
    assert_eq!(peer.asks.lock().unwrap().len(), 2, "报成了的不再问");
}

/// 报的途中换了连接 ⇒ 旧那条报成了不算新那条知道：新那条照样报一次。
#[tokio::test(start_paused = true)]
async fn a_report_answered_on_the_old_link_does_not_count_for_the_new_one() {
    let gate = Arc::new(Notify::new());
    let old = Arc::new(Peer {
        hold: Some(Arc::clone(&gate)),
        ..Default::default()
    });
    let new = Arc::new(Peer::default());
    let desk = Desk::new(|_| vec![], |_| {});
    desk.set(set(&["a"]), set(&[]));
    desk.up(&link(&old), None);
    settle().await;
    assert_eq!(old.asks.lock().unwrap().len(), 1, "旧那条的那一问还没答");
    let new_link = link(&new);
    desk.up(&new_link, None);
    gate.notify_one();
    settle().await;
    let asks = new.asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 1, "新那条没带过名单：照样报");
    assert_eq!(sids(&asks[0]), serde_json::json!(["a"]));
}

/// 应答里的 `from[]` 原样交宿主；空的不交。
#[tokio::test(start_paused = true)]
async fn the_from_rows_go_to_the_host() {
    let peer = Arc::new(Peer::default());
    peer.froms
        .lock()
        .unwrap()
        .push(serde_json::json!([{ "sid": "a", "path": "/p/a.jsonl", "seq": 7 }]));
    let got: Arc<Mutex<Vec<Vec<WatchFrom>>>> = Arc::default();
    let g = Arc::clone(&got);
    let desk = Desk::new(|_| vec![], move |rows| g.lock().unwrap().push(rows));
    desk.set(set(&["a"]), set(&[]));
    desk.up(&link(&peer), None);
    settle().await;
    desk.set(set(&["a", "b"]), set(&[]));
    settle().await;
    assert_eq!(peer.asks.lock().unwrap().len(), 2);
    assert_eq!(
        *got.lock().unwrap(),
        vec![vec![WatchFrom {
            sid: "a".into(),
            path: "/p/a.jsonl".into(),
            seq: 7
        }]],
        "第二问答的是空的：不交"
    );
}

/// attach 行只带在看的 id：读清单的宿主手上有清单 ⇒ 接上之后（attach 行带过同一份名单）当场经 `stream-watch` 整份报一次，
/// 带上各条手上那份（读在那一刻）；不读的宿主、名单跟 attach 行带的一样 ⇒ 不报。
#[tokio::test(start_paused = true)]
async fn the_attach_line_carries_only_ids_and_held_lists_follow_on_the_link() {
    let peer = Arc::new(Peer::default());
    let desk = Desk::new(
        |sids| {
            sids.iter()
                .map(|s| BranchHeld {
                    sid: s.clone(),
                    path: Some(format!("/p/{s}.jsonl")),
                    at: 12,
                    sum: Some("00ff".into()),
                })
                .collect()
        },
        |_| {},
    );
    desk.set(set(&["a"]), set(&[]));
    let carried = desk.ask_for_attach();
    assert_eq!(carried.sids, vec!["a".to_string()]);
    assert!(
        carried.branch.is_empty() && carried.kept.is_empty(),
        "{carried:?}"
    );
    desk.up(&link(&peer), Some(&carried));
    settle().await;
    let asks = peer.asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 1, "手上有清单 ⇒ 接上就报：{asks:?}");
    assert_eq!(
        asks[0]["branch"],
        serde_json::json!([{ "sid": "a", "path": "/p/a.jsonl", "at": 12, "sum": "00ff" }])
    );
    let bare_peer = Arc::new(Peer::default());
    let bare = Desk::new(|_| vec![], |_| {});
    bare.set(set(&["a"]), set(&[]));
    let carried = bare.ask_for_attach();
    bare.up(&link(&bare_peer), Some(&carried));
    settle().await;
    assert!(
        bare_peer.asks.lock().unwrap().is_empty(),
        "只有名单、跟 attach 行带的一样 ⇒ 不报"
    );
    assert_eq!(
        serde_json::to_value(BranchHeld {
            sid: "b".into(),
            ..Default::default()
        })
        .unwrap(),
        serde_json::json!({ "sid": "b", "at": 0 })
    );
}

/// 手上留着的不在 attach 行里：接上之后经 `stream-watch` 报（名单跟 attach 行带的一样也报）；只它变了也重报一次。
#[tokio::test(start_paused = true)]
async fn what_is_kept_follows_on_the_link_and_a_change_in_it_alone_reports_again() {
    let peer = Arc::new(Peer::default());
    let desk = Desk::new(|_| vec![], |_| {});
    desk.set(set(&["a"]), set(&["x"]));
    let carried = desk.ask_for_attach();
    assert!(carried.kept.is_empty(), "{carried:?}");
    desk.up(&link(&peer), Some(&carried));
    settle().await;
    desk.set(set(&["a"]), set(&["x"]));
    settle().await;
    desk.set(set(&["a"]), set(&["x", "y"]));
    settle().await;
    let asks = peer.asks.lock().unwrap().clone();
    assert_eq!(
        asks.iter().map(|a| a["kept"].clone()).collect::<Vec<_>>(),
        vec![serde_json::json!(["x"]), serde_json::json!(["x", "y"])],
        "接上就报留着的；没变不报；只多了一条留着的也报"
    );
}

/// 手上的清单读到哪儿变了、名单没变（手机冷读完那一下）⇒ `held_moved` 叫一声就整份重报一次，带的是此刻读到的；
/// 不叫 ⇒ 名单没变不报。
#[tokio::test(start_paused = true)]
async fn a_moved_held_list_is_told_again_though_the_watch_list_stayed() {
    let peer = Arc::new(Peer::default());
    let at = Arc::new(Mutex::new(None::<u64>));
    let read = Arc::clone(&at);
    let desk = Desk::new(
        move |sids| {
            read.lock()
                .unwrap()
                .map(|n| {
                    sids.iter()
                        .map(|sid| BranchHeld {
                            sid: sid.clone(),
                            path: Some("/p.jsonl".into()),
                            at: n,
                            sum: Some("s".into()),
                        })
                        .collect()
                })
                .unwrap_or_default()
        },
        |_| {},
    );
    desk.set(set(&["a"]), set(&[]));
    desk.up(&link(&peer), None);
    settle().await;
    *at.lock().unwrap() = Some(7);
    desk.set(set(&["a"]), set(&[]));
    settle().await;
    assert_eq!(peer.asks.lock().unwrap().len(), 1, "没叫、名单没变 ⇒ 不报");
    desk.held_moved();
    settle().await;
    let asks = peer.asks.lock().unwrap().clone();
    assert_eq!(
        asks.iter().map(|a| a["branch"].clone()).collect::<Vec<_>>(),
        vec![
            serde_json::json!([]),
            serde_json::json!([{"sid": "a", "path": "/p.jsonl", "at": 7, "sum": "s"}])
        ],
        "叫了 ⇒ 照此刻读到的整份重报"
    );
}

/// 读到哪儿变了、在旧连接上报的途中换了新连接（新连接的 attach 行带的是变之前那份）⇒ 旧那一问报成了也不算新连接知道了，在新连接上再报一次。
#[tokio::test(start_paused = true)]
async fn a_moved_held_list_reported_on_a_link_that_left_is_told_again_on_the_new_one() {
    let gate = Arc::new(Notify::new());
    let old = Arc::new(Peer {
        hold: Some(Arc::clone(&gate)),
        ..Peer::default()
    });
    let new = Arc::new(Peer::default());
    let at = Arc::new(Mutex::new(None::<u64>));
    let read = Arc::clone(&at);
    let desk = Desk::new(
        move |sids| {
            read.lock()
                .unwrap()
                .map(|n| {
                    sids.iter()
                        .map(|sid| BranchHeld {
                            sid: sid.clone(),
                            path: Some("/p.jsonl".into()),
                            at: n,
                            sum: Some("s".into()),
                        })
                        .collect()
                })
                .unwrap_or_default()
        },
        |_| {},
    );
    desk.set(set(&["a"]), set(&[]));
    let before = desk.ask_for_attach();
    desk.up(&link(&old), Some(&before));
    settle().await;
    *at.lock().unwrap() = Some(7);
    desk.held_moved();
    settle().await;
    assert_eq!(old.asks.lock().unwrap().len(), 1, "旧连接上那一问挂着");
    desk.up(&link(&new), Some(&before));
    gate.notify_one();
    settle().await;
    let asks = new.asks.lock().unwrap().clone();
    assert_eq!(
        asks.iter().map(|a| a["branch"].clone()).collect::<Vec<_>>(),
        vec![serde_json::json!([{"sid": "a", "path": "/p.jsonl", "at": 7, "sum": "s"}])],
        "新连接上照此刻读到的报一次"
    );
}

/// 报名单只此一处：后端以外的 Rust 生产码里，`stream-watch` 这个命令名与 [`WATCH_CMD`] 只在本文件出现（正控：本文件里两样都在）。
/// 宿主（桌面壳 · 手机核心）只交名单；哪一处又自己发这一问，这一条红。
#[test]
fn only_the_desk_says_stream_watch() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let me = "src/comms/resident-client/watch.rs";
    let mine = guard_core::production_code(&std::fs::read_to_string(repo.join(me)).unwrap());
    guard_core::find_pinned(&mine, "pub const WATCH_CMD: &str = \"stream-watch\";")
        .unwrap_or_else(|e| panic!("正控：{e}"));
    let mut hits = Vec::new();
    let mut seen = 0usize;
    for root in [
        "src/comms",
        "src/frontend/shell/src",
        "src/frontend/filewin/src",
        "src/mobile/core-rs/rust",
    ] {
        for rel in guard_core::files_by_extension(&repo.join(root), "rs") {
            let path = format!("{root}/{}", rel.replace('\\', "/"));
            if path == me {
                continue;
            }
            seen += 1;
            let src =
                guard_core::production_code(&std::fs::read_to_string(repo.join(&path)).unwrap());
            for word in ["\"stream-watch\"", "WATCH_CMD"] {
                if src.contains(word) {
                    hits.push(format!("{path}: {word}"));
                }
            }
        }
    }
    assert!(seen > 50, "扫到的文件太少（{seen}）：根写错了");
    assert!(hits.is_empty(), "别处又自己报名单：{hits:?}");
}
