use super::*;

/// 判据读编辑看板此刻的两格（生产那一份里没有它们；本模块挂在 `editor` 底下，读得到私有字段）。
impl EditBoard {
    /// 有一趟打开到了货、还没被编辑面取走。
    pub(crate) fn arrived(&self) -> bool {
        self.lock().arrived.is_some()
    }

    /// 有一趟存落了结局（成没成都算）、还没被编辑面取走。
    pub(crate) fn saved(&self) -> bool {
        self.lock().saved.is_some()
    }
}

/// 一份 `files-read-text` 回包（JSON）先按回包类型解（`ask_typed` 那一步；解不出 ⇒ 这一侧的那一句），再交下面那一步。
fn typed(
    r: Result<serde_json::Value, crate::source::Failed>,
) -> Result<cmd_wire::files::ReadTextReply, crate::source::Failed> {
    r.and_then(|d| crate::source::reply_of::<cmd_wire::files::ReadTextReq>(d).map_err(Into::into))
}

fn text_from_reply(
    r: Result<serde_json::Value, crate::source::Failed>,
) -> Result<Option<String>, crate::source::Failed> {
    super::text_from_reply(typed(r))
}

fn opened_from_reply(
    o: &crate::source::Origin,
    r: Result<serde_json::Value, crate::source::Failed>,
) -> Result<Option<Opened>, crate::source::Failed> {
    super::opened_from_reply(o, typed(r))
}

/// 后端给的编辑上限（窗口不认这个数，照门上给的用；夹具取后端那一份的值）。
const CAP: u64 = 8 * 1024 * 1024;
const MAX_EDIT_BYTES: usize = CAP as usize;

/// 存盘那几条线上命令的名字：照线上类型读，不另记一份。
const WRITE_TEXT: &str = <w::FilesWriteTextReq as cmd_wire::Call>::NAME;
const TEXT_PART: &str = <w::FilesTextPartReq as cmd_wire::Call>::NAME;
const TEXT_SAVE: &str = <w::FilesTextSaveReq as cmd_wire::Call>::NAME;

/// 线上那几步里寻址哪台（合成后端记下的 `at`）。
fn addressed(wired: &crate::find::testing::Wired, cmd: &str) -> Vec<String> {
    wired
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r["cmd"] == cmd)
        .map(|r| r["at"].as_str().unwrap_or_default().to_string())
        .collect()
}

async fn read_text(
    line: &crate::source::Line,
    origin: &crate::source::Origin,
    path: &str,
) -> Result<Option<Opened>, crate::source::Failed> {
    read_text_at(line, origin, &crate::source::RemotePath::plain(path), CAP).await
}

async fn write_text(
    line: &crate::source::Line,
    origin: &crate::source::Origin,
    path: &str,
    content: &str,
    expect_sha256: &str,
) -> Result<Saved, SaveError> {
    write_text_at(
        line,
        origin,
        &crate::source::RemotePath::plain(path),
        content,
        expect_sha256,
        CAP,
    )
    .await
}
/// 这一行编辑不了的为什么：本机后端那一份菜单成品里「编辑」那一行（窗口交那一行的原行）。
fn edit_why(r: &crate::source::Listed) -> Option<String> {
    crate::find::testing::menu_for(&[r], None)
        .act(crate::select::Action::Edit)
        .expect("十四件每件一行")
        .why
        .clone()
}

/// 一行，带着后端那道编辑门（`None` ＝ 问不出门的那一形）。
fn row(
    name: &str,
    is_dir: bool,
    lossy: bool,
    edit: Option<cmd_wire::files::Gate>,
) -> crate::source::Listed {
    let mut l = crate::source::Listed::plain(crate::source::Row {
        name: name.to_string(),
        path: format!("/srv/data/{name}"),
        is_dir,
        size: 1,
        lossy_name: lossy,
    });
    l.gates = edit.map(|edit| cmd_wire::files::Gates {
        preview: cmd_wire::files::PreviewGate::No(String::new()),
        view: None,
        edit,
    });
    l
}

/// 门放行 ⇒ 改得了、一句话都不用说，读的那一趟许读多少就是门上那个数。
#[test]
fn an_open_gate_is_editable_with_nothing_to_explain() {
    let r = row("a.txt", false, false, Some(cmd_wire::files::Gate::Cap(CAP)));
    assert_eq!(edit_why(&r), None);
    assert_eq!(edit_cap(&r), Some(CAP));
}

/// 门不许 ⇒ 照摆后端写好的那一句（窗口不另写一句）；没有门 ⇒ 说读取上限未知。
#[test]
fn a_closed_gate_says_the_backends_sentence_and_a_missing_gate_says_unknown() {
    let r = row(
        "big.log",
        false,
        false,
        Some(cmd_wire::files::Gate::No("后端那一句".into())),
    );
    assert_eq!(edit_why(&r).as_deref(), Some("后端那一句"));
    assert_eq!(edit_cap(&r), None);
    assert_eq!(
        edit_why(&row("x", false, false, None)),
        Some(copy_core::copy_text("rsFilewinSource.gates.unlisted", &[]))
    );
}

/// 目录有自己那句话，门放行也挡；有损名照真行那样带着原始字节 ⇒ 寻址得到，门放行就改得了。
#[test]
fn a_directory_gets_its_own_sentence_and_a_lossy_name_with_its_bytes_edits() {
    let open = || Some(cmd_wire::files::Gate::Cap(CAP));
    let d = edit_why(&row("sub", true, false, open())).expect("目录竟然可编辑");
    assert!(
        d.contains(copy_core::copy_static!("gridMonitor.fact.dir")),
        "{d}"
    );
    let mut lossy = row("\u{FFFD}.txt", false, true, open());
    lossy.raw_name = Some(b"\xff.txt".to_vec());
    assert_eq!(edit_why(&lossy), None, "带着字节的有损名改不了");
}

