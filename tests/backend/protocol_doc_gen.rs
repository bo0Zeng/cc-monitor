//! 协议参考从代码生成，按功能分份：`src/doc/IPC-COMMANDS.md`（帧 · 帧里的类型 · 协议级码 · 命令目录 · CLI 子命令 · 两个前端共同读取的冻结字段）＋
//! 常驻 `ccm` 那一份 `src/shared/ccm/SKILL.md` 里「信封与协议级码」那一段（段外手写）＋
//! `src/shared/ccm/<功能>.md`（那个功能登的命令，照 `registry::FEATURES` 一功能一份）。帧与出参读源码里的 serde 类型（字段说明取 `///` 第一句），
//! 命令读各功能的 `Feature.commands`（一句话 · 入参与回包的类型 · 码 · 档位），CLI 子命令读列全部命令的那个口（`stream::catalog`：派生的那一面 ＋ `stream::oneshot::all()`）。
//!
//! 判据：重新生成 == 仓里那几份（逐份比、一起红）；改了帧字段 / 命令登记之后红是预期的，对过现打的那份后 `bash tests/scripts/bless-golden.sh` 拷回。
//! 另几条钉生成器照线上形写：金样帧逐格在帧表里 · 「做不到」照填 hello 的判定 · 写法与信封 · 装出去的那几份不链仓里的路径 · 冻结面照两张表。
//! `SKILL.md` 另有两段别处打（功能地图 `skill_map_tests` · 命令全集 `catalog_tests`），各打各的段、现打的那份各落一次：都红时重打 · 拷回要走两趟。

use crate::stream::inbound::registry::FEATURES;
use crate::wire::spec::{CommandSpec, Feature};
use std::fmt::Write as _;

const OUT: &str = "src/doc/IPC-COMMANDS.md";

/// 一个功能的命令参考住哪（仓根相对）：ccm 的参考文件。
pub(crate) fn feature_doc(feature: &str) -> String {
    format!("src/shared/ccm/{feature}.md")
}

/// 带「几条命令的出入参类型」那一节的功能（那几条命令都登在它名下）。
const ONESHOT_TYPES_IN: &str = "sessions";

/// 协议级错误码：与命令无关、只有 `stream/inbound/` 发得出（`protocol_doc_guard` 的 R4 钉「控制层零命中」）。
pub(crate) const PROTOCOL_CODES: &[(&str, &str)] = &[
    (
        "bad_request",
        "该行不是合法的请求信封 JSON（无法得知 `id` 时返回空字符串）",
    ),
    ("line_too_long", "单行超过 1 MiB，整行丢弃"),
    ("unknown_command", "`cmd` 不在本后端的命令表中"),
    ("duplicate_id", "相同 `id` 的命令仍在运行"),
    ("handler_panicked", "处理器内部发生 panic（进程继续运行）"),
    (
        "not_cancellable",
        "`cancel` 指向一条阻塞类命令：该命令开始执行后无法取消，需等待它自身的响应",
    ),
    ("shutting_down", "后端正在关闭，新到达的阻塞类命令不会执行"),
    (
        "local_only",
        "该命令只写本端独有的文件，经中继从其他机器转发来的连接上不会执行",
    ),
    (
        "feature_off",
        "该命令已编译进后端，但本机关闭了登记它的插件（插件开关）；错误信息中给出插件名",
    ),
];

// ───────────────────────────── 源码里的 serde 类型 ─────────────────────────────

/// 一个成员（字段 / 变体）：文档注释 · 属性 · 头（`name: Type` 或 `Variant`）· 花括号里的内容。
#[derive(Debug, Default)]
struct Member {
    docs: Vec<String>,
    attrs: Vec<String>,
    head: String,
    inner: Option<String>,
}

/// 词法器认的 Rust 记号：文档注释 · 行注释 · 属性开头（是语法记号，不是要钉的事实；`///` 先于 `//` 认）。
const DOC_LINE: &str = "///";
const LINE_COMMENT: &str = "//";
const ATTR_OPEN: &str = "#[";

