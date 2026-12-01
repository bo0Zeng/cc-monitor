//! # 要求住址：`INVARIANTS §42` → `src/doc/IPC-PROTOCOL.md`「链路四条」（按拨号身份复用 · 最后一条走了就断）
//!
//! 核原文：「链路四条」逐字「后端把到同一台远端的所有链路**复用在同一族 SSH 连接上**（按拨号身份：
//! `host · port · user · key_path · 竞速地址 · 跳板`；默认一条、按需多开至多 3 条；最后一条链路走了连接就断，没有空闲定时器）」
//! —— 同身份复用 · 身份口径逐项 · 按需多开封顶 · 最后一个走了就收，是这一句的四半（那一句原是「复用在一条 SSH 连接上」）。
//! 并发同身份只拨一次、`evict` 只摘自己、关了的不复用：契约里没有逐字，守的是「远端一台一条连接」不被破坏。
//!
//! 用户要求：「今天每台机器只有一条连接可以看情况多开. 智能一点.
//! 这是属于 ssh 优化的部分. 智能多开链接\压缩等等」；复用成一条连接后撞 `MaxSessions` ⇒ **必须有每连接通道上限**。
//! 下面 NT1 那一段（P1–P7）钉的是「什么信号下多开 · 封顶 · 按事件收」，全是**次数 / 条数的相等断言**，不用墙钟。
//!
//! 连接池的记账判据（`ssh-dial/pool.rs`）—— 拿一个假连接喂池，**不起 SSH**。
//!
//! 真 SSH 上「同身份只握一次手」那一维今天没有读数（原来经后端的 `link-*` 量，随那一族删了）；
//! 这里钉的是池自己的四件事：同身份复用 · 换身份另拨 · 最后一个用它的走了就收掉 · 关了的不复用。

use super::*;
use crate::meter::Metered;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

struct Fake {
    closed: AtomicBool,
    /// 最后一次收到对端字节的时刻（[`Conn::heard_at`]；0 = 还没收到过）。判据直接拨它。
    heard: AtomicU64,
    budget: Budget,
    held: Mutex<Vec<Arc<Fake>>>,
    /// 停着的「空闲会话」：这里只要它攥着的那一格（与 `Linked::idle_sftp` 里的 `Parked` 同一种攥法）。
    idle: Mutex<Option<Permit>>,
    /// 为画面单拨的那一条（拨号那一下照道定）。
    picture: bool,
}

impl Conn for Fake {
    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
    fn budget(&self) -> &Budget {
        &self.budget
    }
    fn adopt(&self, other: Arc<Self>) {
        self.held.lock().unwrap().push(other);
    }
    fn reclaim_idle(&self) -> bool {
        self.idle.lock().unwrap().take().is_some()
    }
    fn heard_at(&self) -> u64 {
        self.heard.load(Ordering::SeqCst)
    }
    fn picture(&self) -> bool {
        self.picture
    }
}

fn fake() -> Fake {
    Fake {
        closed: AtomicBool::new(false),
        heard: AtomicU64::new(0),
        budget: Budget::new(),
        held: Mutex::new(Vec::new()),
        idle: Mutex::new(None),
        picture: false,
    }
}

/// 拨号计数器 ＋ 一次放置。
///
/// ⚠ 带一道 5 s 的**兜底**（不是判据 —— 判据全是次数 / 条数）：死值验现打过，把「分道」那一格砍掉之后放置不是答错，
/// 而是**永远等下去**（族里没有能放的成员、判准又说不该多开）⇒ 判据挂住而不是红。挂住 ⇒ 这里 panic ⇒ 红。
async fn place(pool: &Pool<Fake>, key: &str, lane: Lane, dials: &AtomicUsize) -> Placed<Fake> {
    let placing = pool.place(key, lane, || async {
        dials.fetch_add(1, Ordering::SeqCst);
        Ok::<Fake, String>(Fake {
            picture: lane == Lane::Picture,
            ..fake()
        })
    });
    tokio::time::timeout(guard_core::wall::CEILING, placing)
        .await
        .expect("放置挂住了：该放下的没放下（判准说该等、却没有任何东西会叫醒它）")
        .expect("假拨号不会失败")
}

/// 让出几轮，给别的任务一个机会（判「它还在等」用：等 = 没完成，不是墙钟）。
async fn settle() {
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
}

/// ★ L2 的池那一半：同身份两次 ⇒ 拨一次、第二次是复用、拿到的是**同一个**对象；换身份 ⇒ 再拨一次。
#[tokio::test]
async fn the_same_identity_is_dialed_once_and_shared() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let a = place(&pool, "k1", Lane::Query, &dials).await;
    let b = place(&pool, "k1", Lane::Query, &dials).await;
    assert_eq!(dials.load(Ordering::SeqCst), 1, "同身份拨了不止一次");
    assert_eq!(
        (a.how, b.how),
        (How::Fresh, How::Reused),
        "第一次该是新拨、第二次该是复用"
    );
    assert!(Arc::ptr_eq(&a.conn, &b.conn), "复用拿到的不是同一条连接");
    let c = place(&pool, "k2", Lane::Query, &dials).await;
    assert_eq!(dials.load(Ordering::SeqCst), 2, "换了身份却没另拨");
    assert!(c.how == How::Fresh && !Arc::ptr_eq(&a.conn, &c.conn));
    assert_eq!(pool.live(), 2);
}

