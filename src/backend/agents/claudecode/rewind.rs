//! Claude Code 的回退菜单（注册表 `LaunchFace.rewind` 那一格）：怎么调出来 · 每一屏怎么认 · 确认页上那几项叫什么。
//!
//! 照 v2.1.325 的实测（沙箱：假家 · 假 key · 本机假上游，私有 tmux socket，测完停掉；真屏夹具 `claude-rewind-*.screen.txt`）：
//! - 输入框在两条横线之间：头一行 `❯` 起，折行 · 多行往下接；框下面是状态行，主 agent 在出字时写「esc to interrupt」。
//!   第一下 Esc 是打断这一轮，被打断的那一句放回输入行，不弹列表。只有后台命令在跑、主 agent 空着 ⇒ 照常弹列表。
//! - 输入行空着时那一家在里面画灰字：回完一轮之后的「下一句建议」（prompt suggestion）· 占位提示 · 「Press up to edit queued messages」，
//!   画法都是光标那一格反显压在头一个字上、其余暗（SGR 2）；人打的字是默认样子（光标在字后是一格反显的空格）。删字键删不掉灰字，
//!   双击 Esc 照样弹列表 ⇒ 灰字不算人的字（照属性认，不照字眼认）。粘贴折叠的「[Pasted text #N +M lines]」是默认样子：是人的字，
//!   一下删字键删掉一整块，多按的删字键在空行上不起作用。
//! - 主 agent 空着、输入行空 ⇒ 双击 Esc 弹「Rewind」：输入框不见了，标题下一屏只露几句（上下写「↑ N more」「↓ N more」），
//!   每句下面一行与句同缩进写改动（「No code changes」或改了哪些），这两样整行着色、句子是默认色；选中那一句前面是 `❯`，
//!   刚弹出来选中的是末行「(current)」，往上翻过两句它就滚出屏。↑↓ 选、Enter 进确认页、Esc 取消。
//! - 确认页（没改代码的那句）：说明照版本换字（2.1.312「… will be removed」，2.1.325「The conversation goes back to before this message.」）⇒
//!   照结构认：标题下几项 `N. 字` 从 1 连号、恰一项带 `❯`。没改代码那一句四项：`1. Restore conversation` · `2. Summarize from here` ·
//!   `3. Summarize up to here` · `4. Never mind`；Esc 回到列表。退完之后输入行里填回原句（人的字样子，照删字键删掉）。
//! - 同样「Esc、0.3 秒、Esc」一次弹了一次没弹（疑两下被并成一键）⇒ 两下之间隔得比那次长，且第二下之前读屏（通用层做）。
//!
//! ⚠ 没实测到、照字认的：改过代码那一句确认页上多的那一项（这里按「Restore code and conversation」认，屏上没有这一项就不按）。
//! 认不出的一屏一律 `Unknown`。

use super::super::{RewindChoice, RewindFace, RewindItem, RewindRow, RewindScreen};
use cmd_wire::sessions::launch::rewind::RewindHow;
use cmd_wire::sessions::session::ScreenLine;

/// 回退列表 · 确认页那一屏的标题。
const LIST_TITLE: &str = "Rewind";
/// 列表末行「此刻」。
const CURRENT_ROW: &str = "(current)";
/// 在出字时输入框下面状态行里那一句「esc to interrupt」的头（小写比；窄窗格会把后半截截成「…」）。
const BUSY_HEAD: &str = "esc to";
/// 被截的那一行收尾的字。
const CUT: char = '…';
/// 转圈行打头的那几个字（实测 2.1.325 的转圈动画）。
const SPINNER: &str = "✢✳✶✻✽·*";
/// 转圈行在输入框上方至多几行内（中间可能夹着「⎿ Tip」与推理档那一行）。
const SPIN_ROWS: usize = 4;
/// 选中标；也是输入框头一行的提示符。
const SELECTED: char = '❯';

/// 确认页上「只退对话」那一项（实测）。
pub(crate) const RESTORE_CONVERSATION: &str = "Restore conversation";
/// 确认页上「对话和代码一起退」那一项（⚠ 没实测到，照字认）。
pub(crate) const RESTORE_BOTH: &str = "Restore code and conversation";

