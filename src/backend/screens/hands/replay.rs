//! 回放：照一份录制一步一步做。每一步先看接手门，再按认法依次找目标，找到恰好一个就做；
//! 都试完没有恰好一个 ⇒ 停，回「第 n 步卡住」，附截图 · 控件清单 · 最近的候选。

use super::cut::{Eyes, Sight};
use super::step::{fill, Action, Button, Hands, Step, Target};
use super::template::{self, Found, Frame};
use super::tree::{self, Tree, Widget, Window};
use crate::act::{Act, Button as ActButton};
use copy_core::copy_text;
use copy_core::said::Said;
use std::collections::BTreeMap;

/// 有人持有时至多等这么久（毫秒）。
pub const PAUSE_MS: u64 = 10 * 60 * 1000;
/// 找目标的期限：录时间隔的这么多倍，夹在下面两个数之间（毫秒）。
const WAIT_TIMES: u64 = 3;
const WAIT_MIN_MS: u64 = 3_000;
const WAIT_MAX_MS: u64 = 15_000;
/// 候选至多几个。
const CANDIDATES: usize = 5;
/// 没找到目标时至多隔这么久再看一眼（画面变了就当场再看）：这是一个有上限的节拍 —— 看一眼本身要一会儿，画面常在那一会儿里变完，
/// 只等「下一次变化」会等不来；只在那一步找目标的期限里转，期限到了就停。
const RELOOK_MS: u64 = 1_000;

/// 回放用的那块屏：看（[`Eyes`]）· 动 · 等画面变 · 接手门 · 找回窗口 · 读模板 · 截图。
pub trait Hand: Eyes {
    fn act(&mut self, a: &Act) -> impl std::future::Future<Output = Result<(), Said>>;
    /// 期限内画面有没有变。
    fn changed(&mut self, within_ms: u64) -> impl std::future::Future<Output = bool>;
    /// 此刻有没有人持有。
    fn held(&self) -> bool;
    /// 等交回（等的是持有那把锁放掉的那一下本身，不隔段再问）；期限内交回了 ⇒ `true`。
    fn wait_free(&mut self, within_ms: u64) -> impl std::future::Future<Output = bool>;
    fn window_named(&mut self, title: &str) -> impl std::future::Future<Output = Option<Window>>;
    fn template(&self, file: &str) -> Option<Frame>;
    fn shot(&mut self) -> impl std::future::Future<Output = String>;
}

/// 卡住的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    NotFound,
    Ambiguous,
}

impl Why {
    pub fn code(self) -> &'static str {
        match self {
            Why::NotFound => "not_found",
            Why::Ambiguous => "ambiguous",
        }
    }
}

/// 回放的结局。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replayed {
    Done {
        steps: u32,
    },
    Stuck {
        step: u32,
        why: Why,
        shot: String,
        widgets: Vec<String>,
        candidates: Vec<String>,
    },
    Paused {
        step: u32,
    },
}

/// 找的结果。
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    One {
        x: i32,
        y: i32,
        widget: Option<Widget>,
    },
    Many,
    None,
}

/// 照一种认法在树里找：恰好一个 · 几个 · 没有。
fn pick<'a>(found: Vec<&'a Widget>, path: &str) -> Option<Result<&'a Widget, ()>> {
    match found.len() {
        0 => None,
        1 => Some(Ok(found[0])),
        _ => {
            let same: Vec<&Widget> = found
                .iter()
                .copied()
                .filter(|w| !path.is_empty() && w.path == path)
                .collect();
            match same.len() {
                1 => Some(Ok(same[0])),
                _ => Some(Err(())),
            }
        }
    }
}

