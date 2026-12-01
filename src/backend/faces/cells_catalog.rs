//! **格目录**：核心出的每件成品有哪些格、各是值还是写好的字（金样 `tests/__fixtures__/cells-catalog.golden.json`；没有帧命令出它）。
//!
//! 出口据它写自己的声明（要哪几格），不读核心代码就知道「有没有那一格」（`src/doc/ARCHITECTURE.md` §「核心与适配层」）。
//!
//! # 格从哪来：从成品的 Rust 类型序列化出来，不手写第二份
//!
//! 每件成品登记一组**样本**（[`Product::specimens`]）：用成品自己的 Rust 类型造的值，每个可缺的格都填上、每个列表都不空、
//! 每种变体各一个。目录 ＝ 把样本经 serde 交给本文件的走查序列化器（[`NodeSer`]）走一遍得到的格路径 ——
//! 与线上 `serde_json` 写出来的是同一套 `Serialize` 实现，所以目录里不会有线上没有的格。
//! 反方向（线上有、目录漏了）由判据钉：样本里出现 `None` / 空列表 ⇒ 红；各份跨语言金样（真代码写出来的成品）里见到的每一格都得在目录里。
//!
//! # 一格是什么
//!
//! - `kind`：`value`（机器要的值）· `text`（核心写好的字，类型是 [`Words`](crate::common::cells::Words)）· `tone`（语气，[`Tone`](crate::common::cells::Tone)）。
//!   由这一格的 Rust 类型说，不按格名猜（`blocks[].text` 是原文、`tokens.text` 是写好的字）。
//! - `type`：`string` · `number` · `bool` · `enum`（闭集的一个词：Rust 枚举的单元变体）· `object`（原样透传的一团 · 登记成一团的结构体 [`WHOLE`]，不再往里分格）。
//! - 路径写法（声明里点格用同一种写法）：`a.b` 嵌套 · `a[]` 列表的每一项 · `a.*` 以 id 为键的表的每一项 ·
//!   `a[type=x]` 按判别格挑的那一种（只在成品登记了判别格时出现，见 [`Product::tags`]）。

use crate::common::cells::{TONE_TYPE, WORDS_TYPE};
use serde::ser::{self, Serialize};
use std::collections::BTreeMap;

// 走查树 · 样本 · 成品行的形状住登记形状那一份（`Feature` 的 `products` 要它，wire 够不着本包）。
pub use crate::wire::spec::{Fault, Mark, Node, Product, Specimen};

/// 把一个值走成 [`Node`]，并照线上那样写一遍。
pub fn node_of<T: Serialize + ?Sized>(v: &T) -> Specimen {
    let wire = serde_json::to_value(v).map_err(|e| Fault(e.to_string()))?;
    Ok((v.serialize(NodeSer)?, wire))
}

fn leaf(ty: &'static str) -> Node {
    Node::Leaf {
        ty,
        mark: Mark::Plain,
        s: None,
    }
}

/// 走查序列化器：每种 serde 数据形变成 [`Node`] 的一种。
pub(crate) struct NodeSer;

/// 按一团记的结构体（类型名）：整块是一格 `object`，不往里分格。助手正文的块树（`cmd_wire::sessions::record::md::Doc`）是递归的一棵，
/// 两端整块交给排版器，形状由它自己的跨语言金样（`md-core.golden.json`）钉。
const WHOLE: &[&str] = &["Doc"];

pub(crate) struct SeqSer(Vec<Node>);
pub(crate) struct MapSer {
    /// 按一团记（[`WHOLE`]）：底下的格不走。
    whole: bool,
    data: bool,
    entries: Vec<(String, Node)>,
    key: Option<String>,
}
/// 外部标注的变体（`{"变体": …}`）。
pub(crate) struct VariantSer<S> {
    variant: &'static str,
    inner: S,
}

