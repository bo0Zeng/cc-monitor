//! 分段派：调用方交一份清单，一行一段（段名 · 申请 · 命令），每段各自一趟。
//!
//! 清单：`<段名> [申请词…] [build=<树里相对目录>,…] -- <命令词…>`，按空白拆、不经 shell；`#` 起头与空行跳过；申请词同 `plan::Req` 那一份解析。
//! 每段起一个子进程（`devsched [--config …] [--req "<那一段的申请词>"] -- <命令>`，`DEVSCHED_SEG` 是段名），各取各的号、各照自己的申请挑台；
//! 两路输出逐行加 `[<段名>] ` 回到同一路；全部退了才收尾。调度不认是哪个调用方：段名与要什么全由清单说。
//! 分段这一层没了，各段的父进程就换了，各段照「调用方没了」自己收尾（`dispatch::EXIT_CALLER_GONE`）。

use crate::dispatch::{EXIT_LOCAL_PREP, NOTE, TAIL};
use crate::plan::Req;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;

/// 一段。
#[derive(Debug, Clone, PartialEq)]
pub struct Seg {
    pub name: String,
    /// 这一段写的申请词（照写的原样；缺的几样照项目默认表）
    pub req: Vec<String>,
    /// 这一段写的产物目录（树里相对目录）；空 ⇒ 照项目配置 `build`
    pub builds: Vec<String>,
    pub argv: Vec<String>,
}

/// 树里的相对目录规整成一种写法（去掉 `.` 与空段：`./.build//backend/` ⇒ `.build/backend`）；
/// 绝对路径 · 含 `..` · 规整完是空的（就是树根）⇒ None。
pub fn rel_dir(s: &str) -> Option<String> {
    if s.starts_with('/') || s.split('/').any(|p| p == "..") {
        return None;
    }
    let parts: Vec<&str> = s
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// 段名的写法：小写字母 · 数字 · `.` `_` `-`（调度认 `DEVSCHED_SEG` 也照它核）。
pub fn name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// 读清单；写错一行 ⇒ `Err(第几行 · 为什么)`，一段都不起。
pub fn parse(text: &str) -> Result<Vec<Seg>, String> {
    let mut v: Vec<Seg> = Vec::new();
    let mut seen = BTreeSet::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        let Some(dash) = words.iter().position(|w| *w == "--") else {
            return Err(format!("第 {n} 行没有 `--`（命令写在它后面）"));
        };
        let (head, cmd) = (&words[..dash], &words[dash + 1..]);
        let Some((name, opts)) = head.split_first() else {
            return Err(format!("第 {n} 行没有段名"));
        };
        if !name_ok(name) {
            return Err(format!(
                "第 {n} 行段名「{name}」只许小写字母 · 数字 · . _ -"
            ));
        }
        if !seen.insert(name.to_string()) {
            return Err(format!("第 {n} 行段名「{name}」重了"));
        }
        if cmd.is_empty() {
            return Err(format!("第 {n} 行 `--` 后面没有命令"));
        }
        let mut seg = Seg {
            name: name.to_string(),
            req: Vec::new(),
            builds: Vec::new(),
            argv: cmd.iter().map(|s| s.to_string()).collect(),
        };
        for o in opts {
            if let Some(c) = o.strip_prefix("build=") {
                let dirs: Vec<&str> = c.split(',').filter(|x| !x.is_empty()).collect();
                if dirs.is_empty() {
                    return Err(format!("第 {n} 行 build= 后面没有目录"));
                }
                for d in dirs {
                    let Some(r) = rel_dir(d) else {
                        return Err(format!(
                            "第 {n} 行产物目录「{d}」不是树里的相对目录（不允许绝对路径、.. 或树根）"
                        ));
                    };
                    seg.builds.push(r);
                }
            } else {
                seg.req.push(o.to_string());
            }
        }
        Req::parse(seg.req.iter().map(String::as_str))
            .map_err(|e| format!("第 {n} 行{e}（另支持 build=<目录>,…）"))?;
        v.push(seg);
    }
    if v.is_empty() {
        return Err("清单里没有任何一段".into());
    }
    Ok(v)
}

