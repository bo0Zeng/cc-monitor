//! `accounts/relay/file_face.rs` 的判据 —— 这台机器上那份凭据文件的帧面读写口。
//!
//! # 买到的（全在本机临时目录上真读真写，不是源码扫描）
//!
//! - 写进去的那一行，**上游选择真的装得进表**：写口产出的文件交给生产段 `creds::load` ＋ `table::build`
//!   （中转进程里上游选择装表那两步），`(claude-code, 账号)` 那一行在表里、带 key。两侧异源：
//!   写的是本模块，读的是上游选择那条既有的装表路。
//! - 凭据文件写口那组性质在这一侧同样成立：别的行与两层的未知键一个不动 · 写的那一刻读盘 ·
//!   解析不了 ⇒ 拒绝且**逐字节不动** · 不留临时文件 · 文件只给本人（unix 位）。
//! - 🔴 明文不出这一层：两条应答（序列化之后的整串）里**零命中**那把 key（带正控：同一把尺子
//!   在写进去的文件里**数得到**它 —— 不然零命中可能只是尺子瞎了）。
//! - 入参闸：缺字段 / 账号 id 当不了路由段 / 空 key 各拒一次，且拒的时候**一个字节都没写**。
//!
//! # 买不到的
//!
//! - 「写的这一份 == 那台机器上中转读的那一份」：两边调**同一个函数、同一个家目录出处**
//!   （[`super::machine_path`] 与中转里的上游选择），那是构造上的事；
//!   拿两边的返回值互比是两侧同源的恒等（恒真），本族刻意不写。中转住常驻后端进程里、读的是同一个进程环境，才是这条的前提。
//! - 🔴 真远端 · 真 Windows（DACL 那一支）一格没跑过。

use super::*;

/// 判据照线上那一份喂（JSON 入参），经 typed 那一处收成类型（同生产），读回的掩码收成 `{masked}` 好按键看；盖住 `super::*` 里的同名口。
/// 号是 Claude 那一家的；夹具里写的号目录 `/h/…` 落到这一份写句柄的数据目录底下（末段不变 ⇒ 账号 id 不变），key 写进那里。
fn answer_set_at(own: &Own, args: &Value) -> FileFaceAnswer {
    let mut req: KeySetReq = crate::wire::typed::take(args)?;
    req.config_dir = dir_for(own, &req.config_dir);
    super::answer_set_at(own, &req).map(|v| serde_json::json!({ "masked": v.masked }))
}

/// 夹具号目录 `/h/…` ⇒ 沙箱里那一处（建好；照这一份写句柄的数据目录分开，几条判据并行不串）；别的写法原样（入参闸那几条要它原样被拒）。
/// 不落在数据目录底下：「被拒时连数据目录都没建」那几条照旧量得到。
fn dir_for(own: &Own, dir: &str) -> String {
    static DIRS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    match (dir.strip_prefix("/h/"), own.root()) {
        (Some(rest), Some(root)) => {
            let mine = root
                .as_path()
                .display()
                .to_string()
                .replace(['/', '\\', ':'], "_");
            let p = DIRS
                .get_or_init(|| test_home::scratch("ff-dirs"))
                .join(mine)
                .join(rest);
            std::fs::create_dir_all(&p).expect("建夹具号目录");
            p.display().to_string()
        }
        _ => dir.to_string(),
    }
}

