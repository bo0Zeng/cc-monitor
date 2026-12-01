//! 抽字与回填：一段（[`Unit`]）⇒ 送去翻的几条字（[`extract`]）；译回来的几条字 ⇒ 回填好的成品（[`fill`]）。
//!
//! - 抽法：一段里每个装字的地方（段落 · 标题 · 表格的每一格；列表项 · 引用 · 提示块 · 脚注里的段落照样往里找）各一条。
//!   行内照原样留形：粗 · 斜 · 删 · 链接写成成对的占位 `⟦n⟧…⟦/n⟧`（里头的字照译），行内代码 · 公式 · 图 · 换行 · 脚注号 ·
//!   计划引用 · 像路径的词写成单个占位 `⟦n⟧`；代码块 · 块级公式 · 分隔线不抽，树上原地不动 ⇒ 译出来的树里代码块与原文逐字节相同，
//!   靠结构保证、不靠模型听话。原文字里本身的 `⟦` · `⟧` 各写成一个单个占位（换回的就是那一个字）：送出去的字里不剩裸括号。
//! - 回填：照占位把每一条拼回行内树；一条里占位少 · 多 · 重 · 成对的不配对 ⇒ 整段没译成（「译文对不上原文」）。

use super::unit::{Unit, UnitBody};
use cmd_wire::sessions::record::md::{Inl, InlNode, MdBlock};
use cmd_wire::translate::Alt;
use copy_core::copy_text;
use copy_core::said::Said;

const OPEN: char = '⟦';
const CLOSE: char = '⟧';

/// 一个占位换回的东西。
#[derive(Debug, Clone, PartialEq, Eq)]
enum Hole {
    /// 原样换回的一个行内节点（代码 · 公式 · 图 · 换行 · 脚注号 · 引用 · 路径那一截字）。
    Atom(Inl),
    /// 成对的：里头的字换成译文，外壳照原样。
    Pair(Shell),
}

/// 成对占位的外壳。
#[derive(Debug, Clone, PartialEq, Eq)]
enum Shell {
    B,
    I,
    Del,
    A { href: String },
}

/// 一段抽好的样子：那一段原样 · 送去翻的几条字 · 每条里有哪几个占位（编号全段唯一）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    pub unit: Unit,
    pub items: Vec<String>,
    holes: Vec<Hole>,
    /// 第 i 条里用到的占位编号（照出现先后）。
    owned: Vec<Vec<usize>>,
}

impl Extracted {
    /// 抽出来那几条字的 UTF-8 字节数（攒批的上限照它数）。
    pub fn bytes(&self) -> usize {
        self.items.iter().map(String::len).sum()
    }
}

/// 抽字。
pub fn extract(unit: &Unit) -> Extracted {
    let mut w = Writer::default();
    let UnitBody::Prose(blocks) = &unit.body;
    for b in blocks {
        w.block(b);
    }
    Extracted {
        unit: unit.clone(),
        items: w.items,
        holes: w.holes,
        owned: w.owned,
    }
}

/// 回填：`texts` 与 `x.items` 一条对一条。对不上 ⇒ 「译文对不上原文」。
pub fn fill(x: &Extracted, texts: &[String]) -> Result<Alt, Said> {
    if texts.len() != x.items.len() {
        return Err(mismatch());
    }
    let UnitBody::Prose(blocks) = &x.unit.body;
    let mut parsed = Vec::with_capacity(texts.len());
    for (i, t) in texts.iter().enumerate() {
        parsed.push(parse(t, &x.holes, &x.owned[i])?);
    }
    let mut r = Reader {
        parsed: parsed.into_iter(),
    };
    let blocks = blocks.iter().map(|b| r.block(b)).collect();
    Ok(Alt::Prose { blocks })
}

fn mismatch() -> Said {
    Said::new("mismatch", copy_text("beTranslate.fill.mismatch", &[]))
}

// ───────────────────────── 抽 ─────────────────────────

#[derive(Default)]
struct Writer {
    items: Vec<String>,
    holes: Vec<Hole>,
    owned: Vec<Vec<usize>>,
}

