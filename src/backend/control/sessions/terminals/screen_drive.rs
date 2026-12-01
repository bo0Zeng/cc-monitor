//! 读屏驱动：会话开着时替人按键的那几处（切权限档 · 换模型找确认框 · 回退）共用的一份。
//!
//! - [`Drive`]：认目标（同 `session-say` 那一道门：只剩 shell 的窗格不收）→ 起看屏的只读客户端（同实时预览那一个）·
//!   取屏走 `terminal-preview`（不带色）· 按键 / 送字前先忘掉此刻之前的变化 · 等下一次重画。
//!   托管终端：订托管口的推送（托管进程每推一帧算一次重画，不起 tmux）· 取屏走托管口 `capture`；按键送字同一道（每一下过门）。
//! - [`settle`]：屏还不是认得的样子 ⇒ 等一次重画再读；「认得的样子」由各个面自己判（认档 · 认框 · 认回退菜单）。
//!   等多久（[`Patience`]）由驱动照两形给（[`Drive::patience`]）：tmux 那一形数次数，托管那一形不数次数、等到总期限 [`Drive::HOSTED_SETTLE`]。
//! - tmux 那一形最多等几次重画只住这里：按一下之后 [`REDRAWS_PER_PRESS`]，送出一行之后 [`REDRAWS_AFTER_SEND`]。

use crate::common::said::Said;
use crate::control::sessions::terminals::terminal_follow::Watch;
use crate::control::sessions::terminals::terminals_wire::SentResult;
use crate::control::sessions::terminals::terminals_wire::{
    Sent, TerminalInputReq, TerminalPreviewReq,
};
use crate::control::sessions::terminals::{self, Refused};
use crate::host::tmux::On;
use cmd_wire::sessions::session::ScreenLine;

/// tmux 那一形按一下之后最多等几次重画（每次至多 `terminal_follow::REDRAW_WAIT`）才认定「没变」。
pub const REDRAWS_PER_PRESS: usize = 4;
/// tmux 那一形送出一行之后最多等几次重画（找确认框 · 从记录读回改好的那一句）。
pub const REDRAWS_AFTER_SEND: usize = 8;

/// 等屏变到认得的样子要等多久（[`Drive::patience`] 照两形给）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Patience {
    /// tmux 那一形：至多等这几次重画。
    Redraws(usize),
    /// 托管那一形：不数次数（推几帧都不算数），到单调钟上的这一刻为止（墙钟跳了不提前停、不一直等）。
    Until(std::time::Instant),
}

/// 等屏变到 `moved` 认的样子：`now` 是此刻读到的；还不是 ⇒ `next`（等一次重画、变了就再读：`Some(读到的)`；到期没变 ⇒ `None`），
/// 至多等到 `patience` 说的那么久。回最后读到的那一样（认到了 · 次数用完或期限到了 · 不再重画）。
#[expect(
    clippy::disallowed_methods,
    reason = "替人按键之后那一次有界等待的总期限：只拿单调钟比此刻过没过，不叫醒谁（每次等重画仍是看屏连接上那一下 `REDRAW_WAIT`）"
)]
pub fn settle<S>(
    mut now: S,
    patience: Patience,
    moved: impl Fn(&S) -> bool,
    mut next: impl FnMut() -> Result<Option<S>, Said>,
) -> Result<S, Said> {
    let mut waited = 0usize;
    while !moved(&now) {
        let more = match patience {
            Patience::Redraws(n) => waited < n,
            Patience::Until(t) => std::time::Instant::now() < t,
        };
        if !more {
            break;
        }
        waited += 1;
        match next()? {
            Some(s) => now = s,
            None => break,
        }
    }
    Ok(now)
}

/// 认框之前最多等几次重画（框多半早就画着；在重画的屏多看两眼，不多等）。
pub const REDRAWS_BEFORE_BOX: usize = 2;

