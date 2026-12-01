//! 控件树的形状与命中：每种适配只交一棵树（[`Tree`]），「这一下落在哪个控件」只在这里算一处（[`Tree::hit`]）。

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// 适配的名字（`screen-look` 回包里那一格 · `steps.json` 里 `adapter` 那一格）。
pub const ATSPI: &str = "atspi";
pub const CANVAS: &str = "canvas";
pub const CANVAS_OCR: &str = "canvas+ocr";

/// 屏上的一个框（像素）：线上写成 `[x,y,w,h]`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "[i32; 4]", into = "[i32; 4]")]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl From<[i32; 4]> for Rect {
    fn from(a: [i32; 4]) -> Rect {
        Rect {
            x: a[0],
            y: a[1],
            w: a[2],
            h: a[3],
        }
    }
}

impl From<Rect> for [i32; 4] {
    fn from(r: Rect) -> [i32; 4] {
        [r.x, r.y, r.w, r.h]
    }
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.w > 0
            && self.h > 0
            && x >= self.x
            && y >= self.y
            && x < self.x + self.w
            && y < self.y + self.h
    }

    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn area(&self) -> i64 {
        i64::from(self.w.max(0)) * i64::from(self.h.max(0))
    }

    /// 整个落在 `w`×`h` 的屏里、有面积。
    pub fn inside(&self, w: i32, h: i32) -> bool {
        self.w > 0
            && self.h > 0
            && self.x >= 0
            && self.y >= 0
            && self.x + self.w <= w
            && self.y + self.h <= h
    }
}

/// 一个窗口：程序 · 标题 · 框。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Window {
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub rect: Rect,
}

/// 一个控件。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Widget {
    pub role: String,
    pub name: String,
    pub rect: Rect,
    /// 被测程序自带的标记（`accessible-id` · `data-src` · `resource-id` …）。
    pub marks: BTreeMap<String, String>,
    pub window: Window,
    /// 从窗口往下的路径：一层一段 `角色「名字」`，用 `/` 连。
    pub path: String,
    pub depth: u16,
    pub interactive: bool,
    pub focused: bool,
}

/// 一棵树：交出它的适配名 ＋ 控件（先序）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tree {
    pub adapter: String,
    pub widgets: Vec<Widget>,
}

impl Tree {
    /// 命中：框含这一点的控件里最深的；同样深取框最小的。
    pub fn hit(&self, x: i32, y: i32) -> Option<&Widget> {
        self.widgets
            .iter()
            .filter(|w| w.rect.contains(x, y))
            .max_by(|a, b| {
                a.depth
                    .cmp(&b.depth)
                    .then(b.rect.area().cmp(&a.rect.area()))
            })
    }

    /// 有焦点的那一个（几个都说有 ⇒ 最深的）。
    pub fn focused(&self) -> Option<&Widget> {
        self.widgets
            .iter()
            .filter(|w| w.focused)
            .max_by_key(|w| w.depth)
    }

    /// 带名字的控件的名字（比两棵树「新出现 · 不见了」用）。
    pub fn names(&self) -> BTreeSet<String> {
        self.widgets
            .iter()
            .filter(|w| !w.name.trim().is_empty())
            .map(|w| w.name.clone())
            .collect()
    }

    /// 控件清单那几行（编号从 1 数，`look.json` 照同一个次序记框）。
    pub fn rows(&self, screen_w: i32, screen_h: i32) -> Vec<String> {
        self.listed(screen_w, screen_h)
            .iter()
            .enumerate()
            .map(|(i, w)| row(i + 1, w))
            .collect()
    }

    /// 进控件清单的那几个：可交互的与带名字的、框在屏内的（屏的尺寸不知道 ⇒ 不按它剪），按窗口分组（窗口先出现的在前）。
    pub fn listed(&self, screen_w: i32, screen_h: i32) -> Vec<&Widget> {
        let mut order: Vec<&str> = Vec::new();
        for w in &self.widgets {
            if !order.contains(&w.window.title.as_str()) {
                order.push(&w.window.title);
            }
        }
        let mut out = Vec::new();
        for t in order {
            out.extend(self.widgets.iter().filter(|w| {
                w.window.title == t
                    && (w.interactive || !w.name.trim().is_empty())
                    && (screen_w <= 0 || screen_h <= 0 || w.rect.inside(screen_w, screen_h))
            }));
        }
        out
    }
}

/// 控件清单的一行：`#编号 角色 「名字」 [x,y,w,h] 标记…`。
pub fn row(n: usize, w: &Widget) -> String {
    let r = w.rect;
    let mut s = format!(
        "#{n} {} 「{}」 [{},{},{},{}]",
        w.role, w.name, r.x, r.y, r.w, r.h
    );
    for (k, v) in &w.marks {
        s.push_str(&format!(" {k}={v}"));
    }
    if w.focused {
        s.push_str(" focused");
    }
    // 清单按窗口排；每行带上它的窗口，组界看得出。
    if !w.window.title.is_empty() {
        s.push_str(&format!(" window={}", w.window.title));
    }
    s
}

/// 角色是「选一项」的那几种（点到它记成 `select`）。
pub fn is_item(role: &str) -> bool {
    matches!(
        role,
        "menu item"
            | "check menu item"
            | "radio menu item"
            | "list item"
            | "table cell"
            | "tree item"
    )
}
