//! 终端管理 L1 的三条命令：`terminals-list`（名单）· `terminal-preview`（抓一屏）· `terminal-input`（送字 / 送键）。
//!
//! 两个前端共用，**形状与宿主无关**：目标用名单里的不透明句柄（`terminal`）或会话 ID（`sid`）指，
//! 回话不带任何 tmux 目标串。名单经宿主口（`host::arms`，tmux 与托管两种宿主合一份，每行带 `host`；tmux 那一臂列不出 ⇒ 只少那几行、`complete` 为否）。tmux 那一形：挂着 `@ccm_sid` 的窗格各是一个终端（一个 tmux 会话里几个 claude 就几个）；
//! 一个都没挂的 tmux 会话是一个终端（看它当前窗口的当前窗格）。托管那一形抓屏 · 送字经托管口：人打字要先持有输入，
//! 输入队投递那一句不持有（托管口 `say`，持有者敲了半句没回车 ⇒ `waiting`）。
//!
//! # 纪律
//!
//! - **只认名单里的终端**：句柄 / sid 先在这一刻的名单里对上，对上了才对那个窗格的 `#{pane_id}`（没挂 sid 的会话 ⇒ `#{session_id}`）下手；
//!   不收任意 tmux 目标串。
//! - **送字 / 送键过身份门**（与 `launch` 的 `send-into` 同一道：`gate::identity`，含「哪个前端的会话」那一维）；
//!   抓屏只读、不过门。
//! - **先看见再送**：送的时候带上看到的那一屏的指纹（`seen_screen`），画面变了就不送、把新指纹交回去。
//! - 只抓一次、只送一次：轮询归调用方（零定时器）。

// ── 终端一族的子模块（本文件自己是终端管理 L1：名单 · 抓一屏 · 送字送键）──
pub mod capture_pane;
pub mod gate;
// §34 Gate 2 与 tmux 会话名两条规则（原共享 crate `gate-core`：monitor 那一侧的门删了，只剩本层用）。
pub mod gate_rules;
pub mod identity_tag;
pub mod kill;
// 读屏驱动：会话开着时替人按键那几处共用（认目标 · 取屏 · 按键送字 · 等重画 · 等到认得的样子）
pub mod screen_drive;
// 终端实时预览（L2）：订阅一个终端的画面，有变化就推一整屏（tmux 控制模式报变化 · 一帧在途等回执）。
pub mod terminal_follow;
// 终端管理 L1 三条的线上形（入参 · 回包 · 码）与 typed 登记。
pub mod terminals_wire;
pub mod tmux_hook;

use self::gate::{Barred, Who};
use crate::common::time::now_secs;
use crate::common::tmux_utf8::UTF8_CLIENT_FLAG;
use crate::host::tmux::On;
use crate::host::tmux::{rows_found_on, rows_on};
pub(crate) use crate::host::TermRow;
use crate::platform::child::Deadline;
use crate::sessions::terminals::terminals_wire::{
    Ability, Attached, Cursor, Preview, ScreenLine, Sent, SentResult, Span, StartedBy, TermSession,
    TermState, TerminalCan, TerminalInputReq, TerminalItem, TerminalPreviewReq, TerminalsList,
    TerminalsListReq,
};
use copy_core::copy_text;

/// `terminals-list` 整条命令总期限的上限（窗格 · 客户端两发）。
pub const TERMINALS_LIST_CAP: Deadline = Deadline::secs(13);
/// `terminal-preview` 与 `terminal-input` 整条命令总期限的上限（名单两发 ＋ 抓屏 ＋ 问尺寸；名单 · 过门 · 比画面 · 送字 · 送不成再探）。
pub const TERMINAL_PREVIEW_CAP: Deadline = Deadline::secs(18);

/// 命令级错误：码 ＋ 那一句 ＋ 下层原话（抓屏那一处的 tmux stderr 进复制详情）。
use crate::common::said::Said;

/// 要往回看 `asked` 行 ⇒ （给几行, 截没截）：上限就是托管屏留的回滚行数，超了截到它、回话里 `capped: true`。
pub(crate) fn scrollback_of(asked: u64) -> (u32, bool) {
    let limit = crate::host::managed::screen::SCROLLBACK as u64;
    (asked.min(limit) as u32, asked > limit)
}

/// 目标那一格的长度上限（字节）：名单里的句柄 / sid 都远小于它，只防一个巨串。
const MAX_TARGET_BYTES: usize = 256;

/// 送键那张有限键表：线上的名字 → tmux 的键名。不收任意转义串。
pub const KEYS: &[(&str, &str)] = &[
    ("esc", "Escape"),
    ("ctrl-c", "C-c"),
    ("ctrl-d", "C-d"),
    ("up", "Up"),
    ("down", "Down"),
    ("left", "Left"),
    ("right", "Right"),
    ("tab", "Tab"),
    ("shift-tab", "BTab"),
    ("enter", "Enter"),
    ("backspace", "BSpace"),
    ("page-up", "PPage"),
    ("page-down", "NPage"),
];

/// 送不了 / 结束不了的原因：线上形住 `cmd-wire::session`（手机端也吃这两格）。
pub use cmd_wire::sessions::session::Refused;
use cmd_wire::sessions::session::{InputHolder, SentAct, TermInput};

/// 这台已经没有它的终端（名单里没有 · 送的那一刻没了 · 窗格里只剩 shell）：输入队投递那一下恢复再送，换模型 / 权限档记下等恢复，同这一判。
pub fn terminal_gone(why: Option<Refused>) -> bool {
    matches!(why, Some(Refused::NotKnown | Refused::Ended))
}

/// 结局与原因 ⇒ 送完之后出口可以做的下一步（出口照它摆，不按 `why` 自己挑）：
/// 改得了的拒因（画面变了 · 一时认不出 · 不止一个终端）给再发一次；终端可能换了 · 没了 ⇒ 重读名单；画面可能变了 ⇒ 重抓一屏。
/// 输入在别的一端手里 ⇒ 没有下一步：按键照名单 / 实时流的持有者灰着，接管只走［接管输入］。
pub(crate) fn acts_of(result: SentResult, why: Option<Refused>) -> Vec<SentAct> {
    use SentAct::{Recapture, Relist, Retry};
    match (result, why) {
        (SentResult::Delivered, _) => vec![],
        (SentResult::Unsure, _) => vec![Recapture],
        (SentResult::Refused, Some(Refused::ScreenChanged)) => vec![Retry, Recapture],
        (SentResult::Refused, Some(Refused::NotKnown)) => vec![Retry, Relist],
        (SentResult::Refused, Some(Refused::Ambiguous)) => vec![Retry],
        (SentResult::Refused, Some(Refused::Ended)) => vec![Relist],
        (SentResult::Refused, _) => vec![],
    }
}

/// 原因 ⇒ 给人看的那一句。
pub fn no_said(why: Refused) -> String {
    match why {
        Refused::NotYours => copy_text("beTerminal.no.notYours", &[]),
        Refused::NotManaged => copy_text("beTerminal.no.notManaged", &[]),
        Refused::OtherWindows => copy_text("beTerminal.no.otherWindows", &[]),
        Refused::NotKnown | Refused::Ended => copy_text("beTermFollow.end.gone", &[]),
        Refused::Ambiguous => copy_text("terminal.why.ambiguous", &[]),
        Refused::ScreenChanged => copy_text("beTerminal.no.screenChanged", &[]),
        Refused::Waiting => copy_text("beTerminal.no.waiting", &[]),
        Refused::HeldElsewhere => copy_text("beTerminal.no.heldElsewhere", &[]),
        Refused::HostOutdated => copy_text("beTerminal.no.hostOutdated", &[]),
    }
}