pub(crate) const FACE: RewindFace = RewindFace {
    open: &["esc", "esc"],
    open_gap_ms: 500,
    up: "up",
    down: "down",
    enter: "enter",
    back: "esc",
    interrupt: Some("esc"),
    erase: Some("backspace"),
    read,
    choices: CHOICES,
};

const CHOICES: &[RewindChoice] = &[
    RewindChoice {
        how: RewindHow::Conversation,
        label: RESTORE_CONVERSATION,
        text: || copy_core::copy_text("beRewind.how.conversation", &[]),
        default: true,
    },
    RewindChoice {
        how: RewindHow::CodeAndConversation,
        label: RESTORE_BOTH,
        text: || copy_core::copy_text("beRewind.how.codeAndConversation", &[]),
        default: false,
    },
];

/// 整行只是横线（输入框上下那两条）。
fn is_rule(l: &str) -> bool {
    let t = l.trim();
    t.chars().count() >= 10 && t.chars().all(|c| c == '─')
}

/// 第 `at` 个字（按字算，同属性段）的属性：(暗, 反显, 着了前景色)。
fn style_at(l: &ScreenLine, at: usize) -> (bool, bool, bool) {
    l.spans
        .iter()
        .flatten()
        .filter(|s| s.from <= at && at < s.to)
        .fold((false, false, false), |(d, i, f), s| {
            (d || s.dim, i || s.inverse, f || s.fg.is_some())
        })
}

/// 此刻那一屏是哪一屏。
pub(crate) fn read(screen: &[ScreenLine]) -> RewindScreen {
    let rules: Vec<usize> = (0..screen.len())
        .filter(|&i| is_rule(&screen[i].text))
        .collect();
    // 菜单开着时输入框不在：标题只在最后一条横线以下找（输入框在 ⇒ 上面正文里的「Rewind」不算）。
    let below = rules.last().map_or(0, |b| b + 1);
    if let Some(t) = (below..screen.len()).find(|&i| screen[i].text.trim() == LIST_TITLE) {
        let rest = &screen[t + 1..];
        if let Some(items) = confirm_items(rest) {
            return RewindScreen::Confirm {
                items,
                quote: quote_of(rest),
            };
        }
        // 标题在、哪一页都认不出 ⇒ 是这一家的回退菜单（通用层照「退一层」退回）。
        return list_rows(rest).map_or(RewindScreen::Menu, |rows| RewindScreen::List { rows });
    }
    let [.., top, bottom] = rules[..] else {
        return RewindScreen::Unknown;
    };
    let Some(typed) = prompt_typed(&screen[top + 1..bottom]) else {
        return RewindScreen::Unknown;
    };
    let status: Vec<String> = screen[bottom + 1..]
        .iter()
        .map(|l| l.text.trim().to_lowercase())
        .collect();
    if status.iter().any(|l| l.contains(BUSY_HEAD)) || spinning(&screen[..top]) {
        return RewindScreen::Busy { typed };
    }
    // 窄窗格把状态行截了（以「…」收）、又没认出在干活 ⇒ 说不准，一个键不按。
    if status.iter().any(|l| l.ends_with(CUT)) {
        return RewindScreen::Unknown;
    }
    RewindScreen::Prompt { typed }
}

/// 输入框上方紧挨着的那几行里有转圈行（主 agent 在出字时那一行：转圈字 ＋ 一个词 ＋ 以「…」收，如「✢ Dilly-dallying…」）。
/// 闲着时那一行是「✻ Brewed for 0s · done 3:11」这样的过去式，不以「…」收。
fn spinning(above: &[ScreenLine]) -> bool {
    above.iter().rev().take(SPIN_ROWS).any(|l| {
        let t = l.text.trim();
        let mut cs = t.chars();
        cs.next().is_some_and(|c| SPINNER.contains(c)) && cs.next() == Some(' ') && t.ends_with(CUT)
    })
}

/// 确认页引着的那一句：标题下 `│` 块里各行（去掉 `│`），末行「(… ago)」那种时刻不算，几行用空格接。
fn quote_of(lines: &[ScreenLine]) -> Option<String> {
    let block: Vec<&str> = lines
        .iter()
        .map(|l| l.text.trim())
        .skip_while(|t| !t.starts_with('│'))
        .take_while(|t| t.starts_with('│'))
        .map(|t| t.trim_start_matches('│').trim())
        .filter(|t| !(t.starts_with('(') && t.ends_with(" ago)")))
        .collect();
    (!block.is_empty()).then(|| block.join(" "))
}