impl ser::Serializer for NodeSer {
    type Ok = Node;
    type Error = Fault;
    type SerializeSeq = SeqSer;
    type SerializeTuple = SeqSer;
    type SerializeTupleStruct = SeqSer;
    type SerializeTupleVariant = VariantSer<SeqSer>;
    type SerializeMap = MapSer;
    type SerializeStruct = MapSer;
    type SerializeStructVariant = VariantSer<MapSer>;

    fn serialize_bool(self, _: bool) -> Result<Node, Fault> {
        Ok(leaf("bool"))
    }
    fn serialize_i8(self, _: i8) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_i16(self, _: i16) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_i32(self, _: i32) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_i64(self, _: i64) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_u8(self, _: u8) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_u16(self, _: u16) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_u32(self, _: u32) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_u64(self, _: u64) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_f32(self, _: f32) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_f64(self, _: f64) -> Result<Node, Fault> {
        Ok(leaf("number"))
    }
    fn serialize_char(self, c: char) -> Result<Node, Fault> {
        self.serialize_str(&c.to_string())
    }
    fn serialize_str(self, v: &str) -> Result<Node, Fault> {
        Ok(Node::Leaf {
            ty: "string",
            mark: Mark::Plain,
            s: Some(v.to_string()),
        })
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<Node, Fault> {
        Ok(Node::Seq(vec![leaf("number")]))
    }
    fn serialize_none(self) -> Result<Node, Fault> {
        Ok(Node::Absent)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Result<Node, Fault> {
        v.serialize(NodeSer)
    }
    fn serialize_unit(self) -> Result<Node, Fault> {
        Ok(Node::Absent)
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Node, Fault> {
        Ok(Node::Absent)
    }
    fn serialize_unit_variant(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Node, Fault> {
        Ok(Node::Leaf {
            ty: "enum",
            mark: if name == TONE_TYPE {
                Mark::Tone
            } else {
                Mark::Code
            },
            s: Some(variant.to_string()),
        })
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        v: &T,
    ) -> Result<Node, Fault> {
        let n = v.serialize(NodeSer)?;
        Ok(match n {
            Node::Leaf { ty, s, .. } if name == WORDS_TYPE => Node::Leaf {
                ty,
                mark: Mark::Words,
                s,
            },
            other => other,
        })
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        v: &T,
    ) -> Result<Node, Fault> {
        Ok(Node::Map {
            data: false,
            entries: vec![(variant.to_string(), v.serialize(NodeSer)?)],
        })
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSer, Fault> {
        Ok(SeqSer(Vec::with_capacity(len.unwrap_or(0))))
    }
    fn serialize_tuple(self, len: usize) -> Result<SeqSer, Fault> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _: &'static str, len: usize) -> Result<SeqSer, Fault> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<VariantSer<SeqSer>, Fault> {
        Ok(VariantSer {
            variant,
            inner: SeqSer(Vec::with_capacity(len)),
        })
    }
    /// 长度给了 ⇒ 是一张按 id 的表（`BTreeMap` / 透传的 JSON 对象）；没给 ⇒ 拍平的结构体（serde 的 `flatten` 走这里）或自写的形。
    fn serialize_map(self, len: Option<usize>) -> Result<MapSer, Fault> {
        Ok(MapSer {
            whole: false,
            data: len.is_some(),
            entries: Vec::new(),
            key: None,
        })
    }
    fn serialize_struct(self, name: &'static str, _: usize) -> Result<MapSer, Fault> {
        Ok(MapSer {
            whole: WHOLE.contains(&name),
            data: false,
            entries: Vec::new(),
            key: None,
        })
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<VariantSer<MapSer>, Fault> {
        Ok(VariantSer {
            variant,
            inner: MapSer {
                whole: false,
                data: false,
                entries: Vec::new(),
                key: None,
            },
        })
    }
}

impl ser::SerializeSeq for SeqSer {
    type Ok = Node;
    type Error = Fault;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Fault> {
        self.0.push(v.serialize(NodeSer)?);
        Ok(())
    }
    fn end(self) -> Result<Node, Fault> {
        Ok(Node::Seq(self.0))
    }
}
impl ser::SerializeTuple for SeqSer {
    type Ok = Node;
    type Error = Fault;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Fault> {
        ser::SerializeSeq::serialize_element(self, v)
    }
    fn end(self) -> Result<Node, Fault> {
        ser::SerializeSeq::end(self)
    }
}
impl ser::SerializeTupleStruct for SeqSer {
    type Ok = Node;
    type Error = Fault;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Fault> {
        ser::SerializeSeq::serialize_element(self, v)
    }
    fn end(self) -> Result<Node, Fault> {
        ser::SerializeSeq::end(self)
    }
}
impl ser::SerializeTupleVariant for VariantSer<SeqSer> {
    type Ok = Node;
    type Error = Fault;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Fault> {
        ser::SerializeSeq::serialize_element(&mut self.inner, v)
    }
    fn end(self) -> Result<Node, Fault> {
        Ok(Node::Map {
            data: false,
            entries: vec![(self.variant.to_string(), Node::Seq(self.inner.0))],
        })
    }
}
impl ser::SerializeMap for MapSer {
    type Ok = Node;
    type Error = Fault;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, k: &T) -> Result<(), Fault> {
        match k.serialize(NodeSer)? {
            Node::Leaf { s: Some(s), .. } => {
                self.key = Some(s);
                Ok(())
            }
            _ => Err(Fault("map key is not a string".into())),
        }
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Fault> {
        let k = self
            .key
            .take()
            .ok_or_else(|| Fault("value without key".into()))?;
        self.entries.push((k, v.serialize(NodeSer)?));
        Ok(())
    }
    fn end(self) -> Result<Node, Fault> {
        Ok(Node::Map {
            data: self.data,
            entries: self.entries,
        })
    }
}
impl ser::SerializeStruct for MapSer {
    type Ok = Node;
    type Error = Fault;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        v: &T,
    ) -> Result<(), Fault> {
        if !self.whole {
            self.entries.push((key.to_string(), v.serialize(NodeSer)?));
        }
        Ok(())
    }
    /// `skip_serializing_if` 跳过的格：样本里它是缺的（判据要它为空 —— 跳过的格在目录里就漏了）。
    fn skip_field(&mut self, key: &'static str) -> Result<(), Fault> {
        if !self.whole {
            self.entries.push((key.to_string(), Node::Absent));
        }
        Ok(())
    }
    fn end(self) -> Result<Node, Fault> {
        if self.whole {
            return Ok(leaf("object"));
        }
        ser::SerializeMap::end(self)
    }
}
impl ser::SerializeStructVariant for VariantSer<MapSer> {
    type Ok = Node;
    type Error = Fault;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        v: &T,
    ) -> Result<(), Fault> {
        ser::SerializeStruct::serialize_field(&mut self.inner, key, v)
    }
    fn skip_field(&mut self, key: &'static str) -> Result<(), Fault> {
        ser::SerializeStruct::skip_field(&mut self.inner, key)
    }
    fn end(self) -> Result<Node, Fault> {
        Ok(Node::Map {
            data: false,
            entries: vec![(
                self.variant.to_string(),
                ser::SerializeMap::end(self.inner)?,
            )],
        })
    }
}

/// 目录里的一格。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Cell {
    pub path: String,
    pub kind: &'static str,
    #[serde(rename = "type")]
    pub ty: &'static str,
}

pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}.{b}")
    }
}