/// 池子回 `None` 之后那句话里**没有**「太大」，而且提了那个竞态。
#[test]
fn the_not_text_notice_covers_what_is_left_after_the_size_check() {
    let n = not_text_notice("/srv/data/x.bin");
    assert!(n.contains("/srv/data/x.bin"), "没说是哪个文件：{n}");
    assert!(
        n.contains("NUL") && n.contains("UTF-8"),
        "没说清剩下那两种：{n}"
    );
    // 🔴 「太大」这一档**不在这句话里** —— 它在发往返之前就被挡掉了。
    //    写进来的话，用户会对着一个 1 KB 的二进制文件读到「超过编辑上限」。
    assert!(!n.contains("上限"), "把「太大」也塞进这句话了：{n}");
    // 竞态那一形要提 —— 否则用户会对着一个刚变大的文件反复点。
    assert!(
        copy_core::copy_matches("rsFilewinEditor.notText.notice", &n),
        "没给出下一步：{n}"
    );
}

// ═══════════════════════════════════════════════════════════════════
// 读那一半经通道问后端 `files-read-text`
// ═══════════════════════════════════════════════════════════════════

/// 后端那一趟的结局 → 三形（纯函数）：`too_large` / `not_text` 是「不可编辑」（`None`），
/// 别的拒与没走通是 `Err`（原话），回了却没有 `text` 是 `Err`（**不当成空文本**）。
#[test]
fn the_reply_maps_to_text_not_text_or_failure_by_the_peers_code() {
    use crate::source::Failed;
    let failed = |code: Option<&str>, said: &str| Failed {
        code: Failed::code_or_fallback(code.map(str::to_string)),
        said: said.to_string(),
        detail: String::new(),
        data: None,
    };
    assert_eq!(
        text_from_reply(Ok(
            serde_json::json!({ "text": "hi\n", "path": "/a", "bytes": 3, "sha256": crate::find::testing::fake_sha256("hi\n") })
        )),
        Ok(Some("hi\n".to_string()))
    );
    for code in ["too_large", "not_text"] {
        assert_eq!(
            text_from_reply(Err(failed(Some(code), "x"))),
            Ok(None),
            "`{code}` 没落成「不可编辑」"
        );
    }
    // 阴性对照：别的码 / 没有码（没走通）⇒ 原话，**不许**也压成「不可编辑」。
    for code in [Some("unreadable"), Some("bad_args"), None] {
        assert_eq!(
            text_from_reply(Err(failed(code, "那句原话"))).map_err(|f| f.said),
            Err("那句原话".to_string()),
            "`{code:?}` 被压成了「不可编辑」—— 断开与不是文本在屏幕上就分不开了"
        );
    }
    assert!(
        text_from_reply(Ok(serde_json::json!({ "path": "/a" }))).is_err(),
        "回了却没有 `text`，竟然当成了一份文本（空编辑框存回去就是把文件清空）"
    );
}

/// ★ 经真回环口、真钥匙到合成后端：那几形各落各的；线上每一趟都带着窗口那个上限。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reading_goes_through_the_channel_and_each_refusal_lands_on_its_own_shape() {
    use crate::find::testing::{wire_up, Declared, FakeBackend};
    let wired = wire_up(
        "edit-read",
        FakeBackend::new(&[CMD_READ_TEXT], Declared::default()),
    )
    .await;
    let origin = crate::source::Origin::named(wired.origin.clone());
    let got = |p: &'static str| {
        let line = wired.line.clone();
        let origin = origin.clone();
        async move { read_text(&line, &origin, p).await }
    };
    assert_eq!(
        got("/srv/a.md").await,
        Ok(Some(Opened {
            text: "text of /srv/a.md".to_string(),
            sha256: crate::find::testing::fake_sha256("text of /srv/a.md"),
        }))
    );
    assert_eq!(got("/srv/binary.bin").await, Ok(None));
    assert_eq!(got("/srv/huge.log").await, Ok(None));
    let e = got("/srv/gone.txt").await.expect_err("读不到竟然成了");
    // 〔CP1 裁「改·§2.1」〕对外那句不再点内部命令名 ⇒ 改认它说了是哪个文件、带着后端的码。
    assert!(
        e.said.contains("/srv/gone.txt") && e.said.contains("unreadable"),
        "那句原话没说是哪个文件、后端怎么说：{e}"
    );
    let log = wired.log.lock().unwrap().clone();
    assert_eq!(log.len(), 4, "线上该恰好四趟：{log:?}");
    for r in &log {
        assert_eq!(r["cmd"], CMD_READ_TEXT);
        assert_eq!(
            r["args"]["max_bytes"].as_u64(),
            Some(MAX_EDIT_BYTES as u64),
            "有一趟没带窗口的编辑上限：{r}"
        );
    }
    // 对端不认这条命令（旧后端）⇒ 原话，而且**一个字节都不发**（能力协商）。
    let old = wire_up("edit-read-old", FakeBackend::new(&[], Declared::default())).await;
    let e = read_text(
        &old.line,
        &crate::source::Origin::named(old.origin.clone()),
        "/srv/a.md",
    )
    .await
    .expect_err("旧后端不认这条命令，竟然读到了");
    assert!(
        e.said.contains(&copy_core::backend_old(&old.origin)),
        "旧后端那一形没说清：{e}"
    );
    assert_eq!(old.count(CMD_READ_TEXT), 0);
}

