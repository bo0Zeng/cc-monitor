//! 动：点击 · 拖 · 滚 · 按键 · 打字。动之前先过接手门（别人持有 ⇒ `held_elsewhere`，不连 `vnc.sock`）。
//! 打字：Latin-1 的字走 keysym；别的字在这台用 `xdotool type`（带那块屏的 `DISPLAY`）打，只这一处。

use crate::look::Region;
use crate::platform::child::{Child, Deadline};
use crate::platform::fs::Own;
use crate::rfb::Rfb;
use copy_core::copy_text;
use copy_core::said::Said;
use vnc::{ClientKeyEvent, ClientMouseEvent, X11Event};

/// 哪个键（指针按钮掩码的位）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

impl Button {
    fn mask(self) -> u8 {
        match self {
            Button::Left => 1,
            Button::Middle => 2,
            Button::Right => 4,
        }
    }
}

/// 一下动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Click {
        x: u16,
        y: u16,
        button: Button,
        double: bool,
    },
    Drag {
        from: (u16, u16),
        to: (u16, u16),
    },
    Scroll {
        x: u16,
        y: u16,
        down: bool,
        steps: u16,
    },
    /// 键名组合（`ctrl+a` · `enter`），按下去再倒着放开。
    Keys(String),
    Type(String),
}

/// `xdotool type` 的期限。
const XDOTOOL_WITHIN_MS: u64 = 30_000;

/// 动完等画面稳下来的上限（毫秒）；到了还在变 ⇒ 照那一刻比，`settled` 为假。
pub const SETTLE_MAX_MS: u64 = 3_000;

/// 动完的效果：画面变了的那一块外框（没变 ⇒ `None`）· 等到画面稳了没有。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub changed: Option<Region>,
    pub settled: bool,
}

/// 做一下：屏不在 ⇒ `no_screen`；别人持有 ⇒ `held_elsewhere`；键名认不出 ⇒ `bad_args`；要 xdotool 却没有 ⇒ `no_xdotool`。
/// 找 xdotool 照起会话那一份 PATH。只动不等（回放用）。
pub async fn act(own: &Own, id: &str, a: &Act) -> Result<(), Said> {
    let path = crate::platform::shell::probe_path();
    act_on(own, id, a, path.as_deref().map(std::ffi::OsStr::new)).await
}

/// 同 [`act`]，找 xdotool 照给的这份 PATH。
pub async fn act_on(
    own: &Own,
    id: &str,
    a: &Act,
    path: Option<&std::ffi::OsStr>,
) -> Result<(), Said> {
    let (rfb, _) = send_from(own, id, a, path).await?;
    rfb.close().await;
    Ok(())
}

/// 做一下，再等画面稳下来（等法同 `screen-wait` 的「不再变」，上限 [`SETTLE_MAX_MS`]），比动之前与此刻的两帧。码同 [`act_on`]。
pub async fn act_seen(
    own: &Own,
    id: &str,
    a: &Act,
    path: Option<&std::ffi::OsStr>,
) -> Result<Seen, Said> {
    let (mut rfb, before) = send_from(own, id, a, path).await?;
    let waited = crate::look::settle(&mut rfb, crate::look::QUIET_DEFAULT_MS, SETTLE_MAX_MS).await;
    let seen = waited.map(|w| Seen {
        changed: changed_box(&before, &rfb.pixels, rfb.width, rfb.height),
        settled: matches!(w, crate::look::Waited::Met),
    });
    rfb.close().await;
    seen
}

/// 两帧（BGRA，后一帧 `width`×`height`）逐像素比，变了的像素的外框；一个都没变 ⇒ `None`；尺寸不同 ⇒ 整屏一个框。
pub fn changed_box(before: &[u8], after: &[u8], width: u16, height: u16) -> Option<Region> {
    let whole = Region {
        x: 0,
        y: 0,
        width,
        height,
    };
    if before.len() != after.len() {
        return (width > 0 && height > 0).then_some(whole);
    }
    let w = width as usize;
    if w == 0 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, _) in before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
    {
        let (x, y) = (i % w, i / w);
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    (x0 != usize::MAX).then(|| Region {
        x: x0 as u16,
        y: y0 as u16,
        width: (x1 - x0 + 1) as u16,
        height: (y1 - y0 + 1) as u16,
    })
}

/// 送这一下，交回还连着的那一条（这一下的输入都已落到屏上）与动之前那一帧（连屏时收齐的那一整屏）。
async fn send_from(
    own: &Own,
    id: &str,
    a: &Act,
    path: Option<&std::ffi::OsStr>,
) -> Result<(Rfb, Vec<u8>), Said> {
    let Some(facts) = crate::home::find(own, id) else {
        return Err(Said::new(
            "no_screen",
            copy_text("beScreens.screen.none", &[("id", id)]),
        ));
    };
    if crate::hold::held(own, id) {
        return Err(Said::new(
            "held_elsewhere",
            copy_text("beScreens.hold.elsewhere", &[("id", id)]),
        ));
    }
    let plan = plan(a)?;
    let wants_xdotool = plan.iter().any(|s| matches!(s, Step::Xdotool(_)));
    if wants_xdotool && !crate::run::on_path("xdotool", path) {
        return Err(Said::new(
            "no_xdotool",
            copy_text("beScreens.act.noXdotool", &[]),
        ));
    }
    let mut rfb = Rfb::connect(&crate::home::sock_of(own, id)?).await?;
    let before = rfb.pixels.clone();
    let mut sent = Ok(());
    for step in plan {
        let r = match step {
            Step::Rfb(ev) => rfb.send(ev).await,
            // 前面经 RFB 送的先落到屏上（一整屏往返），再交 xdotool 打（挪到阻塞池上跑），先后不乱。
            Step::Xdotool(text) => match rfb.full_frame().await {
                Ok(()) => {
                    let (display, xauth) = (facts.display, facts.xauth.clone());
                    tokio::task::spawn_blocking(move || xdotool(display, &xauth, &text))
                        .await
                        .unwrap_or_else(|e| {
                            Err(Said::with_raw(
                                copy_text("beScreens.act.xdotoolFailed", &[]),
                                e,
                            ))
                        })
                }
                Err(e) => Err(e),
            },
        };
        if r.is_err() {
            sent = r;
            break;
        }
    }
    // 输入经 vnc-rs 的发送队异步写出：要一整屏、收齐，前面那几条就都已经写到屏上（同一条连接按先后）。
    if sent.is_ok() {
        sent = rfb.full_frame().await;
    }
    match sent {
        Ok(()) => Ok((rfb, before)),
        Err(e) => {
            rfb.close().await;
            Err(e)
        }
    }
}

