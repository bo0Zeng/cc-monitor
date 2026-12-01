//! 文件管理命令族（`files-*`）的线上类型：后端按它解析请求参数、生成响应，文件窗口按它发送请求参数、解析响应，两端共用同一份定义。
//!
//! 路径一律使用原始字节（[`WirePath`]）：非 UTF-8 的文件名若在任一跳被有损解码，返回时就找不到原来的名字了。

pub mod batch;
pub mod bookmarks;
pub mod transfer;

use serde::de::{Deserializer, Error as DeError, MapAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

/// `{"b16": …}` 格式的键。全仓 Rust 只在此处声明。
pub const HEX_KEY: &str = "b16";

/// 字节 → 小写十六进制（`{"b16"}` 格式 · 暂存文件的键与摘要都使用它）。
pub fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0f) as usize] as char);
    }
    out
}

/// [`to_hex`] 的逆运算：只接受小写、偶数长度；其他格式 ⇒ `None`（不做猜测：猜错一个字节就是另一个文件）。
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let nib = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        }
    };
    s.as_bytes()
        .chunks(2)
        .map(|p| Some((nib(p[0])? << 4) | nib(p[1])?))
        .collect()
}

/// 一个路径（或一段名字、一行文字）的**原始字节**。线上格式：是 UTF-8 ⇒ 字符串；不是 ⇒ `{"b16": "<小写十六进制>"}`。两种格式都可双向无损转换。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        type = "string | { b16: string }",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/")
    )
)]
pub struct WirePath(pub Vec<u8>);

impl WirePath {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// 用作集合键 · 推送的 `key` 的字符串（无损、一一对应）：是 UTF-8 ⇒ 原字符串；不是 ⇒ `\0` ＋ 小写十六进制
    ///（路径与名字中不会出现 `\0`，两种格式不会冲突）。
    pub fn key(&self) -> String {
        match std::str::from_utf8(&self.0) {
            Ok(t) => t.to_string(),
            Err(_) => format!("\0{}", to_hex(&self.0)),
        }
    }

    // 远程路径按**字节**计算上一级 · 最后一段 · 拼接子项 · 公共上级（文件窗口 · 打开窗口入口 · 批量操作的计划都调用它）：
    // 只识别 `/`（远程机器总是 POSIX；`\` 是名字中的普通字节），末尾的 `/` 全部去掉、不算一段，
    // 根与空路径的上一级是根、最后一段为空。接受任意字节序列（`.bytes()` · `str::as_bytes()` 均可），无需先包装成 `WirePath`。

    /// 上一级目录（根的上一级是根）。
    pub fn parent(path: &[u8]) -> WirePath {
        let t = trim_slashes(path);
        WirePath(match t.iter().rposition(|c| *c == b'/') {
            Some(0) | None => b"/".to_vec(),
            Some(i) => t[..i].to_vec(),
        })
    }

    /// 最后一段（根与空路径 ⇒ 空）。
    pub fn tail(path: &[u8]) -> &[u8] {
        let t = trim_slashes(path);
        match t.iter().rposition(|c| *c == b'/') {
            Some(i) => &t[i + 1..],
            None => t,
        }
    }

    /// 目录下名为 `name` 的子项：目录末尾的 `/` 不重复，根目录下为 `/名字`。名字是否合法不在这里判断（由目标机器判断）。
    pub fn child(dir: &[u8], name: &[u8]) -> WirePath {
        let mut b = trim_slashes(dir).to_vec();
        b.push(b'/');
        b.extend_from_slice(name);
        WirePath(b)
    }

    /// 两条路径按段比较得到的公共上级目录（没有 ⇒ `/`）。
    pub fn common_dir(a: &[u8], b: &[u8]) -> WirePath {
        let segs = |x: &[u8]| -> Vec<Vec<u8>> {
            x.split(|c| *c == b'/')
                .filter(|s| !s.is_empty())
                .map(<[u8]>::to_vec)
                .collect()
        };
        let (sa, sb) = (segs(a), segs(b));
        let mut out = Vec::new();
        for (x, y) in sa.iter().zip(sb.iter()) {
            if x != y {
                break;
            }
            out.push(b'/');
            out.extend_from_slice(x);
        }
        if out.is_empty() {
            out.push(b'/');
        }
        WirePath(out)
    }
}

fn trim_slashes(b: &[u8]) -> &[u8] {
    let mut end = b.len();
    while end > 0 && b[end - 1] == b'/' {
        end -= 1;
    }
    &b[..end]
}

impl From<&[u8]> for WirePath {
    fn from(b: &[u8]) -> Self {
        WirePath(b.to_vec())
    }
}

impl From<&str> for WirePath {
    fn from(s: &str) -> Self {
        WirePath(s.as_bytes().to_vec())
    }
}

impl Serialize for WirePath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match std::str::from_utf8(&self.0) {
            Ok(t) => s.serialize_str(t),
            Err(_) => {
                let mut m = s.serialize_map(Some(1))?;
                m.serialize_entry(HEX_KEY, &to_hex(&self.0))?;
                m.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for WirePath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = WirePath;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(f, "a string or {{\"b16\": \"<hex>\"}}")
            }
            fn visit_str<E: DeError>(self, s: &str) -> Result<WirePath, E> {
                Ok(WirePath(s.as_bytes().to_vec()))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<WirePath, A::Error> {
                let mut got: Option<Vec<u8>> = None;
                while let Some(k) = m.next_key::<String>()? {
                    if k != HEX_KEY || got.is_some() {
                        return Err(A::Error::custom(format!("unexpected key `{k}`")));
                    }
                    let h: String = m.next_value()?;
                    got = Some(
                        from_hex(&h)
                            .ok_or_else(|| A::Error::custom("`b16` is not lowercase hex"))?,
                    );
                }
                got.map(WirePath)
                    .ok_or_else(|| A::Error::custom("missing `b16`"))
            }
        }
        d.deserialize_any(V)
    }
}