// ═══════════════════════════════════════════════════════════════════
// 改了没存就关掉 —— 「不静默丢弃」
// ═══════════════════════════════════════════════════════════════════

/// 🔴 `dirty` 是**相等断言**，不是「敲过键」那个标志位。
///
/// 敲进去又改回来**不算改过** —— 一个标志位会把那一形报成「有未保存改动」，
/// 于是用户每次都要答一遍一个假问题，而假问题答多了他就不看了。
#[test]
fn dirty_is_an_equality_not_a_keystroke_flag() {
    let mut p = Pane::opened("/srv/a.txt", "a.txt", "hello".into(), SHA0.to_string(), CAP);
    assert!(!p.dirty(), "刚读回来就说改过了");
    assert_eq!(judge_close(&p), Close::Now);

    p.text.push_str(" world");
    assert!(p.dirty());
    assert_eq!(judge_close(&p), Close::NeedsConfirm, "改了没存却直接关");

    // 改回去 ⇒ 不算改过（这一比正是「相等断言 vs 标志位」的分界）。
    p.text = "hello".into();
    assert!(!p.dirty(), "改回原样之后还说有未保存改动");
    assert_eq!(judge_close(&p), Close::Now);
}

/// 存成功 ⇒ 基准线跟上；存失败 ⇒ **一个字都不碰用户敲的东西**。
#[test]
fn a_failed_save_keeps_every_character_the_user_typed() {
    let mut p = Pane::opened("/srv/a.txt", "a.txt", "old".into(), SHA0.to_string(), CAP);
    p.text = "new".into();

    // 失败：`text` 与 `dirty` 都不许变（那些字是用户唯一的一份）。
    let why = "拒绝写 Claude 数据源文件(/x/projects/p/s.jsonl)——管理会话文件请用历史浏览器";
    p.mark_failed_with(crate::source::Failed::local(why.to_string()));
    assert_eq!(p.text, "new", "存失败把用户敲的东西弄掉了");
    assert!(p.dirty(), "存失败之后却说已经存好了");
    match p.last_save.clone() {
        Some(Err(got)) => assert_eq!(got, why, "拒绝那句原话被改写了"),
        other => panic!("{other:?}"),
    }
    // 还要能再存一次（失败不是终态）。
    p.mark_saved("new", Some(SHA0.to_string()));
    assert!(!p.dirty(), "存成功之后基准线没跟上");
    assert_eq!(p.last_save, Some(Ok(())));
    assert_eq!(p.text, "new");
}

/// 敲超上限 ⇒ **屏幕上先说**，不等存的时候才失败。
#[test]
fn typing_past_the_cap_is_visible_before_the_save_fails() {
    let cap = MAX_EDIT_BYTES;
    let mut p = Pane::opened("/srv/a.txt", "a.txt", "x".into(), SHA0.to_string(), CAP);
    assert!(!p.over_cap());
    assert_eq!(p.headroom(), cap as i64 - 1);

    p.text = "y".repeat(cap);
    assert!(!p.over_cap(), "正好到上限就说超了（`>` 不是 `>=`）");
    assert_eq!(p.headroom(), 0);

    p.text.push('z');
    assert!(p.over_cap(), "超了却不出声 —— 那要等存的时候才被池子拒");
    assert_eq!(p.headroom(), -1);
}

// ═══════════════════════════════════════════════════════════════════
// 「这个量该多大」—— 答复是「保持 256 KiB」，而这一条是它的现打依据
// ═══════════════════════════════════════════════════════════════════

