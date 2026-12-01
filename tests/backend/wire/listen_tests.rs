//! # 要求住址：`INVARIANTS §48.1`（常驻后端的门由内核给：只给本人的套接字 ＋ 对端 uid，没有钥匙）
//!
//! 本族钉帧面那一半：常驻开关怎么认（`mode_from`：空 / `1` / 别的值拒）· attach 行的形状与回话里的新旧（`admit`）·
//! 拒绝理由闭集 · 握手行上界 · 退出码。门本身（目录独占锁 · 对端 uid）在共享 crate `own-chan` 的判据里，
//! 抢门牌与沙箱那一判在 `main_claim_tests.rs` / `resident_tests.rs`。

use super::*;

impl<W> Down<W> {
    /// 写下去的那一头（判据看压过的字节）。
    fn get_ref(&self) -> &W {
        &self.inner
    }
}

fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |k: &str| {
        pairs
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| (*v).to_string())
    }
}

/// 没有 / 空串 ⇒ stdio（shell 里 `export X=` 是常态）；`1` ⇒ 常驻；别的值 ⇒ 拒，且点名那个变量。
/// 常驻只看这一个开关。
#[test]
fn the_resident_switch_is_empty_one_or_refused() {
    assert_eq!(mode_from(&env_of(&[])).unwrap(), Mode::Stdio);
    assert_eq!(
        mode_from(&env_of(&[(RESIDENT, "  ")])).unwrap(),
        Mode::Stdio
    );
    assert_eq!(
        mode_from(&env_of(&[(RESIDENT, "1")])).unwrap(),
        Mode::Listen
    );
    // 开关是环境、不是请求 ⇒ 不是契约错：自己的码与那一句，点名开关的诊断进原话（日志经 `logged` 记它）。
    for bad in ["0", "yes", "true", "2"] {
        let (e, contract) = crate::common::contract::tests::diag(|| {
            mode_from(&env_of(&[(RESIDENT, bad)])).unwrap_err()
        });
        assert_eq!(e.code.as_deref(), Some("bad_listen_config"));
        assert_eq!(e.said, copy_core::copy_text("beResident.mode.unknown", &[]));
        let raw = e.raw.clone().unwrap_or_default();
        assert!(
            raw.contains(RESIDENT) && raw.contains(bad),
            "拒绝的诊断没点名开关与那个值：{raw}"
        );
        assert!(contract.is_empty(), "记成了契约错：{contract}");
    }
}

