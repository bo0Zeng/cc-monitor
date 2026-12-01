use super::*;

fn production() -> String {
    guard_core::production_code(include_str!("../../../src/common/creds-core/src/perm.rs"))
}

/// ★★ **文件只给本人的机检那一半：Windows 那半不许是「无操作」。**
///
/// # 窗口有界 + 次数钉死（`KP4` 那两个价钱，一个都不省）
///
/// `KP4` 逐字记着：零命中守卫「读起来有牙」而审计一刀就绕过去了，
/// 原因是窗口是 `[\s\S]*?`（无界）+ 登记表把次数登记成 `null`（不钉次数）。
/// ⇒ 这里的窗口是**那个函数的函数体**（花括号配平切出来），并带**两条反空真自检**：
/// 切不出函数体 ⇒ 红；切出来跨进下一个 item ⇒ 红。次数一律用**相等断言**。
#[test]
fn the_windows_half_is_not_a_no_op() {
    let prod = production();
    // ① **派发点**：`create_private` 里 Windows 那一支必须真的去调带 DACL 建文件的那一半，恰好一次，
    //    否则下一条（`the_windows_create_path_really_creates_with_a_dacl`）守的是一段死代码。
    let cp = fn_body(&prod, "pub fn create_private")
        .expect("切不出 `create_private` 的函数体 —— 本条按红处理，不是绿");
    assert!(
        !cp.contains("\nfn ") && !cp.contains("\npub fn "),
        "窗口跨进了下一个函数 —— 窗口无界，下面的断言不算数"
    );
    assert_eq!(
        cp.matches("windows_create_owner_only(").count(),
        1,
        "`create_private` 没有恰好一次派发到 Windows 那半 —— 那半就成了没人调的代码"
    );
    // ② 第三类平台**不许凭空返回成功**（backend `fallback_guard` 那条道理的同款）。
    let compact: String = cp.split_whitespace().collect();
    assert!(
        compact.contains("copy_text(\"credsPerm.createPrivate.unsupported\""),
        "`create_private` 的非 unix/windows 分支没有诚实报错"
    );
    assert!(
        compact.contains("Err(std::io::Error::new("),
        "`create_private` 的非 unix/windows 分支回的不是错"
    );
    // ③ **断继承**：DACL 那一句以 `D:P` 开头（`P` = protected，父目录的继承项不回来）。
    //    少了它就是「DACL 设上了但继承项还会回来」—— 看起来做了的形状。
    let sddl = fn_body(&prod, "fn owner_only_sddl").expect("切不出 `owner_only_sddl`");
    assert_eq!(
        sddl.matches("\"D:P(A;;FA;;;{user_sid})(A;;FA;;;SY)\"")
            .count(),
        1,
        "只给本人那一句 SDDL 变了（要 `D:P` 断继承 ＋ 本人与 SYSTEM 全权，别的一个都没有）：{sddl}"
    );
}