/// 🔴 **一整个上限的文字，在一帧里排得动。**
///
/// # 它是「上限该多大」那一问在**原生文本控件语境**里的约束
///
/// 把那一问留给「原生窗口的文本控件」这个语境。
/// 而在这个语境里，上限的真实约束不是内存（256 KiB 的 2× 是 512 KiB，
/// 那一节自己算过「不值一改」），是 **egui 的 `TextEdit` 每帧要把整段文字排一次版**
/// ⇒ 上限决定「打字卡不卡」。
///
/// ⇒ 本条把满上限的一段文字喂进**真 egui 帧**，量它排得出来。
/// 有读数之后，「保持 256 KiB」才是一个结论，而不是「没人动它」。
///
/// ⚠ 它**买不到**「在用户那台机器上手感如何」 —— 本机没有图形会话
/// （`XDG_SESSION_TYPE=tty`），量到的是 CPU 排版那一段，不含 GPU 上屏。
/// ⚠ 它**刻意不钉一个毫秒数**：那会变成一条随机器快慢红的判据（本仓那条
/// 「金标准把开发机烤进去只有它永远绿」的反面）。钉的是「它跑完了、
/// 而且真的排了那么多字」。
///
/// 🔴🔴 **〔第十四刀 2026-09-23 订正 —— 本条印出来的那个数被误读过〕**
/// 本条量的是**全新 `Context` 的第一帧**，而那一帧的大头是**一次性**的字体图谱
/// 与中文字形栅格化（现打：同样首帧、只放 3 字节，debug 4.6–5.6 ms /
/// release 0.30–0.47 ms），**不随文本长度长**；而且它在 **debug** 档上印出来是
/// 16–30 ms、在 **release** 档上是 **2.19 ms**。
/// ⇒ 上一刀拿这个数去跟 60 fps 的 16.67 ms 比，比错了两处（档位 · 冷首帧）。
/// ⇒ **要看「打字卡不卡」，看 `bigfile_tests::the_readings_behind_the_two_thresholds`**
///   〔原先指的第十四刀那条读数判据随窗口化内核一起删了，读数改由这一条重打〕
///   —— 那一条烤热之后再量、连跑三趟、印明档位，而且它还量了本条量不到的那一维：
///   **同样 256 KiB，代价随「最长的一行有多少字节」差两三个数量级**。
/// ⇒ 本条**保留**（它钉的「跑完了 ＋ 真排了那么多字」仍然成立），
///   但它印出来那个毫秒数**不许**再被当成每帧代价。逐条住 `editor.rs` 头注 §四.0。
#[test]
fn a_full_cap_worth_of_text_still_lays_out_in_one_frame() {
    let cap = MAX_EDIT_BYTES;
    // 造一段**满上限**的文字，带换行（单行 256 KiB 与多行的排版代价不是一回事，
    // 而真实文本是多行的）。
    let line = "远端配置的一行 abcdefghijklmnopqrstuvwxyz 0123456789\n";
    let mut text = String::with_capacity(cap + line.len());
    while text.len() < cap {
        text.push_str(line);
    }
    // ⚠ `truncate` 要落在字符边界上（这一行里有中文，`cap` 未必是边界）——
    //    第一版直接 `truncate(cap)` 当场 panic（`is_char_boundary`）。
    //    往下找最近的边界：差几个字节不影响这一格量的是什么。
    let mut cut = cap;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text.truncate(cut);
    assert!(
        text.len() > cap - 8,
        "夹具没造到满上限附近（实得 {} / {cap}）",
        text.len()
    );

    let ctx = egui::Context::default();
    let t0 = std::time::Instant::now();
    let painted = crate::copy::testing::painted_text(
        &ctx,
        egui::vec2(1280.0, 800.0),
        0.1,
        Vec::new(),
        |ui| {
            let mut t = text.clone();
            ui.add(egui::TextEdit::multiline(&mut t).desired_rows(30));
        },
    );
    let dt = t0.elapsed();

    // 反空真：那一帧**真的**排了字（否则这个读数是在量一个空框）。
    let drawn: usize = painted.iter().map(|(s, _)| s.len()).sum();
    assert!(
        drawn > 1000,
        "这一帧只画出了 {drawn} 字节的文字 —— 那不是在量满上限那一段"
    );
    // 只报读数，不钉毫秒（理由见头注）。
    println!(
        "〔现打〕{} 字节（上限 {cap}）的 `TextEdit::multiline` 排一帧：{:?}（这一帧画出 {drawn} 字节文字）",
        text.len(),
        dt
    );
    // 唯一的硬闸：它**跑完了**（不是挂住）。上界是兜底的那一个数（快慢只看上面那行读数，不在门禁里判）。
    assert!(
        dt < guard_core::wall::CEILING,
        "满上限那一段排一帧用了 {dt:?} —— 那不是「上限可以再大」，是**它已经太大了**，\
         回 `editor.rs` 头注重读「这个量该多大」那一节"
    );
}

// 第十四刀那一族判据（行索引 · 窗口写回 · 「开窗买不到」· 交给排版的字节相等 ·
//   读数）随那组内核一起删了：它们钉的是「窗口化 `TextEdit`」那条没被选的路。
//   落地那条路的判据住 `bigfile_tests.rs`（理由见 `editor.rs` 头注 §四）。

// ═══════════════════════════════════════════════════════════════════
// 存盘：装得进一行的一条 `files-write-text`；装不进的分块走暂存区
// ═══════════════════════════════════════════════════════════════════

const SAVE_PATH: &str = "/srv/data/app.conf";

/// 只用来占位的摘要（纯函数判据里 Pane 要一个；合成后端那几条用 [`opened_sha`]）。
const SHA0: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// 合成后端上 `SAVE_PATH` 一开始那一份的摘要（打开那一趟会交的那个）。
fn opened_sha() -> String {
    crate::find::testing::fake_sha256(&format!("text of {SAVE_PATH}"))
}

/// 起一台合成后端（认得存盘那三条命令），交回线、`origin`、以及它最近一次存成拼出来的那一份。
async fn save_rig(
    tag: &str,
    refuse_part_at: Option<u64>,
) -> (
    crate::find::testing::Wired,
    crate::source::Origin,
    std::sync::Arc<std::sync::Mutex<Option<(String, String)>>>,
) {
    let mut be = crate::find::testing::FakeBackend::new(
        &[WRITE_TEXT, TEXT_PART, TEXT_SAVE],
        crate::find::testing::Declared::default(),
    );
    be.refuse_part_at = refuse_part_at;
    let committed = be.committed.clone();
    let wired = crate::find::testing::wire_up(tag, be).await;
    let origin = crate::source::Origin::named(wired.origin.clone());
    (wired, origin, committed)
}

