//! 那个号的凭据文件：读 · 续期时的锁 · 整份原子写回；另一手是那个号的 MCP 登录文件（见下面那一段）。只碰这两份文件与那几把锁。
//!
//! **写这份文件只有一处**（[`rewrite`]）：在那一家整份写时拿的那把锁里（`LoginFace::write_lock`）重读盘 → 调用方看此刻的样子
//! 决定写什么（写前比对就在这一步）→ 整份原子写。续期写回经它；那一家自己存盘也拿同一把、也在锁里重读，
//! 所以两边谁都不会拿一份旧的整份盖掉对方刚写进去的那一格。写锁有人持着 ⇒ 当场答 `Busy`，不等。
//!
//! 锁与那个号自己的 claude 用同一套（这样两边不会同时拿同一个刷新令牌去续）：
//! 配置目录里那一把（`<目录>/<inside>`）＋ 配置目录旁边那一把（`<目录><beside>`），都是 `mkdir` 成功即持有、`rmdir` 即放；
//! 放在守卫的 `Drop` 里（`work` panic 或提前返回也放）。已在的锁目录修改时刻早过那一家的门限（`LoginFace::lock_stale_ms`）⇒
//! 持有方已经不在（被杀 / 崩了），删了重拿，收回了哪几把交给 `work` 记进续期那行日志。
//! 拿不到 ⇒ 当场说「正在被别的进程续」，不等（后端零定时器）。另在跨进程锁里做（同一台的几个后端进程之间）：
//! 我方几个后端之间不会两个同时判同一把过期；与那一家自己的进程之间，「判过期 → 删 → 重拿」不是原子的，与 proper-lockfile 自己的做法同一个窗口。

use crate::agents::LoginFace;
use crate::common::said::Said;
use crate::platform::fs::{AccountCreds, CredsLock, Own, RenewLock, Ro};
use copy_core::copy_text;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 读一次凭据文件。三态：不在 / 是个 JSON 对象 / 读不出来或不是 JSON 对象（只给一句原因，不带内容）。
pub(crate) type Read = crate::common::own_state::Read<Map<String, Value>>;

/// 一个号的凭据文件（住那个号的配置目录，那一家登记的文件名）：状态（读不出来就不续、不覆盖；那一家的格式，读上限照表）。
const DOC: crate::common::own_state::Doc<Map<String, Value>> =
    crate::common::own_state::Doc::of(&relay_route_core::ACCOUNT_CREDS_FILE);

pub(crate) fn creds_path(dir: &Path, face: &LoginFace) -> PathBuf {
    dir.join(face.creds_file)
}

pub(crate) fn read(dir: &Path, face: &LoginFace) -> Read {
    read_at(&creds_path(dir, face))
}

/// ★ key 号的 key（唯一一处认法）：那一家账号面声明的那一格（[`crate::agents::KeyStore`]：号目录里哪份 JSON · 顶层哪一格）
/// 是非空串、同一份里登录那一节（`LoginFace::section`）不是对象（缺 · `null`）⇒ 那把 key（一读出就封进秘密类型）；
/// 别的（没有那份文件 · 读不懂 · key 空 · 那一家没声明）⇒ `None`。账号清单认号的种类、换号判接不接得上与备料、中转换上游头都只问这一处。
pub(crate) fn api_key_at(
    file: &Path,
    face: &crate::agents::AccountsFace,
) -> Option<creds_core::SecretKey> {
    let doc = key_doc(file, face)?;
    key_in(&doc, face).map(creds_core::SecretKey::new)
}

