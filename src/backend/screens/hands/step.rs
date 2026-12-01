//! 一步的结构：`steps.json` 那一份（一份录制 [`Hands`] · 一步 [`Step`] · 目标的几种认法 [`Target`] · 动作 [`Action`]）。

use super::tree::{Rect, Window};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 「没有可投的会话」那一格的值。
pub const NOBODY: &str = "nobody";

/// 一份录制（`hands/<n>/steps.json`）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Hands {
    pub screen: String,
    pub n: u32,
    /// 录时用的适配。
    pub adapter: String,
    pub started_ms: i64,
    #[serde(default)]
    pub ended_ms: i64,
    /// 收好了。
    #[serde(default)]
    pub closed: bool,
    /// 投给了哪条会话（[`NOBODY`] ＝ 没有可投的；空 ＝ 还没投）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub delivered: String,
    #[serde(default)]
    pub params: Vec<Param>,
    /// 关键截图（`hands/<n>/` 里的文件名）。
    #[serde(default)]
    pub shots: Vec<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// 一个参数：人敲的字 · 选的条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    pub value: String,
    /// 第几步（从 1 数）。
    pub step: u32,
}

/// 一步。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub n: u32,
    pub at_ms: i64,
    #[serde(default)]
    pub window: Window,
    pub target: Target,
    pub action: Action,
    #[serde(default)]
    pub effect: Effect,
    #[serde(default)]
    pub wait: Wait,
}

/// 目标的几种认法（回放时依次试）。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Target {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<Selector>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
    /// 模板图的文件名（同一个 `hands/<n>/` 里）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// 相对窗口的比例坐标。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<[f64; 2]>,
    /// 录时那个控件的框（只给人看、给候选比；回放不照它点）。
    #[serde(default)]
    pub rect: Rect,
}

/// 角色 · 名字 · 从窗口往下的路径。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selector {
    pub role: String,
    pub name: String,
    #[serde(default)]
    pub path: String,
}

/// 锚点：离目标最近的带名字的那一个、目标在它哪一边、目标中心到它中心的偏移。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub text: String,
    pub dir: Dir,
    pub dx: i32,
    pub dy: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dir {
    Left,
    Right,
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    #[default]
    Left,
    Middle,
    Right,
}

/// 动作。`type` · `select` 的字里 `{名}` 是参数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    Click {
        #[serde(default)]
        button: Button,
    },
    Double {
        #[serde(default)]
        button: Button,
    },
    Drag {
        to: Box<Target>,
    },
    Scroll {
        down: bool,
        steps: u16,
    },
    Keys {
        keys: String,
    },
    Type {
        text: String,
    },
    Select {
        item: String,
    },
}

/// 效果：这一步之后的树比这一步开头。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Effect {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub appeared: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
    #[serde(default)]
    pub window_changed: bool,
}

/// 等待。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Wait {
    /// 离上一步多久（毫秒）。
    #[serde(default)]
    pub after_ms: u64,
    /// 目标在上一步开头还不在、这一步开头在了。
    #[serde(default)]
    pub appears: bool,
}

/// `{名}` 那一形。
pub fn placeholder(name: &str) -> String {
    format!("{{{name}}}")
}

/// 字里的 `{名}` 换成参数的值（没给的照录时的值）。
/// 只扫原文一遍：换进去的值里再有 `{名}` 也不再换。
pub fn fill(text: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after
            .find('}')
            .and_then(|c| values.get(&after[..c]).map(|v| (c, v)))
        {
            Some((c, v)) => {
                out.push_str(v);
                rest = &after[c + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