/// 判别格挑出的那一种：列表项 `a[]` ⇒ `a[k=v]`；别处 ⇒ 在后面接 `{k=v}`（根上就是 `{k=v}`）。
pub fn picked(path: &str, k: &str, v: &str) -> String {
    match path.strip_suffix("[]") {
        Some(base) => format!("{base}[{k}={v}]"),
        None => format!("{path}{{{k}={v}}}"),
    }
}

/// 一条路径里的每一处挑法：（挑法前那一截 · 是不是列表 · 键 · 值 · 挑法后那一截）。
pub fn picks(path: &str) -> Vec<(String, bool, String, String, String)> {
    let mut out = Vec::new();
    for (i, open) in path.char_indices() {
        let close = match open {
            '[' => ']',
            '{' => '}',
            _ => continue,
        };
        let Some(len) = path[i + 1..].find(close) else {
            continue;
        };
        let inner = &path[i + 1..i + 1 + len];
        if let Some((k, v)) = inner.split_once('=') {
            out.push((
                path[..i].to_string(),
                open == '[',
                k.to_string(),
                v.to_string(),
                path[i + 2 + len..].to_string(),
            ));
        }
    }
    out
}

/// 去掉一处挑法后的路径（列表的挑法退回 `[]`）。
pub fn unpicked(prefix: &str, list: bool, rest: &str) -> String {
    if list {
        format!("{prefix}[]{rest}")
    } else if prefix.is_empty() {
        rest.trim_start_matches('.').to_string()
    } else {
        format!("{prefix}{rest}")
    }
}