/// 一行写装得下的最长内容（[`fits_one_line`] 对长度单调 ⇒ 二分）。
fn one_line_room(at: &crate::source::RemotePath) -> usize {
    let (mut lo, mut hi) = (0usize, SAVE_LINE_CAP.as_len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits_one_line(at, &"a".repeat(mid)) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// 🔴 **一行写那道判是保守的**：判装得下的最长一份，就算每个字节都是转义最长的控制字符（一个变六个），
/// 连上最长的 id · 期限 · 时区那一圈信封（异源：`serde_json` 真序列化一次），也不越过后端一行的上限；
/// 也不保守到没用（至少装得下上限的八分之一）。
#[test]
fn the_one_line_check_is_conservative_for_the_worst_escaping() {
    let at = crate::source::RemotePath::plain(SAVE_PATH);
    let k = one_line_room(&at);
    assert!(
        k >= SAVE_LINE_CAP.as_len() / 8,
        "一行写只装得下 {k} 字节，保守过头了"
    );
    let worst = "\u{1}".repeat(k);
    let line = serde_json::to_vec(&serde_json::json!({
        "id": "m".repeat(75),
        "cmd": WRITE_TEXT,
        "args": save_args_at(&at, &worst, SHA0),
        "within_ms": u64::MAX,
        "tz": "Z".repeat(platform_core::tz::TZ_ROOM),
    }))
    .unwrap()
    .len();
    assert!(
        line <= SAVE_LINE_CAP.as_len(),
        "判装得下的那一份最坏转义之后一行 {line} 字节，越过上限 {}",
        SAVE_LINE_CAP.bytes
    );
}

/// 🔴 **装得进一行的一条 `files-write-text`；多一个字节的整份按段交本机后端（`files-text-part` 逐段 ＋ 一条 `files-text-save`），
/// 合成后端拼回 == 原文。** 段与存都寻址本机后端，存那一条写那台的名字、段数与字节数。
///
/// 走真通道（生产那个 `chan::client::Client` 拨真回环口）到一台合成后端，数线上出现过的命令序列。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_that_fits_one_line_goes_as_one_write_and_one_byte_more_goes_in_parts_to_the_local_backend(
) {
    let (wired, origin, committed) = save_rig("save-split", None).await;
    let fits = "a".repeat(one_line_room(&crate::source::RemotePath::plain(SAVE_PATH)));
    let over = format!("{fits}a");

    let first = write_text(&wired.line, &origin, SAVE_PATH, &fits, &opened_sha())
        .await
        .expect("装得进一行的那一份没存成");
    assert_eq!(
        wired.cmds(),
        vec![WRITE_TEXT],
        "装得进一行的那一份没走一条写"
    );

    write_text(
        &wired.line,
        &origin,
        SAVE_PATH,
        &over,
        first.sha256.as_deref().expect("第一趟没交摘要"),
    )
    .await
    .expect("多一个字节的那一份没存成（拿上一次应答交的摘要存）");
    let n = over.len().div_ceil(w::RELAY_PART);
    let mut want = vec![WRITE_TEXT.to_string()];
    want.extend(std::iter::repeat_n(TEXT_PART.to_string(), n));
    want.push(TEXT_SAVE.to_string());
    assert_eq!(
        wired.cmds(),
        want,
        "多一个字节的那一份不是「逐段 ＋ 一条存」"
    );
    assert!(
        addressed(&wired, TEXT_PART)
            .iter()
            .chain(&addressed(&wired, TEXT_SAVE))
            .all(|at| at == cmd_wire::LOCAL),
        "段与存没寻址本机后端"
    );
    let save = wired
        .log
        .lock()
        .unwrap()
        .iter()
        .find(|r| r["cmd"] == TEXT_SAVE)
        .map(|r| r["args"].clone())
        .expect("没有存那一条");
    assert_eq!(
        save["machine"],
        serde_json::json!(wired.origin),
        "存那一条没写那台"
    );
    assert_eq!(save["parts"], serde_json::json!(n));
    assert_eq!(save["bytes"], serde_json::json!(over.len()));
    let got = committed
        .lock()
        .unwrap()
        .clone()
        .expect("合成后端没收到一次成功的提交");
    assert_eq!(got.0, SAVE_PATH);
    assert!(
        got.1 == over,
        "拼回来的不是原文（{} vs {} 字节）",
        got.1.len(),
        over.len()
    );
}

/// 🔴 **存那一问等多久按字节给**：本机后端在这一问里把整份往那台分块搬完再提交 ⇒ 期限 ＝ 一问的期限 ＋ 按
/// `RELAY_FLOOR_BPS` 搬完要的秒数；几 MiB 的一份到合成后端时还剩的期限比单件写的期限长。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_save_of_a_big_text_waits_by_its_bytes() {
    let (wired, origin, _) = save_rig("save-budget", None).await;
    let big = "a".repeat(3 * w::RELAY_PART + 1);
    write_text(&wired.line, &origin, SAVE_PATH, &big, &opened_sha())
        .await
        .expect("那一份没存成");
    let left = wired
        .lefts
        .lock()
        .unwrap()
        .iter()
        .find(|(cmd, _)| cmd == TEXT_SAVE)
        .map(|(_, l)| *l)
        .expect("没有存那一问");
    let floor = std::time::Duration::from_secs((big.len() as u64).div_ceil(w::RELAY_FLOOR_BPS));
    assert!(
        left > crate::writeops::WRITE_BUDGET + floor / 2,
        "存那一问到时只剩 {left:?}：没按 {} 字节给期限",
        big.len()
    );
}