/// 答终端里那个框要碰的那几样（生产：[`Drive`]；判据拿替身屏幕记下按了哪几下）。
pub trait BoxIo {
    /// 起看屏的那只只读客户端；终端不收 ⇒ 原因。
    fn open(&mut self) -> Result<Option<Refused>, Said>;
    /// 此刻那一屏（纯文本行）。
    fn screen(&mut self) -> Result<Vec<String>, Said>;
    /// 等下一次重画（到期没变 ⇒ `false`）。
    fn redrawn(&mut self) -> bool;
    /// 这一回等多久（不给缺省：生产那一份转给 [`Drive::patience`]，托管那一形换成总期限；判据替身写 `Patience::Redraws(n)`）。
    fn patience(&self, redraws: usize) -> Patience;
    /// 按一下。
    fn tap(&mut self, k: crate::agents::Keystroke) -> Result<Sent, Said>;
}

/// 答终端里那个框的结局。
#[derive(Debug)]
pub enum OnBox {
    /// 终端不收（没了 · 只剩 shell · 不归我们）· 按的那一下被拒：一个键没进终端；那一句（原因）。
    Closed(String),
    /// 屏上正显示的不是这一条的框（几次重画都认不出）· 认出了却算不出往要的那一项怎么走：一个键没按。
    NotSeen,
    /// 认出了这一条的框，屏上却说分不出正显示的是哪一条（`doubt` 认：排着的比认得的多）：一个键没按。
    Doubt,
    /// 按了，再读两屏那个框都不在了（或已换成排着的另一条）。
    Gone,
    /// 按了（或不知道按没按进去），那个框还在 · 屏不再变判不了 · 按下之后出了错；挪过的光标已挪回起点（或本就没挪）。
    Stays,
    /// 同 `Stays`，可挪过的光标没能挪回起点（框还在，光标停在别处，可能就在「允许」上）。
    Strayed,
}

/// 认准才按、照 [`crate::agents::ChoiceBox::step`] 一步一步走、每一下复核：起看屏 → 屏上正是这一条的框（`read` 认出、解析成选项框，至多等 [`REDRAWS_BEFORE_BOX`] 次重画），
/// 按之前紧接着再读一屏再认一次、那一屏说分不出是哪一条（`doubt`）⇒ 不按；头一屏算不出下一步 ⇒ 没认出。
/// 每按一下再读屏（至多 [`REDRAWS_PER_PRESS`] 次重画）：该没了的框没了、紧接着再读一屏也没了 ⇒ 已答；
/// 该挪光标的、还是这一条且光标正好落到该到的那一项、那一屏不说分不出、还没按满安全上限（头一屏的选项数 ＋ 1 下）⇒ 照新那一屏接着走；
/// 别的（光标没挪 · 挪错 · 该没了却还在 · 按满了）⇒ 不再按、「还在 · 判不了」。从按下第一下起出的错一律算「还在 · 判不了」。
/// 「还在 · 判不了」之前先把挪过的光标挪回起点（[`go_home`]，回程同样照选项框算）：挪不回 ⇒ [`OnBox::Strayed`]。
/// 余下的空档：再认那一屏与键送到之间（几十毫秒）终端里有人先答掉、换上另一条，这一下会落在那一条上；按键不带画面指纹去比
/// （框上方的转圈让指纹一直在变）。不看这条会话在不在等人：这一路恰恰在等人时才按（切档 · 换模型那道门不在这里）。
pub fn answer_box(
    io: &mut dyn BoxIo,
    read: &dyn Fn(&[String]) -> Option<crate::agents::ChoiceBox>,
    doubt: &dyn Fn(&[String]) -> bool,
    keys: crate::agents::BoxKeys,
    want: crate::agents::Meaning,
) -> Result<OnBox, Said> {
    if let Some(why) = io.open()? {
        return Ok(OnBox::Closed(terminals::no_said(why)));
    }
    let first = io.screen()?;
    let wait = io.patience(REDRAWS_BEFORE_BOX);
    let before = settle(first, wait, |s| read(s).is_some(), || next_screen(io))?;
    let last = io.screen()?;
    let (Some(_), Some(now)) = (read(&before), read(&last)) else {
        return Ok(OnBox::NotSeen);
    };
    if doubt(&last) {
        return Ok(OnBox::Doubt);
    }
    let Some(next) = now.step(&keys, want) else {
        return Ok(OnBox::NotSeen);
    };
    let cap = now.options.len() + 1;
    let mut pressed = Pressed::default();
    match walk(io, read, doubt, keys, want, next, cap, &mut pressed)? {
        // 光标没挪过 ⇒ 不用回程。
        OnBox::Stays if !pressed.moved => Ok(OnBox::Stays),
        // 按过会关框的那一下（确认 · 数字 · 快捷键）却没见框收：它可能只是晚到，回程的上下键会落进收框之后的输入框 ⇒
        //   不再按，照实说光标没挪回。
        OnBox::Stays if pressed.closing => Ok(OnBox::Strayed),
        OnBox::Stays => go_home(io, read, doubt, keys, now.cursor, cap),
        out => Ok(out),
    }
}