/// 文件内容字段：在进程内是原始字节，传输时不进入 JSON（`serde(skip)`），而是紧跟在该行之后原样传输（行协议的原始消息体，
/// `resident_client::line`）。哪个字段是消息体只在这里声明（[`ReadChunkReply`] 的响应内容 · [`FilesStageChunkReq`] 的请求内容）。
pub trait Carries {
    /// 取出该字段（传输前：交给行协议作为消息体）。
    fn take_body(&mut self) -> Vec<u8>;
    /// 放回该字段（传输后：该行之后跟随的消息体）。
    fn put_body(&mut self, body: Vec<u8>);
}

/// 条目的类型。闭集，共四个值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Dir,
    File,
    Symlink,
    Other,
}

/// 链接指向的目标：目录 · 文件 · 无法解析（断链）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "lowercase")]
pub enum LinkTo {
    Dir,
    File,
    Missing,
}

// ── files-ls ─────────────────────────────────────────

/// `files-ls`：列出一个目录的直接子项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct LsReq {
    pub path: WirePath,
    /// 本次最多返回多少条（缺失 · 0 ⇒ 后端默认 1000）：排序之后截断，截断后的结果才是集合（[`LsHead::truncated`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub limit: Option<u64>,
    /// `true` ⇒ 只列出文件夹（含指向目录的链接）；截断与计数都只统计文件夹。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub dirs_only: Option<bool>,
    /// 按哪一列排序（缺失 ⇒ 名称）。目录（含指向目录的链接）总是在前；截断在排序之后进行。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sort: Option<LsSort>,
    /// 客户端已有结果的标记（上一次响应的 `held`，原样传回）：缺失 ⇒ 全量。只有查询条件相同（目录 · 排序方式 · 只列文件夹 · 上限）时才有效。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub held: Option<crate::sync::Held>,
    /// 只要排序后结果中的一个窗口；缺失 ⇒ 全量（最多 `limit` 条）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub range: Option<crate::sync::Range>,
    /// 分页游标：上一页响应的 [`LsHead::next`] 原样传回（该行的键，与 `order` 中的键相同）。提供 ⇒ 本次结果从排序后的全量结果中
    /// 该项之后开始、最多 `limit` 条；该项当前不在列表中 ⇒ `bad_args`。缺失 ⇒ 从头开始。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub after: Option<String>,
}

/// `files-ls` 的排序方式：`by` 列的默认方向（名称 A 在前 · 大小大的在前 · 时间新的在前），`reverse` 只反转该列；
/// 相同时按名称小写、再按原始字节排序。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct LsSort {
    pub by: LsSortBy,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, as = "Option<bool>"))]
    pub reverse: bool,
}

/// [`LsSort::by`] 的四列。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum LsSortBy {
    #[default]
    Name,
    Size,
    Mtime,
    /// 「类型」列：[`FileClass`]（链接单独成一类），再按扩展名。
    Type,
}

/// 按名字判断的条目类别：图标 · 「类型」列 · 按类型排序都依据它（由目标机器判断）。
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "lowercase")]
pub enum FileClass {
    Folder,
    Text,
    Code,
    Image,
    Archive,
    Pdf,
    Link,
    #[default]
    Other,
}

/// 条目可读取的各项限制（只对文件有；由目标机器按名字与大小判断，两端直接显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Gates {
    pub preview: PreviewGate,
    /// 查看页：只对两端都能解码的几种图片提供。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub view: Option<Gate>,
    pub edit: Gate,
}

/// 预览方式：作为文本读取（读取上限 · 按哪种语法高亮）· 作为图片读取（读取上限）· 不预览（附带说明）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum PreviewGate {
    Text(TextPreview),
    Image(#[cfg_attr(any(test, feature = "ts"), ts(type = "number"))] u64),
    No(String),
}

/// [`PreviewGate::Text`]：读取上限 · 已识别的代码 / 标记文本按哪种语法高亮（扩展名；无法识别 ⇒ 缺失）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct TextPreview {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub cap: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub lang: Option<String>,
}

/// 一项限制：允许读取的上限 · 不允许（附带说明）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Gate {
    Cap(#[cfg_attr(any(test, feature = "ts"), ts(type = "number"))] u64),
    No(String),
}

/// 面包屑的一段：该段的名字 · 点击后跳转的路径（[`LsHead::crumbs`]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Crumb {
    pub name: WirePath,
    pub path: WirePath,
}

/// `files-ls` 的一行。无法读取元数据的字段缺失（而不是 0）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct LsEntry {
    pub path: WirePath,
    /// 最后一段名字（由目标机器按自身的分隔符切分）。
    pub name: WirePath,
    pub kind: FileKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub size: Option<u64>,
    /// `size` 格式化后的文字（`2.1 MB`，`copy_core::size_text`）；目录 · 指向目录的链接 · 无法读取大小 ⇒ 缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub size_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub mtime_secs: Option<u64>,
    /// 由目标机器按本地时钟格式化的简短写法。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub mtime_text: Option<String>,
    /// 由目标机器按本地时钟格式化的完整写法。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub mtime_full: Option<String>,
    /// 链接指向的是否为目录（只对可解析的链接有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub link_dir: Option<bool>,
    /// 链接指向的类型（只对链接有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub link_to: Option<LinkTo>,
    /// 显示哪种图标（链接显示其指向的类型：指向目录 ⇒ 文件夹，其余按名字）。
    pub class: FileClass,
    /// 「类型」列的文字（由目标机器生成）。
    pub type_text: String,
    /// 可读取的各项限制；目录（含指向目录的链接）缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub gates: Option<Gates>,
    /// `path` 的显示形式（由目标机器按自身用户主目录写成 `~/…`，原始字节同 `path`），两端直接使用。
    pub shown: WirePath,
    /// 是否为隐藏文件（由目标机器按自身平台判断：名字以点开头 · Windows 的隐藏属性）；两端据此淡化显示、关闭显示时隐藏，不自行按名字判断。
    /// 手写的响应缺少此字段 ⇒ `false`。
    #[serde(default)]
    pub hidden: bool,
}