impl Writer {
    fn block(&mut self, b: &MdBlock) {
        match b {
            MdBlock::P { k } | MdBlock::H { k, .. } => self.inline_item(k),
            MdBlock::List { items, .. } => {
                for it in items {
                    for b in &it.blocks {
                        self.block(b);
                    }
                }
            }
            MdBlock::Quote { blocks } | MdBlock::Alert { blocks, .. } => {
                for b in blocks {
                    self.block(b);
                }
            }
            MdBlock::Table { head, rows, .. } => {
                for cell in head.iter().chain(rows.iter().flatten()) {
                    self.inline_item(cell);
                }
            }
            MdBlock::Notes { items } => {
                for n in items {
                    for b in &n.blocks {
                        self.block(b);
                    }
                }
            }
            MdBlock::Code { .. } | MdBlock::Math { .. } | MdBlock::Rule => {}
        }
    }

    fn inline_item(&mut self, k: &[Inl]) {
        let mut text = String::new();
        let mut owned = Vec::new();
        self.inlines(k, &mut text, &mut owned);
        self.items.push(text);
        self.owned.push(owned);
    }

    fn hole(&mut self, h: Hole, owned: &mut Vec<usize>) -> usize {
        let n = self.holes.len();
        self.holes.push(h);
        owned.push(n);
        n
    }

    fn inlines(&mut self, k: &[Inl], text: &mut String, owned: &mut Vec<usize>) {
        for i in k {
            match i {
                Inl::S(s) => self.words(s, text, owned),
                Inl::N(node) => {
                    let (shell, inner) = match node {
                        InlNode::B { k } => (Shell::B, k),
                        InlNode::I { k } => (Shell::I, k),
                        InlNode::Del { k } => (Shell::Del, k),
                        InlNode::A { href, k } => (Shell::A { href: href.clone() }, k),
                        _ => {
                            let n = self.hole(Hole::Atom(i.clone()), owned);
                            text.push_str(&format!("{OPEN}{n}{CLOSE}"));
                            continue;
                        }
                    };
                    let n = self.hole(Hole::Pair(shell), owned);
                    text.push_str(&format!("{OPEN}{n}{CLOSE}"));
                    self.inlines(inner, text, owned);
                    text.push_str(&format!("{OPEN}/{n}{CLOSE}"));
                }
            }
        }
    }

    /// 一截字：像路径的词（含 `/` 或 `\`、不带空白）换成占位，字里的 `⟦` · `⟧` 各换成占位，别的照抄。
    fn words(&mut self, s: &str, text: &mut String, owned: &mut Vec<usize>) {
        let mut word = String::new();
        let flush = |w: &mut Self, word: &mut String, text: &mut String, owned: &mut Vec<usize>| {
            if word.is_empty() {
                return;
            }
            if word.contains('/') || word.contains('\\') {
                // 句读跟在路径后面（`a/b.rs,`）不算路径那一截：照字留着，译文里能换成目标语言的句读。
                let path_len = word
                    .trim_end_matches([',', '.', ';', ':', '!', '?', ')'])
                    .len();
                let tail = word.split_off(path_len);
                let n = w.hole(Hole::Atom(Inl::S(std::mem::take(word))), owned);
                text.push_str(&format!("{OPEN}{n}{CLOSE}"));
                text.push_str(&tail);
            } else {
                // 字里本身的 ⟦ ⟧ 各成一个单个占位：送出去的字里不剩裸括号，回填换回那一个字。
                for c in word.drain(..) {
                    if c == OPEN || c == CLOSE {
                        let n = w.hole(Hole::Atom(Inl::S(c.to_string())), owned);
                        text.push_str(&format!("{OPEN}{n}{CLOSE}"));
                    } else {
                        text.push(c);
                    }
                }
            }
        };
        for c in s.chars() {
            if c.is_whitespace() {
                flush(self, &mut word, text, owned);
                text.push(c);
            } else {
                word.push(c);
            }
        }
        flush(self, &mut word, text, owned);
    }
}

// ───────────────────────── 拼回 ─────────────────────────

