//! 切步：持有者那一条过了门的输入消息（指针 · 按键）逐条进来，切成一步一步（[`Cut`]）。每一步开头取一次眼前（[`Eyes`]），
//! 目标的几种认法、效果、等待、参数都在这里定。

use super::step::{
    placeholder, Action, Anchor, Button, Dir, Effect, Hands, Param, Selector, Step, Target, Wait,
};
use super::template::{self, Frame};
use super::tree::{self, Tree, Widget, Window};

/// 放开时离按下不超过这么远算点了一下。
const CLICK_SLOP: i32 = 4;
/// 同点同键两下相隔不超过它并成双击（毫秒）。
const DOUBLE_MS: i64 = 400;
/// 同方向的滚轮离上一格不超过这么远才并成一步。
const SCROLL_SLOP: i32 = 16;
/// 效果里新出现 · 不见了的名字各至多这么多个。
const EFFECT_MAX: usize = 10;

/// 一次眼前：控件树 ＋ 整屏画面 ＋ 那一点所在的窗口（没树时由画布那一种问）。
#[derive(Debug, Clone, Default)]
pub struct Sight {
    pub tree: Tree,
    pub frame: Frame,
    pub window_at: Option<Window>,
}

/// 取眼前的那一方（真屏 · 判据的假屏）。
pub trait Eyes {
    /// `at`：这一下落在哪（问那一点的窗口用）。
    fn look(&mut self, at: Option<(i32, i32)>) -> impl std::future::Future<Output = Sight>;
}

/// 一条输入消息拆出来的那一下。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Pointer { x: i32, y: i32, mask: u8 },
    Key { sym: u32, down: bool },
}

/// RFB 客户端消息 → 那一下（指针 5 · 按键 4；别的不管）。
pub fn input_of(msg: &[u8]) -> Option<Input> {
    match msg {
        [5, mask, x0, x1, y0, y1] => Some(Input::Pointer {
            x: i32::from(u16::from_be_bytes([*x0, *x1])),
            y: i32::from(u16::from_be_bytes([*y0, *y1])),
            mask: *mask,
        }),
        [4, down, _, _, k0, k1, k2, k3] => Some(Input::Key {
            sym: u32::from_be_bytes([*k0, *k1, *k2, *k3]),
            down: *down != 0,
        }),
        // QEMU 扩展键（子类型 0）：照按键算。
        [255, 0, d0, d1, k0, k1, k2, k3, ..] => Some(Input::Key {
            sym: u32::from_be_bytes([*k0, *k1, *k2, *k3]),
            down: u16::from_be_bytes([*d0, *d1]) != 0,
        }),
        _ => None,
    }
}

/// 按着的那一下。
struct Press {
    x: i32,
    y: i32,
    button: Button,
    at_ms: i64,
    sight: Sight,
}

/// 攒着的字。
struct Typing {
    text: String,
    at_ms: i64,
    sight: Sight,
    target: Option<Widget>,
}

/// 一份录制的切法与记下的东西。
pub struct Cut<E: Eyes> {
    eyes: E,
    pub hands: Hands,
    /// 要落盘的图（文件名 · PNG 前的画面）。落盘后清空。
    pub images: Vec<(String, Frame)>,
    mask: u8,
    press: Option<Press>,
    typing: Option<Typing>,
    /// 上一步开头的树（算效果 · appears 用）。
    last_tree: Option<Tree>,
    last_window: Option<Window>,
    last_at: i64,
    mods: Mods,
    /// 记过几张模板（文件名的序号）。
    templates: u32,
    /// 上一步是点击时点在哪（并双击用）。
    last_click: Option<(i32, i32)>,
    /// 上一格滚轮在哪（并滚动用）。
    last_scroll: (i32, i32),
}

/// 按着的修饰键：shift · ctrl · alt · super 各左右两位（第 m 种第 side 侧 ＝ 第 `m*2+side` 位）。
#[derive(Default, Clone, Copy)]
struct Mods(u8);

impl Mods {
    fn shift(self) -> bool {
        self.0 & 0b0000_0011 != 0
    }
    fn ctrl(self) -> bool {
        self.0 & 0b0000_1100 != 0
    }
    fn alt(self) -> bool {
        self.0 & 0b0011_0000 != 0
    }
    fn sup(self) -> bool {
        self.0 & 0b1100_0000 != 0
    }
}