/// `files-ls` 的响应：带键集合格式（[`crate::sync::Patch`]）。键 ＝ 该行最后一段名字的 [`WirePath::key`]，
/// 项 ＝ [`LsEntry`]（`order` 为排序后的顺序，[`LsReq::sort`]），头 ＝ [`LsHead`]（`total` ＝ 本次结果的项数，≤ `limit`）。
pub type LsReply = crate::sync::Patch<LsHead, LsEntry>;

/// `files-ls` 响应的头部。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct LsHead {
    /// 所列目录的显示形式（由目标机器按自身用户主目录写成 `~/…`，原始字节），两端直接使用。
    pub shown: WirePath,
    /// 上一级；已到根 ⇒ `null`。
    pub up: Option<WirePath>,
    /// 从根到当前目录的每一段，根在最前（由目标机器按自身路径规则切分：Windows 的盘符段为 `C:\`）。
    pub crumbs: Vec<Crumb>,
    /// 结果之后还有更多（被 `limit` 截断）。
    pub truncated: bool,
    /// 目录中一共读到多少项（全量：含被 `limit` 截掉的、`after` 之前的；只列文件夹时只统计文件夹）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub total: u64,
    /// 有多少项无法读取（如实计数，不静默遗漏）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub unreadable: u64,
    /// 所列目录就是该机器的用户主目录（「主目录」项是否高亮依据它；无法获取主目录 ⇒ `false`；手写的响应缺少此字段 ⇒ `false`）。
    #[serde(default)]
    pub at_home: bool,
    /// 本次实际排序所用的列（由目标机器按 [`LsReq::sort`] 排序的列；缺少 `sort` ⇒ `name`）：表头箭头显示在该列上，
    /// 而不是窗口自己记录的列（点击新列后响应尚未到达时，箭头仍在原列）；手写的响应缺少此字段 ⇒ `name`。
    #[serde(default)]
    pub by: LsSortBy,
    /// 本次排序是否为降序（由目标机器按 [`LsReq::sort`] 判断；表头箭头据此显示；手写的响应缺少此字段 ⇒ `false`）。
    #[serde(default)]
    pub descending: bool,
    /// 分页：查询时提供了 `limit` 或 `after`、且结果之后还有更多 ⇒ 本次结果最后一行的键（下一页原样传回 [`LsReq::after`]）；
    /// 其他情况缺失（不写 `null`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub next: Option<String>,
    /// 与 `next` 同时出现：`total` 是否为精确值（`false` ⇒ 只是下界）。目录全部读完才排序 ⇒ 出现时总是 `true`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub exact: Option<bool>,
}

// ── files-menu ───────────────────────────────────────

/// 对选中项可执行的操作（桌面右键菜单 · 命令栏 · 手机顶栏与 ⋯ 共用同一个闭集；哪种选中提供哪些操作由核心的几张表决定）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// 进入该目录。
    Open,
    /// 编辑该文本文件。
    Edit,
    /// 打开查看页查看该图片（手机：文本预览）。
    View,
    /// 零流量复制（「复制为」对话框）。
    Copy,
    /// 下载到本机。
    Download,
    /// 计算大小 —— 一项或多项。
    Size,
    /// 解压到此处 —— 恰好一个压缩包。
    Extract,
    /// 复制到另一台机器 —— 一项或多项。
    CrossCopy,
    /// 复制到另一栏（双栏时）。
    Across,
    /// 复制到同一机器上的另一个目录（手机没有另一栏）。
    CopyTo,
    Rename,
    Chmod,
    Delete,
    /// 属性（路径 · 大小 · 修改时间 · 权限 · 所有者 · 链接指向）。
    Properties,
}

impl Action {
    /// 共十四项，按此顺序（[`DeskMenu::acts`] 每项一行）。
    pub const ALL: [Action; 14] = [
        Action::Open,
        Action::Edit,
        Action::View,
        Action::Copy,
        Action::Download,
        Action::Size,
        Action::Extract,
        Action::CrossCopy,
        Action::Across,
        Action::CopyTo,
        Action::Rename,
        Action::Chmod,
        Action::Delete,
        Action::Properties,
    ];
}

/// 菜单上的一项：对选中项的操作 ·「在计划里看」· 对当前目录的操作 · 全选。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    Act(Action),
    /// 「在计划里看」（单选的文件属于某个计划条目时才有）。
    InPlan,
    Mkdir,
    NewFile,
    Upload,
    Term,
    /// 选中当前目录的全部内容（手机没有 Ctrl+A）。
    SelectAll,
}

/// 断开发生在哪一段：目标机器（重新连接中 / 离线）· 窗口与 cc-monitor 之间（只有桌面文件窗口有；手机没有这一段）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "snake_case")]
pub enum Cut {
    Machine,
    Monitor,
}

/// 目标机器的当前状态：断开发生在哪一段（已连接 ⇒ `None`）· 该机器声明不支持的命令（`hello.unavailable`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Here {
    pub offline: Option<Cut>,
    pub unavailable: Vec<String>,
}

