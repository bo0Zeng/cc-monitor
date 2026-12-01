//! # 要求住址：本模块头注（平面 ② 真建 tmux 会话 / 就地键入：ccm 容器路 · `session-open` · 换号重启经 [`run`] 走这里）
//!
//! 核的是：`send-into` 时不新建会话 ·「`typed` 只有 `send-keys` 的退出码那么强」·
//! 刻意不做的三件（不 attach · 不过 shell · 不顺手建会话）、`created` / `typed` 结局表。
//! 先过门再键入对 `INVARIANTS §34` Gate 2；精确目标形态对 `INVARIANTS §31a`。

use super::*;

// 判据拿 JSON 写样例（多一格 · 缺一格 · 类型不对 ⇒ `bad_args`），再过值域那一道。
fn parse_request(args: &serde_json::Value) -> Result<LaunchRequest, Said> {
    let req: LaunchReq = serde_json::from_value(args.clone()).map_err(|e| {
        crate::common::said::Said::new(
            "bad_args",
            crate::common::contract::malformed_said(&e.to_string()),
        )
    })?;
    super::parse_request(req)
}
use crate::common::said::Said;

fn args(v: serde_json::Value) -> serde_json::Value {
    v
}

#[test]
fn parses_a_well_formed_create_request() {
    let r = parse_request(&args(serde_json::json!({
        "mode": "create-or-attach",
        "name": "cc-1a2b3c4d",
        "payload": "claude --resume x",
        "cwd": "/home/u/p",
        "ccm_sid": "1a2b3c4d-0000-0000-0000-000000000000",
    })))
    .expect("应当解析成功");
    assert_eq!(r.mode, Mode::CreateOrAttach);
    assert_eq!(r.name, "cc-1a2b3c4d");
    assert_eq!(r.cwd.as_deref(), Some("/home/u/p"));
}

/// **没有 `attach-only`** —— attach 是平面 ③，backend 开不了你面前的窗。
#[test]
fn attach_is_not_a_mode_here() {
    let (e, diag) = crate::common::contract::tests::diag(|| {
        parse_request(&args(serde_json::json!({
            "mode": "attach-only", "name": "x", "payload": "y"
        })))
        .unwrap_err()
    });
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    // 句子只说「请求格式不对」；为什么记在日志那一行诊断里，也跟进复制详情的原话。
    assert_eq!(
        e.said,
        copy_core::copy_text("beContract.malformed.say", &[])
    );
    assert!(
        diag.contains("unknown variant `attach-only`"),
        "诊断没说清楚为什么：{diag}"
    );
    assert!(
        e.raw
            .as_deref()
            .is_some_and(|r| r.contains("unknown variant")),
        "原话里没有诊断：{:?}",
        e.raw
    );
}

#[test]
fn shape_validation_rejects_the_things_that_would_break_tmux() {
    let base = |name: &str, payload: &str| serde_json::json!({ "mode": "send-into", "name": name, "payload": payload });
    for (name, payload, why) in [
        ("", "p", "空名字"),
        ("n", "", "空载荷"),
        ("a:b", "p", "名字含 `:`（tmux 目标语法）"),
        ("n", "a\nb", "载荷含控制字符（会多敲一次回车）"),
    ] {
        match parse_request(&base(name, payload)) {
            Ok(_) => panic!("{why} 居然通过了"),
            Err(e) => assert_eq!(e.code.as_deref(), Some("bad_args"), "{why}"),
        }
    }
    // 超长
    let long = "x".repeat(MAX_FIELD_BYTES.as_len() + 1);
    assert_eq!(
        parse_request(&base("n", &long))
            .unwrap_err()
            .code
            .as_deref(),
        Some("bad_args")
    );
    // `ccm_sid` 只收会话 id（`cmd_wire::Sid` 那一个值域，解入参那一下就判，与模式无关）
    let e = parse_request(&serde_json::json!({
        "mode":"create-or-attach","name":"n","payload":"p","ccm_sid":"a b"
    }))
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    // `ccm_sid` 是会话 id（`cmd_wire::Sid`，全仓一个值域）：`_` · `-` 开头 · 超长都不收。
    for bad in [
        "a_b",
        "-x",
        &"a".repeat(shell_quote_core::SESSION_ID_MAX + 1),
    ] {
        let e = parse_request(&serde_json::json!({
            "mode":"create-or-attach","name":"n","payload":"p","ccm_sid":bad
        }))
        .unwrap_err();
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad:?}");
    }
}

/// 形状校验拒下的契约错交整份：那一句只有「请求格式不对」，哪一格 · 为什么进原话（复制详情里看得到）。
#[test]
fn shape_refusals_keep_their_diagnostic_as_raw() {
    let say = copy_core::copy_text("beContract.malformed.say", &[]);
    let long = "x".repeat(MAX_FIELD_BYTES.as_len() + 1);
    for (args, diag) in [
        (
            serde_json::json!({ "mode": "send-into", "name": "n", "payload": "" }),
            "payload",
        ),
        (
            serde_json::json!({ "mode": "send-into", "name": "n", "payload": long }),
            "too long",
        ),
        (
            serde_json::json!({ "mode": "create-or-attach", "name": "n", "payload": "p", "width": "80" }),
            "`width` and `height`",
        ),
        (
            serde_json::json!({ "mode": "create-or-attach", "name": "n", "payload": "p", "width": "x", "height": "1" }),
            "decimal digits",
        ),
    ] {
        let e = parse_request(&args).unwrap_err();
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{args}");
        assert_eq!(e.said, say, "{args}");
        assert!(
            e.raw.as_deref().unwrap_or_default().contains(diag),
            "{args}：诊断没进原话：{e:?}"
        );
    }
}

/// ★`agent` / `width` / `height` 的形状校验。
///
/// # 为什么 `width`/`height` 要一条**「只给一半就拒」**
///
/// 只给 `width` 时 tmux 会拿默认值补 `height` ⇒ 会话**起得来**、尺寸**只对一半**。
/// 那是「写了个修饰、看起来生效了、其实只生效了一半」——本仓反复消灭的那个形状。
/// ⇒ 这里 fail-fast，而不是让它变成一个没人看得出来的怪尺寸。
#[test]
fn the_create_only_fields_have_their_own_shapes() {
    let ok = |extra: serde_json::Value| {
        let mut v = serde_json::json!({
            "mode":"create-or-attach","name":"n","payload":"p"
        });
        let obj = v.as_object_mut().expect("对象");
        for (k, x) in extra.as_object().expect("对象") {
            obj.insert(k.clone(), x.clone());
        }
        v
    };
    // 合法的一组：三个都给
    let r = parse_request(&ok(serde_json::json!({
        "agent":"claude","width":"220","height":"50"
    })))
    .expect("三个都合法时应当通过");
    assert_eq!(r.agent.as_deref(), Some("claude"));
    // 写空 ⇒ 标上默认那一家（认法同 `ccm --ccm-agent`）。
    let blank = parse_request(&ok(serde_json::json!({"agent":""}))).expect("写空该通过");
    assert_eq!(blank.agent.as_deref(), Some("claude"));
    assert_eq!(
        (r.width.as_deref(), r.height.as_deref()),
        (Some("220"), Some("50"))
    );
    // 三个都不给也合法（`send-into` 那两条 mode 从来不带它们）
    let bare = parse_request(&ok(serde_json::json!({}))).expect("都不给也该通过");
    assert_eq!((bare.agent, bare.width, bare.height), (None, None, None));

    for (extra, why) in [
        (
            serde_json::json!({"agent":"a b"}),
            "agent 含空格（它进 tmux option 值）",
        ),
        (serde_json::json!({"agent":"a\nb"}), "agent 含控制字符"),
        (
            serde_json::json!({"agent":"gemini"}),
            "agent 不是注册表里的一家",
        ),
        (
            serde_json::json!({"width":"220"}),
            "★只给 width 不给 height",
        ),
        (
            serde_json::json!({"height":"50"}),
            "★只给 height 不给 width",
        ),
        (
            serde_json::json!({"width":"22a","height":"50"}),
            "width 不是纯数字",
        ),
        (serde_json::json!({"width":"","height":"50"}), "width 为空"),
        (
            serde_json::json!({"width":"12345","height":"50"}),
            "width 超过 4 位",
        ),
        (
            serde_json::json!({"width":"220","height":"-5"}),
            "height 带负号",
        ),
    ] {
        match parse_request(&ok(extra)) {
            Ok(_) => panic!("{why} 居然通过了"),
            Err(e) => assert_eq!(e.code.as_deref(), Some("bad_args"), "{why}"),
        }
    }
}

/// ★★**收得下 ≠ 起作用**：那三个新字段必须真的被 `run` 用掉。
///
/// # 它补的洞
///
/// 入参类型 [`LaunchReq`] 管「收得下」（键名与类型由它定，协议参考与 TS 从它生成），
/// 而它**只管收** —— 一个字段完全可以「解析出来、存进结构体、
/// 然后一个地方都不用」。⇒ 症状是 **ccm 照发、backend 照收、`@ccm_agent` 与尺寸静默消失**，
/// 而两侧任何一条现有判据都不会红。**那正是本命令要防的那件事。**
///
/// ⚠ 这里只能判**源码形态**（真验要起 tmux，红线禁）。诚实边界写在这儿，别读大了。
#[test]
fn the_create_arm_actually_uses_the_three_new_fields() {
    let prod = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/mod.rs"
    ));
    // ★ 抽取器自检：剥注释器没把代码也剥掉（建条当天生产段 300+ 行）。
    assert!(
        prod.lines().count() >= 200,
        "`control/sessions/launch/mod.rs` 的生产段只剩 {} 行 —— 剥注释器把代码也剥了？下面几条会零命中地绿",
        prod.lines().count()
    );
    for (needle, what) in [
        ("req.agent", "`agent` 读点"),
        ("\"@ccm_agent\"", "`@ccm_agent` 这个 tmux option 名"),
        ("req.width", "`width` 读点"),
        ("req.height", "`height` 读点"),
        ("\"-x\"", "`new-session` 的 `-x`"),
        ("\"-y\"", "`new-session` 的 `-y`"),
    ] {
        assert!(
            prod.contains(needle),
            "生产段里找不到 {what}（needle {needle:?}）—— 字段**收得下却不起作用**：\n\
                 ccm 照发、backend 照收，而 `@ccm_agent` 与窗口尺寸静默消失。\n\
                 `launch_fields_match_its_parser_and_output` 那面镜子只看解析器与输出构造器，\n\
                 **它看不见这一格**（这就是本条存在的全部理由）。"
        );
    }
}

