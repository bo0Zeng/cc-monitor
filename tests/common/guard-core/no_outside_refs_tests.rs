//! 守的要求：「产物（cc-monitor 仓）不能引用任何仓外的东西；产物文档只描述现状，不能引用任何开发文档。」
//!
//! 网眼包括仓外的开发记录目录、工作树目录与草稿目录，以及词表 `OUTSIDE_WORDS` 那几类词（设计 · 调查记录 · 派活单 · 草稿目录 · 本机路径 · 施工说法 · 设计规范编号）；
//! 家目录绝对路径归 `private_shape_guard`（只许中性名字）。
//!
//! 人群：`git ls-files` 的全部文本文件。跳过两类：含 NUL 的二进制（与 git 判二进制同一口径）；
//! 锁文件（`Cargo.lock` · `package-lock.json`：工具写的依赖清单，里面没有人写的文字）。
//! 判定：逐行过检测网，命中集 == ∅。点名仓里一份 `.md` 的（`INVARIANTS §48.1` · `IPC-PROTOCOL §10`）是仓内引用，放过。
//!
//! 本文件不排除：网眼与夹具都在运行期拼，它在人群里照扫。
//! 生成物（`src/frontend/ui/generated/`）也不跳：它随仓发出去；那里的命中来自 Rust 源码注释，源头清了、重新生成就没了。
//!
//! 第二张网（施工说法）：开发过程的阶段名「第 N 波」与施工记录名 `4d-…`。同一个人群，命中集 == ∅；
//! 测试声明行（`it(` · `test(` · `describe(` · `bench(` 打头）不扫 —— 测试名不改。
//!
//! 第三张网（工单 / 裁决编号 · 指向已摘掉的代码全景目录）：同一个人群去掉 `CHANGELOG.md`（版本记录照实写当时的编号）、
//! 它自己的存量名单（列的就是这些名字）与生成物（`GENERATED`：界面那份源头在人群里、名单跟不住重新生成；手机那份是录出来的混淆名），测试声明行不扫；拦，今天的存量记在一张按文件的名单里、只许变短。
//! 名单清空的那个提交连名单一起删，网照旧拦。
//!
//! 第五张网（施工过程的叫法）：派活的那一方 · 施工分支与合并分支的代号 · 带日期的「用户 MM-DD」· 「合并」那棵树 ·
//! 「施工」那一路 · 「这一路的」改动范围 · 施工那一路的自称（「本」＋「路」）· 带日期 / 步骤的施工标签（搬树 · 搬测试 · 步 N · 步 `代号` · 波 N · 条 N 那几种六角括号标签）· 不带括号的施工条目编号（「条」＋数字，量词那几形不算）。同一个人群去掉 `CHANGELOG.md`（版本记录照实写当时怎么做的），测试声明行不扫；
//! 命中集 == ∅，点名哪个文件哪一行。仓的读者不知道这些名字指什么：留下道理本身，叫法删掉。
//!
//! 同一条判据的第二副网眼（施工口吻）：施工那一次的自称 ——「本」＋「轮 / 件 / 拍 / 刀」、「那一 / 这一」＋「拍」——
//! 与改动范围的旧叫法（「写」＋「区」）。写的是「现在是什么样」，不是「这一次做了什么」。
//! 放过两类：产品文案里 Claude 的「一轮」（`PRODUCT_TURN_PHRASES` 那几句，界面与手机照抄、判据引用它们）；
//! 文案表 · cc-bus 包（Claude 的「一轮」是那里的真术语）· 禁用词表与对外文案普查量具（它们列这个词就是为了禁它）。
//! 第三副网眼（口语的连接说法）：「连不」＋「上」。连接说「断开」，机器状态说「{machine} 离线」。放过禁用词表与文案规则表（列它、举它当反例）。
//!
//! 第六张网（施工史 · 施工代号 · 已删的旧面板）：`src/` · `tests/` · `.github/` 里拦，命中集 == ∅，点名哪个文件哪一行。
//!
//! 买不到：换了说法、不落在网眼上的指路（代号网只认登记过的前缀；编号网只认几种常见写法）。

use regex::Regex;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 锁文件：工具生成的依赖清单。
const LOCK_FILES: &[&str] = &["Cargo.lock", "package-lock.json"];

/// 仓根（本 crate 住 `src/common/guard-core`）。
pub(super) fn repo() -> PathBuf {
    crate::addr::repo_root()
}

/// 词表：点名仓外东西的那几类词 `(类, 前半, 后半)`，并进 [`net`]。每个词拆两段、运行期拼；词边界一律写成 ASCII 字符类（`\b` 认 Unicode，整张网会掉出快路径、慢四十倍）；那个单字用 `\x{7A3F}` 写，说明里也不写出它。
/// - 设计：那个单字（`\x{7A3F}`：设计的名字 · 节号 · 照着它做 · 它上面画的）。放过不指设计的合成词：草～ · 定～ · 初～ · 旁～ · 底～ · 手～ · 原～ · 文～ · 投～ · 弃～ · ～纸；
/// - 仓里没有的 `.md`（`mdoc` 组）：按名字去仓里找，跟踪着的 `.md` 里没有这个名字就算指向仓外。带目录的只看最后一段；
///   紧挨引号 · 点 · 反斜杠的不算（字符串里的夹具文件名 · `tokens.spacing.md` 这类代码）；别的程序的 · 本仓现生成的 ·
///   产品盘上的与夹具里用户的文件名（[`NOT_A_POINTER_MD`]）放过；
/// - 调查记录 · 派活单（「任务」＋「书」· 带反引号的那个英文词 · 带连字符的文件名）· 草稿目录 · 本机路径（开发记录住的那个目录）；
/// - 施工说法：「主会话」＋「批」· 「题」＋「面」（「主会话」＋「定」归第五张网）；
/// - 设计规范编号：「规」＋「范」后面紧跟条目编号或 §（产品里说「规范化」「按规范」的不算）。
///
/// 几个和文案表值逐字相同的词（任～ · 签～ · 主会～）在本文件里用 `\u{…}` 写，不进字面量豁免表。
///
/// 删除条件：词表空了；或者换成结构挡法（注释与文档只许点仓里在的路径、别的一律红）的那个提交里整张删掉。
const OUTSIDE_WORDS: &[(&str, &str, &str)] = &[
    ("设计", "(^|[^草定初旁底手原文投弃])", r"\x{7A3F}([^纸]|$)"),
    (
        "仓里没有的 .md",
        r#"(^|[^A-Za-z0-9_."'\\\p{Han}-])(?P<mdoc>\p{Han}[\p{Han}A-Za-z0-9_-]*|[A-Za-z0-9_][A-Za-z0-9_-]+)\."#,
        r#"md([^A-Za-z0-9_"']|$)"#,
    ),
    ("调查记录", "调", "研"),
    ("派活单", "\u{4efb}\u{52a1}", "书"),
    ("派活单", "`bri", "ef`"),
    ("派活单", "[A-Za-z0-9]-bri", "ef([^A-Za-z0-9_]|$)"),
    ("派活单", "(^|[^A-Za-z0-9_])bri", r"ef\.md"),
    ("草稿目录", "(^|[^0-9A-Za-z])_scr", "atch"),
    ("本机路径", "~/文", "档"),
    ("本机路径", "claudecode-", "frontend"),
    ("施工说法", "\u{4e3b}\u{4f1a}\u{8bdd}", "批"),
    ("施工说法", "题", "面"),
    ("设计规范编号", "规", r"范 ?(`?[A-Z][0-9]|§)"),
];