/// `files-menu`：选中这些项（附带目标机器的当前状态）⇒ 桌面菜单的视图数据（[`DeskMenu`]）。发往本机，本机后端按桌面菜单表响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesMenuReq {
    /// 选中项在 `files-ls` 响应中的原始行（目标机器判定好的字段原样传回；本机后端按 `pick_core::PickIn::of_ls` 解析）。
    pub picked: Vec<LsEntry>,
    pub here: Here,
    /// 单选的文件所属计划条目的标题（`plan-files` 响应中由目标机器生成，原样传回）：提供 ⇒ 删除组之前多一组「在计划里看」。
    pub plan: Option<String>,
    /// 逐项读回的权限位（`files-stat` 的 `mode`，与 `picked` 一一对应，`None` ＝ 该项未读到）：提供 ⇒ 响应附带修改权限对话框（[`DeskMenu::chmod`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub modes: Option<Vec<Option<u32>>>,
}

/// 修改权限对话框的文字：标题（单项带名字 · 多项按数量）· 下方说明行（当前值 · 各不相同 · 无法读取）· 预填值（只在各项都读到且相同时）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct ChmodAsk {
    pub title: String,
    pub line: String,
    pub prefill: Option<String>,
}

/// 右键菜单上的一项：操作 · 文字 · 不可用 ⇒ 原因（以禁用状态显示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct DeskEntry {
    pub item: Item,
    pub text: String,
    pub why: Option<String>,
}

/// 一项操作的当前状态：命令栏按钮的文字 · 不可用 ⇒ 原因（未选中 · 表中没有该操作 · 该文件不支持 · 该机器不支持 · 已断开）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct ActState {
    pub action: Action,
    pub text: String,
    pub why: Option<String>,
}

/// `files-menu` 的响应：右键菜单的各组（组之间有分隔线，危险操作组在最后）· 十四项操作每项一行（按 [`Action::ALL`] 的顺序）。
/// 命令栏 · 键盘 · 预览头部 · 编辑入口都读取 `acts`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct DeskMenu {
    pub groups: Vec<Vec<DeskEntry>>,
    pub acts: Vec<ActState>,
    /// 请求参数提供了 `modes` 且「修改权限」可用 ⇒ 该对话框的文字；否则缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub chmod: Option<ChmodAsk>,
    /// 单选且「复制」可用 ⇒ 「复制为」对话框的默认名；否则缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub copy_as: Option<String>,
}

impl DeskMenu {
    /// 每项操作一行（`acts` 按 [`Action::ALL`] 排序，每项一行）。
    pub fn act(&self, a: Action) -> Option<&ActState> {
        self.acts.iter().find(|s| s.action == a)
    }
}

// ── files-stat ───────────────────────────────────────

/// `files-stat`：一个路径的元数据（跟随链接）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct StatReq {
    pub path: WirePath,
}

/// `files-size`：计算一个目录（或文件）的大小。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct SizeReq {
    pub path: WirePath,
}

/// `files-stat` 的响应（跟随链接）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct StatReply {
    pub path: WirePath,
    /// 上一级（由目标机器按自身路径规则切分）；已到根 ⇒ `null`。
    pub up: Option<WirePath>,
    pub kind: FileKind,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub size: u64,
    /// `size` 格式化后的文字（同 [`LsEntry::size_text`]）。
    pub size_text: String,
    pub readonly: bool,
    /// unix 权限位的低 12 位；非 unix 时缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub mode: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub mtime_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub mtime_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub mtime_full: Option<String>,
    /// 属主名（查不到名字时给出 uid 数字字符串）；非 unix ⇒ `null`。
    pub owner: Option<String>,
    /// 路径本身是链接 ⇒ 链接目标原文；否则 ⇒ `null`。
    pub link_target: Option<WirePath>,
}

// ── files-home ───────────────────────────────────────

/// 只返回一个路径的响应（home）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesPathReply {
    pub path: WirePath,
}

// ── files-case ───────────────────────────────────────

/// `files-case`：该目录所在的磁盘在比较文件名时是否忽略大小写（两台机器之间传输时按此检查同名）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct CaseReq {
    pub path: WirePath,
}

/// `files-case` 的响应：`folds` 为真 ⇒ 只有大小写不同的两个名字写入后是同一个文件（无法判断时按目标机器平台的默认值）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct CaseReply {
    pub folds: bool,
}

// ── files-size ───────────────────────────────────────

/// `files-size` 的响应（不跟随链接、不进入其他文件系统）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct SizeReply {
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    /// `bytes` 格式化后的文字（同 [`LsEntry::size_text`]）。
    pub size_text: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub files: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub dirs: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub links: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub other: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub skipped_mounts: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub unreadable_dirs: u64,
    /// 该项计算结果的说明（由目标机器生成：名字 · 大小 · 多少个文件和目录 · 未计入的项数）；前端直接显示。
    pub said: String,
}

// ── files-read-text ──────────────────────────────────

/// `files-read-text`：读取一个文本文件（超过上限则整个请求拒绝、不截断）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct ReadTextReq {
    pub path: WirePath,
    /// 本次允许读取的上限（每次都必须提供，1..=8 MiB）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub max_bytes: u64,
}

/// `files-read-text` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct ReadTextReply {
    pub path: WirePath,
    pub text: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    /// 所读字节的 SHA-256（小写十六进制）：保存时作为 `expect` 传回。
    pub sha256: String,
}

// ── files-read-chunk ─────────────────────────────────

/// `files-read-chunk`：从 `offset` 起读取最多 `len` 字节（1..=256 KiB）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct ReadChunkReq {
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub offset: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub len: u64,
}

/// `files-read-chunk` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct ReadChunkReply {
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub offset: u64,
    /// 整个文件的大小。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub size: u64,
    pub eof: bool,
    /// 读回的数据块：传输时是响应行之后紧跟的原始消息体（[`Carries`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub content: Vec<u8>,
}

impl Carries for ReadChunkReply {
    fn take_body(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.content)
    }
    fn put_body(&mut self, body: Vec<u8>) {
        self.content = body;
    }
}