/// ★ L3 的池那一半：最后一个用它的走了 ⇒ 族里那一条升不起来，下一次是新拨（没有「空闲多久再关」）。
#[tokio::test]
async fn the_last_user_leaving_drops_the_connection() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let a = place(&pool, "k", Lane::Query, &dials).await;
    let b = place(&pool, "k", Lane::Query, &dials).await;
    drop(a);
    assert_eq!(pool.live(), 1, "还有人拿着，它不该被收");
    drop(b);
    assert_eq!(pool.live(), 0, "最后一个用它的走了，池里还当它活着");
    let c = place(&pool, "k", Lane::Query, &dials).await;
    assert_eq!(c.how, How::Fresh, "收掉之后居然还是复用");
    assert_eq!(dials.load(Ordering::SeqCst), 2);
}

/// 已经关了的连接不复用（`is_closed()` 为真 ⇒ 当它不在）。
#[tokio::test]
async fn a_closed_connection_is_not_reused() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let a = place(&pool, "k", Lane::Query, &dials).await;
    a.conn.closed.store(true, Ordering::SeqCst);
    let b = place(&pool, "k", Lane::Query, &dials).await;
    assert!(
        b.how == How::Fresh && !Arc::ptr_eq(&a.conn, &b.conn),
        "关了的连接被复用了"
    );
    assert_eq!(dials.load(Ordering::SeqCst), 2);
}

/// `evict` 只摘指名的那一条：别人换上的新连接不许被一次过期的摘除带走。摘掉 ≠ 关掉：手里还拿着的照样活着。
#[tokio::test]
async fn evict_only_takes_out_the_one_it_names() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let a = place(&pool, "k", Lane::Query, &dials).await;
    pool.evict("k", &a.conn);
    let b = place(&pool, "k", Lane::Query, &dials).await;
    assert_eq!(b.how, How::Fresh, "摘掉之后还是复用");
    assert!(!a.conn.is_closed(), "摘掉 ≠ 关掉：手里还拿着它的照样能用");
    // 再拿旧的那条去摘 ⇒ 不许动新的。
    pool.evict("k", &a.conn);
    let c = place(&pool, "k", Lane::Query, &dials).await;
    assert!(
        c.how == How::Reused && Arc::ptr_eq(&b.conn, &c.conn),
        "一次过期的摘除把新连接带走了"
    );
}

/// ★ P6：同身份并发冷启动 ⇒ 串行、只拨一次（第二个等第一个拨完、复用）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_opens_of_one_identity_dial_once() {
    let pool: Arc<Pool<Fake>> = Arc::new(Pool::new());
    let dials = Arc::new(AtomicUsize::new(0));
    let (gate_tx, gate_rx) = tokio::sync::oneshot::channel::<()>();
    let p1 = Arc::clone(&pool);
    let d1 = Arc::clone(&dials);
    // 第一个：拨号卡在闸上，直到第二个已经在排队。
    let first = tokio::spawn(async move {
        let mut gate = Some(gate_rx);
        p1.place("k", Lane::Stream, move || {
            let d1 = Arc::clone(&d1);
            let g = gate.take();
            async move {
                d1.fetch_add(1, Ordering::SeqCst);
                if let Some(g) = g {
                    let _ = g.await;
                }
                Ok::<Fake, String>(fake())
            }
        })
        .await
    });
    // 让第一个先拿到拨号锁。
    while dials.load(Ordering::SeqCst) == 0 {
        tokio::task::yield_now().await;
    }
    let p2 = Arc::clone(&pool);
    let d2 = Arc::clone(&dials);
    let second = tokio::spawn(async move {
        p2.place("k", Lane::Query, || async {
            d2.fetch_add(1, Ordering::SeqCst);
            Ok::<Fake, String>(fake())
        })
        .await
    });
    let _ = gate_tx.send(());
    let a = first.await.unwrap().unwrap();
    let b = second.await.unwrap().unwrap();
    assert_eq!(
        dials.load(Ordering::SeqCst),
        1,
        "同身份并发来拨，拨了不止一次"
    );
    assert!(b.how == How::Reused && Arc::ptr_eq(&a.conn, &b.conn));
}