/// 确认页：标题下先有引着那一句的 `│` 块（列表上没有它：露出的句子以「1. 」「2. 」起也不认成确认页），
/// 其后几项 `N. 字` 从 1 连号（只认最后那一串：引着的那一句恰好以「1. 」起也不搅进来）、至少两项、恰一项带选中标。
fn confirm_items(lines: &[ScreenLine]) -> Option<Vec<RewindItem>> {
    let quote = lines.iter().position(|l| l.text.trim().starts_with('│'))?;
    let mut items: Vec<RewindItem> = Vec::new();
    for l in &lines[quote + 1..] {
        let t = l.text.trim();
        let (selected, rest) = match t.strip_prefix(SELECTED) {
            Some(r) => (true, r.trim_start()),
            None => (false, t),
        };
        let Some((n, label)) = rest.split_once(". ") else {
            continue;
        };
        let Ok(n) = n.parse::<usize>() else {
            continue;
        };
        if n == 1 {
            items.clear();
        }
        if n == items.len() + 1 {
            items.push(RewindItem {
                label: label.trim().to_string(),
                selected,
            });
        }
    }
    (items.len() >= 2 && items.iter().filter(|i| i.selected).count() == 1).then_some(items)
}

/// 回退列表：选中标所在那一列起的是选中的那一句，隔两格那一列起的是别的句；
/// 那一列上整行着色的（每句下面的改动说明 · 「↑/↓ N more」）不算一句。恰一行选中才算列表（「此刻」那一行可以滚出屏）。
fn list_rows(lines: &[ScreenLine]) -> Option<Vec<RewindRow>> {
    // 选中标在第几列（按字数，只认行首那个：句子里的「❯」不算）；一句的字从它后面隔一格起。
    let col = lines.iter().find_map(|l| {
        let t = l.text.trim_start();
        t.starts_with(SELECTED)
            .then(|| l.text.chars().count() - t.chars().count())
    })?;
    let text_col = col + 2;
    let rows: Vec<RewindRow> = lines
        .iter()
        .filter_map(|l| {
            let t = l.text.trim_start();
            let lead = l.text.chars().count() - t.chars().count();
            if lead == col && t.starts_with(SELECTED) {
                return Some((true, t[SELECTED.len_utf8()..].trim().to_string()));
            }
            let (dim, _, colored) = style_at(l, lead);
            (lead == text_col && !t.trim().is_empty() && !dim && !colored)
                .then(|| (false, t.trim().to_string()))
        })
        .map(|(selected, text)| RewindRow {
            current: text.starts_with(CURRENT_ROW),
            text,
            selected,
        })
        .collect();
    (rows.iter().filter(|r| r.selected).count() == 1).then_some(rows)
}

/// 输入框（两条横线之间那几行，头一行 `❯` 或 `>` 起）里人打的字：暗的格是那一家画的灰字，不算；
/// 反显那一格（光标）后面紧跟暗字 ⇒ 光标压在灰字头一个字上，也不算。几行之间用换行接（折行 · 多行）。
fn prompt_typed(inside: &[ScreenLine]) -> Option<String> {
    let first = inside.first()?;
    let head = first.text.trim_start();
    head.chars()
        .next()
        .filter(|c| *c == SELECTED || *c == '>')?;
    let from = first.text.chars().count() - head.chars().count() + 1;
    let typed: Vec<String> = inside
        .iter()
        .enumerate()
        .map(|(n, l)| {
            let skip = if n == 0 { from } else { 0 };
            l.text
                .chars()
                .enumerate()
                .skip(skip)
                .filter(|&(i, _)| {
                    let (dim, inverse, _) = style_at(l, i);
                    !dim && !(inverse && style_at(l, i + 1).0)
                })
                .map(|(_, c)| c)
                .collect::<String>()
                .trim()
                .to_string()
        })
        .filter(|t| !t.is_empty())
        .collect();
    Some(typed.join("\n"))
}

#[cfg(test)]
#[path = "../../../../tests/backend/agents/claudecode/rewind_tests.rs"]
mod tests;