/// 形状像「仓里没有的 `.md`」、却不是指路的名字。
const NOT_A_POINTER_MD: &[&str] = &[
    "CLAUDE",       // Claude Code 读的项目说明
    "AGENTS",       // Codex 读的项目说明
    "RELEASE_BODY", // 发版流水线现生成的 Release 正文
    // 计划功能在工作区里读写的那几份
    "图",
    "排期",
    "\u{7b7e}\u{6536}",
    // 屏上录语义照一段录制写的那一份说明（与 `steps.json` 并排）
    "sop",
    // 屏的操作者报回一件时写的那一份结论（与那一件的 `task.json` 并排）
    "report",
    // 夹具里用户自己的文件
    "笔记",
    "\u{4efb}\u{52a1}",
    "notes",
    "users-own",
    "config",
    "three",
];

/// 检测网。每个网眼拆两段、运行期拼 ⇒ 本文件里没有一处完整的网眼。
/// `doc` 组是「大写打头、带连字符的名字 ＋ §」那一眼：名字是仓里一份 `.md` 的就放过。
/// 「两位数 ＋ §」那一眼不认斜杠后的两位数：带目录的写法各有自己的网眼，
/// 而合成语料（`tests/__fixtures__/scale2-height-records.jsonl`）逐字打码后留下的 `四五六/78 §1` 不是指路。
fn net() -> Regex {
    let eyes = [
        ("第四", "波记录"),
        ("_施", "工/"),
        ("(^|[^0-9A-Za-z_-])cc-", "wt([^0-9A-Za-z_-]|$)"),
        ("真相", "源"),
        ("设计", "篇"),
        ("路线", "图"),
        ("主计", "划"),
        ("MASTER", "PLAN"),
        ("ROAD", "MAP"),
        ("设计", "/[0-9]"),
        ("(^|[^0-9A-Za-z.§/])[0-9]{2} ?", "§"),
        ("(?P<doc>[A-Z][A-Za-z0-9]*-[A-Za-z0-9]+) ", "§"),
        ("记录", " §"),
    ];
    let alts: Vec<String> = eyes
        .iter()
        .copied()
        .chain(OUTSIDE_WORDS.iter().map(|&(_, a, b)| (a, b)))
        .map(|(a, b)| format!("{a}{b}"))
        .collect();
    Regex::new(&alts.join("|")).expect("检测网拼不成正则")
}

/// 施工说法的网：「第 N 波」· 施工记录名 `4d-…`。拆两段拼 ⇒ 本文件里没有一处完整的网眼。
fn process_net() -> Regex {
    Regex::new(&format!("第[一二三四五六七八九十]{}|4d-{}", "波", "lanes"))
        .expect("施工说法网拼不成正则")
}

/// 第五张网：施工过程的叫法。每个网眼拆两段、运行期拼 ⇒ 本文件里没有一处完整的网眼。
/// 「主会话」本身是产品词（Claude Code 的主会话 vs 子 agent），只抓它后面跟着日期或「定 / 审 / 拍 / 说 / 认」的那几形。
/// 代号前后不许紧挨字母、数字、`_`、`-`（`net2_…` 这类测试函数名 · `gate2` 这类代码名不算）。
/// 「合并树」不在网里：那是合并分支的概念名（树况登的那一条，生成物 · 金样只在它上面重打），不是施工叫法。
fn process_names_net() -> Regex {
    let lanes = [
        "mg", "proj", "core", "clock", "shotreal", "mob", "net", "fix", "guards", "slim",
        "patches", "mainwin", "filewin", "settings", "auditfix", "docsync", "cxrelay", "rotrules",
        "pbui",
    ]
    .join("|");
    let bare = ["token", "fix|cx", "rec|cx", "stream|wt", "fix|wt", "sw"].concat();
    let eyes = [
        format!(
            "主会{}",
            r"话 ?(?:[0-9]{1,2}-[0-9]{2}|定|审|拍|说|认|打版本)"
        ),
        format!("用{}", r"户 ?(?:20[0-9]{2}-)?[01][0-9]-[0-3][0-9]"),
        format!("施工{}", "路"),
        format!("这一路的写{}", "区"),
        format!("本{}", "路(?:$|[^径由线])"),
        format!(
            "〔(?:搬树|搬测{}|步 ?[`0-9A-Z]|波 ?[0-9一二三四五六七八九十]|条 ?[0-9])",
            "试"
        ),
        // 裸的「条 N」：施工条目的编号。前面紧挨数量词（一条 · 每条 · 那条 · 第 3 条 · 进度条 · 影响条）或空格的是量词，不算。
        format!(
            "(?:^|[^{q} ]|(?:^|[^{q}]) )条{}",
            r" ?[0-9]",
            q = "0-9一二三四五六七八九十两百千几每这那哪本首末单某逐此该同另多各全余度第响"
        ),
        format!(
            r"(?:^|[^A-Za-z0-9_./-])(?:(?:{lanes})[0-9]+[a-z]?|{bare}|w{}/[a-z0-9]+)(?:$|[^A-Za-z0-9_-])",
            "8"
        ),
    ];
    Regex::new(&eyes.join("|")).expect("施工叫法网拼不成正则")
}

/// 第五 · 第三张网不扫的文件：版本记录照实写当时怎么做的。
const PROCESS_NAMES_EXEMPT: &[&str] = &["CHANGELOG.md"];

/// 合并分支的名字只登一处（树况那一份的 `merge_branch=` 那一行）：那一行本来就是分支名，第五张网放过它，别处照抓。
const MERGE_BRANCH_HOME: (&str, &str) = ("tests/scripts/tree-facts.sh", "merge_branch=");

/// 这一行是不是合并分支名的那一处登记：整行就是 `merge_branch=<分支名>`，后面不许再跟别的（行尾注释也不行）。
fn is_merge_branch_entry(rel: &str, line: &str) -> bool {
    rel == MERGE_BRANCH_HOME.0
        && line.strip_prefix(MERGE_BRANCH_HOME.1).is_some_and(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
        })
}

/// 第五张网的第二副网眼：施工口吻（施工那一次的自称 · 改动范围的旧叫法）。每个网眼拆两段、运行期拼。
/// 「文本拍平」里的那两个字不算；「写」＋「区间 / 区域 / 区块」不算。
fn process_words_net() -> Regex {
    let eyes = [
        format!("本{}", "轮"),
        format!("本{}", "件"),
        format!("本{}", "刀"),
        format!("本{}", "拍(?:$|[^平])"),
        format!("[那这]一{}", "拍"),
        format!("写{}", "区(?:$|[^间域块])"),
    ];
    Regex::new(&eyes.join("|")).expect("施工口吻网拼不成正则")
}

/// 产品文案里 Claude 的「一轮」：文案表里的原句，界面 · 手机 · 判据 · 金样照抄它们。拆两段拼。
const PRODUCT_TURN_PHRASES: &[(&str, &str)] = &[
    ("本", "轮完成"),
    ("本", "轮中断"),
    ("已中断本", "轮"),
    ("从本", "轮分叉"),
    ("结束本", "轮"),
    ("本", "轮结束后可换模型"),
];

/// 第二副网眼不扫的：文案表与 cc-bus 包（「一轮」是那里的真术语）· 禁用词表与对外文案普查量具（列这个词为的是禁它）。
fn process_words_exempt(rel: &str) -> bool {
    (rel.starts_with("src/shared/copy/table/") && rel.ends_with(".json"))
        || rel == "src/shared/copy/terms.json"
        || rel.starts_with("src/shared/bus/")
        || rel == "tests/evidence/outward-copy-census.py"
}

/// 第五张网的第三副网眼：口语的连接说法（「连不」＋「上」）。连接说「断开」，机器状态说「{machine} 离线」。拆两段拼。
fn colloquial_net() -> Regex {
    Regex::new(&format!("连不{}", "上")).expect("口语连接说法网拼不成正则")
}