/// 身份：决定「连到哪、以谁的身份」的那几项在里面；用法 / 命令 / 阶段 / agent 套接字**不在**。
#[test]
fn the_identity_ignores_what_a_link_uses_it_for() {
    let base = r#"{"host":"h","port":22,"user":"u","key_path":"/k"}"#;
    let with = |extra: &str| {
        let mut v: serde_json::Value = serde_json::from_str(base).unwrap();
        let e: serde_json::Value = serde_json::from_str(extra).unwrap();
        for (k, x) in e.as_object().unwrap() {
            v[k] = x.clone();
        }
        identity(&serde_json::from_value::<super::super::DialRequest>(v).unwrap())
    };
    let id0 = with("{}");
    // 不进身份的：用法 · 命令 · 阶段 · 探活 · agent 套接字。
    for extra in [
        r#"{"use":"capture","capture":{"max_bytes":1}}"#,
        r#"{"command":"echo hi"}"#,
        r#"{"agent_sock":"/tmp/a.sock"}"#,
    ] {
        assert_eq!(with(extra), id0, "`{extra}` 不该改变连接身份");
    }
    // 进身份的：每一项单独改都换身份。
    for extra in [
        r#"{"host":"h2"}"#,
        r#"{"port":2222}"#,
        r#"{"user":"u2"}"#,
        r#"{"key_path":"/k2"}"#,
        r#"{"endpoints":[{"host":"a","port":1}]}"#,
        r#"{"jump":{"host":"j","port":22,"user":"ju","key_path":null}}"#,
    ] {
        assert_ne!(with(extra), id0, "`{extra}` 该换一个连接身份");
    }
}

// ═══ 一条连接上的通道预算（`Budget`）══════════════════════════════

/// 🔴 **B4**：通道闸 == `SESSION_CHANNEL_CAP`（第 9 条借不到）；传输车道 == `TRANSFER_LANE_CAP`
/// （第 5 趟传输借不到，**而且不占通道格**；此时一条 capture 仍借得到）。读数取自闸本身，不取自常量（异源）。
/// 闸只答「借得到 / 借不到」（`try_take`），等由族那一层做 —— 等的那一半在下面 P3。
#[test]
fn the_budget_refuses_the_ninth_channel_and_the_fifth_transfer_but_not_a_query_behind_them() {
    // 要求里的数：8 格通道、其中传输至多 4 格。
    assert_eq!((SESSION_CHANNEL_CAP, TRANSFER_LANE_CAP), (8, 4));
    let b = Budget::new();
    assert_eq!(b.free(), (8, 4, 8));
    let mut xfers: Vec<Permit> = (0..4)
        .map(|_| b.try_take(Lane::Transfer).expect("前四趟传输该借到"))
        .collect();
    assert_eq!(b.free(), (4, 0, 8));
    assert!(
        b.try_take(Lane::Transfer).is_none(),
        "车道满了第五趟传输居然借到了"
    );
    assert_eq!(b.free(), (4, 0, 8), "借不到车道的传输占了一格通道");
    let mut sessions: Vec<Permit> = (0..4)
        .map(|_| b.try_take(Lane::Query).expect("传输满载时查询该借得到通道"))
        .collect();
    assert_eq!(b.free(), (0, 0, 8));
    assert!(
        b.try_take(Lane::Query).is_none(),
        "8 格通道用满了第九条居然借到了"
    );
    assert!(b.try_take(Lane::Tunnel).is_none(), "隧道不借格");
    drop(sessions.pop());
    assert!(b.try_take(Lane::Query).is_some(), "还了一格之后该借得到");
    drop(xfers.pop());
    assert!(
        b.try_take(Lane::Transfer).is_some(),
        "还了一格车道之后第五趟该借到"
    );
}

/// 长流数：借 `Stream` 那一格 +1、还掉 −1；别的道不动它。
#[test]
fn the_stream_count_follows_stream_permits_only() {
    let b = Budget::new();
    let s1 = b.try_take(Lane::Stream).unwrap();
    let _q = b.try_take(Lane::Query).unwrap();
    let _t = b.try_take(Lane::Transfer).unwrap();
    assert_eq!(b.streams(), 1);
    let s2 = b.try_take(Lane::Stream).unwrap();
    assert_eq!(b.streams(), 2);
    drop(s1);
    drop(s2);
    assert_eq!(b.streams(), 0);
}

// ═══ **按需智能多开**════════════════════════════════════

/// ★ P1 ＋ P5（收）：主连接上**有长流** ⇒ 一趟传输 ⇒ 多开一条批量连接（拨号次数 == 2、`Extra(Bulk)`、落在第 2 条）；
/// 随后一条查询落回主连接。传输走了 ⇒ 批量连接**还活着**（被主连接托着，下一趟传输复用它、不再拨）；
/// 长流也走了 ⇒ 两条都没了（`live == 0`）。
#[tokio::test]
async fn a_transfer_next_to_a_stream_gets_its_own_connection_held_by_the_primary() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let stream = place(&pool, "k", Lane::Stream, &dials).await;
    let xfer = place(&pool, "k", Lane::Transfer, &dials).await;
    assert_eq!(
        dials.load(Ordering::SeqCst),
        2,
        "主连接上有长流，传输却没有分道"
    );
    assert_eq!(xfer.how, How::Extra(Why::Bulk));
    assert!(!Arc::ptr_eq(&stream.conn, &xfer.conn));
    let q = place(&pool, "k", Lane::Query, &dials).await;
    assert!(
        q.how == How::Reused && Arc::ptr_eq(&q.conn, &stream.conn),
        "查询该落回主连接（最老的有空格的那条）"
    );
    let bulk = Arc::downgrade(&xfer.conn);
    drop(xfer);
    drop(q);
    assert_eq!(pool.live(), 2, "批量连接没人用了，但它该被主连接托着");
    let again = place(&pool, "k", Lane::Transfer, &dials).await;
    assert!(
        again.how == How::Reused && Arc::ptr_eq(&again.conn, &bulk.upgrade().unwrap()),
        "第二趟传输该复用托着的那条批量连接"
    );
    assert_eq!(dials.load(Ordering::SeqCst), 2);
    drop(again);
    drop(stream);
    assert_eq!(
        pool.live(),
        0,
        "长流走了（主连接没了），托着的批量连接该随之没了"
    );
    assert!(bulk.upgrade().is_none());
}

