//! 后端靠事件醒、不靠定时器（判活由内核事件驱动：pidfile inotify ＋ pidfd · socket 目录 inotify · tmux hook → SIGUSR1）；
//! 到点自己醒的逐处登记在下面（[`self_wake`] 钉住登记的还在；新添一处它认不出，要添的人自己来登记）。两面：
//! 代码那一面里**编译器看不见的那几格**，与措辞那一面 —— 散文不许许诺一条定时 / 轮询兜底。
//!
//! # 代码那一面
//!
//! 「会让线程 / 任务自己醒来的构件」（sleep · 带期限的等待 · interval · 掐表 · 造 `Duration`）由 clippy 挡：
//! `src/backend/clippy.toml` 的 `disallowed-methods`，后端与拨号核心两个包的 `[lints.clippy]` 都定成 deny；
//! 每用一处在那一处 `#[expect(clippy::disallowed_methods, reason = "…")]` 写清为什么要它（不是定时器 · 或那一刻没有事件来）。
//! 期限 · 有界等待 · 掐表 · 一次性子命令的等待 · 常驻队列线程都走那些就地放行，不逐处登记；逐处登记的只有到点自己醒的那几处。
//!
//! 到点自己醒（那一刻没有事件来，不到点醒就卡住）的几处，各在那一处就地放行、理由说清，[`self_wake`] 逐处钉住：
//! - 闲多久退：`stream/entry.rs::serve_listening`（没有哪个事件能报「太久没人连」）。
//! - 子运行久未动静判状态不明：`observe/runs.rs::next_event`。
//! - 额度到重置时刻重读：`accounts/quota/reread.rs::sleep_until`。
//! - 会话输入队到点再看：`faces/sessions/record/session_queue_deliver.rs::sleep_until`。
//! - 翻译攒批静了就发：`faces/translate/ask_face.rs`。
//! - 不在常驻后端进程里的两处：瘦客户端 `ccm --attach` 状态行的整分拍 `host/managed/attach.rs` · 托管进程合帧的窗口 `host/managed/run.rs`。
//!
//! 为闲多久退放行的恰好两处 —— `serve_listening` 那一处（取此刻与睡到点）· `control/sessions/launch/exit_policy.rs` 里阈值折成时长的那个小函数；
//! [`resident_wake`] 钉这两处。
//! 一次性子命令（`--resident-stop` 等）有界、跑完就退，不归这一条管，在调用处就地放行。
//! 在管的会话数照事件推、不现扫（`observe::watcher::sessions_here`，判据住 `observe/watcher_tests.rs`）。
//!
//! clippy 看不见、留在这里的：
//! - [`f09_external_beat`]：产出一段自带循环的 shell 串交给别人跑，节拍由外部进程给 —— 那是字符串内容，不是调用。
//! - [`windows_arm`]：只在 Windows 上编的那一臂（门禁里 Windows 只做 `cargo check`，clippy 只在 Linux 上跑）。
//!
//! 买不到：特性 `shots` 下才编的那一段（截图台架的拨钟）clippy 默认不看；依赖 crate 里的线程（如某个依赖带超时的内部等待）。
//! 什么时候删：Windows 那一臂进了 clippy 的射程 ⇒ 删 [`windows_arm`]；后端不再产出交给 shell 的串 ⇒ 删 [`f09_external_beat`]。
//! Windows 那一臂唯一带期限的等待住 `platform/win_proc.rs`。
//!
//! # 措辞那一面
//!
//! - [`stale_fallback_prose`]：后端生产段里（会到日志 / 用户眼前的串）承诺「退回定时探测」「由 ticker 兜」这一族退路的话只许变少。
//!   没有定时探测，那条退路就不存在；「不可用但有兜底」与「不可用而且没兜底」是两件事，写着前者的那句话会骗下一个读者。
//!   今天还剩的一处登在只许变短的存量清单上：`observe/watcher.rs` 一句 warn；
//!   清单的处数之和记在 `STALE_FALLBACK_CAP`，那个上限登在 guard-core 的 `exit_debt_base_tests::CEILINGS`，对着与 main 的分叉点只许变小。

#[cfg(test)]
mod f09_external_beat {
    //! **「周期跑一次外部命令」也算自己醒过来。**
    //!
    //! 只钉「构件的源码形态」的护栏钉不住它：不用 `sleep`/`interval`，而是**产出一段带循环的
    //! shell 串**交给别人执行，靠外部进程提供节拍 —— 后端侧的护栏一个字都看不见。
    //!
    //! 针（逐字）：`sh -c` · `run-shell` · `format!`
    //!
    //! # 今天它是零命中守卫：后端产出的 shell 串里**一处自带节拍的都没有**
    //!
    //! 它曾逮到过一处 —— 容器路收尾那段「等 agent 的信任框、替用户按 Enter」的六轮 `sleep 0.5`
    //! （当时登记为例外）。那一处已删：信任由用户在会话里自己答，替它按中的是缺省那一项「不信任、退出」。
    //! 零命中不靠真树上碰巧有病灶来证明针没瞎：正控是 [`the_matching_unit_is_an_expression_not_a_line`]
    //! 的合成夹具（续行里的循环串收得进、也认得出是节拍）与 [`the_shell_string_scan_finds_candidates`] 的地板。
    //!
    //! # 为什么不放宽成「任何字符串字面量」：两把尺子现打（09-13，量于本 crate `src/` 生产段）
    //!
    //! | 改法 | 人群 | 判红 | 其中假红 |
    //! |---|---|---|---|
    //! | 上一版（按行收人） | 176 行 | 0 | — |
    //! | 放宽成「任何字符串字面量」 | 1704 个串 | 5 | **4**（`watch failed for …` ×2 · `watch_pid_until_exit` ×1 · 一处剥法漏出来的测试尾巴 ×1）|
    //! | 改后（针不动，匹配单位改成表达式） | 224 条表达式 / 210 个串 | **1** | **0** |
    //!
    //! ⚠ 上表三行是**同一趟**用一份 Python 复刻的剥法量的；本模块自己那两条地板是 Rust 侧现算的。
    //! 两把尺子的剥法不是同一份实现 ⇒ **个位数的出入是预期的**，如实登记。
    //!
    //! 放宽成「任何字符串字面量」买到的是 1 真 4 假 ⇒ **净变宽，人会绕开它**
    //! （纪律 ⑯：放宽越界闸之前先问它买得到什么）。改匹配单位买到的是 1 真 0 假 —— 选后者。