// ── files-grep ───────────────────────────────────────

/// `files-grep`：在一个目录（或一个文件）下按内容搜索一段字节。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct GrepReq {
    pub path: WirePath,
    /// 要搜索的字节串（1..=256 字节）。
    pub needle: WirePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ignore_ascii_case: Option<bool>,
    /// 最多返回多少条命中（缺失 · 0 ⇒ 后端默认；超过上限按上限）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub limit: Option<u64>,
}

/// 命中行前后的一行。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct GrepLine {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub line: u64,
    pub text: WirePath,
    /// 命中部分的字节区间（最多一段）。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "Array<[number, number]>"))]
    pub marks: Vec<[u64; 2]>,
}

/// 一个文件中的第一处命中。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct GrepHit {
    pub path: WirePath,
    /// 相对于搜索起点的路径。
    pub rel: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub line: u64,
    pub text: WirePath,
    /// 该文件中一共命中多少处。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub matches: u64,
    pub lines: Vec<GrepLine>,
}

/// 搜索中途停止的原因：命中数已达上限 · 读取的字节数达到上限。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "lowercase")]
pub enum GrepStopped {
    Hits,
    Bytes,
}

/// `files-grep` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct GrepReply {
    pub path: WirePath,
    pub hits: Vec<GrepHit>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub files: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub links: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub skipped_binary: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub skipped_large: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub skipped_mounts: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub unreadable: u64,
    /// 本次使用的命中上限。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub limit: u64,
    pub truncated: bool,
    /// 未搜索完就停止的原因；已搜索完（或被取消）⇒ `null`。
    pub stopped: Option<GrepStopped>,
}

// ── files-find ───────────────────────────────────────

/// 结果的排序方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "lowercase")]
pub enum FindSort {
    Relevance,
    Name,
    Location,
    Mtime,
    Size,
}

/// 搜索范围：`under` 目录之下（缺失 ⇒ 用户主目录）· 整台机器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(rename_all = "lowercase")]
pub enum FindScope {
    Under,
    Machine,
}

/// `files-find`：在常驻索引中查询。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FindReq {
    /// 窗口原样发来的搜索词。
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub under: Option<WirePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub scope: Option<FindScope>,
    /// 同一搜索框的第几次查询（新序号到达后，旧查询停止）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub seq: Option<u64>,
    /// 哪一个搜索框。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub stream: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub offset: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub sort: Option<FindSort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub desc: Option<bool>,
}

/// 一条命中。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesFindHit {
    pub path: WirePath,
    pub kind: FileKind,
    /// 显示哪种图标（索引不跟随链接 ⇒ 链接显示 [`FileClass::Link`]）。
    pub class: FileClass,
    /// 相对于搜索起点的路径（所在目录）。
    pub location: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub size: Option<u64>,
    /// `size` 格式化后的文字（同 [`LsEntry::size_text`]）；`size` 缺失 ⇒ 缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub size_text: Option<String>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub mtime_secs: Option<u64>,
    pub mtime_text: Option<String>,
    /// 命中部分的字节区间。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "Array<[number, number]>"))]
    pub marks: Vec<[u64; 2]>,
    /// 是否为隐藏文件（同 [`LsEntry::hidden`]；索引中没有属性字段 ⇒ 只按名字是否以点开头判断）。手写的响应缺少此字段 ⇒ `false`。
    #[serde(default)]
    pub hidden: bool,
}

/// `files-find` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FindReply {
    pub hits: Vec<FilesFindHit>,
    /// 本次搜索的起点（缺少 `under` ⇒ 用户主目录；都无法确定 ⇒ `null`）。
    pub start: Option<WirePath>,
    pub sort: FindSort,
    pub desc: bool,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub total_hits: u64,
    pub truncated: bool,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub scanned: u64,
    pub index_missing: bool,
    pub stale: bool,
    pub index_root: Option<WirePath>,
    /// 搜索位置在索引覆盖范围之外。
    pub out_of_index: bool,
    pub cover_root: Option<WirePath>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number | null"))]
    pub seq: Option<u64>,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub offset: u64,
    /// 状态行左侧，由目标机器生成：「起点目录 以下 · 多少个」（起点无法确定 ⇒ 只给数量）。
    pub scope_text: String,
    /// 状态行右侧，由目标机器生成：「文件清单 · 多久之前」；从未建立过 ⇒ 对应的未建立说明。
    pub fresh_text: String,
}

// ── files-index-status · files-index-rebuild ─────────

/// `files-index-status` 的响应：索引的新鲜度 · 条目数 · 常驻内存字节数 · 后端声明的重新扫描周期。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct IndexStatusReply {
    pub index_missing: bool,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub entries: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub resident_bytes: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub unreadable_dirs: u64,
    /// 无法进入的目录（前 20 个）。
    pub unreadable_paths: Vec<WirePath>,
    pub truncated: bool,
    /// 未进入的挂载点个数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub skipped_mounts: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub age_secs: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub rewalk_interval_secs: u64,
    pub stale: bool,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub browse_watches: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub browse_watch_cap: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub cold_first_build_secs: u64,
    /// 清单不完整的说明，由目标机器生成（已截断 · 未进入的挂载点）；都没有 ⇒ 空。
    pub hole_texts: Vec<String>,
    /// 「n 个目录无权限」，由目标机器生成；没有 ⇒ `null`。
    pub unreadable_text: Option<String>,
}

/// `files-index-rebuild`：完整扫描一遍、完成后返回。缺少 `path` ⇒ 用户主目录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct RebuildReq {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub path: Option<WirePath>,
}