/// 输入那一格的成品：托管那一形写出此刻的持有者，`mine` ＝ 后端替这次请求自报的那个前端持有着，`said` 是给人看的那一句。
pub(crate) fn input_of_row(input: &crate::host::Input, requester: Option<&str>) -> TermInput {
    use crate::host::{HeldBy, Input};
    match input {
        Input::Shared => TermInput::Shared,
        Input::Held(by) => {
            use crate::host::managed::{hold, hold::HolderWho, wire::WhoKind};
            let (who, mine) = match by {
                None => (HolderWho::None, false),
                Some(HeldBy::Terminal) => (hold::who_of(WhoKind::Terminal, None), false),
                // 后端替谁持有与「这一问是谁」同一个读法（没报 ⇒ 桌面，同 [`front_of`]）。
                Some(HeldBy::Front(f)) => (
                    hold::who_of(WhoKind::Backend, Some(f)),
                    front_of(requester) == *f,
                ),
            };
            TermInput::Held {
                holder: InputHolder {
                    mine,
                    said: hold::said_of(who, mine),
                },
            }
        }
    }
}

/// 一个终端在名单里的样子（成品）。做不了的写成 `{no: 码, said: 那一句}`。
pub(crate) fn terminal_json(
    row: &TermRow,
    clients: &[(String, u64, u64)],
    requester: Option<&str>,
) -> TerminalItem {
    let who = gate::identity_of(row, requester);
    let input = match who {
        Who::Pass => Ability::Yes,
        Who::OtherClient => crate::sessions::terminals::terminals_wire::refused(Refused::NotYours),
        Who::NotOurs => crate::sessions::terminals::terminals_wire::refused(Refused::NotManaged),
    };
    let end = match who {
        Who::Pass if row.shared || row.windows == 1 => Ability::Yes,
        Who::Pass => crate::sessions::terminals::terminals_wire::refused(Refused::OtherWindows),
        Who::OtherClient => crate::sessions::terminals::terminals_wire::refused(Refused::NotYours),
        Who::NotOurs => crate::sessions::terminals::terminals_wire::refused(Refused::NotManaged),
    };
    let agent = agent_in_front(row);
    let state = match (row.sid.is_empty(), agent) {
        (true, _) => TermState::Idle,
        (false, true) => TermState::Running,
        (false, false) => TermState::ProgramExited,
    };
    let title = if !row.sid.is_empty() && agent && !row.title.is_empty() {
        row.title.clone()
    } else {
        row.program.clone()
    };
    let nonempty = |s: &str| (!s.is_empty()).then(|| s.to_string());
    TerminalItem {
        terminal: row.handle(),
        host: row.host,
        name: row.name.clone(),
        title,
        program: row.program.clone(),
        cwd: row.cwd.clone(),
        session: nonempty(&row.sid).map(|sid| TermSession {
            sid,
            agent: nonempty(&row.agent).map(Into::into),
        }),
        started_by: StartedBy {
            client: nonempty(&row.client),
            mine: who == Who::Pass,
        },
        clients: clients
            .iter()
            .filter(|(id, _, _)| *id == row.id)
            .map(|(_, since, _)| Attached {
                kind: "terminal-window".to_string(),
                since: *since,
            })
            .collect(),
        input: input_of_row(&row.input, requester),
        state,
        // 抓屏不过身份门、恒可用 ⇒ 不在这里占一格（`can` 只放会随调用方 / 此刻变的能力）。
        can: TerminalCan { input, end },
    }
}

/// 名单里的一个终端，后端自己用的那一份：线上那一行 ＋ 最近动静（秒；终端板排先后、写行尾时刻用，不上线）。
#[derive(Debug, Clone)]
pub struct TermRowed {
    pub item: TerminalItem,
    pub last_activity: u64,
}

/// 这台的终端名单，后端自己用的那一份（[`TermRowed`] 一个终端一条 · 有没有问全）。
#[derive(Debug, Clone)]
pub struct TermRows {
    pub rows: Vec<TermRowed>,
    pub complete: bool,
}

impl TermRows {
    /// 线上那一份（`terminals-list` 的回包）：去掉不上线的格。
    pub fn wire(self) -> TerminalsList {
        TerminalsList {
            terminals: self.rows.into_iter().map(|r| r.item).collect(),
            complete: self.complete,
        }
    }
}

/// 名单的成品构造器（纯，唯一一处）：每个终端一条（[`terminal_json`] ＋ 它的最近动静）。
pub fn rows_reply(
    rows: &[TermRow],
    clients: &[(String, u64, u64)],
    complete: bool,
    requester: Option<&str>,
) -> TermRows {
    TermRows {
        rows: rows
            .iter()
            .map(|r| TermRowed {
                item: terminal_json(r, clients, requester),
                last_activity: r.activity,
            })
            .collect(),
        complete,
    }
}

/// `terminals-list` 的成品构造器（纯）：[`rows_reply`] 的线上那一份。
pub fn list_reply(
    rows: &[TermRow],
    clients: &[(String, u64, u64)],
    complete: bool,
    requester: Option<&str>,
) -> TerminalsList {
    rows_reply(rows, clients, complete, requester).wire()
}

/// 这台的终端名单（后端自己用的那一份）。`client`（自报的前端）决定每一行的 `mine` 与 `can`。
pub fn listed_on(on: On<'_>, req: &TerminalsListReq) -> Result<TermRows, Said> {
    listed_with(on, req, &table_here)
}

/// [`listed_on`] 的本体：`live` 取持着会话的活进程那一份活会话表（[`Live`]）。
fn listed_with(on: On<'_>, req: &TerminalsListReq, live: Live<'_>) -> Result<TermRows, Said> {
    listed_among(on, &crate::host::managed::listed, req, live)
}

/// [`listed_with`] 的本体，托管那一臂由调用方交（生产 = [`crate::host::managed::listed`]；判据交假托管）。
pub(crate) fn listed_among(
    on: On<'_>,
    managed: &dyn Fn() -> crate::host::managed::Hosted,
    req: &TerminalsListReq,
    live: Live<'_>,
) -> Result<TermRows, Said> {
    let requester = gate::requester(req.client.as_deref())?;
    let crate::host::Arms {
        tmux,
        managed: hosted,
    } = crate::host::arms(on, managed);
    // 这条命令的期限剩时为 0 ⇒ 那一臂的到点是整条到点（同帧面 · CLI 面的期限口），不折成部分名单；
    // 期限还有剩、只是那一臂自己卡住 ⇒ 照 `listed()` 部分名单。
    let tmux = match tmux {
        Err(f)
            if f.code.as_deref() == Some(crate::platform::child::TIMED_OUT)
                && crate::platform::child::budget_spent() =>
        {
            return Err(f);
        }
        t => t,
    };
    let (rows, clients, complete) = crate::host::Arms {
        tmux,
        managed: hosted,
    }
    .listed();
    let rows = with_front_agent(rows, live);
    Ok(rows_reply(&rows, &clients, complete, requester.as_deref()))
}

/// `terminals-list` 的本体：[`listed_on`] 那一份的线上那一份。
pub fn list_on(on: On<'_>, req: &TerminalsListReq) -> Result<TerminalsList, Said> {
    listed_on(on, req).map(TermRows::wire)
}

/// 目标怎么指：恰好给一个（`terminal` 句柄 · `sid` 会话 ID）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Handle(String),
    Sid(String),
}