    /// 循环关键字：shell 里提供节拍的三种写法。
    fn loop_words() -> Vec<String> {
        // 运行时拼，免得命中本模块自己的说明文字。
        [("whi", "le"), ("unti", "l"), ("fo", "r ")]
            .iter()
            .map(|(a, b)| format!("{a}{b}"))
            .collect()
    }

    /// 三根针 —— 「这一段串是产出给别人执行的」的判别式。
    ///
    /// 🔴 它与头注里那一行 `针（逐字）：…` **两向对拍**
    /// （[`the_head_note_lists_exactly_the_needles_in_use`]）：改一边不改另一边当场红。
    const NEEDLES: &[&str] = &["sh -c", "run-shell", "format!"];

    // ══════════════════════════ 匹配单位 ══════════════════════════

    /// `b[i]` 是双引号：跳过整个字符串字面量，返回收尾引号**之后**的位置。
    fn skip_string(b: &[u8], i: usize) -> usize {
        let mut j = i + 1;
        while j < b.len() {
            match b[j] {
                b'\\' => j += 2,
                b'"' => return j + 1,
                _ => j += 1,
            }
        }
        b.len()
    }

    /// `b[i] == b'\''`：**字符字面量**跳过整条，**生命周期**只跳这一个引号。
    ///
    /// 🔴 这一格不是洁癖：本 crate 生产段里现打有 **9 处**把双引号写成字符字面量的地方
    /// （`relay/tee.rs` 的转义器 · `observe/accounts_query.rs` 的 shell 元字符表 …）。
    /// 只认 `"` 的扫描器走到那儿**当场失步**，从此把代码读成串、把串读成代码。
    /// 而 `&'static str` 那一族又不能按字面量跳 ⇒ 两者必须分得开：
    /// 按**首字节算出那个字符占几个字节**，收尾引号正好落在它后面才算字面量。
    fn skip_quote(b: &[u8], i: usize) -> usize {
        if b.get(i + 1) == Some(&b'\\') {
            let mut j = i + 2;
            while j < b.len() && b[j] != b'\'' {
                j += 1;
            }
            return (j + 1).min(b.len());
        }
        let Some(&c) = b.get(i + 1) else {
            return i + 1;
        };
        let w = if c < 0x80 {
            1
        } else if c >> 5 == 0b110 {
            2
        } else if c >> 4 == 0b1110 {
            3
        } else {
            4
        };
        if b.get(i + 1 + w) == Some(&b'\'') {
            i + w + 2
        } else {
            i + 1
        }
    }