/// `files-index-rebuild` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct RebuildReply {
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub entries: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub resident_bytes: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub unreadable_dirs: u64,
    pub unreadable_paths: Vec<WirePath>,
    pub truncated: bool,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub skipped_mounts: u64,
}

// ── files-browse ─────────────────────────────────────

/// `files-browse`：用户当前正在查看的目录（全量列表，不是增量；空 ⇒ 全部取消监听）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BrowseReq {
    pub dirs: Vec<WirePath>,
}

/// `files-browse` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct BrowseReply {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub added: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub removed: u64,
    /// 超过列表上限而未接受的目录。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub rejected: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub browse_watch_cap: u64,
    /// 实际挂上的监听器个数。
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub watching: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub watch_failed: u64,
    /// 挂载监听器失败时的原始错误信息。
    pub watch_error: Option<String>,
}

// ── 不接受请求参数的两条命令 ─────────────────────────────────

/// `files-home`：不接受请求参数（缺失 · `null` · `{}` 都接受，多出任何键都拒绝）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct HomeReq {}

/// `files-index-status`：不接受请求参数（同 [`HomeReq`]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct IndexStatusReq {}

// ── 写入类命令（写入接口 · 上传提交 · 解压）─────────────

/// 可缺的字段：未提供 ⇒ `None`；提供了就必须是对应类型（`null` 也拒绝 —— 写入接口的这些字段从不接受 `null`）。
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// 必须提供、可为 `null` 的字段（`Door::put` 的 `expect`：`null` ＝「读取时它不存在」）。缺失 ⇒ 拒绝。
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

/// 64 位小写十六进制的内容摘要（读取时返回的值，调用方当作不透明令牌原样传回）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, type = "string", export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
pub struct Sha256Hex(pub String);

/// 摘要的长度（十六进制位数；SHA-256 = 32 字节）。全仓只在此处定义：后端 `common::digest` · 文件窗口 `editor` 都引用它。
pub const SHA256_HEX_LEN: usize = 64;

impl<'de> Deserialize<'de> for Sha256Hex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        if s.len() != SHA256_HEX_LEN
            || !s
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(D::Error::custom(format!(
                "`sha256` must be {SHA256_HEX_LEN} lowercase hex digits"
            )));
        }
        Ok(Sha256Hex(s))
    }
}

/// 基于摘要的 CAS：恰好为 `{"sha256": "<64 位小写十六进制>"}`（多一个键或少一个键都拒绝）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct Sha256Expect {
    pub sha256: Sha256Hex,
}

/// `files-delete` 的 `expect`：`{"empty_dir": true}` ⇒ 只删除一个空目录；字符串 / `{"b16"}` ⇒ 磁盘内容与其逐字节相等时才删除。
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        type = "{ empty_dir: true } | string | { b16: string }",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/")
    )
)]
pub enum DeleteExpect {
    EmptyDir,
    Bytes(WirePath),
}

impl Serialize for DeleteExpect {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            DeleteExpect::EmptyDir => {
                let mut m = s.serialize_map(Some(1))?;
                m.serialize_entry("empty_dir", &true)?;
                m.end()
            }
            DeleteExpect::Bytes(b) => b.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for DeleteExpect {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = DeleteExpect;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(
                    f,
                    "{{\"empty_dir\": true}}, a string or {{\"b16\": \"<hex>\"}}"
                )
            }
            fn visit_str<E: DeError>(self, s: &str) -> Result<DeleteExpect, E> {
                Ok(DeleteExpect::Bytes(WirePath(s.as_bytes().to_vec())))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<DeleteExpect, A::Error> {
                let got = match m.next_key::<String>()?.as_deref() {
                    Some("empty_dir") if m.next_value::<bool>()? => DeleteExpect::EmptyDir,
                    Some(HEX_KEY) => {
                        let h: String = m.next_value()?;
                        DeleteExpect::Bytes(WirePath(
                            from_hex(&h)
                                .ok_or_else(|| A::Error::custom("`b16` is not lowercase hex"))?,
                        ))
                    }
                    _ => return Err(A::Error::custom(
                        "`expect` must be {\"empty_dir\": true}, a string or {\"b16\": \"<hex>\"}",
                    )),
                };
                if let Some(k) = m.next_key::<String>()? {
                    return Err(A::Error::custom(format!("unexpected key `{k}`")));
                }
                Ok(got)
            }
        }
        d.deserialize_any(V)
    }
}

/// `files-create`：在目标根目录下新建一个此前不存在的文件（未提供 `content` ⇒ 空文件）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesCreateReq {
    pub root: WirePath,
    pub rel: WirePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub content: Option<WirePath>,
    /// `true` ⇒ `rel` 只允许是一段名字（界面原位新建 / 重命名时输入的名字）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub single: Option<bool>,
}

/// 写入位置 ＋ 字节数（新建 · 上传提交）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesPathBytesReply {
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
}

/// `files-mkdir`：新建一个目录（只创建最后一段）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesMkdirReq {
    pub root: WirePath,
    pub rel: WirePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub single: Option<bool>,
}

/// `files-rename`：重命名 / 同一根目录内移动（两段路径各经过一次路径解析）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesRenameReq {
    pub root: WirePath,
    pub from: WirePath,
    pub to: WirePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub single: Option<bool>,
}

/// `files-delete`：删除一组（位于同一根目录下）；单个删除就是只含一项的一组。响应为 [`crate::files::batch::BatchReply`]。
/// 提供 `ticket` ⇒ 该机器按票据记录这一组（连接断开后照常执行完毕，带同一张票据再次查询可得到同一份结果）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesDeleteReq {
    pub root: WirePath,
    pub items: Vec<DeleteItem>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ticket: Option<String>,
}