/// 第三副网眼不扫的：禁用词表与文案规则表（列这个词、举它当反例，为的是禁它）。
const COLLOQUIAL_EXEMPT: &[&str] = &["src/shared/copy/terms.json", "src/shared/copy/rules.json"];

/// 一行里第一处施工口吻的字节偏移（产品文案那几句先换成等长的空白再找）。
fn first_process_word(net: &Regex, line: &str) -> Option<usize> {
    let mut scrubbed = line.to_string();
    for (a, b) in PRODUCT_TURN_PHRASES {
        let phrase = format!("{a}{b}");
        scrubbed = scrubbed.replace(&phrase, &" ".repeat(phrase.len()));
    }
    net.find(&scrubbed).map(|m| m.start())
}

/// 第三张网的两形，各一个名字。每个网眼拆两段、运行期拼；功能键（[`FUNCTION_KEYS`]）形状像编号，放过。
fn ticket_eyes() -> [(&'static str, Regex); 2] {
    let ticket = [
        (r"\bK-", r"R\d+"),
        (r"\bKR\d+", r"D\d+\b"),
        (r"\bKS", r"\d+\b"),
        (r"\bK\d{1,3}", r"\b"),
        (r"\bR\d{2,3}", r"\b"),
        (r"\bF\d{2,3}", r"[a-z]?\b"),
        (r"\b[A-Z]\d+[a-z]?", r"(?:-[A-Z]?\d+[a-z]?)+\b"),
    ]
    .map(|(a, b)| format!("{a}{b}"))
    .join("|");
    [
        ("工单 / 裁决编号", Regex::new(&ticket).expect("编号网眼")),
        (
            "已摘掉的代码全景目录",
            Regex::new(&format!("{}{}", "code-", "picture/")).expect("全景网眼"),
        ),
    ]
}

/// 功能键名：形状像编号，是键。
const FUNCTION_KEYS: &[&str] = &["F10", "F11", "F12"];

/// 测试声明行：测试名不改，第二张网不扫它。
fn test_declaration() -> Regex {
    Regex::new(r"^\s*(?:it|test|describe|bench)(?:\.\w+)*\(").expect("测试声明正则")
}

/// 一行里第一处越界指路的字节偏移。
fn first_outside_pointer(
    net: &Regex,
    in_repo_docs: &BTreeSet<String>,
    line: &str,
) -> Option<usize> {
    net.captures_iter(line).find_map(|c| {
        let spared = c
            .name("doc")
            .is_some_and(|d| in_repo_docs.contains(d.as_str()))
            || c.name("mdoc").is_some_and(|d| {
                in_repo_docs.contains(d.as_str()) || NOT_A_POINTER_MD.contains(&d.as_str())
            });
        (!spared).then(|| c.get(0).expect("整段匹配").start())
    })
}

/// 人群：`(仓根相对路径, 正文)`。一个测试进程里只读一遍，各条判据共用；只认头一回给的那个仓根。
pub(super) fn tracked_texts(root: &Path) -> &'static [(String, String)] {
    static TEXTS: OnceLock<(PathBuf, Vec<(String, String)>)> = OnceLock::new();
    let (at, texts) = TEXTS.get_or_init(|| (root.to_path_buf(), read_tracked_texts(root)));
    assert_eq!(at, root, "人群只认一个仓根");
    texts
}

/// 跟踪着的符号链接按 git 存的那样取链接目标的文字。
fn read_tracked_texts(root: &Path) -> Vec<(String, String)> {
    // 跟踪着的读树况（`crate::tracked_files`，人群口径同 `git ls-files`），不问 git
    let mut texts = Vec::new();
    for rel in crate::tracked_files(root).iter().map(String::as_str) {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if rel.is_empty() || LOCK_FILES.contains(&name) {
            continue;
        }
        let p = root.join(rel);
        let meta = match std::fs::symlink_metadata(&p) {
            // 工作树里删掉了还没进索引：没有正文可扫。
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            other => other.unwrap_or_else(|e| panic!("跟踪着的 {rel} 读不动：{e}")),
        };
        let bytes = if meta.file_type().is_symlink() {
            let t = std::fs::read_link(&p).unwrap_or_else(|e| panic!("{rel}：{e}"));
            t.to_string_lossy().into_owned().into_bytes()
        } else {
            std::fs::read(&p).unwrap_or_else(|e| panic!("跟踪着的 {rel} 读不动：{e}"))
        };
        if bytes.iter().take(8000).any(|&b| b == 0) {
            continue;
        }
        texts.push((
            rel.to_string(),
            String::from_utf8_lossy(&bytes).into_owned(),
        ));
    }
    texts
}

/// 仓里的文档名：跟踪着的每份 `.md` 的文件名去掉后缀。
fn in_repo_docs(texts: &[(String, String)]) -> BTreeSet<String> {
    texts
        .iter()
        .filter_map(|(rel, _)| rel.rsplit('/').next()?.strip_suffix(".md"))
        .map(str::to_string)
        .collect()
}

/// 命中处前后的一小段（按字符截，不切坏 UTF-8）。
fn snippet(line: &str, at: usize) -> String {
    let before: Vec<char> = line[..at].chars().rev().take(20).collect();
    let before: String = before.into_iter().rev().collect();
    let after: String = line[at..].chars().take(40).collect();
    format!("{before}{after}").trim().to_string()
}