/// ★ P2（P1 的另一向）：主连接上**没有长流** ⇒ 传输就落在主连接上，不多花一次握手。
#[tokio::test]
async fn a_transfer_without_a_stream_stays_on_the_primary() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let q = place(&pool, "k", Lane::Query, &dials).await;
    let x = place(&pool, "k", Lane::Transfer, &dials).await;
    assert_eq!(dials.load(Ordering::SeqCst), 1);
    assert!(x.how == How::Reused && Arc::ptr_eq(&q.conn, &x.conn));
}

/// ★ P3：交互把主连接的 8 格占满 ⇒ 第 9 条多开一条（`Extra(Full)`）；三条都满（封顶）⇒ 第 25 条**不拨、等**；
/// 还回一格 ⇒ 等着的那一条恰好拿到，拨号次数仍 == 3。
/// 单线程运行时：等着的那一条只在本任务让出时跑 ⇒ `settle()` 之后它必然已经走到「等」那一步（不靠墙钟）。
#[tokio::test]
async fn a_full_family_dials_up_to_the_cap_then_waits_for_a_slot() {
    assert_eq!(MAX_CONNECTIONS_PER_HOST, 3);
    let pool: Arc<Pool<Fake>> = Arc::new(Pool::new());
    let dials = Arc::new(AtomicUsize::new(0));
    let mut held = Vec::new();
    for _ in 0..SESSION_CHANNEL_CAP {
        held.push(place(&pool, "k", Lane::Query, &dials).await);
    }
    assert_eq!(dials.load(Ordering::SeqCst), 1);
    let ninth = place(&pool, "k", Lane::Query, &dials).await;
    assert_eq!(ninth.how, How::Extra(Why::Full));
    assert_eq!(dials.load(Ordering::SeqCst), 2);
    held.push(ninth);
    while held.len() < MAX_CONNECTIONS_PER_HOST * SESSION_CHANNEL_CAP {
        held.push(place(&pool, "k", Lane::Query, &dials).await);
    }
    assert_eq!(dials.load(Ordering::SeqCst), MAX_CONNECTIONS_PER_HOST);
    let p = Arc::clone(&pool);
    let d = Arc::clone(&dials);
    let waiter = tokio::spawn(async move { place(&p, "k", Lane::Query, &d).await.how });
    settle().await;
    assert!(!waiter.is_finished(), "封顶了还放下了（多开了第 4 条？）");
    assert_eq!(
        dials.load(Ordering::SeqCst),
        MAX_CONNECTIONS_PER_HOST,
        "封顶了还在拨"
    );
    drop(held.pop());
    assert_eq!(
        waiter.await.unwrap(),
        How::Reused,
        "还回一格之后等着的那一条该拿到它"
    );
    assert_eq!(dials.load(Ordering::SeqCst), MAX_CONNECTIONS_PER_HOST);
}

/// ★ P4：远端回拒（`MaxSessions`）⇒ 那条连接学到上限 == 此刻在用的格数、空格 == 0、**不摘**（长流还在上面）；
/// 下一条查询落到新连接上（`Extra(Full)`）；在用的那格还回来之后照常可借（上限就是那个数）。
#[tokio::test]
async fn a_remote_refusal_teaches_the_connection_its_cap_without_evicting_it() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let stream = place(&pool, "k", Lane::Stream, &dials).await;
    let q1 = place(&pool, "k", Lane::Query, &dials).await;
    // 第三条被远端拒了：调用方先还掉被拒那一格，再报给闸。
    let refused = place(&pool, "k", Lane::Query, &dials).await;
    drop(refused);
    assert_eq!(
        stream.conn.budget().refused(),
        2,
        "学到的上限该是被拒那一刻在用的格数（长流 ＋ 一条查询）"
    );
    assert_eq!(stream.conn.budget().free(), (0, 4, 2));
    let q2 = place(&pool, "k", Lane::Query, &dials).await;
    assert_eq!(q2.how, How::Extra(Why::Full), "学到上限之后该落到新连接上");
    assert!(!Arc::ptr_eq(&q2.conn, &stream.conn));
    assert!(!stream.conn.is_closed(), "回拒不是连接死了，不许摘 / 关它");
    drop(q1);
    assert_eq!(
        stream.conn.budget().free().0,
        1,
        "在用的那格还回来之后照常可借"
    );
}