/// 去程按过哪几种键（回程照它定走不走）。
#[derive(Default)]
struct Pressed {
    /// 按过挪光标的那一下（送没送到都算）。
    moved: bool,
    /// 按过会关框的那一下（送没送到都算）。
    closing: bool,
}

/// 照 `step` 一步一步按（头一下是 `next`），至多 `cap` 下；按过哪几种键记进 `sent`。
#[expect(
    clippy::too_many_arguments,
    reason = "去程那几样都是 answer_box 的入参原样往下交，再包一层只是挪地方"
)]
fn walk(
    io: &mut dyn BoxIo,
    read: &dyn Fn(&[String]) -> Option<crate::agents::ChoiceBox>,
    doubt: &dyn Fn(&[String]) -> bool,
    keys: crate::agents::BoxKeys,
    want: crate::agents::Meaning,
    mut next: crate::agents::Step,
    cap: usize,
    kinds: &mut Pressed,
) -> Result<OnBox, Said> {
    for pressed in 1..=cap {
        match next.expect {
            crate::agents::Expect::Gone => kinds.closing = true,
            crate::agents::Expect::Cursor(_) => kinds.moved = true,
        }
        let sent = match io.tap(next.key) {
            Ok(s) => s,
            Err(_) => return Ok(OnBox::Stays),
        };
        match sent.result {
            SentResult::Delivered => {}
            SentResult::Refused if pressed == 1 => {
                return Ok(OnBox::Closed(sent.said.unwrap_or(sent.note)))
            }
            SentResult::Refused | SentResult::Unsure => return Ok(OnBox::Stays),
        }
        match after_press(io, read, next.expect) {
            Ok(After::Gone) => return Ok(OnBox::Gone),
            Ok(After::Moved(b, shown)) if pressed < cap && !doubt(&shown) => {
                match b.step(&keys, want) {
                    Some(s) => next = s,
                    None => return Ok(OnBox::Stays),
                }
            }
            Ok(_) | Err(_) => return Ok(OnBox::Stays),
        }
    }
    Ok(OnBox::Stays)
}