/// ★ **不许照抄 monitor 的「禁双引号」** —— 那是 PowerShell 专属。
///
/// 这条路是 argv 直传，双引号只是一个普通字符。抄过来会让一大批合法载荷被拒，
/// 而且是以一个在这条路上根本不存在的理由。
#[test]
fn a_double_quote_in_the_payload_is_perfectly_fine_here() {
    let r = parse_request(&serde_json::json!({
        "mode": "send-into",
        "name": "cc-x",
        "payload": "claude --resume \"my session\"",
    }))
    .expect("双引号在 argv 直传的路上是合法字符");
    assert!(r.payload.contains('"'));
}

/// 切出 `run()` 里某一个 `Mode::X =>` 分支的源码。
///
/// ⚠ **收尾锚点必须是「下一个 `Mode::` 分支头」，不能写死某一个分支名。**
/// 实测踩到过：新分支 `Mode::SendKeysRaw` 插在 `SendInto` 与 `CreateOrAttach` 之间，
/// 而那两条判据的收尾锚点写死了 `Mode::CreateOrAttach =>` ⇒ 它们把**两个分支当成一个**
/// 扫，断言照样全绿（249 条一条没红）。**扫到了东西，但扫的不是那件事** —— 本仓这一族
/// 的又一次（`tmux_backend_gate_guard` 的硬编码文件表是同一个病）。
/// 「收尾行」与「枚举头」两个针 —— **运行时拼，源码里不留不配对的大括号**。
///
/// ⚠ `readonly_guard::no_test_code_leaks_into_any_production_section` 的剥法是**数括号**：
/// 字符串字面量里一个孤立的大括号会让 `mod tests` 那一层被提前配平收尾，
/// 于是测试属性「泄漏」进生产段。它当场逮到过一次（`[("launch.rs", 2)]`），
/// 而它的报错文案逐字预言了这个形状。**别去改剥法，改措辞。**
fn tail_brace() -> String {
    // 码点 7d 就是右大括号。**用码点写、不写字面大括号** —— `\u{..}` 自带一对，
    // 于是这一行的括号收支为 0（详见上面 `tail_brace` 头注那段病史）。
    format!("\n{}\n", '\u{7d}')
}
fn enum_mode_head() -> String {
    format!("pub enum Mode {}", '\u{7b}')
}

fn arm_of<'a>(src: &'a str, head: &str) -> &'a str {
    let at = src
        .find(head)
        .unwrap_or_else(|| panic!("找不到分支 `{head}` —— 抽取坏了，断言会空转"));
    let rest = &src[at + head.len()..];
    let end = rest.find("Mode::").unwrap_or(rest.len());
    let arm = &src[at..at + head.len() + end];
    assert!(
        arm.len() > 150,
        "`{head}` 只切出 {} 字节 —— 抽取坏了",
        arm.len()
    );
    arm
}

/// `=name:` 就是 tmux 的精确匹配形（裸 `-t` 会打到兄弟会话上）。只有这一个家。
#[test]
fn exact_target_is_the_exact_match_shape() {
    assert_eq!(exact_target("cc-abc"), "=cc-abc:");
    assert_eq!(exact_target("si*"), "=si*:");
}

/// ★ #76 防线的形态迁移：`send-into` **绝不新建会话**。
///
/// CLI 渲染器那条防线（今天在 `ccm_invocation.rs`，让 `send-into` 强制走兜底）挡的是
/// 「用 create-or-attach 的语法去近似 send-into」；backend 直接调 tmux 之后那个
/// 表达力缺口没了，但**语义陷阱还在**：顺手新建就是 #76 的反向。
///
/// 这条扫的是 `run()` 的 `SendInto` 分支源码：它里面不许出现 `new-session`。
/// ★ **建会话必须是后台建**。
///
/// `-d` 不是可有可无的旗标，它**就是**「后台建会话」这件事：没有它，
/// `tmux new-session` 会去 attach 当前终端，而后端这条路上根本没有终端。
///
/// # 为什么这条到今天才有
///
/// 定框 **E10** 逐字举证过「`-d` 去掉 …… SURVIVED `cargo test`，只有 shell e2e 抓住」。
/// 08-07 重跑那份举证：**B（`@ccm_sid` 改名）与 C（Gate 3 门限放松）今天仍然 SURVIVED**，
/// 而 A（去掉 `-d`）**会红** —— 但读诊断就知道那是**假信号**：红的是
/// `backend_kill` 的创建路径人群探测器（它的发现口径恰好含 `-d`），
/// 诊断说的是「那条路没了 ⇒ 删登记」，照做反而会把这条路移出人群。
///
/// ⚠ **订正上面 B 那一格**：本文件的创建臂**今天不再写
/// `@ccm_sid`** 了（建会话不写身份，见 [`create_steps`] 的头注）
/// ⇒ 「`@ccm_sid` 改名」那个变异**在本文件里已经没有靶子**。
/// 而这一族今天真有人盯着，只是**不在本文件**：`readonly_guard` 只许 `control/sessions/terminals/identity_tag/mod.rs` 写 tmux 变量，
/// `ccm/plan_tests.rs::the_container_path_carries_every_intent_inward` 钉渲出的命令不写身份 ⇒ **门① 会红、门③ 仍不会**。
/// 别把「门③ 绿」读成「没人看着」，也别读成「有人看着」—— 它们分在别的判据里。
///
/// ⇒ E10 说结构守卫**钉得住顺序与字面量**，那这一条就该有人写。本条补上。
/// 它不改变 E10 的结论（argv 的**语义**仍要 e2e），只是把能钉的那半钉住。
#[test]
fn the_create_argv_is_detached_and_names_the_session() {
    let src = include_str!("../../../../../src/backend/control/sessions/launch/mod.rs");
    let prod = src
        .split(concat!("#[cfg", "(test)]"))
        .next()
        .expect("生产段");
    // 抽取器自检：切没了就零命中地绿。
    assert!(
        prod.contains("fn run"),
        "切出来的生产段里没有 `fn run` —— 切点变了，本条会零命中地绿"
    );
    assert!(
        prod.contains(r#"vec!["new-session", "-d", "-s""#),
        "创建分支的 argv 不再是 `[\"new-session\", \"-d\", \"-s\", …]`。\n\
             `-d` 一去掉，tmux 就会去 attach 当前终端 —— backend 这条路上没有终端，\n\
             会话建不起来或挂住，而**除了真二进制 e2e 没人会发现**（E10 举证过）。\n\
             顺序也钉在这里：`-s` 必须紧跟在 `-d` 之后、名字紧跟 `-s`。\n\
             真要改形态，先想清楚谁来接住它 —— 别指望现有 cargo test。"
    );
}

#[test]
fn send_into_never_creates_a_session() {
    let src = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/mod.rs"
    ));
    let arm = arm_of(&src, "Mode::SendInto =>");
    let verb = format!("new-{}", "session");
    assert!(
        !arm.contains(&verb),
        "`send-into` 分支里出现了建会话 —— 那是 #76 的反向：\n\
             用户以为在复用那个 idle 会话，实际被丢进一个新建的空 shell。\n\
             会话不存在时**报错**（`no_such_session`），别顺手建。"
    );
    // 存在性检查走 `gate::admit`（同一次探测顺带取回
    // `@ccm_sid` 与句柄）。**保证**：不存在回 `no_such_session`，
    // 由 `admit` 里那条 `let Some(p) = probe(target)? else` 兜着。
    assert!(
        arm.contains("gate::admit"),
        "`send-into` 分支不过 `gate::admit` —— 那就既没查会话在不在（`no_such_session`），\
             也没过 §34 的 Gate 2"
    );
}