/// 取一个函数的函数体（含花括号）。**只认签名的行首锚点**，且要求它恰好出现一次。
fn fn_body<'a>(src: &'a str, sig: &str) -> Option<&'a str> {
    let hits = src.matches(sig).count();
    if hits != 1 {
        return None; // 0 = 找不着；>1 = 认不准，两种都按切不出处理
    }
    let at = src.find(sig)?;
    let open = src[at..].find('{')? + at;
    let b = src.as_bytes();
    let (mut depth, mut i) = (0i32, open);
    while i < src.len() {
        match b[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&src[open..=i]);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// ★ **`windows_create_owner_only` 的机检覆盖**〔D2 硬伤，08-27〕。
///
/// # 它为什么在 D1 那轮是**零覆盖**
///
/// D1 补 `create_private` 时，Unix 那半有行为判据（`a_file_created_through_create_private_is_born_owner_only`），
/// 而 Windows 那半**一条都没有** —— 那台机器上跑不了它的行为，于是就什么都没写。
/// ⚠ 「跑不了行为」不等于「什么都判不了」：**它长什么样是判得了的**，
/// 而这一格恰恰是隔壁 `the_windows_half_is_not_a_no_op` 已经证明有价值的那一类
/// （`MU5` 实测：把 Windows 半改成无操作，只有机检会红）。
///
/// # 它钉四样（每样都钉次数，不是钉「有没有」）
#[test]
fn the_windows_create_path_really_creates_with_a_dacl() {
    let prod = production();
    let body = fn_body(&prod, "fn windows_create_owner_only")
        .expect("切不出 `windows_create_owner_only` 的函数体 —— 本条按红处理，不是绿");
    assert!(
        !body.contains("\nfn ") && !body.contains("\npub fn "),
        "窗口跨进了下一个函数 —— 窗口无界，下面的断言不算数"
    );
    assert!(body.len() > 300, "窗口只有 {} 字节 —— 切法坏了", body.len());

    // ① 真的去**建**文件，恰好一次。
    assert_eq!(
        body.matches("CreateFileW(").count(),
        1,
        "Windows 那半调 `CreateFileW` 的次数不对 —— 0 次 = 它根本没建文件"
    );
    // ② 建的时候**带着安全描述符**（这就是「出生即窄」在 Windows 上的落法）。
    assert_eq!(
        body.matches("Some(&sa as *const SECURITY_ATTRIBUTES)")
            .count(),
        1,
        "`CreateFileW` 没把 `SECURITY_ATTRIBUTES` 传进去 —— \
             那它就是按父目录的继承 ACL 建出来的，和 Unix 上按 umask 建是同一个病"
    );
    // ③ `CREATE_NEW` = `O_EXCL` 的对应物：已存在就失败，不跟随、不截断。
    //
    // ⚠ needle 末尾那个换行是**改过一次的**，而这已经是这里**第三次**同一个错：
    //   裸符号名会把 `use` 那一行也数进去（实测「2 次，应当 1 次」）。
    //   前两次是 `PROTECTED_DACL_SECURITY_INFORMATION`（段一）与
    //   `expose_for_auth_header(`（D1，那次数到的是**定义**）。
    //   ⇒ 记在这里当路标：**数一个符号「用了几次」时，先想清楚 `use` 算不算一次。**
    assert_eq!(
        body.matches("CREATE_NEW,\n").count(),
        1,
        "创建方式不是 `CREATE_NEW` —— 那会跟随并截断一个已存在的东西（含别人预置的链接），\
             而那时权限是**它的**不是我们的"
    );
    // ④ ★ **两条路必须共用同一句 SDDL** —— 各写一份的那天没有任何东西会说。
    assert_eq!(
        body.matches("owner_only_sddl(").count(),
        1,
        "建文件那条路没有走 `owner_only_sddl` —— 「只给本人」那一句就有了两份"
    );
}

/// Unix 上「过宽」的判断，以及它**说不说得清怎么修**。
#[test]
fn a_unix_mode_wider_than_owner_only_is_called_out_with_a_fix() {
    let unix = |mode| Protection::Unix {
        mode,
        owner: 1000,
        owner_name: None,
        me: 1000,
    };
    assert_eq!(judge(&unix(0o600)), Verdict::OwnerOnly);
    assert_eq!(judge(&unix(0o400)), Verdict::OwnerOnly);
    // 分母 = 我列出的这 4 形（组可读 / 其他可读 / 全开 / 只多一位）。
    for mode in [0o640, 0o604, 0o666, 0o602] {
        match judge(&unix(mode)) {
            Verdict::TooWide { how, fix } => {
                assert!(
                    how.contains(&format!("{mode:04o}")),
                    "说法里没有实际 mode：{how}"
                );
                assert!(fix.contains("chmod 600"), "没说清怎么修：{fix}");
            }
            other => panic!("mode {mode:04o} 应当判过宽，实得 {other:?}"),
        }
    }
}

/// 0600 但属主是别人 ⇒ 过宽（属主读得到、还改得了权限），说出属主是谁：翻得出用户名就写名，翻不出给 uid。
#[test]
fn an_owner_only_mode_held_by_someone_else_is_too_wide() {
    let held = |owner_name: Option<&str>| match judge(&Protection::Unix {
        mode: 0o600,
        owner: 1001,
        owner_name: owner_name.map(str::to_string),
        me: 1000,
    }) {
        Verdict::TooWide { how, .. } => how,
        other => panic!("属主是别人应当判过宽，实得 {other:?}"),
    };
    assert!(held(None).contains("1001"), "{}", held(None));
    let named = held(Some("guest"));
    assert!(
        named.contains("guest") && !named.contains("1001"),
        "{named}"
    );
}

/// Unix 的说法照实际开着的位：哪一类（同组 · 其他）· 能做什么（可读 · 可写 · 可读写）；只开执行位碰不到内容 ⇒ 不算宽。
#[test]
fn the_unix_wording_says_who_can_do_what() {
    let how = |mode| match judge(&Protection::Unix {
        mode,
        owner: 1000,
        owner_name: None,
        me: 1000,
    }) {
        Verdict::TooWide { how, .. } => how,
        other => panic!("mode {mode:04o} 应当判过宽，实得 {other:?}"),
    };
    let t = |k: &str| copy_text(k, &[]);
    let part = |who: &str, can: &str| {
        copy_text(
            "credsPerm.judge.whoCan",
            &[("who", &t(who)), ("can", &t(can))],
        )
    };
    let group_read = part("credsPerm.judge.group", "credsPerm.judge.canRead");
    let g = how(0o640);
    assert!(
        g.contains(&group_read) && !g.contains(&t("credsPerm.judge.others")),
        "{g}"
    );
    let w = how(0o620);
    assert!(
        w.contains(&part("credsPerm.judge.group", "credsPerm.judge.canWrite")),
        "只开了组写 ⇒ 说可写，不说可读：{w}"
    );
    let all = how(0o646);
    assert!(
        all.contains(&group_read)
            && all.contains(&part(
                "credsPerm.judge.others",
                "credsPerm.judge.canReadWrite"
            )),
        "{all}"
    );
    for mode in [0o700, 0o710, 0o701, 0o611] {
        assert_eq!(
            judge(&Protection::Unix {
                mode,
                owner: 1000,
                owner_name: None,
                me: 1000,
            }),
            Verdict::OwnerOnly,
            "mode {mode:04o}：只开执行位碰不到内容"
        );
    }
}

const ME: &str = "S-1-5-21-1-2-3-1001";
const OTHER: &str = "S-1-5-21-1-2-3-1002";
/// `FILE_ALL_ACCESS`。
const FA: u32 = 0x001f_01ff;

fn ace(allow: bool, who: &str, mask: u32) -> Ace {
    Ace {
        allow,
        who: who.to_string(),
        name: None,
        mask,
    }
}

fn win(owner: &str, dacl: Option<Vec<Ace>>) -> Verdict {
    judge(&Protection::Windows {
        owner: owner.to_string(),
        owner_name: None,
        me: ME.to_string(),
        dacl,
    })
}

fn wide_how(v: Verdict) -> String {
    match v {
        Verdict::TooWide { how, .. } => how,
        other => panic!("应当判过宽，实得 {other:?}"),
    }
}

/// Windows 的说法照那一条（几条并起来）的实际掩码：只给读 ⇒ 可读 · 只给写 ⇒ 可写 · 都给 ⇒ 可读写，改得了权限另说；
/// 能翻成账号名就写名，翻不出给 SID（属主那一句同）。
#[test]
fn the_windows_wording_follows_the_mask_and_names_the_account() {
    let t = |k: &str| copy_text(k, &[]);
    let can = |who: &str, can: String| {
        copy_text("credsPerm.judge.whoCan", &[("who", who), ("can", &can)])
    };
    let sep = t("kit.text.sep");
    let with = |extra: Vec<Ace>| {
        let mut dacl = vec![ace(true, ME, FA)];
        dacl.extend(extra);
        wide_how(win(ME, Some(dacl)))
    };
    let named = |mask: u32| Ace {
        name: Some("PC\\Guest".into()),
        ..ace(true, OTHER, mask)
    };
    // icacls 加的只读（`R` ＝ 0x120089）⇒ 可读，点名账号名、不给 SID。
    let r = with(vec![named(0x0012_0089)]);
    assert!(
        r.contains(&can("PC\\Guest", t("credsPerm.judge.canRead"))),
        "{r}"
    );
    assert!(!r.contains(OTHER), "翻得出名就不给 SID：{r}");
    // 只写数据 ⇒ 可写；翻不出名 ⇒ 给 SID。
    let w = with(vec![ace(true, OTHER, 0x2)]);
    assert!(
        w.contains(&can(OTHER, t("credsPerm.judge.canWrite"))),
        "{w}"
    );
    // 读一条 ＋ 写一条（同一个主体）⇒ 并成可读写，只列一次。
    let rw = with(vec![named(0x1), named(0x4)]);
    assert!(
        rw.contains(&can("PC\\Guest", t("credsPerm.judge.canReadWrite"))),
        "{rw}"
    );
    assert_eq!(rw.matches("PC\\Guest").count(), 1, "{rw}");
    // 全权 ⇒ 可读写 ＋ 可改权限；只有改 DACL ⇒ 只说可改权限。
    let full = with(vec![named(FA)]);
    let both = [
        t("credsPerm.judge.canReadWrite"),
        t("credsPerm.judge.canChangePerms"),
    ]
    .join(&sep);
    assert!(full.contains(&can("PC\\Guest", both)), "{full}");
    let dac = with(vec![named(0x4_0000)]);
    assert!(
        dac.contains(&can("PC\\Guest", t("credsPerm.judge.canChangePerms"))),
        "{dac}"
    );
    // 两个主体各自一段。
    let two = with(vec![named(0x1), ace(true, "S-1-1-0", FA)]);
    assert!(two.contains(&t("plan.page.listSep")), "{two}");
    // 属主那一句：翻得出名写名。
    let owner = wide_how(judge(&Protection::Windows {
        owner: OTHER.into(),
        owner_name: Some("PC\\Guest".into()),
        me: ME.into(),
        dacl: Some(vec![ace(true, ME, FA)]),
    }));
    assert!(
        owner.contains("PC\\Guest") && !owner.contains(OTHER),
        "{owner}"
    );
}

/// 「过宽」的 Windows 那半：白名单（本人 · SYSTEM · Administrators），逐条读 ACE。
#[test]
fn a_windows_dacl_is_judged_against_a_whitelist() {
    // 只有本人 ＋ SYSTEM ＋ Administrators ⇒ 只给本人。
    let tight = vec![
        ace(true, ME, FA),
        ace(true, "S-1-5-18", FA),
        ace(true, "S-1-5-32-544", FA),
    ];
    assert_eq!(win(ME, Some(tight.clone())), Verdict::OwnerOnly);
    // 拒绝 Everyone ＋ 本人全权 ⇒ 只给本人（拒绝不会放宽）。
    assert_eq!(
        win(ME, Some(vec![ace(false, "S-1-1-0", FA), ace(true, ME, FA)])),
        Verdict::OwnerOnly
    );
    // 别人只有读权限位 · 同步位（碰不到内容）⇒ 只给本人。
    assert_eq!(
        win(
            ME,
            Some(vec![ace(true, ME, FA), ace(true, OTHER, 0x0012_0080)])
        ),
        Verdict::OwnerOnly
    );
    // 另一个本地用户能读数据 ⇒ 过宽，点名是谁（名单外的谁都算，不只五个简称）。
    for (who, mask) in [
        (OTHER, 0x0012_0089),
        ("S-1-5-32-546", 0x8000_0000),
        ("S-1-1-0", 0x2),
        (OTHER, 0x4_0000),
    ] {
        let mut dacl = tight.clone();
        dacl.push(ace(true, who, mask));
        match win(ME, Some(dacl)) {
            Verdict::TooWide { how, fix } => {
                assert!(how.contains(who), "说法里没点名主体：{how}");
                assert!(fix.contains("SYSTEM"), "没说清怎么修：{fix}");
            }
            other => panic!("{who} {mask:#x} 应当判过宽，实得 {other:?}"),
        }
    }
}

/// 没有 DACL（空指针，人人全权）⇒ 过宽，不是「一个宽主体都没有」。
#[test]
fn a_missing_dacl_is_too_wide() {
    assert!(matches!(win(ME, None), Verdict::TooWide { .. }));
}

/// 属主不在白名单里 ⇒ 过宽（属主改得了 DACL）；Administrators 当属主照常。
#[test]
fn a_windows_owner_outside_the_whitelist_is_too_wide() {
    let dacl = Some(vec![ace(true, ME, FA)]);
    match win(OTHER, dacl.clone()) {
        Verdict::TooWide { how, .. } => assert!(how.contains(OTHER), "{how}"),
        other => panic!("属主是别人应当判过宽，实得 {other:?}"),
    }
    assert_eq!(win("S-1-5-32-544", dacl), Verdict::OwnerOnly);
}

/// ★ **「查不出来」不是绿灯。**
///
/// 这一条守的是 backend `fallback_guard.rs` 整篇讲的那个失败模式：
/// 给一个答不上来的问题编一个看起来无害的答案。
#[test]
fn undetermined_is_not_a_green_light() {
    let v = judge(&Protection::Undetermined {
        why: "这一份构建没有开 `harden`".to_string(),
        raw: Some("os error 5".to_string()),
    });
    assert!(v.needs_attention(), "「查不出来」被当成了没问题");
    match &v {
        Verdict::Undetermined { why, raw } => {
            assert!(
                copy_core::copy_matches("credsPerm.judge.undetermined", &why),
                "说法太软：{why}"
            );
            assert!(why.contains("harden"), "说法里没带上原因：{why}");
            // 原话跟着走、不上句子。
            assert_eq!(raw.as_deref(), Some("os error 5"));
            assert!(!why.contains("os error"), "{why}");
        }
        other => panic!("应当是 Undetermined，实得 {other:?}"),
    }
    // 非空对照：唯一不用出声的就是 OwnerOnly。
    assert!(!Verdict::OwnerOnly.needs_attention());
    assert!(Verdict::TooWide {
        how: String::new(),
        fix: String::new()
    }
    .needs_attention());
}

/// ★★★ **文件只给本人的行为那一半：文件在**出生那一刻**就只给本人。**
///
/// # 它量的是别的判据量不到的那一格
///
/// `creds_store` 那条量的是「**rename 之后**目标的 mode」—— 在**出生到收窄**那个窗口之外。而 D1 审计探针实打，那个窗口里的读数是
/// `mode=0664，里面已经有明文 = true`。⇒ 本条把观测点挪到**创建调用返回的那一刻**。
///
/// # 非空对照**刻意不依赖这台机器的 umask**
///
/// 拿「普通 `fs::write` 建出来的比它宽」当对照是脆的：umask 恰好是 `0077` 的机器上
/// 那个对照会**恒等**，于是上面那条断言变成空真而没人知道。
/// ⇒ 对照改成**显式**把一份文件设成 `0o644`，证明这把尺子**分得出宽窄**。
#[cfg(all(unix, feature = "harden"))]
#[test]
fn a_file_created_through_create_private_is_born_owner_only() {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!(
        "ccm-born-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("建临时目录");

    let born = dir.join("born");
    {
        let mut f = create_private(&born).expect("建一个只给本人的文件");
        f.write_all(b"PLAINTEXT-IS-ALREADY-IN-HERE")
            .expect("写内容");
        f.sync_all().expect("落盘");
    }
    // ★ **出生那一刻**（文件还在原地，没被 rename 走）就量。
    assert_eq!(
        open_checked(&born).expect("量").1,
        Verdict::OwnerOnly,
        "文件出生时不是只给本人 —— 那一刻里已经有明文了"
    );
    // 内容确实在里面（否则「窄」的是一个空文件，没意义）。
    assert_eq!(
        std::fs::read_to_string(&born).expect("读回"),
        "PLAINTEXT-IS-ALREADY-IN-HERE"
    );

    // ★ 非空对照：这把尺子分得出宽窄（**不依赖 umask**）。
    let wide = dir.join("wide");
    std::fs::write(&wide, b"x").expect("建对照");
    std::fs::set_permissions(&wide, std::fs::Permissions::from_mode(0o644)).expect("放宽");
    assert!(
        open_checked(&wide).expect("量").1.needs_attention(),
        "尺子对 0644 都不出声 ⇒ 上面那条「0600」证不了什么"
    );

    // `create_new` 语义：已存在就**失败**，不跟随、不截断
    //（挡「别人预置一个符号链接」那一形）。
    assert!(
        create_private(&born).is_err(),
        "对已存在的路径应当直接失败（O_EXCL / CREATE_NEW），而不是跟随并截断它"
    );
    std::fs::remove_dir_all(&dir).expect("收掉这一条建的临时目录");
}

/// 量不动：句子只给原因词，系统原话另带在 `raw`（进复制详情 / 日志），不上句子。
#[test]
fn a_failed_measurement_keeps_the_system_words_out_of_the_sentence() {
    let e = std::io::Error::from_raw_os_error(13);
    match open_failed(&e) {
        Verdict::Undetermined { why, raw } => {
            let raw = raw.expect("系统原话另带");
            assert!(
                !raw.trim().is_empty() && !why.contains(raw.trim()),
                "{why} / {raw}"
            );
        }
        other => panic!("应当是 Undetermined，实得 {other:?}"),
    }
}

/// 收回只给本人（`restrict_private`）：已在的一份放宽过（0644）⇒ 收回后 0600、判只给本人；不在 ⇒ 回错。
#[cfg(all(unix, feature = "harden"))]
#[test]
fn restrict_private_narrows_an_existing_file_back_to_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = test_home::scratch("restrict");
    clear_leftover(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    let wide = dir.join("creds.json");
    std::fs::write(&wide, b"{}").expect("建");
    std::fs::set_permissions(&wide, std::fs::Permissions::from_mode(0o644)).expect("放宽");
    assert!(
        open_checked(&wide).expect("量").1.needs_attention(),
        "对照：0644 该判宽"
    );
    restrict_private(&wide).expect("收回");
    let m = std::fs::metadata(&wide).expect("meta").permissions().mode() & 0o777;
    assert_eq!(m, 0o600);
    assert_eq!(open_checked(&wide).expect("量").1, Verdict::OwnerOnly);
    assert!(
        restrict_private(&dir.join("absent")).is_err(),
        "不在 ⇒ 回错"
    );
    std::fs::remove_dir_all(&dir).expect("收掉这一条建的临时目录");
}

/// 上一趟留下的临时目录先清掉；本来就不在 ⇒ 照常往下，别的错照实抛。
#[cfg(feature = "harden")]
fn clear_leftover(dir: &std::path::Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => panic!("清不掉上一趟留下的 {}：{e}", dir.display()),
    }
}

/// Windows：照常建的一份（ACL 按父目录继承）收回后判只给本人。
#[cfg(all(windows, feature = "harden"))]
#[test]
fn restrict_private_resets_the_dacl_on_windows() {
    let dir = test_home::scratch("restrict-win");
    clear_leftover(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    let f = dir.join("creds.json");
    std::fs::write(&f, b"{}").expect("建");
    restrict_private(&f).expect("收回");
    assert_eq!(verdict_at(&f), Some(Verdict::OwnerOnly));
    std::fs::remove_dir_all(&dir).expect("收掉这一条建的临时目录");
}