/// 入参里那两格（typed 那三条已经按类型解好）⇒ 目标：恰给一个、非空、不超长。
pub(crate) fn target(terminal: Option<&str>, sid: Option<&str>) -> Result<Target, Said> {
    let ok = |s: &str| !s.is_empty() && s.len() <= MAX_TARGET_BYTES;
    match (terminal, sid) {
        (Some(h), None) if ok(h) => Ok(Target::Handle(h.to_string())),
        (None, Some(s)) if ok(s) => Ok(Target::Sid(s.to_string())),
        _ => Err(bad_target()),
    }
}

fn bad_target() -> Said {
    crate::common::said::Said::new(
        "bad_target",
        crate::common::contract::malformed_said(
            "give exactly one of `terminal` (a handle from terminals-list) / `sid` (a non-empty string)",
        ),
    )
}

/// 名单里对上那一个：句柄恰好一个；sid ＝ 挂着它（`@ccm_sid`）的那个窗格，多个 ⇒ 说不准。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found<'a> {
    One(&'a TermRow),
    NotKnown,
    Ambiguous,
}

/// [`find`] 对上恰好一个 ⇒ 那一行；认不到 · 认不准 ⇒ `not_known` · `ambiguous`（这两句只在这里说）。
pub(crate) fn find_one<'a>(rows: &'a [TermRow], t: &Target) -> Result<&'a TermRow, Said> {
    match find(rows, t) {
        Found::One(r) => Ok(r),
        Found::NotKnown => Err(not_known("not_known")),
        Found::Ambiguous => Err(ambiguous()),
    }
}

/// 不止一个终端挂着这个 sid。
fn ambiguous() -> Said {
    crate::common::said::Said::new(
        "ambiguous",
        crate::common::contract::malformed_said(
            "more than one terminal carries this sid; point at one by `terminal`",
        ),
    )
}

pub(crate) fn find<'a>(rows: &'a [TermRow], t: &Target) -> Found<'a> {
    let hits: Vec<&TermRow> = rows
        .iter()
        .filter(|r| match t {
            Target::Handle(h) => r.handle() == *h,
            Target::Sid(s) => r.sid == *s,
        })
        .collect();
    match hits.as_slice() {
        [one] => Found::One(one),
        [] => Found::NotKnown,
        _ => Found::Ambiguous,
    }
}

/// 那个窗格此刻的宽 · 高 · 光标列 · 光标行 · 光标可见（`display-message -p`，只读）。
const GEOMETRY_FMT: &str =
    "#{pane_width}\t#{pane_height}\t#{cursor_x}\t#{cursor_y}\t#{cursor_flag}";

/// 一次预览：那一屏的原文（可能带 SGR）＋ 尺寸与光标。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub text: String,
    pub cols: u32,
    pub rows: u32,
    pub cursor_x: u32,
    pub cursor_y: u32,
    pub cursor_visible: bool,
}

/// 抓一次预览（`id` 是名单里那个终端的句柄：窗格的 `#{pane_id}` 或会话的 `#{session_id}`）：先抓屏（`capture_pane` 那一处）、再问尺寸与光标；
/// 两下都只读。问尺寸那一下回空 ⇒ 会话在两下之间没了 ⇒ `no_such_session`。
fn view_on(on: On<'_>, id: &str, color: bool, back: u32) -> Result<View, Said> {
    let text =
        crate::sessions::terminals::capture_pane::capture_with_on(on.socket, id, color, back)?;
    let gone = || {
        crate::common::said::Said::new(
            "no_such_session",
            crate::common::contract::malformed_said(
                "the terminal went away while it was being read",
            ),
        )
    };
    let out = on
        .read(&[
            UTF8_CLIENT_FLAG,
            "display-message",
            "-p",
            "-t",
            id,
            GEOMETRY_FMT,
        ])
        .map_err(crate::host::tmux::tmux_unavailable)?;
    let geo = String::from_utf8_lossy(&out.stdout);
    let n: Vec<u32> = geo
        .trim_end_matches(['\n', '\r'])
        .split('\t')
        .map(|x| x.trim().parse().unwrap_or(u32::MAX))
        .collect();
    match n.as_slice() {
        [cols, rows, x, y, flag] if out.status.success() && !n.contains(&u32::MAX) => Ok(View {
            text,
            cols: *cols,
            rows: *rows,
            cursor_x: *x,
            cursor_y: *y,
            cursor_visible: *flag == 1,
        }),
        _ => Err(gone()),
    }
}

/// 一屏的指纹：去掉颜色、每行去掉行尾空白、只看可见那几行（最后 `rows` 行），FNV-1a 64 位。
/// 预览给出它；送字送键时带回来比，画面变了就不送。
pub(crate) fn fingerprint(plain_lines: &[String], rows: u32) -> String {
    let skip = plain_lines.len().saturating_sub(rows as usize);
    let shown: Vec<&str> = plain_lines[skip..].iter().map(|l| l.trim_end()).collect();
    format!(
        "{:016x}",
        cmd_wire::fnv::fnv1a64(shown.join("\n").as_bytes())
    )
}

/// 抓回来的原文按行切（去掉最后那个换行带出来的空行）。
fn split_lines(text: &str) -> Vec<&str> {
    let mut v: Vec<&str> = text.split('\n').collect();
    if v.last() == Some(&"") {
        v.pop();
    }
    v
}

/// 一段 SGR 属性。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Style {
    fg: Option<String>,
    bg: Option<String>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    inverse: bool,
}

const NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

/// 256 色里的一格 ⇒ 16 色名或 `#rrggbb`。
fn color_256(n: u32) -> String {
    match n {
        0..=7 => NAMES[n as usize].into(),
        8..=15 => format!("bright-{}", NAMES[(n - 8) as usize]),
        16..=231 => {
            let lv = |x: u32| if x == 0 { 0 } else { 55 + 40 * x };
            let i = n - 16;
            format!("#{:02x}{:02x}{:02x}", lv(i / 36), lv(i / 6 % 6), lv(i % 6))
        }
        _ => {
            let g = 8 + 10 * (n.min(255) - 232);
            format!("#{g:02x}{g:02x}{g:02x}")
        }
    }
}

impl Style {
    fn is_plain(&self) -> bool {
        *self == Style::default()
    }

    /// 吃一串 SGR 参数（`ESC [ … m` 里那一段）。
    fn apply(&mut self, params: &str) {
        let p: Vec<u32> = params
            .split([';', ':'])
            .map(|x| x.parse().unwrap_or(0))
            .collect();
        let mut i = 0;
        while i < p.len() {
            let ext = |at: usize| -> (Option<String>, usize) {
                match p.get(at + 1) {
                    Some(5) => (p.get(at + 2).map(|n| color_256(*n)), 3),
                    Some(2) => match (p.get(at + 2), p.get(at + 3), p.get(at + 4)) {
                        (Some(r), Some(g), Some(b)) => (
                            Some(format!(
                                "#{:02x}{:02x}{:02x}",
                                r.min(&255),
                                g.min(&255),
                                b.min(&255)
                            )),
                            5,
                        ),
                        _ => (None, p.len()),
                    },
                    _ => (None, p.len()),
                }
            };
            let mut step = 1;
            match p[i] {
                0 => *self = Style::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                7 => self.inverse = true,
                22 => (self.bold, self.dim) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                27 => self.inverse = false,
                n @ 30..=37 => self.fg = Some(NAMES[(n - 30) as usize].into()),
                n @ 90..=97 => self.fg = Some(format!("bright-{}", NAMES[(n - 90) as usize])),
                39 => self.fg = None,
                n @ 40..=47 => self.bg = Some(NAMES[(n - 40) as usize].into()),
                n @ 100..=107 => self.bg = Some(format!("bright-{}", NAMES[(n - 100) as usize])),
                49 => self.bg = None,
                38 => (self.fg, step) = ext(i),
                48 => (self.bg, step) = ext(i),
                _ => {}
            }
            i += step;
        }
    }

