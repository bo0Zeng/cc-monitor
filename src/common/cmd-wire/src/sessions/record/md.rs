//! 一段助手正文解析成的块树：后端解析一次（`md_core::parse`），桌面与手机只按它排版。
//!
//! 结构只覆盖两端实际渲染的十几种，不传完整的 Markdown 语法树；颜色不经线上传输，代码高亮只传类别（[`HlClass`] 的序号），
//! 两端按各自主题的色板上色。偏移一律按 UTF-16 码元计（JS 与 Kotlin 的字符串都是 UTF-16，可直接切分）。

use serde::{Deserialize, Serialize};

/// 一段正文的块树（代码块不带高亮）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct Doc {
    pub blocks: Vec<MdBlock>,
    /// 长正文分段：第 i 段（i ≥ 1）从 `blocks[segs[i-1]]` 起；只有一段时为空。
    pub segs: Vec<u32>,
}

/// 一段的代码高亮（拉取一段时的响应；高亮只经这一条路径，树中的代码块不带）：
/// 该段中每个代码块（顶层以及嵌在列表 · 引用 · 提示块 · 脚注中的，按先序）各一份 `hl`，
/// 平铺的三元组 `[起点差, 长, 类]…`；未标注语言或语言无法识别时为空。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct SegHl {
    pub hl: Vec<Vec<u32>>,
}

/// `prose-hl` 的请求参数：一段中每个代码块（按先序，计数方式同 [`SegHl`]）的语言与原文；响应的 `hl[n]` 对应 `codes[n]`。
/// 按内容拉取、不按记录行：两端本地已有整棵树，不在记录行中的正文（计划卡片等）也经这一条。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct ProseHlReq {
    pub codes: Vec<HlCode>,
}

/// 一个代码块：`lang` 取树上 [`MdBlock::Code`] 的对应字段（未标注时为空），`x` 是原文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
#[serde(deny_unknown_fields)]
pub struct HlCode {
    pub lang: Option<String>,
    pub x: String,
}

/// 一个块。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum MdBlock {
    /// 段落。
    P {
        k: Vec<Inl>,
    },
    /// 标题 1–6。
    H {
        level: u8,
        k: Vec<Inl>,
    },
    /// 代码块：`lang` 是规范化后的语言名（未标注时为空）；`x` 是代码原文（不带末尾换行）；
    /// `cont` 表示接续上一块（超长代码切开后的后续块）。高亮不在树上，按段另行获取（每块一份 `[起点差, 长, 类]…`，
    /// 起点差相对上一段的末尾，类别是 [`HlClass`] 的序号，没有高亮的地方不输出段）。
    Code {
        lang: Option<String>,
        x: String,
        cont: bool,
    },
    /// 块级公式：`tex` 是原文（复制 · 朗读用），`m` 是核心排好的绘制列表；排版失败时为空，两端按原文等宽排版。
    Math {
        tex: String,
        m: Option<MathBox>,
    },
    /// 列表：有 `start` 时为有序列表，从它开始编号。
    List {
        start: Option<u32>,
        tight: bool,
        items: Vec<MdItem>,
    },
    Quote {
        blocks: Vec<MdBlock>,
    },
    /// `> [!NOTE]` 等五种提示块。
    Alert {
        kind: AlertKind,
        blocks: Vec<MdBlock>,
    },
    Table {
        align: Vec<MdAlign>,
        head: Vec<Vec<Inl>>,
        rows: Vec<Vec<Vec<Inl>>>,
    },
    Rule,
    /// 脚注，统一放在末尾一块。
    Notes {
        items: Vec<MdNote>,
    },
}

/// 列表的一项：有 `task` 时为任务项（为真表示已勾选）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct MdItem {
    pub task: Option<bool>,
    pub blocks: Vec<MdBlock>,
}

/// 一条脚注：`n` 与正文中 [`InlNode::Fn`] 的 `n` 对应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct MdNote {
    pub n: u32,
    pub blocks: Vec<MdBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