/// ★ P7：主连接有长流、批量连接已在而它的车道满了 ⇒ 第 5 趟传输**等**，不再多开第二条批量。
#[tokio::test]
async fn a_second_bulk_connection_is_never_dialed() {
    let pool: Arc<Pool<Fake>> = Arc::new(Pool::new());
    let dials = Arc::new(AtomicUsize::new(0));
    let _stream = place(&pool, "k", Lane::Stream, &dials).await;
    let mut xfers = Vec::new();
    for _ in 0..TRANSFER_LANE_CAP {
        xfers.push(place(&pool, "k", Lane::Transfer, &dials).await);
    }
    assert_eq!(dials.load(Ordering::SeqCst), 2);
    let p = Arc::clone(&pool);
    let d = Arc::clone(&dials);
    let fifth = tokio::spawn(async move { place(&p, "k", Lane::Transfer, &d).await.how });
    settle().await;
    assert!(!fifth.is_finished(), "批量连接的车道满了，第 5 趟却放下了");
    assert_eq!(dials.load(Ordering::SeqCst), 2, "多开了第二条批量连接");
    drop(xfers.pop());
    assert_eq!(fifth.await.unwrap(), How::Reused);
}

/// ★ S1：停着的空闲会话**连同它那一格**停在连接里；别的放置借不到格时，池**先挤掉它**、还出那一格，
/// 再放 —— 不因为一个空位多开一条（拨号次数仍 == 1）。
#[tokio::test]
async fn a_parked_idle_session_is_squeezed_out_before_anyone_dials() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let x = place(&pool, "k", Lane::Transfer, &dials).await;
    let conn = Arc::clone(&x.conn);
    *conn.idle.lock().unwrap() = x.permit;
    let mut held = Vec::new();
    for _ in 1..SESSION_CHANNEL_CAP {
        held.push(place(&pool, "k", Lane::Query, &dials).await);
    }
    assert_eq!(
        conn.budget().free().0,
        0,
        "7 条查询 ＋ 1 个停着的会话该占满 8 格"
    );
    let eighth = place(&pool, "k", Lane::Query, &dials).await;
    assert!(
        eighth.how == How::Reused && Arc::ptr_eq(&eighth.conn, &conn),
        "该先挤掉停着的会话、落在这条上"
    );
    assert!(conn.idle.lock().unwrap().is_none(), "停着的会话没被挤掉");
    assert_eq!(dials.load(Ordering::SeqCst), 1, "为了一个空位多开了一条");
}

/// ★ S1 的另一半：找停着的会话只在**传输能放的成员**上找（与放置同一条分道规矩）——
/// 主连接上有长流 ⇒ 候选只有批量连接；没长流 ⇒ 主连接在先。
#[tokio::test]
async fn parked_sessions_are_looked_up_where_a_transfer_may_land() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let q = place(&pool, "k", Lane::Query, &dials).await;
    let c = pool.transfer_candidates("k");
    assert!(
        c.len() == 1 && Arc::ptr_eq(&c[0], &q.conn),
        "没长流 ⇒ 主连接就是候选"
    );
    let s = place(&pool, "k", Lane::Stream, &dials).await;
    assert!(
        pool.transfer_candidates("k").is_empty(),
        "主连接上有长流、还没有批量连接 ⇒ 没有候选"
    );
    let x = place(&pool, "k", Lane::Transfer, &dials).await;
    let c = pool.transfer_candidates("k");
    assert!(c.len() == 1 && Arc::ptr_eq(&c[0], &x.conn) && !Arc::ptr_eq(&c[0], &s.conn));
    assert!(pool.transfer_candidates("另一个身份").is_empty());
}

/// ★ W1：在一条连接上等远端回话的那一段**被丢了**（链路被关 ⇒ 任务被 abort）⇒ 这条连接从族里摘掉，
/// 下一条放置拨新的；**等到了**（`done`）⇒ 不动。两向。摘掉 ≠ 关掉：手里还攥着它的照样活着。
#[tokio::test]
async fn an_interrupted_wait_on_a_connection_evicts_it_and_a_finished_one_does_not() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let a = place(&pool, "k", Lane::Stream, &dials).await;
    Watch::new(&pool, "k", &a.conn).done();
    let b = place(&pool, "k", Lane::Query, &dials).await;
    assert!(
        b.how == How::Reused && Arc::ptr_eq(&a.conn, &b.conn),
        "等到了回话却把连接摘了"
    );
    drop(Watch::new(&pool, "k", &a.conn));
    let c = place(&pool, "k", Lane::Query, &dials).await;
    assert_eq!(
        c.how,
        How::Fresh,
        "等回话被打断之后，新的放置还落在那条（可能是黑洞的）连接上"
    );
    assert!(!Arc::ptr_eq(&a.conn, &c.conn));
    assert!(!a.conn.is_closed(), "摘掉 ≠ 关掉");
    assert_eq!(dials.load(Ordering::SeqCst), 2);
}