/// 一条译文 ⇒ 行内树：占位照 `holes` 换回，只许出现 `owned` 里那几个、各恰一次、成对的配对。
fn parse(t: &str, holes: &[Hole], owned: &[usize]) -> Result<Vec<Inl>, Said> {
    let mut seen = std::collections::BTreeSet::new();
    // 栈：每层是（外壳编号, 这一层攒的节点）。最底一层编号无意义。
    let mut stack: Vec<(Option<usize>, Vec<Inl>)> = vec![(None, Vec::new())];
    let mut buf = String::new();
    let mut rest = t;
    let push_text = |stack: &mut Vec<(Option<usize>, Vec<Inl>)>, buf: &mut String| {
        if !buf.is_empty() {
            if let Some(top) = stack.last_mut() {
                top.1.push(Inl::S(std::mem::take(buf)));
            }
        }
    };
    while let Some(at) = rest.find(OPEN) {
        buf.push_str(&rest[..at]);
        let after = &rest[at + OPEN.len_utf8()..];
        let Some(end) = after.find(CLOSE) else {
            return Err(mismatch());
        };
        let tag = &after[..end];
        rest = &after[end + CLOSE.len_utf8()..];
        let (closing, num) = match tag.strip_prefix('/') {
            Some(n) => (true, n),
            None => (false, tag),
        };
        let n: usize = num.trim().parse().map_err(|_| mismatch())?;
        if !owned.contains(&n) {
            return Err(mismatch());
        }
        push_text(&mut stack, &mut buf);
        match (closing, holes.get(n)) {
            (false, Some(Hole::Atom(node))) => {
                if !seen.insert(n) {
                    return Err(mismatch());
                }
                if let Some(top) = stack.last_mut() {
                    top.1.push(node.clone());
                }
            }
            (false, Some(Hole::Pair(_))) => {
                if !seen.insert(n) {
                    return Err(mismatch());
                }
                stack.push((Some(n), Vec::new()));
            }
            (true, Some(Hole::Pair(shell))) => {
                let Some((Some(top), k)) = stack.pop() else {
                    return Err(mismatch());
                };
                if top != n {
                    return Err(mismatch());
                }
                let node = match shell {
                    Shell::B => InlNode::B { k },
                    Shell::I => InlNode::I { k },
                    Shell::Del => InlNode::Del { k },
                    Shell::A { href } => InlNode::A {
                        href: href.clone(),
                        k,
                    },
                };
                if let Some(parent) = stack.last_mut() {
                    parent.1.push(Inl::N(node));
                }
            }
            _ => return Err(mismatch()),
        }
    }
    buf.push_str(rest);
    push_text(&mut stack, &mut buf);
    if stack.len() != 1 || seen.len() != owned.len() {
        return Err(mismatch());
    }
    Ok(stack.pop().map(|(_, k)| k).unwrap_or_default())
}

/// 照抽的先后把拼好的行内换回树上那几处。
struct Reader<I: Iterator<Item = Vec<Inl>>> {
    parsed: I,
}

impl<I: Iterator<Item = Vec<Inl>>> Reader<I> {
    fn next(&mut self) -> Vec<Inl> {
        self.parsed.next().unwrap_or_default()
    }

    fn block(&mut self, b: &MdBlock) -> MdBlock {
        match b {
            MdBlock::P { .. } => MdBlock::P { k: self.next() },
            MdBlock::H { level, .. } => MdBlock::H {
                level: *level,
                k: self.next(),
            },
            MdBlock::List {
                start,
                tight,
                items,
            } => MdBlock::List {
                start: *start,
                tight: *tight,
                items: items
                    .iter()
                    .map(|it| cmd_wire::sessions::record::md::MdItem {
                        task: it.task,
                        blocks: it.blocks.iter().map(|b| self.block(b)).collect(),
                    })
                    .collect(),
            },
            MdBlock::Quote { blocks } => MdBlock::Quote {
                blocks: blocks.iter().map(|b| self.block(b)).collect(),
            },
            MdBlock::Alert { kind, blocks } => MdBlock::Alert {
                kind: *kind,
                blocks: blocks.iter().map(|b| self.block(b)).collect(),
            },
            MdBlock::Table { align, head, rows } => MdBlock::Table {
                align: align.clone(),
                head: head.iter().map(|_| self.next()).collect(),
                rows: rows
                    .iter()
                    .map(|r| r.iter().map(|_| self.next()).collect())
                    .collect(),
            },
            MdBlock::Notes { items } => MdBlock::Notes {
                items: items
                    .iter()
                    .map(|n| cmd_wire::sessions::record::md::MdNote {
                        n: n.n,
                        blocks: n.blocks.iter().map(|b| self.block(b)).collect(),
                    })
                    .collect(),
            },
            MdBlock::Code { .. } | MdBlock::Math { .. } | MdBlock::Rule => b.clone(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/translate/extract_tests.rs"]
mod extract_tests;