#[test]
fn no_tracked_text_points_at_the_outside_dev_docs() {
    let texts = tracked_texts(&repo());
    let exts: BTreeSet<&str> = texts
        .iter()
        .filter_map(|(rel, _)| rel.rsplit_once('.').map(|(_, e)| e))
        .collect();
    assert!(
        texts.len() > 500 && ["rs", "ts", "md"].iter().all(|e| exts.contains(e)),
        "人群只有 {} 份、后缀 {exts:?} —— `git ls-files` 口径坏了，零命中不作数",
        texts.len()
    );
    let net = net();
    let docs = in_repo_docs(texts);
    let mut hits = Vec::new();
    let mut files = BTreeSet::new();
    for (rel, text) in texts {
        for (i, line) in text.lines().enumerate() {
            if let Some(at) = first_outside_pointer(&net, &docs, line) {
                hits.push(format!("{rel}:{}: {}", i + 1, snippet(line, at)));
                files.insert(rel.as_str());
            }
        }
    }
    assert!(
        hits.is_empty(),
        "仓里有 {} 行指向仓外的开发文档（{} 份文件；人群 {} 份）。\
         只是出处的删掉；承载理由的换成就地一句话。前 50 处：\n{}",
        hits.len(),
        files.len(),
        texts.len(),
        hits.iter().take(50).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// 合成夹具：越界的必须抓到，仓内引用与不指仓外的合成词、产品词必须放过（行号集相等）。
#[test]
fn the_net_catches_outside_pointers_and_spares_in_repo_references() {
    let net = net();
    let docs: BTreeSet<String> = ["INVARIANTS", "IPC-PROTOCOL", "说明"]
        .map(String::from)
        .into();
    let g = '\u{7a3f}'; // 设计那个单字：本文件里不写出它
    let lines = [
        format!("// 出处〔`{}9 §2.2 ⑫`〕", "9"),   // 1 ✔ 两位数 ＋ §
        "// 见 `INVARIANTS §48.1`".to_string(),    // 2 ✘ 仓内文档
        format!("// 见 `IPC-PROTOCOL {}10`", "§"), // 3 ✘ 带连字符，但名字是仓里的文档
        format!("// 守的要求：B-decouple {}2.1", "§"), // 4 ✔ 带连字符，名字不是仓里的文档
        format!("// 见 `{}/78 {}1`", "设计", "§"), // 5 ✔ 带目录的写法归目录那一眼
        format!("正文 `四五六/78 {}1`。", "§"),    // 6 ✘ 合成语料打码后的形状
        format!("/* 会话头（主窗口{g} {}5.13）：40 高 */", "§"), // 7 ✔ 设计的节号
        format!("// 按钮上的字就是结果（额度{g}{}5.2）", "§"), // 8 ✔ 单字与 § 之间不空格
        "// 存成草稿再发".to_string(),             // 9 ✘ 草～
        format!("# 跑 `bash ~/cc-{}/_scr{}/heavy.sh`", "wt", "atch"), // 10 ✔ 仓外的工作树与草稿目录
        format!("/// 见 `../cc-{}`", "wt"),        // 11 ✔ 仓外的工作树目录
        "fn an_untracked_scratch_file_never_enters() {}".to_string(), // 12 ✘ 标识符里的 scratch
        "// 包名 `acc-wtf`".to_string(),           // 13 ✘ 粘在别的词里
        format!("// 档位照{g}：80 · 90 · 100"),    // 14 ✔ 设计：照着它
        format!("// 「格」那一列（{g} 06：120）"), // 15 ✔ 设计：编号
        format!("// 过程行 28 高（{g}上的值）"),   // 16 ✔ 设计：上面画的
        format!("// 见 `轮换-v5-分层.{}` §6.4", "md"), // 17 ✔ 汉字打头的 .md，仓里没有
        format!("// 见 `说明.{}`", "md"),          // 18 ✘ 汉字打头的 .md，仓里有
        format!("\"图.{} 第 3 行：元行缺 id\"", "md"), // 19 ✘ 计划功能的盘上文件名
        format!("// 实测（调{}报告「答批准」）", "研"), // 20 ✔ 调查记录
        format!("//! # 它证明什么（逐条对任务{}那五件）", "书"), // 21 ✔ 派活单
        format!("// 闭集只许一个住址（`bri{}` 13b）", "ef"), // 22 ✔ 派活单：带反引号的那个词
        format!("// 见 norefs-bri{}", "ef"),       // 23 ✔ 派活单：带连字符的文件名
        "pub fn last_brief(d: &Death) -> String { copy(\"death.brief\") }".to_string(), // 24 ✘ 产品里的 brief
        format!("# 草稿放在 `_scr{}` 下", "atch"), // 25 ✔ 草稿目录（不带斜杠）
        format!("// 记录住 `~/文{}` 下", "档"),    // 26 ✔ 本机路径
        format!("// 主仓在 claudecode-{} 底下", "frontend"), // 27 ✔ 本机路径
        format!("// 主会话{}过的那一版", "批"),    // 28 ✔ 施工说法
        format!("// 照题{}做", "面"),              // 29 ✔ 施工说法
        format!("// 活卡定{g} · 回退弃{g} · 初{g} · 草{g}基 · {g}纸"), // 30 ✘ 不指设计的合成词
        "// 主会话派的活 · 题目 · 任务清单".to_string(), // 31 ✘ 产品词
        format!("/// 窗口宽度档（规{} `I8`）", "范"), // 32 ✔ 设计规范编号
        format!("// Phosphor 线形，规{} V9 只用线形一套", "范"), // 33 ✔
        format!("\"source\": \"新写法 规{} §4\"", "范"), // 34 ✔ § 节号
        "// 路径规范化 · 按规范写 · 规范的写法 · 命名规范 CI".to_string(), // 35 ✘ 普通的「规范」
        format!("// 住址 `{}.md#R{}`", "DECISIONS", "28"), // 36 ✔ 仓里没有的 .md
        format!("// 见 `src/doc/{}.md`", "INVARIANTS"), // 37 ✘ 仓里有
        format!("// 读数在 `{}.md`", "PR-S6"),     // 38 ✔ 带连字符，仓里没有
        format!("// 项目说明 `{}.md`", "CLAUDE"),  // 39 ✘ 别的程序的文件
        format!("// 见 `references/{}.md` 规则 7", "testing"), // 40 ✔ 小写、带目录，仓里没有
        format!("write(root.join(\"{}.md\"), \"x\")", "a"), // 41 ✘ 字符串里的夹具文件名
        format!("padding(tokens.spacing.{})", "md"), // 42 ✘ 代码里的成员名
    ];
    let got: BTreeSet<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| first_outside_pointer(&net, &docs, l).is_some())
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(
        got,
        BTreeSet::from([
            1, 4, 5, 7, 8, 10, 11, 14, 15, 16, 17, 20, 21, 22, 23, 25, 26, 27, 28, 29, 32, 33, 34, 36, 38, 40,
        ]),
        "检测网在合成夹具上抓到的行 ≠ 标定（该抓 1、4、5、7、8、10、11、14–17、20–23、25–29、32–34、36、38、40；\
         该放过 2、3、6、9、12、13、18、19、24、30、31、35、37、39、41、42）—— 网坏了，全仓那条零命中不作数"
    );
}

#[test]
fn no_tracked_text_names_a_dev_process_wave() {
    let texts = tracked_texts(&repo());
    assert!(
        texts.len() > 500,
        "人群只有 {} 份 —— `git ls-files` 口径坏了，零命中不作数",
        texts.len()
    );
    let (net, decl) = (process_net(), test_declaration());
    let mut hits = Vec::new();
    for (rel, text) in texts {
        for (i, line) in text.lines().enumerate() {
            if decl.is_match(line) {
                continue;
            }
            if let Some(m) = net.find(line) {
                hits.push(format!("{rel}:{}: {}", i + 1, snippet(line, m.start())));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "仓里有 {} 行写着开发过程的阶段名或施工记录名：只写现状，删掉。前 50 处：\n{}",
        hits.len(),
        hits.iter().take(50).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// 合成夹具：注释与报文里的阶段名必须抓到，测试声明行与不相干的「波」必须放过（行号集相等）。
#[test]
fn the_process_net_catches_wave_names_and_spares_test_declarations() {
    let (net, decl) = (process_net(), test_declaration());
    let lines = [
        format!("// 〔C4d · 第四{}〕", "波"), // 1 ✔
        format!("/// 子命令 ＋1（2026-09-26，第五{} W5-ALIAS 合并）", "波"), // 2 ✔
        format!("describe(\"〔第四{} ST2〕指路\", () => {{", "波"), // 3 ✘ 测试名不改
        "// 波形 · 第 4 波段 · 第四版".to_string(), // 4 ✘
        format!("//! 要求住址：`4d-{}.md ### P1` 第 2 件", "lanes"), // 5 ✔
    ];
    let got: BTreeSet<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !decl.is_match(l) && net.is_match(l))
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(
        got,
        BTreeSet::from([1, 2, 5]),
        "施工说法网在合成夹具上抓到的行 ≠ 标定（该抓 1、2、5；该放过 3、4）—— 网坏了，全仓那条零命中不作数"
    );
}

#[test]
fn no_tracked_text_uses_the_build_process_names() {
    let texts = tracked_texts(&repo());
    assert!(
        texts.len() > 500,
        "人群只有 {} 份 —— `git ls-files` 口径坏了，零命中不作数",
        texts.len()
    );
    let (net, words, decl) = (process_names_net(), process_words_net(), test_declaration());
    let colloquial = colloquial_net();
    let mut hits = Vec::new();
    for (rel, text) in texts {
        if PROCESS_NAMES_EXEMPT.contains(&rel.as_str()) {
            continue;
        }
        let check_words = !process_words_exempt(rel);
        let check_colloquial = !COLLOQUIAL_EXEMPT.contains(&rel.as_str());
        for (i, line) in text.lines().enumerate() {
            if decl.is_match(line) || is_merge_branch_entry(rel, line) {
                continue;
            }
            let at = net
                .find(line)
                .map(|m| m.start())
                .or_else(|| {
                    check_words
                        .then(|| first_process_word(&words, line))
                        .flatten()
                })
                .or_else(|| {
                    check_colloquial
                        .then(|| colloquial.find(line).map(|m| m.start()))
                        .flatten()
                });
            if let Some(at) = at {
                hits.push(format!("{rel}:{}: {}", i + 1, snippet(line, at)));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "仓里有 {} 行写着施工过程的叫法（派活的一方 · 分支代号 · 带日期的用户裁定 · 施工那一路 · 施工那一次的自称 · 改动范围的旧叫法）：\
         读者不知道这些名字指什么 —— 叫法删掉，留下道理本身、写成现在是什么样。前 50 处：\n{}",
        hits.len(),
        hits.iter().take(50).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// 合成夹具：施工叫法必须抓到，产品里的「主会话」· 代码名 · 测试函数名必须放过（行号集相等）。
#[test]
fn the_process_names_net_catches_build_names_and_spares_product_words() {
    let net = process_names_net();
    let lines = [
        format!("// {}里没画（主会{} 10-06 定）", '\u{7a3f}', "话"), // 1 ✔
        format!("/// 起因（mg{} CI 现红）", "41"),                   // 2 ✔
        format!("// 要求：用{} 10-09 定「带上 status」", "户"),      // 3 ✔
        format!("// 用{} 2026-09-17「要引入一层文案表」", "户"),     // 4 ✔
        "# 生成物只在合并树上重打".to_string(),                      // 5 ✘ 概念名
        format!("/// 删了而退役（w{}/proj10 删 hello）", "8"),       // 6 ✔
        format!("// 〔m{}37 合并 token{} 10-09〕", "g", "fix"),      // 7 ✔
        "// 主会话派的 ⇒ 主窗口；子 agent 派的 ⇒ 其窗口".to_string(), // 8 ✘ 产品词
        "fn net2_uncancellable_is_additive_and_last() {".to_string(), // 9 ✘ 测试函数名
        "pub(crate) fn gate2(name: &str) -> Gate2 {".to_string(),    // 10 ✘ 代码名
        "// 上传那一路与复制这一路问的是同一件事".to_string(),       // 11 ✘ 不是施工那一路
        "// 要求：「本地要和远端一样」".to_string(),                 // 12 ✘ 不带日期
        format!("// 不在这一路的写{}", "区"),                        // 13 ✔
        format!("// ⚠ 逼出 `BUILD_ID` bump，本{}不 bump。", "路"),   // 14 ✔
        "// 本路径不存在 ⇒ 报错；本路由表只读".to_string(),          // 15 ✘ 本路径 · 本路由
        format!("// 🔴 〔搬{} 2026-09-18 · 纪律 3〕两棵树一起喂", "树"), // 16 ✔
        format!("// 〔步{} 7c 剖分 2026-09-19〕散文随测试段搬家", ""), // 17 ✔
        format!("//! # 🔴〔波{} 5 ㈡〕本模块搬到了第三层", ""),      // 18 ✔
        format!("// 〔条{} 66〕「退出行为」那个值的两条命令", ""),   // 19 ✔
        "// 〔已知〕· 第 3 步 · 条目 66 · 〔步进〕".to_string(),     // 20 ✘ 不带数字 / 不是那几形
        format!("//! # 判准（条{} 33）", ""),                        // 21 ✔
        format!("/// ★★★ **条{} 49 的正主**：同一个账号挂两家", ""), // 22 ✔
        format!("// ⚠ 条{} 80 把那条迁移裁掉了", ""),                // 23 ✔
        "// 一条 8 秒「撤销」· 进度条 240 · 第 3 条 · 那条影响条 5 秒后撤".to_string(), // 24 ✘ 量词
        "/// 喂了 2 条 1xx，够不到上限".to_string(),                 // 25 ✘ 量词
        format!("// 〔步{} `24f` 第二刀 09-20〕`files-read` 这一族", ""), // 26 ✔
        format!("// 〔搬测{} 2026-09-17〕人群是全体后端代码", "试"), // 27 ✔
        format!("// 🔴〔波{}〕窗口进程只说 `call`", "二"),           // 28 ✔
        format!("/// 〔步{} H2 09-21〕从那条判据拆出来", ""),        // 29 ✔
        "/// 〔搬自 `ccm-cli`「零修饰」〕〔步骤〕".to_string(),      // 30 ✘ 出处 · 不是步 N
    ];
    let got: BTreeSet<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| net.is_match(l))
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(
        got,
        BTreeSet::from([1, 2, 3, 4, 6, 7, 13, 14, 16, 17, 18, 19, 21, 22, 23, 26, 27, 28, 29]),
        "施工叫法网在合成夹具上抓到的行 ≠ 标定（该抓 1–4、6、7、13、14、16–19、21–23、26–29；该放过 5、8–12、15、20、24、25、30）—— 网坏了，全仓那条零命中不作数"
    );
    // 合并分支名的那一处登记网是抓得到的（放行不是网漏了），只在登记处那一行放过。
    let entry = format!("merge_branch=w{}/arch", "8");
    assert!(net.is_match(&entry), "分支代号那一眼抓不到登记行了");
    assert!(is_merge_branch_entry(MERGE_BRANCH_HOME.0, &entry));
    assert!(
        !is_merge_branch_entry("tests/scripts/other.sh", &entry),
        "别的文件也放过了"
    );
    assert!(
        !is_merge_branch_entry(MERGE_BRANCH_HOME.0, &format!("# 合并分支 w{}/arch", "8")),
        "登记处别的行也放过了"
    );
    assert!(
        !is_merge_branch_entry(MERGE_BRANCH_HOME.0, &format!("{entry} # 施工{}", "路")),
        "登记行后面追加的也放过了"
    );
}

/// 合成夹具：施工口吻必须抓到，产品文案里 Claude 的「一轮」· 「文本拍平」· 「读写区间」必须放过（行号集相等）；
/// 豁免名单只认那几份。
#[test]
fn the_process_words_net_catches_build_wording_and_spares_the_turn_copy() {
    let net = process_words_net();
    let lines = [
        format!("/// 本{}**没做**（源码这一半）", "轮"), // 1 ✔
        format!("// 那正是本{}在治的病", "件"),          // 2 ✔
        format!("/// re-embed 归发版那一{}", "拍"),      // 3 ✔
        format!("/// 那为什么这一{}不 bump", "拍"),      // 4 ✔
        format!("// ⇒ 本{}的处置是两条一起", "拍"),      // 5 ✔
        format!("// 本{}碰不到它", "刀"),                // 6 ✔
        format!("// 而那张表不在这里的写{}", "区"),      // 7 ✔
        format!("// 报错卡：「本{}中断 · {{原因}}」", "轮"), // 8 ✘ 文案原句
        format!("\"title\":\"本{}完成 · again\"", "轮"), // 9 ✘ 金样里的文案
        format!("/** 「已中断本{} · {{time}}」一道细线 */", "轮"), // 10 ✘ 文案原句
        format!("请先处理完再结束本{}:\\n", "轮"),       // 11 ✘ cc-bus 文案
        format!("/// **数组文本{}平**", "拍"),           // 12 ✘ 文本 ＋ 拍平
        format!("// 读写{}间按页对齐", "区"),            // 13 ✘ 区间
        format!("// 「本{}完成」之后本{}又起了一次", "轮", "轮"), // 14 ✔ 文案之外还有一处
        "// 这一轮连接的起点 · 那一刻 · 这一帧".to_string(), // 15 ✘ 现状的说法
    ];
    let got: BTreeSet<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| first_process_word(&net, l).is_some())
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(
        got,
        BTreeSet::from([1, 2, 3, 4, 5, 6, 7, 14]),
        "施工口吻网在合成夹具上抓到的行 ≠ 标定（该抓 1–7、14；该放过 8–13、15）—— 网坏了，全仓那条零命中不作数"
    );
    let colloquial = colloquial_net();
    let said = [
        format!("// 那台连不{} ⇒ 灰着", "上"),             // ✔
        format!("throw new Error(`连不{} ${{o}}`)", "上"), // ✔
        "// 那台断开 ⇒ 灰着 · 「{machine} 离线」 · 连得上 · 连不连".to_string(), // ✘
    ];
    let got: Vec<bool> = said.iter().map(|l| colloquial.is_match(l)).collect();
    assert_eq!(
        got,
        [true, true, false],
        "口语连接说法网在合成夹具上判错了（该抓前两行、放过第三行）"
    );
    let exempt: Vec<&str> = [
        "src/shared/copy/table/sessions.json",
        "src/shared/copy/table/common.json",
        "src/shared/copy/table/README.md",
        "src/shared/copy/terms.json",
        "src/shared/bus/examples/policy.tsv",
        "tests/evidence/outward-copy-census.py",
        "src/shared/copy/rules.json",
        "src/backend/lib.rs",
    ]
    .into_iter()
    .filter(|r| process_words_exempt(r))
    .collect();
    assert_eq!(
        exempt,
        [
            "src/shared/copy/table/sessions.json",
            "src/shared/copy/table/common.json",
            "src/shared/copy/terms.json",
            "src/shared/bus/examples/policy.tsv",
            "tests/evidence/outward-copy-census.py",
        ],
        "豁免名单只该放过文案表各份 · 禁用词表 · cc-bus 包 · 对外文案普查量具"
    );
}

/// 第三张网的存量名单：`路径<TAB>命中行数`，记法与对账见 [`stock_list_red`]。
const TICKET_STOCK: &str = "tests/__fixtures__/ticket-refs-pending.tsv";

/// 第三张网：拦，带一张只许变短的存量名单。人群见本文件头注。
#[test]
fn no_ticket_codes_beyond_the_shrinking_stock_list() {
    let root = repo();
    let texts = tracked_texts(&root);
    assert!(
        texts.len() > 500,
        "人群只有 {} 份 —— `git ls-files` 口径坏了，零命中不作数",
        texts.len()
    );
    let (eyes, decl) = (ticket_eyes(), test_declaration());
    let mut found = std::collections::BTreeMap::new();
    for (rel, text) in texts {
        if PROCESS_NAMES_EXEMPT.contains(&rel.as_str()) || rel == TICKET_STOCK || is_generated(rel)
        {
            continue;
        }
        let hits = line_hits(&eyes, &decl, text);
        if !hits.is_empty() {
            found.insert(rel.clone(), hits);
        }
    }
    let bad = stock_list_red(&root, TICKET_STOCK, &found);
    assert!(
        bad.is_empty(),
        "工单 / 裁决编号 · 已摘掉的代码全景目录对不上存量名单 `{TICKET_STOCK}`（今天命中 {} 份）。\
         只是出处的删掉，承载理由的换成就地一句话；清完的那一份从名单删行。{} 条，前 50 条：\n{}",
        found.len(),
        bad.len(),
        bad.iter().take(50).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// 合成夹具：两形各该抓的抓到，功能键 · 别的大写数字串 · 测试声明行放过（行号集相等）。
#[test]
fn the_ticket_net_catches_its_two_shapes_and_spares_the_rest() {
    let lines = [
        format!("// 🔴 `K{}`：先让它自己说一遍", "-R70"), // 1 ✔
        format!("// `KR{}D2` 那条", "120"),               // 2 ✔
        format!("// 用户 `K{}` 逐字", "33"),              // 3 ✔
        format!("// F{}（#39）：可打开文件窗口", "83"),   // 4 ✔
        format!("// U8c-{} 只需改例子", "3"),             // 5 ✔
        format!("| `F{}` | 全屏 · F{} |", "11", "12"),    // 6 ✘ 功能键
        format!("// {}-2023-0071 与 SHA256SUMS", "RUSTSEC"), // 7 ✘
        format!("// x86_64 · K8s · {}x", "4K"),           // 8 ✘
        format!("// {} 号的凭据", "KS"),                  // 9 ✘ 没有数字
        format!(
            "规格住 `{}-picture/doc/agents/claude-code.{}`",
            "code", "md"
        ), // 10 ✔ 已摘掉的全景目录
        "代码全景已经摘掉了".to_string(),                 // 11 ✘
        format!("describe(\"K{} 指路\", () => {{", "33"), // 12 ✘ 测试声明行
        format!("// F{} 之后才是 F{}", "11", "83"),       // 13 ✔ 功能键后面还有一处编号
    ];
    let got: BTreeSet<usize> = line_hits(&ticket_eyes(), &test_declaration(), &lines.join("\n"))
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(
        got,
        BTreeSet::from([1, 2, 3, 4, 5, 10, 13]),
        "第三张网在合成夹具上抓到的行 ≠ 标定（该抓 1–5、10、13；该放过 6–9、11、12）—— 网坏了，名单对账不作数"
    );
}

/// 第六张网（施工史与施工代号）：拦，命中集 == ∅。
/// 人群：`src/` · `tests/` · `.github/` 底下跟踪着的文本文件（第三张网的存量名单除外：它列的就是那些名字）；测试声明行不扫。
/// 生成物（[`GENERATED`]）不扫：界面那份的字来自 Rust 源码注释，源头在人群里；手机那份是录出来的混淆名。
/// 三形各一个名字，每个网眼拆两段、运行期拼：
/// - 施工史：「先」「从」＋「前」（「从」＋「前端 / 前后」不算）·「原」＋「住」·「搬家」＋「前」·「回修」＋「轮」·「这一」＋「刀」
///   —— 写的是现在是什么样，不是从哪儿改过来；
/// - 施工代号：`K-` 后跟大写或数字 · `KR` / `KPY` / `DoD-` / `cut` 后跟数字，前面不紧挨字母、数字、`_`；
/// - 已删的旧面板：「老」＋「面板」· 那个已经不在的目录（`src/` 底下的 `sftp`）。
///
/// 另有一形看文件名：量具目录里以代号打头的文件名（`K-` 后跟大写或数字 · 大写字母＋数字＋连字符）。
fn history_eyes() -> [(&'static str, Regex); 3] {
    let past = [
        "先",
        "前|从",
        "前(?:[^端后]|$)|原",
        "住|搬家",
        "前|回修",
        "轮|这一",
        "刀",
    ]
    .concat();
    let codes = format!(
        "(?:^|[^A-Za-z0-9_])(?:K{}|KR{}|KPY{}|DoD{}|cut{})",
        "-[A-Z0-9]", "[0-9]", "[0-9]", "-[0-9]", "[0-9]"
    );
    let panel = format!("老面{}|src/sf{}", "板", "tp");
    [
        ("施工史", Regex::new(&past).expect("施工史网眼")),
        ("施工代号", Regex::new(&codes).expect("施工代号网眼")),
        ("已删的旧面板", Regex::new(&panel).expect("旧面板网眼")),
    ]
}

/// 量具目录里以代号打头的文件名。
fn coded_evidence_name() -> Regex {
    Regex::new(&format!(
        "^(?:K{}|[A-Z]+[0-9]+[A-Za-z]?{})",
        "-[A-Z0-9]", "-"
    ))
    .expect("文件名网眼")
}

/// 第三 · 第六张网不扫的生成物目录：界面那份（字来自 Rust 源码注释，源头在人群里）·
/// 手机录出的启动规则（Baseline Profile：R8 混淆后的类名与方法签名，不是人写的字）。
const GENERATED: &[&str] = &[
    "src/frontend/ui/generated/",
    "src/mobile/app/src/main/generated/",
];

/// 这一份是不是 [`GENERATED`] 底下的生成物。
fn is_generated(rel: &str) -> bool {
    GENERATED.iter().any(|d| rel.starts_with(d))
}

/// 一份文件里第六张网的命中：`(行号, 片段)`；文件名命中记成第 0 行。
fn history_hits(
    eyes: &[(&str, Regex)],
    decl: &Regex,
    rel: &str,
    text: &str,
) -> Vec<(usize, String)> {
    let mut hits = Vec::new();
    if let Some(name) = rel.strip_prefix(EVIDENCE_DIR) {
        if coded_evidence_name().is_match(name) {
            hits.push((0, format!("文件名 {name}")));
        }
    }
    hits.extend(line_hits(eyes, decl, text));
    hits
}

/// 一份正文里落在 `eyes` 任一形上的行：`(行号, 片段)`。测试声明行不扫；功能键（[`FUNCTION_KEYS`]）不算命中。
fn line_hits(eyes: &[(&str, Regex)], decl: &Regex, text: &str) -> Vec<(usize, String)> {
    let mut hits = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if decl.is_match(line) {
            continue;
        }
        if let Some(at) = eyes.iter().find_map(|(_, rx)| {
            rx.find_iter(line)
                .find(|m| !FUNCTION_KEYS.contains(&m.as_str()))
                .map(|m| m.start())
        }) {
            hits.push((i + 1, snippet(line, at)));
        }
    }
    hits
}

/// 存量名单：`路径<TAB>命中行数`，一份一行，记实数。名单外的命中 ⇒ 红；名单里的一份命中行数与记下的不等 ⇒ 红
/// （变少了就把那一行改成实数）；名单里的一份已经零命中（或不在了）⇒ 红，删掉那一行。
/// 只许变短对着基线判（`guard_core::baseline_stock_list`，与 main 分叉点上那一版，挪了家的照改名换成新住址）：
/// 基线上没有的行 · 比基线大的数 ⇒ 红。
///
/// 存量名单 `list`（仓根相对）对今天的命中判一遍：先比基线（只许变短），再对账。返回红的那几条（空 ⇒ 过）。
/// 今天的命中按名单的形状打到标准输出（`-- --nocapture` 看得见），删行时照它对。
fn stock_list_red(
    root: &Path,
    list: &str,
    found: &std::collections::BTreeMap<String, Vec<(usize, String)>>,
) -> Vec<String> {
    println!("== `{list}` 今天的命中：{} 份", found.len());
    for (rel, hits) in found {
        println!("{rel}\t{}", hits.len());
    }
    let text =
        std::fs::read_to_string(root.join(list)).unwrap_or_else(|e| panic!("{list} 读不动：{e}"));
    let stock = crate::parse_stock_list(list, &text);
    let base = crate::baseline_stock_list(root, list)
        .unwrap_or_else(|e| panic!("存量名单 `{list}` 读不到基线：{e}"));
    let mut red: Vec<String> = base
        .map(|b| crate::stock_list_grown_past_baseline(&stock, &b))
        .unwrap_or_default()
        .into_iter()
        .map(|g| format!("比基线长了（新写的删掉，名单只许删行、数只许变小）：{g}"))
        .collect();
    red.extend(crate::stock_list_violations(&stock, found));
    red
}

#[test]
fn no_tracked_text_carries_build_history_or_codes() {
    let root = repo();
    let texts = tracked_texts(&root);
    assert!(
        texts.len() > 500,
        "人群只有 {} 份 —— `git ls-files` 口径坏了，零命中不作数",
        texts.len()
    );
    let (eyes, decl) = (history_eyes(), test_declaration());
    let mut bad = Vec::new();
    for (rel, text) in texts {
        let in_scope = ["src/", "tests/", ".github/"]
            .iter()
            .any(|d| rel.starts_with(d));
        if !in_scope || rel == TICKET_STOCK || is_generated(rel) {
            continue;
        }
        for (n, s) in history_hits(&eyes, &decl, rel, text) {
            bad.push(format!("{rel}:{n}  {s}"));
        }
    }
    assert!(
        bad.is_empty(),
        "施工史 · 施工代号 · 已删的旧面板 {} 处：删掉，或写成现在是什么样、为什么。前 50 条：\n{}",
        bad.len(),
        bad.iter().take(50).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// 合成夹具：施工史三形与量具目录里代号打头的文件名，该抓的抓到、该放过的放过。
#[test]
fn the_history_net_catches_its_shapes_and_coded_file_names() {
    let (eyes, decl) = (history_eyes(), test_declaration());
    let lines = [
        format!("// 先{}住在 lib.rs", "前"),          // 1 ✔
        format!("// 从{}这里是两条", "前"),           // 2 ✔
        "// 从前端发来 · 从前后两侧夹住".to_string(), // 3 ✘ 从＋前端 · 从＋前后
        format!("// 原{} `ccm/src/a.rs`", "住"),      // 4 ✔
        format!("// 搬家{}的样子", "前"),             // 5 ✔
        format!("// 回修{}补上", "轮"),               // 6 ✔
        format!("// 这一{}只改名", "刀"),             // 7 ✔
        format!("// 见 `K{}70`", "-R"),               // 8 ✔
        format!("// KR{}D2 · KPY{} · DoD{}1 · cut{}b", "120", "3", "-", "8"), // 9 ✔
        "// WORK-R1 · SKR1 · ACK-1 · shortcut9 · K-means".to_string(), // 10 ✘ 粘在别的词里 / 小写
        format!("// 老面{}的列宽", "板"),             // 11 ✔
        format!("// 见 `src/sf{}/panel.ts`", "tp"),   // 12 ✔
        format!("describe(\"K{}45 指路\", () => {{", "-R"), // 13 ✘ 测试声明行
        "// 现在住 lib.rs，一刀切 · 原生 · 先后".to_string(), // 14 ✘
    ];
    let text = lines.join("\n");
    let got: BTreeSet<usize> = history_hits(&eyes, &decl, "src/x.rs", &text)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(
        got,
        BTreeSet::from([1, 2, 4, 5, 6, 7, 8, 9, 11, 12]),
        "第六张网在合成夹具上抓到的行 ≠ 标定（该抓 1、2、4–9、11、12；该放过 3、10、13、14）—— 网坏了，全仓那条零命中不作数"
    );
    let named = |rel: &str| !history_hits(&eyes, &decl, rel, "").is_empty();
    let dir = EVIDENCE_DIR;
    assert_eq!(
        [
            named(&format!("{dir}K{}124-ruler.py", "-R")),
            named(&format!("{dir}RT{}-lib.ps1", "1")),
            named(&format!("{dir}SR1b{}sftp-loopback.py", "-")),
            named(&format!("{dir}U-scale2-run.sh")),
            named(&format!("{dir}README.md")),
            named(&format!("tests/RT{}-lib.ps1", "1")),
        ],
        [true, true, true, false, false, false],
        "文件名网眼判错了（量具目录里代号打头的抓，别的放过）"
    );
}

/// 合成夹具：生成物只认 [`GENERATED`] 那两处，手写的源码不算。
#[test]
fn only_the_two_generated_dirs_count_as_generated() {
    assert_eq!(
        [
            is_generated("src/frontend/ui/generated/accounts/AccountRow.ts"),
            is_generated("src/mobile/app/src/main/generated/baselineProfiles/baseline-prof.txt"),
            is_generated("src/frontend/ui/main-empty.ts"),
            is_generated("src/mobile/app/src/main/kotlin/com/ccmonitor/mobile/link/Problem.kt"),
        ],
        [true, true, false, false],
        "生成物判错了（界面生成物 · 手机录出的启动规则不扫，手写的源码照扫）"
    );
}

/// 合成夹具：存量名单对账（第三张网用的 [`stock_list_red`] 里那两步）的几种红各判一次。
#[test]
fn the_stock_list_check_reds_on_drift_and_growth() {
    let found: std::collections::BTreeMap<String, Vec<(usize, String)>> =
        [("a.rs", 2), ("b.rs", 1), ("new.rs", 1)]
            .into_iter()
            .map(|(r, n)| (r.to_string(), vec![(1, "x".to_string()); n]))
            .collect();
    let stock: std::collections::BTreeMap<String, usize> =
        [("a.rs", 1), ("b.rs", 3), ("gone.rs", 1)]
            .into_iter()
            .map(|(r, n)| (r.to_string(), n))
            .collect();
    let bad = crate::stock_list_violations(&stock, &found);
    let who: Vec<&str> = bad.iter().map(|b| b.split('：').next().unwrap()).collect();
    assert_eq!(
        who,
        ["a.rs", "b.rs", "new.rs", "gone.rs"],
        "名单对账判错了（a.rs 变多 · b.rs 变少没改实数 · new.rs 名单外 · gone.rs 已清该删行，四样都该红）：{bad:?}"
    );
    let now: std::collections::BTreeMap<String, usize> = [("a.rs", 2), ("b.rs", 1), ("new.rs", 1)]
        .into_iter()
        .map(|(r, n)| (r.to_string(), n))
        .collect();
    let grown = crate::stock_list_grown_past_baseline(&now, &stock);
    let who: Vec<&str> = grown
        .iter()
        .map(|b| b.split('：').next().unwrap())
        .collect();
    assert_eq!(
        who,
        ["a.rs", "new.rs"],
        "对基线判错了（a.rs 比基线大 · new.rs 基线上没有，该红；b.rs 变少放过）：{grown:?}"
    );
}

/// 量具目录（仓根相对）。
const EVIDENCE_DIR: &str = "tests/evidence/";

/// 第四张网：点名量具的地方。两形，网眼拆两段、运行期拼。
/// - 带目录：`tests/evidence/<文件>`，全仓都扫；
/// - 不带目录：量具目录里的文件互相点名用的短名（大写打头、带连字符、带后缀；前面带半截目录也算），只在量具目录里扫。
fn evidence_pointer_eyes() -> (Regex, Regex) {
    let full = format!(r"{}{}(?P<name>[A-Za-z0-9_.-]+)", "tests/evi", "dence/");
    let bare = format!(
        r"(?:^|[^A-Za-z0-9_.-])(?P<name>[A-Z][A-Za-z0-9]*(?:-[\p{{Han}}A-Za-z0-9]+)+\.(?:py|sh|ps1|mjs|ts|rs|json|tsv|{}))\b",
        "md"
    );
    (
        Regex::new(&full).expect("带目录网眼"),
        Regex::new(&bare).expect("短名网眼"),
    )
}

/// 一行里点名、却不在仓里的量具（名字列表）。`evidence` = 量具目录里跟踪着的文件名；
/// `basenames` = 全仓跟踪着的文件名（短名点到仓里别处的文档也算在）；`in_evidence` = 这一行是否住量具目录。
fn dangling_evidence_names(
    eyes: &(Regex, Regex),
    evidence: &BTreeSet<String>,
    basenames: &BTreeSet<String>,
    in_evidence: bool,
    line: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    for c in eyes.0.captures_iter(line) {
        let name = c["name"].trim_end_matches('.');
        if !name.is_empty() && !evidence.contains(name) {
            out.push(format!("{}{name}", EVIDENCE_DIR));
        }
    }
    if in_evidence {
        for c in eyes.1.captures_iter(line) {
            let name = &c["name"];
            let full = format!("{}{name}", EVIDENCE_DIR);
            if !basenames.contains(name) && !out.contains(&full) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// 量具挪出仓之后，仓里不许还指着已经不在的量具：点名的都得在（命中集 == ∅）。
#[test]
fn every_named_evidence_file_is_in_the_repo() {
    let texts = tracked_texts(&repo());
    let evidence: BTreeSet<String> = texts
        .iter()
        .filter_map(|(rel, _)| rel.strip_prefix(EVIDENCE_DIR))
        .map(str::to_string)
        .collect();
    assert!(
        texts.len() > 500 && evidence.len() > 10,
        "人群 {} 份、量具 {} 份 —— `git ls-files` 口径坏了，零命中不作数",
        texts.len(),
        evidence.len()
    );
    let basenames: BTreeSet<String> = texts
        .iter()
        .map(|(rel, _)| rel.rsplit('/').next().unwrap_or(rel).to_string())
        .collect();
    let eyes = evidence_pointer_eyes();
    let mut hits = Vec::new();
    for (rel, text) in texts {
        let in_evidence = rel.starts_with(EVIDENCE_DIR);
        for (i, line) in text.lines().enumerate() {
            for name in dangling_evidence_names(&eyes, &evidence, &basenames, in_evidence, line) {
                hits.push(format!("{rel}:{}: {name}", i + 1));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "仓里有 {} 处点名了不在仓里的量具：只是出处的删掉，承载理由的换成就地一句话。\n{}",
        hits.len(),
        hits.join("\n")
    );
}

/// 合成夹具：点到不在的量具必须抓到，点到在的、目录本身、通配、别处的文档必须放过（行号集相等）。
#[test]
fn the_evidence_net_catches_missing_files_and_spares_present_ones() {
    let eyes = evidence_pointer_eyes();
    let evidence: BTreeSet<String> = ["CP-copy-judges.py", "README.md"].map(String::from).into();
    let basenames: BTreeSet<String> = ["CP-copy-judges.py", "README.md", "IPC-COMMANDS.md"]
        .map(String::from)
        .into();
    let dir = format!("tests/evi{}", "dence/");
    let cases: [(bool, String); 10] = [
        (false, format!("// 量具 `{dir}Q-R1-gone.py`")), // 1 ✔ 不在
        (false, format!("// 量具 `{dir}CP-copy-judges.py`。")), // 2 ✘ 在（句末标点不算名字）
        (false, format!("// 本目录 `{dir}` 被排除")),    // 3 ✘ 目录本身
        (false, format!("// `{dir}*.sh` 纳进 shellcheck")), // 4 ✘ 通配
        (true, format!("口径同 `{}-ruler.py`", "Q-R9")), // 5 ✔ 量具目录里的短名，不在
        (true, format!("命令住 `{}-readings.md §1`", "S9")), // 6 ✔ 短名点 .md，仓里没有
        (true, format!("见 `{}-COMMANDS.md`", "IPC")),   // 7 ✘ 仓里别处有
        (false, format!("口径同 `{}-ruler.py`", "Q-R9")), // 8 ✘ 量具目录外不扫短名
        (true, format!("口径同 `evidence/{}-ruler.py`", "Q-R9")), // 9 ✔ 带半截目录的短名
        (true, format!("读数在 `{}-发版读数.{} § 1`", "Q-R9", "md")), // 10 ✔ 名字里带汉字
    ];
    let got: BTreeSet<usize> = cases
        .iter()
        .enumerate()
        .filter(|(_, (inside, l))| {
            !dangling_evidence_names(&eyes, &evidence, &basenames, *inside, l).is_empty()
        })
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(
        got,
        BTreeSet::from([1, 5, 6, 9, 10]),
        "量具网在合成夹具上抓到的行 ≠ 标定（该抓 1、5、6、9、10）—— 网坏了，全仓那条零命中不作数"
    );
}