/// 表格一列的对齐方式（`none` 表示未指定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum MdAlign {
    None,
    Left,
    Center,
    Right,
}

/// 行内：纯文本直接是字符串（占绝大多数，省去标签），其他类型带 `t`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum Inl {
    S(String),
    N(InlNode),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum InlNode {
    B {
        k: Vec<Inl>,
    },
    I {
        k: Vec<Inl>,
    },
    Del {
        k: Vec<Inl>,
    },
    /// 行内代码。
    C {
        x: String,
    },
    /// 行内公式：同 [`MdBlock::Math`]，按行内样式排版（更矮、上下标更紧凑）。
    M {
        tex: String,
        m: Option<MathBox>,
    },
    /// 链接：只有允许的 scheme（http · https · mailto）才生成链接。
    A {
        href: String,
        k: Vec<Inl>,
    },
    Img {
        src: String,
        alt: String,
    },
    Br,
    /// 脚注引用。
    Fn {
        n: u32,
    },
    /// 计划节点引用：正文中写的编号串（`x`，原样）指向 `ids` 中的节点；`label` 是这些节点的标题按顺序拼接的字符串（由后端按 pb 写好；
    /// 为空时由界面按 `ids` 生成，用于计划页）。只在后端识别出引用之后插入树中（`md_core::with_refs` · `md_core::parse_marked`），解析本身不产生它。
    Ref {
        x: String,
        ids: Vec<String>,
        label: String,
    },
}

/// 一条排好的公式（由核心排版，两端只按它绘制）。几何量一律是千分之一 em 的整数，乘以该处的字号（÷ 1000）即为像素；
/// 原点在左上、y 轴朝下，基线在 `y = h`；`w` 为宽度、`h` 为基线以上高度、`d` 为基线以下深度。颜色不经线上传输，沿用正文颜色。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub struct MathBox {
    pub w: i32,
    pub h: i32,
    pub d: i32,
    pub items: Vec<MathItem>,
}

/// 绘制列表中的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum MathItem {
    /// 一个字形：字体 `f` 中码位 `u` 对应的字符，基线左端在 (`x`, `y`)，字号乘以 `s` ‰（上下标更小）。
    /// `f` 是 KaTeX 字体文件名主干（`Main-Regular`；两端各自带同一份 `src/shared/fonts/katex/KaTeX_<f>.ttf`，支持哪几个字族只在 md-core 中列出）；
    /// 缺省表示 KaTeX 中没有的字符（汉字 · 表情），使用系统字体。
    G {
        f: Option<String>,
        u: u32,
        x: i32,
        y: i32,
        s: i32,
    },
    /// 一条横线（分数线 · 上划线 · 下划线）：左端 (`x`, `y`)，`y` 是线的中线，粗细 `th`；`dash` 表示虚线。
    L {
        x: i32,
        y: i32,
        w: i32,
        th: i32,
        dash: bool,
    },
    /// 实心矩形：左上 (`x`, `y`)。
    R { x: i32, y: i32, w: i32, h: i32 },
    /// 一条路径（可伸缩的根号 · 括号 · 箭头）：命令中的坐标相对于 (`x`, `y`)；`fill` 表示填充，否则描边。
    P {
        x: i32,
        y: i32,
        fill: bool,
        d: Vec<MathPath>,
    },
}

/// 路径命令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/sessions/")))]
pub enum MathPath {
    M {
        x: i32,
        y: i32,
    },
    L {
        x: i32,
        y: i32,
    },
    C {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        x: i32,
        y: i32,
    },
    Q {
        x1: i32,
        y1: i32,
        x: i32,
        y: i32,
    },
    Z,
}

/// 代码高亮的类别：高亮三元组中第三项是这里的序号（`as u32`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum HlClass {
    Keyword = 0,
    String = 1,
    Comment = 2,
    Number = 3,
    Function = 4,
    Type = 5,
    Constant = 6,
    Variable = 7,
    Attribute = 8,
    Tag = 9,
    Inserted = 10,
    Deleted = 11,
    Meta = 12,
}