/// 一族三条成员（主连接 8 格占满 ⇒ 第二条；第二条也满 ⇒ 第三条），格全还回去、连接留着（回 `Arc`）。
async fn family_of_three(pool: &Pool<Fake>, key: &str, dials: &AtomicUsize) -> Vec<Arc<Fake>> {
    let mut held = Vec::new();
    for _ in 0..2 * SESSION_CHANNEL_CAP + 1 {
        held.push(place(pool, key, Lane::Query, dials).await);
    }
    assert_eq!(dials.load(Ordering::SeqCst), 3);
    let mut conns: Vec<Arc<Fake>> = Vec::new();
    for p in &held {
        if !conns.iter().any(|c| Arc::ptr_eq(c, &p.conn)) {
            conns.push(Arc::clone(&p.conn));
        }
    }
    conns
}

/// ★ 一条成员被判成黑洞（等它回话那一段被丢了 / 判死了）⇒ 同族里**从开始等它那一刻起也没收到过字节**的成员一起摘掉
/// （它们走的多半是同一条断掉的路：不摘的话，下一回放置落到它们上面、再干等一回界面的握手期限）；
/// 那之后收到过字节的成员留着。两种判法（`dead` · 被丢）同一个结局。
#[tokio::test]
async fn a_member_judged_dead_takes_the_members_silent_since_with_it() {
    for judged in ["dead", "dropped"] {
        let pool: Pool<Fake> = Pool::new();
        let dials = AtomicUsize::new(0);
        let m = family_of_three(&pool, "k", &dials).await;
        // m[0] 是被等的那条；m[1] 之前就没再收到过字节；m[2] 在等的那段里收到过（时刻在「现在」之后）。
        m[0].heard.store(1, Ordering::SeqCst);
        m[1].heard.store(1, Ordering::SeqCst);
        m[2].heard.store(u64::MAX, Ordering::SeqCst);
        let w = Watch::new(&pool, "k", &m[0]);
        if judged == "dead" {
            w.dead(DeadBy::Outrun);
        } else {
            drop(w);
        }
        let next = place(&pool, "k", Lane::Query, &dials).await;
        assert!(
            next.how == How::Reused && Arc::ptr_eq(&next.conn, &m[2]),
            "{judged}：判死一条之后，下一回放置该落到那之后收到过字节的那条上（落到了 {:?}）",
            next.how
        );
        drop(next);
        // 那之后也没收到过字节的那条也摘了：把 m[2] 关掉，下一回只能新拨（不落回 m[1]）。
        m[2].closed.store(true, Ordering::SeqCst);
        let fresh = place(&pool, "k", Lane::Query, &dials).await;
        assert_eq!(
            fresh.how,
            How::Fresh,
            "{judged}：同族里一样没动静的那条没被一起摘掉"
        );
        assert!(!m[1].is_closed(), "摘掉 ≠ 关掉");
        assert_eq!(dials.load(Ordering::SeqCst), 4);
    }
}

/// ★ 上一条的反向：等到了回话（`done`）⇒ 谁都不摘，哪怕别的成员很久没动静。
#[tokio::test]
async fn a_finished_wait_takes_nobody_out() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let m = family_of_three(&pool, "k", &dials).await;
    for c in &m {
        c.heard.store(1, Ordering::SeqCst);
    }
    Watch::new(&pool, "k", &m[1]).done();
    let next = place(&pool, "k", Lane::Query, &dials).await;
    assert!(next.how == How::Reused && Arc::ptr_eq(&next.conn, &m[0]));
    assert_eq!(dials.load(Ordering::SeqCst), 3);
}

/// 成品那一台的一份（判据只用到要看的那几格）。
fn product_of(detail: Option<&str>) -> cmd_wire::machine::MachineState {
    serde_json::from_value(serde_json::json!({
        "name": "box", "state": "up", "dot": "up", "linked": true, "offline": false, "askSummary": true, "reason": null, "stage": null,
        "version": null, "os": null, "word": "", "said": "",
        "offlineSaid": "box 离线", "heldSaid": "box 离线", "withdrawHeld": "box 撤着", "rewindHeld": "box 上一版撤着", "fixes": [], "seenHostKey": null, "expectedHostKey": null,
        "detail": detail,
    }))
    .expect("成品读得回")
}