/// ★ 这个号的 key 住的那份文件（唯一一处）：号目录 `dir` 里那一份；账号 0（给了它的家 `base_home`）而那份文件在账号面身份表里
/// 登记的原生根是家目录 ⇒ 家目录下那一份（Claude Code 不设 `CLAUDE_CONFIG_DIR` 时读的是 `$HOME/.claude.json`）。那一家没声明 ⇒ `None`。
pub(crate) fn key_file(
    dir: &Path,
    base_home: Option<&Path>,
    face: &crate::agents::AccountsFace,
) -> Option<PathBuf> {
    let store = face.api_key?;
    let home_rooted = face
        .identity
        .iter()
        .any(|(name, root, _)| *name == store.file && *root == crate::agents::IdentityRoot::Home);
    Some(match base_home {
        Some(home) if home_rooted => home.join(store.file),
        _ => dir.join(store.file),
    })
}

/// 账号 0（清单没写号目录）⇒ 它的家（[`key_file`] 照它找那一家真读的那一份）；具名号 ⇒ `None`。「账号 0 ⇒ 用家目录」只这一句。
pub(crate) fn base_of<'a>(
    a: &acct_core::ManifestAccount,
    home: Option<&'a Path>,
) -> Option<&'a Path> {
    a.config_dir.is_none().then_some(home).flatten()
}

/// ★ 一个号 key 的掩码（给人看那一形，`SecretKey::masked`），照号目录里那一家存 key 的那一格读（账号 0 读那一家真读的那一份）；
/// 那一家没有 key 号这一形 · 那一格空 ⇒ `None`。界面上的掩码只问这一处（key 表里不再有 key）。
pub(crate) fn key_masked(
    reg: &[crate::agents::Adapter],
    kind: &str,
    a: &acct_core::ManifestAccount,
    home: Option<&Path>,
) -> Option<String> {
    let face = crate::agents::accounts_face_among(reg, kind)?;
    let dir = account_dir(reg, kind, a, home)?;
    let file = key_file(&dir, base_of(a, home), &face)?;
    api_key_at(&file, &face).map(|k| k.masked())
}

/// ★ 写一个 key 号的 key（唯一一处写法）：那一家存 key 的那份文件（`file`，[`key_file`] 答的那一份）里只改两格 ——
/// key 那一格 ＋ 首启那一格（那一家声明了才写，写 `true`）；别的键原样留着，整份原子写、只本人可读。
/// 那一家自己选 key 登录写的是同一格 ⇒ 在哪登都是同一形。已经是这样 ⇒ 不写；那份文件读不懂 ⇒ 拒、一个字节不写；
/// 那一家没声明 key 那一格 · 写锁有人持着 ⇒ 拒。
pub(crate) fn put_api_key(
    own: &Own,
    file: &Path,
    face: &crate::agents::AccountsFace,
    key: &creds_core::SecretKey,
) -> Result<(), Said> {
    let unsupported = || Said::new("unsupported", copy_text("beOauthStore.apiKey.noCell", &[]));
    let (Some(store), Some(login)) = (face.api_key, face.login) else {
        return Err(unsupported());
    };
    let (Some(dir), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str())) else {
        return Err(unsupported());
    };
    // 那份文件正是登录那一份（Codex 的 `auth.json`）⇒ 拿那一家整份写它时拿的那把写锁。
    let write = (store.file == login.creds_file)
        .then_some(login.write_lock)
        .flatten()
        .map(|w| match w {
            crate::agents::WriteLock::Mkdir(n) => (n, crate::platform::fs::WriteLockForm::Dir),
            crate::agents::WriteLock::File(n) => (n, crate::platform::fs::WriteLockForm::File),
        });
    let creds = own.account_creds(dir, name, None, None, write)?;
    let held = creds.lock()?;
    let done = rewrite(&creds, &login, &held, |now| {
        let current = match now {
            crate::common::own_state::Read::Present(m) => m,
            crate::common::own_state::Read::Absent => Map::new(),
            // 凭据文件那一档的读上限放不下（`.claude.json` 可以很大）⇒ 照那一家声明的读上限再读一次；还是读不懂 ⇒ 拒。
            crate::common::own_state::Read::Unreadable(why) => match key_doc(file, face) {
                Some(m) => m,
                None => return (None, Err(why)),
            },
        };
        let mut want = creds_core::store::merge_secret(&current, store.cell, key);
        if let Some(cell) = store.onboarded {
            want.insert(cell.to_string(), Value::Bool(true));
        }
        ((want != current).then_some(want), Ok(()))
    })?;
    match done {
        Locked::Held(r) => r,
        Locked::Busy => Err(Said::new(
            "busy",
            copy_text("beOauthStore.apiKey.busy", &[]),
        )),
    }
}

