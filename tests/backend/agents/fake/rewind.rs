//! 假 agent 的回退菜单（[`FACE`]）与它的一个终端（[`FakeTerm`]）：屏字 · 键 · 确认页那几项都与 Claude 不同形，
//! 通用层的回退那一串（`control/sessions/launch/rewind.rs`）拿它跑 —— 跑得通才算那一串没认 Claude 的字。
//!
//! | 样子 | Claude | 本假 agent |
//! |---|---|---|
//! | 输入行 | `> …`（横线框里） | `fake> …` |
//! | 在出字 | `esc to interrupt` | `~ working (ctrl-c stops)` |
//! | 回退列表 | 标题 `Rewind`、选中标 `❯`、末行 `(current)` | 标题 `<< go back to >>`、`[x]` / `[ ]`、末行 `<now>` |
//! | 确认页 | `❯ 1. Restore conversation` … | 标题 `<< then what >>`、`(*)` / `( )` |
//! | 退一层 · 打断 | Esc · Esc | ← · Ctrl-C |
//!
//! 终端按收到的键改自己的状态，像那一家那样：两下 Esc 被并成一下时列表不出来、输入行上按 ↑ 调出输入历史、
//! 有字时按 Enter 就把它说出去 —— 通用层哪一步没核对就按，判据当场看得见。
//! 终端接上控制面那个口子（`RewindIo`）的那一半住 `rewind_io.rs`，挂在 `control/sessions/launch/rewind.rs` 底下。

use crate::agents::{RewindChoice, RewindFace, RewindItem, RewindRow, RewindScreen};
use cmd_wire::sessions::launch::rewind::RewindHow;
use cmd_wire::sessions::session::{ScreenLine, Span};

const PROMPT: &str = "fake> ";
const BUSY: &str = "~ working (ctrl-c stops)";
const LIST_TITLE: &str = "<< go back to >>";
const CONFIRM_TITLE: &str = "<< then what >>";
const NOW_ROW: &str = "<now>";
/// 确认页上引着那一句的那一行的头。
const QUOTE: &str = "> ";
/// 确认页那几项（「连文件一起」只在那一句之后改过文件时有）。
const TALK: &str = "talk only";
const FILES: &str = "talk + files";
const NEVER: &str = "forget it";
/// 列表上一句最多显示几个字（多了截短、加 `…`）。
const ROW_CHARS: usize = 12;

/// 本假 agent 的回退菜单。
pub const FACE: RewindFace = RewindFace {
    open: &["esc", "esc"],
    open_gap_ms: 40,
    up: "up",
    down: "down",
    enter: "enter",
    back: "left",
    interrupt: Some("ctrl-c"),
    erase: Some("backspace"),
    read,
    choices: CHOICES,
};

const CHOICES: &[RewindChoice] = &[
    RewindChoice {
        how: RewindHow::Conversation,
        label: TALK,
        text: || "fake: talk only".to_string(),
        default: true,
    },
    RewindChoice {
        how: RewindHow::CodeAndConversation,
        label: FILES,
        text: || "fake: talk + files".to_string(),
        default: false,
    },
];

/// 一行里不暗的那几个字（这一家的灰字建议画成暗字，不是人打的）。
fn undimmed(l: &ScreenLine) -> String {
    let dim = |i: usize| {
        l.spans
            .iter()
            .flatten()
            .any(|s| s.dim && s.from <= i && i < s.to)
    };
    l.text
        .chars()
        .enumerate()
        .filter(|(i, _)| !dim(*i))
        .map(|(_, c)| c)
        .collect()
}