    /// 从 `from`（带针那一行的行首）起，这条**表达式**收尾在哪个字节。
    ///
    /// 收尾 = 第一次开过的那一层括号配平回来；整行一层都没开过就走到行尾。
    /// 🔴 匹配单位是**表达式**，不是**行**（按行收不进续行里的串）。
    fn expr_end(b: &[u8], from: usize) -> usize {
        let mut i = from;
        let mut depth = 0i32;
        let mut opened = false;
        while i < b.len() {
            match b[i] {
                b'"' => {
                    i = skip_string(b, i);
                    continue;
                }
                b'\'' => {
                    i = skip_quote(b, i);
                    continue;
                }
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    opened = true;
                }
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if opened && depth <= 0 {
                        return i + 1;
                    }
                }
                b'\n' if !opened => return i,
                _ => {}
            }
            i += 1;
        }
        b.len()
    }

    /// 一段文本里每个字符串字面量**内容**的 `(起, 止)` 字节区间（不含两端引号）。
    ///
    /// ⚠ **原始字符串 fail-closed**：`r"…"` / `r#"…"#` 的定界规则与这里不同，
    /// 本 crate 生产段今天**零处**（现打 09-13）⇒ 不实现它，但撞见就 panic，
    /// 不静默地按普通串读下去。
    fn literal_spans(seg: &str) -> Vec<(usize, usize)> {
        let b = seg.as_bytes();
        let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut out = Vec::new();
        let mut i = 0usize;
        while i < b.len() {
            match b[i] {
                b'r' if i == 0 || !ident(b[i - 1]) => {
                    let mut j = i + 1;
                    while j < b.len() && b[j] == b'#' {
                        j += 1;
                    }
                    assert!(
                        b.get(j) != Some(&b'"'),
                        "生产段里出现了原始字符串 —— 本扫描器的定界规则认不了它\
                         。回来把定界补上，\
                         别让它按普通串读进去。实得：{:?}",
                        seg.get(i..(i + 40).min(seg.len())).unwrap_or("")
                    );
                    i += 1;
                }
                b'\'' => i = skip_quote(b, i),
                b'"' => {
                    let end = skip_string(b, i);
                    out.push((i + 1, end.saturating_sub(1)));
                    i = end;
                }
                _ => i += 1,
            }
        }
        out
    }

    /// 一段生产文本里的人群 —— [`shell_string_literals`] 的**纯函数那一半**。
    ///
    /// 抬出来是为了让 [`the_matching_unit_is_an_expression_not_a_line`] 能拿合成夹具
    /// 量**同一把尺子**：副本一分叉，红灯就开始骗人。
    fn shell_strings_in(prod: &str) -> Vec<(usize, usize)> {
        let b = prod.as_bytes();
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut line_start = 0usize;
        for line in prod.split('\n') {
            if NEEDLES.iter().any(|n| line.contains(n)) {
                let end = expr_end(b, line_start);
                for (a, z) in literal_spans(&prod[line_start..end]) {
                    spans.push((line_start + a, line_start + z));
                }
            }
            line_start += line.len() + 1;
        }
        spans.sort_unstable();
        spans.dedup();
        spans
    }

    /// 那一处所在的整行（在**生产文本**里，逐字 —— 它同时是住址与校验位）。
    ///
    /// ⚠ 刻意不报行号：生产文本是剥过测试段的，行号与文件对不上
    /// （指进本树的行号要么带校验位、要么不写）。
    fn line_at(prod: &str, at: usize) -> String {
        let s = prod[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let e = prod[at..].find('\n').map(|i| at + i).unwrap_or(prod.len());
        prod[s..e].trim().to_string()
    }

    /// 后端生产段里**产出给别人执行的 shell 串** —— 逐条 `(文件, 那一行逐字, 串的内容)`。
    fn shell_string_literals() -> Vec<(String, String, String)> {
        // 本文件住 `tests/backend/`、扫的是 `src/backend` ⇒ 自己逐字写着的那三根针不在人群里。
        let dir = guard_core::addr::backend_src_root();
        let mut out = Vec::new();
        for (p, src) in guard_core::scan_tree!(&dir, &["rs"]) {
            let rel = p
                .strip_prefix(&dir)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let prod = guard_core::production_code(&src);
            for (a, z) in shell_strings_in(&prod) {
                out.push((rel.clone(), line_at(&prod, a), prod[a..z].to_string()));
            }
        }
        out
    }

    /// ★ 抽取器自检：抽不到候选串时下面那几条会零命中地绿。
    ///
    /// 地板是**现打值留了余量**（09-13 沙箱实测：**212** 个串；份数那一格由 Python 复刻的剥法
    /// 量到 40，Rust 侧没单独打印 —— 第一条断言先红，第二条根本没跑到，如实登记）。
    /// 数掉下来 ⇒ 剥法或遍历坏了，**不是树变干净了**。
    #[test]
    fn the_shell_string_scan_finds_candidates() {
        let all = shell_string_literals();
        assert!(
            all.len() >= 120,
            "只抽到 {} 个可能的 shell 串 —— 抽取器坏了，下面那几条会空转变绿",
            all.len()
        );
        let mut files: Vec<&str> = all.iter().map(|(f, _, _)| f.as_str()).collect();
        files.sort_unstable();
        files.dedup();
        assert!(
            files.len() >= 25,
            "这些串只来自 {} 份文件 —— 遍历塌了",
            files.len()
        );
    }

    /// 这条 shell 串**自带节拍**吗（命令位上有循环关键字）—— 正题与合成夹具量同一把尺子。
    ///
    /// 只认命令位：句子里的 for / while（「no side name for {key}」）不是 shell 的循环。
    fn is_beat(s: &str) -> bool {
        loop_words().iter().any(|w| {
            let w = w.trim_end();
            s.match_indices(w)
                .any(|(at, _)| at_command_start(&s[..at]) && followed_by_space(&s[at + w.len()..]))
        })
    }

    /// 关键字后面紧跟空白（`for` 之后不是 `foreach`）。
    fn followed_by_space(after: &str) -> bool {
        after.starts_with([' ', '\t']) || after.starts_with("\\n") || after.starts_with('\n')
    }

    /// `before` 之后开始的是不是一条命令：串首，或前面（跳过空白）是分隔符、换行（真的或转义的），或 `do` · `then` · `else`。
    fn at_command_start(before: &str) -> bool {
        let t = before.trim_end_matches([' ', '\t']);
        // 引号与反引号打头的也是一条命令（`sh -c 'while …'` · `run-shell "for …"` · `` `while …` ``）。
        if t.is_empty()
            || t.ends_with([';', '&', '|', '(', '{', '!', '\n', '\'', '"', '`'])
            || t.ends_with("\\n")
        {
            return true;
        }
        let word: String = t
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let head = &t[..t.len() - word.len()];
        ["do", "then", "else"].contains(&word.as_str()) && at_command_start(head)
    }

    /// 一段生产文本里自带节拍的那几条 shell 串。
    fn beats_in(prod: &str) -> Vec<String> {
        shell_strings_in(prod)
            .into_iter()
            .map(|(a, z)| prod[a..z].to_string())
            .filter(|s| is_beat(s))
            .collect()
    }

    /// ★ 正题：后端产出的 shell 串里**没有一条自带节拍**（零命中；正控见下一条的合成夹具）。
    #[test]
    fn the_backend_produces_no_external_beat() {
        let beats: Vec<String> = shell_string_literals()
            .into_iter()
            .filter(|(_, _, s)| is_beat(s))
            .map(|(f, line, _)| format!("  {f}: {line}"))
            .collect();
        assert_eq!(
            beats,
            Vec::<String>::new(),
            "后端产出的 shell 串里出现了循环关键字 —— 那是「**周期跑一次外部命令**」形态：\n\
             不用 sleep/interval，而是让别人的 shell 提供节拍，于是本 crate 的零定时器护栏一个字都看不见。\n\
             先回答它的内核事件源是什么、为什么后端接不了。\n{}",
            beats.join("\n")
        );
    }

    /// ★★ 拿合成夹具证明**匹配单位真的是表达式** —— 不靠真树上碰巧有没有病灶。
    ///
    /// 四刀，两正两反（外加一刀：续行里带循环的串认得出是节拍）：
    /// ① 针与串同一行 ⇒ 收得进 · ② 针在上一行、串在**续行** ⇒ **也要收得进**
    /// （按行匹配在这里是 0）·
    /// ③ 一根针都没有的串 ⇒ 不收 · ④ 表达式收尾之后**下一条**语句里的串 ⇒ 不收（窗口不许越界）。
    #[test]
    fn the_matching_unit_is_an_expression_not_a_line() {
        let n = |src: &str| shell_strings_in(src).len();
        let same_line = format!("let a = {}(\"tmux {} x\");\n", "format!", "run-shell");
        assert_eq!(n(&same_line), 1, "针与串同一行都收不进 —— 抽取器坏了");

        let continued = format!(
            "let a = {}(\n    \" && (do sleep 1; done)\"\n);\n",
            "format!"
        );
        assert_eq!(
            n(&continued),
            1,
            "针在上一行、串在续行 ⇒ 收不进 —— 匹配单位又退回「行」了"
        );
        let beat = format!(
            "let a = {}(\n    \" && (for _i in 1 2; do sleep 1; done)\"\n);\n",
            "format!"
        );
        assert_eq!(
            beats_in(&beat).len(),
            1,
            "续行里带循环的串没被认成节拍 —— 正题那条会零命中地绿"
        );

        let innocent = "let a = String::from(\"just a plain string\");\n";
        assert_eq!(n(innocent), 0, "一根针都没有的串被收进来了 —— 人群净变宽");

        let after = format!(
            "let a = {}(\n    \"in\"\n);\nlet b = String::from(\"out\");\n",
            "format!"
        );
        assert_eq!(
            n(&after),
            1,
            "窗口越过了表达式收尾，把下一条语句里的串也收进来了"
        );
    }

    /// ★★ 循环关键字只在**命令位**上算：一句话里的 for 不是节拍。
    ///
    /// 命令位 = 串首，或前面（跳过空白）是 `;` `&` `|` `(` `{` `!`、换行或转义的 `\n`，或 `do` · `then` · `else`。
    #[test]
    fn a_loop_word_counts_only_where_a_command_starts() {
        for prose in [
            "no side name for {key}",
            "waiting while the lock is held",
            "held until it is let go",
        ] {
            assert!(!is_beat(prose), "句中的关键字被认成了节拍：{prose}");
        }
        for beat in [
            "x; for i in 1 2; do sleep 1; done",
            "while true; do sleep 1; done",
            "a && (for i in 1 2; do b; done)",
            "x\\n  until false; do y; done",
            "if a; then while true; do b; done; fi",
            "sh -c 'while true; do x; done'",
            "tmux run-shell \\\"for i in 1 2; do x; done\\\"",
            "sh -c \\\"until false; do x; done\\\"",
            "x=`while true; do y; done`",
        ] {
            assert!(is_beat(&beat), "命令位上的循环没认出来：{beat}");
        }
    }

    /// ★★ 词法自检：**字符字面量与生命周期分得开** —— 分不开就整段失步。
    #[test]
    fn the_lexer_tells_char_literals_from_lifetimes() {
        // `'"'` 那一形：只认 `"` 的扫描器在这里失步，把后面的代码读成字符串。
        let tricky = format!("let q = '\"'; let s = {}(\"a for b\");\n", "format!");
        let spans = shell_strings_in(&tricky);
        assert_eq!(
            spans.len(),
            1,
            "含 `'\"'` 的那一行把扫描器带失步了：{:?}",
            spans
                .iter()
                .map(|(a, z)| &tricky[*a..*z])
                .collect::<Vec<_>>()
        );
        assert_eq!(&tricky[spans[0].0..spans[0].1], "a for b");
        // 生命周期不许被当成字符字面量、把后面那截整段吃掉。
        let lt = format!("let x: &'a str = \"z\"; let s = {}(\"y\");\n", "format!");
        let got: Vec<&str> = shell_strings_in(&lt)
            .iter()
            .map(|(a, z)| &lt[*a..*z])
            .collect();
        assert_eq!(
            got,
            vec!["z", "y"],
            "生命周期 `'a` 被当成了字符字面量 —— 它后面那截被整段吃掉"
        );
    }

    /// ★★★ **头注那一行说的针，与 [`NEEDLES`] 逐条相等** —— 两个方向都断。
    ///
    /// 改人群不改头注 ⇒ 红；改头注不改人群 ⇒ 也红。
    /// 「没扫到」与「刻意不扫」之所以在盘上分得开，靠的就是这一格 ＋ 登记表那两个方向：
    /// 头注说得出它扫哪几根针，登记表说得出它**刻意放过**哪一处、依据是哪条定框。
    #[test]
    fn the_head_note_lists_exactly_the_needles_in_use() {
        let src = include_str!("no_timer_guard.rs");
        // 标记运行时拼 —— 免得本条自己这一行被当成头注那一行。
        let mark = format!("//! 针（逐{}）：", "字");
        let hits: Vec<&str> = src
            .lines()
            .filter(|l| l.trim_start().starts_with(mark.as_str()))
            .collect();
        assert_eq!(
            hits.len(),
            1,
            "头注里以 `{mark}` 打头的行有 {} 行（应恰好 1 行）—— \
             少了：读的人没有一句可引的话；多了：两句话可以互相矛盾",
            hits.len()
        );
        let tail = hits[0]
            .split_once('：')
            .expect("上一格已经保证它是那一行")
            .1;
        let mut listed: Vec<String> = tail
            .split('·')
            .map(|s| s.trim().trim_matches('`').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        listed.sort();
        let mut used: Vec<String> = NEEDLES.iter().map(|s| (*s).to_string()).collect();
        used.sort();
        assert_eq!(
            listed, used,
            "头注那一行列的针与 `NEEDLES` 对不上 —— 人群与它自陈的人群分叉了。\n\
             🔴 两个方向都要看：加了一根针而不写进头注 ⇒ 下一个人按头注把它读成「刻意不扫」；\n\
             头注多写一根而人群里没有 ⇒ 那是一句今天就假的话。"
        );
    }
}

#[cfg(test)]
mod resident_wake {
    //! 闲多久退那一个计时：为它放行零定时器的恰好两处（理由都说「太久没人连」），`serve_listening` 里不另有放行。

    const MARK: &str = "clippy::disallowed_methods";
    pub(super) const WHY: &str = "太久没人连";

    /// 一份生产段里每一处零定时器放行的理由（`#[expect(clippy::disallowed_methods, reason = "…")]` 那一截）。
    pub(super) fn reasons(prod: &str) -> Vec<String> {
        prod.match_indices(MARK)
            .map(|(i, _)| {
                let rest = &prod[i..];
                rest[..rest.find(")]").unwrap_or(rest.len())].to_string()
            })
            .collect()
    }

    /// `fn <name>(` 那个函数的体（配平花括号）。
    fn body_of<'a>(prod: &'a str, name: &str) -> &'a str {
        let at = prod
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("找不到 `fn {name}(` —— 锚点变了，先修锚点"));
        let open = at + prod[at..].find('{').expect("函数之后没有块");
        let mut depth = 0i32;
        for (i, b) in prod.as_bytes()[open..].iter().enumerate() {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &prod[open..open + i + 1];
                    }
                }
                _ => {}
            }
        }
        panic!("`{name}` 的块没配平")
    }

    #[test]
    fn the_idle_trigger_is_released_at_exactly_two_sites() {
        let root = guard_core::addr::backend_src_root();
        let mut hits = Vec::new();
        let mut files = 0usize;
        for (p, src) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
            files += 1;
            let rel = p
                .strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let prod = guard_core::strip_comment_lines(&guard_core::production_code(&src));
            for r in reasons(&prod) {
                if r.contains(WHY) {
                    hits.push(rel.clone());
                }
            }
        }
        assert!(files > 200, "只扫到 {files} 份 .rs —— 遍历坏了");
        hits.sort();
        assert_eq!(
            hits,
            vec![
                "control/sessions/launch/exit_policy.rs".to_string(),
                "stream/entry.rs".to_string(),
            ],
            "为闲多久退放行零定时器的只许 `serve_listening` 那一处与阈值折成时长那一处"
        );
    }

    #[test]
    fn serve_listening_releases_only_the_idle_clock() {
        let prod = guard_core::production_code(include_str!("../../src/backend/stream/entry.rs"));
        let body = body_of(&prod, "serve_listening");
        let rs = reasons(body);
        assert_eq!(
            rs.len(),
            1,
            "`serve_listening` 里放行零定时器的不是恰好一处：{rs:?}"
        );
        assert!(rs[0].contains(WHY), "那一处的理由没说「{WHY}」：{}", rs[0]);
        // 正控：同一份切法在一段合成的源码上数得出两处。
        let fake = format!("fn f() {{ #[expect({MARK}, reason = \"a\")] x(); #[expect({MARK}, reason = \"{WHY}\")] y(); }}");
        assert_eq!(reasons(body_of(&fake, "f")).len(), 2);
    }
}