/// 🔴 **最坏的那一形存得回：满上限的控制字符** —— 段按原始字节截（[`w::RELAY_PART`]，一帧原样体），
/// 转义多长与段数无关。经真通道逐段交本机后端、存，合成后端拼回 == 原文。
/// 阴性对照：多一个字节 ⇒ 本地拒、线上零新增，那句话带着两个数。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_worst_case_full_cap_file_saves_back_in_parts() {
    let (wired, origin, committed) = save_rig("save-worst", None).await;
    let text = "\u{1}".repeat(MAX_EDIT_BYTES);
    let mut p = Pane::opened(SAVE_PATH, "app.conf", text.clone(), SHA0.to_string(), CAP);
    assert!(!p.over_cap());
    let saved = write_text(&wired.line, &origin, SAVE_PATH, &p.text, &opened_sha())
        .await
        .expect("满上限的控制字符没存成");
    assert_eq!(
        wired.count(TEXT_PART),
        MAX_EDIT_BYTES.div_ceil(w::RELAY_PART),
        "段数不是按原始字节截的"
    );
    assert_eq!(wired.count(TEXT_SAVE), 1);
    assert_eq!(wired.count(WRITE_TEXT), 0);
    assert!(
        committed
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|(_, t)| *t == text),
        "拼回来的不是原文"
    );
    p.mark_saved(&saved.sent, saved.sha256);
    assert!(!p.dirty());

    let over = format!("{text}\u{1}");
    let before = wired.cmds().len();
    let SaveError::Failed(why) =
        write_text(&wired.line, &origin, SAVE_PATH, &over, p.expect_sha256())
            .await
            .expect_err("超上限的那一份竟然存成了")
    else {
        panic!("超上限落成了 stale")
    };
    assert_eq!(wired.cmds().len(), before, "超上限的那一份还是上了线");
    let want = copy_core::copy_text(
        "rsFilewinEditor.overCap.notice",
        &[
            ("len", &(MAX_EDIT_BYTES + 1).to_string()),
            ("limit", &MAX_EDIT_BYTES.to_string()),
            ("over", "1"),
        ],
    );
    assert!(why.said.contains(&want), "那句话不是「{want}」：{why}");
}

/// 🔴 **交到一半本机后端拒了 ⇒ 不发存，摆本机后端那一句**；编辑框的字一个不丢。
/// （往那台分块时第几块没送进是本机后端那一句，判据住 `text_relay_tests`。）
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_part_that_fails_stops_the_save_before_it_is_asked() {
    let (wired, origin, committed) = save_rig("save-broken", Some(1)).await;
    let text = "\u{1}".repeat(MAX_EDIT_BYTES);
    assert!(text.len().div_ceil(w::RELAY_PART) > 2, "夹具截不出第三段");
    let mut p = Pane::opened(SAVE_PATH, "app.conf", "old".into(), SHA0.to_string(), CAP);
    p.text = text.clone();
    let SaveError::Failed(why) =
        write_text(&wired.line, &origin, SAVE_PATH, &p.text, &opened_sha())
            .await
            .expect_err("第二段拒了却存成了")
    else {
        panic!("断段落成了 stale")
    };
    p.mark_failed_with(why.clone());
    let why = why.said;
    assert_eq!(
        wired.cmds(),
        vec![TEXT_PART; 2],
        "拒在第二段之后还在交（或发了存）"
    );
    assert!(committed.lock().unwrap().is_none());
    assert!(why.contains("盘满了"), "没摆本机后端那一句：{why}");
    assert_eq!(p.text, text, "存失败清掉了编辑框");
    assert!(p.dirty());
}

// ═══════════════════════════════════════════════════════════════════
// 存盘 CAS 的窗口半：结局分两形 · 没摘要不打开 · 基准是发出去的那一份
// ═══════════════════════════════════════════════════════════════════

/// 对端回 `stale` ⇒ `Stale`（让人选）；别的码 / 没走通 ⇒ `Failed`（原话）；成了却没交摘要 / 形状不对 ⇒ `Failed`（不猜）。
#[test]
fn a_save_reply_splits_into_saved_stale_and_failed_by_the_peers_code() {
    use crate::source::Failed;
    let written = |sha: &str| cmd_wire::files::FilesWrittenReply {
        path: cmd_wire::files::WirePath::from("/srv/x"),
        bytes: 1,
        sha256: cmd_wire::files::Sha256Hex(sha.to_string()),
    };
    let failed = |code: Option<&str>| Failed {
        code: Failed::code_or_fallback(code.map(str::to_string)),
        said: "原话".to_string(),
        detail: String::new(),
        data: None,
    };
    let sha = crate::find::testing::fake_sha256("x");
    assert_eq!(
        saved_from_reply("x", Ok(written(&sha))),
        Ok(Saved {
            sent: "x".into(),
            sha256: Some(sha.clone())
        })
    );
    assert_eq!(
        saved_from_reply("x", Err(failed(Some("stale")))),
        Err(SaveError::Stale("原话".into()))
    );
    for code in [Some("refused"), Some("io_failed"), None] {
        assert_eq!(
            saved_from_reply("x", Err(failed(code))),
            Err(SaveError::Failed(failed(code))),
            "`{code:?}` 被当成了 stale —— 那会给人摆一颗对这件事没用的「仍然覆盖」"
        );
    }
    let bad = sha.to_uppercase();
    assert_eq!(
        saved_from_reply("x", Ok(written(&bad))),
        Ok(Saved {
            sent: "x".into(),
            sha256: None
        }),
        "{bad}：后端已经写了、只是没交像样的新摘要 ⇒ 算存成了（不许报「没保存」），摘要那格空着"
    );
}

/// 读回来有文本却没有摘要 ⇒ **不打开**（存不回去的编辑面不立起来）；有摘要 ⇒ 带着它打开。
#[test]
fn a_read_without_a_digest_does_not_open_an_editor_that_could_never_save() {
    let sha = crate::find::testing::fake_sha256("hi\n");
    let o = crate::source::Origin::named("devbox");
    assert_eq!(
        opened_from_reply(
            &o,
            Ok(
                serde_json::json!({ "path": "/a", "bytes": 3, "text": "hi\n", "sha256": sha.clone() })
            )
        ),
        Ok(Some(Opened {
            text: "hi\n".into(),
            sha256: sha
        }))
    );
    // 没摘要 ⇒ 回包认不出（形状由两端共用的类型定；版本错开由握手指纹先拦）。
    opened_from_reply(
        &o,
        Ok(serde_json::json!({ "path": "/a", "bytes": 3, "text": "hi\n" })),
    )
    .expect_err("没摘要竟然打开了");
    // 摘要那一格不像样 ⇒ 后端太旧。
    let e = opened_from_reply(
        &o,
        Ok(serde_json::json!({ "path": "/a", "bytes": 3, "text": "hi\n", "sha256": "abc" })),
    )
    .expect_err("摘要不像样竟然打开了");
    assert!(
        e.said.contains(&copy_core::backend_old("devbox")),
        "那句话没说是后端太旧：{e}"
    );
}