/// 只挪过光标、没按过关框的那一下却没按成之后的回程：再读一屏，还是这一条、光标不在起点 `home` ⇒ 照 [`crate::agents::ChoiceBox::toward`]
/// 一格一格挪回去，每一下照 [`after_press`] 复核，至多 `cap` 下。回到起点 · 框没了（再读一屏也认不出）⇒ `Stays`（不按）；
/// 读不了屏 · 没有起点 · 按的那一下没进 · 光标没落到该到的那一项 · 那一屏说分不出 · 按满了 ⇒ `Strayed`。
fn go_home(
    io: &mut dyn BoxIo,
    read: &dyn Fn(&[String]) -> Option<crate::agents::ChoiceBox>,
    doubt: &dyn Fn(&[String]) -> bool,
    keys: crate::agents::BoxKeys,
    home: Option<usize>,
    cap: usize,
) -> Result<OnBox, Said> {
    let Some(home) = home else {
        return Ok(OnBox::Strayed);
    };
    let Ok(shown) = io.screen() else {
        return Ok(OnBox::Strayed);
    };
    let Some(mut b) = read(&shown) else {
        return Ok(match io.screen() {
            Ok(again) if read(&again).is_none() => OnBox::Stays,
            _ => OnBox::Strayed,
        });
    };
    let mut shown = shown;
    for _ in 0..cap {
        let Some(s) = b.toward(&keys, home) else {
            return Ok(if b.cursor == Some(home) {
                OnBox::Stays
            } else {
                OnBox::Strayed
            });
        };
        if doubt(&shown) {
            return Ok(OnBox::Strayed);
        }
        match io.tap(s.key) {
            Ok(sent) if sent.result == SentResult::Delivered => {}
            _ => return Ok(OnBox::Strayed),
        }
        match after_press(io, read, s.expect) {
            Ok(After::Moved(next, now)) => {
                b = next;
                shown = now;
            }
            _ => return Ok(OnBox::Strayed),
        }
    }
    Ok(if b.cursor == Some(home) {
        OnBox::Stays
    } else {
        OnBox::Strayed
    })
}

/// 按下一下之后读到的样子。
enum After {
    /// 该没了的框没了（紧接着再读一屏也没了）。
    Gone,
    /// 还是这一条、光标正好落到该到的那一项：那一屏的选项框 ＋ 那一屏（再核一次 `doubt`）。
    Moved(crate::agents::ChoiceBox, Vec<String>),
    /// 别的：光标没挪 · 挪错 · 该没了却还在 · 该挪光标框却没了。
    Stuck,
}

/// 按下之后：照 `expect` 读屏（至多 [`REDRAWS_PER_PRESS`] 次重画）。等框没了 ⇒ 认不出的那一屏算到了，再读一屏也认不出才算没了；
/// 等光标挪 ⇒ 只有认出这一条、光标落到那一项才算到了（重画到一半认不出的那一帧接着等）。
fn after_press(
    io: &mut dyn BoxIo,
    read: &dyn Fn(&[String]) -> Option<crate::agents::ChoiceBox>,
    expect: crate::agents::Expect,
) -> Result<After, Said> {
    use crate::agents::Expect;
    let reached = |s: &[String]| match (read(s), expect) {
        (None, Expect::Gone) => true,
        (Some(b), Expect::Cursor(c)) => b.cursor == Some(c),
        _ => false,
    };
    let now = io.screen()?;
    let wait = io.patience(REDRAWS_PER_PRESS);
    let after = settle(now, wait, |s| reached(s), || next_screen(io))?;
    Ok(match (read(&after), expect) {
        (None, Expect::Gone) if read(&io.screen()?).is_none() => After::Gone,
        (Some(b), Expect::Cursor(c)) if b.cursor == Some(c) => After::Moved(b, after),
        _ => After::Stuck,
    })
}

/// 等一次重画、变了就再读（到期没变 ⇒ `None`）。
fn next_screen(io: &mut dyn BoxIo) -> Result<Option<Vec<String>>, Said> {
    if io.redrawn() {
        io.screen().map(Some)
    } else {
        Ok(None)
    }
}

/// 生产那一份：在 `sid` 那条会话的终端里认准才按（[`answer_box`] 经读屏驱动 [`Drive`]）。
pub fn press_box(
    sid: &str,
    read: &dyn Fn(&[String]) -> Option<crate::agents::ChoiceBox>,
    doubt: &dyn Fn(&[String]) -> bool,
    keys: crate::agents::BoxKeys,
    want: crate::agents::Meaning,
) -> Result<OnBox, Said> {
    answer_box(&mut Drive::new(sid, None), read, doubt, keys, want)
}

