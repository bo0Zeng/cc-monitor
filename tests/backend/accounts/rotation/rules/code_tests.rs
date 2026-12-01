//! 编好的策略代码那一份缓存（[`Kept`]）：满了只淘汰最久没用的 · 编在锁外 · 同时编同一版留先落的那一份。各用自己一份小容量的。

use super::*;
use std::sync::mpsc;
use std::sync::Arc;

/// ★ 容量 2：放 a · b，再问一次 a，放 c ⇒ 被挤掉的是 b（最久没用），a 还是原来那一份。
#[test]
fn a_full_cache_drops_only_the_least_recently_used() {
    let k: Kept<Arc<i32>> = Kept::new(2);
    let a = k.get_or("a", || Arc::new(1));
    k.get_or("b", || Arc::new(2));
    assert!(Arc::ptr_eq(&k.get_or("a", || Arc::new(-1)), &a), "命中");
    k.get_or("c", || Arc::new(3));
    assert!(
        Arc::ptr_eq(&k.get_or("a", || Arc::new(-1)), &a),
        "a 刚用过，不被挤掉"
    );
    assert_eq!(
        *k.get_or("b", || Arc::new(7)),
        7,
        "b 最久没用，被挤掉、重编"
    );
}

/// ★ 一路卡在编译里不放（栅栏）时，另一路问已缓存的那一份照样回来：编译不在锁里。
#[test]
fn a_slow_compile_does_not_hold_up_a_cached_hit() {
    let k: Arc<Kept<Arc<i32>>> = Arc::new(Kept::new(4));
    let a = k.get_or("a", || Arc::new(1));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let slow = {
        let k = Arc::clone(&k);
        std::thread::spawn(move || {
            k.get_or("slow", || {
                entered_tx.send(()).unwrap();
                go_rx.recv().unwrap();
                Arc::new(2)
            })
        })
    };
    entered_rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("那一路进了编译");
    let (hit_tx, hit_rx) = mpsc::channel();
    {
        let k = Arc::clone(&k);
        std::thread::spawn(move || hit_tx.send(k.get_or("a", || Arc::new(-1))).unwrap());
    }
    let hit = hit_rx.recv_timeout(guard_core::wall::CEILING);
    go_tx.send(()).unwrap();
    assert!(
        hit.is_ok_and(|h| Arc::ptr_eq(&h, &a)),
        "栅栏放开之前命中那一份就回来了"
    );
    assert_eq!(*slow.join().unwrap(), 2);
}

/// ★ 两路同时编同一版（都在编译里碰头）⇒ 都交回同一份（先落的那一份）。
#[test]
fn two_compiles_of_one_version_hand_back_one_copy() {
    let k: Arc<Kept<Arc<i32>>> = Arc::new(Kept::new(4));
    let meet = Arc::new(std::sync::Barrier::new(2));
    let run = |n: i32| {
        let (k, meet) = (Arc::clone(&k), Arc::clone(&meet));
        std::thread::spawn(move || {
            k.get_or("x", || {
                meet.wait();
                Arc::new(n)
            })
        })
    };
    let (one, two) = (run(1), run(2));
    let (one, two) = (one.join().unwrap(), two.join().unwrap());
    assert!(Arc::ptr_eq(&one, &two), "{one} · {two}");
}