impl<E: Eyes> Cut<E> {
    pub fn new(eyes: E, screen: &str, n: u32, at_ms: i64) -> Cut<E> {
        Cut {
            eyes,
            hands: Hands {
                screen: screen.to_string(),
                n,
                started_ms: at_ms,
                ..Hands::default()
            },
            images: Vec::new(),
            mask: 0,
            press: None,
            typing: None,
            last_tree: None,
            last_window: None,
            last_at: at_ms,
            mods: Mods::default(),
            templates: 0,
            last_click: None,
            last_scroll: (i32::MIN / 2, i32::MIN / 2),
        }
    }

    /// 喂一条输入消息（整条，打头是类型号）。交回步数变没变（变了 ⇒ 该落盘）。
    pub async fn feed(&mut self, msg: &[u8], at_ms: i64) -> bool {
        let Some(input) = input_of(msg) else {
            return false;
        };
        let before = self.hands.steps.len();
        match input {
            Input::Pointer { x, y, mask } => self.pointer(x, y, mask, at_ms).await,
            Input::Key { sym, down } => self.key(sym, down, at_ms).await,
        }
        self.hands.steps.len() != before
    }

    /// 收：攒着的字收成一步，再看一眼算最后一步的效果，记上结尾截图与 `closed`。
    pub async fn finish(&mut self, at_ms: i64) {
        self.flush_typing();
        let sight = self.eyes.look(None).await;
        self.settle(&sight.tree, sight.window_at.as_ref());
        if !self.hands.steps.is_empty() {
            self.shot("end", &sight.frame);
        }
        self.hands.ended_ms = at_ms;
        self.hands.closed = true;
    }

    async fn pointer(&mut self, x: i32, y: i32, mask: u8, at_ms: i64) {
        let pressed = mask & !self.mask;
        let released = self.mask & !mask;
        self.mask = mask;
        for (bit, button) in [(1u8, Button::Left), (2, Button::Middle), (4, Button::Right)] {
            if pressed & bit != 0 && self.press.is_none() {
                self.flush_typing();
                let sight = self.begin(Some((x, y))).await;
                self.press = Some(Press {
                    x,
                    y,
                    button,
                    at_ms,
                    sight,
                });
            }
            // 只收按下的那个键的松开（按着左键再按右键，右键那一下不切步）。
            if released & bit != 0 && self.press.as_ref().is_some_and(|p| p.button == button) {
                if let Some(p) = self.press.take() {
                    self.release(p, x, y);
                }
            }
        }
        // 按着键时的滚轮不切步（拖着滚的那一段算在拖里）。
        for (bit, down) in [(8u8, false), (16, true)] {
            if pressed & bit != 0 && self.press.is_none() {
                self.scroll(x, y, down, at_ms).await;
            }
        }
    }

    async fn scroll(&mut self, x: i32, y: i32, down: bool, at_ms: i64) {
        if let Some(Step {
            action: Action::Scroll { down: d, steps },
            ..
        }) = self.hands.steps.last_mut()
        {
            // 同方向、离上一格不远（同一处滚、隔得近）才并。
            let near = (x - self.last_scroll.0).abs() <= SCROLL_SLOP
                && (y - self.last_scroll.1).abs() <= SCROLL_SLOP;
            if *d == down && near && self.typing.is_none() {
                self.last_scroll = (x, y);
                *steps = steps.saturating_add(1);
                self.last_at = at_ms;
                return;
            }
        }
        self.flush_typing();
        let sight = self.begin(Some((x, y))).await;
        let (target, window) = self.target_at(&sight, x, y);
        self.push(
            at_ms,
            window,
            target,
            Action::Scroll { down, steps: 1 },
            &sight,
        );
        self.last_scroll = (x, y);
    }

    fn release(&mut self, p: Press, x: i32, y: i32) {
        let near = (x - p.x).abs() <= CLICK_SLOP && (y - p.y).abs() <= CLICK_SLOP;
        if near {
            // 同点同键、隔得近 ⇒ 上一步改成双击。
            let spot = self.last_click.take();
            if let (Some(last), Some((lx, ly))) = (self.hands.steps.last_mut(), spot) {
                if let Action::Click { button } = last.action {
                    if button == p.button
                        && p.at_ms - last.at_ms <= DOUBLE_MS
                        && (p.x - lx).abs() <= CLICK_SLOP
                        && (p.y - ly).abs() <= CLICK_SLOP
                    {
                        last.action = Action::Double { button };
                        self.last_at = p.at_ms;
                        return;
                    }
                }
            }
        }
        let (target, window) = self.target_at(&p.sight, p.x, p.y);
        let action = if !near {
            let (to, _) = self.target_at(&p.sight, x, y);
            Action::Drag { to: Box::new(to) }
        } else {
            match p.sight.tree.hit(p.x, p.y) {
                Some(w) if tree::is_item(&w.role) && p.button == Button::Left => {
                    let name = self.param(&w.name.clone(), "item", &w.name.clone());
                    Action::Select {
                        item: placeholder(&name),
                    }
                }
                _ => Action::Click { button: p.button },
            }
        };
        let is_click = matches!(action, Action::Click { .. });
        let sight = p.sight;
        self.push(p.at_ms, window, target, action, &sight);
        if is_click {
            self.last_click = Some((p.x, p.y));
        }
    }