/// 那一家存 key 的那份文件读成 JSON 对象（照它声明的读上限）；不在 · 读不了 · 不是对象 ⇒ `None`。
fn key_doc(path: &Path, face: &crate::agents::AccountsFace) -> Option<Map<String, Value>> {
    match Ro::read_json(path, face.api_key?.cap).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

/// 那一份里 key 的那一格（认法只这一处，[`api_key_at`] · [`holds_key_at`] 都经它）。
fn key_in<'a>(doc: &'a Map<String, Value>, face: &crate::agents::AccountsFace) -> Option<&'a str> {
    let store = face.api_key?;
    if face
        .login
        .is_some_and(|l| doc.get(l.section).is_some_and(Value::is_object))
    {
        return None;
    }
    doc.get(store.cell)
        .and_then(Value::as_str)
        .filter(|k| !k.is_empty())
}

/// 那份文件的戳：（改动时刻, 字节数）。
type Stamp = (std::time::SystemTime, u64);

/// 进程里记着的「这份文件里有没有 key」，照读那一刻的戳。
static HOLDS: std::sync::Mutex<std::collections::BTreeMap<PathBuf, (Stamp, bool)>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// ★ 那一份文件（[`key_file`] 答的那一份）里有没有 key：认法同 [`api_key_at`]，只答是不是、不解出 key。照那份文件的戳记在进程里，戳没变不重读
/// （中转每一发都问；号多时不每发读每个号的文件）。文件不在 · 戳读不出 ⇒ 不是。
pub(crate) fn holds_key_at(path: &Path, face: &crate::agents::AccountsFace) -> bool {
    if face.api_key.is_none() {
        return false;
    }
    let path = path.to_path_buf();
    let Some(stamp) = Ro::metadata(&path)
        .ok()
        .and_then(|m| Some((m.modified().ok()?, m.len())))
    else {
        return false;
    };
    let mut seen = HOLDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, held)) = seen.get(&path) {
        if *s == stamp {
            return *held;
        }
    }
    let held = key_doc(&path, face).is_some_and(|doc| key_in(&doc, face).is_some());
    seen.insert(path, (stamp, held));
    held
}

/// 订阅号的长期令牌住号目录里的这一份（名字住 [`crate::agents::LONG_TOKEN_FILE`]）。
/// 中转换号那一发（[`super::access_token`]）· 接不接得上（`relay::rotate` 的 `sub_login`）· 起会话注入那一下都只经 [`long_token`] 认它。
pub(crate) use crate::agents::LONG_TOKEN_FILE;

/// 长期令牌那份文件的读上限（一行令牌；超了当读不出）。
const LONG_TOKEN_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 64 * 1024,
    over: cap_core::Over::Reject,
};

