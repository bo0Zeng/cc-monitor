//! `config.json` 唯一写口 `config::patch_config_at` 的判据。
//!
//! 守的要求（住址）：
//! -：「两者 …… 各自只写自己那个键」；`§C.3`：「**只动自己那个键** …… 不整段覆盖」。
//! - 红线 ④：「**读不懂的 `config.json` 不写** …… 盘上一个字节不动（不退回『当成空对象覆盖』，
//!   那会把用户其余配置一起抹掉）」。
//!
//! J2（并发不丢）打真文件、真线程；J3（补丁语义）期望全是手写 JSON 字面量，不经被测代码生成。
//! 前端那一半（每个写者只交自己的路径、两个 realm 同写）在 `tests/frontend/ui/config-lost-update.vitest.ts`。
use super::*;
use serde_json::json;
use std::sync::{Arc, Barrier};

fn set(path: &[&str], value: Value) -> ConfigEdit {
    ConfigEdit::Set {
        path: path.iter().map(|s| s.to_string()).collect(),
        value,
    }
}

fn remove(path: &[&str]) -> ConfigEdit {
    ConfigEdit::Remove {
        path: path.iter().map(|s| s.to_string()).collect(),
    }
}

/// 写 `file` 那一份的句柄：根是它所在的目录（经 `CCM_DATA_DIR` 喂成它；真数据目录不碰）。
fn own_of(file: &Path) -> crate::platform::own_fs::OwnState {
    let dir = file.parent().expect("config.json 有上一层").to_path_buf();
    crate::platform::own_fs::OwnState::issue_with(&|k| {
        (k == DATA_DIR_ENV).then(|| dir.clone().into_os_string())
    })
    .expect("临时目录是绝对路径")
}

/// 那一层里除了 `file` 别无他物（临时件一份都没留下）：删掉 `file` 后那一层删得掉 ⇒ 是空的。
/// 不遍历目录（见 `scanning_guard_registry`），收尾时用。
fn nothing_else_beside(file: &Path) -> bool {
    std::fs::remove_file(file).ok();
    std::fs::remove_dir(file.parent().expect("上一层")).is_ok()
}