/// 每一种都有的格提到挑法外面：`{t=said}.agent` … `{t=title}.agent` 五种全有 ⇒ 写一格 `agent`。
/// 只在这一处挑法的每一种（目录里见过的全部值）都有这一格、且格的类别与类型都一样时才提。
fn hoist(mut cells: BTreeMap<String, Cell>) -> BTreeMap<String, Cell> {
    loop {
        type Group = BTreeMap<(String, bool, String, String), Vec<(String, String)>>;
        let mut all: BTreeMap<(String, bool, String), std::collections::BTreeSet<String>> =
            BTreeMap::new();
        let mut groups: Group = BTreeMap::new();
        for path in cells.keys() {
            for (pre, list, k, v, rest) in picks(path) {
                all.entry((pre.clone(), list, k.clone()))
                    .or_default()
                    .insert(v.clone());
                groups
                    .entry((pre, list, k, rest))
                    .or_default()
                    .push((v, path.clone()));
            }
        }
        let hit = groups.into_iter().find(|((pre, list, k, _), members)| {
            let vs: std::collections::BTreeSet<&String> = members.iter().map(|(v, _)| v).collect();
            let want = &all[&(pre.clone(), *list, k.clone())];
            vs.len() == want.len()
                && want.len() > 1
                && members.windows(2).all(|w| {
                    cells[&w[0].1].kind == cells[&w[1].1].kind
                        && cells[&w[0].1].ty == cells[&w[1].1].ty
                })
        });
        let Some(((pre, list, _, rest), members)) = hit else {
            return cells;
        };
        let mut cell = cells[&members[0].1].clone();
        for (_, p) in &members {
            cells.remove(p);
        }
        cell.path = unpicked(&pre, list, &rest);
        cells.insert(cell.path.clone(), cell);
    }
}

/// 一条路径的最后一段（列表的挑法一律写成 `[]`）：判别格按「它在谁底下」认。
pub(crate) fn last_seg(path: &str) -> String {
    let seg = path.rsplit('.').next().unwrap_or("");
    match seg.find('[') {
        Some(i) => format!("{}[]", &seg[..i]),
        None => seg.to_string(),
    }
}

/// 这一格是不是判别格：成品登记了（它所在的那一层 · 键）。
pub fn is_tag(tags: &[(&str, &str)], at: &str, key: &str) -> bool {
    let seg = last_seg(at);
    tags.iter().any(|(p, k)| *p == seg && *k == key)
}