/// 一下动作拆成的那几步。
#[derive(Debug, Clone)]
pub enum Step {
    Rfb(X11Event),
    Xdotool(String),
}

fn pointer(x: u16, y: u16, mask: u8) -> Step {
    Step::Rfb(X11Event::PointerEvent(ClientMouseEvent {
        position_x: x,
        position_y: y,
        bottons: mask,
    }))
}

fn key(sym: u32, down: bool) -> Step {
    Step::Rfb(X11Event::KeyEvent(ClientKeyEvent { keycode: sym, down }))
}

/// 拆成几步（纯的：判据照它核）。
pub fn plan(a: &Act) -> Result<Vec<Step>, Said> {
    Ok(match a {
        Act::Click {
            x,
            y,
            button,
            double,
        } => {
            let mut v = vec![pointer(*x, *y, 0)];
            for _ in 0..if *double { 2 } else { 1 } {
                v.push(pointer(*x, *y, button.mask()));
                v.push(pointer(*x, *y, 0));
            }
            v
        }
        Act::Drag { from, to } => vec![
            pointer(from.0, from.1, 0),
            pointer(from.0, from.1, 1),
            pointer(to.0, to.1, 1),
            pointer(to.0, to.1, 0),
        ],
        Act::Scroll { x, y, down, steps } => {
            let m = if *down { 16 } else { 8 };
            let mut v = vec![pointer(*x, *y, 0)];
            for _ in 0..(*steps).max(1) {
                v.push(pointer(*x, *y, m));
                v.push(pointer(*x, *y, 0));
            }
            v
        }
        Act::Keys(combo) => {
            let syms = combo
                .split('+')
                .map(|k| keysym_of(k.trim()))
                .collect::<Option<Vec<u32>>>()
                .ok_or_else(|| {
                    Said::new(
                        "bad_args",
                        copy_text("beScreens.act.badKeys", &[("keys", combo)]),
                    )
                })?;
            let mut v: Vec<Step> = syms.iter().map(|s| key(*s, true)).collect();
            v.extend(syms.iter().rev().map(|s| key(*s, false)));
            v
        }
        Act::Type(text) => {
            let mut v = Vec::new();
            let mut other = String::new();
            for c in text.chars() {
                match char_sym(c) {
                    Some(s) => {
                        if !other.is_empty() {
                            v.push(Step::Xdotool(std::mem::take(&mut other)));
                        }
                        v.push(key(s, true));
                        v.push(key(s, false));
                    }
                    None => other.push(c),
                }
            }
            if !other.is_empty() {
                v.push(Step::Xdotool(other));
            }
            v
        }
    })
}

/// 一个字的 keysym：Latin-1 照码位；回车 · 制表另有键；别的 ⇒ `None`（走 xdotool）。
pub fn char_sym(c: char) -> Option<u32> {
    match c {
        '\n' => Some(0xff0d),
        '\t' => Some(0xff09),
        ' '..='~' | '\u{a0}'..='\u{ff}' => Some(c as u32),
        _ => None,
    }
}

/// 键名 → keysym（不分大小写）。
pub fn keysym_of(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    Some(match n.as_str() {
        "ctrl" | "control" => 0xffe3,
        "shift" => 0xffe1,
        "alt" => 0xffe9,
        "super" | "meta" | "win" => 0xffeb,
        "enter" | "return" => 0xff0d,
        "esc" | "escape" => 0xff1b,
        "tab" => 0xff09,
        "backspace" => 0xff08,
        "delete" | "del" => 0xffff,
        "space" => 0x20,
        "up" => 0xff52,
        "down" => 0xff54,
        "left" => 0xff51,
        "right" => 0xff53,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        _ => {
            if let Some(f) = n.strip_prefix('f').and_then(|d| d.parse::<u32>().ok()) {
                return (1..=12).contains(&f).then(|| 0xffbd + f);
            }
            let mut cs = name.chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) => return char_sym(c),
                _ => return None,
            }
        }
    })
}

/// 非 Latin-1 的那一段：这台用 `xdotool type` 打进那块屏。
fn xdotool(display: u32, xauth: &str, text: &str) -> Result<(), Said> {
    #[expect(
        clippy::disallowed_methods,
        reason = "非 Latin-1 的字经 xdotool 打进屏（只这一处）：程序名固定，环境只带那块屏的 DISPLAY"
    )]
    let c = Child::new("xdotool")
        .args(["type", "--", text])
        .env("DISPLAY", format!(":{display}"))
        .env("XAUTHORITY", xauth);
    c.run(Deadline::millis(XDOTOOL_WITHIN_MS))
        .map(|_| ())
        .map_err(|e| Said::with_raw(copy_text("beScreens.act.xdotoolFailed", &[]), e))
}