/// ★★ **前提触发器：载荷内容至今**不是**安全边界**〔audit-0805 08-08，Phase G 第 95 件〕。
///
/// # 它守的是那条登记
///
/// 08-08 先核出来的事实：`payload` 从 webview 一路进到这里，本后端只查
/// **三件形状**（非空 / 长度上限 / 无控制字符），**不查它是什么命令**。
/// 也就是说前端能送任意载荷 —— 于是渲那一行的那一侧（今天是调用行渲染器 `ccm_invocation.rs`）里那几道字符闸
///（透传参数 · 配置目录 · launcher 那几道）都是**纵深，不是边界**，
/// 而真边界是**这一条路的 `admit`**（会话身份 §34 Gate 2）与**前端执行面**（CSP/能力表）。
///
/// ⚠ 那条登记整个压在「本函数只做形状检查」上，而**没人盯着它**：
/// 谁哪天给 `check_field` 加一道 shell 安全校验，或把 `payload` 换成结构化的 argv，
/// **边界就搬家了** —— 那是好事，但 `§5 4h` 与 monitor 那几处「纵深不是边界」的注释
/// 会当天变成假话，而没有任何东西会红。
///
/// ⇒ 本条钉「今天仍然只有那三件形状检查」。它红的时候**不是坏消息**：
/// 诊断里直接写清「去把 4h 与那几处注释一起重判」。
///
/// ⚠ 本条是**源码层**（读自己这份源码的函数体）：挡得住「悄悄加/减一道检查」，
/// 挡不住「`MAX_FIELD_BYTES` 被调大」——那是量纲不是姿态，数与超了怎么办写在那个 `Cap` 上，不归本条。
#[test]
#[expect(
    clippy::needless_range_loop,
    reason = "数括号那一段要下标定函数体的终点"
)]
fn the_payload_is_still_only_shape_checked() {
    let src = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/mod.rs"
    ));
    let at = src
        .find("fn check_field(")
        .expect("`check_field` 不见了 —— 形状检查搬家了，要跟着重判");
    // 切到函数体收尾（花括号配平；两个字符字面量成对出现）。
    let bytes = src.as_bytes();
    let open = (at..bytes.len())
        .find(|&i| bytes[i] == b'{')
        .expect("找不到函数体起点");
    let mut depth = 0i32;
    let mut end = bytes.len();
    for i in open..bytes.len() {
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth -= 1;
            if depth == 0 {
                end = i + 1;
                break;
            }
        }
    }
    let body = &src[open..end];
    assert!(
        (5..40).contains(&body.lines().count()),
        "切出来的 `check_field` 有 {} 行，不像那个函数（配平切错了，本条会零命中地绿）",
        body.lines().count()
    );

    // 今天的三件形状检查，一件都不许少（少了 = 姿态变松，也要有人看见）。
    for (needle, what) in [
        ("is_empty()", "非空"),
        // 长度那一件抽成 `check_len`（会话名也用它，名字的其余两件归 Gate 1 那一份）。
        ("check_len(", "长度上限"),
        ("is_control", "无控制字符"),
    ] {
        assert!(
            body.contains(needle),
            "`check_field` 里没有「{what}」那一件了（找 `{needle}`）。\n\
                 三件形状检查是**下界**：少一件，连「形状」都不成立了。"
        );
    }

    // ★ 正题：**不许出现内容/shell 语义的判定**。
    // ⚠ **两种写法都要认**〔08-08 变异证伪〕：第一版只找双引号形（`";"`），
    // 而真去加检查的人写的是 Rust 字符字面量（`';'`）—— 变异当场存活。
    // 「只认一种写法」是本工作区一直在治的病，这次犯在我自己的探针上。
    let dq = '"';
    let sq = '\'';
    let mut probes: Vec<String> = Vec::new();
    for ch in [';', '|', '&', '`', '$'] {
        probes.push(format!("{dq}{ch}{dq}"));
        probes.push(format!("{sq}{ch}{sq}"));
    }
    for name in ["sanitize", "shell_safe", "is_shell", "metachar"] {
        probes.push(name.to_string());
    }
    for probe in probes {
        assert!(
            !body.contains(probe.as_str()),
            "`check_field` 里出现了 `{probe}` —— 看起来它开始**查载荷的内容**了。\n\
                 ★ 这不是坏消息，是**边界搬家了**：写着\n\
                 「载荷内容不是安全边界，monitor 侧那几道字符闸是纵深」，\n\
                 而那句话整个压在「本函数只做形状检查」上。\n\
                 ⇒ 请一起改：① `§5 4h` 那一行；② `payload.rs` 里 launcher 闸旁边\n\
                 与其判据头注中「纵深不是边界」那两处；③ 想清楚新边界的**姿态**\n\
                 （拒绝还是回落、错误文案给谁看）。别只加检查不改账。"
        );
    }
}

/// ★ `create-or-attach` **刻意不过门**，且理由必须仍然成立：
/// 它只在 `new-session` 成功（＝会话是本次刚建的）时才键入；
/// 建失败但会话已存在时**早返回、根本不键入**。
///
/// 这条是「刻意无机检 + 理由」的反面 —— 理由可机检就机检：
/// 一旦有人让这个分支在「会话已存在」时也去 `type_payload`，本条就红。
#[test]
fn create_or_attach_never_types_into_a_session_it_did_not_just_create() {
    let src = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/mod.rs"
    ));
    // ⚠ 用 `arm_of`，不用 `&src[at..]`（一直切到文件末尾）——
    // 那不是「这个分支」，是「这个分支之后的全部生产代码」：它是最后一个分支时看不出差别，
    // 有人在它后面再加一个 mode，断言面就会静默串到别人身上。
    let arm = arm_of(&src, "Mode::CreateOrAttach =>");
    let early = arm
        .find("created: false,")
        .expect("找不到「已存在 ⇒ 早返回」那一档");
    let types = arm.find("type_payload").expect("分支里没有 type_payload");
    assert!(
        early < types,
        "「会话已存在 ⇒ 早返回」不再排在键入之前 —— 那就会往一个**不是自己刚建的**\n\
             会话里键入，而这个分支没有 Gate 2（刻意只给 send-into 装门，理由就是这条）。\n\
             要么把早返回放回去，要么这里也得过 `gate::admit`。"
    );
}

/// 结局映射：三种成功形态的 `created`/`typed` 组合必须互不相同（否则调用方分不出来）。
#[test]
fn the_three_success_shapes_are_distinguishable() {
    let created = LaunchOutcome {
        created: true,
        typed: true,
    };
    let idempotent = LaunchOutcome {
        created: false,
        typed: false,
    };
    let sent = LaunchOutcome {
        created: false,
        typed: true,
    };
    assert_ne!(created, idempotent);
    assert_ne!(created, sent);
    assert_ne!(idempotent, sent);
}

// ===== 裸键 mode `send-keys-raw` 删了（之后无生产调用者）=====

/// mode 集合恰好是 `create-or-attach` / `send-into` 两个；删掉的 `send-keys-raw` 回 `bad_args`，
/// 错误文案列的是真集合（不再提那个名字）。
#[test]
fn the_mode_set_is_exactly_the_two_and_the_raw_one_is_gone() {
    let mode = |m: &str| serde_json::from_value::<Mode>(serde_json::json!(m)).ok();
    assert_eq!(mode("send-into"), Some(Mode::SendInto));
    assert_eq!(mode("create-or-attach"), Some(Mode::CreateOrAttach));
    for unknown in [
        "send-keys-raw",
        "send-keys",
        "attach-only",
        "",
        "send-into ",
    ] {
        assert_eq!(mode(unknown), None, "{unknown:?} 不该被认出来");
    }
    let (e, diag) = crate::common::contract::tests::diag(|| {
        parse_request(&serde_json::json!({
            "mode": "send-keys-raw", "name": "x-cc", "payload": "Escape"
        }))
        .expect_err("删掉的 mode 必须被拒")
    });
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    let listed = diag
        .split("expected")
        .nth(1)
        .unwrap_or_else(|| panic!("诊断没列 mode 集合：{diag}"));
    assert!(
        listed.contains("`create-or-attach`")
            && listed.contains("`send-into`")
            && !listed.contains("send-keys-raw"),
        "诊断列的不是真正的 mode 集合：{diag}"
    );
}

/// ★★ **覆盖地板（通用防线）：每个 `Mode` 变体都必须有分支、有解析、被判据扫过。**
///
/// 实测：新增一个变体时，既有那几条「扫某个分支源码」的判据**一条都不会红** ——
/// 它们只认自己写死的那个分支名。⇒ 加一条**枚举驱动**的判据：变体表变了就红，
/// 逼人回来给新变体配判据。（同族：`tmux_backend_gate_guard` 的硬编码文件表。）
#[test]
fn every_mode_variant_has_an_arm_and_a_parse_and_is_named_in_some_judge() {
    // 🔴 **两个语料分开了。**
    //
    // 原来只有一份 `raw`（那份生产文件的**全文**，含 `#[cfg(test)]` 段），
    // 生产面与判据面都从它取 —— 那成立的前提是**判据与生产代码同住一份文件**。
    // 剖分之后判据整批住 `tests/backend/control/sessions/launch/launch_tests.rs`，
    // 于是下面那句「整份文件里必须有人点名扫过这个分支」在生产文件里**恒假**
    //（现打红：「没有任何判据用 `arm_of` 扫过 `Mode::SendInto` 的分支」）。
    // ⇒ 生产面读生产文件，**判据面读本文件**。
    // ★ 这一格比原来强：原来判据面与生产面同源，往生产文件里贴一句
    //   `arm_of(&src, "Mode::X =>")` 的注释就能骗过它；现在骗不了。
    let raw = include_str!("../../../../../src/backend/control/sessions/launch/mod.rs");
    let judges = include_str!("launch_tests.rs");
    let src = guard_core::production_code(raw);
    // 从 Mode 枚举体里抽变体名。
    let at = src
        .find(enum_mode_head().as_str())
        .expect("找不到 Mode 枚举");
    let body = &src[at..at + src[at..].find(tail_brace().as_str()).expect("枚举没有收尾")];
    let variants: Vec<&str> = body
        .lines()
        .map(str::trim)
        .filter(|l| {
            l.ends_with(',')
                && !l.contains(' ')
                && l.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        })
        .map(|l| l.trim_end_matches(','))
        .collect();
    assert_eq!(
        variants.len(),
        2,
        "`Mode` 变体数变了（实得 {variants:?}）—— **这不是让你改数字**：\n\
             新增一个 mode 至少要补三样 —— `Mode::parse` 的一支、`run()` 的一个分支、\n\
             以及一条**扫那个分支源码**的判据（既有那几条只认自己写死的分支名，\n\
             新分支对它们是隐形的）。补完再把这个数棘上来。"
    );
    for v in &variants {
        assert!(
            src.contains(&format!("Mode::{v} =>")),
            "`Mode::{v}` 在 `run()` 里没有分支（或分支头写法不同）"
        );
        // 线上名由 serde 的 `kebab-case` 派生：每个变体都得解得出来（解不出 ⇒ 它永远收不到请求）。
        let wire: String = v
            .chars()
            .enumerate()
            .flat_map(|(i, c)| {
                let lead = (i > 0 && c.is_ascii_uppercase()).then_some('-');
                lead.into_iter()
                    .chain(std::iter::once(c.to_ascii_lowercase()))
            })
            .collect();
        assert!(
            serde_json::from_value::<Mode>(serde_json::json!(wire)).is_ok(),
            "`Mode::{v}` 的线上名 `{wire}` 解不出来 —— 那它永远收不到请求"
        );
        // 判据面：**本文件**里必须有人点名扫过这个分支（剖分后判据都住这儿）。
        assert!(
            judges.contains(&format!("arm_of(&src, \"Mode::{v} =>\")")),
            "没有任何判据用 `arm_of` 扫过 `Mode::{v}` 的分支 —— \n\
                 那个分支可以被改成任何样子而一条判据都不红"
        );
    }
}