/// 删除的一项：一个文件或一个空目录；`recursive` 显式指定时才删除整棵树；提供 `expect` ⇒ CAS（不相等 ⇒ 该项为 `stale`，一个字节都不改动）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct DeleteItem {
    pub rel: WirePath,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub recursive: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub expect: Option<DeleteExpect>,
}

/// `files-chmod`：把一组项改为同一个 unix 权限位。响应为 [`crate::files::batch::BatchReply`]（每项带 `before`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesChmodReq {
    pub root: WirePath,
    pub items: Vec<ChmodItem>,
    /// 八进制写法原样传入（`644` · `0755`，即对话框中输入的文字）；由目标机器解析（为空 · 不是八进制 · 超出 7777 ⇒ 整组 `refused`，说明由目标机器生成）。
    pub mode: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ticket: Option<String>,
}

/// 修改权限的一项。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct ChmodItem {
    pub rel: WirePath,
}

/// `files-copy`：在同一根目录内复制一组；目录整棵复制（不合并）。同名时按 `on_exists` 处理（缺失 ⇒ `ask`），`decide` 逐项给出选择。响应为 [`crate::files::batch::BatchReply`]。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesCopyReq {
    pub root: WirePath,
    pub items: Vec<CopyItem>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub on_exists: Option<crate::files::batch::OnExists>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub decide: Option<std::collections::BTreeMap<String, crate::files::batch::Decide>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub ticket: Option<String>,
    /// `true` ⇒ 每项的 `to` 只允许是一段名字、且不同于 `from`（界面「复制为」对话框中输入的就是一个名字）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub single: Option<bool>,
}

/// [`FilesCopyReq::of_pairs`] 无法构造的情形：该路径不在根目录下（它本身就是根）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotUnder {
    pub path: WirePath,
    pub root: WirePath,
}

impl FilesCopyReq {
    /// 若干对完整路径（源 → 目标）⇒ 一条 `files-copy`：根目录 ＝ 所有源与目标的公共上级（[`WirePath::parent`] · [`WirePath::common_dir`]），
    /// 各项 `from` / `to` 是根目录下的相对路径；同名时默认询问（不带 `on_exists`）。任一路径不在根目录下 ⇒ [`NotUnder`]（不发送）。
    pub fn of_pairs(pairs: &[(Vec<u8>, Vec<u8>)]) -> Result<Self, NotUnder> {
        let mut root: Option<Vec<u8>> = None;
        for (f, t) in pairs {
            for p in [f, t] {
                let up = WirePath::parent(p).0;
                root = Some(match root {
                    None => up,
                    Some(r) => WirePath::common_dir(&r, &up).0,
                });
            }
        }
        let root = root.unwrap_or_else(|| b"/".to_vec());
        let rel = |b: &[u8]| -> Result<WirePath, NotUnder> {
            let cut = if root == b"/" { 1 } else { root.len() + 1 };
            (b.starts_with(&root)
                && b.len() > cut
                && (root == b"/" || b.get(root.len()) == Some(&b'/')))
            .then(|| WirePath(b[cut..].to_vec()))
            .ok_or_else(|| NotUnder {
                path: WirePath(b.to_vec()),
                root: WirePath(root.clone()),
            })
        };
        let mut items = Vec::with_capacity(pairs.len());
        for (f, t) in pairs {
            items.push(CopyItem {
                from: rel(f)?,
                to: rel(t)?,
            });
        }
        Ok(Self {
            root: WirePath(root.clone()),
            items,
            on_exists: None,
            decide: None,
            ticket: None,
            single: None,
        })
    }
}

/// 复制的一项：把 `from` 复制为 `to`（都是根目录下的相对路径）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct CopyItem {
    pub from: WirePath,
    pub to: WirePath,
}

/// 写入了一棵树（复制 · 解压）：写入位置 ＋ 文件数 · 目录数 · 链接数 · 字节总数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesTreeReply {
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    /// `bytes` 格式化后的文字（同 [`LsEntry::size_text`]）。
    pub size_text: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub files: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub dirs: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub links: u64,
}

/// `files-extract`：解压到一个新目录（`fresh` ⇒ 名称冲突时依次往后编号）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesExtractReq {
    pub root: WirePath,
    pub rel: WirePath,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub fresh: Option<bool>,
}

/// 创建一个符号链接（只用于后端内部的 `Door::link`，不经过线上协议）（`target` 原样写入）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesLinkReq {
    pub root: WirePath,
    pub rel: WirePath,
    pub target: WirePath,
}

/// `files-write-text`：覆盖写入一个已存在的普通文件（必须提供基于摘要的 CAS）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesWriteTextReq {
    pub root: WirePath,
    pub rel: WirePath,
    pub content: WirePath,
    pub expect: Sha256Expect,
}

/// 覆盖写入成功（`files-write-text` · `files-commit-text`）：新摘要用作下一次保存时的 `expect`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesWrittenReply {
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    pub sha256: Sha256Hex,
}

/// 读-改-写中的读取部分（只用于后端内部的 `Door::peek`，不经过线上协议）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesPeekReq {
    pub root: WirePath,
    pub rel: WirePath,
}

/// `Door::peek` 的响应：`exists: false` ⇒ 确定不存在（`text` 为 `null`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesPeekReply {
    pub path: WirePath,
    pub exists: bool,
    pub text: Option<String>,
}

/// 全量替换一个文本文件（只用于后端内部的 `Door::put`，不经过线上协议）（必须提供 `expect`：`null` ＝ 读取时它不存在）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesPutReq {
    pub root: WirePath,
    pub rel: WirePath,
    pub content: WirePath,
    #[serde(deserialize_with = "nullable")]
    pub expect: Option<WirePath>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub backup: Option<bool>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub parents: Option<bool>,
}

/// `Door::put` 的响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesPutReply {
    pub path: WirePath,
    pub bytes: u64,
    pub changed: bool,
    pub created: bool,
    pub backup: Option<WirePath>,
}