/// 一棵 [`Node`] 走成格。样本写得不全（`None` · 空列表）⇒ 记进 `holes`（判据要它为空）。
pub(crate) fn walk(
    n: &Node,
    path: &str,
    tags: &[(&str, &str)],
    out: &mut BTreeMap<String, Cell>,
    holes: &mut Vec<String>,
) {
    match n {
        Node::Absent => holes.push(format!("{path}: absent")),
        Node::Leaf { ty, mark, .. } => {
            let kind = match mark {
                Mark::Words => "text",
                Mark::Tone => "tone",
                Mark::Plain | Mark::Code => "value",
            };
            put(out, holes, path, kind, ty);
        }
        Node::Seq(items) => {
            if items.is_empty() {
                holes.push(format!("{path}: empty list"));
            }
            let at = format!("{path}[]");
            for it in items {
                walk(it, &at, tags, out, holes);
            }
        }
        Node::Map {
            data: true,
            entries,
        } => {
            if entries.is_empty() {
                put(out, holes, path, "value", "object");
            }
            let at = join(path, "*");
            for (_, v) in entries {
                walk(v, &at, tags, out, holes);
            }
        }
        Node::Map {
            data: false,
            entries,
        } => {
            let disc = entries.iter().find_map(|(k, v)| match v {
                Node::Leaf { s: Some(s), .. } if is_tag(tags, path, k) => {
                    Some((k.as_str(), s.as_str()))
                }
                _ => None,
            });
            let base = disc.map_or_else(|| path.to_string(), |(k, v)| picked(path, k, v));
            for (k, v) in entries {
                if disc.is_some_and(|(dk, _)| dk == k) {
                    put(out, holes, &join(path, k), "value", "enum");
                } else {
                    walk(v, &join(&base, k), tags, out, holes);
                }
            }
        }
    }
}

fn put(
    out: &mut BTreeMap<String, Cell>,
    holes: &mut Vec<String>,
    path: &str,
    kind: &'static str,
    ty: &'static str,
) {
    let cell = Cell {
        path: path.to_string(),
        kind,
        ty,
    };
    match out.get(path) {
        Some(had) if *had != cell => holes.push(format!("{path}: {had:?} vs {cell:?}")),
        Some(_) => {}
        None => {
            out.insert(path.to_string(), cell);
        }
    }
}

/// 一件成品的格（按路径排）＋ 样本里的洞。
pub fn cells_of(p: &Product) -> (Vec<Cell>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut holes = Vec::new();
    for s in (p.specimens)() {
        match s {
            Ok((n, _)) => walk(&n, "", p.tags, &mut out, &mut holes),
            Err(e) => holes.push(format!("specimen: {e}")),
        }
    }
    // 两格互斥的（`needs.ask` 与 `needs.manualText` 这一类：一份里只许有一格）各由一份样本填：
    // 一格缺在这一份、别的样本里有它 ⇒ 那一格目录里没漏，不算洞。
    let filled = |at: &str| {
        out.keys().any(|k| {
            k.strip_prefix(at)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
        })
    };
    holes.retain(|h| h.strip_suffix(": absent").is_none_or(|at| !filled(at)));
    (hoist(out).into_values().collect(), holes)
}

/// 超预算截了一处列表之后怎么接着要：写进回包根上 `cut` 那一格的 `resume`（一个词，不是句子）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resume {
    /// 命令收 `limit` · `after`：照 `kept` 给 `limit`，再把回包里那张列表的 `next` 原样交给 `after` 往下翻。
    Limit,
    /// 命令不翻页：用显式的声明（`view.cells` / `view.omit`）挑窄一点再问。
    View,
}

impl Resume {
    pub fn word(self) -> &'static str {
        match self {
            Resume::Limit => "limit",
            Resume::View => "view",
        }
    }
}

/// 一件成品给 agent 的那一份挑法：去哪几格（路径写法同声明），超预算时按先后截哪几处列表、各怎么续。
/// 写成「去哪几格」而不是「留哪几格」：核心以后加的格（`next` · `total` · `exact` · `pages` 这一类）默认留着。
pub struct AgentPick {
    pub product: &'static str,
    pub omit: &'static [&'static str],
    pub cut: &'static [(&'static str, Resume)],
}