/// 照认法依次找。`window`：比例坐标折回用的那个窗口（找不回 ⇒ 整块屏）。
pub fn find(sight: &Sight, t: &Target, tpl: Option<&Frame>, window: Option<&Window>) -> Hit {
    let tree = &sight.tree;
    let mut many = false;
    let one = |w: &Widget| {
        let (x, y) = w.rect.center();
        Hit::One {
            x,
            y,
            widget: Some(w.clone()),
        }
    };
    if let Some(s) = &t.selector {
        let found: Vec<&Widget> = tree
            .widgets
            .iter()
            .filter(|w| w.role == s.role && w.name == s.name)
            .collect();
        match pick(found, &s.path) {
            Some(Ok(w)) => return one(w),
            Some(Err(())) => many = true,
            None => {}
        }
    }
    if !t.marks.is_empty() {
        let found: Vec<&Widget> = tree
            .widgets
            .iter()
            .filter(|w| t.marks.iter().all(|(k, v)| w.marks.get(k) == Some(v)))
            .collect();
        match pick(found, "") {
            Some(Ok(w)) => return one(w),
            Some(Err(())) => many = true,
            None => {}
        }
    }
    if let Some(a) = &t.anchor {
        let found: Vec<&Widget> = tree.widgets.iter().filter(|w| w.name == a.text).collect();
        match pick(found, "") {
            Some(Ok(w)) => {
                let (ax, ay) = w.rect.center();
                let (x, y) = (ax + a.dx, ay + a.dy);
                // 有选择器的步：锚点那一处得落在同角色的控件上才算。
                let landed = tree.hit(x, y).cloned();
                match (&t.selector, &landed) {
                    (Some(s), Some(l)) if l.role != s.role => {}
                    (Some(_), None) => {}
                    _ => {
                        return Hit::One {
                            x,
                            y,
                            widget: landed,
                        }
                    }
                }
            }
            Some(Err(())) => many = true,
            None => {}
        }
    }
    // 模板只给没有选择器的步（画布）：有树的步控件没了就是没了，照画面去像的地方点就点错了（控件的底色到处都像）。
    if let (Some(tpl), None) = (tpl, &t.selector) {
        match template::find(&sight.frame, tpl) {
            Found::One(x, y) => {
                return Hit::One {
                    x,
                    y,
                    widget: tree.hit(x, y).cloned(),
                }
            }
            Found::Many => many = true,
            Found::None => {}
        }
    }
    if t.selector.is_none() && t.template.is_none() {
        if let Some([fx, fy]) = t.ratio {
            let full = Window {
                rect: tree::Rect {
                    x: 0,
                    y: 0,
                    w: sight.frame.w,
                    h: sight.frame.h,
                },
                ..Window::default()
            };
            let w = window.unwrap_or(&full);
            if w.rect.w > 0 && w.rect.h > 0 && !many {
                return Hit::One {
                    x: w.rect.x + (fx * f64::from(w.rect.w)).round() as i32,
                    y: w.rect.y + (fy * f64::from(w.rect.h)).round() as i32,
                    widget: None,
                };
            }
        }
    }
    if many {
        Hit::Many
    } else {
        Hit::None
    }
}

/// 最近的候选：同角色或名字最像的至多 5 个（照控件清单那一行的样子，编号是它在清单里的号）。
pub fn candidates(tree: &Tree, t: &Target, w: i32, h: i32) -> Vec<String> {
    // 有选择器 ⇒ 比角色与名字；画布上的步 ⇒ 比锚点那段字。
    let (role, name) = match (&t.selector, &t.anchor) {
        (Some(s), _) => (Some(s.role.as_str()), s.name.as_str()),
        (None, Some(a)) => (None, a.text.as_str()),
        (None, None) => return Vec::new(),
    };
    let listed = tree.listed(w, h);
    let mut scored: Vec<(usize, usize)> = listed
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let common = x.name.chars().filter(|c| name.contains(*c)).count();
            let score = usize::from(role == Some(x.role.as_str())) * 1000 + common;
            (score, i)
        })
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(CANDIDATES)
        .map(|(_, i)| tree::row(i + 1, listed[i]))
        .collect()
}

fn button(b: Button) -> ActButton {
    match b {
        Button::Left => ActButton::Left,
        Button::Middle => ActButton::Middle,
        Button::Right => ActButton::Right,
    }
}

fn xy(x: i32, y: i32) -> (u16, u16) {
    (
        u16::try_from(x.max(0)).unwrap_or(u16::MAX),
        u16::try_from(y.max(0)).unwrap_or(u16::MAX),
    )
}

fn click(x: i32, y: i32, b: Button, double: bool) -> Act {
    let (x, y) = xy(x, y);
    Act::Click {
        x,
        y,
        button: button(b),
        double,
    }
}