    fn span(&self, from: usize, to: usize) -> Span {
        Span {
            from,
            to,
            fg: self.fg.clone(),
            bg: self.bg.clone(),
            bold: self.bold,
            dim: self.dim,
            italic: self.italic,
            underline: self.underline,
            inverse: self.inverse,
        }
    }
}

/// 带 SGR 的一行 ⇒ `(纯文字, 属性段)`。属性段按字符列计（`from` 含、`to` 不含），默认样子不出段；
/// 别的转义（OSC 等）丢掉。行与行之间属性接着传（`style` 由调用方带着走）。
fn parse_line(raw: &str, style: &mut Style) -> (String, Vec<Span>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut col = 0usize;
    let mut start = 0usize;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            text.push(c);
            col += 1;
            continue;
        }
        match chars.next() {
            Some('[') => {
                let mut params = String::new();
                let mut fin = None;
                for d in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&d) {
                        fin = Some(d);
                        break;
                    }
                    params.push(d);
                }
                if fin == Some('m') {
                    let before = style.clone();
                    style.apply(&params);
                    if *style != before {
                        if !before.is_plain() && col > start {
                            spans.push(before.span(start, col));
                        }
                        start = col;
                    }
                }
            }
            Some(']') => {
                while let Some(d) = chars.next() {
                    if d == '\u{7}' || (d == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    if !style.is_plain() && col > start {
        spans.push(style.span(start, col));
    }
    (text, spans)
}

/// `terminal-preview` 的成品构造器（纯）：抓回来的原文 ＋ 尺寸光标 ⇒ 回话。
/// `captured_text` ＝ 抓屏时刻在看的那一台钟上的（请求的 `tz`） `HH:MM:SS`（调用方按这台写好；界面照抄、不换算）。
pub fn preview_reply(view: &View, color: bool, capped: bool, captured_text: &str) -> Preview {
    let mut style = Style::default();
    let mut plain = Vec::new();
    let lines: Vec<ScreenLine> = split_lines(&view.text)
        .into_iter()
        .map(|raw| {
            let (text, spans) = parse_line(raw, &mut style);
            plain.push(text.clone());
            ScreenLine {
                text,
                spans: color.then_some(spans),
            }
        })
        .collect();
    let back = plain.len().saturating_sub(view.rows as usize);
    Preview {
        screen: fingerprint(&plain, view.rows),
        cols: view.cols,
        rows: view.rows,
        cursor: Cursor {
            x: view.cursor_x,
            y: view.cursor_y,
            visible: view.cursor_visible,
        },
        lines,
        scrollback_lines: back,
        capped,
        captured_at_text: captured_text.to_string(),
    }
}

fn not_known(why: &str) -> Said {
    crate::common::said::Said::new(
        "not_known",
        crate::common::contract::malformed_said(&format!(
            "no such terminal in the list right now ({why})"
        )),
    )
}

/// `terminal-preview` 的本体。只读、不过身份门。`tz` ＝ 看的那一台的时区：抓屏时刻 `captured_at_text` 按它写。
pub fn preview_on(
    on: On<'_>,
    req: &TerminalPreviewReq,
    tz: &crate::common::time::Tz,
) -> Result<Preview, Said> {
    let target = target(req.terminal.as_deref(), req.sid.as_deref())?;
    let color = req.color.unwrap_or(true);
    let (back, capped) = scrollback_of(req.scrollback.unwrap_or(0));
    if let Some(row) = managed_row(&target)? {
        let view = managed_view(managed_own()?, &row.id, color, back)?;
        let at = now_secs();
        return Ok(preview_reply(
            &view,
            color,
            capped,
            &crate::common::time::secs_hms(i64::try_from(at).unwrap_or(i64::MAX), tz),
        ));
    }
    let (rows, _, _) = rows_on(on)?;
    let row = find_one(&rows, &target)?;
    let view = view_on(on, row.target(), color, back)?;
    let at = now_secs();
    Ok(preview_reply(
        &view,
        color,
        capped,
        &crate::common::time::secs_hms(i64::try_from(at).unwrap_or(i64::MAX), tz),
    ))
}

/// 名叫 `session`、住在 `host` 里的那个终端此刻的样子（`session-arrive` 没见到时抓原话）：在 ⇒ 句柄 ＋ 那一屏原文（不带颜色）。
/// tmux 那一形问 tmux；托管那一形经托管口抓（托管名单没装 ⇒ 不在）。
pub fn screen_of(
    session: &str,
    host: crate::wire::TerminalHost,
) -> crate::control::sessions::session_arrive::Screen {
    use crate::wire::TerminalHost;
    match host {
        TerminalHost::Tmux => screen_on(On::default(), session),
        TerminalHost::Managed => crate::host::managed::installed().map_or(
            crate::control::sessions::session_arrive::Screen::Gone,
            |own| hosted_screen_in(own, session),
        ),
    }
}

/// [`screen_of`] 托管那一形：`own` 底下名叫 `session` 的托管终端（同预览那一屏，经 [`managed_view`]）。
pub(crate) fn hosted_screen_in(
    own: &crate::platform::fs::Own,
    session: &str,
) -> crate::control::sessions::session_arrive::Screen {
    use crate::control::sessions::session_arrive::Screen;
    let rows = crate::host::managed::rows_at(own);
    let Some(row) = rows.iter().find(|r| r.name == session) else {
        return Screen::Gone;
    };
    match managed_view(own, &row.id, false, 0) {
        Ok(v) => Screen::There {
            terminal: row.handle(),
            text: v.text,
        },
        Err(e) => Screen::Unread(e.said),
    }
}

/// [`screen_of`] 问 `on` 那台 tmux。
pub(crate) fn screen_on(
    on: On<'_>,
    session: &str,
) -> crate::control::sessions::session_arrive::Screen {
    use crate::control::sessions::session_arrive::Screen;
    let rows = match rows_on(on) {
        Ok((rows, _, _)) => rows,
        Err(e) => return Screen::Unread(e.said),
    };
    let Some(row) = rows.iter().find(|r| r.name == session) else {
        return Screen::Gone;
    };
    match view_on(on, row.target(), false, 0) {
        Ok(v) => Screen::There {
            terminal: row.handle(),
            text: v.text,
        },
        Err(e) => Screen::Unread(e.said),
    }
}

/// 终端实时预览要的那一格（`terminal_follow.rs`）：名单里对上的终端 ⇒ 对它下手的 tmux 句柄 ＋ 它所在的 tmux 会话（`$N`）
/// ＋ 只看哪个窗格的输出（挂着 sid 的窗格；没有 ⇒ 整个会话）。没装 tmux ⇒ `no_tmux`；对不上同 [`preview_on`]。
pub struct FollowTarget {
    pub(crate) target: String,
    pub(crate) session: String,
    pub(crate) pane: Option<String>,
}

pub fn follow_target_on(
    on: On<'_>,
    terminal: Option<&str>,
    sid: Option<&str>,
) -> Result<FollowTarget, Said> {
    let target = target(terminal, sid)?;
    let Some((rows, _, _)) = rows_found_on(on)? else {
        return Err(crate::common::contract::malformed_said(
            "tmux is not installed on this machine",
        )
        .coded("no_tmux"));
    };
    let r = find_one(&rows, &target)?;
    Ok(FollowTarget {
        target: r.target().to_string(),
        session: r.id.clone(),
        pane: r.pane.clone(),
    })
}

/// 这一刻那一屏（带颜色、不往回要）：与 `terminal-preview` 同一份成品（实时预览每一帧就是它）。
pub(crate) fn screen_view_on(
    on: On<'_>,
    target: &str,
    tz: &crate::common::time::Tz,
) -> Result<Preview, Said> {
    let view = view_on(on, target, true, 0)?;
    let at = now_secs();
    Ok(preview_reply(
        &view,
        true,
        false,
        &crate::common::time::secs_hms(i64::try_from(at).unwrap_or(i64::MAX), tz),
    ))
}

/// 这台 tmux 的版本串（`#{version}`，如 `3.6` · `3.2a` · `next-3.4`）。
pub(crate) fn tmux_version_on(on: On<'_>) -> Result<String, Said> {
    let out = on
        .read(&[UTF8_CLIENT_FLAG, "display-message", "-p", "#{version}"])
        .map_err(crate::host::tmux::tmux_unavailable)?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// 这一刻那一屏的指纹（送之前比 `seen_screen` 用；同 [`preview_reply`] 的算法）。
fn screen_now(on: On<'_>, id: &str) -> Result<String, Said> {
    let v = view_on(on, id, false, 0)?;
    let mut style = Style::default();
    let plain: Vec<String> = split_lines(&v.text)
        .into_iter()
        .map(|l| parse_line(l, &mut style).0)
        .collect();
    Ok(fingerprint(&plain, v.rows))
}

/// 送什么：一段字面字（＋ 要不要补回车）或一个键（tmux 键名）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
    Text { text: String, enter: bool },
    Key(&'static str),
}

/// 送什么：`text`（＋ `enter`，缺省 `true`）与 `key` 恰给一个；键只认键表里的名字。
/// `pastes` ＝ `text` 之前各单独粘一次的那几段（只有输入队投递那一道带，[`say_on`]；线上没有这一格）。
pub(crate) fn input_of(req: &TerminalInputReq, pastes: &[String]) -> Result<Input, Said> {
    let bad = |m: &str| {
        crate::common::said::Said::new("bad_args", crate::common::contract::malformed_said(m))
    };
    match (&req.text, &req.key) {
        (Some(t), None) => {
            // 只带附件、没写字（输入队投递那一支）⇒ 正文可以是空的，粘的那几段照同一把尺子量。
            for p in pastes {
                crate::sessions::launch::check_input_text(p)?;
            }
            if !(t.is_empty() && !pastes.is_empty()) {
                crate::sessions::launch::check_input_text(t)?;
            }
            Ok(Input::Text {
                text: t.clone(),
                enter: req.enter.unwrap_or(true),
            })
        }
        (None, Some(k)) => {
            if req.enter.is_some() {
                return Err(bad("`enter` only goes with `text`"));
            }
            KEYS.iter()
                .find(|(wire, _)| wire == k)
                .map(|(_, tmux)| Input::Key(tmux))
                .ok_or_else(|| bad(&format!("unknown key {k:?}")))
        }
        _ => Err(bad(
            "give exactly one of `text` (a string) / `key` (a name from the key table)",
        )),
    }
}

/// `terminal-input` 的回话构造器（纯）。被拒的带原因码 `why` 与原因那一句 `said`；结局那一句 `note` 只在这里写
/// （送达未知不带机器名：说这句的就是那台）。
pub fn input_reply(result: SentResult, why: Option<Refused>, screen: Option<&str>) -> Sent {
    let said = why.map(no_said);
    let note = match result {
        SentResult::Delivered => copy_text("terminal.input.delivered", &[]),
        SentResult::Unsure => copy_text("terminal.input.unknown", &[]),
        SentResult::Refused => copy_text(
            "terminal.input.failed",
            &[("why", said.as_deref().unwrap_or(""))],
        ),
    };
    Sent {
        result,
        why,
        said,
        note,
        screen: screen.map(str::to_string),
        acts: acts_of(result, why),
    }
}

/// 被拒（不是错）：原因 ＋ 那一句。
fn refused(why: Refused) -> Sent {
    input_reply(SentResult::Refused, Some(why), None)
}

/// `terminal-input` 的本体（多出来的格在解入参那一步就回 `bad_args`）。
/// 送不了的（不在名单 · 别的前端的 · 不归我们管 · 画面变了 · 已经没了）回 `result: "refused"` ＋ `why`，不是错；
/// 形状不对才是错（`bad_target` · `bad_args`）。
pub(crate) fn input_on(on: On<'_>, req: &TerminalInputReq) -> Result<Sent, Said> {
    send_on(on, req, &[], Via::Typed, &table_here)
}

/// 送字走哪一道。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    /// 人在桌面 · 手机打字（`terminal-input`）：托管那一形要先持有输入。
    Typed,
    /// 输入队投递那一句（[`say_on`]）：窗格前台得是 agent；托管那一形不持有，经托管口 `say` 送（不换持有者，持有者敲了半句 ⇒ 等）。
    Queued,
}

impl Via {
    /// 名单里那一行（过了身份门之后）此刻收不收。
    fn takes(self, row: &TermRow) -> bool {
        match self {
            Via::Typed => true,
            Via::Queued => agent_in_front(row),
        }
    }
}

/// 往一条会话送进一句（输入队投递那一下的送字，`faces/sessions/session_send.rs`）：同 [`input_on`]，过了身份门再多一道 —— 挂着它的那个窗格此刻前台是不是 agent
/// （名单那一刻的前台，同名单里「程序已退出」那一处：[`with_front_agent`] 补过的 [`agent_in_front`]）。
/// 不是（agent 退了，或前台换成了别的程序）⇒ 一个字都不送，回「已经没了」（`ended`）：话是说给 agent 的，送进 shell 就成了一行命令。
/// `pastes` ＝ 正文之前各单独粘一次的那几段（带附件那一句的图片绝对路径，由这台按附件编号写好；不上线）。
pub(crate) fn say_on(on: On<'_>, req: &TerminalInputReq, pastes: &[String]) -> Result<Sent, Said> {
    say_with(on, req, pastes, &table_here)
}

/// [`say_on`] 的本体：`live` 见 [`Live`]。
fn say_with(
    on: On<'_>,
    req: &TerminalInputReq,
    pastes: &[String],
    live: Live<'_>,
) -> Result<Sent, Said> {
    send_on(on, req, pastes, Via::Queued, live)
}

/// 这个窗格前台是不是某一家 agent 的进程（[`crate::agents::is_agent_process`] 照那一行的 `program`）。
/// 名单那一格的状态 · [`say_on`] · [`say_target_on`] 都读它；读的是 [`with_front_agent`] 补过的那一行（`sessions-where` 那份名单也先过它）。
fn agent_in_front(row: &TermRow) -> bool {
    crate::agents::is_agent_process(&row.program)
}

/// 持着会话的活进程从哪来：取一次这台此刻的活会话表（生产 [`table_here`]，判据注进自己造的那一份）。
/// 一趟名单至多取一次（[`with_front_agent`]），没有要补的行就不取。
pub(crate) type Live<'a> = &'a dyn Fn() -> std::sync::Arc<crate::history::live_table::LiveTable>;

/// 这台此刻的活会话表（本机各家的家）：[`Live`] 的生产那一份。
pub(crate) fn table_here() -> std::sync::Arc<crate::history::live_table::LiveTable> {
    crate::history::live_table::now(&crate::agents::local_homes())
}

/// 名单那一刻补上前台进程组里的 agent：tmux 的前台名（`#{pane_current_command}`）是前台进程组首领的名字 ——
/// 窗格起成 `bash -c "<agent>; sleep 30"` 这一形（bash 后面还有命令、不 exec），agent 是 bash 同一个进程组里的子进程，tmux 报 `bash`。
/// 挂着 sid 的 tmux 窗格前台名不是 agent 时，活会话表里持着这条会话的活交互进程有一个正是这个窗格前台的那一个
/// （`host::tmux::seat::seat_of` 判 `OnPane`）⇒ 那一行的 `program` 换成那一家登记的头一个进程名（[`process_name`]）。
/// 是不是那一家的 agent 不在这里另认：那一行是判活那一下认的「pidfile 里那个 pid 活着、是写它的那一条」（启动时刻核上，或照那一家的 cmdline 判法不明显不像），`kind` 记着是哪一家。
/// 没有 ⇒ 原样（agent 退了只剩 shell 的那一形照旧「程序已退出」）。活会话表一趟至多取一次，没有要补的行就不取。
pub(crate) fn with_front_agent(mut rows: Vec<TermRow>, live: Live<'_>) -> Vec<TermRow> {
    let mut table = None;
    for row in rows.iter_mut().filter(|r| wants_front(r)) {
        let table = table.get_or_insert_with(live);
        if let Some(name) = front_agent(row, table) {
            row.program = name.to_string();
        }
    }
    rows
}

/// 这一行要不要问活会话表补前台：tmux 窗格、挂着 sid、前台名不是 agent。
fn wants_front(row: &TermRow) -> bool {
    row.host == crate::wire::TerminalHost::Tmux
        && !row.sid.is_empty()
        && row.pane.is_some()
        && !agent_in_front(row)
}

/// [`with_front_agent`] 那一行：活会话表里持着这条会话、又在这个窗格前台的那个进程是哪一家的，报那一家的进程名（没有 ⇒ `None`）。
fn front_agent(
    row: &TermRow,
    live: &crate::history::live_table::LiveTable,
) -> Option<&'static str> {
    use crate::host::tmux::seat::{seat_of, Seat};
    let pane = row.pane.as_deref()?;
    live.interactive()
        .filter(|r| r.sid() == Some(row.sid.as_str()))
        .find(|r| seat_of(r.pid, Some(pane)) == Seat::OnPane)
        .and_then(|r| process_name(r.fact.kind))
}

/// 那一家登记的头一个进程名（注册表 `processes`）：名单那一格报它，[`agent_in_front`] 照它认得出。
fn process_name(kind: &str) -> Option<&'static str> {
    crate::agents::adapter_among(crate::agents::REGISTRY, kind)?
        .processes?
        .first()
        .copied()
}