/// ★ 号目录 `dir` 里的长期令牌（唯一一处认法）：不在 ⇒ `Absent`（照旧走短期凭据）；读得出、去掉首尾空白非空 ⇒ `Present`
/// （一读出就封进秘密类型）；读不出 · 不是 UTF-8 · 去完是空的 ⇒ `Unreadable`（一句原因带路径，不带内容）——
/// 不当成没有、不退回短期凭据：用户放了令牌却悄悄走了另一份，症状是一条查不出来的「要重新登录」。
pub(crate) fn long_token(dir: &Path) -> crate::common::own_state::Read<creds_core::SecretKey> {
    use crate::common::own_state::Read as R;
    let path = dir.join(LONG_TOKEN_FILE);
    if matches!(Ro::metadata(&path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return R::Absent;
    }
    let at = |e: Said| {
        e.wrap(|why| {
            copy_text(
                "reason.fs.readFailed",
                &[("path", &path.display().to_string()), ("why", why)],
            )
        })
    };
    match Ro::read_string_capped(&path, LONG_TOKEN_CAP) {
        Ok(s) if s.trim().is_empty() => {
            R::Unreadable(at(Said::from(copy_text("reason.content.unparsable", &[]))))
        }
        Ok(s) => R::Present(creds_core::SecretKey::new(s.trim().to_string())),
        Err(e) => R::Unreadable(at(e)),
    }
}

/// 一个号在 `kind` 那一家（问的那一家，账号 0 哪一家都算）的号目录：清单写了号目录 ⇒ 它；账号 0 ⇒ 那一家账号面的共享根
/// 照家 `home` 推（家说不出 · 那一家没有账号面 ⇒ 没有）。号目录在哪只这一处答；清单的 `sharedStore` 不拿来认号目录。
pub(crate) fn account_dir(
    reg: &[crate::agents::Adapter],
    kind: &str,
    a: &acct_core::ManifestAccount,
    home: Option<&Path>,
) -> Option<PathBuf> {
    match a.config_dir.as_deref() {
        Some(d) => Some(PathBuf::from(d)),
        None => Some((crate::agents::accounts_face_among(reg, kind)?.shared_root)(home?)),
    }
}

/// [`kind_of`] 的答。
pub(crate) struct KindSaid {
    /// 号目录（[`account_dir`]）。
    pub(crate) dir: Option<PathBuf>,
    /// 号目录里只放 key（[`holds_key_at`]）。
    pub(crate) dir_key: bool,
    /// 鉴权种类（`acct_core::AUTH_KINDS` 之一）：清单那一格 · key 表那一行 · 目录 key 号三样并起来的。
    pub(crate) auth_kind: &'static str,
    /// 按量号（`auth_kind` 是 `AUTH_KIND_API_KEY`）。
    pub(crate) key: bool,
}

/// ★ 号目录在哪 · 是不是目录 key 号 · 是不是按量号（唯一一处）：问的那一家 `kind` · 家 `home` ·
/// 「这台 key 表里有没有它那一行」`in_table` 都由调用方交。三样并起来只经 `acct_core::auth_kind_with_apikey_table`。
pub(crate) fn kind_of(
    reg: &[crate::agents::Adapter],
    kind: &str,
    a: &acct_core::ManifestAccount,
    home: Option<&Path>,
    in_table: bool,
) -> KindSaid {
    let dir = account_dir(reg, kind, a, home);
    // 先问 key 表：表里有这一行 ⇒ 第三方端点的 key 表号（key 也住号目录，上游 · 鉴权式照那一行），不当官方端点的目录 key 号算。
    // 账号库里写明是订阅号 ⇒ 照订阅号认，号目录里残留的那一格不改认（照账号库，不照文件猜）。
    let said_sub = a.auth_kind.as_deref() == Some(acct_core::AUTH_KIND_SUBSCRIPTION);
    let dir_key = !in_table
        && !said_sub
        && crate::agents::accounts_face_among(reg, kind)
            .zip(dir.as_deref())
            .and_then(|(f, d)| Some((key_file(d, base_of(a, home), &f)?, f)))
            .is_some_and(|(file, f)| holds_key_at(&file, &f));
    let auth_kind = acct_core::auth_kind_with_apikey_table(
        acct_core::auth_kind_from_manifest(a.auth_kind.as_deref()),
        in_table || dir_key,
    );
    KindSaid {
        dir,
        dir_key,
        auth_kind,
        key: auth_kind == acct_core::AUTH_KIND_API_KEY,
    }
}

fn read_at(path: &Path) -> Read {
    DOC.read_with(path, |b| match serde_json::from_slice::<Value>(&b) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Err(copy_text("beOauthStore.read.notJson", &[]).into()),
        // 解析错误的文本可能带着原文片段 ⇒ 只说「不是 JSON」。
        Err(_) => Err(copy_text("beOauthStore.read.notJson", &[]).into()),
    })
}