/// 号目录里那一家存 key 的那一格（Claude：`.claude.json` 的 `primaryApiKey`）此刻是什么；没有 ⇒ `None`。
fn dir_key(own: &Own, dir: &str) -> Option<String> {
    let p = Path::new(&dir_for(own, dir)).join(".claude.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    v["primaryApiKey"].as_str().map(str::to_string)
}

/// 那份文件在临时「家目录」下的位置（与生产同一个落点：`<家>/.cc-monitor/<FILE_NAME>`，期望手写）。
fn file_in(home: &Path) -> PathBuf {
    home.join(".cc-monitor")
        .join(super::super::creds::APIKEY_FILE_NAME)
}

/// 夹具 key：**结构样本**，不是任何真 key。
const PLAIN: &str = "sk-FIXTURE-0123456789abcdef-NOT-A-REAL-KEY";

#[test]
fn a_written_row_is_really_loaded_by_upstream_selection() {
    let home = test_home::scratch("load");
    let f = file_in(&home);
    std::fs::create_dir_all(&home).unwrap();
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    let got = answer_set_at(
        &own,
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": "https://up.example.invalid"}),
    )
    .expect("写应当成功");
    assert_eq!(
        got["masked"],
        SecretKey::new(PLAIN).masked(),
        "回的掩码应当是号目录里那一格的掩码"
    );
    // key 只住号目录里那一家存 key 的那一格；表里那一行不带 key。
    assert_eq!(dir_key(&own, "/h/accts/work").as_deref(), Some(PLAIN));
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    assert!(
        doc["accounts"]["work"].get(store::KEY_FIELD).is_none(),
        "key 还写进了 key 表"
    );

    // ★ 交给上游选择装表那两步（生产段那条既有的路），而不是本模块自己再解析一遍。
    let loaded = super::super::creds::load(&f);
    assert!(
        loaded.problem.is_none(),
        "上游选择读不动写口产出的文件：{:?}",
        loaded.problem
    );
    let base = backend_relay::base_of("https://api.example.invalid").expect("夹具上游");
    let (table, rejected, _notes) =
        super::super::table::build(loaded.accounts, &|_| Some(("claude-code", base.clone())));
    assert!(
        rejected.is_empty(),
        "写进去的那一行被上游选择拒了：{} 条",
        rejected.len()
    );
    assert_eq!(table.len(), 1, "表里应当恰好这一行");
    assert!(
        table.lookup("claude-code", "work").is_some(),
        "上游选择按 (agent, 账号) 查不到写进去的那一行"
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn other_rows_and_unknown_keys_survive_and_the_disk_is_read_at_write_time() {
    let home = test_home::scratch("merge");
    let f = file_in(&home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    // 人手编过的一份：顶层未知键 · 另一条账号（带 base_url 与它自己的未知键）。
    let hand = r#"{
  "accounts": {
    "other": { "api_key": "sk-OTHER-FIXTURE", "base_url": "https://up.example.invalid", "note": "手写的" }
  },
  "zzz_unknown": 7
}"#;
    std::fs::write(&f, hand).unwrap();
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "authStyle": "x-api-key"}),
    )
    .expect("第一次写");
    // ★ 写的那一刻读盘：两次写之间**绕过写口**在盘上加一格，第二次写必须留着它。
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    doc["between_writes"] = json!("盘上后来加的");
    std::fs::write(&f, serde_json::to_string(&doc).unwrap()).unwrap();
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": "sk-SECOND-FIXTURE-KEY", "authStyle": "x-api-key"}),
    )
    .expect("第二次写");

    let after: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    assert_eq!(after["zzz_unknown"], 7, "顶层未知键被吃了");
    assert_eq!(
        after["between_writes"], "盘上后来加的",
        "两次写之间盘上加的那一格被陈旧副本盖掉了"
    );
    assert_eq!(
        after["accounts"]["other"]["api_key"], "sk-OTHER-FIXTURE",
        "别的行被改了"
    );
    assert_eq!(
        after["accounts"]["other"]["note"], "手写的",
        "别的行自己的未知键被吃了"
    );
    assert!(
        after["accounts"]["work"].get("api_key").is_none(),
        "key 进了 key 表"
    );
    assert_eq!(after["accounts"]["work"]["auth_style"], "x-api-key");
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    assert_eq!(
        dir_key(&own, "/h/accts/work").as_deref(),
        Some("sk-SECOND-FIXTURE-KEY")
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn an_unparseable_file_is_refused_and_left_byte_for_byte() {
    let home = test_home::scratch("badfile");
    let f = file_in(&home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    let broken = "{ \"accounts\": { \"work\": { \"api_key\": \"sk-x\" } ";
    std::fs::write(&f, broken).unwrap();
    let err = answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN}),
    )
    .unwrap_err();
    assert_eq!(
        err.code.as_deref(),
        Some("bad_file"),
        "解析不了应当回 bad_file，实得 {err:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        broken,
        "解析不了的文件被动过了"
    );
    // 「表里有哪几行」（`rows_at` 一份）：读坏了 ⇒ 零条。
    assert!(rows_at_with(&f, &|_| None).ids.is_empty());
    assert_no_residue(f.parent().unwrap());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn bad_arguments_are_refused_before_a_single_byte_is_written() {
    let home = test_home::scratch("args");
    let f = file_in(&home);
    std::fs::create_dir_all(&home).unwrap();
    // 入参从 `account` 换成 `configDir`（账号 id 由后端推）：坏形按新入参重写；还给 `account` 那一形也拒。
    let cases = [
        (json!({"key": PLAIN}), "缺 configDir"),
        (json!({"configDir": "/h/accts/work"}), "缺 key"),
        (
            json!({"configDir": "/h/accts/..", "key": PLAIN}),
            "configDir 推不出账号 id（最后一段是 ..）",
        ),
        (
            json!({"configDir": "/h/accts/a b", "key": PLAIN}),
            "推出的 id 带空白",
        ),
        (json!({"configDir": "", "key": PLAIN}), "configDir 空"),
        (
            json!({"configDir": "/h/accts/work", "key": "   "}),
            "key 全空白",
        ),
        (
            json!({"configDir": 3, "key": PLAIN}),
            "configDir 不是字符串",
        ),
        (
            json!({"configDir": "/h/accts/work", "account": "work", "key": PLAIN}),
            "还给了 account（旧形状）",
        ),
    ];
    for (args, what) in cases {
        let err = answer_set_at(
            &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
            &args,
        )
        .unwrap_err();
        assert_eq!(
            err.code.as_deref(),
            Some("bad_args"),
            "「{what}」应当是 bad_args，实得 {err:?}"
        );
        assert!(
            !err.said.contains(PLAIN),
            "「{what}」的报错文案里带着明文 key"
        );
        assert!(!f.exists(), "「{what}」被拒了，却写出了文件");
        assert!(
            !f.parent().unwrap().exists(),
            "「{what}」被拒了，却建出了目录"
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_plaintext_never_leaves_in_the_answer() {
    let home = test_home::scratch("plain");
    let f = file_in(&home);
    std::fs::create_dir_all(&home).unwrap();
    let set = answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": "https://up.example.invalid"}),
    )
    .unwrap();
    // 正控：同一把尺子（子串）在盘上那份文件里**数得到**它 —— 否则下面的零命中可能是尺子瞎了。
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    let on_disk =
        std::fs::read_to_string(Path::new(&dir_for(&own, "/h/accts/work")).join(".claude.json"))
            .unwrap();
    assert_eq!(
        on_disk.matches(PLAIN).count(),
        1,
        "正控：号目录那一份应当恰好含一次明文"
    );
    assert_eq!(
        std::fs::read_to_string(&f).unwrap().matches(PLAIN).count(),
        0,
        "明文进了 key 表"
    );
    for (name, v) in [("apikey-key-set", &set)] {
        let wire = serde_json::to_string(v).unwrap();
        assert_eq!(
            wire.matches(PLAIN).count(),
            0,
            "`{name}` 的应答里带着明文：{wire}"
        );
        // 更狠一格：明文里任何一段 ≥ 12 字符的子串都不许出现（掩码只留头尾几位）。
        let chars: Vec<char> = PLAIN.chars().collect();
        for w in chars.windows(12) {
            let piece: String = w.iter().collect();
            assert!(
                !wire.contains(&piece),
                "`{name}` 的应答里带着明文的一段 {piece:?}"
            );
        }
    }
    assert_eq!(rows_at_with(&f, &|_| None).ids, vec!["work".to_string()]);
    let _ = std::fs::remove_dir_all(&home);
}

/// 文件 0600；它那一层目录（`~/.cc-monitor`，也是后端的家）由这一下建出来时是 0700。
#[test]
fn the_written_file_is_owner_only_and_no_temp_file_is_left() {
    let home = test_home::scratch("perm");
    let f = file_in(&home);
    std::fs::create_dir_all(&home).unwrap();
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": "https://up.example.invalid"}),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&f).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "凭据文件不是只给本人：{mode:o}");
        let dir = std::fs::metadata(f.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir, 0o700, "数据目录建出来不是只给本人：{dir:o}");
    }
    assert_no_residue(f.parent().unwrap());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_missing_home_is_said_and_not_created_for_you() {
    let home = test_home::scratch("nohome");
    // 家目录本身不在：只许建数据目录这一层，不替人建家目录。
    let f = file_in(&home.join("not-there"));
    let err = answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": "https://up.example.invalid"}),
    )
    .unwrap_err();
    assert_eq!(err.code.as_deref(), Some("io_failed"), "实得 {err:?}");
    assert!(!home.join("not-there").exists(), "替人建了家目录");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn rows_that_cannot_be_a_route_segment_are_not_reported() {
    let home = test_home::scratch("rows");
    let f = file_in(&home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(
        &f,
        r#"{"accounts":{"ok-1":{"api_key":"sk-a"},"bad id":{"api_key":"sk-b"}}}"#,
    )
    .unwrap();
    assert_eq!(rows_at_with(&f, &|_| None).ids, vec!["ok-1".to_string()]);
    let _ = std::fs::remove_dir_all(&home);
}

/// 写口的临时文件名是确定的（`<FILE_NAME>.<pid>.tmp`）⇒ 直接问那一个名字在不在，不遍历目录。
fn assert_no_residue(dir: &Path) {
    let tmp = dir.join(format!(
        "{}.{}.tmp",
        super::super::creds::APIKEY_FILE_NAME,
        std::process::id()
    ));
    assert!(!tmp.exists(), "留下了临时文件：{}", tmp.display());
}

/// Base URL 跟着 key 写进**这台机器**那一份：给了 ⇒ 落进这一行、读回；
/// 只配 key（缺席 / null / 空串）⇒ **已有端点原样留着**；形状不对 ⇒ 整次不写（key 也不落，文件逐字节不动）。
#[test]
fn base_url_is_written_with_the_key_and_left_alone_when_only_the_key_changes() {
    let home = test_home::scratch("baseurl");
    let f = file_in(&home);
    std::fs::create_dir_all(&home).unwrap();
    // 端点照盘上那一行看（回包不带端点：两端零读者）。
    let base_on_disk = || {
        let doc = store::parse(&std::fs::read_to_string(&f).unwrap()).expect("解析");
        store::read_accounts(&doc)
            .into_iter()
            .find(|e| e.id == "work")
            .and_then(|e| e.base_url)
    };
    answer_set_at(&crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": " https://up.example.invalid/v1 "}),
    )
    .expect("带 Base URL 的写应当成功");
    assert_eq!(
        base_on_disk().as_deref(),
        Some("https://up.example.invalid/v1"),
        "写下的端点不对"
    );
    for only_key in [
        json!({"configDir": "/h/accts/work", "key": "sk-SECOND-FIXTURE"}),
        json!({"configDir": "/h/accts/work", "key": "sk-THIRD-FIXTURE", "baseUrl": null}),
        json!({"configDir": "/h/accts/work", "key": "sk-FOURTH-FIXTURE", "baseUrl": "  "}),
    ] {
        answer_set_at(
            &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
            &only_key,
        )
        .expect("只配 key 应当成功");
        assert_eq!(
            base_on_disk().as_deref(),
            Some("https://up.example.invalid/v1"),
            "只配 key 把已有端点动了：{only_key}"
        );
    }
    let before = std::fs::read(&f).unwrap();
    for bad in ["ftp://x", "https://", "up.example.invalid", "https://a b"] {
        let err = answer_set_at(
            &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
            &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": bad}),
        )
        .expect_err("坏形状还写了");
        assert_eq!(
            err.code.as_deref(),
            Some("bad_args"),
            "{bad:?} 应当是 bad_args，实得 {err:?}"
        );
        assert!(!err.said.contains(PLAIN), "报错里带着明文");
    }
    let err = answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": 3}),
    )
    .unwrap_err();
    assert_eq!(err.code.as_deref(), Some("bad_args"));
    assert_eq!(std::fs::read(&f).unwrap(), before, "形状不对却动了文件");
    // 与装表**同一个谓词**（`upstream_url_core::usable`）：装不进表的（明文非回环）写口当场拒、文件不动。
    let err = answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": "http://api.example.com"}),
    )
    .unwrap_err();
    assert_eq!(err.code.as_deref(), Some("bad_args"));
    assert_eq!(
        std::fs::read(&f).unwrap(),
        before,
        "装不进表的端点却写进去了"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 人手编的顶层键 · 顶层那一把旧 key（`KH2C3`：读得出来的一行，但**不再是写进去的地方**）一个字节不动；
/// 新的那一把落在 `accounts.<id>`；落盘按键名排序。期望全是手写字面量。
#[test]
fn gp1_a_program_write_keeps_everything_the_human_put_there() {
    let home = test_home::scratch("gp1-interleave");
    let f = file_in(&home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(
        &f,
        b"{\n  \"_note\": \"human changed this\",\n  \"my_own\": \"keep me\",\n  \"brand_new\": 7,\n  \"api_key\": \"OLD\"\n}\n",
    )
    .unwrap();
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/acct-x", "key": "NEW-KEY", "authStyle": "x-api-key"}),
    )
    .expect("写");
    let text = std::fs::read_to_string(&f).unwrap();
    let back: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(back["_note"], "human changed this", "人的编辑被盖掉了");
    assert_eq!(back["brand_new"], 7, "人新加的键被吃掉了");
    assert_eq!(back["my_own"], "keep me");
    assert!(
        back["accounts"]["acct-x"].get(store::KEY_FIELD).is_none(),
        "key 进了 key 表"
    );
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    assert_eq!(dir_key(&own, "/h/accts/acct-x").as_deref(), Some("NEW-KEY"));
    assert_eq!(
        back[store::KEY_FIELD],
        "OLD",
        "写侧把顶层那一把盖掉了 —— 那是老用户手上那份文件里唯一那把 key"
    );
    // 顺序稳定：四个各恰好出现一处的键按名字排。
    let at = |k: &str| {
        let hits: Vec<usize> = text
            .match_indices(&format!("\"{k}\""))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(hits.len(), 1, "`{k}` 不是恰好出现一处：{text}");
        hits[0]
    };
    let (ia, ib, ic, id) = (at("_note"), at("accounts"), at("brand_new"), at("my_own"));
    assert!(
        ia < ib && ib < ic && ic < id,
        "落盘不是按键名排序的：{text}"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 配一次 key 不许吃掉**同一行**上人手编的 `auth_style` / `base_url` / 未知键；别的行一个字节不动，
/// 也不许凭空给别的行加 `auth_style`。并且装回上游选择那一层之后那两格真的读得出来（不只是「JSON 里还在」）。
#[test]
fn gp1_a_saved_key_does_not_swallow_the_hand_written_upstream_or_auth_style() {
    let home = test_home::scratch("gp1-keep-row");
    let f = file_in(&home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(
        &f,
        b"{\n  \"accounts\": {\n    \"acct-x\": {\n      \"api_key\": \"OLD\",\n      \"auth_style\": \"x-api-key\",\n      \"base_url\": \"https://gw.example.com/anthropic\",\n      \"my_own\": \"keep me\"\n    },\n    \"acct-y\": {\n      \"api_key\": \"Y\"\n    }\n  }\n}\n",
    )
    .unwrap();
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/acct-x", "key": "NEW-KEY", "authStyle": "x-api-key"}),
    )
    .expect("写");
    let back: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    let row = &back["accounts"]["acct-x"];
    assert_eq!(
        row[store::AUTH_STYLE_FIELD],
        "x-api-key",
        "auth_style 被吃了：{back}"
    );
    assert_eq!(
        row[store::BASE_URL_FIELD],
        "https://gw.example.com/anthropic",
        "base_url 被吃了：{back}"
    );
    assert!(
        row.get(store::KEY_FIELD).is_none(),
        "表里旧的 key 那一格没摘：{back}"
    );
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    assert_eq!(
        dir_key(&own, "/h/accts/acct-x").as_deref(),
        Some("NEW-KEY"),
        "key 没进号目录"
    );
    assert_eq!(row["my_own"], "keep me");
    assert_eq!(back["accounts"]["acct-y"][store::KEY_FIELD], "Y");
    assert!(
        back["accounts"]["acct-y"]
            .get(store::AUTH_STYLE_FIELD)
            .is_none(),
        "给没写过 auth_style 的那一行凭空加了一格：{back}"
    );
    let doc = store::parse(&std::fs::read_to_string(&f).unwrap()).expect("解析");
    let rows = store::read_accounts(&doc);
    let x = rows
        .iter()
        .find(|e| e.id == "acct-x")
        .expect("acct-x 该读得出来");
    assert_eq!(
        x.auth_style,
        store::AuthStyleSetting::Known(store::AuthStyle::XApiKey)
    );
    assert_eq!(
        x.base_url.as_deref(),
        Some("https://gw.example.com/anthropic")
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 结构 —— 这一侧写口生产段里 `store::merge_key(`（写顶层那一格的唯一入口）零处，`merge_account_key(` 在（正控）；
/// 行为 —— 全新文件写一次，顶层那一格根本不被创建。
#[test]
fn gp1_the_write_side_never_targets_the_legacy_top_level_slot() {
    let src = guard_core::production_code(include_str!(
        "../../../../src/backend/accounts/relay/file_face.rs"
    ));
    assert!(
        src.contains("put_api_key("),
        "连写号目录那一格的那一口都没有 —— 取法坏了，下面恒 0"
    );
    assert_eq!(
        src.matches("store::merge_key(").count() + src.matches("merge_account_key(").count(),
        0,
        "写侧还有一处往 key 表里写 key（key 只住号目录；顶层 `{}` 那一行谁的会话都命中得了）",
        store::LEGACY_ACCOUNT_ID
    );
    let home = test_home::scratch("gp1-legacy-slot");
    let f = file_in(&home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/acct-fresh", "key": "KEY-FRESH", "authStyle": "bearer"}),
    )
    .expect("写");
    let back: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    assert!(
        back.get(store::KEY_FIELD).is_none(),
        "全新文件被写出了顶层那一格：{back}"
    );
    assert!(back["accounts"]["acct-fresh"]
        .get(store::KEY_FIELD)
        .is_none());
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    assert_eq!(
        dir_key(&own, "/h/accts/acct-fresh").as_deref(),
        Some("KEY-FRESH")
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// E2：「表里有哪几行」只有一份 —— [`rows_at`] == 上游选择装表**真收进表**的那几行。
///
/// 守的要求：「表里有哪几行」不许另算人群（`base_url` 写错的号界面说经本机中转、后端 404）· 「业务解释只有一个家」。
/// 夹具里四行进不了表（`base_url` 坏 · 明文非回环 · `auth_style` 认不出 · id 当不了路由段）、一行能进；
/// 正控：`store::read_accounts` 读得到全部五行（旧口径下前三行都算「有行」）。
#[test]
fn us1_the_rows_are_exactly_what_the_table_builder_keeps() {
    let dir = test_home::scratch("us1-rows");
    let path = dir.join("apikey-credentials.json");
    std::fs::write(
        &path,
        r#"{"accounts":{
            "good":{"api_key":"K1"},
            "bad-url":{"api_key":"K2","base_url":"ftp://nope"},
            "plain-off-loopback":{"api_key":"K3","base_url":"http://example.com/v1"},
            "odd-auth":{"api_key":"K4","auth_style":"no-such-style"},
            "bad id":{"api_key":"K5"}
        }}"#,
    )
    .unwrap();
    let doc = store::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(store::read_accounts(&doc).len(), 5, "正控：五行都读得到");
    assert_eq!(rows_at_with(&path, &|_| None).ids, vec!["good".to_string()]);
    // 默认上游旋钮认不出（那一刻中转也起不来）⇒ 零条；文件解析不了 ⇒ 零条。
    assert!(
        rows_at_with(&path, &|k| (k == "CCM_AGENT_UPSTREAM_CLAUDE_CODE")
            .then(|| "not a url".into()))
        .ids
        .is_empty()
    );
    std::fs::write(&path, "{ not json").unwrap();
    assert!(rows_at_with(&path, &|_| None).ids.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// **写口真写下的那一行，正是起会话那一发的成品用上的那一行**（跨两个读者：写口 `answer_set_at` → 人群 `rows_at` → 决策 `decide_launch`）。
/// 两侧异源：写的是写口，读的是上游选择装表那一条 ＋ 决策表。只配了一个号 ⇒ 另一个号不许被顺带配上；不落 `default` 那一行。
#[test]
fn us1_what_the_write_side_wrote_is_exactly_the_row_the_launch_answer_uses() {
    use super::super::endpoint::{relay_with, LaunchAccount};
    let dir = test_home::scratch("us1-same-source");
    let p = dir.join("apikey-credentials.json");
    let ask = |d: &str| LaunchAccount::Named {
        config_dir: d.to_string(),
    };
    let launch_relay_with = |a: &LaunchAccount, rows: &[String], l: &dyn Fn(u16) -> bool| {
        relay_with(
            "claude-code",
            a,
            false,
            false,
            relay_route_core::PORT,
            rows,
            &|p, _| l(p),
        )
    };
    // 非空对照排最前：还没写的时候，成品说「不注入」。
    assert!(launch_relay_with(
        &ask("/h/.claude-alt/acct-one"),
        &rows_at_with(&p, &|_| None).ids,
        &|_| true
    )
    .unwrap()
    .is_none());
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(p.parent().expect("表所在的那一层")),
        &json!({"configDir":"/h/.claude-alt/acct-one","key":"KEY-FOR-ONE","authStyle":"bearer"}),
    )
    .expect("写");
    let rows = rows_at_with(&p, &|_| None);
    assert_eq!(
        launch_relay_with(&ask("/h/.claude-alt/acct-one"), &rows.ids, &|_| true)
            .unwrap()
            .as_deref(),
        Some("http://127.0.0.1:8788/s/claude-code/acct-one"),
        "写口写下的那一行，起会话的成品没用上（表里：{rows:?}）"
    );
    assert!(
        launch_relay_with(&ask("/h/.claude-alt/acct-two"), &rows.ids, &|_| true)
            .unwrap()
            .is_none()
    );
    // 账号清单徽章那一格（`accounts-list` 并表）问的同一个人群判定。
    assert_eq!(
        acct_core::apikey_routed_subset(
            &[
                "/h/.claude-alt/acct-one".to_string(),
                "/h/.claude-alt/acct-two".to_string()
            ],
            &rows.ids
        ),
        vec!["/h/.claude-alt/acct-one".to_string()]
    );
    assert!(
        !rows.ids.iter().any(|r| r == store::LEGACY_ACCOUNT_ID),
        "写口落在 `default` 那一行上：{rows:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 🔴 W1：**账号 id 由这台后端按全仓唯一那份规则从 `configDir` 推**（`acct_core::apikey_account_id_of_dir`）。
///
/// 表「`creds.apikey` 写 … 迁了要么后端收 configDir、要么前端推 —— 前者可做」＋ `KH2C1`（前端一个字都不推账号 id）；
/// （`creds.apikey` 经 `chan.call`）。期望的 id 由规则那一份现算（异源：不是本模块自己再写一个 basename）。
#[test]
fn hx2_the_account_id_is_derived_here_from_the_config_dir() {
    let home = test_home::scratch("hx2-derive");
    let f = file_in(&home);
    let dir = "/h/u/.claude-alt/team-work";
    let want = acct_core::apikey_account_id_of_dir(dir).expect("规则推得出");
    answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": dir, "key": PLAIN, "authStyle": "bearer"}),
    )
    .expect("写应当成功");
    assert_eq!(
        rows_at(&f).ids,
        vec![want.clone()],
        "写进去的那一行不是规则推出的那个 id"
    );
    // 说不出 id ⇒ 报错、不回落到顶层那一格；文件逐字节不变、话里不带明文。
    let before = std::fs::read(&f).unwrap();
    for bad in ["", "   ", "/", "/h/accts/.."] {
        assert_eq!(
            acct_core::apikey_account_id_of_dir(bad),
            None,
            "{bad:?} 规则那一侧推得出 —— 用例选错了"
        );
        let err = answer_set_at(
            &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
            &json!({"configDir": bad, "key": "KEY-SHOULD-NOT-LAND"}),
        )
        .unwrap_err();
        assert_eq!(err.code.as_deref(), Some("bad_args"), "{bad:?}");
        assert!(
            !err.said.contains("KEY-SHOULD-NOT-LAND"),
            "报错里带着明文：{err:?}"
        );
        assert_eq!(
            std::fs::read(&f).unwrap(),
            before,
            "{bad:?} 被拒了，文件却变了"
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[cfg(unix)]
#[test]
fn an_unreadable_table_hands_its_raw_to_the_detail_not_the_sentence() {
    // 那份表谁都读不了（权限 000）⇒ 读不出来：`io_failed`，下层原话跟着失败走（进复制详情），不上句子。
    use std::os::unix::fs::PermissionsExt;
    let home = test_home::scratch("noread");
    let f = file_in(&home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, "{}").unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
    let err = answer_set_at(
        &crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层")),
        &json!({"configDir": "/h/accts/work", "key": PLAIN}),
    )
    .unwrap_err();
    assert_eq!(err.code.as_deref(), Some("io_failed"), "实得 {err:?}");
    let raw = err.raw.as_deref().expect("原话丢了");
    assert!(!err.said.contains(raw), "原话上了句子：{err:?}");
    let _ = std::fs::remove_dir_all(&home);
}

/// 进程内那一份（后端建号那一路读它；帧面 `apikey-key-set` 只回空回执）：带端点 · 只配 key —— 读回的都是盘上那一行的掩码。
#[test]
fn the_key_set_answers_the_mask_read_back_from_disk() {
    let home = test_home::scratch("bytes");
    let own = crate::platform::fs::Own::issue_data_at(&home);
    let a = answer_set_at(
        &own,
        &json!({"configDir": "/h/accts/work", "key": PLAIN, "baseUrl": "https://api.example.com"}),
    )
    .expect("写");
    let b = answer_set_at(&own, &json!({"configDir": "/h/accts/work", "key": PLAIN})).expect("写");
    assert_eq!(
        [a, b],
        [
            json!({"masked": "••••••••-KEY"}),
            json!({"masked": "••••••••-KEY"})
        ]
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 入参解码那一刻明文就包进 `SecretKey`：整份入参照 `{:?}` 印出来也不带明文（错误路径里顺手印入参是泄漏的大头）。
#[test]
fn the_key_is_sealed_from_the_moment_the_request_is_decoded() {
    let marker = "sk-marker-7f3a9c";
    let req: KeySetReq = crate::wire::typed::take(&serde_json::json!({
        "configDir": "/h/.cc-monitor/accounts/k",
        "key": marker,
    }))
    .expect("合法入参");
    let printed = format!("{req:?}");
    assert!(!printed.contains(marker), "{printed}");
    assert!(
        printed.contains("/h/.cc-monitor/accounts/k"),
        "正控：别的格照印 {printed}"
    );
}

/// ② 不发鉴权头：`authStyle: none` 不收 key ⇒ 那一行写下 `none`、没有 key，装得进表、照 `rows_at` 也有它；
/// 原来有 key 的那一行改成 `none` ⇒ key 摘掉；`none` 带 key · 别的鉴权式不带 key（新行）⇒ 拒、一个字节不写。
#[test]
fn no_auth_rows_take_no_key_and_drop_an_old_one() {
    let home = test_home::scratch("noauth");
    let f = file_in(&home);
    std::fs::create_dir_all(&home).unwrap();
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    let got = answer_set_at(
        &own,
        &json!({"configDir": "/h/accts/local", "authStyle": "none", "baseUrl": "http://127.0.0.1:18002"}),
    )
    .expect("不发头的那一行不要 key");
    assert_eq!(got["masked"], Value::Null, "没有 key 却回了掩码");
    let doc = store::parse(&std::fs::read_to_string(&f).unwrap()).unwrap();
    let row = &doc[store::ACCOUNTS_FIELD]["local"];
    assert_eq!(row[store::AUTH_STYLE_FIELD], "none");
    assert!(row.get(store::KEY_FIELD).is_none());
    assert_eq!(rows_at_with(&f, &|_| None).ids, vec!["local".to_string()]);

    answer_set_at(&own, &json!({"configDir": "/h/accts/keyed", "key": PLAIN})).expect("写");
    answer_set_at(
        &own,
        &json!({"configDir": "/h/accts/keyed", "authStyle": "none"}),
    )
    .expect("改成不发头");
    let doc = store::parse(&std::fs::read_to_string(&f).unwrap()).unwrap();
    assert!(
        doc[store::ACCOUNTS_FIELD]["keyed"]
            .get(store::KEY_FIELD)
            .is_none(),
        "改成不发头之后旧 key 还在"
    );

    // 不发头的号号目录里也要有一格（不然那一家当没登录、弹登录）：没给 key ⇒ 那一格写占位；给了 ⇒ 照写，那一行上去的请求照样不带鉴权头。
    assert_eq!(
        dir_key(&own, "/h/accts/local").as_deref(),
        Some(NO_AUTH_KEY)
    );
    answer_set_at(
        &own,
        &json!({"configDir": "/h/accts/x", "authStyle": "none", "key": PLAIN}),
    )
    .expect("不发头的号给了 key 也收（只给那一家看）");
    assert_eq!(dir_key(&own, "/h/accts/x").as_deref(), Some(PLAIN));

    let before = std::fs::read(&f).unwrap();
    for bad in [
        json!({"configDir": "/h/accts/y", "authStyle": "bearer"}),
        json!({"configDir": "/h/accts/z"}),
        json!({"configDir": "/h/accts/w", "authStyle": "basic", "key": PLAIN}),
    ] {
        let e = answer_set_at(&own, &bad).expect_err("该拒");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad}");
    }
    assert_eq!(std::fs::read(&f).unwrap(), before, "拒了还写了");
    let _ = std::fs::remove_dir_all(&home);
}

/// ③ 模型名映射写进那一行：给了的档照写，空串摘掉那一档；只改映射不用再交 key。
#[test]
fn model_names_are_written_into_the_row() {
    let home = test_home::scratch("models");
    let f = file_in(&home);
    std::fs::create_dir_all(&home).unwrap();
    let own = crate::platform::fs::Own::issue_data_at(f.parent().expect("表所在的那一层"));
    answer_set_at(
        &own,
        &json!({"configDir": "/h/accts/m", "key": PLAIN, "models": {"main": "big", "small": "tiny"}}),
    )
    .expect("写");
    answer_set_at(
        &own,
        &json!({"configDir": "/h/accts/m", "models": {"small": ""}}),
    )
    .expect("只改映射");
    let doc = store::parse(&std::fs::read_to_string(&f).unwrap()).unwrap();
    let row = &doc[store::ACCOUNTS_FIELD]["m"];
    assert_eq!(row[store::MODELS_FIELD], json!({"main": "big"}));
    assert!(row.get(store::KEY_FIELD).is_none(), "key 进了 key 表");
    assert_eq!(
        dir_key(&own, "/h/accts/m").as_deref(),
        Some(PLAIN),
        "只改映射把 key 动了"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 搬家判据的夹具：数据目录里一份旧 key 表（`rows` 原样写），账号库里 `accts` 这几个号（Claude 那一家，号目录在 `<根>/accts/<名>`）。
fn moving(
    tag: &str,
    rows: &str,
    accts: &[&str],
) -> (Own, PathBuf, PathBuf, acct_core::AccountBook) {
    let root = test_home::scratch(tag);
    let data = root.join(".cc-monitor");
    std::fs::create_dir_all(&data).unwrap();
    let f = data.join(super::super::creds::APIKEY_FILE_NAME);
    std::fs::write(&f, rows).unwrap();
    let book = acct_core::AccountBook {
        accounts: accts
            .iter()
            .map(|n| {
                let d = root.join("accts").join(n);
                std::fs::create_dir_all(&d).unwrap();
                acct_core::ManifestAccount {
                    name: (*n).to_string(),
                    config_dir: Some(d.display().to_string()),
                    ..Default::default()
                }
            })
            .collect(),
    };
    (Own::issue_data_at(&data), f, root, book)
}

fn conf_key(root: &Path, name: &str) -> Option<String> {
    let v: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("accts").join(name).join(".claude.json")).ok()?,
    )
    .ok()?;
    v["primaryApiKey"].as_str().map(str::to_string)
}

/// ★ 旧 key 表里的 key 一次搬进号目录：号目录里没有 ⇒ 写进去（连同首启那一格）；同一把 ⇒ 认它；另一把 ⇒ 照号目录、出一句；
/// 对不上号的行原样留着、出一句；搬了的那几行从表里摘掉 key，别的格（端点）留着。key 是造的。
#[test]
fn old_keys_move_into_the_account_directories_once() {
    let rows = r#"{"accounts":{
        "fresh":{"api_key":"KEY-FRESH","base_url":"https://up.example.invalid"},
        "same":{"api_key":"KEY-SAME"},
        "other":{"api_key":"KEY-IN-TABLE"},
        "orphan":{"api_key":"KEY-ORPHAN"}
    }}"#;
    let (own, f, root, book) = moving("move", rows, &["fresh", "same", "other"]);
    std::fs::write(
        root.join("accts/same/.claude.json"),
        r#"{"primaryApiKey":"KEY-SAME"}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("accts/other/.claude.json"),
        r#"{"primaryApiKey":"KEY-IN-DIR"}"#,
    )
    .unwrap();
    let mut out = Vec::new();
    let said = migrate_keys(&own, Some(&book), None, &mut out);
    let log = String::from_utf8(out).unwrap();
    assert_eq!(said, 2, "该说两句（另一把 · 对不上号）：{log}");
    for k in [
        "KEY-FRESH",
        "KEY-SAME",
        "KEY-IN-TABLE",
        "KEY-IN-DIR",
        "KEY-ORPHAN",
    ] {
        assert!(!log.contains(k), "说的话里带着 key：{log}");
    }
    assert_eq!(conf_key(&root, "fresh").as_deref(), Some("KEY-FRESH"));
    let fresh: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("accts/fresh/.claude.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(fresh["hasCompletedOnboarding"], true, "首启那一格没写");
    assert_eq!(conf_key(&root, "same").as_deref(), Some("KEY-SAME"));
    assert_eq!(
        conf_key(&root, "other").as_deref(),
        Some("KEY-IN-DIR"),
        "号目录那一把被盖了"
    );
    let t: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    for id in ["fresh", "same", "other"] {
        assert!(
            t["accounts"][id].get(store::KEY_FIELD).is_none(),
            "{id} 的 key 还在表里"
        );
    }
    assert_eq!(
        t["accounts"]["fresh"][store::BASE_URL_FIELD],
        "https://up.example.invalid"
    );
    assert_eq!(
        t["accounts"]["orphan"][store::KEY_FIELD],
        "KEY-ORPHAN",
        "对不上号的行被动了"
    );
    // 再起一次：没什么可搬的，一句都不说。
    let mut again = Vec::new();
    assert_eq!(
        migrate_keys(&own, Some(&book), None, &mut again),
        1,
        "只剩对不上号那一句"
    );
}

/// ★ 有一个号写不成 ⇒ 表整份不动（下次起来再搬）。号目录被一份普通文件占着 ⇒ 写不成。key 是造的。
#[test]
fn a_move_that_cannot_write_every_key_leaves_the_table_alone() {
    let rows = r#"{"accounts":{"ok":{"api_key":"KEY-OK"},"stuck":{"api_key":"KEY-STUCK"}}}"#;
    let (own, f, root, book) = moving("move-stuck", rows, &["ok", "stuck"]);
    std::fs::remove_dir_all(root.join("accts/stuck")).unwrap();
    std::fs::write(root.join("accts/stuck"), b"not a directory").unwrap();
    let before = std::fs::read(&f).unwrap();
    let mut out = Vec::new();
    migrate_keys(&own, Some(&book), None, &mut out);
    assert_eq!(std::fs::read(&f).unwrap(), before, "有一个没写成，表却动了");
}

/// ★ 本地号（`table::local_of`）与「表里有哪几行」出自同一次读表：[`rows_at_with`] 交的那一份带着每一家的本地号那几行。
/// 第三方端点 ＋ 映射 ⇒ 是；只有端点 · 只有映射 · 进不了表的那一行（鉴权式认不出）⇒ 不是；坏文件 ⇒ 一行都不是。
#[test]
fn the_local_rows_come_from_the_same_read_as_the_routed_rows() {
    let dir = test_home::scratch("local-rows");
    let path = dir.join("apikey-credentials.json");
    std::fs::write(
        &path,
        r#"{"accounts":{
            "hn":{"base_url":"http://127.0.0.1:18002","auth_style":"none","models":{"main":"fixture-model"}},
            "proxy":{"api_key":"K1","base_url":"https://up.example.invalid/v1"},
            "renamed":{"api_key":"K2","models":{"main":"fixture-model"}},
            "odd-auth":{"base_url":"http://127.0.0.1:18003","auth_style":"no-such-style","models":{"main":"fixture-model"}}
        }}"#,
    )
    .unwrap();
    let rows = rows_at_with(&path, &|_| None);
    let claude = "claude-code";
    assert!(
        rows.has("hn") && rows.has("proxy") && rows.has("renamed"),
        "正控：三行进了表 {rows:?}"
    );
    assert!(rows.local(claude, "hn"), "第三方端点 ＋ 映射 ⇒ 本地号");
    assert!(!rows.local(claude, "proxy"), "只有端点 ⇒ 不是");
    assert!(!rows.local(claude, "renamed"), "只有映射 ⇒ 不是");
    assert!(!rows.local(claude, "odd-auth"), "进不了表的那一行 ⇒ 不是");
    std::fs::write(&path, "{ not json").unwrap();
    assert!(
        !rows_at_with(&path, &|_| None).local(claude, "hn"),
        "坏文件 ⇒ 一行都不是"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