/// 名单里对上 · 过身份门 · `takes` 收 ⇒ 那一行 ＋ 对它下手的句柄；不收 ⇒ 原因（[`send_on`] 送之前、[`say_target_on`] 看屏之前同一道）。
fn admit_on(
    on: On<'_>,
    target: &Target,
    client: Option<&str>,
    takes: impl Fn(&TermRow) -> bool,
    live: Live<'_>,
) -> Result<Result<(TermRow, gate::Admitted), Refused>, Said> {
    let requester = gate::requester(client)?;
    let (rows, _, _) = rows_on(on)?;
    let row = match find(&rows, target) {
        Found::One(r) => r.clone(),
        Found::NotKnown => return Ok(Err(Refused::NotKnown)),
        Found::Ambiguous => return Ok(Err(Refused::Ambiguous)),
    };
    // 只补对上的那一行（经 [`with_front_agent`] 那同一处）。
    let row = &with_front_agent(vec![row], live)[0];
    // 身份门照 `send-into` 那一道：此刻再探一次（名单那一刻之后可能换了人），挂着 sid 的窗格由门按 sid 找、身份按它判。
    // 送到哪：那个窗格（窗格 ID 同样是句柄、不复用），没挂 sid 的会话 ⇒ 探回来的会话句柄。令牌只有门发得出。
    let sid = row.pane.as_ref().map(|_| row.sid.as_str());
    let at = match gate::admit_with(on, &row.name, &row.id, sid, requester.as_deref())? {
        Ok(at) => at,
        Err(Barred::Gone) => return Ok(Err(Refused::Ended)),
        Err(Barred::OtherSid) => return Ok(Err(Refused::NotKnown)),
        Err(Barred::Not(Who::OtherClient)) => return Ok(Err(Refused::NotYours)),
        Err(Barred::Not(_)) => return Ok(Err(Refused::NotManaged)),
    };
    if !takes(row) {
        return Ok(Err(Refused::Ended));
    }
    Ok(Ok((row.clone(), at)))
}