/// 持着续期锁时调 `work`；锁有人持着 ⇒ `Err(Busy)`，一把都不留。
pub(crate) enum Locked<T> {
    Held(T),
    Busy,
}

/// 拿锁时当无主收回的那几把（「里面那把」/「旁边那把」），交给 `work`。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Reclaimed(pub(crate) Vec<&'static str>);

/// 这个号的凭据窄句柄（从写句柄铸；能写的只有那份凭据文件与那两把续期锁目录）。
pub(crate) fn creds_of(own: &Own, dir: &Path, face: &LoginFace) -> Result<AccountCreds, Said> {
    use crate::agents::WriteLock;
    use crate::platform::fs::WriteLockForm;
    own.account_creds(
        dir,
        face.creds_file,
        face.lock_inside,
        face.lock_beside,
        face.write_lock.map(|w| match w {
            WriteLock::Mkdir(n) => (n, WriteLockForm::Dir),
            WriteLock::File(n) => (n, WriteLockForm::File),
        }),
    )
}

/// 在续期锁里做一件事：跨进程锁（配置目录）→ 里面那一把 → 旁边那一把（各自登记了才拿）→ `work`（收那把跨进程锁，写回要它）→ 守卫倒序放掉。
pub(crate) fn with_refresh_lock<T>(
    creds: &AccountCreds,
    face: &LoginFace,
    work: impl FnOnce(&Reclaimed, &CredsLock) -> T,
) -> Result<Locked<T>, Said> {
    let held = creds.lock()?;
    let stale = face.lock_stale_ms;
    let mut reclaimed = Reclaimed::default();
    let mut holds = Holds(Vec::new());
    for (which, name) in [
        (RenewLock::Inside, "里面那把"),
        (RenewLock::Beside, "旁边那把"),
    ] {
        // 那一家没登记这一把（续期不拿锁的家）⇒ 不拿、不建。
        if creds.lock_path(&which).is_none() {
            continue;
        }
        match take(creds, which, stale, Some((name, &mut reclaimed)))? {
            Some(g) => holds.0.push(g),
            None => return Ok(Locked::Busy),
        }
    }
    Ok(Locked::Held(work(&reclaimed, &held)))
}

/// 持着的那几把续期锁（后拿的先放：落地时倒序一把把放，正常返回 · 提前返回 · panic 都走这里）。
struct Holds<'a>(Vec<Hold<'a>>);

impl Drop for Holds<'_> {
    fn drop(&mut self) {
        while self.0.pop().is_some() {}
    }
}

// ───────────────────────── MCP 登录那份文件（`AccountsFace::mcp_logins`） ─────────────────────────
//
// 与订阅号凭据分开的一手：文件名 · 格式 · 锁都照那一家的 `McpLogins` 声明（可以与凭据同一份文件，也可以另一份）。
// **写这份文件只有一处**（[`rewrite_login`]）：配置目录的跨进程锁 → 声明的那几把锁依次拿 → 重读盘 → 调用方看此刻的原文
// 决定写什么（写前比对就在这一步）→ 整份原子写 → 倒序放锁。任一把有人持着 ⇒ `Busy`，一个字节不写。

/// 一个号那份 MCP 登录文件：原文 ＋ 读出的各条（键 → 一条）。
#[derive(Clone, PartialEq)]
pub(crate) struct LoginsText {
    pub(crate) text: String,
    pub(crate) entries: Map<String, Value>,
}

/// 原文与各条里都是令牌：`{:?}` 只印原文几个字节 · 键名与条数，不印值。
impl std::fmt::Debug for LoginsText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginsText")
            .field("text_bytes", &self.text.len())
            .field("keys", &self.entries.keys().collect::<Vec<_>>())
            .field("entries", &self.entries.len())
            .finish()
    }
}