    async fn key(&mut self, sym: u32, down: bool, at_ms: i64) {
        // 左右两侧各记一位：松开一侧不清另一侧。
        let bit = match sym {
            0xffe1 | 0xffe2 => Some((0, sym - 0xffe1)),
            0xffe3 | 0xffe4 => Some((1, sym - 0xffe3)),
            0xffe7..=0xffea => Some((2, (sym - 0xffe7) % 2)),
            0xffeb | 0xffec => Some((3, sym - 0xffeb)),
            _ => None,
        };
        if let Some((m, side)) = bit {
            let flag = 1u8 << (m * 2 + side);
            if down {
                self.mods.0 |= flag;
            } else {
                self.mods.0 &= !flag;
            }
        }
        if !down || is_modifier(sym) {
            return;
        }
        let plain = !(self.mods.ctrl() || self.mods.alt() || self.mods.sup());
        if plain {
            if let Some(c) = char_of(sym) {
                if self.typing.is_none() {
                    let sight = self.begin(None).await;
                    let target = sight.tree.focused().cloned();
                    self.typing = Some(Typing {
                        text: String::new(),
                        at_ms,
                        sight,
                        target,
                    });
                }
                if let Some(t) = self.typing.as_mut() {
                    t.text.push(c);
                }
                return;
            }
            if sym == 0xff08 {
                if let Some(t) = self.typing.as_mut() {
                    t.text.pop();
                    return;
                }
            }
        }
        let Some(name) = key_name(sym) else {
            return;
        };
        let mut combo = Vec::new();
        if self.mods.ctrl() {
            combo.push("ctrl");
        }
        if self.mods.alt() {
            combo.push("alt");
        }
        if self.mods.sup() {
            combo.push("super");
        }
        // shift 只在组合里或功能键上记（可打印的字已经是 shift 之后的那一个）。
        if self.mods.shift() {
            combo.push("shift");
        }
        let keys = combo
            .into_iter()
            .map(str::to_string)
            .chain(std::iter::once(name))
            .collect::<Vec<_>>()
            .join("+");
        self.flush_typing();
        let sight = self.begin(None).await;
        let focused = sight.tree.focused().cloned();
        let (target, window) = match &focused {
            Some(w) => (self.target_of(&sight, w), w.window.clone()),
            None => (
                Target::default(),
                sight.window_at.clone().unwrap_or_default(),
            ),
        };
        self.push(at_ms, window, target, Action::Keys { keys }, &sight);
    }

    /// 攒着的字收成一步。
    fn flush_typing(&mut self) {
        let Some(t) = self.typing.take() else { return };
        if t.text.is_empty() {
            return;
        }
        let (target, window) = match &t.target {
            Some(w) => (self.target_of(&t.sight, w), w.window.clone()),
            None => (
                Target::default(),
                t.sight.window_at.clone().unwrap_or_default(),
            ),
        };
        let label = t
            .target
            .as_ref()
            .map(|w| w.name.clone())
            .unwrap_or_default();
        let name = self.param(&label, "text", &t.text);
        self.push(
            t.at_ms,
            window,
            target,
            Action::Type {
                text: placeholder(&name),
            },
            &t.sight,
        );
    }

    /// 一步开头：取眼前，记上一步的效果。
    async fn begin(&mut self, at: Option<(i32, i32)>) -> Sight {
        let sight = self.eyes.look(at).await;
        if self.hands.adapter.is_empty() {
            self.hands.adapter = sight.tree.adapter.clone();
        }
        sight
    }

