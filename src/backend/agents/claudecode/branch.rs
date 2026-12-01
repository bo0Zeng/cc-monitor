//! **会话分叉的记录变换 ＋ 按 sid 找那份会话文件** —— Claude 记录格式的知识，住它的适配层（组 3 ·
//! `§1.2`「共享 crate 只放契约」）；monitor 零引用（本机分叉也问本机后端）。通用层（`control/sessions/launch/fork_write.rs` · `observe/query/locate.rs`）经注册表那两格够它
//! （`RecordFace.find_session` · `.branch` → `agents::find_session_file` · `agents::build_branch_records`），不直呼 `agents::claudecode::`。
//!
//! # 落盘格式的判据
//!
//! **与 CC 原生 `/branch` 逐字段一致**，不是与 `claude-agent-sdk` 的 `fork_session` 一致。
//! 详见 `build_branch_records` 上方那段实证记录与 `branch_matches_native_fork_shape`。

use crate::agents::{BackLines, BranchFail, LinePos};
use std::collections::HashMap;

/// 一行在链上的事实：只解 `uuid` · `parentUuid` · `isSidechain` 这几格，不建整行。
struct Fact {
    pos: LinePos,
    /// 非空的 `parentUuid`（串）；空 / 缺 / 不是串 ⇒ `None`（这一串的根）。
    parent: Option<String>,
    sidechain: bool,
}

/// 只解那三格用的形：别的键跳过（照样核 JSON 语法）。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Light {
    uuid: Option<serde_json::Value>,
    parent_uuid: Option<serde_json::Value>,
    is_sidechain: Option<serde_json::Value>,
}

/// 一行 ⇒ (uuid, 事实)。不是对象 · 解不开 · 没有串形 uuid ⇒ `None`（这一行不进链，同整读时坏行忽略）。
/// 轻解不成（重复键这类）退回整行解，口径与整读一致。
fn fact_of(line: &crate::agents::BackLine) -> Option<(String, Fact)> {
    if !line.text.starts_with('{') {
        return None;
    }
    let (uuid, parent, side) = match serde_json::from_str::<Light>(&line.text) {
        Ok(l) => (l.uuid, l.parent_uuid, l.is_sidechain),
        Err(_) => {
            let mut v = serde_json::from_str::<serde_json::Value>(&line.text).ok()?;
            let o = v.as_object_mut()?;
            (
                o.remove("uuid"),
                o.remove("parentUuid"),
                o.remove("isSidechain"),
            )
        }
    };
    let uuid = match uuid? {
        serde_json::Value::String(s) => s,
        _ => return None,
    };
    Some((
        uuid,
        Fact {
            pos: line.pos,
            parent: parent
                .and_then(|p| p.as_str().map(str::to_owned))
                .filter(|s| !s.is_empty()),
            sidechain: side.and_then(|s| s.as_bool()).unwrap_or(false),
        },
    ))
}

/// 照眼下读到的事实，从分叉点沿 parentUuid 回溯的那一串（分叉点 → 根）；增量地接长 · 截短。
#[derive(Default)]
struct Walk {
    chain: Vec<String>,
    index: HashMap<String, usize>,
    /// 走到哪儿停的：根（`parentUuid` 为空）· 父还没读到（等它）· 环。
    end: WalkEnd,
}

#[derive(Default, PartialEq, Eq)]
enum WalkEnd {
    #[default]
    Unstarted,
    Root,
    Waiting(String),
    Cycle,
}

impl Walk {
    /// 从 `chain[keep]`（`keep` 个之后的截掉）接着往前走。
    fn extend_from(&mut self, keep: usize, facts: &HashMap<String, Fact>) {
        for u in self.chain.drain(keep..) {
            self.index.remove(&u);
        }
        loop {
            let Some(last) = self.chain.last() else {
                return;
            };
            match &facts[last].parent {
                None => {
                    self.end = WalkEnd::Root;
                    return;
                }
                Some(p) if self.index.contains_key(p) => {
                    self.end = WalkEnd::Cycle;
                    return;
                }
                Some(p) if !facts.contains_key(p) => {
                    self.end = WalkEnd::Waiting(p.clone());
                    return;
                }
                Some(p) => {
                    let p = p.clone();
                    self.index.insert(p.clone(), self.chain.len());
                    self.chain.push(p);
                }
            }
        }
    }

    /// 刚读到（或换成更靠前那一份）的 `u`：在不在这一串上、是不是这一串等的那个父 ⇒ 接着走。
    fn saw(&mut self, u: &str, target: &str, facts: &HashMap<String, Fact>) {
        if u == target {
            self.chain.clear();
            self.index.clear();
            self.chain.push(u.to_string());
            self.index.insert(u.to_string(), 0);
            self.extend_from(1, facts);
        } else if let Some(&i) = self.index.get(u) {
            self.extend_from(i + 1, facts);
        } else if self.end == WalkEnd::Waiting(u.to_string()) {
            self.index.insert(u.to_string(), self.chain.len());
            self.chain.push(u.to_string());
            let n = self.chain.len();
            self.extend_from(n, facts);
        }
    }
}