/// 一段的子进程：`<exe> [--config <目录>] [--req "<这一段的申请词>"] -- <命令…>`（能力只随 `--req` 走），
/// `DEVSCHED_SEG` ＝ 段名（号与日志据此记是哪一段），写了 `build=` 的另带 `DEVSCHED_BUILD`（这一趟锁哪几个产物目录）。
pub fn child(exe: &Path, config: Option<&Path>, seg: &Seg) -> Command {
    let mut c = Command::new(exe);
    if let Some(d) = config {
        c.arg("--config").arg(d);
    }
    if !seg.req.is_empty() {
        c.arg("--req").arg(seg.req.join(" "));
    }
    c.arg("--").args(&seg.argv);
    c.env("DEVSCHED_SEG", &seg.name);
    if !seg.builds.is_empty() {
        c.env("DEVSCHED_BUILD", seg.builds.join(","));
    }
    c
}

/// 起全部段、收齐、收尾；返回进程退出码。`mk` 给每段一个起好参数的命令（命令行那一份是 [`child`]）。
pub fn run(
    segs: &[Seg],
    mk: &dyn Fn(&Seg) -> Command,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let (tx, rx) = mpsc::channel::<(usize, bool, String)>();
    let mut kids = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let mut c = mk(s);
        c.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        match c.spawn() {
            Ok(mut ch) => {
                let streams: [(bool, Box<dyn Read + Send>); 2] = [
                    (false, Box::new(ch.stdout.take().expect("piped"))),
                    (true, Box::new(ch.stderr.take().expect("piped"))),
                ];
                for (is_err, r) in streams {
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let mut r = BufReader::new(r);
                        let mut b = Vec::new();
                        while matches!(r.read_until(b'\n', &mut b), Ok(n) if n > 0) {
                            let l = String::from_utf8_lossy(&b)
                                .trim_end_matches('\n')
                                .to_string();
                            if tx.send((i, is_err, l)).is_err() {
                                break;
                            }
                            b.clear();
                        }
                    });
                }
                kids.push(Some(ch));
            }
            Err(e) => {
                let _ = writeln!(err, "[{}] {NOTE} 无法启动这一段：{e}", s.name);
                kids.push(None);
            }
        }
    }
    drop(tx);
    for (i, is_err, l) in rx {
        let w: &mut dyn Write = if is_err { &mut *err } else { &mut *out };
        let _ = writeln!(w, "[{}] {l}", segs[i].name);
        let _ = w.flush();
    }
    let codes: Vec<i32> = kids
        .into_iter()
        .map(|k| match k.map(|mut ch| ch.wait()) {
            Some(Ok(s)) => s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(0)),
            _ => EXIT_LOCAL_PREP,
        })
        .collect();
    for (s, c) in segs.iter().zip(&codes) {
        let _ = writeln!(err, "{NOTE} 段 {}：退出码 {c}", s.name);
    }
    let red: Vec<String> = segs
        .iter()
        .zip(&codes)
        .filter(|(_, c)| **c != 0)
        .map(|(s, c)| format!("{} 退出码 {c}", s.name))
        .collect();
    let first_red = codes.iter().copied().find(|c| *c != 0);
    if first_red.is_some() {
        let _ = writeln!(err, "{TAIL} 分段：{}", red.join(" · "));
    }
    let _ = err.flush();
    first_red.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::Buf;

    #[test]
    fn list_lines_and_mistakes() {
        let segs = parse(
            "# 注释\n\nbackend cpus=8 mem=6 need=cargo,tmuxnew -- bash qc.sh --only backend\nmobile local -- bash qc.sh --only mobile\n",
        )
        .unwrap();
        assert_eq!(
            segs,
            vec![
                Seg {
                    name: "backend".into(),
                    req: ["cpus=8", "mem=6", "need=cargo,tmuxnew"]
                        .map(String::from)
                        .to_vec(),
                    builds: vec![],
                    argv: ["bash", "qc.sh", "--only", "backend"]
                        .map(String::from)
                        .to_vec(),
                },
                Seg {
                    name: "mobile".into(),
                    req: vec!["local".into()],
                    builds: vec![],
                    argv: ["bash", "qc.sh", "--only", "mobile"]
                        .map(String::from)
                        .to_vec(),
                },
            ]
        );
        let b = parse("be build=.build/backend,.build/x need=cargo -- cargo test\n").unwrap();
        assert_eq!(b[0].builds, [".build/backend", ".build/x"]);
        let c = child(Path::new("/x/devsched"), None, &b[0]);
        assert_eq!(
            c.get_envs()
                .find(|(k, _)| *k == "DEVSCHED_BUILD")
                .and_then(|(_, v)| v.map(|v| v.to_string_lossy().to_string()))
                .as_deref(),
            Some(".build/backend,.build/x")
        );
        // 同一个目录的几种写法读成同一个
        let n = parse("n build=./.build//backend/ -- x\n").unwrap();
        assert_eq!(n[0].builds, [".build/backend"]);
        for (bad, why) in [
            ("a build=. -- x", "第 1 行产物目录「.」"),
            ("a build=/abs -- x", "第 1 行产物目录「/abs」"),
            (
                "a -- x\nb build=.build/../up -- x",
                "第 2 行产物目录「.build/../up」",
            ),
            ("a build= -- x", "第 1 行 build= 后面没有目录"),
            ("a b c", "第 1 行没有 `--`"),
            ("A -- x", "段名"),
            ("a -- x\na -- y", "第 2 行段名「a」重了"),
            ("a fast -- x", "第 1 行无法识别申请词「fast」"),
            ("a mem=lots -- x", "第 1 行申请词「mem=lots」"),
            ("a --", "后面没有命令"),
            ("# 只有注释\n", "没有任何一段"),
        ] {
            let e = parse(bad).unwrap_err();
            assert!(e.contains(why), "{bad:?} ⇒ {e}");
        }
    }

    fn args(c: &Command) -> Vec<String> {
        c.get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect()
    }

    fn env(c: &Command, k: &str) -> Option<String> {
        c.get_envs()
            .find(|(n, _)| *n == k)
            .and_then(|(_, v)| v.map(|v| v.to_string_lossy().to_string()))
    }

    #[test]
    fn each_segment_is_one_devsched_trip_with_its_own_request() {
        let segs =
            parse("far need=gui mem=4 -- cargo test\nnear local -- gradle check\nbare -- true\n")
                .unwrap();
        let exe = Path::new("/x/devsched");
        let far = child(exe, Some(Path::new("/c")), &segs[0]);
        assert_eq!(
            args(&far),
            [
                "--config",
                "/c",
                "--req",
                "need=gui mem=4",
                "--",
                "cargo",
                "test"
            ]
        );
        assert_eq!(env(&far, "DEVSCHED_SEG").as_deref(), Some("far"));
        let near = child(exe, None, &segs[1]);
        assert_eq!(args(&near), ["--req", "local", "--", "gradle", "check"]);
        assert_eq!(env(&near, "DEVSCHED_SEG").as_deref(), Some("near"));
        assert_eq!(
            args(&child(exe, None, &segs[2])),
            ["--", "true"],
            "没写申请词 ⇒ 不带 --req"
        );
    }

    #[test]
    fn outputs_are_labelled_and_all_segments_finish_before_the_tail() {
        let segs = parse("slow -- x\nred -- y\n").unwrap();
        let mk = |s: &Seg| {
            let mut c = Command::new("sh");
            let script = if s.name == "slow" {
                "sleep 0.3; echo one; echo two"
            } else {
                "echo boom >&2; exit 3"
            };
            c.args(["-c", script]);
            c
        };
        let (mut out, mut err) = (Buf::default(), Buf::default());
        assert_eq!(run(&segs, &mk, &mut out, &mut err), 3);
        assert_eq!(out.text(), "[slow] one\n[slow] two\n", "慢的那段也收齐了");
        let e = err.text();
        assert!(e.contains("[red] boom\n"), "{e}");
        assert!(
            e.contains("段 slow：退出码 0") && e.contains("段 red：退出码 3"),
            "{e}"
        );
        assert_eq!(
            e.trim_end().lines().last(),
            Some("[devsched] 分段：red 退出码 3")
        );
        let ok = |_: &Seg| Command::new("true");
        let (mut out, mut err) = (Buf::default(), Buf::default());
        assert_eq!(run(&segs, &ok, &mut out, &mut err), 0);
        assert!(!err.text().contains(TAIL), "{}", err.text());
    }
}