fn read(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// J2：N 线程 × M 轮，每个线程每轮写**自己的**顶层键和同一个段里**自己的**子键，屏障同时放。
/// 终态键集 == 期望键集（两向）。期望由线程号直接生成，不经被测代码。
///
/// 死值验：把 `patch_config_at` 里那一行 `WRITE_LOCK.lock()` 去掉 ⇒ 本条红（读-改-写交错丢键，
/// 或同一个带 pid 的临时件被另一个线程先 rename 走 ⇒ `Io`）。
#[test]
fn concurrent_patches_to_different_keys_all_survive() {
    const THREADS: usize = 12;
    const ROUNDS: usize = 20;
    let dir = test_home::scratch("race");
    let file = dir.join("config.json");
    std::fs::write(&file, r#"{"userWrote":"手写的那一格"}"#).unwrap();
    let file = Arc::new(file);
    let barrier = Arc::new(Barrier::new(THREADS));
    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let file = Arc::clone(&file);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                for r in 0..ROUNDS {
                    barrier.wait();
                    let top = format!("k{t}");
                    let sub = format!("s{t}");
                    patch_config_at(
                        &own_of(&file),
                        &[
                            set(&[top.as_str()], json!(r)),
                            set(&["seg", sub.as_str()], json!(r)),
                        ],
                    )
                    .unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let mut want = serde_json::Map::new();
    want.insert("userWrote".into(), json!("手写的那一格"));
    let mut seg = serde_json::Map::new();
    for t in 0..THREADS {
        want.insert(format!("k{t}"), json!(ROUNDS - 1));
        seg.insert(format!("s{t}"), json!(ROUNDS - 1));
    }
    want.insert("seg".into(), Value::Object(seg));
    assert_eq!(read(&file), Value::Object(want));
    // 临时件没留下（那一层删掉 config.json 后是空的）
    assert!(nothing_else_beside(&file), "临时件留下了");
    let _ = std::fs::remove_dir_all(&dir);
}

/// J3：补丁语义逐格对手写期望。
#[test]
fn set_and_remove_touch_only_their_path() {
    let dir = test_home::scratch("sem");
    let file = dir.join("config.json");
    std::fs::write(
        &file,
        r#"{"tabBar":{"order":["a"],"pinned":[1]},"accounts":"不是对象","keep":true}"#,
    )
    .unwrap();
    patch_config_at(
        &own_of(&file),
        &[
            // 段内一个子键：兄弟键不动
            set(&["tabBar", "order"], json!(["b", "a"])),
            // 中间段不是对象 ⇒ 换成对象
            set(&["accounts", "modelByAccount", "a1"], json!("opus")),
            // 整键替换，值里的 null 原样存（快捷键解绑）
            set(&["keybindings"], json!({"x": null, "y": "Ctrl+Y"})),
            // 删一个不存在的路径：无事，也不建出空段
            remove(&["nope", "deeper"]),
            remove(&["alsoNope"]),
        ],
    )
    .unwrap();
    assert_eq!(
        read(&file),
        json!({
            "tabBar": {"order": ["b", "a"], "pinned": [1]},
            "accounts": {"modelByAccount": {"a1": "opus"}},
            "keybindings": {"x": null, "y": "Ctrl+Y"},
            "keep": true
        })
    );
    patch_config_at(
        &own_of(&file),
        &[
            remove(&["accounts", "modelByAccount", "a1"]),
            remove(&["keep"]),
        ],
    )
    .unwrap();
    assert_eq!(
        read(&file),
        json!({
            "tabBar": {"order": ["b", "a"], "pinned": [1]},
            "accounts": {"modelByAccount": {}},
            "keybindings": {"x": null, "y": "Ctrl+Y"}
        })
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// J3：文件不在 ⇒ 从空对象起（连目录一起建）。
#[test]
fn a_missing_file_starts_from_an_empty_object() {
    let dir = test_home::scratch("missing");
    let file = dir.join("sub").join("config.json");
    patch_config_at(&own_of(&file), &[set(&["theme"], json!({"bg": "#000"}))]).unwrap();
    assert_eq!(read(&file), json!({"theme": {"bg": "#000"}}));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 数据目录与 `config.json` 只给本人：缺的那层目录建成 700、写出来的文件 600（旧的 664 那份写一次也收成 600）。
#[cfg(unix)]
#[test]
fn the_config_file_and_its_new_directory_are_only_for_the_owner() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = test_home::scratch("private");
    let file = dir.join("data").join("config.json");
    patch_config_at(&own_of(&file), &[set(&["a"], json!(1))]).unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&dir.join("data")), mode(&file)), (0o700, 0o600));
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o664)).unwrap();
    patch_config_at(&own_of(&file), &[set(&["a"], json!(2))]).unwrap();
    assert_eq!(mode(&file), 0o600);
    let _ = std::fs::remove_dir_all(&dir);
}