/// attach 行只认 `cmd_wire::attach::AttachLine` 那一形（认不得的格 · `attach` 不是 `true` · 不是 JSON ⇒ malformed，同一句拒）；
/// 名单（`watch`）原样交出去；带 `mine` ⇒ 回话里是这台相对它的新旧，四态各一：那台旧 · 新 · 同 · 解不出序键；没带 ⇒ 回话与只说「可以」那一行逐字节相同。
#[test]
fn the_attach_reply_says_how_this_build_stands_against_the_clients() {
    let own = "p5c-own";
    let rel = |line: &str| match admit(line, own) {
        Admit::Stream { reply, .. } => reply.line(),
        Admit::Refuse(r) => format!("refused {r}"),
        Admit::Flow(_) => "flow".into(),
        Admit::Probe(_) => "probe".into(),
    };
    assert_eq!(rel(r#"{"attach":true}"#), "{\"attach\":\"ok\"}\n");
    for (mine, want) in [
        ("p5d-next", "older"),
        ("p5b-prev", "newer"),
        ("p5c-own", "same"),
        ("dev-build", "incomparable"),
    ] {
        assert_eq!(
            rel(&format!(r#"{{"attach":true,"mine":"{mine}"}}"#)),
            format!("{{\"attach\":\"ok\",\"relation\":\"{want}\"}}\n"),
            "{mine}"
        );
    }
    assert_eq!(
        admit(r#"{"attach":true,"tz":"Asia/Shanghai"}"#, own),
        Admit::Stream {
            tz: Some("Asia/Shanghai".into()),
            reply: cmd_wire::attach::AttachReply::Ok {
                relation: None,
                deflate: false
            },
            watch: None,
            folded: false,
            via_attach: false,
        }
    );
    // 经小中继进来（小中继置上的那一格）⇒ 交给接流那一步；没带 ⇒ 这台家里的进程。
    assert!(matches!(
        admit(r#"{"attach":true,"via_attach":true}"#, own),
        Admit::Stream {
            via_attach: true,
            ..
        }
    ));
    // 要了 deflate ⇒ 这台总认（回话多一格）；没要 ⇒ 不回。
    assert_eq!(
        rel(r#"{"attach":true,"deflate":true}"#),
        "{\"attach\":\"ok\",\"deflate\":true}\n"
    );
    // 带名单 ⇒ 原样交给接流那一步（从第一帧起照它发）。
    assert!(matches!(
        admit(r#"{"attach":true,"watch":["a"]}"#, own),
        Admit::Stream { watch: Some(w), .. } if w.sids == ["a"]
    ));
    // 要折好的成品（桌面壳）⇒ 交给接流那一步；没要（手机 · 各台的常驻流）⇒ 照原始帧发。
    assert!(matches!(
        admit(r#"{"attach":true,"folded":true}"#, own),
        Admit::Stream { folded: true, .. }
    ));
    assert!(matches!(
        admit(r#"{"attach":true}"#, own),
        Admit::Stream { folded: false, .. }
    ));
    for bad in [
        r#"{"attach":"0123456789abcdef0123456789abcdef"}"#,
        r#"{"attach":false}"#,
        r#"{"attach":1}"#,
        r#"{"attach":true,"flags":[]}"#,
        r#"{"attach":true,"view":{}}"#,
        "{}",
        "not json",
    ] {
        assert_eq!(admit(bad, own), Admit::Refuse(REFUSE_MALFORMED), "{bad}");
    }
}

/// 带 `probe` ⇒ 只问新旧那一档：回话带这台相对 `mine` 的新旧，要了 deflate 也不认（回完就关，没有之后的字节可压）；
/// 没带 `mine` ⇒ 回话不带新旧。不带 `probe` 的同一行照旧交流。
#[test]
fn a_probe_line_is_its_own_tier_and_answers_the_relation() {
    let own = "p5c-own";
    assert_eq!(
        admit(r#"{"attach":true,"probe":true,"mine":"p5b-prev"}"#, own),
        Admit::Probe(cmd_wire::attach::AttachReply::Ok {
            relation: Some(cmd_wire::attach::Relation::Newer),
            deflate: false,
        })
    );
    assert_eq!(
        admit(
            r#"{"attach":true,"probe":true,"mine":"p5c-own","deflate":true}"#,
            own
        ),
        Admit::Probe(cmd_wire::attach::AttachReply::Ok {
            relation: Some(cmd_wire::attach::Relation::Same),
            deflate: false,
        })
    );
    assert_eq!(
        admit(r#"{"attach":true,"probe":true}"#, own),
        Admit::Probe(cmd_wire::attach::AttachReply::Ok {
            relation: None,
            deflate: false,
        })
    );
    assert!(matches!(
        admit(r#"{"attach":true,"probe":false,"mine":"p5b-prev"}"#, own),
        Admit::Stream { .. }
    ));
}

// 拒绝理由闭集那一条要问控制面的小中继（`control/machines/resident.rs`）⇒ 挂在 `control` 底下：`listen_on_control_tests.rs`。

/// ★★ **`listen.rs` · `single_stream_guard.rs` · `no_timer_guard.rs` 三份头注里，每一个住址今天都真的在。**
///
/// 一条承重头注把读者指向一个不存在的住址，是「**指了住址，但住址是假的**」。
/// 人群是这三份文件的头注，逐个文件、逐个住址；全 crate 的 `//!` 头注不在本条射程里。
#[test]
fn every_file_this_head_note_points_at_really_exists() {
    let heads = [
        (
            "listen.rs",
            include_str!("../../../src/backend/wire/listen.rs"),
        ),
        (
            "single_stream_guard.rs",
            include_str!("../single_stream_guard.rs"),
        ),
        ("no_timer_guard.rs", include_str!("../no_timer_guard.rs")),
    ];
    let head: String = heads
        .iter()
        .flat_map(|(_, src)| src.lines().take_while(|l| l.starts_with("//!")))
        .collect::<Vec<_>>()
        .join("\n");
    // 反空真①：三份头注切不出来 ⇒ 下面整段空转。
    assert!(
        head.len() > 4000,
        "三份头注只切到 {} 字节 —— 切错了，本条此刻在空转",
        head.len()
    );
    // 反空真①b：**三份都要有**（少一份 = 人群悄悄缩了一格，而它读起来完全正常）。
    for (name, src) in &heads {
        assert!(
            src.lines().take_while(|l| l.starts_with("//!")).count() >= 10,
            "`{name}` 的头注只有几行 —— 它被搬空了，本条对这一份在空转"
        );
    }
    // 头注里写住址有四种形态：后端树内的裸文件名 · `relay/xxx.rs` 这种树内相对路径 ·
    // `src/frontend/shell/src/xxx.rs` / `tests/e2e/xxx.sh` 这种从仓根写起的 ·
    // **monitor 侧的裸文件名**（`backend_policy.rs` —— 跨半个仓引用在本仓是常态）。四个根都试。
    let roots = [
        // 后端源码树从 `src/backend` 搬到 `<repo>/src/backend`，
        // manifest 留在原处 ⇒ 这一格不再是 `manifest/src`。走那个唯一住址。
        guard_core::addr::backend_src_root(),
        // 头注里点名的很多是判据文件，它们今天住第二棵树。
        guard_core::addr::backend_tests_root(),
        guard_core::addr::repo_root(),
        guard_core::addr::repo_root().join("src/frontend/shell/src"),
        // 🔴 **monitor 也有第二棵树。**
        //    上一格（`src/frontend/shell/src`）接的是「头注点名 monitor 侧的裸文件名」那一形，
        //    而剖分之后 monitor 的判据整批住 `<repo>/tests/frontend/shell/`
        //    ⇒ 头注里那些 `X_tests.rs` 四个根一个都够不着，被读成「假住址」。
        guard_core::addr::repo_root().join("tests/frontend/shell"),
    ];
    let mut checked = 0usize;
    for word in head.split(|c: char| !(c.is_ascii_alphanumeric() || "_./-".contains(c))) {
        let w = word.trim_matches(|c| c == '.' || c == '/');
        if !(w.ends_with(".rs") || w.ends_with(".sh")) {
            continue;
        }
        checked += 1;
        // `relay/xxx.rs` 是模块住址：`relay` 的根（`mod.rs` 所在）住 `src/comms/outward/`，非成员 door / listen 住 `src/backend/relay/`。
        let as_relay_module = w
            .strip_prefix("relay/")
            .is_some_and(|r| guard_core::addr::relay_root().join(r).exists());
        assert!(
            roots.iter().any(|r| r.join(w).exists()) || as_relay_module,
            "头注指着 `{w}`，而五个根下都找不到它（后端生产树 · 后端测试树 · 仓根 · \
                 monitor 生产树 `src/frontend/shell/src/` · monitor 测试树 `tests/frontend/shell/`）——\n\
                 ★ 指了住址而住址是假的：读者会以为那一格有人守着，去找的时候什么都没有。\n\
                 ⇒ 要么改成真名，要么把那句话删掉；**别留一个假住址**。"
        );
    }
    // 反空真②：一个住址都没扫到 ⇒ 上面的 `for` 跑零圈（`refusal_reasons_are_a_closed_set`
    // 第一版正是死在这一格：人群画在了错的文件上，循环跑零圈而读起来完全正常）。
    assert!(
        checked >= 9,
        "三份头注里只扫到 {checked} 个文件式住址（下限 9；11-04 实测 **14** = \
             `listen.rs` 5 + `single_stream_guard.rs` 6 + `no_timer_guard.rs` 3，留余量）\
             —— 抽取坏了或某一份头注被搬空了"
    );
    // ★ 那条触发器**按名字**指得住：`single_stream_guard.rs` 必须被头注点到。
    assert!(
        head.contains("single_stream_guard.rs"),
        "头注不再指名那条「多客户端的流」触发器 —— 明确不做的那一半就只剩一句散文"
    );
    assert!(
        include_str!("../single_stream_guard.rs")
            .contains("fn the_single_stream_shape_is_still_exactly_one_client"),
        "`single_stream_guard.rs` 里那条触发器不见了 —— 头注在替一个不存在的性质背书"
    );
}

// 读 attach 那一行的有界读（超限整行丢弃并报字节数 · 读到头 · 没换行的残行）对拍住 `tests/comms/inward/line_tests.rs`。

/// 两个退出码不许撞：宿主按它们分「已有人在听」与「配置写错了」两条不同的路。
#[test]
fn the_two_exit_codes_are_distinct_and_nonzero() {
    assert_ne!(EXIT_ADDR_IN_USE, EXIT_BAD_LISTEN_CONFIG);
    const { assert!(EXIT_ADDR_IN_USE > 0 && EXIT_BAD_LISTEN_CONFIG > 0) };
}

/// 多客户：A 与 C 同时连着，A 走了不算「最后一个」；都走了才归零；同一个号走两次不重复扣。
#[test]
fn the_last_client_is_the_last_of_all_connections_not_the_first_to_leave() {
    let mut c = Clients::default();
    let a = c.join();
    let b = c.join();
    assert_ne!(a, b);
    assert_ne!(a, 0, "0 是空转那一份 watcher 的槽位号");
    assert_eq!(
        c.leave(a),
        1,
        "A 走了就算归零 —— C 还连着，后端却会按退出行为退"
    );
    assert_eq!(c.leave(a), 1, "同一条走两次扣了两次");
    assert_eq!(c.leave(b), 0);
}

/// 回认之后那一侧的写半边：每帧写完 flush 一次 ⇒ 对端就地解得出这一帧（full flush 也对齐到字节），整串解出来与写进去的逐字节相同、
/// 少于原样；不压那一形原样过。
/// 只判「少于原样」、不判压到几分之一：每帧各一个上下文，这几帧一模一样也互相回指不到，一帧两百来字节单独压省不下多少。
#[tokio::test]
async fn a_deflating_writer_flushes_each_frame_so_it_inflates_on_arrival() {
    use tokio::io::AsyncWriteExt;
    let frames: Vec<String> = (0..200)
        .map(|i| {
            format!(
                "{{\"kind\":\"line\",\"session_id\":\"s-1\",\"path\":\"/home/u/.claude/projects/-p/s-1.jsonl\",\"seq\":{i},\"record\":{{\"type\":\"assistant\",\"text\":\"read the file then run the test and check the frame {}\"}}}}\n",
                i % 7
            )
        })
        .collect();
    let mut w = Down::new(Vec::new(), true);
    let mut z = flate2::Decompress::new(false);
    let mut fed = 0usize;
    let mut back = Vec::new();
    for f in &frames {
        w.write_all(f.as_bytes()).await.unwrap();
        w.flush().await.unwrap();
        let wire = w.get_ref();
        let mut out = vec![0u8; 64 * 1024];
        let before = z.total_out();
        z.decompress(&wire[fed..], &mut out, flate2::FlushDecompress::Sync)
            .unwrap();
        fed = wire.len();
        let made = (z.total_out() - before) as usize;
        assert_eq!(&out[..made], f.as_bytes(), "flush 之后这一帧当场解得出来");
        back.extend_from_slice(&out[..made]);
    }
    let raw: usize = frames.iter().map(String::len).sum();
    assert_eq!(back.len(), raw);
    assert!(fed < raw, "线上 {fed} 字节，原样 {raw}：没压下来");

    let mut p = Down::new(Vec::new(), false);
    p.write_all(frames[0].as_bytes()).await.unwrap();
    p.flush().await.unwrap();
    assert_eq!(p.get_ref(), frames[0].as_bytes(), "不压那一形原样过");
}

/// 一帧 `n` 个随机小写字母再接换行（xorshift，种子定死；夹具不放真正文）。
fn random_letters(seed: u64, n: usize) -> Vec<u8> {
    let mut s = seed | 1;
    let mut v: Vec<u8> = (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            b'a' + (s % 26) as u8
        })
        .collect();
    v.push(b'\n');
    v
}

/// 每帧一个压缩上下文：两帧一模一样，第二帧也回指不到第一帧 ⇒ 线上那一段与第一帧差不多长
/// （连着一个上下文时第二帧整段回指第一帧，只剩十几个字节：外来内容就能借长度猜别的帧里的秘密）。
#[tokio::test]
async fn frames_do_not_point_back_into_earlier_frames() {
    use tokio::io::AsyncWriteExt;
    let frame = random_letters(0x5eed, 4096);
    let mut w = Down::new(Vec::new(), true);
    w.write_all(&frame).await.unwrap();
    w.flush().await.unwrap();
    let first = w.get_ref().len();
    w.write_all(&frame).await.unwrap();
    w.flush().await.unwrap();
    let second = w.get_ref().len() - first;
    assert!(
        second * 10 >= first * 9,
        "第二帧线上 {second} 字节、第一帧 {first}：第二帧回指了第一帧"
    );
}

/// 写者一次排空写下好几帧、最后才 flush 一次（洪峰里就是这样）：同一批里的两帧也各一个上下文 ⇒ 第二帧线上照样不少于单独一帧的九成。
#[tokio::test]
async fn two_frames_in_one_flush_do_not_point_back_either() {
    use tokio::io::AsyncWriteExt;
    let frame = random_letters(0x5eed, 4096);
    let mut one = Down::new(Vec::new(), true);
    one.write_all(&frame).await.unwrap();
    one.end_frame();
    one.flush().await.unwrap();
    let first = one.get_ref().len();
    let mut w = Down::new(Vec::new(), true);
    w.write_all(&frame).await.unwrap();
    w.end_frame();
    w.write_all(&frame).await.unwrap();
    w.end_frame();
    w.flush().await.unwrap();
    let second = w.get_ref().len() - first;
    assert!(
        second * 10 >= first * 9,
        "同一批里第二帧线上 {second} 字节、单独一帧 {first}：回指了同一批里的前一帧"
    );
}

/// 带体的一帧、体是多行文本：写者写完整帧、调 `Down::end_frame` 才切一刀，体里的换行不切 ⇒ 整份体在一个上下文里压，
/// 行与行互相回指（压下来不到原样的十分之一；按换行切时每行各压一回，远多于此）；客户端照读回逐字节相同。
#[tokio::test]
async fn a_bodied_frame_is_cut_where_the_writer_says_not_at_its_newlines() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let text: Vec<u8> = (0..400)
        .flat_map(|i| {
            format!("    let value_{} = compute(input, {});\n", i % 4, i % 4).into_bytes()
        })
        .collect();
    let frames = [
        resident_client::line::frame_bytes(r#"{"kind":"reply","id":"a"}"#, Some(&text)),
        resident_client::line::frame_bytes(r#"{"kind":"reply","id":"b"}"#, Some(&text)),
    ];
    let mut w = Down::new(Vec::new(), true);
    for f in &frames {
        w.write_all(f).await.unwrap();
        w.end_frame();
    }
    w.flush().await.unwrap();
    let wire = w.get_ref().clone();
    let raw: usize = frames.iter().map(Vec::len).sum();
    assert!(
        wire.len() * 10 < raw,
        "线上 {} 字节、原样 {raw}：体在换行处被切开了",
        wire.len()
    );
    let mut r = resident_client::line::Inflate::new(tokio::io::BufReader::new(&wire[..]));
    let mut back = Vec::new();
    r.read_to_end(&mut back).await.unwrap();
    assert_eq!(back, frames.concat(), "客户端解出来与写进去的不一样");
}

/// 客户端那一份读法（`resident_client::line::Inflate`，一个 raw inflate 流）接这台写出的流 ⇒ 逐字节相同：
/// 只换写的那一侧，解的那一侧不动。几帧一批才 flush 一次、一帧拆成两次写（两截各 `write_all`、再 `end_frame` 收帧），照样。
#[tokio::test]
async fn the_client_inflater_reads_the_stream_back_byte_for_byte() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let frames: Vec<Vec<u8>> = (0..40u64)
        .map(|i| random_letters(0x9e37_79b9 + i % 3, 700 + (i % 5) as usize * 900))
        .collect();
    let mut w = Down::new(Vec::new(), true);
    for (i, f) in frames.iter().enumerate() {
        let (a, b) = f.split_at(f.len() / 3);
        w.write_all(a).await.unwrap();
        w.write_all(b).await.unwrap();
        w.end_frame();
        if i % 7 == 6 {
            w.flush().await.unwrap();
        }
    }
    w.flush().await.unwrap();
    let wire = w.get_ref().clone();
    let mut r = resident_client::line::Inflate::new(tokio::io::BufReader::new(&wire[..]));
    let mut back = Vec::new();
    r.read_to_end(&mut back).await.unwrap();
    assert_eq!(back, frames.concat(), "客户端解出来与写进去的不一样");
}