/// ★ **`typed` 只有 `send-keys` 退出码那么强**〔audit-0805 F10 下半，报告 I-3〕。
///
/// # 它治的不是「没做探测」，是**替证据说大话**
///
/// `type_payload` 的全部依据就是送字那一串（`run_steps` 跑 `input_steps` 拼的 `send-keys` · `paste-buffer`）每一发的退出码 ——
/// **退 0 就 `Ok`**。送之前同一串里先退了窗格模式（`copy-mode -q`，copy-mode 吃键那一形没了），
/// 但退 0 仍说不出程序起没起来、shell 读没读它（`capture-pane` / `display-message` / `pane_in_mode` / `-X` 在
/// 那几个**生产函数体**里零命中 —— 不是「全仓零命中」：这几个词在本注释与下面那条判据的 needle 表里都出现着；
/// 那条判据扫的是抽出来的函数体，所以它自己不会自匹配，说法跟着它的真实扫描面走。）
///
/// 后果是链式的，且**每一环都在放大上一环的乐观**：
/// `send-keys` 退 0 → backend 回 `typed:true` → `backend_launch.rs` 逐字转发 →
/// 前端 `launch-cli-wire.ts:63` 逐字「`typed:false` 时 `reason` 必有值 ——
/// **那是回落到整串走终端的唯一线索**」⇒ `typed:true` **不回落** ⇒ 用户的载荷静默消失。
///
/// # 本条钉什么、不钉什么
///
/// **不钉**「探测做了没有」—— 那要真 tmux 才验得了（红线禁），
/// 而「加个看起来对的探测却没人能证明它管用」正是本区一直在批评的形状（功能件 §4）。
///
/// **钉的是**：那两个函数里**除了退出码之外没有第二种确认**。
/// 这句话今天成立，而契约与两处注释此前都在说「键入成功 / 真的键入了」——
/// 那是**替证据说大话**（定框 **E4**：静默失败要给身份；说大话是它的反面：
/// 把没有身份的成功说成确凿的成功）。
#[test]
fn typed_is_only_as_strong_as_the_send_keys_exit_code() {
    let src = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/mod.rs"
    ));
    for f in [
        "fn type_payload(",
        "fn run_steps(",
        "fn input_steps(",
        "fn to_pane(",
    ] {
        let at = src
            .find(f)
            .unwrap_or_else(|| panic!("找不到 `{f}` —— 改名了就把本条一起改"));
        let rest = &src[at..];
        let body = &rest[..rest
            .find(tail_brace().as_str())
            .map(|k| k + 3)
            .unwrap_or(rest.len())];
        // 抽取器自检：抽出来的得像个函数体。
        assert!(
            (3..60).contains(&body.lines().count()),
            "从 `{f}` 抽出 {} 行，不像函数体（抽取器坏了）",
            body.lines().count()
        );
        // 若将来真加了确认（capture-pane 核对 / display-message 读模态 / -X cancel），
        // 本条会红 —— 那时**要连契约与那两处注释一起改回「真的键入了」**。
        for confirm in ["capture-pane", "display-message", "pane_in_mode", "-X"] {
            assert!(
                !body.contains(confirm),
                "`{f}` 里出现了 `{confirm}` —— 看起来加了第二种确认。\n\
                     ★ 那是**好事**，但契约与注释此刻还写着「只有退出码那么强」：\n\
                     `LaunchOutcome::typed` 的说明与下一条判据。**一起改。**"
            );
        }
    }
}

/// ★ **契约必须自己说清 `typed` 有多强** —— 删掉那段警示就等于把无条件断言放回来。
///
/// 上一条是**禁词**（不许说大话），本条是**正向要求**（必须说清边界）。
/// 两条缺一不可：只禁词的话，把那句话删了不写替代，契约就退回「什么都没说」，
/// 而消费方默认会按字面把 `typed:true` 读成确凿落地 —— 那正是报告 I-3 的起点。
#[test]
fn the_contract_says_how_strong_typed_actually_is() {
    // 契约那一句住结局 `LaunchOutcome` 的 `typed` 那一格的文档注释（`session-open` · 换号重启读它判送没送到）。
    let src = include_str!("../../../../../src/backend/control/sessions/launch/mod.rs");
    let at = src
        .find("pub struct LaunchOutcome {")
        .expect("找不到 `LaunchOutcome` —— 改名了就把本条一起改");
    let rest = &src[at..];
    let doc = rest
        .split("pub(crate) typed: bool")
        .next()
        .and_then(|head| head.rsplit("pub(crate) created: bool,").next())
        .expect("结局里没有 `typed` 那一格");
    for needle in ["退出码为 0", "copy-mode"] {
        assert!(
            doc.contains(needle),
            "`LaunchOutcome::typed` 的说明里找不到 `{needle}` —— `typed` 的语义边界那句被删了或改写了。\n\
                 ★ 删掉它，契约就退回「什么都没说」，而消费方默认按字面把 `typed:true` 读成载荷确凿落地。\n\
                 要改措辞可以，但多强 · 已知反例两样都得留。"
        );
    }
}

/// ★ 契约与两处注释**不许再声称载荷「真的键入了」**。
///
/// 依据只有退出码时，那句话是假的（见上一条）。要改回去，得先有第二种确认。
/// ⚠ needle **运行时拼**，否则本条会在自己的注释里找到它而恒红。
#[test]
fn no_doc_claims_the_payload_really_landed() {
    let root = guard_core::addr::repo_root();
    let overclaim = format!("{}键入了", "真的");
    // 契约文档：帧与目录那一份 ＋ 每个功能一份命令参考（`src/shared/ccm/<功能>.md`）。
    let mut files = vec!["src/doc/IPC-COMMANDS.md".to_string()];
    files.extend(
        guard_core::files_by_extension(&root.join("src/shared/ccm"), "md")
            .into_iter()
            .map(|name| format!("src/shared/ccm/{name}")),
    );
    let mut total = 0usize;
    let mut hits = Vec::new();
    for f in &files {
        let body = std::fs::read_to_string(root.join(f))
            .unwrap_or_else(|e| panic!("{f} 读不到：{e} —— 文件搬了就把本条一起改"));
        total += body.len();
        let n = body.matches(overclaim.as_str()).count();
        if n > 0 {
            hits.push(format!("  {f}：{n} 处"));
        }
    }
    assert!(
        total > 20_000,
        "契约文档只读到 {total} 字节 —— 抽取器坏了，本条此刻是空转的"
    );
    assert!(
        hits.is_empty(),
        "这些地方还在声称载荷「真的落进去了」，而依据只有 `send-keys` 的退出码：\n{}\n\n\
             ★ tmux 在 pane 处于 copy-mode 时**照样退 0**（键被键表吃掉）⇒ \n\
             `typed:true` ⇒ 前端不回落（`launch-cli-wire.ts:63` 逐字：那是回落的**唯一线索**）\n\
             ⇒ 用户的载荷静默消失。**这是报告 I-3 那条链。**\n\
             要说「真的键入了」，先给它第二种确认（探测模态 / 回读），\n\
             而那要真 tmux 才验得了 —— 登记在，留给 e2e tier2。",
        hits.join("\n")
    );
}

// ═══ tmux 的原话进错误 · 次要动作失败留一行日志 ═══════════════════
//
// 要求：「`control/sessions/terminals/kill.rs` 用 `output()`，把 tmux 自己说的原因放进错误消息。
// **正确形状就在隔壁文件。**」· `§4.7 S5` 逐字「**处置不是别吞，是吞了要留一行日志**」。

/// 不起进程的 tmux 替身：按子命令分派结局，并记下每一次被调的 argv（顺序即调用顺序）。
#[expect(
    clippy::type_complexity,
    reason = "替身的结局那只手只在这一处，另起类型名只为过这条提示"
)]
struct FakeTmux {
    calls: std::cell::RefCell<Vec<Vec<String>>>,
    answer: Box<dyn Fn(&str) -> Result<Ran, Said>>,
}

impl FakeTmux {
    fn new(answer: impl Fn(&str) -> Result<Ran, Said> + 'static) -> Self {
        FakeTmux {
            calls: Default::default(),
            answer: Box::new(answer),
        }
    }
    /// 一串命令（`a ; b`）按最后那一条认：送键那一发前面带着退出窗格模式那一条。
    fn call(&self, a: &[&str]) -> Result<Ran, Said> {
        self.calls
            .borrow_mut()
            .push(a.iter().map(|s| s.to_string()).collect());
        (self.answer)(last_cmd(a)[0])
    }
    fn verbs(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .map(|c| {
                let c = last_cmd(c);
                if c[0] == "set-option" {
                    format!("set-option {}", c[3])
                } else {
                    c[0].clone()
                }
            })
            .collect()
    }
}

/// 一串 tmux 命令（`;` 隔开）里的最后那一条。
fn last_cmd<S: AsRef<str>>(a: &[S]) -> &[S] {
    match a.iter().rposition(|w| w.as_ref() == ";") {
        Some(i) => &a[i + 1..],
        None => a,
    }
}