/// 存成之后基准是**发出去的那一份**：存在路上时又敲的字仍算没存（`dirty`）；摘要换成应答交的那一个。
#[test]
fn after_a_save_the_baseline_is_what_was_sent_and_the_digest_is_the_new_one() {
    let mut p = Pane::opened("/srv/a.txt", "a.txt", "old".into(), SHA0.to_string(), CAP);
    p.text = "sent".into();
    let sent = p.text.clone();
    p.text.push_str(" + typed while saving");
    let new_sha = crate::find::testing::fake_sha256("sent");
    p.mark_saved(&sent, Some(new_sha.clone()));
    assert!(p.dirty(), "存在路上时敲的字被当成存过了");
    assert_eq!(
        p.expect_sha256(),
        new_sha,
        "下一次存交的不是新摘要（会自撞 stale）"
    );
    p.mark_stale("x".into());
    assert!(p.stale);
    assert_eq!(p.text, "sent + typed while saving", "stale 动了用户的字");
    assert_eq!(p.expect_sha256(), new_sha, "stale 不该动基准摘要");
}

// ════════════════════════════════════════════════════════════════════════
// 编辑面的查找替换
// 要求：「标签页快捷键（Ctrl+T / Ctrl+W）· **查找替换** · 语法高亮 · 三击选行 —— 无排期」
// ＋ `§5.5`「（大文件模式）没有三击选行、查找替换、语法高亮」（那一格维持边界、出声）。
// ════════════════════════════════════════════════════════════════════════

/// 纯函数逐格对手写表：往后 / 往前 / 绕回 / 中文按**字**计 / 空查找串。
#[test]
fn find_from_walks_forward_backward_and_wraps_in_chars() {
    let t = "甲乙 foo 丙 foo";
    let cases: &[(&str, usize, bool, Option<(usize, usize)>)] = &[
        ("foo", 0, false, Some((3, 6))),
        ("foo", 4, false, Some((9, 12))),
        ("foo", 10, false, Some((3, 6))), // 绕回
        ("foo", 9, true, Some((3, 6))),
        ("foo", 3, true, Some((9, 12))), // 往前绕回
        ("丙", 0, false, Some((7, 8))),
        ("没有", 0, false, None),
        ("", 0, false, None),
    ];
    for (needle, from, back, want) in cases {
        assert_eq!(
            find_from(t, needle, *from, *back),
            *want,
            "{needle:?} 从 {from} {}",
            if *back { "往前" } else { "往后" }
        );
    }
    assert_eq!(replace_all("a-b-c", "-", "+"), ("a+b+c".to_string(), 2));
    assert_eq!(replace_all("abc", "", "x"), ("abc".to_string(), 0));
    assert_eq!(replace_chars("甲乙丙", 1, 2, "XY"), "甲XY丙");
}

fn window_editing(text: &str) -> (crate::shell::FileWindow, egui::Context) {
    let cfg = String::from("find");
    let mut w = crate::shell::FileWindow::seeded(
        crate::source::Source::remote(cfg),
        "/srv".to_string(),
        None,
        Vec::<crate::source::Row>::new(),
    );
    w.edits.deliver(Arrived::Text {
        path: "/srv/a.txt".into(),
        name: "a.txt".into(),
        text: text.to_string(),
        sha256: crate::find::testing::fake_sha256(""),
        cap: 8 * 1024 * 1024,
    });
    let ctx = egui::Context::default();
    for _ in 0..2 {
        crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    }
    assert!(w.editing().is_some(), "编辑面没立起来");
    (w, ctx)
}

fn picked(ctx: &egui::Context) -> Option<(usize, usize)> {
    egui::TextEdit::load_state(ctx, crate::bigfile::normal_editor_id("/srv/a.txt"))
        .and_then(|s| s.cursor.char_range())
        .map(|r| {
            let r = r.as_sorted_char_range();
            (r.start.0, r.end.0)
        })
}