/// ★ `Way::put`：`route` 照填；每条连接那一句接在复制详情末尾「连接：」一段（一条一行）；没有连接 ⇒ 详情不动。
#[test]
fn a_way_puts_its_route_and_appends_its_lines_to_the_detail() {
    let way = Way {
        route: Some("经跳板 edge（夹具）".into()),
        hops: vec!["甲（夹具）".into(), "乙（夹具）".into()],
    };
    let section = [
        copy_core::copy_text("beLinks.detail.head", &[]),
        copy_core::copy_text("beLinks.detail.row", &[("said", "甲（夹具）")]),
        copy_core::copy_text("beLinks.detail.row", &[("said", "乙（夹具）")]),
    ]
    .join("\n");
    let mut up = product_of(None);
    way.put(&mut up);
    assert_eq!(up.route.as_deref(), Some("经跳板 edge（夹具）"));
    assert_eq!(
        up.detail.as_deref(),
        Some(section.as_str()),
        "连着、没出错 ⇒ 详情只这一段"
    );
    let mut down = product_of(Some("断在：某一跳（夹具）"));
    way.put(&mut down);
    assert_eq!(
        down.detail,
        Some(format!("断在：某一跳（夹具）\n{section}")),
        "原有的详情在前，连接那一段接在末尾"
    );
    let mut bare = product_of(Some("原样（夹具）"));
    Way::default().put(&mut bare);
    assert_eq!(bare.route, None);
    assert_eq!(
        bare.detail.as_deref(),
        Some("原样（夹具）"),
        "没连接 ⇒ 详情不动"
    );
}

/// 画面那一道（`Lane::Picture`）：族里没有画面那一条 ⇒ 另拨一条（不复用主连接）；再来一条 ⇒ 复用它；
/// 长流 · 查询 · 传输都不落在它上面。
#[tokio::test]
async fn a_picture_gets_its_own_connection_and_the_other_lanes_keep_off_it() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let stream = place(&pool, "k", Lane::Stream, &dials).await;
    let pic = place(&pool, "k", Lane::Picture, &dials).await;
    assert_eq!(pic.how, How::Extra(Why::Picture), "画面另拨一条");
    assert!(!Arc::ptr_eq(&pic.conn, &stream.conn), "画面不落在主连接上");
    assert_eq!(dials.load(Ordering::SeqCst), 2);
    let pic2 = place(&pool, "k", Lane::Picture, &dials).await;
    assert_eq!(pic2.how, How::Reused);
    assert!(
        Arc::ptr_eq(&pic2.conn, &pic.conn),
        "第二条画面复用画面那一条"
    );
    let mut others = Vec::new();
    for lane in [Lane::Stream, Lane::Query, Lane::Transfer, Lane::Query] {
        let p = place(&pool, "k", lane, &dials).await;
        assert!(
            !Arc::ptr_eq(&p.conn, &pic.conn),
            "{lane:?} 落到了画面那一条上"
        );
        others.push(p);
    }
}

/// 族里头一条就是画面：画面那一条不算主连接，之后的长流另拨一条，也不落在它上面。
#[tokio::test]
async fn a_picture_first_does_not_become_the_primary() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let pic = place(&pool, "k", Lane::Picture, &dials).await;
    let stream = place(&pool, "k", Lane::Stream, &dials).await;
    assert!(!Arc::ptr_eq(&pic.conn, &stream.conn));
    assert_eq!(dials.load(Ordering::SeqCst), 2);
}

/// 画面那一条满了 ⇒ 再来一条画面等着、不另拨；还回一格 ⇒ 它拿到。
#[tokio::test]
async fn a_full_picture_connection_makes_the_next_picture_wait() {
    let pool: Arc<Pool<Fake>> = Arc::new(Pool::new());
    let dials = Arc::new(AtomicUsize::new(0));
    let mut held = Vec::new();
    for _ in 0..SESSION_CHANNEL_CAP {
        held.push(place(&pool, "k", Lane::Picture, &dials).await);
    }
    assert_eq!(dials.load(Ordering::SeqCst), 1);
    let p = Arc::clone(&pool);
    let d = Arc::clone(&dials);
    let waiter = tokio::spawn(async move { place(&p, "k", Lane::Picture, &d).await.how });
    settle().await;
    assert!(!waiter.is_finished(), "画面那一条满了还放下了");
    assert_eq!(dials.load(Ordering::SeqCst), 1, "画面那一条满了又另拨了");
    drop(held.pop());
    assert_eq!(waiter.await.unwrap(), How::Reused);
}

/// 三条普通成员都在（到顶）⇒ 画面那一条照样拨得出：它不占那三条。
#[tokio::test]
async fn a_picture_is_dialed_even_when_the_family_is_at_its_cap() {
    let pool: Pool<Fake> = Pool::new();
    let dials = AtomicUsize::new(0);
    let conns = family_of_three(&pool, "k", &dials).await;
    let pic = place(&pool, "k", Lane::Picture, &dials).await;
    assert_eq!(pic.how, How::Extra(Why::Picture));
    assert_eq!(dials.load(Ordering::SeqCst), 4);
    assert!(conns.iter().all(|c| !Arc::ptr_eq(c, &pic.conn)));
}

// ═══ 计量：累计字节 ＋ 最近 RATE_SECS 整秒的速率（假钟，不碰墙钟）══════════════════════

/// 第 `s` 秒里的某一刻（毫秒）。
fn at(s: u64, ms: u64) -> u64 {
    s * 1000 + ms
}