#[cfg(test)]
mod self_wake {
    //! 到点自己醒（那一刻没有事件来）的几处逐处钉住：每一处在那份生产段里有一处零定时器放行、理由里带着登记的那一截；
    //! 头注那一段点名的文件与 [`SELF_WAKE`] 两向相等。认不出：新添一处、理由里不带登记的那几截的。

    /// `(相对 src/backend 的文件, 放行理由里的那一截, 哪一类)`。
    const SELF_WAKE: &[(&str, &str, &str)] = &[
        ("stream/entry.rs", super::resident_wake::WHY, "闲多久退"),
        ("observe/runs.rs", "要到点就判", "子运行久未动静判状态不明"),
        (
            "accounts/quota/reread.rs",
            "到点重读要在重置时刻那一下醒",
            "额度到重置时刻重读",
        ),
        (
            "faces/sessions/record/session_queue_deliver.rs",
            "到点就要再看",
            "会话输入队到点再看",
        ),
        (
            "faces/translate/ask_face.rs",
            "静了 300 毫秒就该发",
            "翻译攒批静了就发",
        ),
        (
            "host/managed/attach.rs",
            "按整分重画",
            "瘦客户端状态行的整分拍（不在常驻后端进程里）",
        ),
        (
            "host/managed/run.rs",
            "托管终端合帧",
            "托管终端合帧的窗口（不在常驻后端进程里）",
        ),
    ];

