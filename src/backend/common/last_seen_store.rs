//! 离线那台的上次值那一份的存储：`~/.cc-monitor/cache/last-seen.json`（`relay_route_core::LAST_SEEN_FILE`，缓存）。
//! 盘上形状 `{version, origins: {<台>: {<样>: {atMs, shape, value}}}}`；一样是一条命令的应答，连同它此刻的形状指纹存。
//! 这里只管存（落点 · 内存为主、经缓存口落盘 · 记一样 · 台数封顶 · 按形状指纹认一样），记哪几样、每样怎么核归记它的那一处：
//! 界面那两样（账号清单 · 「文件与数据」）在 `footprint/last_seen.rs`，组的上次所知在 `history/groups.rs`。
//! 读不懂 / 不在 / 旧版 ⇒ 照没记过（它只是缓存，下一次记的时候整份重来）。

use crate::common::said::Said;
use crate::platform::fs::{Own, OwnPath};
use copy_core::copy_text;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// 上次值那一格（[`cmd_wire::cells::SeenAt`]）：`at_ms` 那一刻按这把钟写成「采样于 12:03」（`beLastSeen.said.sampled`，时刻经 [`crate::common::time::fmt_at`]）。
/// 足迹（界面那两样）与计划（读成的那一刻）都照它写。
pub fn seen_at(at_ms: u64, clock: &crate::common::time::TextClock) -> cmd_wire::cells::SeenAt {
    let time = clock.text(at_ms / 1000);
    cmd_wire::cells::SeenAt {
        at_ms,
        said: crate::common::cells::Words(copy_text(
            "beLastSeen.said.sampled",
            &[("time", &time.0)],
        )),
    }
}

/// 一样最大多少字节（序列化后）。
pub const MAX_VALUE_BYTES: cap_core::Cap = cap_core::Cap {
    bytes: 256 * 1024,
    over: cap_core::Over::Reject,
};
/// 最多记几台。
pub const MAX_ORIGINS: usize = 64;
/// 那一份：缓存（落点 · 版本 · 读上限 · 去抖照表），落盘经缓存口（写回器去抖合写 · 正常退出冲刷 · 只在开着写回器的进程落）。
const CACHE: crate::common::own_state::Cached<Store> =
    crate::common::own_state::Cached::of(&relay_route_core::LAST_SEEN_FILE);

/// 内存那一份（按文件一份；头一回碰时从盘上装）：读写都先看它，盘上那一份只是它落下的。
static MEM: std::sync::Mutex<Mem> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// 按文件一份的各台。
type Mem = std::collections::BTreeMap<PathBuf, Map<String, Value>>;

fn mem() -> std::sync::MutexGuard<'static, Mem> {
    MEM.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 判据用：丢掉 `path` 那一份在内存里的样子（同一个进程里模拟「进程新起」，之后照盘上那一份读）。
#[cfg(any(test, feature = "test-support"))]
pub fn forget_in_memory(path: &Path) {
    mem().remove(path);
}

/// 盘上那一份的各台（读不懂 / 不在 / 旧版 ⇒ 空）。
fn on_disk(path: &Path) -> Map<String, Value> {
    match CACHE.doc.read(path) {
        crate::common::own_state::Read::Present(s) => s.origins,
        _ => Map::new(),
    }
}

/// 盘上那一份：各台住 `origins` 底下（顶层还有读写口带的 `version`，台名不和它同一层）。
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Store {
    #[serde(default)]
    origins: Map<String, Value>,
}

/// 记下的一样：那一刻（毫秒）· 记下时的形状指纹 · 应答原样。
pub struct Entry<'a> {
    pub at_ms: u64,
    pub shape: Option<&'a str>,
    pub value: Option<&'a Value>,
}

/// 这台机器上那份文件的路径；家目录解析不出来 ⇒ `None`。
pub fn store_path() -> Option<PathBuf> {
    Some(crate::platform::paths::home_dir()?.join(CACHE.doc.rel))
}

/// 各台那一层：内存里有那一份 ⇒ 它；没有 ⇒ 盘上那一份（读不懂 / 不在 / 旧版 ⇒ 空）。
pub fn load(path: &Path) -> Map<String, Value> {
    if let Some(m) = mem().get(path) {
        return m.clone();
    }
    on_disk(path)
}