/// ★ 累计字节逐一相等；速率 ＝ 前 RATE_SECS 个整秒的字节 ÷ RATE_SECS，当前那一秒不算。
#[test]
fn a_meter_counts_totals_and_rates_over_whole_seconds() {
    let m = Meter::default();
    m.took_at(300, at(10, 100));
    m.took_at(300, at(11, 900));
    m.took_at(300, at(12, 0));
    m.gave_at(60, at(12, 500));
    // 此刻在第 13 秒：前 3 整秒（10 · 11 · 12）都算。
    let r = m.reading_at(at(13, 1));
    assert_eq!((r.bytes_in, r.bytes_out), (900, 60));
    assert_eq!((r.rate_in, r.rate_out), (900 / RATE_SECS, 60 / RATE_SECS));
    // 当前这一秒（13）里记的不算进速率，只算进累计。
    m.took_at(3000, at(13, 2));
    let r = m.reading_at(at(13, 999));
    assert_eq!(r.bytes_in, 3900);
    assert_eq!(r.rate_in, 900 / RATE_SECS);
}

/// ★ 闲过 RATE_SECS 秒归 0；更早那一桶被翻掉不再算（桶的位置被后来的那一秒占了）。
#[test]
fn a_meter_forgets_seconds_older_than_its_window() {
    let m = Meter::default();
    m.took_at(600, at(5, 0));
    assert_eq!(m.reading_at(at(6, 0)).rate_in, 600 / RATE_SECS);
    assert_eq!(m.reading_at(at(5 + RATE_SECS, 0)).rate_in, 600 / RATE_SECS);
    assert_eq!(
        m.reading_at(at(5 + RATE_SECS + 1, 0)).rate_in,
        0,
        "闲过窗口还有速率"
    );
    // 同一个桶位上后来的那一秒（5 + 桶数）先清掉旧的再记。
    m.took_at(30, at(5 + RATE_SECS + 1, 0));
    let r = m.reading_at(at(5 + RATE_SECS + 2, 0));
    assert_eq!(r.rate_in, 30 / RATE_SECS);
    assert_eq!(r.bytes_in, 630);
}

/// ★ 套在一条字节流上：读到的 · 写出去的各记进套的那一处说的那一格。
#[tokio::test]
async fn metered_counts_reads_and_writes_into_the_cells_it_was_told() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let heard = Arc::new(Heard::new());
    let (a, mut b) = tokio::io::duplex(64);
    let mut s = Metered::inbound(a, Arc::clone(&heard), Chan::Sftp);
    s.write_all(b"12345").await.unwrap();
    b.write_all(b"ab").await.unwrap();
    let mut buf = [0u8; 2];
    s.read_exact(&mut buf).await.unwrap();
    assert_eq!(heard.chan(Chan::Sftp).bytes(), (2, 5));
    assert_eq!(heard.chan(Chan::Picture).bytes(), (0, 0));
    // 反着套（查看器那头读进来的要往远端发）：读到的记「发」。
    let (c, mut d) = tokio::io::duplex(64);
    let mut up = Metered::outgoing(c, Arc::clone(&heard), Chan::Picture);
    d.write_all(b"xyz").await.unwrap();
    let mut buf = [0u8; 3];
    up.read_exact(&mut buf).await.unwrap();
    assert_eq!(heard.chan(Chan::Picture).bytes(), (0, 3));
}

/// 一条连接的读数：自己那一句后面紧跟有字节的那几类通道，没字节的那类不出；有速率才接「此刻」那一段。
#[test]
fn a_link_line_is_followed_by_one_line_per_channel_kind_with_bytes() {
    use copy_core::{copy_text, size_text};
    let rate = |line: String, i: u64, o: u64| {
        copy_text(
            "beLinks.rate.line",
            &[
                ("line", &line),
                (
                    "in",
                    &copy_text("beLinks.rate.perSec", &[("size", &size_text(i))]),
                ),
                (
                    "out",
                    &copy_text("beLinks.rate.perSec", &[("size", &size_text(o))]),
                ),
            ],
        )
    };
    let facts = LinkFacts {
        link: Wire {
            endpoint: "box.test:22".into(),
            far: false,
            via_proxy: false,
            bytes_in: 5000,
            bytes_out: 600,
            rate_in: 1000,
            rate_out: 0,
        },
        jumps: vec![],
        chans: vec![(
            Chan::Picture,
            Reading {
                bytes_in: 4000,
                bytes_out: 100,
                rate_in: 0,
                rate_out: 0,
            },
        )],
    };
    let link = copy_text(
        "beLinks.row.line",
        &[
            ("endpoint", "box.test:22"),
            ("packing", &copy_text("beLinks.pack.plain", &[])),
            ("in", &size_text(5000)),
            ("out", &size_text(600)),
        ],
    );
    let chan = copy_text(
        "beLinks.chan.line",
        &[
            ("chan", &copy_text("beLinks.chan.picture", &[])),
            ("in", &size_text(4000)),
            ("out", &size_text(100)),
        ],
    );
    assert_eq!(
        facts.lines().collect::<Vec<_>>(),
        vec![rate(link, 1000, 0), chan]
    );
}