impl BoxIo for Drive<'_> {
    fn open(&mut self) -> Result<Option<Refused>, Said> {
        Drive::open(self)
    }
    fn screen(&mut self) -> Result<Vec<String>, Said> {
        Drive::screen(self)
    }
    fn redrawn(&mut self) -> bool {
        Drive::redrawn(self)
    }
    fn patience(&self, redraws: usize) -> Patience {
        Drive::patience(self, redraws)
    }
    fn tap(&mut self, k: crate::agents::Keystroke) -> Result<Sent, Said> {
        match k {
            crate::agents::Keystroke::Key(name) => self.press(name),
            crate::agents::Keystroke::Char(c) => self.input(None, Some(c), false),
        }
    }
}

/// 生产那一份：看一条会话所在的那个终端、往里按键送字。
pub struct Drive<'a> {
    sid: &'a str,
    client: Option<String>,
    watch: Option<Watch>,
    /// 托管那一形的托管口（取屏经它）；tmux 那一形 ⇒ `None`。
    hosted: Option<std::path::PathBuf>,
}

impl<'a> Drive<'a> {
    /// 还没起看屏的客户端（[`Drive::open`] 才起）。
    pub fn new(sid: &'a str, client: Option<String>) -> Drive<'a> {
        Drive {
            sid,
            client,
            watch: None,
            hosted: None,
        }
    }

    /// 这条会话的 sid。
    pub fn sid(&self) -> &'a str {
        self.sid
    }

    /// 起看屏的那只只读客户端；终端不收（没了 · 只剩 shell · 不归我们）⇒ 原因。
    /// 托管那一形：订托管口的推送（不起 tmux），托管口不应 ⇒ 已经没了；看屏只读、不过门（同实时预览），门在每一下按键送字。
    pub fn open(&mut self) -> Result<Option<Refused>, Said> {
        match self.aim()? {
            Err(why) => Ok(Some(why)),
            Ok(Aim::Hosted(sock)) => {
                let Ok(w) = Watch::hosted(&sock) else {
                    return Ok(Some(Refused::Ended));
                };
                self.watch = Some(w);
                self.hosted = Some(sock);
                Ok(None)
            }
            Ok(Aim::Tmux(t)) => {
                self.watch = Some(Watch::open(None, &t)?);
                Ok(None)
            }
        }
    }

    /// 认目标（[`Drive::open`] 与 [`reachable`] 同这一道门；只问、不起看屏的客户端）：托管那一形 ⇒ 托管口；
    /// tmux 那一形过 `say_target_on`（只剩 shell · 不归我们 ⇒ 原因）。
    pub fn aim(&self) -> Result<Result<Aim, Refused>, Said> {
        if let Some(sock) = terminals::hosted_sock_of(None, Some(self.sid))? {
            return Ok(Ok(Aim::Hosted(sock)));
        }
        Ok(
            terminals::say_target_on(On::default(), self.sid, self.client.as_deref())?
                .map(Aim::Tmux),
        )
    }
}

/// [`Drive::aim`] 认出的目标。
pub enum Aim {
    /// 托管终端：它的托管口。
    Hosted(std::path::PathBuf),
    /// tmux 窗格。
    Tmux(crate::control::sessions::terminals::FollowTarget),
}

/// `sid` 那条会话的终端此刻收不收我们按键（同 [`Drive::open`] 那一道门，只问、不起看屏的客户端）：
/// 收 ⇒ 真；没了 · 只剩 shell · 不归我们 · 判不了 ⇒ 假。待答登记表补记没 hook 的那一种之前问它。
pub fn reachable(sid: &str) -> bool {
    matches!(Drive::new(sid, None).aim(), Ok(Ok(_)))
}