/// `files-delete-session`：删除一个历史会话 —— 只接受 sid。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesDeleteSessionReq {
    pub sid: String,
}

/// `files-archive-session`：归档一个会话（按该 agent 类型声明的归档接口执行对应命令）—— 只接受 sid。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesArchiveSessionReq {
    pub sid: String,
}

/// `files-unarchive-session`：取消归档一个会话 —— 只接受 sid。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesUnarchiveSessionReq {
    pub sid: String,
}

/// `files-stage-chunk`：把保存数据的一块写入暂存区（至少 1 字节）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesStageChunkReq {
    pub key: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
    /// 该数据块：传输时是命令行之后紧跟的原始消息体（[`Carries`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub content: Vec<u8>,
}

impl Carries for FilesStageChunkReq {
    fn take_body(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.content)
    }
    fn put_body(&mut self, body: Vec<u8>) {
        self.content = body;
    }
}

/// `files-stage-chunk` 的响应：该块写入了多少字节。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesStageChunkReply {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
}

/// `files-commit-text`：按块读回、拼接、覆盖写入（语义同 `files-write-text`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesCommitTextReq {
    pub root: WirePath,
    pub rel: WirePath,
    pub key: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub chunks: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    pub expect: Sha256Expect,
}

/// `files-commit-upload`：把暂存区中已上传完成的文件移入目标位置（提供 `chunks` · `bytes` ⇒ 先按块拼接）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesCommitUploadReq {
    pub root: WirePath,
    pub rel: WirePath,
    pub key: String,
    /// 目标位置已有同名项：同批量复制（缺失 ⇒ `ask`：返回代码 `exists`，`data` 为同名清单，一个字节都不改动、数据块保留，修改选择后原样再次提交）。
    /// 只有一项 ⇒ 不接受 `skip`（不需要放入就不要提交）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub on_exists: Option<crate::files::batch::OnExists>,
    pub expect: Sha256Expect,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub chunks: Option<u64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "number"))]
    pub bytes: Option<u64>,
    /// `true` ⇒ `rel` 只允许是一段名字（界面上传单个文件：名字为本机文件的名字，或其他 App 传来的显示名）。无论是否提供，每一段都要经过该机器的命名规则检查。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub single: Option<bool>,
}

// ── 本机后端代替窗口保存大文本 · 把文件拉取到内存（files-text-part · files-text-save · files-pull · files-pull-part）──

/// 窗口与本机后端之间每段的大小（保存大文本时分段 · 拉取图片时分段返回）：一段是一帧的原始消息体，远小于行协议的消息体上限（4 MiB）。
pub const RELAY_PART: usize = 2 * 1024 * 1024;

/// 向目标机器传输完整字节内容时假定的**最低**速率（字节 / 秒），只在此处定义：等待请求的一方据此按字节数计算超时
/// （单次请求的超时 ＋ 字节数 ÷ 该速率）—— 本机后端代替窗口传输完整文件（保存大文本 · 拉取图片）· 桌面端分页读取大文件（`frame_query::read_budget`）。
/// ⚠ 暂定值，尚无测量数据。
pub const RELAY_FLOOR_BPS: u64 = 512 * 1024;

/// `files-text-part`（发往本机后端）：要保存的全文按 [`RELAY_PART`] 切分后的第 `seq` 段（从 0 开始连续编号），提交到 `ticket` 名下。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesTextPartReq {
    pub ticket: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
    /// 该段：传输时是命令行之后紧跟的原始消息体（[`Carries`]）。
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub content: Vec<u8>,
}

impl Carries for FilesTextPartReq {
    fn take_body(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.content)
    }
    fn put_body(&mut self, body: Vec<u8>) {
        self.content = body;
    }
}

/// `files-text-part` 的响应：该票据已累计接收多少字节。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesTextPartReply {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
}

/// `files-text-save`（发往本机后端）：`ticket` 名下的各段已全部提交（`parts` 段 · `bytes` 字节），保存到 `machine` 上的对应文件。
/// `expect` ＝ 窗口读入时该文件的摘要，原样传回（同 `files-write-text`）；响应同 `files-write-text`（[`FilesWrittenReply`]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesTextSaveReq {
    pub ticket: String,
    pub machine: crate::Machine,
    pub root: WirePath,
    pub rel: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub parts: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    pub expect: Sha256Expect,
}

/// `files-pull`（发往本机后端）：把 `machine` 上 `path` 对应的文件拉取到本机后端（累计超过 `cap` 即停止，返回代码 `too_large`），记录在 `ticket` 名下。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesPullReq {
    pub ticket: String,
    pub machine: crate::Machine,
    pub path: WirePath,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub cap: u64,
}

/// `files-pull` 的响应：已拉取的字节数、分几段返回（每段 [`RELAY_PART`]，经由 `files-pull-part` 获取）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesPullReply {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub bytes: u64,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub parts: u64,
}

/// `files-pull-part`（发往本机后端）：`ticket` 名下文件的第 `seq` 段；最后一段返回后即释放。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesPullPartReq {
    pub ticket: String,
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
}

/// `files-pull-part` 的响应：该段在传输时是响应行之后紧跟的原始消息体（[`Carries`]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/files/"))
)]
#[serde(deny_unknown_fields)]
pub struct FilesPullPartReply {
    #[cfg_attr(any(test, feature = "ts"), ts(type = "number"))]
    pub seq: u64,
    #[serde(skip)]
    #[cfg_attr(any(test, feature = "ts"), ts(skip))]
    pub content: Vec<u8>,
}

impl Carries for FilesPullPartReply {
    fn take_body(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.content)
    }
    fn put_body(&mut self, body: Vec<u8>) {
        self.content = body;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/common/cmd-wire/files/files_tests.rs"]
mod tests;
