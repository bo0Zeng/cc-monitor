use super::super::{none, rule};

/// 被扫的那一份。人群只到它为止，`agents/accounts_face.rs::account_env_of` 不算 —— 那是 ccm 问适配层的口，不是 ccm 自己的表。
const CCM: &str = "src/backend/control/sessions/launch/ccm/mod.rs";

/// 一个 `fn` 的签名里判据要的那几样。
struct Sig {
    name: String,
    /// 圆括号里的参数表原样。
    params: String,
    /// 有没有 `->`（回一样东西）。
    returns: bool,
}

/// 一段代码里每个 `fn` 的签名（注释 · 串先抹掉；跨行 · 带泛型 · 任何可见性都认）。
fn fn_signatures(code: &str) -> Vec<Sig> {
    let code = guard_core::code_only(code);
    let b = code.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = code[i..].find("fn") {
        let s = i + at;
        i = s + 2;
        if (s > 0 && word(b[s - 1])) || b.get(s + 2).is_none_or(|c| word(*c)) {
            continue;
        }
        let rest = code[s + 2..].trim_start();
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let after = &rest[name.len()..];
        // 泛型 `<…>`（可嵌套）跳过，到参数表的左括号。
        let mut depth = 0i32;
        let mut open = None;
        for (k, c) in after.char_indices() {
            match c {
                '<' => depth += 1,
                '>' => depth -= 1,
                '(' if depth == 0 => {
                    open = Some(k);
                    break;
                }
                c if depth == 0 && !c.is_whitespace() => break,
                _ => {}
            }
        }
        let Some(open) = open else { continue };
        let mut depth = 0i32;
        let mut close = None;
        for (k, c) in after[open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { continue };
        let tail = &after[close + 1..];
        let head_end = tail.find(['{', ';']).unwrap_or(tail.len());
        out.push(Sig {
            name,
            params: after[open + 1..close].to_string(),
            returns: tail[..head_end].trim_start().starts_with("->"),
        });
    }
    out
}

/// 一个参数吃不吃 agent 名：名字里带 `agent`、类型是字符串（`&str` · `&'a str` · `&mut str` · `String` · `&String`）。
fn takes_agent_name(param: &str) -> bool {
    let Some((pat, ty)) = param.split_once(':') else {
        return false;
    };
    let pat = pat.trim().trim_start_matches("mut ").trim();
    let ty = ty.trim();
    let stringy = match ty.strip_prefix('&') {
        Some(r) => {
            let r = r.trim_start();
            let r = match r.strip_prefix('\'') {
                Some(l) => l
                    .trim_start_matches(|c: char| c.is_alphanumeric() || c == '_')
                    .trim_start(),
                None => r,
            };
            let r = r.strip_prefix("mut ").unwrap_or(r).trim();
            r == "str" || r == "String"
        }
        None => ty == "String",
    };
    stringy && pat.contains("agent")
}

/// 一份源码生产段里吃一个 agent 名、回那一家那一份的函数（有 `->`，任一参数照 [`takes_agent_name`]）。
/// 不回东西的（照 agent 名问适配层、填进调用方给的格）不是一张按家分的表。
fn per_agent_fns(prod: &str) -> Vec<String> {
    fn_signatures(prod)
        .into_iter()
        .filter(|s| s.returns && split_params(&s.params).iter().any(|p| takes_agent_name(p)))
        .map(|s| s.name)
        .collect()
}

/// 参数表按顶层逗号切（泛型 · 元组里的逗号不切）。
fn split_params(params: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in params.chars() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

/// 正控：认得出的每一种写法，认不该认的一个都不认。
#[test]
fn the_needle_sees_every_way_to_take_an_agent_name() {
    for code in [
        "pub(crate) fn env_of(agent: &str) -> &str {\n    \"\"\n}",
        "pub fn env_of(agent: &str) -> u8 { 0 }",
        "fn env_of(agent: &str) -> u8 { 0 }",
        "pub(super) fn env_of<'a>(agent: &'a str) -> &'a str { agent }",
        "pub(crate) fn env_of(\n    agent: &str,\n    home: &Path,\n) -> String {\n    String::new()\n}",
        "pub(crate) fn env_of(home: &Path, agent_name: String) -> Option<&'static str> { None }",
        "pub(in crate::control) fn env_of<T: AsRef<str>>(x: T, agent: &String) -> T { x }",
    ] {
        assert_eq!(
            per_agent_fns(code),
            vec!["env_of".to_string()],
            "该认的没认出：{code}"
        );
    }
    for code in [
        "pub(crate) fn other(x: u8) -> u8 { x }",
        "pub(crate) fn of(face: &LaunchFace) -> u8 { 0 }",
        "// pub(crate) fn env_of(agent: &str) -> u8 { 0 }",
        "let s = \"fn env_of(agent: &str) -> u8\";",
        "pub(crate) fn defn(agents: &[Agent]) -> u8 { 0 }",
        "fn agent_env(agent: &str, env: &mut Env) {\n    env.x = crate::agents::x_of(agent);\n}",
    ] {
        assert!(per_agent_fns(code).is_empty(), "不该认的认了：{code}");
    }
}

/// →**`ccm` 是一套骨架，按哪一家起有什么不同全在适配层的起会话事实上**：
/// `control/sessions/launch/ccm/mod.rs` 生产段里吃 agent 名的函数：零（带正控）。
#[test]
fn ccm_has_no_per_agent_function() {
    rule(|repo| {
        let prod = repo.file(CCM).prod();
        assert!(
            !fn_signatures(prod).is_empty(),
            "`{CCM}` 生产段里一个 `fn` 都抠不到 —— 读错了文件，下面的零个是空转"
        );
        none(
            "`control/sessions/launch/ccm/mod.rs` 又长出了吃 agent 名的函数 \
             ⇒ 按哪一家起会有什么不同，做成适配层起会话事实（`agents::LaunchFace`）上的一格（没声明 = 不支持），ccm 问那一格",
            per_agent_fns(prod),
            per_agent_fns("pub(crate) fn env_of(agent: &str) -> u8 { 0 }").len(),
        );
    });
}