/// 从 `at`（指向某个开括号）起找配对的收括号，返回它的下标。跳过字符串字面量。
fn close_of(s: &[u8], at: usize) -> usize {
    let (open, close) = match s[at] {
        b'{' => (b'{', b'}'),
        b'[' => (b'[', b']'),
        b'(' => (b'(', b')'),
        _ => panic!("close_of 不在开括号上"),
    };
    let mut depth = 0i32;
    let mut i = at;
    while i < s.len() {
        match s[i] {
            b'"' => {
                i += 1;
                while i < s.len() && s[i] != b'"' {
                    if s[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    panic!("括号没收尾");
}

/// 把一段成员列表（结构体字段 / 枚举变体）拆成 [`Member`]。
fn members(body: &str) -> Vec<Member> {
    let b = body.as_bytes();
    let mut out = Vec::new();
    let mut cur = Member::default();
    let mut i = 0;
    while i < b.len() {
        let rest = &body[i..];
        if b[i].is_ascii_whitespace() || b[i] == b',' {
            i += 1;
        } else if let Some(doc) = rest.strip_prefix(DOC_LINE) {
            let end = doc.find('\n').unwrap_or(doc.len());
            let line = doc[..end].strip_prefix(' ').unwrap_or(&doc[..end]);
            cur.docs.push(line.trim_end().to_string());
            i += 3 + end;
        } else if let Some(c) = rest.strip_prefix(LINE_COMMENT) {
            i += 2 + c.find('\n').unwrap_or(c.len());
        } else if rest.strip_prefix(ATTR_OPEN).is_some() {
            let end = close_of(b, i + 1);
            cur.attrs.push(body[i + 2..end].to_string());
            i = end + 1;
        } else {
            // 头：读到顶层的 `,` / `{` / 结尾（泛型里的逗号按尖括号深度跳过）。
            let mut j = i;
            let mut angle = 0i32;
            while j < b.len() {
                match b[j] {
                    b'<' => angle += 1,
                    b'>' if j > 0 && b[j - 1] != b'-' && b[j - 1] != b'=' => angle -= 1,
                    b'(' | b'[' => j = close_of(b, j),
                    b',' if angle == 0 => break,
                    b'{' if angle == 0 => break,
                    _ => {}
                }
                j += 1;
            }
            cur.head = body[i..j].trim().to_string();
            if j < b.len() && b[j] == b'{' {
                let end = close_of(b, j);
                cur.inner = Some(body[j + 1..end].to_string());
                j = end + 1;
            }
            out.push(std::mem::take(&mut cur));
            i = j;
        }
    }
    out
}

/// 去掉打头的可见性（`pub` / `pub(crate)` / `pub(super)`）。
fn unpub(s: &str) -> &str {
    let s = s.trim_start();
    let Some(rest) = s.strip_prefix("pub") else {
        return s;
    };
    match rest.strip_prefix('(') {
        Some(r) => r.split_once(')').map_or(s, |(_, after)| after.trim_start()),
        None => rest.trim_start(),
    }
}

/// 一个顶层类型：`struct X { … }` / `enum X { … }`（可见性不论），连同它前面的文档注释与属性。
struct TypeDef {
    name: String,
    is_enum: bool,
    docs: Vec<String>,
    attrs: Vec<String>,
    body: String,
}

fn type_defs(src: &str) -> Vec<TypeDef> {
    let mut out = Vec::new();
    for top in members_top(src) {
        // 不出模块的（私有的解码零件）不进参考。
        if !top.head.starts_with("pub") {
            continue;
        }
        let h = unpub(top.head.as_str());
        let (is_enum, rest) = if let Some(r) = h.strip_prefix("enum ") {
            (true, r)
        } else if let Some(r) = h.strip_prefix("struct ") {
            (false, r)
        } else {
            continue;
        };
        let Some(body) = top.inner else { continue };
        out.push(TypeDef {
            name: rest
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or("")
                .to_string(),
            is_enum,
            docs: top.docs,
            attrs: top.attrs,
            body,
        });
    }
    out
}

/// 顶层只关心 `pub struct` / `pub enum` 带花括号体的那些；其余条目（fn · impl · const …）整块跳过。
fn members_top(src: &str) -> Vec<Member> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut docs: Vec<String> = Vec::new();
    let mut attrs: Vec<String> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let rest = &src[i..];
        let eol = rest.find('\n').unwrap_or(rest.len());
        let line = rest[..eol].trim_start();
        if let Some(doc) = line.strip_prefix(DOC_LINE) {
            let t = doc.strip_prefix(' ').unwrap_or(doc);
            docs.push(t.trim_end().to_string());
            i += eol + 1;
        } else if line.strip_prefix(ATTR_OPEN).is_some() {
            let at = i + (eol - line.len());
            let end = close_of(b, at + 1);
            attrs.push(src[at + 2..end].to_string());
            i = end + 1;
        } else if ["struct ", "enum "]
            .iter()
            .any(|kw| unpub(line).strip_prefix(kw).is_some())
        {
            // 从关键字起找（`pub(crate)` 里的括号不算）。
            let kw_at = (eol - line.len()) + (line.len() - unpub(line).len());
            let head_end = rest[kw_at..]
                .find(['{', ';', '('])
                .map_or(rest.len(), |k| kw_at + k);
            let head = rest[..head_end].trim().to_string();
            if rest.as_bytes().get(head_end) == Some(&b'{') {
                let end = close_of(b, i + head_end);
                out.push(Member {
                    docs: std::mem::take(&mut docs),
                    attrs: std::mem::take(&mut attrs),
                    head,
                    inner: Some(src[i + head_end + 1..end].to_string()),
                });
                i = end + 1;
            } else {
                docs.clear();
                attrs.clear();
                i += eol + 1;
            }
        } else {
            if !line.is_empty() && line.strip_prefix(LINE_COMMENT).is_none() {
                docs.clear();
                attrs.clear();
            }
            i += eol + 1;
        }
    }
    out
}

/// 文档注释的第一句：第一段里到第一个句号为止（反引号里的不算），去掉来历标记（打头的工单号 · `〔…〕`）与 rustdoc 链接括号。
fn first_sentence(docs: &[String]) -> String {
    let para: Vec<&str> = docs
        .iter()
        .map(|s| s.trim())
        .skip_while(|s| s.is_empty())
        .take_while(|s| !s.is_empty() && !s.starts_with('#'))
        .collect();
    let mut joined = String::new();
    for line in &para {
        let cjk_seam = joined.chars().last().is_some_and(|c| !c.is_ascii())
            && line.chars().next().is_some_and(|c| !c.is_ascii());
        if !joined.is_empty() && !cjk_seam {
            joined.push(' ');
        }
        joined.push_str(line);
    }
    let mut out = String::new();
    let mut in_code = false;
    let chars: Vec<char> = joined.chars().collect();
    for (k, &ch) in chars.iter().enumerate() {
        if ch == '`' {
            in_code = !in_code;
        }
        if !in_code && (ch == '。' || (ch == '.' && chars.get(k + 1).is_none_or(|c| *c == ' '))) {
            break;
        }
        out.push(ch);
    }
    tidy(&out)
}

/// 去来历标记：`〔…〕` 整段 · 打头的「工单号（…）：」· rustdoc 的 `[`X`]` 链接括号 · 落单的 `**`。
fn tidy(s: &str) -> String {
    let mut t = String::new();
    let mut depth = 0;
    for ch in s.chars() {
        match ch {
            '〔' => depth += 1,
            '〕' if depth > 0 => depth -= 1,
            _ if depth == 0 => t.push(ch),
            _ => {}
        }
    }
    let mut t = t.trim().to_string();
    if let Some(k) = t.find('：') {
        let head = &t[..k];
        let mut paren = 0;
        let tag_like = !head.is_empty()
            && head.chars().all(|c| {
                match c {
                    '（' | '(' => paren += 1,
                    '）' | ')' => paren -= 1,
                    _ => {}
                }
                paren > 0
                    || matches!(
                        c,
                        '（' | '）'
                            | '('
                            | ')'
                            | '`'
                            | '*'
                            | ' '
                            | '-'
                            | '_'
                            | '#'
                            | '/'
                            | '②'
                            | '③'
                            | '①'
                    )
                    || c.is_ascii_alphanumeric()
            });
        if tag_like {
            t = t[k + '：'.len_utf8()..].trim().to_string();
        }
    }
    let t = t.replace("[`", "`").replace("`]", "`");
    let t = if t.split("**").count().is_multiple_of(2) {
        t.replace("**", "")
    } else {
        t
    };
    t.trim()
        .trim_end_matches(['，', '；', ',', ';'])
        .replace('|', "\\|")
}

fn has_attr(attrs: &[String], needle: &str) -> bool {
    attrs.iter().any(|a| a.contains(needle))
}

/// 按 `rename_all` 换形（变体名是 UpperCamel，字段名是 snake）。
fn renamed(name: &str, rule: Option<&str>) -> String {
    match rule {
        Some("snake_case") => snake(name),
        Some("lowercase") => name.to_lowercase(),
        Some("kebab-case") => snake(name).replace('_', "-"),
        Some("camelCase") if name.contains('_') => camel_of(name),
        Some("camelCase") => {
            let mut c = name.chars();
            c.next()
                .map(|f| f.to_lowercase().chain(c).collect())
                .unwrap_or_default()
        }
        Some("SCREAMING_SNAKE_CASE") => snake(name).to_uppercase(),
        _ => name.to_string(),
    }
}

/// 一个属性串里 `key = "值"` 的值。
fn attr_value<'a>(attrs: &'a [String], key: &str) -> Option<&'a str> {
    let pat = format!("{key} = \"");
    attrs.iter().find_map(|a| {
        a.split(pat.as_str())
            .nth(1)
            .and_then(|r| r.split('"').next())
    })
}

/// 字段名 / 变体名 → snake_case。
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (k, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if k > 0 {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn camel_of(name: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for ch in name.chars() {
        if ch == '_' {
            up = true;
        } else if up {
            out.extend(ch.to_uppercase());
            up = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// 类型写成读者认得的样子；第二个值 = 它是不是可缺的（`Option`）。
fn wire_type(ty: &str) -> (String, bool) {
    let ty = ty.trim();
    if let Some(inner) = ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
        return (wire_type(inner).0, true);
    }
    if let Some(inner) = ty.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>')) {
        return (format!("[{}]", wire_type(inner).0), false);
    }
    let last = ty.rsplit("::").next().unwrap_or(ty);
    if let Some(kv) = last
        .strip_prefix("BTreeMap<")
        .or_else(|| last.strip_prefix("HashMap<"))
        .and_then(|t| t.strip_suffix('>'))
    {
        let (k, v) = kv.split_once(',').unwrap_or((kv, ""));
        return (format!("{{{}: {}}}", wire_type(k).0, wire_type(v).0), false);
    }
    let t = match last {
        // `Tz`：线上是 IANA 名那一串（请求信封的 `tz`）。
        "String" | "PathBuf" | "Tz" => "string".to_string(),
        t if t.starts_with('&') && t.ends_with("str") => "string".to_string(),
        "u8" | "u16" | "u32" | "u64" | "usize" | "i32" | "i64" | "f64" => "number".to_string(),
        "bool" => "bool".to_string(),
        "Value" => "JSON".to_string(),
        other => other.to_string(),
    };
    (t, false)
}

/// `serde(…)` 属性里的那几个词（`flatten` · `skip` · `default` …，带值的只取键前那一截）。
fn serde_words(attrs: &[String]) -> Vec<String> {
    attrs
        .iter()
        .filter_map(|a| a.strip_prefix("serde(").and_then(|a| a.strip_suffix(')')))
        .flat_map(|a| {
            a.split(',')
                .map(|t| t.split('=').next().unwrap_or("").trim().to_string())
        })
        .collect()
}

/// 一组字段（结构体体 / 结构体变体体）的表行。`skip(serializing)` 的不上线、不出；`flatten` 的格把那个类型的格铺进来（类型从 `types` 里找，找不到 ⇒ 红）。
fn field_rows(body: &str, rule: Option<&str>, types: &[TypeDef]) -> Vec<String> {
    let mut rows = Vec::new();
    for m in members(body) {
        let words = serde_words(&m.attrs);
        if words.iter().any(|w| w == "skip" || w == "skip_serializing") {
            continue;
        }
        let head = m
            .head
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub ");
        let Some((name, ty)) = head.split_once(':') else {
            continue;
        };
        if words.iter().any(|w| w == "flatten") {
            let inner = wire_type(ty).0;
            let t = types
                .iter()
                .find(|t| t.name == inner)
                .unwrap_or_else(|| panic!("平铺的 `{inner}` 不在这一份类型里 —— 铺不出它的格"));
            if t.is_enum {
                // 平铺的是带标签的枚举（`live_card` 的 `op`）：标签与那一臂的格都在父对象上，逐臂一行。
                for (key, fields, doc) in arms(t) {
                    let fields = if fields.is_empty() {
                        "—".to_string()
                    } else {
                        format!("带 {fields}")
                    };
                    rows.push(format!("| {key} | {fields} | {doc} |"));
                }
            } else {
                rows.extend(field_rows(
                    &t.body,
                    attr_value(&t.attrs, "rename_all"),
                    types,
                ));
            }
            continue;
        }
        let wire = m
            .attrs
            .iter()
            .find_map(|a| {
                a.split("rename = \"")
                    .nth(1)
                    .and_then(|r| r.split('"').next())
            })
            .map(str::to_string)
            .unwrap_or_else(|| renamed(name.trim(), rule));
        let (t, opt) = wire_type(ty);
        let opt = opt || has_attr(&m.attrs, "skip_serializing_if") || has_attr(&m.attrs, "default");
        rows.push(format!(
            "| `{}` | {}{} | {} |",
            wire,
            t,
            if opt { "?" } else { "" },
            first_sentence(&m.docs)
        ));
    }
    rows
}

/// 一组字段写成表（[`field_rows`]）；一格都没有 ⇒「（无字段）」。
fn field_table(out: &mut String, body: &str, rule: Option<&str>, types: &[TypeDef]) -> usize {
    let rows = field_rows(body, rule, types);
    if rows.is_empty() {
        out.push_str("（无字段）\n");
        return 0;
    }
    out.push_str("| 字段 | 类型 | 说明 |\n|---|---|---|\n");
    for r in &rows {
        out.push_str(r);
        out.push('\n');
    }
    rows.len()
}

/// 一个源文件里上线的那几个类型（derive / impl 了 `Serialize` 或 `Deserialize` 的）。
fn wire_types(src: &str) -> Vec<TypeDef> {
    type_defs(src)
        .into_iter()
        .filter(|t| {
            has_attr(&t.attrs, "Serialize")
                || has_attr(&t.attrs, "Deserialize")
                || src.contains(&format!("impl Serialize for {}", t.name))
        })
        .collect()
}

fn render_type(out: &mut String, t: &TypeDef, src: &str, types: &[TypeDef]) {
    let _ = writeln!(out, "#### `{}`\n", t.name);
    let doc = first_sentence(&t.docs);
    if !doc.is_empty() {
        let _ = writeln!(out, "{doc}。\n");
    }
    if src.contains(&format!("impl Serialize for {}", t.name)) {
        out.push_str("（手写序列化，结构见上一句说明。）\n\n");
        return;
    }
    if t.is_enum {
        out.push_str(&enum_lines(t));
        out.push_str("\n\n");
    } else {
        field_table(out, &t.body, attr_value(&t.attrs, "rename_all"), types);
        out.push('\n');
    }
}

/// 一个枚举逐臂一行：带标签的（`tag = "…"`）写成「`标签: "值"`，带 那一臂的格」，不带的写成「`值`」。
fn enum_lines(t: &TypeDef) -> String {
    let mut lines = Vec::new();
    for (key, fields, d) in arms(t) {
        let mut line = format!("- {key}");
        if !fields.is_empty() {
            let _ = write!(line, "，带 {fields}");
        }
        if !d.is_empty() {
            let _ = write!(line, " —— {d}");
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// 一个枚举的各臂：（键：带标签的「`标签: "值"`」· 不带的「`值`」, 那一臂的格（[`inline_fields`]）, 那一臂的第一句）。
fn arms(t: &TypeDef) -> Vec<(String, String, String)> {
    let rule = attr_value(&t.attrs, "rename_all");
    let tag = attr_value(&t.attrs, "tag");
    members(&t.body)
        .iter()
        .map(|m| {
            let v = m.head.split(['(', ' ', '{']).next().unwrap_or("");
            let w = attr_value(&m.attrs, "rename")
                .map(str::to_string)
                .unwrap_or_else(|| renamed(v, rule));
            let key = match tag {
                Some(tag) => format!("`{tag}: \"{w}\"`"),
                None => format!("`{w}`"),
            };
            let fields = m.inner.as_deref().map(inline_fields).unwrap_or_default();
            (key, fields, first_sentence(&m.docs))
        })
        .collect()
}

/// 结构体变体的字段写成一行：`bytes` number · `sha256` string?（不上线的不出，改名的照线上名）。
fn inline_fields(body: &str) -> String {
    members(body)
        .iter()
        .filter_map(|m| {
            let words = serde_words(&m.attrs);
            if words.iter().any(|w| w == "skip" || w == "skip_serializing") {
                return None;
            }
            let (name, ty) = m.head.trim_start_matches("pub ").split_once(':')?;
            let wire = attr_value(&m.attrs, "rename")
                .map_or_else(|| name.trim().to_string(), str::to_string);
            let (t, opt) = wire_type(ty);
            let opt =
                opt || has_attr(&m.attrs, "skip_serializing_if") || has_attr(&m.attrs, "default");
            Some(format!("`{wire}` {t}{}", if opt { "?" } else { "" }))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

// ───────────────────────────── 渲染 ─────────────────────────────

fn read(rel: &str) -> String {
    std::fs::read_to_string(guard_core::addr::backend_src_root().join(rel))
        .unwrap_or_else(|e| panic!("读不到 {rel}：{e}"))
}

/// 帧定义里 `pub use crate::<模块>::<类型>;` · `pub use cmd_wire::<模块>::{<类型>, …};` 引进来的线上类型（类型住在别处、帧面只引用它）：
/// 就地换成那份类型定义的原文（连着它的文档与属性），于是它在参考里的位置与写在帧定义里时一样。
/// 住 `cmd-wire` 的那几样：TS 派生的条件写成多行的 `cfg_attr(any(test, feature = "ts"), …)`，先收成一行的 `cfg_attr(test, …)`（同后端里的写法）再取。
fn inline_reexports(src: &str) -> String {
    let mut out = String::new();
    for line in src.lines() {
        let home_of: fn(&str) -> std::path::PathBuf;
        let rest = if let Some(r) = line.trim().strip_prefix("pub use crate::") {
            home_of = crate_file;
            r
        } else if let Some(r) = line.trim().strip_prefix("pub use cmd_wire::") {
            home_of = cmd_wire_file;
            r
        } else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let Some((module, names)) = rest.strip_suffix(';').and_then(|r| r.rsplit_once("::")) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let names: Vec<&str> = names
            .trim_matches(|c| c == '{' || c == '}')
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        let path = home_of(module);
        let home = one_line_attrs(
            &std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("读不到 `{module}` 的源码（{}）：{e}", path.display())),
        );
        let lines: Vec<&str> = home.lines().collect();
        // 引用那一行自己的文档（就在它上面）不进参考：换成定义原文里的那一段。
        while out.ends_with("\n")
            && out
                .trim_end_matches('\n')
                .lines()
                .last()
                .is_some_and(|l| l.trim_start().starts_with("///"))
        {
            let keep = out.trim_end_matches('\n').rfind('\n').map_or(0, |i| i + 1);
            out.truncate(keep);
        }
        for (k, name) in names.iter().enumerate() {
            if k > 0 {
                out.push('\n');
            }
            let head = lines
                .iter()
                .position(|l| {
                    l.starts_with(&format!("pub struct {name} "))
                        || l.starts_with(&format!("pub enum {name} "))
                })
                .unwrap_or_else(|| panic!("`{module}` 里没有 `{name}` 的定义"));
            let mut from = head;
            while from > 0
                && (lines[from - 1].starts_with("///") || lines[from - 1].starts_with("#["))
            {
                from -= 1;
            }
            let to = head
                + lines[head..]
                    .iter()
                    .position(|l| *l == "}")
                    .expect("定义没收尾");
            for l in &lines[from..=to] {
                out.push_str(l);
                out.push('\n');
            }
        }
    }
    out
}

/// `crate::<模块>` 的源码文件（`<模块>/mod.rs` 或 `<模块>.rs`）。
fn crate_file(module: &str) -> std::path::PathBuf {
    let file = module.replace("::", "/");
    let dir = guard_core::addr::backend_src_root().join(format!("{file}/mod.rs"));
    if dir.is_file() {
        dir
    } else {
        guard_core::addr::backend_src_root().join(format!("{file}.rs"))
    }
}

/// `cmd_wire::<模块>` 的源码文件。
fn cmd_wire_file(module: &str) -> std::path::PathBuf {
    guard_core::addr::backend_src_root().join(format!(
        "../common/cmd-wire/src/{}.rs",
        module.replace("::", "/")
    ))
}

/// `#[cfg_attr(\n    any(test, feature = "ts"),\n    ts(…)\n)]` ⇒ `#[cfg_attr(test, ts(…))]`；单行的 `any(test, feature = "ts")` 同样换成 `test`。
fn one_line_attrs(src: &str) -> String {
    let mut out = String::new();
    let mut open: Option<String> = None;
    for line in src.lines() {
        if let Some(acc) = open.as_mut() {
            let part = line.trim();
            if part == ")]" {
                let joined = acc.replace("any(test, feature = \"ts\"),", "test,");
                out.push_str(&format!(
                    "#[cfg_attr({})]\n",
                    joined.trim_end_matches(',').trim()
                ));
                open = None;
            } else {
                acc.push_str(part);
                acc.push(' ');
            }
            continue;
        }
        if line == "#[cfg_attr(" {
            open = Some(String::new());
            continue;
        }
        out.push_str(&line.replace("any(test, feature = \"ts\")", "test"));
        out.push('\n');
    }
    out
}

fn frames(out: &mut String) {
    // 帧的形状住 `cmd-wire` 那一份（`frame.rs`）；信封与别的零件住 `wire/mod.rs`（它对 `frame` 的那几行引用不再内联，整份在前面）。
    let wire: String = read("wire/mod.rs")
        .lines()
        .filter(|l| !l.starts_with("pub use cmd_wire::frame::"))
        .map(|l| format!("{l}\n"))
        .collect();
    // 记录那一格是类型参数（后端写的是 `Record`）。
    let frame_src = std::fs::read_to_string(cmd_wire_file("frame"))
        .expect("读不到 cmd-wire 的帧")
        .replace("Option<R>", "Option<Record>");
    let src = format!(
        "{}\n{}",
        one_line_attrs(&frame_src),
        inline_reexports(&wire)
    );
    let types = wire_types(&src);
    let frame = types
        .iter()
        .find(|t| t.name == "Frame")
        .expect("帧那一份里没有 `Frame`");
    // 每种帧一个具名结构（`Hello(Hello)`）：字段与那一句取那个结构的。
    let body_of = |head: &str| -> Option<&TypeDef> {
        let inner = head.split_once('(')?.1.split(['<', ')']).next()?;
        types.iter().find(|t| t.name == inner)
    };
    let bodies: Vec<String> = members(&frame.body)
        .iter()
        .filter_map(|v| body_of(&v.head).map(|t| t.name.clone()))
        .collect();
    out.push_str("## 1. 出方向帧\n\n每一帧是一行 JSON，`kind` 为下面的小标题。`?` 表示可省略（省略即不含该字段，而不是 `null`）。\n\n");
    let mut n = 0;
    for v in members(&frame.body) {
        let name = v
            .head
            .split(['{', ' ', '('])
            .next()
            .unwrap_or("")
            .to_string();
        let _ = writeln!(out, "### `{}`\n", snake(&name));
        let ty = body_of(&v.head);
        let doc = first_sentence(ty.map_or(&v.docs, |t| &t.docs));
        if !doc.is_empty() {
            let _ = writeln!(out, "{doc}。\n");
        }
        match ty {
            // 帧体是带标签的枚举（`changed` · `relayed`）：逐臂一行。
            Some(t) if t.is_enum => {
                out.push_str(&enum_lines(t));
                out.push('\n');
            }
            Some(t) => {
                field_table(out, &t.body, attr_value(&t.attrs, "rename_all"), &types);
            }
            None => out.push_str("（无字段）\n"),
        }
        out.push('\n');
        n += 1;
    }
    assert!(n >= 20, "只切出 {n} 种帧 —— 解析坏了");

    out.push_str("## 2. 信封与帧中用到的类型\n\n");
    for t in types
        .iter()
        .filter(|t| t.name != "Frame" && !bodies.contains(&t.name))
    {
        render_type(out, t, &src, &types);
    }
}

fn protocol_codes(out: &mut String) {
    out.push_str("## 3. 协议级错误码\n\n与具体命令无关；命令自身的错误码列在各命令下。\n\n| 错误码 | 触发条件 |\n|---|---|\n");
    for (c, why) in PROTOCOL_CODES {
        let _ = writeln!(out, "| `{c}` | {why} |");
    }
    out.push('\n');
}

/// 命令那一行「怎么跑」：收不收载荷 · 撤不撤得动 · CLI 面 · 依赖什么。
fn traits_of(spec: &CommandSpec) -> String {
    let mut t = Vec::new();
    t.push(
        if spec.takes_input {
            "接受 `args`"
        } else {
            "不接受 `args`"
        }
        .to_string(),
    );
    t.push(
        if spec.run.on_frame_arm() {
            "在连接内直接完成"
        } else if spec.run.blocking() {
            "不可取消（阻塞类，`cancel` 返回 `not_cancellable`）"
        } else {
            "可取消"
        }
        .to_string(),
    );
    if let Some(cap) = crate::stream::inbound::cap_of(spec.name) {
        t.push(format!(
            "总期限上限 {} 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 {} 秒）",
            cap.shown_secs(),
            crate::stream::inbound::MARGIN_MS / 1000
        ));
    }
    let places = spec.places;
    if !places.is_empty() {
        let at: Vec<String> = places
            .iter()
            .map(|(at, p)| {
                if at.is_empty() {
                    format!("整个响应为 `{p}`")
                } else {
                    format!("`{at}` 为 `{p}`")
                }
            })
            .collect();
        t.push(format!("接受 `view`（{}）", at.join("，")));
    }
    if crate::stream::cli::cli_exposed(spec) {
        t.push(format!(
            "CLI：`ccm -- {}`",
            crate::wire::cli_words::cli_flag(spec.name)
        ));
    } else {
        t.push("仅在流上可用".to_string());
    }
    t.extend(gaps_of(spec));
    if let Some(w) = write_of(spec) {
        t.push(w);
    }
    t.join(" · ")
}

/// 这条命令在哪种机器上做不到、hello `unavailable` 列不列它：照生产填 hello 的那几个函数现算（不另判一遍）。
fn gaps_of(spec: &CommandSpec) -> Vec<String> {
    use crate::stream::inbound::{
        hosted_gaps, unavailable_from, unix_mode_unavailable, HOSTED_ARM,
    };
    use crate::wire::{NO_TMUX, NO_UNIX_MODE};
    let listed = |gaps: Vec<crate::wire::Unavailable>| gaps.iter().any(|g| g.command == spec.name);
    let mut t = Vec::new();
    if listed(unavailable_from(Some(false))) {
        t.push(format!(
            "在没有 tmux 的机器上不可用（hello 的 `unavailable` 列出该命令，错误码 `{NO_TMUX}`）"
        ));
    } else if spec.codes.contains(&NO_TMUX) && HOSTED_ARM.contains(&spec.name) {
        t.push(format!(
            "操作 tmux 终端时需要 tmux（否则返回 `{NO_TMUX}`）；托管终端不受影响，hello 的 `unavailable` 不含该命令"
        ));
    }
    if listed(unix_mode_unavailable(false)) {
        t.push(format!(
            "在没有 unix 权限位的机器上不可用（hello 的 `unavailable` 列出该命令，错误码 `{NO_UNIX_MODE}`）"
        ));
    }
    // 托管那一形要的程序一样都没有（空 PATH）⇒ 报了码的那一形，它那个功能里声明了这个码的命令。
    for g in hosted_gaps(FEATURES, Some(std::ffi::OsStr::new(""))) {
        if g.command == spec.name {
            let home = FEATURES
                .iter()
                .find(|f| f.commands.iter().any(|c| c.name == spec.name))
                .map_or("", |f| f.name);
            t.push(format!(
                "目标机器缺少 `{home}` 托管终端所需的程序时不可用（hello 的 `unavailable` 列出该命令，错误码 `{}`）",
                g.code
            ));
        }
    }
    t
}

/// 登记的写法（`CommandSpec.write`）：再发一次有没有害、结局不明时怎么办。
fn write_of(spec: &CommandSpec) -> Option<String> {
    use crate::wire::spec::Write;
    Some(match spec.write? {
        Write::Read => "写入语义：只读（幂等，可安全重试）".to_string(),
        Write::Target => "写入语义：幂等（重复执行结果相同，可安全重试）".to_string(),
        Write::Cas(f) => {
            format!("写入语义：条件写入（请求参数 `{f}` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）")
        }
        Write::Keyed(f) => {
            format!("写入语义：带幂等键（请求参数 `{f}` 是发起方生成的编号；相同编号的重复请求返回首次执行的结果）")
        }
        Write::Action => "写入语义：动作（不自动重试）".to_string(),
    })
}

fn command(out: &mut String, feature: &str, spec: &CommandSpec, shared: &[String]) {
    let _ = writeln!(out, "#### `{}`\n", spec.name);
    let _ = writeln!(out, "{}。\n", spec.summary.trim_end_matches('。'));
    let _ = writeln!(out, "{}\n", traits_of(spec));
    // 字段不手写，照它的类型写（入参 · 回包的 TS 声明，连同它们引到的类型）。
    {
        let shape = spec.run.shape();
        let _ = writeln!(
            out,
            "请求参数 `{}` · 响应 `{}`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/{feature}/TypedCommands.ts`）：\n",
            shape.req, shape.reply
        );
        // 同一个泛型类型的几种实参各登一项、声明同一句 ⇒ 按声明的字去重。
        let mut own: Vec<&String> = Vec::new();
        let mut used: Vec<String> = Vec::new();
        for (_, decl) in &shape.decls {
            if shared.contains(decl) {
                let name = format!("`{}`", decl_name(decl));
                if !used.contains(&name) {
                    used.push(name);
                }
            } else if !own.contains(&decl) {
                own.push(decl);
            }
        }
        if !own.is_empty() {
            out.push_str("```ts\n");
            for decl in own {
                let _ = writeln!(out, "{decl}");
            }
            out.push_str("```\n\n");
        }
        if !used.is_empty() {
            let _ = writeln!(
                out,
                "用到的共用类型（见文末「共用类型」）：{}\n",
                used.join(" · ")
            );
        }
    }
    if !spec.codes.is_empty() {
        let codes: Vec<String> = spec.codes.iter().map(|c| format!("`{c}`")).collect();
        let _ = writeln!(out, "错误码：{}\n", codes.join(" · "));
    }
    // 带 `data` 的码：`data` 的形状（声明在上面那一块里）。
    {
        let data = spec.run.shape().data;
        if !data.is_empty() {
            let d: Vec<String> = data.iter().map(|(c, t)| format!("`{c}` ⇒ `{t}`")).collect();
            let _ = writeln!(out, "失败时带 `data` 的错误码：{}\n", d.join(" · "));
        }
    }
}

/// 命令目录：一功能一行（几条 · 那一份在哪）；命令本身住功能那一份。
fn directory(out: &mut String) {
    out.push_str("## 4. 入方向命令\n\n请求信封的字段见第 2 节 `Request`；响应是一帧 `reply`：成功时为 `ok: true` ＋ `data`（无返回值时省略），失败时为 `ok: false` ＋ `code` · `said` · `detail`（个别错误码另带 `data`）。\n\
每条命令的字段、错误码与写入语义见其所属功能的参考文件（ccm 参考文件），下表每个功能一行。\n\n| 功能 | 命令 | 参考 |\n|---|---|---|\n");
    for feature in FEATURES {
        let _ = writeln!(
            out,
            "| {} | {} 条 | [{}](../shared/ccm/{}.md) |",
            feature.name,
            feature.commands.len(),
            feature_doc(feature.name),
            feature.name
        );
    }
    out.push('\n');
}

/// 一个功能里在两条以上命令的入参 · 回包里出现的类型（名字排好序）：只在文末「共用类型」出一次。
/// 按声明的字认（同一个泛型类型的几种实参各登一项、声明是同一句）；照类型名排。
fn shared_types(feature: &Feature) -> Vec<String> {
    let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
    for spec in feature.commands {
        let mut mine: Vec<String> = spec.run.shape().decls.into_iter().map(|(_, d)| d).collect();
        mine.sort();
        mine.dedup();
        for decl in mine {
            *seen.entry(decl).or_default() += 1;
        }
    }
    let mut shared: Vec<String> = seen
        .into_iter()
        .filter(|(_, n)| *n >= 2)
        .map(|(d, _)| d)
        .collect();
    shared.sort_by(|a, b| decl_name(a).cmp(decl_name(b)).then(a.cmp(b)));
    shared
}

/// 一句 TS 声明（`type X<…> = …`）声明的类型名。
fn decl_name(decl: &str) -> &str {
    let rest = decl.trim_start();
    let rest = rest.strip_prefix("export ").unwrap_or(rest);
    let rest = rest.strip_prefix("type ").unwrap_or(rest);
    let end = rest
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(rest.len());
    &rest[..end]
}

/// 一个功能的命令：先一段目录（每条一行），再每条一小节，文末共用类型。
fn commands(out: &mut String, feature: &Feature) {
    out.push_str("## 目录\n\n");
    for spec in feature.commands {
        let _ = writeln!(
            out,
            "- `{}`：{}",
            spec.name,
            spec.summary.trim_end_matches('。')
        );
    }
    out.push('\n');
    out.push_str(
        "## 命令\n\n请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。\
每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。\n\n",
    );
    let shared = shared_types(feature);
    for spec in feature.commands {
        command(out, feature.name, spec, &shared);
    }
    if !shared.is_empty() {
        out.push_str("## 共用类型\n\n```ts\n");
        for decl in &shared {
            let _ = writeln!(out, "{decl}");
        }
        out.push_str("```\n\n");
    }
}

fn cli(out: &mut String) {
    out.push_str("## 5. CLI 子命令\n\n一次性调用：`ccm -- --子命令 …`（开头的 `--` 之后的参数由后端解析）；接受 `args` 的命令从 stdin 读取 JSON，或通过 `--args-b64 <base64>` 经 argv 传入（二选一，上限与错误码见 `IPC-PROTOCOL.md` §8），向 stdout 输出一行 JSON。\n\
标注「＝ 帧命令」的子命令与流上同名命令使用同一个处理器。本表随二进制分发的版本：`ccm -- --commands`（同一入口，`stream/catalog.rs`）。\n\n| 子命令 | 说明 |\n|---|---|\n");
    // 逐行照口写；口列的子命令 ＝ 闸门认的子命令集合两向相等由口自己的判据钉（`tests/backend/stream/catalog_tests.rs`）。
    let mut rows: Vec<_> = crate::stream::catalog::catalog()
        .into_iter()
        .filter(|e| e.cli.is_some())
        .collect();
    rows.sort_by(|a, b| a.cli.cmp(&b.cli));
    for e in rows {
        let flag = e.cli.as_deref().unwrap_or_default();
        match e.cmd {
            Some(name) => {
                let _ = writeln!(out, "| `{flag}` | ＝ 帧命令 `{name}`：{} |", e.what);
            }
            None => {
                let usage = e.usage.map(|u| format!(" `{u}`")).unwrap_or_default();
                let _ = writeln!(out, "| `{flag}`{usage} | {} |", e.what.replace('|', "\\|"));
            }
        }
    }
    out.push('\n');
}

fn oneshot_types(out: &mut String) {
    out.push_str("## 部分命令的请求与响应类型\n\n");
    for (rel, what) in [
        (
            "control/sessions/launch/fork_write.rs",
            "`session-fork` 的响应（另带 `launch` 字段）",
        ),
        (
            "history/listing.rs",
            "`history-list` 与全文搜索每一行的「可执行操作」",
        ),
        (
            "observe/recognize/index_row.rs",
            "骨架索引的一行（`history-index` 的 `rows` 打包之前）",
        ),
        ("observe/query/locate.rs", "`history-record` 的响应"),
    ] {
        let src = read(rel);
        let _ = writeln!(out, "### {what}\n");
        let types = wire_types(&src);
        for t in &types {
            render_type(out, t, &src, &types);
        }
    }
}

/// 生成物开头那一行（勿手改 · 怎么重打）。
const HEADER: &str = "<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->\n\n";

/// 两个前端共同读取的冻结字段：帧那张冻结表（`SECOND_FRONTEND_READS`）与格目录冻结的格（`FROZEN`），照两张表现打。
fn frozen(out: &mut String) {
    use crate::faces::cells_catalog::test_support::{Frozen, FROZEN};
    out.push_str("## 6. 两个前端共同读取的冻结字段\n\n第二个前端按下列字段读取，缺少任一字段即把整帧视为损坏帧丢弃：不允许重命名、删除或更改类型，只允许新增字段；规则与判据见 [IPC-PROTOCOL.md](IPC-PROTOCOL.md) §7。\n\n");
    out.push_str("### 帧与请求信封\n\n| 帧 | 字段 | 类型 |\n|---|---|---|\n");
    for (k, f, t) in crate::wire::test_support::SECOND_FRONTEND_READS {
        let k = if *k == "request" {
            "请求信封".to_string()
        } else {
            format!("`{k}`")
        };
        let _ = writeln!(out, "| {k} | `{f}` | {t} |");
    }
    out.push_str("\n### 视图数据（字段目录中冻结的字段，路径表示方式同请求信封的 `view`）\n\n| 视图数据 | 冻结的字段 |\n|---|---|\n");
    for (name, f) in FROZEN {
        let cells = match f {
            Frozen::No => continue,
            Frozen::All => "全部字段（现有及今后新增的）".to_string(),
            Frozen::Cells(c) => c
                .iter()
                .map(|c| format!("`{c}`"))
                .collect::<Vec<_>>()
                .join(" · "),
        };
        let _ = writeln!(out, "| `{name}` | {cells} |");
    }
    out.push('\n');
}

/// 常驻 `ccm` 那一份 skill 的入口（仓根相对）：「信封与协议级码」那一段由本生成器打，段外手写。
const SKILL: &str = "src/shared/ccm/SKILL.md";
/// 那一段的开头一行（前缀；括号里那半句写给读的人）。
const ENVELOPE_OPEN: &str = "<!-- 信封与协议级码";
/// 那一段的收尾一行。
const ENVELOPE_CLOSE: &str = "<!-- /信封与协议级码 -->";

/// 「信封与协议级码」那一段（含头尾两行）：装出去的 skill 只带同目录那几份，信封与码不能只住仓里的 IPC-COMMANDS。
fn envelope_segment() -> String {
    use crate::wire::cli_words::{
        ARGS_B64_FLAG, STDIN_LINE_FLAG, SUBCOMMAND_OPTIONS, TEXT_FLAG, TZ_FLAG, VIEW_FLAG,
        WITHIN_MS_FLAG,
    };
    let mut s = format!(
        "{ENVELOPE_OPEN}（生成物：由 `wire::Request` · `cli_words::SUBCOMMAND_OPTIONS` · `PROTOCOL_CODES` 生成，勿手改；重新生成见 `tests/backend/protocol_doc_gen.rs`） -->\n"
    );
    s.push_str("## 信封与协议级码\n\n");
    s.push_str("流上：请求为一行 JSON（字段见下表）；响应为一帧 `reply`：成功时为 `ok: true` ＋ `data`（无返回值时省略），失败时为 `ok: false` ＋ `code` · `said` · `detail`（个别错误码另带 `data`）。\n");
    s.push_str("CLI：成功时向 stdout 输出一行响应（即流上的 `data`），退出码 0；失败时向 stderr 输出一行 `{code, said, detail}`（个别错误码另带 `data`），退出码 2。\n\n");
    let src = read("wire/mod.rs");
    let types = wire_types(&src);
    let req = types
        .iter()
        .find(|t| t.name == "Request")
        .expect("`wire/mod.rs` 里没有请求信封 `Request`");
    s.push_str("请求信封：\n\n");
    field_table(
        &mut s,
        &req.body,
        attr_value(&req.attrs, "rename_all"),
        &types,
    );
    let opts: Vec<String> = SUBCOMMAND_OPTIONS
        .iter()
        .map(|o| format!("`{o}`"))
        .collect();
    let _ = writeln!(
        s,
        "\nCLI 子命令支持的选项（可出现在任意位置）：{}。与请求信封字段同名同义的：`{TZ_FLAG}` ＝ `tz` · `{VIEW_FLAG}` ＝ `view` · `{WITHIN_MS_FLAG}` ＝ `within_ms`；\
请求参数二选一：stdin（`{STDIN_LINE_FLAG}` 表示读到第一个换行为止）或 `{ARGS_B64_FLAG} <base64 编码的 JSON>`；`{TEXT_FLAG}` 表示把响应转为供人阅读的文本。\n",
        opts.join(" · ")
    );
    s.push_str("协议级错误码（与具体命令无关；命令自身的错误码列在各命令下）：\n\n| 错误码 | 触发条件 |\n|---|---|\n");
    for (c, why) in PROTOCOL_CODES {
        let _ = writeln!(s, "| `{c}` | {why} |");
    }
    s.push_str(ENVELOPE_CLOSE);
    s.push('\n');
    s
}

/// 换掉 `SKILL.md` 里「信封与协议级码」那一段（段外一字不动）；没有完整的段 ⇒ `None`。
fn with_envelope(text: &str) -> Option<String> {
    let start = text.find(ENVELOPE_OPEN)?;
    let end = start + text[start..].find(ENVELOPE_CLOSE)? + ENVELOPE_CLOSE.len();
    let end = if text[end..].starts_with('\n') {
        end + 1
    } else {
        end
    };
    Some(format!(
        "{}{}{}",
        &text[..start],
        envelope_segment(),
        &text[end..]
    ))
}

/// 仓里那一份 `SKILL.md` 换上现打的那一段。
fn render_skill() -> String {
    let path = guard_core::addr::repo_root().join(SKILL);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不到 {SKILL}：{e}"));
    with_envelope(&text).unwrap_or_else(|| {
        panic!("{SKILL} 里没有完整的「信封与协议级码」段（`{ENVELOPE_OPEN}` … `{ENVELOPE_CLOSE}`）")
    })
}

fn tidy_end(mut out: String) -> String {
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// 总的那一份：帧 · 帧里的类型 · 协议级码 · 命令目录 · CLI 子命令。
pub(crate) fn render() -> String {
    let mut out = String::from(HEADER);
    out.push_str("# 协议参考（帧 · 命令目录 · CLI · 冻结字段）\n\n总述（传输 · 信封 · 握手 · 冻结字段）见 [IPC-PROTOCOL.md](IPC-PROTOCOL.md)；本页逐字段列出各帧，命令按功能分文件（见第 4 节的目录）。\n\n");
    frames(&mut out);
    protocol_codes(&mut out);
    directory(&mut out);
    cli(&mut out);
    frozen(&mut out);
    tidy_end(out)
}

/// 一个功能的那一份：它登的命令（带几条命令出入参类型的那一个功能另带那一节）。
pub(crate) fn render_feature(feature: &Feature) -> String {
    let mut out = String::from(HEADER);
    let _ = writeln!(
        out,
        "# {}：命令参考\n\n功能 `{}` 登记的 {} 条入方向命令，各字段由代码生成。\n",
        feature.name,
        feature.name,
        feature.commands.len()
    );
    commands(&mut out, feature);
    if feature.name == ONESHOT_TYPES_IN {
        oneshot_types(&mut out);
    }
    tidy_end(out)
}

/// 全部几份：（仓根相对路径, 现打的正文）。
pub(crate) fn render_all() -> Vec<(String, String)> {
    let mut v = vec![
        (OUT.to_string(), render()),
        (SKILL.to_string(), render_skill()),
    ];
    v.extend(
        FEATURES
            .iter()
            .map(|f| (feature_doc(f.name), render_feature(f))),
    );
    v
}

#[test]
fn the_protocol_reference_is_what_the_code_generates() {
    let bad: Vec<String> = render_all()
        .iter()
        .filter_map(|(rel, text)| crate::golden::mismatch(rel, text))
        .collect();
    assert!(
        bad.is_empty(),
        "协议参考与代码生成的不一致：\n{}",
        bad.join("\n")
    );
}

#[test]
fn the_parser_sees_every_frame_field() {
    // 量具自检：hello 那一节必须列出这几个冻结键（第二个前端按它们读）。
    let doc = render();
    let at = doc.find("### `hello`").expect("帧表里没有 hello");
    let section = &doc[at..at + doc[at..].find("\n### ").unwrap()];
    for key in ["build_id", "host_arch", "commands", "unavailable", "frames"] {
        assert!(
            section.contains(&format!("| `{key}` |")),
            "hello 那一节没列 `{key}` —— 解析坏了"
        );
    }
}

/// 帧表里一种帧那一节（`### `kind`` 到下一个小节）。
fn frame_section<'a>(doc: &'a str, kind: &str) -> &'a str {
    let head = format!("### `{kind}`\n");
    let at = doc
        .find(&head)
        .unwrap_or_else(|| panic!("帧表里没有 `{kind}` 那一节"));
    let rest = &doc[at + head.len()..];
    let end = [rest.find("\n### "), rest.find("\n## ")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(rest.len());
    &doc[at..at + head.len() + end]
}

/// 帧表照线上形写：金样帧（后端真序列化器写的「全格」与「最少格」）里每一帧的每个顶层格，都在帧表它那一节里
/// （带标签的枚举逐臂写、`flatten` 的格铺进父表，不然 `changed` · `relayed` · `session_added` 这几样对不上）。
#[test]
fn every_golden_frame_field_is_in_its_frame_section() {
    let doc = render();
    let rel = "tests/__fixtures__/session-stream.golden.jsonl";
    let golden = std::fs::read_to_string(guard_core::addr::repo_root().join(rel))
        .unwrap_or_else(|e| panic!("读不到 {rel}：{e}"));
    let mut missing = Vec::new();
    let mut n = 0;
    for line in golden.lines().filter(|l| !l.trim().is_empty()) {
        let v: serde_json::Value = serde_json::from_str(line).expect("金样帧不是 JSON");
        let kind = v["kind"].as_str().expect("金样帧没有 kind");
        let section = frame_section(&doc, kind);
        for k in v.as_object().into_iter().flat_map(|o| o.keys()) {
            if k == "kind" {
                continue;
            }
            n += 1;
            if !section.contains(&format!("`{k}`")) && !section.contains(&format!("`{k}:")) {
                missing.push(format!("{kind}.{k}"));
            }
        }
    }
    assert!(n >= 100, "金样帧只数到 {n} 格 —— 读坏了");
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "帧表里缺这几格（金样帧里有）：{missing:?}"
    );
}

fn spec_named(name: &str) -> &'static CommandSpec {
    FEATURES
        .iter()
        .flat_map(|f| f.commands.iter())
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("登记处里没有 `{name}`"))
}

/// 「做不到」照生产填 hello 的判定写：托管那一臂不说 hello 会列它；托管那一形起不来的那几条说出码。
#[test]
fn the_unavailable_lines_follow_what_hello_lists() {
    // `unavailable_from` · `unix_mode_unavailable` 照这台开着的插件算：测试家里关了插件 ⇒ 参考里那几行少掉。
    assert_eq!(
        crate::stream::inbound::registry::on().len(),
        FEATURES.len(),
        "测试家里关了插件 —— 生成的「做不到」那几行会少"
    );
    for name in crate::stream::inbound::HOSTED_ARM {
        let t = traits_of(spec_named(name));
        assert!(
            !t.contains("列出该命令"),
            "`{name}` 有托管那一臂，hello 不列它：{t}"
        );
        assert!(
            t.contains("托管终端不受影响"),
            "`{name}` 没说托管那一臂：{t}"
        );
    }
    let gaps = crate::stream::inbound::hosted_gaps(FEATURES, Some(std::ffi::OsStr::new("")));
    assert!(
        !gaps.is_empty(),
        "空 PATH 下一条托管形起不来的都没有 —— 本条在空转"
    );
    for g in gaps {
        let t = traits_of(spec_named(&g.command));
        assert!(
            t.contains(&format!("码 `{}`", g.code)),
            "`{}` 托管形起不来时 hello 列它，那一行没说：{t}",
            g.command
        );
    }
}

/// 命令那一行写登记的写法（条件写 · 带键写出那一格）；命令目录那一段的信封照实（失败是 `said` ＋ `detail`，不是 `message`）。
#[test]
fn every_command_says_how_it_writes_and_the_envelope_is_true() {
    use crate::wire::spec::Write;
    let mut n = 0;
    for spec in FEATURES.iter().flat_map(|f| f.commands.iter()) {
        let t = traits_of(spec);
        match spec.write {
            Some(Write::Cas(f) | Write::Keyed(f)) => {
                n += 1;
                assert!(
                    t.contains("写入语义：") && t.contains(&format!("`{f}`")),
                    "`{}` 没写写法与那一格：{t}",
                    spec.name
                );
            }
            Some(_) => assert!(t.contains("写入语义："), "`{}` 没写写法：{t}", spec.name),
            None => {}
        }
    }
    assert!(n > 0, "一条条件写 · 带键的都没数到 —— 本条在空转");
    let doc = render();
    let at = doc.find("## 4. ").expect("没有命令目录那一节");
    let dir = &doc[at..at + doc[at..].find("\n## 5. ").expect("命令目录后面没有第 5 节")];
    assert!(!dir.contains("`message`"), "失败应答没有 `message`：{dir}");
    for k in ["`said`", "`detail`", "`Request`"] {
        assert!(dir.contains(k), "命令目录那一段没提 {k}：{dir}");
    }
}

/// 各功能那一份（装出去的 ccm 命令参考）：开头有目录、一个类型至多出一次、不链仓里的路径（装出去是死链）、信封与协议级码链同目录的 `SKILL.md`；
/// `SKILL.md` 里那一段生成段列全请求信封的格与协议级码。
#[test]
fn each_feature_reference_stands_alone_once_installed() {
    for f in FEATURES {
        let doc = render_feature(f);
        assert!(
            !doc.contains("../../doc/"),
            "`{}` 那一份链到仓里的路径，装出去是死链",
            f.name
        );
        assert!(
            doc.contains("](SKILL.md)"),
            "`{}` 那一份没链同目录的 SKILL.md",
            f.name
        );
        let toc_at = doc
            .find("## 目录")
            .unwrap_or_else(|| panic!("`{}` 那一份没有目录", f.name));
        let toc = &doc[toc_at..doc.find("## 命令").expect("没有命令那一节")];
        for spec in f.commands {
            assert!(
                toc.contains(&format!("- `{}`", spec.name)),
                "`{}` 的目录里没有 `{}`",
                f.name,
                spec.name
            );
        }
        let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
        for l in doc.lines() {
            if let Some(rest) = l.strip_prefix("type ") {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                *seen.entry(name).or_default() += 1;
            }
        }
        let dup: Vec<_> = seen.iter().filter(|(_, n)| **n > 1).collect();
        assert!(
            dup.is_empty(),
            "`{}` 那一份里这几个类型出了不止一次：{dup:?}",
            f.name
        );
    }
    let skill = SKILL;
    let all = render_all();
    let (_, text) = all
        .iter()
        .find(|(rel, _)| *rel == skill)
        .unwrap_or_else(|| panic!("生成物里没有 {skill}"));
    let at = text
        .find(ENVELOPE_OPEN)
        .unwrap_or_else(|| panic!("{skill} 里没有「信封与协议级码」那一段"));
    let seg = &text[at..];
    for (c, _) in PROTOCOL_CODES {
        assert!(
            seg.contains(&format!("| `{c}` |")),
            "那一段没列协议级码 `{c}`"
        );
    }
    for k in [
        "id",
        "cmd",
        "args",
        "within_ms",
        "tz",
        "view",
        "machine",
        "called",
    ] {
        assert!(
            seg.contains(&format!("| `{k}` |")),
            "那一段没列请求信封的 `{k}`"
        );
    }
}

/// 生成器自己写的字（模板 · 协议级码的说明 · 命令的特性行）用标准技术用语：内部说法一处都不出现。
/// 一句话与字段说明来自登记处与线上类型的注释，不在本条范围（它们各有自己的源头）。
#[test]
fn the_generator_templates_use_standard_terms() {
    const INTERNAL: &[&str] = &[
        "回包",
        "回话",
        "再发无害",
        "目标态",
        "条件写（",
        "带键",
        "主人",
        "结局",
        "铸",
        "撤",
        "档",
        "格",
        "那一",
        "这一",
        "这台",
        "那台",
        "别台",
        "现打",
        "共吃",
        "收场",
        "崩了",
        "照做",
        "写法",
        "一个字节不动",
        "小中继",
        "做不到",
        "起不来",
        "收 `",
        "走",
    ];
    /// `doc` 里从 `from` 起、到 `to`（不含）为止的那一段。
    fn between<'a>(doc: &'a str, from: &str, to: &str) -> &'a str {
        let at = doc.find(from).unwrap_or_else(|| panic!("找不到 {from}"));
        let rest = &doc[at..];
        &rest[..rest
            .find(to)
            .unwrap_or_else(|| panic!("{from} 之后找不到 {to}"))]
    }
    let mut texts: Vec<(String, String)> = Vec::new();
    texts.push(("HEADER".into(), HEADER.into()));
    for (c, why) in PROTOCOL_CODES {
        texts.push((format!("PROTOCOL_CODES {c}"), (*why).into()));
    }
    for spec in FEATURES.iter().flat_map(|f| f.commands.iter()) {
        texts.push((format!("traits_of {}", spec.name), traits_of(spec)));
    }
    let mut s = String::new();
    protocol_codes(&mut s);
    directory(&mut s);
    frozen(&mut s);
    texts.push(("protocol_codes · directory · frozen".into(), s));
    let doc = render();
    texts.push(("render 开头".into(), between(&doc, "# ", "### ").into()));
    texts.push(("cli 开头".into(), between(&doc, "## 5. ", "| `").into()));
    let skill = render_skill();
    let seg = between(&skill, ENVELOPE_OPEN, ENVELOPE_CLOSE);
    // 请求信封那张表的字段说明来自 `wire/mod.rs` 的注释，不归本条。
    let seg: String = seg
        .lines()
        .filter(|l| {
            !l.starts_with("| `")
                || PROTOCOL_CODES
                    .iter()
                    .any(|(c, _)| l.starts_with(&format!("| `{c}` |")))
        })
        .collect::<Vec<_>>()
        .join("\n");
    texts.push(("SKILL.md 信封段".into(), seg));
    for f in FEATURES {
        let doc = render_feature(f);
        texts.push((
            format!("{} 开头", f.name),
            between(&doc, "# ", "## 目录").into(),
        ));
        texts.push((
            format!("{} 命令段开头", f.name),
            between(&doc, "## 命令", "#### ").into(),
        ));
    }
    let sessions = render_feature(
        FEATURES
            .iter()
            .find(|f| f.name == ONESHOT_TYPES_IN)
            .expect("没有带出入参类型的那个功能"),
    );
    let types_part = &sessions[sessions
        .find("## 部分命令的请求与响应类型")
        .expect("没有请求与响应类型那一节")..];
    texts.push((
        "出入参类型的小标题".into(),
        types_part
            .lines()
            .filter(|l| l.starts_with("#"))
            .collect::<Vec<_>>()
            .join("\n"),
    ));
    let hits: Vec<String> = texts
        .iter()
        .flat_map(|(at, t)| {
            INTERNAL
                .iter()
                .filter(|w| t.contains(**w))
                .map(move |w| format!("{at}：「{w}」"))
        })
        .collect();
    assert!(
        hits.is_empty(),
        "生成模板里还有内部说法：\n{}",
        hits.join("\n")
    );
}

/// 登记处的一句话（每条帧命令 · 每个流 · 每条一次性子命令 · 每个功能的「什么时候用」）也用标准技术用语：
/// 它们原样进协议参考、`--commands` 与 skill 的功能地图。
#[test]
fn the_command_one_liners_use_standard_terms() {
    /// 内部说法，以及紧跟在它后面时算标准写法的那几个字（「该机器」「撤回」…）。
    const INTERNAL: &[(&str, &[&str])] = &[
        ("回包", &[]),
        ("回话", &[]),
        ("再发无害", &[]),
        ("目标态", &[]),
        ("主人", &[]),
        ("结局", &[]),
        ("铸", &[]),
        ("那台", &["机"]),
        ("这台", &["机"]),
        ("别台", &["机"]),
        ("各台", &["机"]),
        ("哪台", &["机"]),
        ("该机", &["器"]),
        ("此机", &["器"]),
        ("远端", &[]),
        ("中转", &[]),
        ("问活", &[]),
        ("撤", &["回", "销"]),
        ("现打", &[]),
        ("收场", &[]),
        ("那一", &[]),
        ("这一", &[]),
        ("在跑", &[]),
        ("改名", &[]),
    ];
    /// 「号」只在账号 · 编号 · 行号这类词里出现；单用指账号的不算标准用语。
    const NUMBER_WORDS: &str = "账编行序信型括";
    /// 「档」只在归档 · 存档里出现；单用指类别的不算。
    const FILE_WORDS: &str = "归存";
    let mut texts: Vec<(String, &str)> = Vec::new();
    for f in FEATURES {
        texts.push((format!("FEATURE {}", f.name), f.summary));
        for c in f.commands {
            texts.push((format!("{} 命令 {}", f.name, c.name), c.summary));
        }
        for fl in f.flows {
            texts.push((format!("{} 流 {}", f.name, fl.name), fl.summary));
        }
    }
    for (flag, usage, what, _) in crate::stream::oneshot::all() {
        texts.push((format!("子命令 {flag} 用法"), usage));
        texts.push((format!("子命令 {flag}"), what));
    }
    let mut hits: Vec<String> = Vec::new();
    for (at, t) in &texts {
        for (w, ok_after) in INTERNAL {
            if t.match_indices(w)
                .any(|(i, _)| !ok_after.iter().any(|a| t[i + w.len()..].starts_with(a)))
            {
                hits.push(format!("{at}：「{w}」 —— {t}"));
            }
        }
        let chars: Vec<char> = t.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            let prev = if i > 0 { chars[i - 1] } else { ' ' };
            let next = chars.get(i + 1).copied().unwrap_or(' ');
            if (*c == '号' && !NUMBER_WORDS.contains(prev))
                || (*c == '档' && !FILE_WORDS.contains(prev))
                || (*c == '格' && next != '式' && prev != '表')
            {
                hits.push(format!("{at}：「{c}」 —— {t}"));
                break;
            }
        }
    }
    assert!(
        hits.is_empty(),
        "一句话里还有内部说法（{} 处）：\n{}",
        hits.len(),
        hits.join("\n")
    );
}

/// IPC-COMMANDS 有一节「两个前端共同读取的冻结字段」，逐项列着帧那张冻结表（`SECOND_FRONTEND_READS`）与格目录冻结的格（`FROZEN`）。
#[test]
fn the_frozen_section_lists_both_tables() {
    use crate::faces::cells_catalog::test_support::{Frozen, FROZEN};
    let doc = render();
    let at = doc
        .find("两个前端共同读取的冻结字段")
        .expect("IPC-COMMANDS 里没有冻结面那一节");
    let sec = &doc[at..];
    for (k, f, t) in crate::wire::test_support::SECOND_FRONTEND_READS {
        let k = if *k == "request" {
            "请求信封".to_string()
        } else {
            format!("`{k}`")
        };
        let row = format!("| {k} | `{f}` | {t} |");
        assert!(sec.contains(&row), "冻结面那一节缺 {row}");
    }
    for (name, f) in FROZEN {
        let Some(row) = sec
            .lines()
            .find(|l| l.starts_with(&format!("| `{name}` |")))
        else {
            assert!(matches!(f, Frozen::No), "冻结面那一节没有成品 `{name}`");
            continue;
        };
        match f {
            Frozen::No => panic!("`{name}` 不冻结，却列进了冻结面"),
            Frozen::All => assert!(row.contains("全部字段"), "{row}"),
            Frozen::Cells(cells) => {
                for c in *cells {
                    assert!(row.contains(&format!("`{c}`")), "`{name}` 那一行缺 `{c}`");
                }
            }
        }
    }
}