impl Drive<'_> {
    /// 此刻那一屏（纯文本行）。
    pub fn screen(&self) -> Result<Vec<String>, Said> {
        Ok(self.shot(false)?.into_iter().map(|l| l.text).collect())
    }

    /// 此刻那一屏，带属性段（暗 · 反显 …：那一家画的灰字与人打的字只差在这上面）。
    pub fn styled(&self) -> Result<Vec<ScreenLine>, Said> {
        self.shot(true)
    }

    fn shot(&self, color: bool) -> Result<Vec<ScreenLine>, Said> {
        let tz = crate::common::time::Tz::default();
        if let Some(sock) = &self.hosted {
            return Ok(terminals::hosted_screen_at(sock, &tz)?.lines);
        }
        let shot = terminals::preview_on(
            On::default(),
            &TerminalPreviewReq {
                sid: Some(self.sid.to_string()),
                color: Some(color),
                ..TerminalPreviewReq::default()
            },
            &tz,
        )?;
        Ok(shot.lines)
    }

    /// 按一个键（`terminal-input` 键表里的名字）。
    pub fn press(&mut self, key: &str) -> Result<Sent, Said> {
        self.input(Some(key), None, false)
    }

    /// 送进一句（字面字 ＋ 回车）。
    pub fn say(&mut self, text: &str) -> Result<Sent, Said> {
        self.input(None, Some(text), true)
    }

    /// 等下一次重画（到期没变 · 没起看屏的客户端 ⇒ `false`）。
    pub fn redrawn(&mut self) -> bool {
        self.watch.as_mut().is_some_and(Watch::changed)
    }

    /// 托管那一形等屏变到认得的样子的总期限（按一下 · 送一行同这一个；不拿 `REDRAW_WAIT` 乘次数）。
    #[expect(
        clippy::disallowed_methods,
        reason = "替人按键之后等屏变到认得的样子那一次有界等待的总期限：只拿来比此刻过没过，不叫醒谁（每次等重画仍是看屏连接上那一下 `REDRAW_WAIT`）"
    )]
    pub const HOSTED_SETTLE: std::time::Duration = std::time::Duration::from_secs(8);

    /// 这一回等多久：tmux 那一形 ⇒ 至多 `redraws` 次重画；托管那一形 ⇒ 不数次数，从此刻起到 [`Drive::HOSTED_SETTLE`] 为止（单调钟）。
    #[expect(
        clippy::disallowed_methods,
        reason = "替人按键之后那一次有界等待的总期限从单调钟此刻起算，只拿来比过没过，不叫醒谁"
    )]
    pub fn patience(&self, redraws: usize) -> Patience {
        if self.hosted.is_some() {
            Patience::Until(std::time::Instant::now() + Self::HOSTED_SETTLE)
        } else {
            Patience::Redraws(redraws)
        }
    }

    fn input(&mut self, key: Option<&str>, text: Option<&str>, enter: bool) -> Result<Sent, Said> {
        let req = TerminalInputReq {
            sid: Some(self.sid.to_string()),
            key: key.map(str::to_string),
            text: text.map(str::to_string),
            enter: text.map(|_| enter),
            client: self.client.clone(),
            ..TerminalInputReq::default()
        };
        self.forget_then_send(&req, |req, _| {
            crate::control::sessions::terminals::terminals_wire::say(req, &[])
        })
    }

    /// 先忘掉此刻之前的变化，再送 `req`：之后等到的重画才是送那一下带来的。
    /// `send` 是送的那一下（生产 [`Drive::input`] 传 `terminals_wire::say`），拿得到看屏的那只客户端（只读；没起 ⇒ `None`）。
    fn forget_then_send<R>(
        &mut self,
        req: &TerminalInputReq,
        send: impl FnOnce(&TerminalInputReq, Option<&Watch>) -> R,
    ) -> R {
        if let Some(w) = self.watch.as_mut() {
            w.forget();
        }
        send(req, self.watch.as_ref())
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/control/sessions/terminals/screen_drive_tests.rs"]
mod tests;