/// 从源记录（从尾往前交）里取分叉点 `message_uuid` 沿 parentUuid 回溯到根的那一串，逐条改写成原生分支格式。
/// 返回按「根 → 分叉点」顺序的输出记录。
///
/// - 从尾往前读，每行只记 uuid → 位置 · 父 · 侧链；读到分叉点那一串的根（`parentUuid` 为空：会话第一行，或最近一次压缩的边界）
///   就停，再往前的不读。jsonl 只追加、父行恒在子行前面 ⇒ 读过的那一截里找得全这一串。
/// - 首见为准：同一 uuid 两行取靠前那一行（往前读时后读到的那一份盖掉先读到的）；改了链上的一行就从那一行重走。
///   读到根就停 ⇒ 根之前若还有链上某个 uuid 的更早一份，看不到它（只追加的记录里不出这一形；整读时首见取的会是那一份）。
/// - 父不在文件里（链断）· 环 ⇒ 读到文件头为止，取法同整读。
/// - 只解三格时别的键只核语法：数值溢出 · 嵌套过深这类整读当坏行忽略的行，这里照收；它若在链上，取回整行时解不开 ⇒ 硬错，不静默跳过。
/// - `message_uuid` 不在记录集中 → Err（前端传了不存在的 uuid）。
/// - 环防御：parentUuid 指回已访问节点即停（append-only jsonl 理论无环，防御性）。
pub(crate) fn build_branch_records(
    source: &mut dyn BackLines,
    message_uuid: &str,
    src_sid: &str,
    new_sid: &str,
) -> Result<Vec<serde_json::Value>, BranchFail> {
    let mut facts: HashMap<String, Fact> = HashMap::new();
    let mut walk = Walk::default();
    while let Some(line) = source.prev().map_err(BranchFail::Read)? {
        let Some((u, fact)) = fact_of(&line) else {
            continue;
        };
        facts.insert(u.clone(), fact); // 往前读：后读到的更靠前，盖掉 ⇒ 首见为准
        walk.saw(&u, message_uuid, &facts);
        if walk.end == WalkEnd::Root {
            break;
        }
    }
    let Some(target) = facts.get(message_uuid) else {
        return Err(BranchFail::Refuse(format!(
            "refuse branch: message_uuid {message_uuid:?} not found in source session"
        )));
    };
    // G0：**子 agent 记录不是可分叉的会话**。
    //
    // 「子 agent 查看器」里不挂那个按钮，**后端从来没拦过**。真让一条 sidechain 记录
    // 进来，产出的是一段 subagent 转录冒充会话。
    //
    // **判据是 truthy，不是「字段存在」**：真机原生 fork 的复制段上 244/244 条都**带着**
    // `isSidechain` 这个键，值是 `false`。按「存在即拒」会把正常会话全拒光。
    if target.sidechain {
        return Err(BranchFail::Refuse(format!(
            "refuse branch: message_uuid {message_uuid:?} is a sidechain (subagent) record"
        )));
    }
    // 沿 parentUuid 回溯到根（读的时候已走好），根 → 分叉点逐行取回整行
    let mut out = Vec::with_capacity(walk.chain.len());
    for u in walk.chain.iter().rev() {
        let mut rec = source.record_at(facts[u].pos).map_err(BranchFail::Read)?;
        let obj = rec.as_object_mut().ok_or_else(|| {
            BranchFail::Refuse("refuse branch: record is not a JSON object".to_string())
        })?;
        obj.insert(
            "sessionId".into(),
            serde_json::Value::String(new_sid.to_string()),
        );
        obj.insert(
            "forkedFrom".into(),
            serde_json::json!({ "sessionId": src_sid, "messageUuid": u }),
        );
        out.push(rec);
    }
    // 原生 root 恒 parentUuid=null。回溯若因链断（parentUuid 指向集合外 / 坏行被跳）
    // 而止，新 root(out[0]) 会残留悬空 parentUuid → 置 null，产出干净自洽的根。
    if let Some(first) = out.first_mut() {
        if let Some(obj) = first.as_object_mut() {
            if obj.get("parentUuid").is_some_and(|p| !p.is_null()) {
                obj.insert("parentUuid".into(), serde_json::Value::Null);
            }
        }
    }
    Ok(out)
}

// ═══════════════════════════════════════════════════════════════════════════
// **「按 sid 找那份会话文件」也只有一份**
// ═══════════════════════════════════════════════════════════════════════════
//
// 记录变换（上面那一半）前面还有一步 —— **把入参变成一条源文件路径**。
// 两侧各写一份的话入参形状会不一样（一条收路径再 canonicalize、一条收 sid），
// 而「同一件事两个入参形状」花的钱很具体：**「查不到」这件事两边可以各答各的** ——
// 一边报错、一边随手挑一个，而没有任何东西会因此变红。
// ⇒ 入参形状只有一个（sid），两侧各自把自己那棵记录树的根交进来。
//
// ⚠ **本段刻意没有单元测试住在这个 crate 里，这不是漏。**
// 后端那条常驻判据 `the_clean_verdict_is_re_measured_on_the_tree_every_run`
// 拿它自己那两张模式表**整棵树、不剥测试段、连注释一起**重扫本 crate，
// 而「在临时目录里造一棵树」要用的那几个动词正好都在它的针里
// ⇒ 在这里写 IO 夹具会把本 crate 的判档从「未见写面」撞掉。
// 驱动它的是**两侧各自的测试**（monitor 的 `history.rs` / 后端的 `control/sessions/launch/fork_write.rs`），
// 这正是要的形状：**改这里一处，两边一起红。**