/// 窗口那条路：下一个 ⇒ 选中第一处、再下一个 ⇒ 第二处、上一个 ⇒ 回第一处；没有 ⇒ 查找栏上说「没找到」、选区不动；
/// 替换 ⇒ 换掉选中那一处并选中下一处；全部替换 ⇒ 说换了几处、编辑框的字逐字等于手写期望。
/// 查找条平时收着，Ctrl+F 才浮出来、真画在编辑面上。
#[test]
fn find_and_replace_walk_the_editor_text_through_the_window() {
    let (mut w, ctx) = window_editing("x=1\nx=2\ny=3\n");
    let painted = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    assert!(
        !painted
            .iter()
            .any(|t| t == copy_core::copy_static!("rsFilewinShell.editor.replaceAll")),
        "没按 Ctrl+F 查找条就摆出来了"
    );
    let ctrl_f = egui::Event::Key {
        key: egui::Key::F,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    crate::find::testing::frame_text(&ctx, &mut w, vec![ctrl_f]);
    let painted = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    // 查找框 · 替换框空着时画的是提示字（「查找」「替换为」）；↑ ↓ × 是图标（悬停说「上一个」「下一个」）。
    assert!(
        painted
            .iter()
            .any(|t| t.ends_with(&*copy_text("rsFilewinShell.editor.findLabel", &[]))),
        "编辑面上没画查找框"
    );
    for label in [
        copy_core::copy_static!("rsFilewinShell.editor.replaceLabel"),
        copy_core::copy_static!("rsFilewinShell.editor.replaceOne"),
        copy_core::copy_static!("rsFilewinShell.editor.replaceAll"),
    ] {
        assert!(
            painted.iter().any(|t| t == label),
            "编辑面上没画「{label}」"
        );
    }
    w.find_bar_mut().expect("查找栏").needle = "x=".into();
    assert!(w.find_in_editor(&ctx, false));
    assert_eq!(picked(&ctx), Some((0, 2)));
    assert!(w.find_in_editor(&ctx, false));
    assert_eq!(picked(&ctx), Some((4, 6)));
    assert!(w.find_in_editor(&ctx, true));
    assert_eq!(picked(&ctx), Some((0, 2)));
    w.find_bar_mut().unwrap().needle = "zz".into();
    assert!(!w.find_in_editor(&ctx, false));
    assert_eq!(picked(&ctx), Some((0, 2)), "没找到却挪了选区");
    assert_eq!(
        w.find_bar_mut().unwrap().notice.as_deref(),
        Some(&*copy_core::copy_text(
            "rsFilewinShell.editor.findNone",
            &[("needle", "zz")]
        ))
    );
    // 替换：选中的恰是查找串 ⇒ 换掉它、选中下一处。
    {
        let f = w.find_bar_mut().unwrap();
        f.needle = "x=".into();
        f.with = "k=".into();
    }
    assert_eq!(w.replace_in_editor(&ctx, false), 1);
    assert_eq!(w.editing().unwrap().text, "k=1\nx=2\ny=3\n");
    assert_eq!(picked(&ctx), Some((4, 6)), "换完没选中下一处");
    assert_eq!(w.replace_in_editor(&ctx, true), 1);
    assert_eq!(w.editing().unwrap().text, "k=1\nk=2\ny=3\n");
    assert_eq!(
        w.find_bar_mut().unwrap().notice.as_deref(),
        Some(&*copy_core::copy_text(
            "rsFilewinShell.editor.replacedAll",
            &[("n", "1")]
        ))
    );
    assert!(
        w.editing().unwrap().dirty(),
        "替换之后编辑面不算改过 —— 存不回去"
    );
}

/// 大文件模式：查找栏不画，编辑面说一句「大文件模式没有查找替换」（`§5.5` 的边界）；方法也不动字。
#[test]
fn big_file_mode_has_no_find_and_says_so() {
    let big = "a".repeat(300 * 1024);
    let (mut w, ctx) = window_editing(&big);
    assert!(w.editing().unwrap().big.is_big(), "语料没进大文件模式");
    w.find_open = true;
    let painted = crate::find::testing::frame_text(&ctx, &mut w, Vec::new());
    let (foot, _) = w.editor_status(&ctx).expect("编辑页没有底条那一行");
    assert!(
        foot.contains(&copy_text("rsFilewinShell.editor.findBig", &[])),
        "大文件模式没出声（底条那一行）：{foot}"
    );
    assert!(
        !painted
            .iter()
            .any(|t| *t == copy_text("rsFilewinShell.editor.replaceAll", &[])),
        "大文件模式也画了查找栏"
    );
    w.find_bar_mut().unwrap().needle = "a".into();
    assert_eq!(w.replace_in_editor(&ctx, true), 0);
    assert_eq!(w.editing().unwrap().text.len(), big.len());
}

/// 〔有损名全寻址（「有损名的…编辑」）〕存盘那一行按字节切：有损目录 ⇒ `root` 发 `{"b16": …}`、
/// 合法 UTF-8 的尾段照旧是字符串；读文本那一行的 `path` 同理（期望手写）。
#[test]
fn a_lossy_path_is_saved_by_its_bytes() {
    let at = crate::source::RemotePath::from_bytes(b"/srv/d\xff/f.txt");
    let v = serde_json::to_value(save_args_at(&at, "x", SHA0)).unwrap();
    assert_eq!(v["root"], serde_json::json!({ "b16": "2f7372762f64ff" }));
    assert_eq!(v["rel"], "f.txt");
    let plain = crate::source::RemotePath::plain("/srv/a.txt");
    let v = serde_json::to_value(save_args_at(&plain, "x", SHA0)).unwrap();
    assert_eq!(v["root"], "/srv", "合法 UTF-8 那一形变了");
    assert_eq!(v["rel"], "a.txt", "合法 UTF-8 那一形变了");
}

/// 写进去了、却没拿到新摘要 ⇒ **算存成了**（不说「没保存」），另挂一句「重开后再改」；
/// 基准摘要不动 ⇒ 下一次存交旧的那一份，撞 stale 而不是悄悄覆盖。
#[test]
fn a_save_without_a_new_digest_is_saved_with_a_note_and_keeps_the_old_baseline() {
    let mut p = Pane::opened("/srv/a.txt", "a.txt", "old".into(), SHA0.to_string(), CAP);
    p.text = "new".into();
    p.mark_saved("new", None);
    assert!(!p.dirty(), "写进去了却还算没存");
    assert_eq!(p.last_save, Some(Ok(())), "写进去了却报了没保存");
    assert_eq!(
        p.save_note.as_deref(),
        Some(copy_core::copy_static!("rsFilewinEditor.saved.noDigest"))
    );
    assert_eq!(p.expect_sha256(), SHA0, "没拿到新摘要却换了基准");
    // 下一次真拿到了 ⇒ 那句收起
    p.mark_saved("new", Some(crate::find::testing::fake_sha256("new")));
    assert_eq!(p.save_note, None);
}