/// 参数：录时的值，给了的盖上；给了录制里没有的名字 ⇒ `bad_args`。
pub fn values(
    h: &Hands,
    given: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, Said> {
    let mut v: BTreeMap<String, String> = h
        .params
        .iter()
        .map(|p| (p.name.clone(), p.value.clone()))
        .collect();
    for (k, val) in given {
        if !v.contains_key(k) {
            return Err(Said::new(
                "bad_args",
                copy_text("beScreens.replay.unknownParam", &[("name", k)]),
            ));
        }
        v.insert(k.clone(), val.clone());
    }
    Ok(v)
}

/// 这一步要找的目标（`select` 照参数的值找同角色的那一项）。
fn wanted(s: &Step, values: &BTreeMap<String, String>) -> Target {
    match &s.action {
        Action::Select { item } => {
            let mut t = Target::default();
            if let Some(sel) = &s.target.selector {
                let mut sel = sel.clone();
                sel.name = fill(item, values);
                sel.path = String::new();
                t.selector = Some(sel);
            }
            t
        }
        _ => s.target.clone(),
    }
}

/// 目标是空的（录时没有焦点控件的打字 · 按键）：不用找。
fn empty(t: &Target) -> bool {
    t.selector.is_none()
        && t.marks.is_empty()
        && t.anchor.is_none()
        && t.template.is_none()
        && t.ratio.is_none()
}

/// 找一个目标，找不到等画面变了再找，到期限为止。交回找到的那一处或卡住的结局。
async fn locate<H: Hand>(
    h: &mut H,
    step: &Step,
    t: &Target,
    within_ms: u64,
) -> Result<(i32, i32, Option<Widget>), (Why, Sight)> {
    let tpl = t.template.as_deref().and_then(|f| h.template(f));
    let window = h.window_named(&step.window.title).await;
    let until =
        crate::platform::child::Until::after(crate::platform::child::Deadline::millis(within_ms));
    // 看一眼本身要一会儿，画面常在这一会儿里变完：没找到就隔一小段再看（画面变了当场再看），到期再看最后一眼才算没找到。
    let mut last_look = false;
    loop {
        let sight = h.look(None).await;
        match find(&sight, t, tpl.as_ref(), window.as_ref()) {
            Hit::One { x, y, widget } => return Ok((x, y, widget)),
            Hit::Many => return Err((Why::Ambiguous, sight)),
            Hit::None if last_look => return Err((Why::NotFound, sight)),
            Hit::None => {
                let left = until.map_or(0, |u| u.left_ms());
                if left == 0 {
                    last_look = true;
                } else {
                    let _ = h.changed(left.min(RELOOK_MS)).await;
                }
            }
        }
    }
}

/// 照一份录制回放 `from` 到 `until`（缺 ⇒ 头到尾，步号从 1 数）。
pub async fn run<H: Hand>(
    h: &mut H,
    hands: &Hands,
    given: &BTreeMap<String, String>,
    from: Option<u32>,
    until: Option<u32>,
) -> Result<Replayed, Said> {
    let values = values(hands, given)?;
    let lo = from.unwrap_or(1);
    let hi = until.unwrap_or(u32::MAX);
    let mut done = 0;
    for s in hands.steps.iter().filter(|s| s.n >= lo && s.n <= hi) {
        let within = (s.wait.after_ms * WAIT_TIMES).clamp(WAIT_MIN_MS, WAIT_MAX_MS);
        loop {
            if h.held() && !h.wait_free(PAUSE_MS).await {
                return Ok(Replayed::Paused { step: s.n });
            }
            match one_step(h, s, &values, within).await {
                Ok(()) => break,
                Err(Stop::Held) => continue,
                Err(Stop::Stuck(why, sight)) => {
                    let t = wanted(s, &values);
                    let shot = h.shot().await;
                    let (w, hh) = (sight.frame.w, sight.frame.h);
                    return Ok(Replayed::Stuck {
                        step: s.n,
                        why,
                        shot,
                        widgets: sight.tree.rows(w, hh),
                        candidates: candidates(&sight.tree, &t, w, hh),
                    });
                }
                Err(Stop::Failed(e)) => return Err(e),
            }
        }
        done += 1;
    }
    Ok(Replayed::Done { steps: done })
}

enum Stop {
    Held,
    Stuck(Why, Sight),
    Failed(Said),
}

async fn act_or_hold<H: Hand>(h: &mut H, a: Act) -> Result<(), Stop> {
    match h.act(&a).await {
        Ok(()) => Ok(()),
        Err(e) if e.code.as_deref() == Some("held_elsewhere") => Err(Stop::Held),
        Err(e) => Err(Stop::Failed(e)),
    }
}

async fn find_it<H: Hand>(
    h: &mut H,
    s: &Step,
    t: Target,
    within: u64,
) -> Result<(i32, i32, Option<Widget>), Stop> {
    locate(h, s, &t, within)
        .await
        .map_err(|(why, sight)| Stop::Stuck(why, sight))
}

async fn one_step<H: Hand>(
    h: &mut H,
    s: &Step,
    values: &BTreeMap<String, String>,
    within: u64,
) -> Result<(), Stop> {
    let t = wanted(s, values);
    match &s.action {
        Action::Click { button: b } => {
            let (x, y, _) = find_it(h, s, t, within).await?;
            act_or_hold(h, click(x, y, *b, false)).await
        }
        Action::Double { button: b } => {
            let (x, y, _) = find_it(h, s, t, within).await?;
            act_or_hold(h, click(x, y, *b, true)).await
        }
        Action::Select { .. } => {
            let (x, y, _) = find_it(h, s, t, within).await?;
            act_or_hold(h, click(x, y, Button::Left, false)).await
        }
        Action::Drag { to } => {
            let (x, y, _) = find_it(h, s, t, within).await?;
            let (tx, ty, _) = find_it(h, s, (**to).clone(), within).await?;
            act_or_hold(
                h,
                Act::Drag {
                    from: xy(x, y),
                    to: xy(tx, ty),
                },
            )
            .await
        }
        Action::Scroll { down, steps } => {
            let (x, y) = if empty(&t) {
                (0, 0)
            } else {
                let (x, y, _) = find_it(h, s, t, within).await?;
                (x, y)
            };
            let (x, y) = xy(x, y);
            act_or_hold(
                h,
                Act::Scroll {
                    x,
                    y,
                    down: *down,
                    steps: *steps,
                },
            )
            .await
        }
        Action::Keys { keys } => act_or_hold(h, Act::Keys(keys.clone())).await,
        Action::Type { text } => {
            if !empty(&t) {
                let (x, y, w) = find_it(h, s, t, within).await?;
                if !w.is_some_and(|w| w.focused) {
                    act_or_hold(h, click(x, y, Button::Left, false)).await?;
                }
            }
            act_or_hold(h, Act::Type(fill(text, values))).await
        }
    }
}