/// J3：空路径（= 整份替换换了个名字）⇒ 整批拒，同批里成形的那条也不落，盘上字节不变。
#[test]
fn an_empty_path_refuses_the_whole_batch() {
    let dir = test_home::scratch("empty");
    let file = dir.join("config.json");
    let original = r#"{"keep":1}"#;
    std::fs::write(&file, original).unwrap();
    let err = patch_config_at(
        &own_of(&file),
        &[set(&["a"], json!(1)), set(&[], json!({}))],
    )
    .expect_err("空路径被接受了");
    assert!(matches!(err, ConfigWriteError::BadEdit(_)), "{err:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    let _ = std::fs::remove_dir_all(&dir);
}

/// J3：红线 ④ —— 读不懂 / 根不是对象 ⇒ `Unreadable`、盘上字节不变、没有临时件。
#[test]
fn an_unreadable_file_is_left_alone() {
    for (tag, original) in [("bad", r#"{"a":1 "b":2}"#), ("arr", "[1,2]")] {
        let dir = test_home::scratch(tag);
        let file = dir.join("config.json");
        std::fs::write(&file, original).unwrap();
        let err =
            patch_config_at(&own_of(&file), &[set(&["a"], json!(9))]).expect_err("读不懂的被写了");
        assert!(
            matches!(err, ConfigWriteError::Unreadable { .. }),
            "{err:?}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains("config.json")
                && copy_core::copy_matches("rsConfig.write.unreadable", &msg),
            "{msg}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
        assert!(
            nothing_else_beside(&file),
            "留下了临时件 —— 「不写」要在写之前就停"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 线上形状：前端交来的 JSON（`src/frontend/ui/generated/ConfigEdit.ts` 的形状）能按原样解出来。手写字面量。
#[test]
fn the_wire_shape_deserializes() {
    let edits: Vec<ConfigEdit> = serde_json::from_value(json!([
        {"op": "set", "path": ["tabBar", "order"], "value": ["a"]},
        {"op": "remove", "path": ["claudeDir"]}
    ]))
    .unwrap();
    assert!(
        matches!(&edits[0], ConfigEdit::Set { path, value } if path == &["tabBar", "order"] && value == &json!(["a"]))
    );
    assert!(matches!(&edits[1], ConfigEdit::Remove { path } if path == &["claudeDir"]));
    // 认不出的 op 不许被当成别的
    assert!(serde_json::from_value::<ConfigEdit>(json!({"op": "replace", "path": ["a"]})).is_err());
}

/// 金样 `tests/__fixtures__/config-patch.golden.json`（手写）逐条跑真写口：`after` 逐值相等；
/// `refused` ⇒ 错误种类对得上、盘上字节不变。补丁的落盘语义只在这里判：前端测试的替身只记下交出去的补丁、不应用。
#[test]
fn the_golden_cases_hold() {
    let golden: Value =
        serde_json::from_str(include_str!("../../__fixtures__/config-patch.golden.json")).unwrap();
    let cases = golden["cases"].as_array().unwrap();
    assert!(!cases.is_empty(), "金样是空的（空集上的逐条相等恒真）");
    for (i, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let dir = test_home::scratch(&format!("golden{i}"));
        let file = dir.join("config.json");
        let before = c["before"].as_str().unwrap();
        std::fs::write(&file, before).unwrap();
        let edits: Vec<ConfigEdit> = serde_json::from_value(c["edits"].clone()).unwrap();
        let got = patch_config_at(&own_of(&file), &edits);
        match c.get("refused").and_then(Value::as_str) {
            Some(kind) => {
                let err = got.expect_err(name);
                let got_kind = match err {
                    ConfigWriteError::BadEdit(_) => "bad_edit",
                    ConfigWriteError::Unreadable { .. } => "unreadable",
                    ConfigWriteError::Io(_) => "io",
                };
                assert_eq!(got_kind, kind, "{name}");
                assert_eq!(
                    std::fs::read_to_string(&file).unwrap(),
                    before,
                    "{name}：拒了却动了盘"
                );
            }
            None => {
                got.unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(read(&file), c["after"], "{name}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ═══ 两个 monitor 进程同写：跨进程锁 ═══════════════════════════════════════
//
// 要求：「CFG1 把 config.json 收成单一写口 `config.rs::patch_config_at`（进程内锁、锁内现读、按路径补丁），
// 但**两个 monitor 进程同写**没有跨进程锁 —— 用你那一族同一套 `flock`（Windows 对应）把它也包上」；「各自只写自己那个键」。
// ⚠ 用两个线程各开一次描述量（`flock` 锁在打开文件描述上，与两个进程同一种互斥）；限期只在判据里。

/// 🔴 C-L1：别人（另一个进程的样子：本线程直接拿目录锁）拿着锁时，`patch_config_at` 限期内不落盘；
/// 那人在锁里写下自己的键再放锁 ⇒ 这一趟现读到它、两键都在（刀：`patch_config_at` 不拿跨进程锁 ⇒ 先写完，随后被那人整份盖掉）。
#[test]
fn hx2_a_patch_waits_for_another_process_holding_the_config_dir() {
    let dir = test_home::scratch("hx2-xproc");
    let file = dir.join("config.json");
    std::fs::write(&file, r#"{"userWrote":"手写的那一格"}"#).unwrap();
    let held = crate::platform::fs::hold_dir_lock(&dir).expect("拿不到锁");
    let (tx, rx) = std::sync::mpsc::channel();
    let f2 = file.clone();
    let racer = std::thread::spawn(move || {
        let r = patch_config_at(&own_of(&f2), &[set(&["mine"], json!(1))]);
        tx.send(r.is_ok()).unwrap();
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(400))
            .is_err(),
        "另一个进程还拿着目录锁，这一趟就写完了"
    );
    std::fs::write(&file, r#"{"userWrote":"手写的那一格","other":2}"#).unwrap();
    drop(held);
    assert!(rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("放了锁还没写完"));
    racer.join().unwrap();
    assert_eq!(
        read(&file),
        json!({"userWrote": "手写的那一格", "other": 2, "mine": 1}),
        "有一方的键丢了"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 🔴 C-L2：生产段 `patch_config_at` 拿跨进程锁**恰好一处**，且排在现读之前（锁住之后才读，才叫读—改—写串行）。
#[test]
fn hx2_the_config_writer_takes_the_cross_process_lock_before_it_reads() {
    let prod =
        guard_core::production_code(include_str!("../../../src/frontend/shell/src/config.rs"));
    let at = guard_core::find_pinned(&prod, "pub(crate) fn patch_config_at(").expect("写口不在了");
    let body = &prod[at..];
    let body = &body[..body.find("\nfn ").unwrap_or(body.len())];
    let lock = guard_core::find_pinned(body, "crate::platform::fs::hold_dir_lock(dir)")
        .expect("写口里拿跨进程锁不是恰好一处");
    let read_at =
        guard_core::find_pinned(body, "read_config_text(path)").expect("写口里现读不是恰好一处");
    assert!(
        lock < read_at,
        "跨进程锁排在现读之后 —— 读到的可能是别人写到一半之前的那一份"
    );
}

/// 🔴 临时件先落盘再换名（反过来 ⇒ 断电后换上去的可能是一份空文件，用户配置全丢）：写口落盘恰好经 `own.write` 一处，
/// 它落到全仓那一份原子写（`platform_core::atomic::write_atomic`），顺着转交到本体（`write_atomic_core`），本体里 `sync_all` 排在换上去之前。
#[test]
fn the_config_writer_syncs_the_temp_file_before_it_renames() {
    let prod =
        guard_core::production_code(include_str!("../../../src/frontend/shell/src/config.rs"));
    let at = guard_core::find_pinned(&prod, "pub(crate) fn patch_config_at(").expect("写口不在了");
    let body = &prod[at..];
    let body = &body[..body.find("\nfn ").unwrap_or(body.len())];
    guard_core::find_pinned(body, "own.write(name, ").expect("写口落盘不是恰好经 `own.write` 一处");
    let own_fs = guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/platform/own_fs.rs"
    ));
    guard_core::find_pinned(&own_fs, "platform_core::atomic::write_atomic(")
        .expect("`own_fs` 的原子写不是恰好经全仓那一份");
    let core = guard_core::production_code(include_str!(
        "../../../src/common/platform-core/src/atomic.rs"
    ));
    // 对外那一口一层层转交到做事的那一层（`write_atomic` → `_via` → `_via_settled` → `_core`）：每层恰好转交一处，对外那一口给的换上去是平台那一份 `replace`，
    // 落盘那一档（给了 `settle`）交到本体。
    let fn_body = |sig: &str| -> &str {
        let at = guard_core::find_pinned(&core, sig)
            .unwrap_or_else(|e| panic!("原子写的 `{sig}` 不在了：{e}"));
        let body = &core[at..];
        &body[..body.find("\n}").expect("函数体没收尾")]
    };
    guard_core::find_pinned(
        fn_body("pub fn write_atomic("),
        "write_atomic_via(path, tmp, create_tmp, fill, replace)",
    )
    .expect("对外那一口不是恰好一处转交、换上去给的不是平台那一份 `replace`");
    guard_core::find_pinned(
        fn_body("pub(crate) fn write_atomic_via("),
        "write_atomic_via_settled(path, tmp, create_tmp, fill, swap, settle_dir)",
    )
    .expect("中间那一层不是恰好一处转交到下一层");
    guard_core::find_pinned(
        fn_body("pub(crate) fn write_atomic_via_settled("),
        "write_atomic_core(path, tmp, create_tmp, fill, swap, Some(settle))",
    )
    .expect("落盘那一档不是恰好一处转交到本体、交的不是落盘那一档（`Some(settle)`）");
    let body = fn_body("fn write_atomic_core(");
    let sync = guard_core::find_pinned(body, ".sync_all()").expect("原子写里落盘不是恰好一处");
    // 落盘照「给了 `settle`」那一档开：开关写反，落盘那一档就不落盘。
    guard_core::find_pinned(body, "let synced = settle.is_some();")
        .expect("落盘那一档的开关不是恰好一处照「给了 `settle`」定");
    guard_core::find_pinned(body, "if synced { f.sync_all() }")
        .expect("落盘不是恰好一处、只在落盘那一档做");
    let swap =
        guard_core::find_pinned(body, "swap(tmp, path)").expect("原子写里换上去不是恰好一处");
    assert!(
        sync < swap,
        "落盘排在换上去之后 —— 换上去的那一份可能还没写到盘上"
    );
}

/// 路径超过 260 字符照样写得上（Windows 上换名要带长路径前缀；标准库自己补）。
#[test]
fn a_config_path_longer_than_260_characters_is_written() {
    let base = test_home::scratch("long");
    let mut dir = base.clone();
    while dir.as_os_str().len() < 300 {
        dir.push("abcdefghijklmnopqrstuvwxyz0123456789");
    }
    let file = dir.join("config.json");
    patch_config_at(&own_of(&file), &[set(&["a"], json!(1))]).unwrap();
    patch_config_at(&own_of(&file), &[set(&["a"], json!(2))]).unwrap();
    assert_eq!(read(&file), json!({"a": 2}));
    let _ = std::fs::remove_dir_all(&base);
}

/// 🔴 C-L3：monitor 那一把锁与后端第四层那一把是**同一把**（读后端源码对拍，异源）：两边各恰好一处调 `platform_core::dir::hold`，
/// 自己不再拿锁（没有自己的互斥量名 · 没有自己的 `flock`）⇒ 两边进内核同一张表、互斥。
#[test]
fn hx2_the_monitor_and_backend_dir_locks_are_the_same_kind_of_lock() {
    let mine = guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/platform/fs.rs"
    ));
    let theirs = guard_core::production_code(include_str!("../../../src/backend/platform/lock.rs"));
    for (who, src) in [("monitor", &mine), ("backend", &theirs)] {
        assert_eq!(
            src.matches("platform_core::dir::hold(dir)").count(),
            1,
            "{who} 那一份没有恰好一处调 `platform_core::dir::hold`"
        );
        for own in ["ccm-own-state-", "flock(", ".lock()"] {
            assert!(!src.contains(own), "{who} 那一份自己还在拿锁（`{own}`）");
        }
    }
}

/// 盘上那一步没成（这里：数据目录的位置被一个普通文件占着）⇒ 句子是「写入失败 · 那个目录 · 原因词」，系统原话进复制详情、不上句子。
#[test]
fn a_disk_failure_says_the_reason_word_and_keeps_the_os_text_in_the_detail() {
    let base = test_home::scratch("io");
    let blocker = base.join("occupied");
    std::fs::write(&blocker, b"x").unwrap();
    let path = blocker.join("sub").join("config.json");
    let edit = ConfigEdit::Set {
        path: vec!["theme".to_string()],
        value: serde_json::json!("dark"),
    };
    let Err(ConfigWriteError::Io(s)) = patch_config_at(&own_of(&path), &[edit]) else {
        panic!("父路径是个普通文件，写口居然没走盘上失败那一形");
    };
    assert!(s.said.contains("occupied"), "没说清是哪个目录：{s}");
    let raw = s.raw();
    assert!(
        !raw.is_empty() && !s.said.contains(&raw),
        "系统原话没进详情 / 还在句子里：{s} · {raw}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// 凭据文件不是前端整份读写的那份配置（同一个目录可以），`config.rs` 生产段也不认那个字段名。
#[test]
fn the_key_never_lands_in_the_config_file_the_frontend_rewrites_wholesale() {
    use creds_core::store;
    let cfg = super::resolve_config_path().expect("config path");
    let creds =
        super::resolve_monitor_data_dir()
            .expect("data dir")
            .join(relay_route_core::file_name_of(
                relay_route_core::APIKEY_CREDENTIALS_REL,
            ));
    assert_ne!(cfg, creds, "凭据落在了前端『读—改—写』整份的那个文件上");
    assert_eq!(cfg.parent(), creds.parent());
    let cfg_src =
        guard_core::production_code(include_str!("../../../src/frontend/shell/src/config.rs"));
    assert!(
        !cfg_src.contains(store::KEY_FIELD),
        "`config.rs` 的生产段里出现了 `{}` —— key 进了前端整份读写的那份配置",
        store::KEY_FIELD
    );
    // 正控：这个字段名在凭据模板里认得出。
    assert!(store::template().contains(store::KEY_FIELD));
}

/// 读上限与落点从声明表来（`relay_route_core::CONFIG_FILE`）：刚好上限那么大的一份读得出、写得进；多一个字节 ⇒
/// 读那一口报「超出上限」、写口拒写且盘上字节不变。表里改上限，这里的边界跟着变（期望只从表取，不另写数）。
#[test]
fn the_config_read_cap_comes_from_the_declaration_table() {
    let cap = relay_route_core::CONFIG_FILE.row.cap.bytes as usize;
    // 一份合法 JSON 对象，整份恰好 `n` 字节。
    let sized = |n: usize| {
        let shell = r#"{"pad":""}"#.len();
        format!(r#"{{"pad":"{}"}}"#, "x".repeat(n - shell))
    };
    let dir = test_home::scratch("cap");
    let file = dir.join("config.json");

    std::fs::write(&file, sized(cap)).unwrap();
    assert_eq!(
        load_config_at(&file).unwrap()["pad"].as_str().map(str::len),
        Some(cap - 10)
    );
    patch_config_at(&own_of(&file), &[set(&["a"], json!(1))]).expect("刚好上限那一份写不进");

    let over = sized(cap + 1);
    std::fs::write(&file, &over).unwrap();
    // 不用 `expect_err`：读出来的那份有几 MB，整份进 panic 原话没用。
    let Err(said) = load_config_at(&file) else {
        panic!("超了上限的读出来了")
    };
    assert!(
        copy_core::copy_matches("rsShellCmd.config.readFailed", &said.said),
        "{}",
        said.said
    );
    let Err(err) = patch_config_at(&own_of(&file), &[set(&["a"], json!(2))]) else {
        panic!("超了上限的被写了")
    };
    assert!(matches!(err, ConfigWriteError::Io(_)), "{err:?}");
    assert!(
        std::fs::read_to_string(&file).unwrap() == over,
        "盘上字节变了"
    );
    assert!(nothing_else_beside(&file), "留下了临时件");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 落点照表：数据目录里的那个名字是表里那一行的最后一截。
#[test]
fn the_config_path_is_the_declared_name_inside_the_data_dir() {
    let dir = PathBuf::from("/data");
    assert_eq!(config_path_in(&dir), dir.join("config.json"));
    assert_eq!(
        relay_route_core::CONFIG_FILE.row.rel,
        ".cc-monitor/config.json",
        "表里那一行该在家目录 `.cc-monitor/` 那一层（数据目录默认就是它）"
    );
}