/// 认屏（这一家自己的样子）。
pub(crate) fn read(lines: &[ScreenLine]) -> RewindScreen {
    let lines: Vec<String> = lines.iter().map(undimmed).collect();
    let at = |title: &str| lines.iter().position(|l| l.trim() == title);
    if let Some(t) = at(LIST_TITLE) {
        let rows = lines[t + 1..]
            .iter()
            .filter_map(|l| {
                let l = l.trim();
                let (selected, rest) = if let Some(r) = l.strip_prefix("[x] ") {
                    (true, r)
                } else {
                    (false, l.strip_prefix("[ ] ")?)
                };
                Some(RewindRow {
                    text: rest.to_string(),
                    selected,
                    current: rest == NOW_ROW,
                })
            })
            .collect::<Vec<_>>();
        return if rows.is_empty() {
            RewindScreen::Menu
        } else {
            RewindScreen::List { rows }
        };
    }
    if let Some(t) = at(CONFIRM_TITLE) {
        let quote = lines[t + 1..]
            .iter()
            .find_map(|l| l.trim().strip_prefix(QUOTE))
            .map(str::to_string);
        let items = lines[t + 1..]
            .iter()
            .filter_map(|l| {
                let l = l.trim();
                let (selected, rest) = if let Some(r) = l.strip_prefix("(*) ") {
                    (true, r)
                } else {
                    (false, l.strip_prefix("( ) ")?)
                };
                Some(RewindItem {
                    label: rest.to_string(),
                    selected,
                })
            })
            .collect::<Vec<_>>();
        return if items.is_empty() {
            RewindScreen::Menu
        } else {
            RewindScreen::Confirm { items, quote }
        };
    }
    let typed = lines
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix(PROMPT.trim_end()))
        .map(|rest| rest.trim().to_string());
    if lines.iter().any(|l| l.trim() == BUSY) {
        return RewindScreen::Busy {
            typed: typed.unwrap_or_default(),
        };
    }
    match typed {
        Some(typed) => RewindScreen::Prompt { typed },
        None => RewindScreen::Unknown,
    }
}

/// 此刻在哪一屏。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Prompt,
    List { sel: usize },
    Confirm { line: usize, sel: usize },
}

/// 主线上的一句：id · 字 · 这一句之后改没改过文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub uuid: String,
    pub text: String,
    pub files: bool,
}

/// 假 agent 的一个终端：收键改状态、收字记进主线。
#[derive(Debug, Clone)]
pub struct FakeTerm {
    /// 主线上人说过的那几句。
    pub said: Vec<Line>,
    /// 输入行里的字。
    pub typed: String,
    /// 主 agent 在出字；打断时 `interrupted` 那一句放回输入行。
    pub busy: bool,
    pub interrupted: Option<String>,
    /// 回退列表的标题换了样子（那一家升级了）。
    pub new_look: bool,
    /// 调出菜单那两下被并成一下（tmux escape-time）。
    pub merge_open: bool,
    /// 退完之后把原句填回输入行。
    pub refill: bool,
    /// 输入行空着时画的灰字建议（暗字；人没打）。
    pub ghost: Option<String>,
    /// 输入行只露出末尾这么多个字（框窄、长句滚出去了）。
    pub tail: Option<usize>,
    /// 删字键不起作用。
    pub deaf_erase: bool,
    /// 只在列表上有、记录里没有的行：`(i, 字)` ＝ 画在主线第 i 句之前（如 `/resume …`）。
    pub list_only: Vec<(usize, String)>,
    /// 记录里有、列表不画的那几句（主线下标）。
    pub unlisted: Vec<usize>,
    /// 确认页引着的不是选中那一句（核对那一道该拦下）。
    pub wrong_quote: bool,
    /// 打断之后被打断的那一句晚一帧才放回（先画一帧空输入行）。
    pub late_putback: bool,
    /// 等下一次重画才放回的那一句。
    pending_putback: Option<String>,
    /// 收到的每一个键（照先后）。
    pub keys: Vec<String>,
    /// 送进来的每一句。
    pub typed_in: Vec<String>,
    /// 退过几回、每回退的是哪一种。
    pub restored: Vec<&'static str>,
    mode: Mode,
    esc_once: bool,
    next: usize,
}

impl FakeTerm {
    /// 主线上已说过 `lines` 那几句（id 依次为 `u1`、`u2` …）。
    pub fn with(lines: &[&str]) -> Self {
        let said = lines
            .iter()
            .enumerate()
            .map(|(i, t)| Line {
                uuid: format!("u{}", i + 1),
                text: (*t).to_string(),
                files: false,
            })
            .collect();
        Self {
            said,
            typed: String::new(),
            busy: false,
            interrupted: None,
            new_look: false,
            merge_open: false,
            refill: false,
            ghost: None,
            tail: None,
            deaf_erase: false,
            list_only: Vec::new(),
            unlisted: Vec::new(),
            wrong_quote: false,
            late_putback: false,
            pending_putback: None,
            keys: Vec::new(),
            typed_in: Vec::new(),
            restored: Vec::new(),
            mode: Mode::Prompt,
            esc_once: false,
            next: lines.len(),
        }
    }