/// 切权限档看屏 · 等重画那一份（同 [`follow_target_on`] 的形）：过 [`say_on`] 那同一道门 —— 前台不是 agent 的窗格不看（读不出档，也不该往里按键）。
pub fn say_target_on(
    on: On<'_>,
    sid: &str,
    client: Option<&str>,
) -> Result<Result<FollowTarget, Refused>, Said> {
    let t = target(None, Some(sid))?;
    Ok(
        admit_on(on, &t, client, agent_in_front, &table_here)?.map(|(row, _)| FollowTarget {
            target: row.target().to_string(),
            session: row.id.clone(),
            pane: row.pane.clone(),
        }),
    )
}

/// [`input_on`] · [`say_on`] 的本体：`via` 答走哪一道（[`Via`]），`pastes` 见 [`say_on`]。
#[expect(
    clippy::disallowed_methods,
    reason = "往名单里那个终端送字送键（经 `control/sessions/launch/mod.rs` 的 `send-keys` / 粘贴）、送完不成再探一次还在不在：只改 tmux server 的运行期状态、不写文件，送之前过身份门"
)]
fn send_on(
    on: On<'_>,
    req: &TerminalInputReq,
    pastes: &[String],
    via: Via,
    live: Live<'_>,
) -> Result<Sent, Said> {
    let target = target(req.terminal.as_deref(), req.sid.as_deref())?;
    let input = input_of(req, pastes)?;
    if let Some(row) = managed_row(&target)? {
        return send_managed(&row, req, pastes, &input, via);
    }
    let seen = req.seen_screen.clone();
    let at = match admit_on(on, &target, req.client.as_deref(), |r| via.takes(r), live)? {
        Ok((_, at)) => at,
        Err(why) => return Ok(refused(why)),
    };
    if let Some(seen) = seen {
        let now = screen_now(on, at.handle())?;
        if now != seen {
            return Ok(input_reply(
                SentResult::Refused,
                Some(Refused::ScreenChanged),
                Some(&now),
            ));
        }
    }
    let tmux = |a: &[&str]| crate::sessions::launch::ran(crate::host::tmux::child(on.socket), a);
    let sent = match &input {
        Input::Text { text, enter } => crate::sessions::launch::type_literal(
            &at,
            pastes,
            text,
            *enter,
            &tmux,
            &crate::sessions::launch::settle,
        )?,
        Input::Key(k) => crate::sessions::launch::press_key(&at, k, &tmux)?,
    };
    if sent.ok {
        return Ok(input_reply(SentResult::Delivered, None, None));
    }
    // 没确认（tmux 回了非零 · 断在半路）：再探一次那个会话。
    Ok(unconfirmed_sent(
        gate::probe_with(crate::host::tmux::child(on.socket), at.handle()).map(|p| p.is_some()),
    ))
}

