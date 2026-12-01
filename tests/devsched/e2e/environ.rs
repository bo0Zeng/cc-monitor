//! 环境管理的另一条判据：调度端与节点的源码（测试之外、注释之外）不出现仓里环境声明的任何名字——
//! 项名 · 能力名 · 变量名。具体工具只住在声明里，调度与节点不认识。

include!("../support.rs");

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// 去掉 `#[cfg(test)]` 起的那一截与 `//` 起的注释，按标识符拆词。
fn words_of(src: &str) -> BTreeSet<String> {
    let body = src.split("#[cfg(test)]").next().unwrap_or("");
    let mut w = BTreeSet::new();
    for line in body.lines() {
        let code = line.split("//").next().unwrap_or("");
        for t in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if !t.is_empty() {
                w.insert(t.to_string());
            }
        }
    }
    w
}

#[test]
fn sched_and_node_sources_name_nothing_the_declaration_names() {
    let decl_path = repo().join(".devsched/tools");
    let text = std::fs::read_to_string(&decl_path)
        .unwrap_or_else(|e| panic!("读不了仓里的环境声明 {}：{e}", decl_path.display()));
    let decl = devsched_sched::environ::parse(&text).unwrap();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for it in &decl.items {
        names.insert(it.name.clone());
        names.extend(it.caps.iter().map(|(c, _)| c.clone()));
        names.extend(it.env.iter().map(|(k, _)| k.clone()));
        names.extend(it.sock.clone());
    }
    assert!(
        names.len() >= 5,
        "声明里该有好几样（判据要有东西可比）：{names:?}"
    );
    let mut hits = Vec::new();
    for part in ["sched", "node", "wire"] {
        let dir = repo().join("src/devsched").join(part).join("src");
        for p in entries_of(&dir) {
            if p.extension().is_none_or(|x| x != "rs") {
                continue;
            }
            let w = words_of(&std::fs::read_to_string(&p).unwrap());
            for n in names.iter().filter(|n| w.contains(*n)) {
                hits.push(format!("{} 写着 {n}", p.display()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "调度与节点认出了具体工具：\n{}",
        hits.join("\n")
    );
}

/// 仓里的声明：手机构建钉死的 NDK（`src/mobile/gradle.properties` 的 `ccm.ndkVersion`）就是声明里装的那一个
/// （装法只认声明、改了声明才重装，所以版本号两处都写，由这一条核一样）；JDK 那一项的能力正则认 21 起、不认 17。
#[test]
fn declaration_installs_the_ndk_and_jdk_the_mobile_build_needs() {
    let decl = devsched_sched::environ::parse(
        &std::fs::read_to_string(repo().join(".devsched/tools")).unwrap(),
    )
    .unwrap();
    let props = std::fs::read_to_string(repo().join("src/mobile/gradle.properties")).unwrap();
    let ndk = props
        .lines()
        .find_map(|l| l.strip_prefix("ccm.ndkVersion="))
        .expect("gradle.properties 里没有 ccm.ndkVersion")
        .trim();
    let want = format!("ndk;{ndk}");
    let with_ndk: Vec<&str> = decl
        .items
        .iter()
        .filter(|it| it.setup.as_deref().is_some_and(|s| s.contains(&want)))
        .map(|it| it.name.as_str())
        .collect();
    assert_eq!(with_ndk.len(), 1, "声明里要恰好一项装 {want}：{with_ndk:?}");
    let java_re: Vec<&String> = decl
        .items
        .iter()
        .flat_map(|it| it.caps.iter())
        .filter(|(c, _)| c == "jdk")
        .map(|(_, re)| re)
        .collect();
    assert_eq!(java_re.len(), 1, "能力 jdk 要恰好一条正则");
    let matches = |line: &str| {
        std::process::Command::new("grep")
            .args(["-Eq", "-e", java_re[0]])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                use std::io::Write;
                c.stdin.take().unwrap().write_all(line.as_bytes())?;
                c.wait()
            })
            .unwrap()
            .success()
    };
    assert!(matches("openjdk version \"21.0.13\" 2025-10-21 LTS\n"));
    assert!(matches("openjdk version \"25\" 2025-09-16\n"));
    assert!(!matches("openjdk version \"17.0.2\" 2022-01-18\n"));
}

#[test]
fn the_word_split_sees_identifiers_and_skips_comments_and_tests() {
    let w = words_of("let a = RUST_X; // zz_comment\n#[cfg(test)]\nmod t { yy }\n");
    assert!(w.contains("RUST_X") && w.contains("a"));
    assert!(!w.contains("zz_comment") && !w.contains("yy"));
}