/// MCP 登录文件（读上限同凭据文件那一类：同一类登录小文件）。
const LOGINS_DOC: crate::common::own_state::Doc<LoginsText> =
    crate::common::own_state::Doc::of(&relay_route_core::ACCOUNT_CREDS_FILE);

/// 读一个号那份 MCP 登录文件。三态：不在 / 读得懂 / 读不出来或那一家读不懂（只给一句原因，不带内容）。
pub(crate) fn read_logins(
    dir: &Path,
    logins: &crate::agents::McpLogins,
) -> crate::common::own_state::Read<LoginsText> {
    read_logins_at(&dir.join(logins.file), logins)
}

fn read_logins_at(
    path: &Path,
    logins: &crate::agents::McpLogins,
) -> crate::common::own_state::Read<LoginsText> {
    LOGINS_DOC.read_with(path, |b| {
        let text = String::from_utf8(b)
            .map_err(|_| Said::from(copy_text("reason.content.unparsable", &[])))?;
        let entries = (logins.read)(&text).map_err(Said::from)?;
        Ok(LoginsText { text, entries })
    })
}

/// 持着的一把 MCP 登录锁（铸时登记的第几把；落地即放：`mkdir` 那一形删锁目录，文件锁那一形关描述符）。
enum LoginHold<'a> {
    Dir(&'a crate::platform::fs::McpLoginsFile, usize),
    File(#[expect(dead_code, reason = "只为持着：落地即放")] crate::platform::fs::FileLockHeld),
}

impl Drop for LoginHold<'_> {
    /// 放不掉要留一行日志：那把锁会一直挡着那个号自己写这份文件，直到它过期被收回。
    fn drop(&mut self) {
        if let LoginHold::Dir(f, i) = self {
            if let Err(e) = f.drop_dir_lock(*i) {
                tracing::warn!("[oauth] {}: {e}", login_lock_shown(f, *i));
            }
        }
    }
}

/// 持着的那一串（后拿的先放：落地时倒序一把把放，正常返回 · 提前返回 · panic 都走这里）。
struct LoginHolds<'a>(Vec<LoginHold<'a>>);

impl Drop for LoginHolds<'_> {
    fn drop(&mut self) {
        while self.0.pop().is_some() {}
    }
}

fn login_lock_shown(f: &crate::platform::fs::McpLoginsFile, i: usize) -> String {
    f.lock_at(i)
        .map(|(p, _)| p.display().to_string())
        .unwrap_or_default()
}

/// 拿一把 MCP 登录锁时出了错（不是「别人持着」）。
fn login_lock_failed(f: &crate::platform::fs::McpLoginsFile, i: usize, e: &std::io::Error) -> Said {
    lock_failed_at(&login_lock_shown(f, i), e)
}

