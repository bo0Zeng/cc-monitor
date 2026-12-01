//! **算大小** —— 「算目录大小」的窗口那一侧。
//!
//! 右键菜单 / 键盘动作「算大小」（[`super::select::Action::Size`]）：选中的每一项发一趟后端 `files-size`（读族第九条，
//! 在那台机器上走一遍、只回几个数 ——「零流量」），**顺序**发（后端阻塞档，一趟一件），跑完逐项摆出来。
//! 设计住文件窗口那棵图上「写操作 · 算大小」底下的「算大小」那一节点。
//!
//! # 本层只有三件
//!
//! ① 发（[`size_remote`]）· ② 按回包类型解（[`sized_from_reply`]，缺字段就是解析失败，不补默认值）·
//! ③ 逐项摆那台写好的那一句（[`outcome_text`]，回包的 `said`；窗口不取文、不换算）。算大小是纯读 ⇒ 跑完**不**重列目录。
//!
//! # 买不到什么
//!
//! - 取消与进度：后端阻塞档一趟做完才回话（与复制同）⇒ 只有「正在那台机器上算 …」一行。
//! - 真远端：合成后端上真跑（线上那一行逐格相等），后端那一侧在本机临时目录上真跑，连起来经真远端没有读数。

use copy_core::copy_text;

/// 那条线上命令（后端读族第九条）。
pub const CMD_SIZE: &str = <cmd_wire::files::SizeReq as cmd_wire::Call>::NAME;

/// 一趟的往返上限：与递归删同一个上界（走一整棵树、取消不掉 ⇒ 期限是它唯一的上界）。
pub const SIZE_BUDGET: std::time::Duration = super::writeops::TREE_BUDGET;

/// 一项算下来的那一句（那台写好的，原样）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sized {
    /// 回包的 `said`。
    pub said: String,
}

/// 一项的结局：成了 · 没成（名字 ＋ 原话）。
pub type SizeResult = Result<Sized, (String, String)>;

/// `files-size` 的回包 → [`Sized`]。缺字段在按回包类型解那一步就是失败（不悄悄当 0：「0 字节」是一个真读数）。
pub fn sized_from_reply(d: cmd_wire::files::SizeReply) -> Sized {
    Sized { said: d.said }
}

/// 一摞的那一句（逐项，按发的顺序；成了的摆那台写的那一句，没成的带原话）。
pub fn outcome_text(results: &[SizeResult]) -> String {
    results
        .iter()
        .map(|r| match r {
            Ok(s) => s.said.clone(),
            Err((name, why)) => copy_text(
                "rsFilewinSize.outcome.failed",
                &[("name", name), ("why", why)],
            ),
        })
        .collect::<Vec<_>>()
        .join(&copy_text("kit.text.sep", &[]))
}

/// 真发一趟（经通道问后端 `files-size`，按 `SizeReq` 发、按 `SizeReply` 解）。
pub async fn size_remote(
    line: &super::source::Line,
    origin: &super::source::Origin,
    path: &cmd_wire::files::WirePath,
) -> Result<Sized, String> {
    let req = cmd_wire::files::SizeReq { path: path.clone() };
    let r = super::source::ask_typed(line, origin, &req, SIZE_BUDGET)
        .await
        .map_err(|f| f.said)?;
    Ok(sized_from_reply(r))
}

/// 窗口上的样子：在算哪一项 · 上一摞的结局 —— 就是通用的那一格（[`super::trip::Lane`]），算大小没有自己独有的。
pub type SizeBoard = super::trip::Lane<Vec<SizeResult>>;

#[cfg(test)]
#[path = "../../../../tests/frontend/filewin/size_tests.rs"]
mod tests;