    /// 上一步的效果：拿这一刻的树比上一步开头的。
    fn settle(&mut self, now: &Tree, window: Option<&Window>) {
        let (Some(prev), Some(last)) = (self.last_tree.as_ref(), self.hands.steps.last_mut())
        else {
            return;
        };
        let (a, b) = (prev.names(), now.names());
        last.effect = Effect {
            appeared: b.difference(&a).take(EFFECT_MAX).cloned().collect(),
            gone: a.difference(&b).take(EFFECT_MAX).cloned().collect(),
            window_changed: match (window, self.last_window.as_ref()) {
                (Some(w), Some(p)) => w.title != p.title,
                _ => false,
            },
        };
    }

    /// 记一步。
    fn push(&mut self, at_ms: i64, window: Window, target: Target, action: Action, sight: &Sight) {
        self.last_click = None;
        self.settle(&sight.tree, Some(&window));
        let appears = match (&target.selector, &self.last_tree) {
            (Some(s), Some(prev)) => !prev.names().contains(&s.name) && !s.name.is_empty(),
            _ => false,
        };
        let changed = self
            .hands
            .steps
            .last()
            .is_some_and(|s| s.effect.window_changed);
        if self.hands.steps.is_empty() {
            self.shot("start", &sight.frame);
        } else if changed {
            let k = self.hands.steps.len();
            self.shot(&format!("step{k}"), &sight.frame);
        }
        let n = self.hands.steps.len() as u32 + 1;
        self.hands.steps.push(Step {
            n,
            at_ms,
            window: window.clone(),
            target,
            action,
            effect: Effect::default(),
            wait: Wait {
                after_ms: (at_ms - self.last_at).max(0) as u64,
                appears,
            },
        });
        // 参数记的是第几步：刚取的那个名字落在这一步上。
        for p in self.hands.params.iter_mut() {
            if p.step == 0 {
                p.step = n;
            }
        }
        self.last_tree = Some(sight.tree.clone());
        self.last_window = Some(window);
        self.last_at = at_ms;
    }

    fn shot(&mut self, name: &str, frame: &Frame) {
        if frame.w > 0 && frame.h > 0 {
            let file = format!("shot-{name}.png");
            self.hands.shots.push(file.clone());
            self.images.push((file, frame.clone()));
        }
    }

    /// 起一个参数：名照控件名（没有 ⇒ `<kind><k>`），重名加 `-2` 起的序号。值是录时的。步号等 [`Self::push`] 填。
    fn param(&mut self, label: &str, kind: &str, value: &str) -> String {
        let base = {
            let l = label.trim();
            if l.is_empty() {
                let k = self
                    .hands
                    .params
                    .iter()
                    .filter(|p| {
                        p.name
                            .strip_prefix(kind)
                            .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                    })
                    .count()
                    + 1;
                format!("{kind}{k}")
            } else {
                l.to_string()
            }
        };
        let mut name = base.clone();
        let mut i = 2;
        while self.hands.params.iter().any(|p| p.name == name) {
            name = format!("{base}-{i}");
            i += 1;
        }
        self.hands.params.push(Param {
            name: name.clone(),
            value: value.to_string(),
            step: 0,
        });
        name
    }

    /// 那一点的目标与窗口。
    fn target_at(&mut self, sight: &Sight, x: i32, y: i32) -> (Target, Window) {
        match sight.tree.hit(x, y).cloned() {
            Some(w) if sight.tree.adapter == tree::ATSPI => {
                let t = self.target_of(sight, &w);
                (t, w.window)
            }
            hit => {
                // 画布：窗口问画布那一种；锚点是最近的那段认出的字；模板 ＋ 比例坐标。
                let window = sight.window_at.clone().unwrap_or(Window {
                    rect: tree::Rect {
                        x: 0,
                        y: 0,
                        w: sight.frame.w,
                        h: sight.frame.h,
                    },
                    ..Window::default()
                });
                let mut t = Target {
                    anchor: nearest_text(&sight.tree, x, y, hit.as_ref()),
                    ratio: ratio_in(&window, x, y),
                    ..Target::default()
                };
                t.template = self.template(&sight.frame, x, y);
                (t, window)
            }
        }
    }

    /// 落在控件上的目标：选择器 · 标记 · 没名字时的锚点 · 模板 · 比例坐标 · 框。
    fn target_of(&mut self, sight: &Sight, w: &Widget) -> Target {
        let (cx, cy) = w.rect.center();
        let named = !w.name.trim().is_empty();
        Target {
            selector: Some(Selector {
                role: w.role.clone(),
                name: w.name.clone(),
                path: w.path.clone(),
            }),
            marks: w.marks.clone(),
            anchor: if named {
                None
            } else {
                nearest_named(&sight.tree, w)
            },
            template: self.template(&sight.frame, cx, cy),
            ratio: ratio_in(&w.window, cx, cy),
            rect: w.rect,
        }
    }