    /// 登记的那几处里，生产段已经没有那一处放行（或理由不再带那一截）的。
    fn missing(sites: &[(&str, &str, &str)], prod_of: impl Fn(&str) -> String) -> Vec<String> {
        sites
            .iter()
            .filter(|(file, cut, _)| {
                !super::resident_wake::reasons(&prod_of(file))
                    .iter()
                    .any(|r| r.contains(cut))
            })
            .map(|(file, cut, kind)| format!("{file}（{kind}）：没有理由带「{cut}」的零定时器放行"))
            .collect()
    }

    #[test]
    fn every_registered_self_wake_is_still_released_there() {
        let root = guard_core::addr::backend_src_root();
        let bad = missing(SELF_WAKE, |file| {
            let src = std::fs::read_to_string(root.join(file))
                .unwrap_or_else(|e| panic!("`{file}` 读不动：{e} —— 它搬家了，`SELF_WAKE` 跟着改"));
            guard_core::strip_comment_lines(&guard_core::production_code(&src))
        });
        assert_eq!(bad, Vec::<String>::new(), "到点自己醒的登记与生产段对不上");
    }

    /// 正控：同一份判法在合成的源码上认得出「没了」与「理由改了」。
    #[test]
    fn the_check_sees_a_site_gone_or_reworded() {
        let sites = &[
            ("a.rs", "到点", "甲"),
            ("b.rs", "到点", "乙"),
            ("c.rs", "到点", "丙"),
        ];
        let bad = missing(sites, |file| match file {
            "a.rs" => "#[expect(clippy::disallowed_methods, reason = \"到点再看\")]\nfn f() {}"
                .to_string(),
            "b.rs" => "#[expect(clippy::disallowed_methods, reason = \"有界等待\")]\nfn f() {}"
                .to_string(),
            _ => "fn f() {}".to_string(),
        });
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert!(
            bad[0].starts_with("b.rs") && bad[1].starts_with("c.rs"),
            "{bad:?}"
        );
    }