/// 送字没确认之后再探那一下的结局 ⇒ 交回的那一份：会话还在 ⇒ 不知道送没送到（不重发）；不在了 ⇒ 已经没了；
/// 探不成（tmux 此刻起不来 · 超期）⇒ 键可能已经落了，也是不知道送没送到，不交命令级错（命令级错的意思是一个键都没按）。
fn unconfirmed_sent(still_there: Result<bool, Said>) -> Sent {
    match still_there {
        Ok(true) => input_reply(SentResult::Unsure, None, None),
        Ok(false) => refused(Refused::Ended),
        Err(e) => {
            tracing::warn!("[terminal-input] 送字没确认、再探也没成：{}", e.logged());
            input_reply(SentResult::Unsure, None, None)
        }
    }
}

// ── 托管那一形（抓屏 · 送字 · 接管 · 交还：经宿主口的托管那一臂，不起 tmux）────────────────

/// 目标对上的托管那一行（只看托管名单：不在里面 ⇒ `None`，交 tmux 那一形）。几个托管终端挂着同一个 sid ⇒ `ambiguous`。
fn managed_row(target: &Target) -> Result<Option<TermRow>, Said> {
    let (rows, _) = crate::host::managed::listed();
    match find(&rows, target) {
        Found::One(r) => Ok(Some(r.clone())),
        Found::NotKnown => Ok(None),
        Found::Ambiguous => Err(ambiguous()),
    }
}

/// 托管口那一下没成 ⇒ 「那个终端在读的时候没了」（原话进复制详情）。
fn managed_gone(e: &std::io::Error) -> Said {
    crate::common::said::Said::new(
        "no_such_session",
        crate::common::contract::malformed_said("the hosted terminal did not answer"),
    )
    .and_raw(Some(&e.to_string()))
}

/// 托管终端的一屏（`own` 底下 `id` 的托管口 `capture`）⇒ 与 tmux 那一形同一份 [`View`]（之后的成品 · 指纹同一套）。
/// 读托管终端画面只这一个口（预览 · 送字前核屏 · 等报到超时抓原话）。
fn managed_view(
    own: &crate::platform::fs::Own,
    id: &str,
    color: bool,
    back: u32,
) -> Result<View, Said> {
    let sock = crate::host::managed::home::sock_of(own, id)
        .map_err(|s| managed_gone(&std::io::Error::other(s.logged())))?;
    view_of_captured(
        crate::host::managed::client::capture(&sock, back as usize, color)
            .map_err(|e| managed_gone(&e))?,
    )
}

/// 名单里那一行托管终端所在的家（托管行只从装好的家里列出来 ⇒ 没装就没有这一行，照不认得）。
fn managed_own() -> Result<&'static crate::platform::fs::Own, Said> {
    crate::host::managed::installed().ok_or_else(|| not_known("not_known"))
}

/// 名单里对上的托管那一行 ⇒ 它的托管口（实时预览经它开一条只看的连接）；不是托管那一形 ⇒ `None`（交 tmux 那一形）。
pub(crate) fn hosted_sock_of(
    terminal: Option<&str>,
    sid: Option<&str>,
) -> Result<Option<std::path::PathBuf>, Said> {
    let Some(row) = managed_row(&target(terminal, sid)?)? else {
        return Ok(None);
    };
    let sock = crate::host::managed::installed()
        .and_then(|own| crate::host::managed::home::sock_of(own, &row.id).ok());
    sock.map(Some).ok_or_else(|| not_known("not_known"))
}

/// 托管口 `sock` 那个终端这一刻那一屏（带颜色、不往回要）：与 [`screen_view_on`] 同一份成品。
pub(crate) fn hosted_screen_at(
    sock: &std::path::Path,
    tz: &crate::common::time::Tz,
) -> Result<Preview, Said> {
    let view = view_of_captured(
        crate::host::managed::client::capture(sock, 0, true).map_err(|e| managed_gone(&e))?,
    )?;
    let at = now_secs();
    Ok(preview_reply(
        &view,
        true,
        false,
        &crate::common::time::secs_hms(i64::try_from(at).unwrap_or(i64::MAX), tz),
    ))
}

fn view_of_captured(got: crate::host::managed::client::Captured) -> Result<View, Said> {
    let mut text = got.lines.join("\n");
    text.push('\n');
    Ok(View {
        text,
        cols: u32::from(got.size.cols),
        rows: u32::from(got.size.rows),
        cursor_x: u32::from(got.cursor[1]),
        cursor_y: u32::from(got.cursor[0]),
        cursor_visible: true,
    })
}

/// 投递那一句进托管终端（[`Via::Queued`]）：经托管口 `say`，不持有输入、不换持有者。
/// 写进去了 ⇒ 送到（不看持有者输入行里有没有字）；托管口不在 · 终端结束了 ⇒ 已经没了（投递照它恢复再送）；是不认 `say` 的旧托管进程（`welcome` 报的 proto 低）⇒ `host_outdated`（那个终端要重开）；
/// 连上之后没等到回音 ⇒ 不知道送没送到。
pub(crate) fn say_managed_at(sock: &std::path::Path, input: &Input, pastes: &[String]) -> Sent {
    use std::io::ErrorKind as K;
    match crate::host::managed::client::say(sock, &managed_bytes(input, pastes)) {
        Ok(()) => input_reply(SentResult::Delivered, None, None),
        Err(e) if e.kind() == K::Unsupported => refused(Refused::HostOutdated),
        Err(e) if matches!(e.kind(), K::WouldBlock | K::TimedOut) => {
            input_reply(SentResult::Unsure, None, None)
        }
        Err(_) => refused(Refused::Ended),
    }
}

/// [`say_managed_at`] 那一下的托管口：装好的数据目录底下那一个（没装 · 拼不出 ⇒ 已经没了）。
fn say_managed(id: &str, input: &Input, pastes: &[String]) -> Sent {
    at_managed(id, |sock| say_managed_at(sock, input, pastes))
}

/// 托管 `id` 的托管口交给 `go`；没装 · 拼不出 ⇒ 已经没了。
fn at_managed(id: &str, go: impl FnOnce(&std::path::Path) -> Sent) -> Sent {
    let Some(own) = crate::host::managed::installed() else {
        return refused(Refused::Ended);
    };
    match crate::host::managed::home::sock_of(own, id) {
        Ok(sock) => go(&sock),
        Err(_) => refused(Refused::Ended),
    }
}

/// 中断托管终端里这一轮（A3-3-32-10）：经托管口 `interrupt`，托管进程写一个 ESC —— 不持有输入、不看半句、不换持有者。
/// 旧托管进程 ⇒ `host_outdated`；连上之后没等到回音 ⇒ 不知道；托管口不在 ⇒ 已经没了。
pub(crate) fn interrupt_managed_at(sock: &std::path::Path) -> Sent {
    use std::io::ErrorKind as K;
    match crate::host::managed::client::interrupt(sock) {
        Ok(()) => input_reply(SentResult::Delivered, None, None),
        Err(e) if e.kind() == K::Unsupported => refused(Refused::HostOutdated),
        Err(e) if matches!(e.kind(), K::WouldBlock | K::TimedOut) => {
            input_reply(SentResult::Unsure, None, None)
        }
        Err(_) => refused(Refused::Ended),
    }
}