/// 写一条 MCP 登录（`key`）：在那一家声明的锁里（[`crate::agents::McpLogins::lock`]，依次拿）重读盘 → `edit` 看此刻的样子，
/// 回 `(Some(新原文), r)` ⇒ 整份原子写；`(None, r)` ⇒ 不写 → 倒序放锁。任一把有人持着 ⇒ `Busy`（一个字节不写）：
/// 那一家写完会再来一个文件事件，到时再同步。
pub(crate) fn rewrite_login<T>(
    own: &Own,
    dir: &Path,
    logins: &crate::agents::McpLogins,
    key: &str,
    edit: impl FnOnce(crate::common::own_state::Read<LoginsText>) -> (Option<String>, T),
) -> Result<Locked<T>, Said> {
    use crate::agents::McpLoginLock;
    use crate::platform::fs::LoginLockForm;
    // 这一下要拿的那几把（名字照声明算好、铸进句柄；句柄只碰这几处）· 各自的过期门限（文件锁那一形不看）。
    let plan: Vec<(String, LoginLockForm, u64)> = logins
        .lock
        .iter()
        .map(|l| match *l {
            McpLoginLock::WholeMkdir { name, stale_ms } => {
                (name.to_string(), LoginLockForm::Dir, stale_ms)
            }
            McpLoginLock::EntryMkdir { name, stale_ms } => {
                (name(key), LoginLockForm::Dir, stale_ms)
            }
            McpLoginLock::EntryFile { name } => (name(key), LoginLockForm::File, 0),
            McpLoginLock::WholeFile { name } => (name.to_string(), LoginLockForm::File, 0),
        })
        .collect();
    let names: Vec<(String, LoginLockForm)> =
        plan.iter().map(|(n, f, _)| (n.clone(), *f)).collect();
    let f = own.mcp_logins_file(dir, logins.file, &names)?;
    let held = f.lock()?;
    let mut holds = LoginHolds(Vec::new());
    for (i, (_, form, stale_ms)) in plan.iter().enumerate() {
        let got = match form {
            LoginLockForm::Dir => take_mkdir(
                f.lock_at(i).map(|(p, _)| p.to_path_buf()),
                *stale_ms,
                || f.make_dir_lock(i).map_err(|e| login_lock_failed(&f, i, &e)),
                || f.drop_dir_lock(i),
            )?
            .map(|_| LoginHold::Dir(&f, i)),
            LoginLockForm::File => f
                .try_file_lock(i)
                .map_err(|e| login_lock_failed(&f, i, &e))?
                .map(LoginHold::File),
        };
        match got {
            Some(h) => holds.0.push(h),
            None => return Ok(Locked::Busy),
        }
    }
    let (text, r) = edit(read_logins_at(f.file(), logins));
    if let Some(t) = text {
        f.write(&held, t.as_bytes())?;
    }
    Ok(Locked::Held(r))
}

/// 在那一家的整份写锁里改这份凭据文件（见模块头注）：拿写锁（登记了的话）→ 重读盘 → `edit` 看此刻的样子，
/// 回 `(Some(新的整份), r)` ⇒ 整份原子写；`(None, r)` ⇒ 不写 → 放锁。写锁有人持着 ⇒ `Busy`（一个字节不写）。
/// `held` 是配置目录那把跨进程锁（续期锁里拿到的那一把）。
pub(crate) fn rewrite<T>(
    creds: &AccountCreds,
    face: &LoginFace,
    held: &CredsLock,
    edit: impl FnOnce(Read) -> (Option<Map<String, Value>>, T),
) -> Result<Locked<T>, Said> {
    let _write = match creds.write_lock_form() {
        None => None,
        Some(crate::platform::fs::WriteLockForm::Dir) => {
            match take(creds, RenewLock::Write, face.write_lock_stale_ms, None)? {
                Some(g) => Some(WriteHold::Dir(g)),
                None => return Ok(Locked::Busy),
            }
        }
        Some(crate::platform::fs::WriteLockForm::File) => match creds.try_file_lock() {
            Ok(Some(g)) => Some(WriteHold::File(g)),
            Ok(None) => return Ok(Locked::Busy),
            Err(e) => return Err(lock_failed(creds, &RenewLock::Write, &e)),
        },
    };
    let (doc, r) = edit(read_at(creds.file()));
    if let Some(doc) = doc {
        write_doc(creds, held, &doc)?;
    }
    Ok(Locked::Held(r))
}

/// 持着的那把整份写锁（两形各自落地即放）。
enum WriteHold<'a> {
    Dir(#[expect(dead_code, reason = "只为持着：落地即放")] Hold<'a>),
    File(#[expect(dead_code, reason = "只为持着：落地即放")] crate::platform::fs::FileLockHeld),
}

/// 持着的一把 `mkdir` 锁：守卫离开作用域就放（正常返回 · 提前返回 · panic 都走这里）。
struct Hold<'a>(&'a AccountCreds, RenewLock);