    fn template(&mut self, frame: &Frame, x: i32, y: i32) -> Option<String> {
        let t = template::around(frame, x, y)?;
        self.templates += 1;
        let file = format!("t{}.png", self.templates);
        self.images.push((file.clone(), t));
        Some(file)
    }
}

/// 相对窗口的比例坐标。
fn ratio_in(w: &Window, x: i32, y: i32) -> Option<[f64; 2]> {
    (w.rect.w > 0 && w.rect.h > 0).then(|| {
        [
            f64::from(x - w.rect.x) / f64::from(w.rect.w),
            f64::from(y - w.rect.y) / f64::from(w.rect.h),
        ]
    })
}

/// 目标在锚点哪一边。
fn dir_of(dx: i32, dy: i32) -> Dir {
    if dx.abs() >= dy.abs() {
        if dx >= 0 {
            Dir::Right
        } else {
            Dir::Left
        }
    } else if dy >= 0 {
        Dir::Below
    } else {
        Dir::Above
    }
}

fn anchor_from(a: &Widget, tx: i32, ty: i32) -> Anchor {
    let (ax, ay) = a.rect.center();
    let (dx, dy) = (tx - ax, ty - ay);
    Anchor {
        text: a.name.clone(),
        dir: dir_of(dx, dy),
        dx,
        dy,
    }
}

fn dist2(a: (i32, i32), b: (i32, i32)) -> i64 {
    let (dx, dy) = (i64::from(a.0 - b.0), i64::from(a.1 - b.1));
    dx * dx + dy * dy
}

/// 同一窗口里离这个控件最近的带名字的那一个。
fn nearest_named(t: &Tree, w: &Widget) -> Option<Anchor> {
    let c = w.rect.center();
    t.widgets
        .iter()
        .filter(|o| {
            o.window.title == w.window.title && !o.name.trim().is_empty() && o.path != w.path
        })
        .min_by_key(|o| dist2(o.rect.center(), c))
        .map(|o| anchor_from(o, c.0, c.1))
}

/// 画布：离这一点最近的那段认出的字（落在字上 ⇒ 就是它）。
fn nearest_text(t: &Tree, x: i32, y: i32, hit: Option<&Widget>) -> Option<Anchor> {
    if let Some(h) = hit.filter(|h| !h.name.trim().is_empty()) {
        return Some(anchor_from(h, x, y));
    }
    t.widgets
        .iter()
        .filter(|o| !o.name.trim().is_empty())
        .min_by_key(|o| dist2(o.rect.center(), (x, y)))
        .map(|o| anchor_from(o, x, y))
}

fn is_modifier(sym: u32) -> bool {
    (0xffe1..=0xffee).contains(&sym)
}

/// 可打印的字：Latin-1 照码位；Unicode keysym（`0x1000000 + 码位`）照码位。
pub fn char_of(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(sym),
        // 小键盘上的数字与运算符。
        0xffb0..=0xffb9 => char::from_u32(sym - 0xffb0 + u32::from(b'0')),
        0xffaa => Some('*'),
        0xffab => Some('+'),
        0xffad => Some('-'),
        0xffae => Some('.'),
        0xffaf => Some('/'),
        0x0100_0000..=0x0110_ffff => char::from_u32(sym - 0x0100_0000).filter(|c| !c.is_control()),
        _ => None,
    }
}

/// 非可打印的键 → 键名（与 `act::keysym_of` 认的同一套）；带修饰键的字母 ⇒ 小写字母本身。
pub fn key_name(sym: u32) -> Option<String> {
    let n = match sym {
        0xff0d | 0xff8d => "enter",
        0xff1b => "esc",
        0xff09 => "tab",
        0xff08 => "backspace",
        0xffff => "delete",
        0xff52 => "up",
        0xff54 => "down",
        0xff51 => "left",
        0xff53 => "right",
        0xff50 => "home",
        0xff57 => "end",
        0xff55 => "pageup",
        0xff56 => "pagedown",
        0x20 => "space",
        0xffbe..=0xffc9 => return Some(format!("f{}", sym - 0xffbd)),
        _ => return char_of(sym).map(|c| c.to_lowercase().collect()),
    };
    Some(n.to_string())
}
