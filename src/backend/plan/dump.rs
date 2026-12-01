//! 跑一次 `pb dump`（起法见 [`super::pb`]，当前目录设在要问的那个目录）；认退出码与形状版本。
//!
//! 「这个目录算不算 pb 工作区」不在这里另写一份：pb 自己从当前目录往上找，找不到回 3。

use crate::plugin::invoke::Done;
use copy_core::copy_text;
use copy_core::said::Said;
use std::path::Path;

/// 读得了的最低形状版本（`pb dump` 顶上的 `shape`）：9 起块的 id 是划出它的那一块的编号（8 及以前是根节点用 `+` 连）。
/// 形状号只当下限：更高的照字段读（认得的读、不认得的放过），pb 抬号不逼这边跟着发版；要用的格缺了 · 类型不对才拒（[`full_of`]）。
pub(crate) const MIN_SHAPE: u64 = 9;

/// pb 的退出码：读不成 · 用法错。
const RC_UNREADABLE: i32 = 3;
const RC_USAGE: i32 = 4;

/// 跑一次的结局。
#[derive(Debug)]
pub enum Ran {
    /// 读到了：整份 JSON ＋ 原始输出（取摘要用）。
    Dump {
        doc: serde_json::Value,
        raw: Vec<u8>,
    },
    /// 那个目录不在任何工作区里（pb 回 3；话是 pb 的 stderr 第一句）。
    NotWorkspace(String),
    /// 这个 pb 没有 `dump`，或形状版本不认得 ⇒ 要换 pb：带的是为什么那一半（一行；「要更新」那一句由 [`super::locate::pb_unsupported`] 配）。
    Unsupported(String),
    /// 别的失败（起不来 · 超时 · 输出读不懂 · 别的退出码）：一句话 ＋ 原话。
    Failed { said: String, raw: Option<String> },
}

/// 在 `dir` 里跑 `<entry> dump`。
pub(crate) fn run(entry: &Path, dir: &Path) -> Ran {
    full_of(ran_of(super::pb(entry, dir, &["dump"])))
}

/// 整份 dump 的结局 ⇒ 成品要用的那几格（[`lacking`]）都在才算读到；缺了 · 类型不对 ⇒ 这个 pb 对不上，话里点名那一格。
pub(crate) fn full_of(ran: Ran) -> Ran {
    let miss = match &ran {
        Ran::Dump { doc, .. } => lacking(doc),
        _ => None,
    };
    match miss {
        Some(field) => Ran::Unsupported(copy_text("bePlan.dump.field", &[("field", &field)])),
        None => ran,
    }
}

/// 一格要的样子。
#[derive(Clone, Copy)]
enum Want {
    Str,
    List,
}