    /// 头注里「到点自己醒」那一段（从打头那一行到下一个空的 `//!` 行）点名的 `.rs` 文件。
    fn head_listed(src: &str) -> Vec<String> {
        // 标记运行时拼 —— 免得本条自己这一行被当成头注那一行。
        let mark = format!("//! 到点自己{}（", "醒");
        let mut lines = src.lines().skip_while(|l| !l.starts_with(mark.as_str()));
        let mut out = Vec::new();
        if let Some(first) = lines.next() {
            for l in std::iter::once(first).chain(lines.take_while(|l| l.trim() != "//!")) {
                for (i, tok) in l.split('`').enumerate() {
                    let path = tok.split("::").next().unwrap_or(tok);
                    if i % 2 == 1 && path.ends_with(".rs") {
                        out.push(path.to_string());
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    #[test]
    fn the_head_note_names_exactly_the_registered_sites() {
        let listed = head_listed(include_str!("no_timer_guard.rs"));
        let mut want: Vec<String> = SELF_WAKE.iter().map(|(f, _, _)| (*f).to_string()).collect();
        want.sort();
        assert_eq!(
            listed, want,
            "头注「到点自己醒」那一段点名的文件与 `SELF_WAKE` 对不上：读头注的人会照它认哪几处会自己醒"
        );
        // 正控：合成的头注读得出那几份（`文件::函数` 只取文件）、读到空行就停。
        // `::` 运行时拼 —— 合成的地址不是真地址，免得仓里的地址判据把它当成点名。
        let fake = format!(
            "//! 到点自己醒（x）：\n//! - `a/b.rs{}f` · `c.rs`\n//!\n//! `d.rs`\n",
            "::"
        );
        assert_eq!(
            head_listed(&fake),
            vec!["a/b.rs".to_string(), "c.rs".to_string()]
        );
    }
}

#[cfg(test)]
mod windows_arm {
    //! Windows 那一臂里带期限的内核等待只有一处：`platform/win_proc.rs::wait_within`（一次性子命令 `--resident-stop` 等进程退出的宽限）。

    /// Win32 里会带着期限醒过来的几个等待（字面名；生产段里调一次、期限不是无限就算）。
    const WAITS: &[&str] = &[
        "WaitForSingleObject",
        "WaitForMultipleObjects",
        "SleepEx",
        "SetWaitableTimer",
        "CreateTimerQueueTimer",
        "MsgWaitForMultipleObjects",
    ];
    const HOME: &str = "platform/win_proc.rs";

    #[test]
    fn the_only_timed_windows_wait_is_the_one_shot_stop_grace() {
        let root = guard_core::addr::backend_src_root();
        let mut hits = Vec::new();
        let mut files = 0usize;
        for (p, src) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
            files += 1;
            let rel = p
                .strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let prod = guard_core::strip_comment_lines(&guard_core::production_code(&src));
            for l in prod.lines() {
                // 声明那一行（`fn WaitForSingleObject(…)`）与无期限的等（`INFINITE` / `WAIT_FOREVER`）不算。
                if l.contains("fn ") || l.contains("INFINITE") || l.contains("WAIT_FOREVER") {
                    continue;
                }
                for w in WAITS {
                    if guard_core::contains_word(l, w) && l.contains(&format!("{w}(")) {
                        hits.push(format!("{rel}: {w}"));
                    }
                }
            }
        }
        assert!(files > 200, "只扫到 {files} 份 .rs —— 遍历坏了");
        assert_eq!(
            hits,
            vec![format!("{HOME}: WaitForSingleObject")],
            "Windows 那一臂里带期限的内核等待只许是 `{HOME}` 那一处（一次性子命令的宽限），不许有别的"
        );
    }
}

#[cfg(test)]
mod stale_fallback_prose {
    //! **措辞那一面：后端生产段里承诺「周期性退路」的话只许变少。**
    //!
    //! 一句「⇒ tmux hook 通路不可用，退回定时探测」的 warn，而后端没有定时探测（本文件代码那一面钉着：到点自己醒的只有登记的那几处，没有一处是探 tmux），**那条退路不存在**。
    //! 删掉一个构件，替它说话的散文散在别处没人回去改，就继续以权威口吻骗下一个读者。
    //!
    //! # 人群：生产段
    //!
    //! 扫的是会到日志 / 用户眼前的那些话（`guard_core::production_code`：字符串留下，`//` 注释与测试段剥掉）。
    //! **注释里的同一句谎不管**（08-27 现打：派生集 × 后端含注释命中 6 处，生产段 2 处、注释 4 处）。不扩到注释的理由：
    //! ① 有自解释注释逐字引用被禁短语（记的是「这句话当时逐字是…」），连注释扫就得给它开口子；
    //! ② 有历史叙述（「P5 之前 ticker 还在」），而「带没带历史限定词」是自然语言判断，把限定词表调到全绿就是曲线拟合。
    //! 本模块不在自己的语料里靠的是**住址**：它住 `tests/backend/`，扫的是 `src/backend`。
    //!
    //! # 射程
    //!
    //! - 管**措辞面**：派生集 [`stale_fallback_phrases`]（退向哪 × 靠什么节拍 × 干什么）连同连接词（`回落到` / `回落成` …）。
    //!   手写几条字面量的话，把那句 warn 改两个字（「退回**定时**探测」→「退回**周期**探测」）一条都不红 ——
    //!   字面量钉住的是那几个字符串，不是「承诺一条不存在的周期性退路」这条性质。
    //!   不带连接词的三段式（264 条）被「回落**到**心跳刷新」整句绕过；加上连接词（984 条）同一句就红。
    //!   换一句完全不同措辞的话它仍然看不见 ⇒ 比没有强，别读成证明。
    //! - 「周期性**推送**」那一族（「…周期性推给 monitor」）讲的不是退路，三段式够不着它。
    //!
    //! # 计数口径
    //!
    //! `n` 是**命中次数**逐条累加，不是句数：派生集里有互相包含的短语（`轮询兜` ⊂ `轮询兜住`），一句同时命中两条记 2。
    //! 这个方向偏紧（清单只许变短，多记只会更早红）。

    /// 「承诺一条周期性退路」的派生集（退向哪 × 靠什么 × 干什么的笛卡尔积，另加「兜」那一形）。
    fn stale_fallback_phrases() -> Vec<String> {
        let retreats: Vec<String> = ["退回", "回落", "退化", "回退"]
            .iter()
            .flat_map(|r| {
                ["", "到", "成", "为"]
                    .iter()
                    .map(move |j| format!("{r}{j}"))
            })
            .collect();
        let cadences = ["定时", "周期性", "周期", "轮询", "ticker", "心跳", "定期"];
        let means = ["探测", "轮询", "兜底", "兜住", "刷新", "扫描"];
        // 中英之间本仓惯例带一个空格（`ticker 兜`），带与不带都收。
        let join = |a: &str, b: &str| -> Vec<String> {
            let mut v = vec![format!("{a}{b}")];
            if a.ends_with(|c: char| c.is_ascii()) || b.starts_with(|c: char| c.is_ascii()) {
                v.push(format!("{a} {b}"));
            }
            v
        };
        let mut out: Vec<String> = Vec::new();
        for r in &retreats {
            for c in cadences {
                for mid in join(r, c) {
                    for m in means {
                        out.extend(join(&mid, m));
                    }
                }
            }
        }
        // 「兜」那一形没有「退回」前缀（`ticker 兜` / `轮询兜`）。
        for c in cadences {
            for m in ["兜", "兜底", "兜住"] {
                out.extend(join(c, m));
            }
        }
        out.sort();
        out.dedup();
        // 反向自检①：派生塌了（某张表被掏空）⇒ 本条静默变成「什么都不禁」，而它会照常绿。
        assert!(
            out.len() >= 700,
            "只派生出 {} 条说法 —— 四张表里有一张被掏了（08-27 实测 984 条）",
            out.len()
        );
        // 反向自检②：只加不减 —— 手写字面量那一版的三条今天必须仍在集里。
        for old in ["退回定时探测", "ticker 兜", "轮询兜"] {
            assert!(
                out.iter().any(|p| p == old),
                "派生集里没有 `{old}` —— 换派生法把旧人群丢掉了一格，那是放宽"
            );
        }
        out
    }

    /// **存量清单：只许变短。**`(相对 src/backend 的路径, 还剩几处, 是哪一句)`
    ///
    /// 这不是豁免清单：每一条都是今天仍在说谎的一句话。修掉一处就把数改小；改大 = 又新增了一句，那正是本条要拦的。
    const STALE_FALLBACK_BACKLOG: &[(&str, usize, &str)] = &[(
        "observe/watcher.rs",
        1,
        "warn 串「监视 tmux socket 目录失败 …（复活仍由 ticker 兜）」：承诺一条已经删掉的退路。",
    )];

    /// [`STALE_FALLBACK_BACKLOG`] 的处数之和：同一张清单的上限，登在 guard-core 的 `exit_debt_base_tests::CEILINGS`，比分叉点只许变小。
    const STALE_FALLBACK_CAP: usize = 1;

    /// 存量清单的处数之和与上限相等（上限对分叉点只许变小，在 guard-core 那一边判）。
    #[test]
    fn the_backlog_matches_its_cap() {
        let sum: usize = STALE_FALLBACK_BACKLOG.iter().map(|(_, n, _)| n).sum();
        assert_eq!(
            sum, STALE_FALLBACK_CAP,
            "`STALE_FALLBACK_BACKLOG` 共 {sum} 处、`STALE_FALLBACK_CAP` 记 {STALE_FALLBACK_CAP}：清单改短了就把上限一起改小（上限只许变小）"
        );
    }

    /// 全后端生产段 `(相对 src/backend 的路径, 生产段)`。
    fn crate_production_sources() -> Vec<(String, String)> {
        let root = guard_core::addr::backend_src_root();
        guard_core::scan_tree!(&root, &["rs"])
            .into_iter()
            .map(|(path, src)| {
                let rel = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                (rel, guard_core::production_code(&src))
            })
            .collect()
    }

    /// ★★ 正题：生产段里承诺「周期性退路」的话，每份不超过存量清单登记的数。
    ///
    /// 反向锚点在 [`every_stale_fallback_entry_is_still_real`]：没有它，把清单里的数改大就能绿着过。
    #[test]
    fn no_new_prose_promises_a_fallback_that_no_longer_exists() {
        let corpus = crate_production_sources();
        // 反空真①：语料塌了 ⇒ 下面全是 0 <= N 的空真。
        assert!(
            corpus.len() >= 30,
            "语料只有 {} 个文件（下限 30）—— 遍历坏了",
            corpus.len()
        );
        let bytes: usize = corpus.iter().map(|(_, c)| c.len()).sum();
        assert!(
            bytes >= 150_000,
            "语料只有 {bytes} 字节（下限 150_000）—— 剥过头了，本条此刻在空转"
        );
        // 反空真②：派生集今天真的还有命中（全 0 = 派生塌了或语料坏了，本条恒绿）。
        let phrases = stale_fallback_phrases();
        let total: usize = corpus
            .iter()
            .map(|(_, c)| phrases.iter().map(|p| c.matches(p).count()).sum::<usize>())
            .sum();
        assert!(
            total > 0,
            "全后端生产段一句都没命中那 {} 条派生说法 —— 派生塌了（或者真的清干净了：\
             那就把 `STALE_FALLBACK_BACKLOG` 清空并删掉本条这半个断言）",
            phrases.len()
        );

        let total_phrases = phrases.len();
        for (rel, code) in &corpus {
            // 诊断印命中了哪几条，不把近千条派生说法整张倒出来。
            let hits: Vec<(&str, usize)> = phrases
                .iter()
                .map(|p| (p.as_str(), code.matches(p.as_str()).count()))
                .filter(|(_, k)| *k > 0)
                .collect();
            let n: usize = hits.iter().map(|(_, k)| k).sum();
            let allowed = STALE_FALLBACK_BACKLOG
                .iter()
                .find(|(f, _, _)| f == rel)
                .map(|(_, k, _)| *k)
                .unwrap_or(0);
            assert!(
                n <= allowed,
                "\n`{rel}` 的生产段里命中 {n} 次「承诺一条周期性退路」（存量清单登记 {allowed} 次）。\n\
                 命中的说法：{hits:?}（派生集共 {total_phrases} 条；按短语累加，一句同时命中两条记 2）\n\
                 后端没有定时探测去兜：「不可用但有兜底」与「不可用而且没兜底」是两件事，写着前者的那句话会骗下一个读者。\n\
                 ⇒ 要么把那句话改成真话（说清什么事会变得发现不了 + 下一步能做什么），\n\
                 要么先真的把那条退路做回来。这张清单只许变短。"
            );
        }
    }

    /// ★ 反向锚点：存量清单上的每一条今天真的还在（数写大就能永远绿着，那正是要拦的方向）。
    #[test]
    fn every_stale_fallback_entry_is_still_real() {
        let corpus = crate_production_sources();
        let phrases = stale_fallback_phrases();
        for (rel, want, why) in STALE_FALLBACK_BACKLOG {
            let code = corpus
                .iter()
                .find(|(f, _)| f == rel)
                .map(|(_, c)| c.as_str())
                .unwrap_or_else(|| panic!("存量清单指着 `{rel}`，而语料里没有它 —— 它搬家了"));
            let n: usize = phrases.iter().map(|p| code.matches(p).count()).sum();
            assert_eq!(
                n, *want,
                "`{rel}` 实测命中 {n} 次、清单登记 {want} 次。\n说法：{why}\n\
                 少了 ⇒ 有人修好了，把这个数改小（清单只许变短）；\n\
                 多了 ⇒ 上面那条会先红。别把数改大让今天好过。"
            );
        }
    }
}