/// 一台那一层里的一样（没有时刻 ⇒ 照没记过）。
pub fn entry<'a>(mine: Option<&'a Value>, kind: &str) -> Option<Entry<'a>> {
    let e = mine?.get(kind)?;
    Some(Entry {
        at_ms: e.get("atMs")?.as_u64()?,
        shape: e.get("shape").and_then(Value::as_str),
        value: e.get("value"),
    })
}

/// 一样是这一版（记下时的指纹与 `shape` 相同、严格解得回 `T`）⇒ 解出来；否则 `None`。
pub fn this_version<T: DeserializeOwned + Serialize>(
    e: &Entry<'_>,
    shape: Option<&str>,
) -> Option<T> {
    e.value.filter(|_| e.shape == shape).and_then(strict::<T>)
}

/// 一份应答按回包类型严格收：解成类型、再写回去跟原样逐值比（多一格 · 缺一格 · 类型不对都不收）。
pub fn strict<T: DeserializeOwned + Serialize>(v: &Value) -> Option<T> {
    let r: T = serde_json::from_value(v.clone()).ok()?;
    (serde_json::to_value(&r).ok()? == *v).then_some(r)
}

/// 那份文件所在的那一层（`~/.cc-monitor/cache`）与它本身。没有家目录 ⇒ `io_failed`。
pub fn place(own: &Own) -> Result<(OwnPath, OwnPath), Said> {
    let no_home = |_| Said::new("io_failed", copy_text("beLastSeen.store.noHome", &[]));
    let rel = CACHE.doc.rel;
    let dir = rel.rsplit_once('/').map_or(rel, |(d, _)| d);
    Ok((
        own.at_home(dir).map_err(no_home)?,
        own.at_home(rel).map_err(no_home)?,
    ))
}

/// [`place`] 那两层，目录建好：先 `~/.cc-monitor` 再它底下的缓存目录（建目录只建一层）。
pub fn made_place(own: &Own) -> Result<(OwnPath, OwnPath), Said> {
    let (dir, file) = place(own)?;
    let home = own.home_dir().ok();
    for d in home.iter().chain(std::iter::once(&dir)) {
        own.ensure_dir(d).map_err(|e| {
            Said::new(
                "io_failed",
                crate::common::said::IntoNote::into_note(Said::with_raw(
                    copy_text(
                        "beChore.marks.mkdirFailed",
                        &[
                            ("dir", &d.as_path().display().to_string()),
                            ("why", &copy_core::io_reason(e.kind())),
                        ],
                    ),
                    e,
                )),
            )
        })?;
    }
    Ok((dir, file))
}

/// 改内存那一份（头一回碰时从盘上装）；`edit` 回 `false` ⇒ 没改、不落。改了 ⇒ 交缓存口（`dir` 是那份文件所在那一层）：
/// 落盘归写回器（去抖 · 字节一样不写 · 正常退出冲刷 · 只在开着写回器的进程落；写不成写回器记一笔日志，缓存下一次照记重来）。
pub fn edit(
    own: &Own,
    dir: &OwnPath,
    file: &OwnPath,
    edit: impl FnOnce(&mut Map<String, Value>) -> bool,
) -> Result<(), Said> {
    let path = file.as_path().to_path_buf();
    {
        let mut g = mem();
        let all = g.entry(path.clone()).or_insert_with(|| on_disk(&path));
        if !edit(all) {
            return Ok(());
        }
    }
    CACHE.mark_dirty(own, std::slice::from_ref(dir), file, move || {
        let origins = mem().get(&path)?.clone();
        CACHE.body(&path, &Store { origins }).ok()
    });
    Ok(())
}

/// 记下一样；台数超了先丢最久没更新的那台（按那台各样里最新的时刻）。
pub fn record(
    all: &mut Map<String, Value>,
    origin: String,
    kind: &str,
    value: &Value,
    shape: Option<&str>,
    now_ms: u64,
) {
    let entry = all
        .entry(origin)
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    entry[kind] = json!({"atMs": now_ms, "shape": shape, "value": value});
    while all.len() > MAX_ORIGINS {
        let newest = |m: &Value| {
            m.as_object()
                .into_iter()
                .flat_map(|o| o.values())
                .filter_map(|e| e.get("atMs")?.as_u64())
                .max()
                .unwrap_or(0)
        };
        let Some(oldest) = all
            .iter()
            .min_by_key(|(_, m)| newest(m))
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        all.remove(&oldest);
    }
}
