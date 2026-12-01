//! 画布：没有控件树时的那一种。交回的「控件」是认出的字（角色 `text`）：PATH 上有 `tesseract` ⇒ `canvas+ocr`；没有 ⇒ `canvas`、一个字都不交。
//! 窗口也归这里：经 `xdotool` 问指针下的窗口、按标题找回一个窗口的框；那台没有 `xdotool` ⇒ 不知道（调用方拿整块屏当窗口）。

use super::template::{self, Frame};
use super::tree::{Rect, Tree, Widget, Window, CANVAS, CANVAS_OCR};
use crate::platform::child::{Child, Deadline};
use std::ffi::OsStr;

/// 一次 OCR 的期限。
const OCR_WITHIN: Deadline = Deadline::secs(8);
/// 问一下 xdotool 的期限。
const XDOTOOL_WITHIN: Deadline = Deadline::secs(5);

/// 那块屏的 X 显示与口令（起 xdotool 要带）。
#[derive(Debug, Clone, Default)]
pub struct Display {
    pub display: u32,
    pub xauth: String,
}

/// 这一刻的「树」：认得出的字（有 tesseract）或空树。
pub fn snapshot(frame: &Frame, path: Option<&OsStr>) -> Tree {
    if !crate::run::on_path("tesseract", path) {
        return Tree {
            adapter: CANVAS.to_string(),
            widgets: Vec::new(),
        };
    }
    let words = template::encode(frame)
        .ok()
        .and_then(|png| ocr(&png, &langs()))
        .map(|tsv| parse_tsv(&tsv))
        .unwrap_or_default();
    Tree {
        adapter: CANVAS_OCR.to_string(),
        widgets: words,
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "画布认字：起 PATH 上的 tesseract（只读入它从标准输入收的那张 PNG，标准输出交回字与框）"
)]
fn tesseract() -> Child {
    Child::new("tesseract")
}

/// 装了中文包就带上中文。
fn langs() -> String {
    let listed = tesseract()
        .args(["--list-langs"])
        .run(XDOTOOL_WITHIN)
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    if listed.lines().any(|l| l.trim() == "chi_sim") {
        "chi_sim+eng".to_string()
    } else {
        "eng".to_string()
    }
}

fn ocr(png: &[u8], langs: &str) -> Option<String> {
    tesseract()
        .args(["stdin", "stdout", "-l", langs, "tsv"])
        .stdin_bytes(png.to_vec())
        .run(OCR_WITHIN)
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn cjk(c: char) -> bool {
    matches!(c as u32, 0x3000..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef)
}

/// tesseract 的 tsv：同一行（块 · 段 · 行）的词并成一段字，框取并集。
pub fn parse_tsv(tsv: &str) -> Vec<Widget> {
    let mut lines: Vec<((u32, u32, u32), String, Rect)> = Vec::new();
    for l in tsv.lines().skip(1) {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 12 || c[0] != "5" {
            continue;
        }
        let text = c[11].trim();
        let conf: f64 = c[10].parse().unwrap_or(-1.0);
        if text.is_empty() || conf < 0.0 {
            continue;
        }
        let n = |i: usize| c[i].parse::<i32>().unwrap_or(0);
        let key = (n(2) as u32, n(3) as u32, n(4) as u32);
        let r = Rect {
            x: n(6),
            y: n(7),
            w: n(8),
            h: n(9),
        };
        match lines.iter_mut().find(|(k, ..)| *k == key) {
            Some((_, s, b)) => {
                let glue =
                    s.chars().last().is_some_and(cjk) && text.chars().next().is_some_and(cjk);
                if !glue {
                    s.push(' ');
                }
                s.push_str(text);
                let (x1, y1) = ((b.x + b.w).max(r.x + r.w), (b.y + b.h).max(r.y + r.h));
                b.x = b.x.min(r.x);
                b.y = b.y.min(r.y);
                b.w = x1 - b.x;
                b.h = y1 - b.y;
            }
            None => lines.push((key, text.to_string(), r)),
        }
    }
    lines
        .into_iter()
        .map(|(_, name, rect)| Widget {
            role: "text".to_string(),
            name,
            rect,
            depth: 1,
            ..Widget::default()
        })
        .collect()
}

#[expect(
    clippy::disallowed_methods,
    reason = "画布的窗口：起 PATH 上的 xdotool 问那块屏上的窗口（只读：位置 · 框 · 标题），环境只带那块屏的 DISPLAY 与口令"
)]
fn xdotool(d: &Display) -> Child {
    Child::new("xdotool")
        .env("DISPLAY", format!(":{}", d.display))
        .env("XAUTHORITY", &d.xauth)
}

fn ask(d: &Display, args: &[&str]) -> Option<String> {
    xdotool(d)
        .args(args)
        .run(XDOTOOL_WITHIN)
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// `--shell` 那一形里某个键的值。
fn shell_value(out: &str, key: &str) -> Option<i32> {
    out.lines()
        .find_map(|l| l.strip_prefix(&format!("{key}=")))
        .and_then(|v| v.trim().parse().ok())
}

fn window_of(d: &Display, id: &str) -> Option<Window> {
    let g = ask(d, &["getwindowgeometry", "--shell", id])?;
    let title = ask(d, &["getwindowname", id]).unwrap_or_default();
    Some(Window {
        app: String::new(),
        title: title.trim().to_string(),
        rect: Rect {
            x: shell_value(&g, "X")?,
            y: shell_value(&g, "Y")?,
            w: shell_value(&g, "WIDTH")?,
            h: shell_value(&g, "HEIGHT")?,
        },
    })
}

/// 指针此刻所在的窗口。
pub fn window_at(d: &Display, path: Option<&OsStr>) -> Option<Window> {
    if !crate::run::on_path("xdotool", path) {
        return None;
    }
    let out = ask(d, &["getmouselocation", "--shell"])?;
    let id = shell_value(&out, "WINDOW")?.to_string();
    window_of(d, &id)
}

/// 按标题找回一个窗口（看得见的里头头一个）。
pub fn window_named(d: &Display, title: &str, path: Option<&OsStr>) -> Option<Window> {
    if title.is_empty() || !crate::run::on_path("xdotool", path) {
        return None;
    }
    let out = ask(
        d,
        &[
            "search",
            "--onlyvisible",
            "--name",
            &format!("^{}$", regex_quote(title)),
        ],
    )?;
    let id = out.lines().next()?.trim().to_string();
    window_of(d, &id)
}

/// 标题里正则的特殊字转义（xdotool 的 `--name` 收正则）。
fn regex_quote(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if "\\.^$|?*+()[]{}".contains(c) {
            o.push('\\');
        }
        o.push(c);
    }
    o
}