/// **agent 挑法**（具名预设 `view: "agent"`，`project.rs` 照它投）：格目录里每件成品一行（判据钉：不多不少、每条路径都在目录里、每格语气都去掉）。
/// 去的是只给界面的格：按钮能不能点 · 灯 · 语气与排好的行 · 悬停说明 · 排序 · 同一事实的重复写法（时刻留写好的字）· 表单与说明 · 增量同步记号；
/// 留后续调用要用的 id · 版本格 · 状态值（`life`）· 一句状态字（`line`）· 时刻字 · 数量与翻页格 · 失败的码与原话。
pub const AGENT: &[AgentPick] = &[
    AgentPick {
        product: "record",
        omit: &[
            "at",
            "atMs",
            "draw",
            "{t=said}.blocks[type=tool_result].content",
            "{t=said}.who.parts[].fold",
            "{t=said}.who.speaker{kind=bashOutput}.stdoutFold",
            "{t=said}.who.speaker{kind=bashOutput}.stderrFold",
            "{t=said}.results.*.patch.showAllText",
            "{t=said}.results.*.patch.shown",
            "{t=reply}.blocks[type=thinking].preview",
            "{t=reply}.steps.*.body.diff.showAllText",
            "{t=reply}.steps.*.body.diff.shown",
            "{t=unread}.tone",
        ],
        cut: &[],
    },
    AgentPick {
        product: "facts",
        omit: &[
            "children[].face.can",
            "children[].face.dot",
            "children[].face.tone",
            "children[].face.tip",
            "children[].face.order",
            "children[].face.name",
            "startedBy.face.can",
            "startedBy.face.dot",
            "startedBy.face.tone",
            "startedBy.face.tip",
            "startedBy.face.order",
            "startedBy.face.name",
            "background.tone",
            "usage.contextTone",
            "autoAnswerChoices",
            "cwdShown",
            "lastSay.atMs",
            "pending[].atMs",
        ],
        cut: &[
            ("children[]", Resume::Limit),
            ("notices[]", Resume::Limit),
            ("touchedFiles[]", Resume::Limit),
            ("pending[]", Resume::View),
        ],
    },
    AgentPick {
        product: "needs_row",
        omit: &[
            "needs.tone",
            "needs.rank",
            "needs.ask.choices[].look",
            "needs.ask.choices[].row",
        ],
        cut: &[],
    },
    AgentPick {
        product: "index_row",
        omit: &[],
        cut: &[],
    },
    AgentPick {
        product: "read_row",
        omit: &[],
        cut: &[],
    },
    AgentPick {
        product: "session_added",
        omit: &[
            "face.can",
            "face.dot",
            "face.tone",
            "face.tip",
            "face.order",
        ],
        cut: &[],
    },
    AgentPick {
        product: "session_status",
        omit: &[
            "face.can",
            "face.dot",
            "face.tone",
            "face.tip",
            "face.order",
            "face.needs.tone",
            "face.needs.rank",
            "face.needs.ask.choices[].look",
            "face.needs.ask.choices[].row",
        ],
        cut: &[],
    },
    AgentPick {
        product: "session_left",
        omit: &[
            "face.can",
            "face.dot",
            "face.tone",
            "face.tip",
            "face.order",
        ],
        cut: &[],
    },
    AgentPick {
        product: "history_list",
        omit: &[
            "up.*.face.can",
            "up.*.face.dot",
            "up.*.face.tone",
            "up.*.face.tip",
            "up.*.face.order",
            "up.*.face.name",
            "up.*.can",
            "up.*.deleteAsk",
            "up.*.archive.label",
            "up.*.archive.failed",
            "up.*.sectionText",
            "up.*.spanText",
            "up.*.reveal",
            "up.*.at",
            "up.*.agentTag",
            "head.info.groups",
            "held",
            "same",
            "whole",
            "order",
        ],
        // `up` 是以 id 为键的表、先后在 `order` 里：出口截续不上，靠命令自己的 `range: {from, limit}` 翻页。
        cut: &[],
    },
    AgentPick {
        product: "groups_read",
        omit: &[
            "groups[].can",
            "groups[].counts[].dot",
            "groups[].members[].face.can",
            "groups[].members[].face.dot",
            "groups[].members[].face.tone",
            "groups[].members[].face.tip",
            "groups[].members[].face.order",
            "pinned[].face.can",
            "pinned[].face.dot",
            "pinned[].face.tone",
            "pinned[].face.tip",
            "pinned[].face.order",
            "bar[].face.can",
            "bar[].face.dot",
            "bar[].face.tone",
            "bar[].face.tip",
            "bar[].face.order",
        ],
        // 组员住在每一组里：照先后截会把前面的组截空、后面的原样，不登。
        cut: &[("pinned[]", Resume::View)],
    },
    AgentPick {
        product: "quota_read",
        omit: &[
            "accounts[].rows",
            "accounts[].windows",
            "accounts[].usage",
            "accounts[].slots[].tone",
            "accounts[].slots[].perPctText",
            "accounts[].warm.at",
            "unseen[].rows",
            "unseen[].usage.tone",
            "unseen[].warm.at",
            "verdict.tone",
        ],
        cut: &[],
    },
    AgentPick {
        product: "rotation_view",
        omit: &[
            "can",
            "foot",
            "strategy.remove",
            "strategy.description",
            "hints[].tone",
            "hints[].acts",
            "board.all[].help",
            "board.all[].min",
            "board.all[].max",
            "board.all[].lead",
            "board.all[].under",
            "board.all[].segs[].tip",
            "board.rows[].hover",
            "board.rows[].marks",
            "board.rows[].cells[].help",
            "board.rows[].cells[].min",
            "board.rows[].cells[].max",
            "board.rows[].cells[].lead",
            "board.rows[].cells[].under",
            "board.rows[].cells[].segs[].tip",
            "lineup[].movable",
            "join.choices",
            "accounts[].plate.color",
            "pool[].plate.color",
            "timeline.ticks",
            "log[].saw",
        ],
        // 换号记录先旧后新：截末尾会把最近的截掉，不登；要少几条用命令自己的 `limit`（回包带 `logPage`）。
        cut: &[],
    },
    AgentPick {
        product: "files_ls",
        omit: &[
            "held",
            "same",
            "whole",
            "order",
            "up.*.mtime_full",
            "up.*.class",
            "up.*.gates",
        ],
        // `up` 是以 id 为键的表：靠命令自己的 `limit` · `after`（`head.info.next`）翻页。
        cut: &[],
    },
    AgentPick {
        product: "terminals_list",
        omit: &["terminals[].can"],
        cut: &[("terminals[]", Resume::View)],
    },
    AgentPick {
        product: "ext_list",
        omit: &["legend", "knownTitle", "rows[].kindSaid", "rows[].about"],
        cut: &[("rows[]", Resume::View)],
    },
    AgentPick {
        product: "data_report",
        omit: &[
            "rank",
            "todo[].tone",
            "todo[].tag",
            "todo[].diff",
            "todo[].go",
            "changedFiles[].acts",
            "changedFiles[].undo",
            "own[].label",
        ],
        cut: &[
            ("todo[]", Resume::View),
            ("changedFiles[]", Resume::View),
            ("own[]", Resume::View),
        ],
    },
];