    fn row(text: &str) -> String {
        if text.chars().count() > ROW_CHARS {
            format!("{}…", text.chars().take(ROW_CHARS).collect::<String>())
        } else {
            text.to_string()
        }
    }

    /// 列表上画的那几行（先说的在上，末行「此刻」）：每行 ＝（字, 是主线第几句；只在列表上有的 · 此刻 ⇒ `None`）。
    fn rows(&self) -> Vec<(String, Option<usize>)> {
        let mut out = Vec::new();
        for (i, l) in self.said.iter().enumerate() {
            for (at, t) in &self.list_only {
                if *at == i {
                    out.push((t.clone(), None));
                }
            }
            if !self.unlisted.contains(&i) {
                out.push((Self::row(&l.text), Some(i)));
            }
        }
        out.push((NOW_ROW.to_string(), None));
        out
    }

    /// 刚弹出来选中的那一行（此刻）。
    fn last_row(&self) -> usize {
        self.rows().len() - 1
    }

    /// 打断那一下（被打断的那一句接在人写着的字后面放回；晚一帧的等下一次重画）。
    fn interrupt(&mut self) {
        self.busy = false;
        let back = self.interrupted.take().unwrap_or_default();
        if self.late_putback {
            self.pending_putback = Some(back);
        } else {
            self.typed.push_str(&back);
        }
    }

    /// 等一次重画：有晚一帧放回的那一句 ⇒ 放回、算重画了。
    pub fn redraw(&mut self) -> bool {
        match self.pending_putback.take() {
            Some(back) => {
                self.typed.push_str(&back);
                true
            }
            None => false,
        }
    }