/// 整份 dump 里成品要用的第一格缺了 · 类型不对 ⇒ 它的路径（`repos[0].scopes[1].id` 这样写）；都在 ⇒ `None`。
/// 只核成品读来立骨架的那几格：顶上的工作区与仓 · 每个仓的名字，读得成的仓（不带 `error`）的格与块 · 每块的 id 与根节点 · 每格的 id；
/// 别的格缺了成品照空的出，不认得的格不看。
fn lacking(doc: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    let bad = |v: &Value, k: &str, want: Want| match want {
        Want::Str => !v.get(k).is_some_and(Value::is_string),
        Want::List => !v.get(k).is_some_and(Value::is_array),
    };
    let check = |v: &Value, at: &str, need: &[(&str, Want)]| {
        need.iter().find(|(k, w)| bad(v, k, *w)).map(|(k, _)| {
            if at.is_empty() {
                (*k).to_string()
            } else {
                format!("{at}.{k}")
            }
        })
    };
    let each = |v: &Value, k: &str| -> Vec<Value> {
        v.get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    if let Some(miss) = check(doc, "", &[("workspace", Want::Str), ("repos", Want::List)]) {
        return Some(miss);
    }
    for (i, repo) in each(doc, "repos").iter().enumerate() {
        let at = format!("repos[{i}]");
        if let Some(miss) = check(repo, &at, &[("name", Want::Str)]) {
            return Some(miss);
        }
        if repo.get("error").is_some_and(|e| !e.is_null()) {
            continue;
        }
        if let Some(miss) = check(repo, &at, &[("nodes", Want::List), ("scopes", Want::List)]) {
            return Some(miss);
        }
        for (j, b) in each(repo, "scopes").iter().enumerate() {
            let need = [("id", Want::Str), ("root_nodes", Want::List)];
            if let Some(miss) = check(b, &format!("{at}.scopes[{j}]"), &need) {
                return Some(miss);
            }
        }
        for (j, n) in each(repo, "nodes").iter().enumerate() {
            if let Some(miss) = check(n, &format!("{at}.nodes[{j}]"), &[("id", Want::Str)]) {
                return Some(miss);
            }
        }
    }
    None
}

/// 在 `cwd`（`dir` 往上第一个在的祖先）里跑 `<entry> dump --domains <dir>`：能选的领域（`dir` 不是工作区 · 还不在也照答，退 0）。
pub(crate) fn run_domains(entry: &Path, cwd: &Path, dir: &str) -> Ran {
    ran_of(super::pb(entry, cwd, &["dump", "--domains", dir]))
}

/// 起了一次 pb ⇒ 结局（纯函数）：起不来 ⇒ 失败；过了期限 ⇒ 读计划超时（等了多久照原语说的）；跑完了 ⇒ [`classify`]。
pub(crate) fn ran_of(r: Result<Done, Said>) -> Ran {
    match r {
        Err(Said { said, raw, .. }) => Ran::Failed { said, raw },
        Ok(Done {
            waited_secs: Some(secs),
            ..
        }) => Ran::Failed {
            said: copy_text(
                "bePlan.dump.timedOut",
                &[("dur", &copy_core::format_duration(secs * 1000))],
            ),
            raw: None,
        },
        Ok(d) => classify(d.code, &d.stdout, &d.stderr),
    }
}

/// 退出码 ＋ 两条输出 ⇒ 结局（纯函数）。
pub(crate) fn classify(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> Ran {
    let diag = || {
        let d = crate::plugin::invoke::first_line(stderr);
        (!d.trim().is_empty()).then_some(d)
    };
    match code {
        Some(0) => {}
        Some(RC_UNREADABLE) => return Ran::NotWorkspace(diag().unwrap_or_default()),
        Some(RC_USAGE) => {
            return Ran::Unsupported(copy_text("bePlan.dump.noDump", &[]));
        }
        other => {
            return Ran::Failed {
                said: copy_text(
                    "bePlan.dump.exited",
                    &[(
                        "rc",
                        &other.map_or_else(|| "?".to_string(), |c| c.to_string()),
                    )],
                ),
                raw: diag(),
            }
        }
    }
    let doc: serde_json::Value = match serde_json::from_slice(stdout) {
        Ok(v) => v,
        Err(e) => {
            return Ran::Failed {
                said: copy_text("bePlan.dump.unparsable", &[]),
                raw: Some(e.to_string()),
            }
        }
    };
    let shape = doc.get("shape").and_then(serde_json::Value::as_u64);
    if shape.is_none_or(|s| s < MIN_SHAPE) {
        return Ran::Unsupported(copy_text(
            "bePlan.dump.shape",
            &[(
                "shape",
                &shape.map_or_else(|| "?".to_string(), |s| s.to_string()),
            )],
        ));
    }
    Ran::Dump {
        doc,
        raw: stdout.to_vec(),
    }
}

/// 在工作区根 `ws` 里跑 `<entry> dump --node <仓库> <编号> <工作区>`：一个节点的 agent 视角（pb 原样那一段）。
/// 不成 ⇒ [`NodeMiss`]。
pub fn run_node(entry: &Path, ws: &Path, repo: &str, id: &str) -> Result<String, NodeMiss> {
    let ws_s = ws.to_string_lossy().to_string();
    node_of(ran_of(super::pb(
        entry,
        ws,
        &["dump", "--node", repo, id, ws_s.as_str()],
    )))
}

/// 在工作区根 `ws` 里跑 `<entry> dump --refs <仓库> <工作区>`，`text` 从标准输入进去：pb 认出的那几处与各自的标题（pb 那一份原样）。
/// 起不来 · 超时 · 退出码不是 0 · 形状不认得 ⇒ `None`（那一批回空，正文原样）；pb 说那个仓库读不成（`error`）照样交回，调用方判。
pub fn run_refs(entry: &Path, ws: &Path, repo: &str, text: &str) -> Option<serde_json::Value> {
    let ws_s = ws.to_string_lossy().to_string();
    match ran_of(super::pb_fed(
        entry,
        ws,
        &["dump", "--refs", repo, ws_s.as_str()],
        Some(text.as_bytes()),
    )) {
        Ran::Dump { doc, .. } => Some(doc),
        other => {
            tracing::debug!("pb dump --refs 没答：{other:?}");
            None
        }
    }
}

/// `dump --node` 没给出那一段：pb 说那个仓库 · 那个节点不在（`error`，pb 那一句）· 别的结局（同 [`run`]）。
#[derive(Debug)]
pub enum NodeMiss {
    Gone(String),
    Ran(Ran),
}

/// `dump --node` 的结局 ⇒ 那一段原文（纯函数）：带 `error` ⇒ `Gone`；读到了却没有 `agent_view` ⇒ 读不懂。
pub(crate) fn node_of(ran: Ran) -> Result<String, NodeMiss> {
    let Ran::Dump { doc, .. } = ran else {
        return Err(NodeMiss::Ran(ran));
    };
    if let Some(e) = doc.get("error").and_then(serde_json::Value::as_str) {
        return Err(NodeMiss::Gone(e.to_string()));
    }
    doc.get("agent_view")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            NodeMiss::Ran(Ran::Failed {
                said: copy_text("bePlan.dump.unparsable", &[]),
                raw: None,
            })
        })
}

#[cfg(test)]
#[path = "../../../tests/backend/plan/dump_tests.rs"]
mod tests;