fn said(ok: bool, s: &str) -> Result<Ran, Said> {
    Ok(Ran {
        ok,
        stderr: s.to_string(),
        cut: false,
    })
}

/// 起进程那一层报的（码 · 那一句）⇒ 命令级失败。
fn cmd_said((code, said): (&'static str, Said)) -> Said {
    crate::common::said::Said::new(code, said)
}

fn create_req() -> LaunchRequest {
    parse_request(&serde_json::json!({
        "mode": "create-or-attach",
        "name": "cc-w5vis",
        "payload": "claude --resume x",
        "cwd": "/home/u/p",
        "agent": "claude",
        // 带着它：建会话那一串照样不写身份（意图键加回来，下面 ③ 那张整条动词表当场红）。
        "ccm_sid": "1a2b3c4d-0000-0000-0000-000000000000",
    }))
    .expect("请求应当解析成功")
}

/// ★ S4：`create-or-attach` 那一臂的四格结局 —— 失败的两格**带 tmux 的原话**；
/// ★ S5：四步次要动作全失败 ⇒ **照样键入、照样回成功**（不阻断），且四步都真的被调过（没被短路掉）。
#[test]
fn w5vis_s4_s5_the_create_arm_carries_tmux_reasons_and_is_not_blocked_by_secondary_steps() {
    let req = create_req();
    // ① 建不出、也不存在 ⇒ `create_failed` 带原话。
    let f = FakeTmux::new(|verb| match verb {
        "new-session" => said(
            false,
            "can't create session: /home/u/p: No such file or directory",
        ),
        _ => said(false, "can't find session: cc-w5vis"),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("create_failed"));
    // 句子只带原因词；tmux 的原话进复制详情（`raw`），不上句子。
    assert_eq!(
        e.said,
        copy_text("beLaunch.create.failed", &[("name", "cc-w5vis")])
    );
    assert_eq!(
        e.raw.as_deref(),
        Some("can't create session: /home/u/p: No such file or directory")
    );
    assert_eq!(
        f.verbs(),
        ["new-session", "has-session"],
        "建不出之后只该问一次在不在"
    );
    // ② 建不出、但已存在 ⇒ 幂等短路：什么都不做（不键入）。
    let f = FakeTmux::new(|verb| said(verb == "has-session", "duplicate session: cc-w5vis"));
    let o = run_with(&req, &|a| f.call(a), &|| {}).expect("已存在是幂等成功");
    assert_eq!((o.created, o.typed), (false, false));
    assert_eq!(f.verbs(), ["new-session", "has-session"]);
    // ③ 建出来了、两步次要动作全失败 ⇒ 不阻断：照样键入、回成功；两步都真的被调过、键入排在它们之后。
    let f = FakeTmux::new(|verb| said(verb != "set-option", "invalid option: w5vis"));
    let o = run_with(&req, &|a| f.call(a), &|| {}).expect("次要动作失败不许阻断");
    assert_eq!((o.created, o.typed), (true, true));
    assert_eq!(
        f.verbs(),
        [
            "new-session",
            "set-option @ccm_agent",
            "send-keys",
            "send-keys",
        ]
    );
    // ④ 建出来了、键入失败 ⇒ `typed_unconfirmed` 带原话。
    let f = FakeTmux::new(|verb| match verb {
        "send-keys" => said(false, "can't find pane: %9"),
        _ => said(true, ""),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("typed_unconfirmed"));
    assert!(!e.said.contains("can't find pane"), "{}", e.said);
    assert_eq!(e.raw.as_deref(), Some("can't find pane: %9"));
}

/// ★ S5 的话：做成了不说；没做成 ⇒ 说哪一步、tmux 说的、后果（两步逐格，两向）。起不来 tmux 那一形同样要说。
#[test]
fn w5vis_s5_the_secondary_note_speaks_only_when_the_step_failed() {
    for step in [Secondary::AgentTag, Secondary::ClientTag] {
        assert_eq!(
            secondary_note("cc-x", step, &said(true, "")),
            None,
            "{step:?} 做成了不该说"
        );
        let n = secondary_note("cc-x", step, &said(false, "invalid option: w5vis"))
            .unwrap_or_else(|| panic!("{step:?} 没做成却一个字都没说"));
        for must in ["cc-x", "invalid option: w5vis", step.consequence()] {
            assert!(n.contains(must), "{step:?} 那句话里缺 `{must}`：{n}");
        }
        let n = secondary_note(
            "cc-x",
            step,
            &Err(
                crate::common::said::Said::new("no_tmux", "tmux 启动失败 · 未装")
                    .and_raw(Some("w5vis")),
            ),
        )
        .unwrap_or_else(|| panic!("{step:?} 起不来 tmux 却一个字都没说"));
        // 日志那一行：那一句 ＋ 原话（`Said::logged`）都在。
        assert_eq!(
            n,
            format!(
                "会话 \"cc-x\" 建好了，但{}没做成：tmux 启动失败 · 未装: w5vis —— {}",
                step.what(),
                step.consequence()
            )
        );
    }
}

/// ★ S4：真起一个假 tmux 子进程（退出码 · stderr 由它定 —— 异源），`ran` 把原话收下来。
#[cfg(unix)]
#[test]
fn w5vis_s4_ran_keeps_what_the_real_process_said_on_stderr() {
    let dir = test_home::scratch("w5vis-s4");
    let fake = dir.join("tmux");
    test_home::write_exe(
        &fake,
        "#!/bin/sh\nif [ \"$1\" = new-session ]; then echo 'duplicate session: w5vis' >&2; exit 1; fi\nexit 0\n",
    );
    let fake_tmux = || crate::platform::child::Child::new(&fake);
    let r = ran(fake_tmux(), &["new-session", "-d"]).expect("起得来");
    assert_eq!(
        r,
        Ran {
            ok: false,
            stderr: "duplicate session: w5vis".into(),
            cut: false,
        }
    );
    let r = ran(fake_tmux(), &["has-session"]).expect("起得来");
    assert!(r.ok);
    let e = ran(crate::platform::child::Child::new(dir.join("gone")), &["x"]).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("no_tmux"));
    // 起不来：句子只说原因词（未装），系统原话进复制详情。
    assert_eq!(
        e.said,
        copy_text(
            "reason.tmux.startFailed",
            &[(
                "why",
                &copy_core::spawn_reason(std::io::ErrorKind::NotFound)
            )]
        )
    );
    assert!(e.raw.is_some(), "系统原话丢了");
    // `said_of`：没说话 ⇒ 那句占位；一个灌一整屏的 tmux 按字截到 `SAID_CAP` 字并接 `…`（正好那么多字的不截）。
    assert_eq!(
        said_of(b"  \n"),
        copy_core::copy_static!("beLaunch.said.silent")
    );
    let exact = "错".repeat(SAID_CAP);
    assert_eq!(said_of(exact.as_bytes()), exact);
    let long = "错".repeat(SAID_CAP + 5);
    assert_eq!(said_of(long.as_bytes()), format!("{exact}…"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 接线（剥注释后的生产段）：零处 `let _ = tmux` · stderr 零处丢进 `Stdio::null()` · 零处 `.status()`。
/// 各带正控：S4 / S5 之前的原形必须被认出。
#[test]
fn w5vis_s4_s5_no_tmux_result_or_stderr_is_thrown_away_any_more() {
    fn offences(prod: &str) -> Vec<&'static str> {
        let mut v = Vec::new();
        if prod.contains("let _ = tmux(") {
            v.push("`let _ = tmux(`");
        }
        if prod.contains(".stderr(Stdio::null())") {
            v.push("`.stderr(Stdio::null())`");
        }
        if prod.contains(".status()") {
            v.push("`.status()`（只收退出码、原话丢了）");
        }
        v
    }
    let prod = guard_core::production_code(include_str!(
        "../../../../../src/backend/control/sessions/launch/mod.rs"
    ));
    assert!(
        prod.contains("fn run_with("),
        "切出来的生产段不对 —— 本条会零命中地绿"
    );
    assert_eq!(offences(&prod), Vec::<&str>::new());
    let old = format!(
        "{}\n{}\n",
        "let _ = tmux(&[\"set-option\", \"-t\", &t, \"@ccm_agent\", agent]);",
        "Command::new(\"tmux\").args(args).stderr(Stdio::null()).status()"
    );
    assert_eq!(offences(&old).len(), 3, "旧形没被全认出 —— 量具瞎了");
}

/// ★ `create-or-attach` 要新建的名字过 J6 新建那一条：
/// 过不了、会话也不在 ⇒ `bad_args` 带与 `ccm` 铸名同一句、**一次 `new-session` 都不起**；过不了但会话已在 ⇒ 幂等接回；
/// 过得了 ⇒ 先 `new-session`。
#[test]
fn the_create_arm_refuses_a_name_the_new_session_rule_refuses_unless_it_already_exists() {
    let with_name = |n: &str| {
        let mut r = create_req();
        r.name = n.to_string();
        r
    };
    for bad in ["-x", "a.b", "a*b"] {
        let f = FakeTmux::new(|_| said(false, "can't find session"));
        let e = run_with(&with_name(bad), &|a| f.call(a), &|| {}).unwrap_err();
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad}");
        assert_eq!(
            Some(e.fail.said),
            new_tmux_name_said(bad),
            "{bad}：说的不是 ccm 铸名那一句"
        );
        assert_eq!(f.verbs(), ["has-session"], "{bad}：判不过还去建了");
        let f = FakeTmux::new(|verb| said(verb == "has-session", ""));
        let o = run_with(&with_name(bad), &|a| f.call(a), &|| {}).expect("已在的会话照旧幂等接回");
        assert_eq!((o.created, o.typed), (false, false));
        assert_eq!(f.verbs(), ["has-session"]);
    }
    let f = FakeTmux::new(|_| said(true, ""));
    run_with(&create_req(), &|a| f.call(a), &|| {}).expect("合法名照旧建");
    assert_eq!(f.verbs()[0], "new-session");
}

/// `create-or-attach` 带了 `client` ⇒ 新建成之后、键入之前，把它写成那个会话的 `@ccm_client`（谁起的）；没带 ⇒ 不写。
/// ccm 自己的容器路交的是 `ccm`（`ccm_tests::the_container_launch_goes_through_the_one_door_with_every_field_intact`）。
#[test]
fn a_created_session_is_declared_by_whoever_created_it() {
    for (client, want) in [(Some("ccm"), true), (None, false)] {
        let mut args = serde_json::json!({
            "mode": "create-or-attach",
            "name": "cc-decl",
            "payload": "claude",
        });
        if let Some(c) = client {
            args["client"] = c.into();
        }
        let req = parse_request(&args).expect("请求应当解析成功");
        let seen = std::cell::RefCell::new(Vec::<String>::new());
        let fake = |a: &[&str]| -> Result<Ran, Said> {
            seen.borrow_mut().push(a.join(" "));
            Ok(Ran {
                ok: true,
                stderr: String::new(),
                cut: false,
            })
        };
        run_with(&req, &fake, &|| {}).expect("该建成");
        let seen = seen.into_inner();
        let tag = seen
            .iter()
            .position(|l| l.starts_with("set-option -t =cc-decl: @ccm_client "));
        let typed = seen
            .iter()
            .position(|l| l.contains("send-keys"))
            .expect("键入了");
        assert_eq!(tag.is_some(), want, "{seen:?}");
        if let Some(t) = tag {
            assert!(t < typed, "声明要在键入之前：{seen:?}");
            assert_eq!(seen[t], "set-option -t =cc-decl: @ccm_client ccm");
        }
    }
}

// ═══ busy1：送启动命令不被窗格模式吃掉 · 送不进时说清 ═══════════════════════════
//
// 10-13 用户敲 `ccm` 起不来：一条别人装的钩子把新会话的窗格切进 view-mode，ccm 随后送的启动命令被那个模式的键表吃掉
// （`f` 弹出 jump forward），命令没进 shell；那一发送键也没在期限内答，落成笼统的「tmux 5 秒内无应答」。

/// 新会话的窗格在送键之前进了 view-mode（一条出声的钩子）⇒ 启动命令照样进 shell（真 tmux，沙箱 server）。
#[cfg(target_os = "linux")]
#[test]
fn busy1_the_start_command_reaches_the_shell_even_if_the_new_pane_is_in_a_mode() {
    let sb = crate::tmux_sandbox::SandboxTmux::new("typemode");
    sb.ok(&[
        "set-hook",
        "-g",
        "session-created[98]",
        "run-shell -b \"'/gone/cc-monitor-backend' -- --tmux-notify 1 2\"",
    ]);
    let req = parse_request(&serde_json::json!({
        "mode": "create-or-attach",
        "name": "busy1-typed",
        "payload": "echo busy1-$((6*7))",
        "cwd": sb.dir().to_string_lossy(),
    }))
    .expect("请求应当解析成功");
    // 建完会话先等窗格真进了模式，再让生产那一臂往下走（钩子是后台跑的：不等就测不到那一形）。
    let tmux = |a: &[&str]| {
        let r = ran(sb.child(), a);
        if a[0] == "new-session" {
            assert!(
                sb.wait_for(3_000, |s| s.out(&[
                    "display-message",
                    "-p",
                    "-t",
                    "=busy1-typed:",
                    "#{pane_in_mode}"
                ]) == "1"),
                "前提没摆出来：新会话的窗格没进模式"
            );
        }
        r
    };
    let o = run_with(&req, &tmux, &|| {}).expect("该建成");
    assert_eq!((o.created, o.typed), (true, true));
    let landed = sb.wait_for(3_000, |s| {
        s.out(&["capture-pane", "-p", "-t", "=busy1-typed:"])
            .lines()
            .any(|l| l.contains("busy1-42") && !l.contains("echo"))
    });
    assert!(
        landed,
        "启动命令没进 shell（被窗格模式吃掉了）。窗格模式：{:?}；画面：\n{}",
        sb.out(&[
            "display-message",
            "-p",
            "-t",
            "=busy1-typed:",
            "#{pane_mode}"
        ]),
        sb.out(&["capture-pane", "-p", "-t", "=busy1-typed:"])
    );
}

/// 送键那一发：退非零 ⇒「启动命令未送达」；过了期限 ⇒ 也归 `typed_unconfirmed`（会话在、送没送到不知道），
/// 句子说送达未知、点名那个 tmux 会话，期限那句进复制详情 —— 不再是笼统的 `child_timed_out`。
#[test]
fn busy1_a_start_command_that_did_not_get_through_says_so() {
    let req = create_req();
    let f = FakeTmux::new(|verb| match verb {
        "send-keys" => said(false, "can't find pane: %9"),
        _ => said(true, ""),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("typed_unconfirmed"));
    assert_eq!(
        e.said,
        copy_text("beLaunch.type.failed", &[("name", "cc-w5vis")])
    );
    assert_eq!(e.raw.as_deref(), Some("can't find pane: %9"));

    let slow = crate::platform::child::ChildFail::TimedOut {
        program: "tmux".into(),
        after: crate::platform::child::Deadline::secs(5),
    };
    let slow_said = slow.to_string();
    let f = FakeTmux::new(move |verb| match verb {
        "send-keys" => Err(cmd_said(
            crate::platform::child::ChildFail::TimedOut {
                program: "tmux".into(),
                after: crate::platform::child::Deadline::secs(5),
            }
            .into_cmd_said("no_tmux", |w| w.to_string()),
        )),
        _ => said(true, ""),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("typed_unconfirmed"), "{}", e.said);
    assert_eq!(
        e.said,
        copy_text("beLaunch.type.timedOut", &[("name", "cc-w5vis")])
    );
    assert_eq!(e.raw.as_deref(), Some(slow_said.as_str()));
}

// ═══ busy2：送键没确认 ⇒ 分清两种；明确没送进 ⇒ 收掉本趟建的空会话 ═══════════════════

/// 送键那一发：退非零 ⇒ 「明确没送进」；过了期限 ⇒ 「送达未知」；两种都标着会话是本趟建的。线上照旧同一个码。
#[test]
fn busy2_a_start_command_that_did_not_get_through_says_which_kind() {
    let req = create_req();
    let f = FakeTmux::new(|verb| match verb {
        "send-keys" => said(false, "can't find pane: %9"),
        _ => said(true, ""),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("typed_unconfirmed"));
    assert_eq!(
        e.untyped,
        Some((
            Delivery::NotDelivered,
            Some(JustMade(exact_target(&req.name)))
        ))
    );

    let f = FakeTmux::new(|verb| match verb {
        "send-keys" => Err(cmd_said(
            crate::platform::child::ChildFail::TimedOut {
                program: "tmux".into(),
                after: crate::platform::child::Deadline::secs(5),
            }
            .into_cmd_said("no_tmux", |w| w.to_string()),
        )),
        _ => said(true, ""),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("typed_unconfirmed"));
    assert_eq!(
        e.untyped,
        Some((Delivery::Unknown, Some(JustMade(exact_target(&req.name)))))
    );

    // 别的失败（建不出来）不带这一格。
    let f = FakeTmux::new(|verb| match verb {
        "new-session" | "has-session" => said(false, "no"),
        _ => said(true, ""),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("create_failed"));
    assert_eq!(e.untyped, None);
}

/// 明确没送进 ⇒ 本趟建的那个只剩 shell 的会话收掉（真 tmux，沙箱 server）；里面跑着别的程序 · 开了第二个窗口的不动。
#[cfg(target_os = "linux")]
#[test]
fn busy2_a_bare_session_left_by_an_undelivered_start_command_is_reaped() {
    let sb = crate::tmux_sandbox::SandboxTmux::new("reap");
    let req = parse_request(&serde_json::json!({
        "mode": "create-or-attach",
        "name": "busy2-bare",
        "payload": "echo never",
        "cwd": sb.dir().to_string_lossy(),
    }))
    .expect("请求应当解析成功");
    // 真 tmux，只送键那一发答「没送进」。
    let tmux = |a: &[&str]| {
        if a.contains(&"send-keys") {
            return said(false, "not now");
        }
        ran(sb.child(), a)
    };
    let e = run_with(&req, &tmux, &|| {}).unwrap_err();
    let Some((Delivery::NotDelivered, Some(made))) = e.untyped else {
        panic!("没送进却没带回「刚建的」令牌：{:?}", e.untyped);
    };
    let real = |a: &[&str]| ran(sb.child(), a);
    // 收空壳只经 `kill::end`、只收令牌；别的几形在沙箱里自己建好再造令牌（判据那一口）。
    let reap_on = |m: JustMade| {
        crate::control::sessions::terminals::kill::end(
            crate::control::sessions::terminals::kill::Ending::Bare(m, &real),
        )
        .is_ok()
    };
    let reap = |name: &str| reap_on(JustMade(exact_target(name)));
    assert!(
        sb.run(&["has-session", "-t", "=busy2-bare:"])
            .status
            .success(),
        "前提：会话建了"
    );
    let seen = sb.out(&[
        "display-message",
        "-p",
        "-t",
        "=busy2-bare:",
        "#{session_windows} #{window_panes} [#{pane_start_command}] #{session_attached}",
    ]);
    assert!(reap_on(made), "只剩 shell 的会话该收掉：{seen}");
    assert!(
        !sb.run(&["has-session", "-t", "=busy2-bare:"])
            .status
            .success(),
        "会话还在"
    );

    // 里面跑着别的程序 ⇒ 不动。
    sb.ok(&["new-session", "-d", "-s", "busy2-busy", "sleep 600"]);
    assert!(!reap("busy2-busy"));
    assert!(sb
        .run(&["has-session", "-t", "=busy2-busy:"])
        .status
        .success());
    // 开了第二个窗口 ⇒ 不动。
    sb.ok(&["new-session", "-d", "-s", "busy2-two"]);
    sb.ok(&["new-window", "-t", "=busy2-two:"]);
    assert!(!reap("busy2-two"));
    assert!(sb
        .run(&["has-session", "-t", "=busy2-two:"])
        .status
        .success());
    // 窗格起的不是默认 shell（前台此刻是什么不看）⇒ 不动。
    sb.ok(&["new-session", "-d", "-s", "busy2-cmd", "sh"]);
    assert!(!reap("busy2-cmd"));
    assert!(sb
        .run(&["has-session", "-t", "=busy2-cmd:"])
        .status
        .success());
    // 名字只认精确那一个：`busy2-tw` 不存在 ⇒ 不碰 `busy2-two`。
    assert!(!reap("busy2-tw"));
    assert!(sb
        .run(&["has-session", "-t", "=busy2-two:"])
        .status
        .success());
}

/// ★ 开一个空 shell 的 tmux 会话：不在 ⇒ 建在那个目录里、记下谁建的，不键入任何东西；已在 ⇒ 什么都不做（不改它的目录）；
/// 名字过不了新建那一条 ⇒ 不建；建不出 ⇒ `create_failed` 带 tmux 原话。
#[test]
fn a_shell_session_is_made_bare_or_left_as_it_is() {
    let f = FakeTmux::new(|verb| said(verb != "has-session", ""));
    let made =
        open_shell_with("main", Some("/home/u/p"), Some("mobile"), &|a| f.call(a)).expect("该建成");
    assert!(made);
    assert_eq!(f.verbs(), ["new-session", "set-option @ccm_client"]);
    let first = f.calls.borrow()[0].clone();
    assert_eq!(
        first,
        ["new-session", "-d", "-s", "main", "-c", "/home/u/p"]
    );

    let f = FakeTmux::new(|verb| said(verb == "has-session", "duplicate session: main"));
    let made = open_shell_with("main", Some("/home/u/p"), Some("mobile"), &|a| f.call(a))
        .expect("已在是幂等成功");
    assert!(!made);
    assert_eq!(f.verbs(), ["new-session", "has-session"]);

    let f = FakeTmux::new(|_| said(false, "can't create session"));
    let e = open_shell_with("main", None, None, &|a| f.call(a)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("create_failed"));
    assert_eq!(e.raw.as_deref(), Some("can't create session"));

    let f = FakeTmux::new(|_| said(false, ""));
    let e = open_shell_with("-bad", None, None, &|a| f.call(a)).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    assert!(!f.verbs().contains(&"new-session".to_string()));
}

/// ★ 容器路打印＝真跑：记录替身跑 [`run_with`]（建会话那一臂，入参就是 ccm 真跑那一份 `ccm::launch_args`），
/// 每一发 tmux 的 argv 照打印那一行的拼法（`tmux -u` ＋ 要引号的词才加）都出现在 `ccm --ccm-print`（`plan::render`）的输出里、先后一样。
#[test]
fn the_container_print_spells_out_the_real_run_step_by_step() {
    use crate::control::sessions::launch::ccm::plan;
    let word = crate::platform::shell::dialect::posix_word;
    for (name, cwd, size, payload) in [
        (
            "cc-p1",
            "/tmp",
            None,
            "'/usr/local/bin/ccm' '--resume' 'p1' '--' '--cwd' '/tmp'",
        ),
        (
            "n w",
            "/p q",
            Some(("220", "50")),
            "'/usr/local/bin/ccm' '--' '--say' 'a\nb'",
        ),
    ] {
        let c = plan::Container {
            host: plan::TerminalHost::Tmux,
            host_run: Vec::new(),
            name: name.into(),
            cwd: cwd.into(),
            agent: "claude".into(),
            size: size.map(|(w, h): (&str, &str)| (w.to_string(), h.to_string())),
            detach: true,
            payload: payload.into(),
            self_check: "'/usr/local/bin/ccm' '--ccm-print'".into(),
            inner_head: vec!["/usr/local/bin/ccm".into()],
            self_check_argv: Vec::new(),
            unset: Vec::new(),
        };
        let out = plan::render(&plan::Plan::Container(c.clone()));
        let req = super::parse_request(crate::control::sessions::launch::ccm::launch_args(&c))
            .expect("该过得了门");
        let log = std::cell::RefCell::new(Vec::<String>::new());
        run_with(
            &req,
            &|a| {
                log.borrow_mut().push(format!(
                    "tmux -u {}",
                    a.iter().map(|w| word(w)).collect::<Vec<_>>().join(" ")
                ));
                said(true, "")
            },
            &|| {},
        )
        .expect("该建成");
        let log = log.into_inner();
        assert!(log.len() >= 4, "{log:?}");
        let mut at = 0;
        for line in &log {
            // 粘贴缓冲名打印那一形另起（`ccm-input-print-N`）：比的时候抹掉编号那一截。
            let norm = |s: &str| {
                let mut s = s.to_string();
                while let Some(i) = s.find("ccm-input-") {
                    let end = s[i..].find(' ').map_or(s.len(), |k| i + k);
                    s.replace_range(i..end, "BUF");
                }
                s
            };
            let (line, out) = (norm(line), norm(&out));
            let k = out[at..].find(line.as_str()).unwrap_or_else(|| {
                panic!("真跑的这一发不在打印里（或先后不对）：\n{line}\n打印：{out}")
            });
            at += k + line.len();
        }
    }
}

// ── 送字那一串（括号粘贴 · 隔一下再回车）────────────────────────────

/// 替身 tmux 收到的每一发（整串 argv），回「做成了」。
fn recorded(run: impl FnOnce(&dyn Fn(&[&str]) -> Result<Ran, Said>)) -> Vec<Vec<String>> {
    let log = std::cell::RefCell::new(Vec::<Vec<String>>::new());
    let tmux = |a: &[&str]| {
        log.borrow_mut()
            .push(a.iter().map(|s| s.to_string()).collect());
        said(true, "")
    };
    run(&tmux);
    log.into_inner()
}

/// ★ 落到窗格上的每一发（`send-keys` · `paste-buffer`）都在同一串里先退窗格模式（`copy-mode -q -t <目标> ;` 打头）：
/// 窗格翻着屏（copy-mode）或被一条钩子切进 view-mode 时，送的字归那个模式的键表，tmux 照样退 0。
/// 送字三形（单行 · 多行 · 带图）· 送键 · 起会话送启动命令都一样；载荷当字面字送（`-l`），`C-c` 不被当键名。
#[test]
fn every_send_to_the_pane_leaves_pane_mode_first() {
    let leave = |t: &str| -> Vec<String> {
        ["copy-mode", "-q", "-t", t, ";"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    };
    let to_pane = |c: &Vec<String>| c.iter().any(|w| w == "send-keys" || w == "paste-buffer");
    let line = recorded(|t| {
        type_into("%1", &[], "C-c", true, t, &|| {}).expect("送成");
    });
    assert_eq!(
        line[0],
        [
            &leave("%1")[..],
            &["send-keys", "-t", "%1", "-l", "--", "C-c"].map(String::from)[..]
        ]
        .concat(),
        "单行那一形的第一发就是先退模式、再按字面送"
    );
    let req = create_req();
    let fresh = exact_target(&req.name);
    for (what, target, calls) in [
        ("单行", "%1", line),
        (
            "多行带图",
            "%1",
            recorded(|t| {
                type_into("%1", &["/w/x.png".to_string()], "a\nb", true, t, &|| {}).expect("送成");
            }),
        ),
        (
            "送键",
            "%1",
            recorded(|t| {
                press_into("%1", "Escape", t).expect("送成");
            }),
        ),
        (
            "起会话送启动命令",
            fresh.as_str(),
            recorded(|t| {
                run_with(&req, t, &|| {}).expect("该建成");
            }),
        ),
    ] {
        let sends: Vec<_> = calls.iter().filter(|c| to_pane(c)).collect();
        assert!(!sends.is_empty(), "{what}：一发都没落到窗格上：{calls:?}");
        for c in sends {
            assert_eq!(
                c[..5],
                leave(target)[..],
                "{what}：这一发没先退窗格模式：{c:?}"
            );
        }
    }
}

/// 一次送字里 tmux 收到的每一发（`settle` 记成 `"settle"`），只留动词与它送的那一段（先退模式那一截不看）。
fn typed_into(pastes: &[&str], text: &str, enter: bool) -> Vec<String> {
    let log = std::cell::RefCell::new(Vec::<String>::new());
    let tmux = |a: &[&str]| {
        let a = last_cmd(a);
        let shown = match a.first().copied() {
            Some("set-buffer") => format!("set-buffer {}", a.last().copied().unwrap_or("")),
            Some("send-keys") => format!("send-keys {}", a.last().copied().unwrap_or("")),
            Some(v) => v.to_string(),
            None => String::new(),
        };
        log.borrow_mut().push(shown);
        Ok(Ran {
            ok: true,
            stderr: String::new(),
            cut: false,
        })
    };
    let settle = || log.borrow_mut().push("settle".to_string());
    let pastes: Vec<String> = pastes.iter().map(|p| p.to_string()).collect();
    type_into("%1", &pastes, text, enter, &tmux, &settle).expect("送成");
    log.into_inner()
}

/// ★ 带图那一句：每张图单独一次括号粘贴（只有路径）、各隔一下；再粘正文；隔一下才交回车（粘贴后立刻回车会被当成粘贴里的换行吞掉）。
#[test]
fn each_image_is_its_own_paste_and_enter_waits_after_the_last_paste() {
    let got = typed_into(
        &[
            "/w/.ccm-attach/1023-1529-a3f2/a.png",
            "/w/.ccm-attach/1023-1529-a3f3/b.png",
        ],
        "截图在这\n@.ccm-attach/1023-1529-7c01/login.css",
        true,
    );
    assert_eq!(
        got,
        [
            "set-buffer /w/.ccm-attach/1023-1529-a3f2/a.png",
            "paste-buffer",
            "settle",
            "set-buffer /w/.ccm-attach/1023-1529-a3f3/b.png",
            "paste-buffer",
            "settle",
            "set-buffer 截图在这\n@.ccm-attach/1023-1529-7c01/login.css",
            "paste-buffer",
            "settle",
            "send-keys Enter",
        ]
    );
}

/// 补回车之前一律隔一下：多行正文按粘贴送 ⇒ 隔一下才回车；单行照 `send-keys -l` 也隔一下（有的 agent 把紧跟字面字的回车当成粘贴里的换行吞掉，
/// 要等下一句的回车才把两句粘成一条发出去）；只有图没有字 ⇒ 粘完图隔一下就回车；不补回车 ⇒ 不等。
#[test]
fn enter_always_waits_after_the_text() {
    assert_eq!(
        typed_into(&[], "a\nb", true),
        [
            "set-buffer a\nb",
            "paste-buffer",
            "settle",
            "send-keys Enter"
        ]
    );
    assert_eq!(
        typed_into(&[], "接着改", true),
        ["send-keys 接着改", "settle", "send-keys Enter"]
    );
    assert_eq!(
        typed_into(&["/w/x.png"], "", true),
        [
            "set-buffer /w/x.png",
            "paste-buffer",
            "settle",
            "send-keys Enter"
        ]
    );
    assert_eq!(
        typed_into(&[], "a\nb", false),
        ["set-buffer a\nb", "paste-buffer"]
    );
}

/// 启动请求一个字段的上限与 monitor 本机那条送法的命令串上限「同量级」（头注那句话）：两侧刻意不同值（8 KiB · 4 KiB），
/// 这里把「同量级」写成相差不超过 4 倍 —— 那是个约定，不是实测阈值。monitor 那一处不在后端够得着的包里，读它的源码比。
#[test]
fn the_field_cap_stays_in_the_same_range_as_the_monitor_command_cap() {
    let shell = guard_core::production_code(include_str!(
        "../../../../../src/frontend/shell/src/platform/terminal.rs"
    ));
    let at = shell
        .find("const MAX_REMOTE_CMD: cap_core::Cap = cap_core::Cap {")
        .expect("monitor 那一侧的命令串上限认不出了（改了写法就把这里一起改）");
    let monitor: u64 = shell[at..]
        .lines()
        .find_map(|l| l.trim().strip_prefix("bytes: "))
        .and_then(|v| v.trim_end_matches(',').parse().ok())
        .expect("monitor 那个上限里没有一个整数的 `bytes:`");
    let backend = MAX_FIELD_BYTES.bytes;
    let (hi, lo) = (backend.max(monitor), backend.min(monitor));
    assert!(
        lo > 0 && hi <= lo * 4,
        "「一条人能读的启动命令」两侧差得太远（后端 {backend} / monitor {monitor}）"
    );
}

// ═══ 送字断在半路：落到窗格上的那几发发过了 ⇒ 不说成一个键都没按 ═══════════════════

/// 起不来那一形的命令级错（`no_tmux`）。
fn no_tmux_said() -> Said {
    cmd_said(
        crate::platform::child::ChildFail::NotFound(std::io::Error::from(
            std::io::ErrorKind::NotFound,
        ))
        .into_cmd_said("no_tmux", |w| w.to_string()),
    )
}

/// 过了期限那一形的命令级错（`child_timed_out`）。
fn timed_out_said() -> Said {
    cmd_said(
        crate::platform::child::ChildFail::TimedOut {
            program: "tmux".into(),
            after: crate::platform::child::Deadline::secs(5),
        }
        .into_cmd_said("no_tmux", |w| w.to_string()),
    )
}

/// 送一句（`pastes` ＋ `text` ＋ 回车）时第 `bad` 发 tmux（从 1 数）回 `fail()`、别的都退 0 ⇒ 那一串的结局与真发出去的那几发的动词。
fn typed_cut_at(
    bad: usize,
    fail: fn() -> Said,
    pastes: &[&str],
    text: &str,
) -> (Result<Ran, Said>, Vec<String>) {
    let log = std::cell::RefCell::new(Vec::<String>::new());
    let tmux = |a: &[&str]| {
        let verb = last_cmd(a).first().copied().unwrap_or("").to_string();
        log.borrow_mut().push(verb);
        if log.borrow().len() == bad {
            Err(fail())
        } else {
            said(true, "")
        }
    };
    let pastes: Vec<String> = pastes.iter().map(|p| p.to_string()).collect();
    let r = type_into("%1", &pastes, text, true, &tmux, &|| {});
    (r, log.into_inner())
}

/// ★ 第一发已落到窗格上（正文送进了输入框），第二发（回车）起不来 ⇒ 交「断在半路」（`ok: false · cut: true`），不交命令级错、
/// 不再发后面的：送字那一侧照没确认再探，投递照不知道送没送到标已送进、不整句重送。
#[test]
fn a_send_cut_after_the_first_keys_landed_is_not_reported_as_nothing_sent() {
    let (r, calls) = typed_cut_at(2, no_tmux_said, &[], "hi");
    assert_eq!(calls, ["send-keys", "send-keys"], "回车那一发断了就停");
    let ran = r.expect("落过窗格之后断的不交命令级错");
    assert!(!ran.ok && ran.cut, "{ran:?}");
    // 带图：图已粘进去（第二发 `paste-buffer`），正文那一份 `set-buffer`（第三发）起不来 ⇒ 也是断在半路。
    let (r, calls) = typed_cut_at(3, no_tmux_said, &["/w/a.png"], "hi");
    assert_eq!(calls, ["set-buffer", "paste-buffer", "set-buffer"]);
    let ran = r.expect("图已落进输入框");
    assert!(!ran.ok && ran.cut, "{ran:?}");
}

/// ★ 一发都还没落到窗格上就断了（头一张图的 `set-buffer` 起不来）⇒ 一个键都没按，原样交命令级错（投递照排着、下次再送）。
#[test]
fn a_send_cut_before_anything_reached_the_pane_is_the_plain_error() {
    let (r, calls) = typed_cut_at(1, no_tmux_said, &["/w/a.png"], "hi");
    assert_eq!(calls, ["set-buffer"]);
    assert_eq!(r.unwrap_err().code.as_deref(), Some("no_tmux"));
}

/// ★ 头一发就是落窗格的那一发、它过了期限 ⇒ 那一发 tmux 可能已经做了：断在半路，不是一个键都没按。
#[test]
fn the_first_pane_send_timing_out_is_a_cut_send() {
    let (r, calls) = typed_cut_at(1, timed_out_said, &[], "hi");
    assert_eq!(calls, ["send-keys"]);
    let ran = r.expect("落窗格那一发超期不交命令级错");
    assert!(!ran.ok && ran.cut, "{ran:?}");
}

/// ★ 起会话送启动命令那一串断在半路 ⇒ `typed_unconfirmed`、送达未知（`Delivery::Unknown`，`beLaunch.type.timedOut`）；
/// 退非零（tmux 明说没送进）仍是明确没送进那一种（`busy2_a_start_command_that_did_not_get_through_says_which_kind`）。
#[test]
fn a_start_command_cut_halfway_is_delivery_unknown() {
    let req = create_req();
    let sends = std::rc::Rc::new(std::cell::Cell::new(0));
    let n = sends.clone();
    let f = FakeTmux::new(move |verb| match verb {
        "send-keys" => {
            n.set(n.get() + 1);
            if n.get() == 2 {
                Err(no_tmux_said())
            } else {
                said(true, "")
            }
        }
        _ => said(true, ""),
    });
    let e = run_with(&req, &|a| f.call(a), &|| {}).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("typed_unconfirmed"), "{}", e.said);
    assert_eq!(
        e.untyped,
        Some((Delivery::Unknown, Some(JustMade(exact_target(&req.name)))))
    );
    assert_eq!(
        e.said,
        copy_text("beLaunch.type.timedOut", &[("name", req.name.as_str())])
    );
    assert_eq!(sends.get(), 2, "回车那一发断了就停");
}

/// ★ 头一发就是落窗格的那一发、它起不来（tmux 没起来、一个键都没按）⇒ 原样交命令级错，不算断在半路。
#[test]
fn the_first_pane_send_failing_to_start_is_the_plain_error() {
    let (r, calls) = typed_cut_at(1, no_tmux_said, &[], "hi");
    assert_eq!(calls, ["send-keys"]);
    assert_eq!(r.unwrap_err().code.as_deref(), Some("no_tmux"));
}

/// ★ 送载荷那一串里落窗格之前的那一发（`set-buffer`）超期 ⇒ 一个键都没按：原样交它的命令级错，不说送达未知。
#[test]
fn a_payload_whose_buffer_timed_out_before_the_pane_is_not_delivery_unknown() {
    let steps = input_steps("%1", &["/w/a.png".to_string()], "hi", true, &mut || {
        "b".to_string()
    });
    let tmux = |_: &[&str]| -> Result<Ran, Said> { Err(timed_out_said()) };
    let e = type_payload(None, "cc-w5vis", &steps, &tmux, &|| {}).unwrap_err();
    assert_eq!(e.untyped, None, "{e:?}");
    assert_eq!(
        e.fail.code.as_deref(),
        Some(crate::platform::child::TIMED_OUT)
    );
}