    fn items(&self, line: usize) -> Vec<&'static str> {
        let files = self.said.get(line).is_some_and(|l| l.files);
        let mut v = vec![TALK];
        if files {
            v.push(FILES);
        }
        v.push(NEVER);
        v
    }

    /// 说出一句（主线上接一句）。
    fn submit(&mut self, text: String) {
        self.next += 1;
        self.said.push(Line {
            uuid: format!("u{}", self.next),
            text,
            files: false,
        });
    }

    /// 送进来一句：记下；停在输入行上、没在出字 ⇒ 连同输入行里原有的字一起说出去。
    pub fn type_in(&mut self, text: &str) {
        self.typed_in.push(text.to_string());
        if self.mode == Mode::Prompt && !self.busy {
            let t = format!("{}{text}", std::mem::take(&mut self.typed));
            self.submit(t);
        }
    }

    /// 此刻那一屏（灰字建议那一截带暗属性，别的不带属性）。
    pub fn drawn(&self) -> Vec<ScreenLine> {
        let plain = |text: String| ScreenLine { text, spans: None };
        let mut out: Vec<ScreenLine> = self.text_lines().into_iter().map(plain).collect();
        if let (Mode::Prompt, false, true, Some(g)) =
            (self.mode, self.busy, self.typed.is_empty(), &self.ghost)
        {
            let from = PROMPT.chars().count();
            let last = out.last_mut().expect("输入行在最后");
            last.text.push_str(g);
            last.spans = Some(vec![Span {
                from,
                to: from + g.chars().count(),
                dim: true,
                ..Span::default()
            }]);
        }
        out
    }

    fn text_lines(&self) -> Vec<String> {
        let mut out = vec!["fake agent v0".to_string()];
        match self.mode {
            Mode::Prompt => {
                if self.busy {
                    out.push(BUSY.to_string());
                }
                let n = self.typed.chars().count();
                let shown: String = self
                    .typed
                    .chars()
                    .skip(n.saturating_sub(self.tail.unwrap_or(n)))
                    .collect();
                out.push(format!("{PROMPT}{shown}"));
            }
            Mode::List { sel } => {
                out.push(LIST_TITLE.to_string());
                // 换了样子（那一家升级了）：标题照旧，选中标换了 ⇒ 认得出是菜单、认不出是哪一页。
                let (on, off) = if self.new_look {
                    ("<x>", "< >")
                } else {
                    ("[x]", "[ ]")
                };
                for (i, (r, _)) in self.rows().into_iter().enumerate() {
                    out.push(format!(" {} {r}", if i == sel { on } else { off }));
                }
            }
            Mode::Confirm { line, sel } => {
                out.push(CONFIRM_TITLE.to_string());
                let quoted = if self.wrong_quote {
                    (line + 1) % self.said.len().max(1)
                } else {
                    line
                };
                if let Some(l) = self.said.get(quoted) {
                    out.push(format!(" {QUOTE}{}", l.text));
                }
                for (i, it) in self.items(line).into_iter().enumerate() {
                    out.push(format!(" {} {it}", if i == sel { "(*)" } else { "( )" }));
                }
            }
        }
        out
    }

    pub fn key(&mut self, key: &str) {
        self.keys.push(key.to_string());
        // 晚一帧的那一句不等人：下一个键到之前它已经放回了。
        self.redraw();
        match self.mode {
            Mode::Prompt if self.busy => {
                if key == "ctrl-c" {
                    self.interrupt();
                }
            }
            Mode::Prompt => match key {
                "esc" if self.typed.is_empty() => {
                    if self.esc_once {
                        self.esc_once = false;
                        if self.merge_open {
                            self.merge_open = false;
                        } else {
                            self.mode = Mode::List {
                                sel: self.last_row(),
                            };
                        }
                    } else {
                        self.esc_once = true;
                    }
                }
                "backspace" if !self.deaf_erase => {
                    self.typed.pop();
                }
                // 输入历史：调出上一句。
                "up" => self.typed = self.said.last().map(|l| l.text.clone()).unwrap_or_default(),
                "enter" if !self.typed.is_empty() => {
                    let t = std::mem::take(&mut self.typed);
                    self.submit(t);
                }
                _ => {}
            },
            Mode::List { sel } => match key {
                "up" => {
                    self.mode = Mode::List {
                        sel: sel.saturating_sub(1),
                    }
                }
                "down" => {
                    self.mode = Mode::List {
                        sel: (sel + 1).min(self.last_row()),
                    }
                }
                "enter" => match self.rows().get(sel).and_then(|r| r.1) {
                    Some(line) => self.mode = Mode::Confirm { line, sel: 0 },
                    None => self.mode = Mode::Prompt,
                },
                "left" => self.mode = Mode::Prompt,
                _ => {}
            },
            Mode::Confirm { line, sel } => {
                let items = self.items(line);
                match key {
                    "up" => {
                        self.mode = Mode::Confirm {
                            line,
                            sel: sel.saturating_sub(1),
                        }
                    }
                    "down" => {
                        self.mode = Mode::Confirm {
                            line,
                            sel: (sel + 1).min(items.len() - 1),
                        }
                    }
                    "left" => {
                        let sel = self
                            .rows()
                            .iter()
                            .position(|r| r.1 == Some(line))
                            .unwrap_or(0);
                        self.mode = Mode::List { sel };
                    }
                    "enter" => {
                        let it = items[sel];
                        self.mode = Mode::Prompt;
                        if it != NEVER {
                            let original = self.said[line].text.clone();
                            self.said.truncate(line);
                            self.restored.push(it);
                            if self.refill {
                                self.typed = original;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if key != "esc" {
            self.esc_once = false;
        }
    }
}

/// 假终端画出来的每一屏，它自己的认屏都认得出（判据拿它当 Claude 的替身之前先自检）。
#[test]
fn the_fake_reads_back_every_screen_it_draws() {
    let mut t = FakeTerm::with(&["一", "二"]);
    assert_eq!(
        read(&t.drawn()),
        RewindScreen::Prompt {
            typed: String::new()
        }
    );
    t.ghost = Some("下一句".to_string());
    assert_eq!(
        read(&t.drawn()),
        RewindScreen::Prompt {
            typed: String::new()
        },
        "灰字建议不是人打的字"
    );
    t.busy = true;
    t.typed = "草稿".to_string();
    assert_eq!(
        read(&t.drawn()),
        RewindScreen::Busy {
            typed: "草稿".to_string()
        },
        "在跑时框里人写着的字照读"
    );
    t.typed.clear();
    t.busy = false;
    t.key("esc");
    t.key("esc");
    assert!(
        matches!(read(&t.drawn()), RewindScreen::List { rows } if rows.len() == 3 && rows[2].current && rows[2].selected)
    );
    t.key("up");
    t.key("enter");
    assert!(
        matches!(read(&t.drawn()), RewindScreen::Confirm { items, quote } if items[0].label == TALK && items[0].selected && quote.as_deref() == Some("二"))
    );
    t.new_look = true;
    t.key("left");
    assert_eq!(
        read(&t.drawn()),
        RewindScreen::Menu,
        "换了样子的列表：认得出是菜单、认不出是哪一页"
    );
}