impl Drop for Hold<'_> {
    /// 放不掉要留一行日志：那把锁会一直挡着那个号自己的 claude 续期 / 存盘，直到它过期被收回。
    fn drop(&mut self) {
        if let Err(e) = self.0.drop_lock(&self.1) {
            let shown = self
                .0
                .lock_path(&self.1)
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            tracing::warn!("[oauth] {shown}: {e}");
        }
    }
}

/// 拿一把 `mkdir` 锁：建成 ⇒ 持有；已在而修改时刻早过 `stale_ms` 毫秒 ⇒ 删了重拿（给了 `reclaimed` 就把那个名字记进去）；
/// 否则别人持着 ⇒ `None`。
fn take<'a>(
    creds: &'a AccountCreds,
    which: RenewLock,
    stale_ms: u64,
    reclaimed: Option<(&'static str, &mut Reclaimed)>,
) -> Result<Option<Hold<'a>>, Said> {
    let got = take_mkdir(
        creds.lock_path(&which),
        stale_ms,
        || {
            creds
                .make_lock(&which)
                .map_err(|e| lock_failed(creds, &which, &e))
        },
        || creds.drop_lock(&which),
    )?;
    match got {
        None => Ok(None),
        Some(was_stale) => {
            if let (true, Some((name, r))) = (was_stale, reclaimed) {
                r.0.push(name);
            }
            Ok(Some(Hold(creds, which)))
        }
    }
}

/// 拿一把 `mkdir` 锁的本体（凭据那几把 · MCP 登录那几把都经这一处）：建成 ⇒ `Some(false)`；
/// 已在而修改时刻（`path`）早过 `stale_ms` 毫秒 ⇒ 当无主收回（删了重建）⇒ `Some(true)`；否则别人持着 ⇒ `None`。
fn take_mkdir(
    path: Option<PathBuf>,
    stale_ms: u64,
    make: impl Fn() -> Result<bool, Said>,
    drop: impl FnOnce() -> std::io::Result<()>,
) -> Result<Option<bool>, Said> {
    #[expect(
        clippy::disallowed_methods,
        reason = "mkdir 锁的过期门限（续期锁 `LoginFace::lock_stale_ms` · 整份写锁 `write_lock_stale_ms` · MCP 登录那几把 `McpLoginLock::*Mkdir.stale_ms`）"
    )]
    let stale = Duration::from_millis(stale_ms);
    if make()? {
        return Ok(Some(false));
    }
    let age = path
        .and_then(|p| Ro::metadata(&p).and_then(|m| m.modified()).ok())
        .and_then(|t| crate::common::time::now().duration_since(t).ok());
    if !age.is_some_and(|a| a > stale) || drop().is_err() || !make()? {
        return Ok(None);
    }
    Ok(Some(true))
}

/// 拿那一把锁时出了错（不是「别人持着」）：那一句带锁的落点与原因词，原话跟着。
fn lock_failed(creds: &AccountCreds, which: &RenewLock, e: &std::io::Error) -> Said {
    lock_failed_at(
        &creds
            .lock_path(which)
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        e,
    )
}

/// 拿一把锁出了错的那一句（落点 ＋ 原因词，原话跟着）。
fn lock_failed_at(shown: &str, e: &std::io::Error) -> Said {
    Said::with_raw(
        copy_text(
            "beOauthStore.lock.failed",
            &[("path", shown), ("why", &copy_core::io_reason(e.kind()))],
        ),
        e,
    )
}

/// 整份原子写（只经 [`rewrite`]：`held` 是那把跨进程锁；出生即只给本人 → 写满 → 原子挪过去）。
fn write_doc(creds: &AccountCreds, held: &CredsLock, doc: &Map<String, Value>) -> Result<(), Said> {
    let body = serde_json::to_vec(&Value::Object(doc.clone())).map_err(|e| {
        Said::with_raw(
            copy_text(
                "beOwnState.write.encodeFailed",
                &[("path", &creds.file().display().to_string())],
            ),
            e,
        )
    })?;
    creds.write(held, &body)
}