/// `session-interrupt` 的本体：中断那条会话这一轮，不进输入队（队等这一轮完才送，中断正是打断这一轮）。
/// 托管那一形过门（按行事实）、前台得是 agent，经托管口 `interrupt`；tmux 那一形同投递那一道送一个 Escape（各端都能打字，不涉持有）。
/// 名单里没有它 ⇒ `not_known`；那一刻没了 ⇒ `ended`。
pub(crate) fn interrupt_on(on: On<'_>, sid: &str, client: Option<&str>) -> Result<Sent, Said> {
    let t = target(None, Some(sid))?;
    if let Some(row) = managed_row(&t)? {
        let requester = gate::requester(client)?;
        match gate::identity_of(&row, requester.as_deref()) {
            Who::Pass => {}
            Who::OtherClient => return Ok(refused(Refused::NotYours)),
            Who::NotOurs => return Ok(refused(Refused::NotManaged)),
        }
        if !agent_in_front(&row) {
            return Ok(refused(Refused::Ended));
        }
        return Ok(at_managed(&row.id, interrupt_managed_at));
    }
    let req = TerminalInputReq {
        sid: Some(sid.to_string()),
        key: Some("esc".to_string()),
        client: client.map(str::to_string),
        ..TerminalInputReq::default()
    };
    send_on(on, &req, &[], Via::Queued, &table_here)
}

/// 后端替哪个前端持有：请求自报的那个；没报 ⇒ 桌面（手机恒自报 `mobile`）。
fn front_of(requester: Option<&str>) -> String {
    requester.unwrap_or("desktop").to_string()
}

/// 键表里的 tmux 键名 ⇒ 送进伪终端的字节：tmux 名只在这里认成一下，字节由 `cmd_wire::keys` 那一张表出（手机同一张）。
fn key_bytes(tmux: &str) -> Vec<u8> {
    use cmd_wire::keys::{presses_bytes, Key, Mods, Press};
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    let press = match tmux {
        "Escape" => Press::Special(Key::Esc, Mods::default()),
        "C-c" => Press::Chord('c', ctrl),
        "C-d" => Press::Chord('d', ctrl),
        "Up" => Press::Special(Key::Up, Mods::default()),
        "Down" => Press::Special(Key::Down, Mods::default()),
        "Right" => Press::Special(Key::Right, Mods::default()),
        "Left" => Press::Special(Key::Left, Mods::default()),
        "Tab" => Press::Special(Key::Tab, Mods::default()),
        "BTab" => Press::Special(Key::Tab, shift),
        "Enter" => Press::Special(Key::Enter, Mods::default()),
        "BSpace" => Press::Special(Key::Backspace, Mods::default()),
        "PPage" => Press::Special(Key::PageUp, Mods::default()),
        "NPage" => Press::Special(Key::PageDown, Mods::default()),
        _ => return Vec::new(),
    };
    presses_bytes(&[press])
}

/// 送字那一份字节：粘的那几段各包一次括号粘贴；正文多行 ⇒ 也包括号粘贴（同 tmux 那一形按粘贴送）；要回车 ⇒ 补一个 `\r`。
pub(crate) fn managed_bytes(input: &Input, pastes: &[String]) -> Vec<u8> {
    let paste = |out: &mut Vec<u8>, s: &str| {
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(s.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
    };
    let mut out = Vec::new();
    match input {
        Input::Text { text, enter } => {
            for p in pastes {
                paste(&mut out, p);
            }
            if text.contains('\n') {
                paste(&mut out, text);
            } else {
                out.extend_from_slice(text.as_bytes());
            }
            if *enter {
                out.push(b'\r');
            }
        }
        Input::Key(k) => out.extend_from_slice(&key_bytes(k)),
    }
    out
}

/// [`send_on`] 的托管那一臂：过门（按行事实）→ `via` 收不收 → 投递那一句 ⇒ 经托管口 `say`（[`say_managed`]）；
/// 人打字 ⇒ 输入在不在这个前端手里（不在 ⇒ `held_elsewhere`）→ 比画面 → 经持有的那一条送。
fn send_managed(
    row: &TermRow,
    req: &TerminalInputReq,
    pastes: &[String],
    input: &Input,
    via: Via,
) -> Result<Sent, Said> {
    let requester = gate::requester(req.client.as_deref())?;
    match gate::identity_of(row, requester.as_deref()) {
        Who::Pass => {}
        Who::OtherClient => return Ok(refused(Refused::NotYours)),
        Who::NotOurs => return Ok(refused(Refused::NotManaged)),
    }
    if !via.takes(row) {
        return Ok(refused(Refused::Ended));
    }
    if via == Via::Queued {
        return Ok(say_managed(&row.id, input, pastes));
    }
    let front = front_of(requester.as_deref());
    use crate::host::managed::hold;
    if hold::holder(&row.id).as_deref() != Some(front.as_str()) {
        return Ok(refused(Refused::HeldElsewhere));
    }
    if let Some(seen) = &req.seen_screen {
        let v = managed_view(managed_own()?, &row.id, false, 0)?;
        let mut style = Style::default();
        let plain: Vec<String> = split_lines(&v.text)
            .into_iter()
            .map(|l| parse_line(l, &mut style).0)
            .collect();
        let now = fingerprint(&plain, v.rows);
        if now != *seen {
            return Ok(input_reply(
                SentResult::Refused,
                Some(Refused::ScreenChanged),
                Some(&now),
            ));
        }
    }
    match hold::send(&row.id, &managed_bytes(input, pastes)) {
        Ok(true) => Ok(input_reply(SentResult::Delivered, None, None)),
        Ok(false) => Ok(refused(Refused::HeldElsewhere)),
        Err(_) => Ok(input_reply(SentResult::Unsure, None, None)),
    }
}

/// `terminal-take-input` · `terminal-release-input` 的本体：只认托管那一形（tmux 各端都能打字，没有持有 ⇒ `not_managed`）；
/// 过门（按行事实）之后替请求自报的前端接管 / 交还，回那一行此刻的输入那一格。
pub(crate) fn hold_on(terminal: &str, client: Option<&str>, take: bool) -> Result<TermInput, Said> {
    let requester = gate::requester(client)?;
    let t = target(Some(terminal), None)?;
    let Some(row) = managed_row(&t)? else {
        let (rows, _, _) = crate::host::list_with(On::default(), &crate::host::managed::listed)?;
        return Err(match find(&rows, &t) {
            Found::NotKnown => not_known("not_known"),
            _ => crate::common::said::Said::new(
                "not_managed",
                crate::common::contract::malformed_said(
                    "a tmux terminal takes input from every end; nothing to hold",
                ),
            ),
        });
    };
    if gate::identity_of(&row, requester.as_deref()) != Who::Pass {
        return Err(crate::common::said::Said::new(
            "not_yours",
            crate::common::contract::malformed_said("this terminal belongs to another front end"),
        ));
    }
    let front = front_of(requester.as_deref());
    if take {
        crate::host::managed::take(&row.id, &front).map_err(|e| managed_gone(&e))?;
    } else if crate::host::managed::hold::holder(&row.id).as_deref() == Some(front.as_str()) {
        crate::host::managed::hold::release(&row.id);
    }
    let (rows, _) = crate::host::managed::listed();
    let now = rows
        .iter()
        .find(|r| r.id == row.id)
        .map_or(crate::host::Input::Held(None), |r| r.input.clone());
    Ok(input_of_row(&now, requester.as_deref()))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/control/sessions/terminals/terminals_tests.rs"]
mod tests;