use crate::platform::fs::Ro;
use std::path::{Path, PathBuf};

/// 往记录树下面找几层。
///
/// `2` = 记录根自己那一层（`<根>/<sid>.jsonl`）＋ 项目目录那一层
/// （`<根>/<项目目录>/<sid>.jsonl`，真机上的常态）。**再深一层是子 agent 那一族**，
/// 而它们不是可分叉的会话 —— 同一件事的另一半是上面那条 sidechain 判据。
pub(crate) const SESSION_LOOKUP_DEPTH: usize = 2;

// sid 的合法形状：规则只有一份，住 `shell_quote_core::session_id_ok`（1..=64 位 · 首字符 ASCII 字母数字 · 其余 `[A-Za-z0-9-]`）。
//   它挡掉 `..`、`/`、`\` 与任何能拼出别处路径的字符（`src/doc/INVARIANTS.md` §41.6 三条收窄里的第 3 条）。
use shell_quote_core::session_id_ok;

/// **唯一的一份「找文件」**：在记录树 `records_root` 下按 sid 找那份 `<sid>.jsonl`。
///
/// - sid 形状不合法 → `Err`，且**先于任何 IO**（`shell_quote_core::session_id_ok`）。
/// - 找不到 → `Err`。🔴 **绝不静默退回「树上第一份」**：
///   一边报错、一边随手挑一个，就是两边处置不一致。
/// - 符号链接**不算命中**：类型判定取自目录项本身（**不跟随**链接），
///   于是一条指向记录树之外的链接进不来。这半是围栏 ——
///   monitor 那条路原先靠「canonicalize 两边再比前缀」买同一样东西，
///   而收进 sid 之后连**表达**一个界外目标的办法都没有了。
pub(crate) fn find_session_file(records_root: &Path, sid: &str) -> Result<PathBuf, String> {
    if !session_id_ok(sid) {
        return Err(format!("refuse branch: invalid session id {sid:?}"));
    }
    let want = format!("{sid}.jsonl");
    look_down(records_root, &want, SESSION_LOOKUP_DEPTH)
        .ok_or_else(|| format!("refuse branch: session {sid} not found under the session tree"))
}

/// 逐层往下找 `want` 这个文件名，最多 `depth` 层。
///
/// **同层先看文件、再下潜**，且子目录按名字排序后再走 —— 目录项的自然顺序由文件系统决定，
/// 而「同一棵树两次调用给两个答案」是那种只在真机上现形的分叉。
/// 读不动的目录（权限）**跳过而不是报错**：一棵记录树里有一个进不去的角落，
/// 不该让别处那份找得到的会话也分叉不了。
fn look_down(dir: &Path, want: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let listing = Ro::read_dir(dir).ok()?;
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in listing.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() {
            if entry.file_name().to_str() == Some(want) {
                return Some(entry.path());
            }
        } else if kind.is_dir() {
            subdirs.push(entry.path());
        }
    }
    subdirs.sort();
    subdirs
        .into_iter()
        .find_map(|d| look_down(&d, want, depth - 1))
}

/// **「这条记录说明本会话是从哪个会话分叉来的」的唯一住址**：
/// `user` / `assistant` 记录上的 `forkedFrom`（两个键都得是串）⇒ (源会话 id, 分叉处的消息 uuid)。
///
/// 两个读者调同一个函数：历史会话行（`history::listing` 的 `forkedFromSessionId`）与活 tab 的会话事实
/// （一拍的 `forked_from`，[`super::beat`]）—— 搬之前活 tab 那一份住前端、口径更松（任何记录、只看 `sessionId`），
/// 同一个会话会在历史树与 tab 栏上一个认是分叉、一个不认。
pub(crate) fn fork_origin(v: &serde_json::Value) -> Option<(String, String)> {
    match v.get("type").and_then(|t| t.as_str()) {
        Some("user") | Some("assistant") => forked_from(v),
        _ => None,
    }
}

/// 一条记录的 `forkedFrom`（`/branch` 分叉出来的会话，每条复制过来的记录都带着）→ (源会话 id, 分叉处的消息 uuid)。
fn forked_from(v: &serde_json::Value) -> Option<(String, String)> {
    forked_pair(v.get("forkedFrom")?)
}

/// `forkedFrom` 那一格本身 → (源会话 id, 分叉处的消息 uuid)（两格都得是串）。
pub(crate) fn forked_pair(f: &serde_json::Value) -> Option<(String, String)> {
    Some((
        f.get("sessionId")?.as_str()?.to_string(),
        f.get("messageUuid")?.as_str()?.to_string(),
    ))
}

#[cfg(test)]
#[path = "../../../../tests/backend/agents/claudecode/branch_tests.rs"]
mod tests;