/// 照线上形写的样本：一份 JSON 经那件成品自己的 `Deserialize` 解成它的 Rust 类型，再交走查（[`node_of`]）。
/// 回包类型住在别的包里、各格私有、没有现成造法的那几件成品用它；样本本身住各功能自己的帧面文件（这里不认功能）。
/// 解不成（类型多了一格必填的、改了名）⇒ 那一份样本报洞，格目录判据红；解得成、写回来却与原样不同
/// （键名写错被 `#[serde(default)]` 吞了、多写了类型不收的格）⇒ 同样报洞。
pub fn from_wire<T: serde::Serialize + serde::de::DeserializeOwned>(
    v: serde_json::Value,
) -> Specimen {
    let t: T = serde_json::from_value(v.clone()).map_err(|e| Fault(e.to_string()))?;
    let (node, wire) = node_of(&t)?;
    if wire != v {
        return Err(Fault(format!(
            "specimen does not round-trip: given {v}, written back {wire}"
        )));
    }
    Ok((node, wire))
}

// 整份目录 · 冻结格：主 crate 的格目录判据与 `build_id_guard`（冻结格指纹）读；成品的全集在登记处，判据挂在主 crate（`cross/faces.rs`）。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../tests/backend/faces/cells_catalog_support.rs"]
pub mod test_support;
