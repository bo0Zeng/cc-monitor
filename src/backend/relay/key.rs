//! 中转口钥匙的**读盘那一半**〔`INVARIANTS §48.1a` 中转口的钥匙〕：钥匙住哪 · 谁铸 · 怎么落盘。
//! 钥匙的形状与进门三问住中转那一份（`comms_outward::admit`）；本文件只管盘上那一份，读好 / 铸好之后经 `Relay::new` 交给中转。
//!
//! # 钥匙住哪、谁铸
//!
//! - 住址：**中转所在那台机器**的 `$HOME/`[`KEY_FILE_REL`](relay_route_core::KEY_FILE_REL)，出生即只给本人（`creds_core::perm::create_private`，`O_EXCL`）。
//! - 谁铸：**后端**，在中转**绑上口之后**（`listen::prepare`）—— 读回；读不出或形状不对就铸一把新的
//!   （256 位，OS 密码学随机数）、临时文件写满、原子挪过去。只有绑上了口的那一个会写 ⇒ 两个中转抢着铸构造上不存在。
//! - 为什么落盘而不是只在内存：端口是固定常量（monitor `payload::RELAY_PORT`）⇒ 后端重启后老会话手里的 URL
//!   **本来就还有效**；钥匙每次换，一次重启就打断每一条活会话（它们的 env 起会话那一刻就定死了）。
//! - 为什么不照 §48.1 控制口「宿主铸、经 env 交」：远端中转**没有宿主**（它是远端后端起的脱离进程）。
//!   那台后端自己铸 ⇒ 本机远端一形，钥匙一次都不经过 env / argv / 线上帧。
//!
//! # 钥匙怎么到 agent 手里（不在本文件，但本文件的住址是它的另一半）
//!
//! 插哪一把全仓只按地址的路由定（[`KeyKind::for_url`]：`/s/` ⇒ **那一条路由的路由钥匙**（[`route_of`]）· `/t/` ⇒ **只许直通那一把**（[`pass_of`]），
//! 都从根钥匙派生）；那一家的注入格（`agents::Inject`）管地址放进环境变量还是参数，地址只能进参数的那一家走 `/s/` 不插
//! （`accounts::relay::endpoint::key_rides_in_address`：它照号目录里自己的 key 发 `Authorization: Bearer`，门上照真 key 认）。`ccm` 在最终 exec 那一处读这个文件、
//! 插好那一把（经本文件 [`keyed_with_key_on_disk`]）；`--ccm-print` 那一行照字面写同一把（[`route_key_on_disk`] · [`pass_key_on_disk`]），
//! 非得经 shell 的那一趟把插好钥匙的地址经 sh 的环境交、不进 `sh -c` 的参数，别名预览那一帧只出掩码。
//! ⇒ 根钥匙不进任何地址：打印出来的那一行、`tmux send-keys` 的 argv、那一家的 argv 与它自己的日志、shell 历史、线上帧里都没有它。
//! 漏出去的派生钥匙只开得了它那一个范围：只许直通那一把只开 `/t/`（它进门的那一发只在带着池子里一个号的令牌时才换号，否则不代入凭据：`accounts::relay` 的 `may_swap`），路由钥匙只开它自己那一条 `/s/` 路由，见 `comms_outward::door`。
//!
//! # 一把根钥匙，三个范围
//!
//! 盘上只有一份文件（全权那一把，根钥匙；门上照收，地址里不插它）。只许直通那一把与各条 `/s/` 路由的路由钥匙都**不落盘**：
//! 从根钥匙派生（[`pass_of`]：`HMAC-SHA256(根钥匙, "ccm-relay/t")`；[`route_of`]：`HMAC-SHA256(根钥匙, "ccm-relay/s/<家>/<号>")`，
//! 都是 64 位小写十六进制）—— 门上与 `ccm` 插地址用的是同一个函数。漏出去的那一把推不回根钥匙。
//! 两半的相对路径是同一个 const（共享 crate `relay_route_core::KEY_FILE_REL`）。

use crate::platform::fs::Own;
use copy_core::copy_text;
use creds_core::perm::Verdict;
use creds_core::SecretKey;
use std::path::{Path, PathBuf};

/// 钥匙明文在宿主这一侧唯一取出来的地方（`SecretKey` 的具名出口，`creds_store_exits` 数着恰好这一处）：
/// 派生只许直通那一把 · 落盘 · 插进地址 · 交只许直通那一把的串，都经它。门上比对不取明文（[`door_check`]）。
fn plain(k: &SecretKey) -> &str {
    k.expose_for_relay_key()
}

/// 从一个串认一把钥匙：形状不对就不认（空 / 短 / 非小写十六进制都算不对；首尾空白剥掉）。
pub(crate) fn key_from_text(s: &str) -> Option<SecretKey> {
    let t = s.trim();
    relay_route_core::key_shape_ok(t).then(|| SecretKey::new(t))
}

/// 把一把钥匙做成门上要的比对口（`comms_outward::KeyCheck`）：门只问「是不是这一把」，比对定长时间（`SecretKey::matches`）。
pub(crate) fn door_check(k: SecretKey) -> comms_outward::KeyCheck {
    Box::new(move |seg| k.matches(seg))
}

/// 地址里插哪一个范围的钥匙（都从根钥匙派生，根钥匙不进地址）：只许直通（[`pass_of`]）· 那一条路由的路由钥匙（[`route_of`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// 只许直通（`/t/`）。
    Pass,
    /// 那一条 `/s/` 路由的那一把（[`route_of`]）：只开它自己那一条路由。`/s/` 地址插的是它，根钥匙不进地址。
    Route,
}

impl KeyKind {
    /// 一条构造口产物（不带钥匙）该插哪一把：`/s/` ⇒ 那一条路由的路由钥匙；`/t/` ⇒ 只许直通。认不出 ⇒ `None`。
    pub fn for_url(url: &str) -> Option<KeyKind> {
        use relay_route_core::RouteMode;
        if !relay_route_core::base_url_shape_ok(url) {
            return None;
        }
        let rest = url.strip_prefix("http://127.0.0.1:")?;
        let path = &rest[rest.find('/')?..];
        RouteMode::ALL
            .into_iter()
            .find(|m| path.starts_with(m.prefix()))
            .map(|m| match m {
                RouteMode::Substitute => KeyKind::Route,
                RouteMode::Passthrough => KeyKind::Pass,
            })
    }
}

/// 钥匙的熵：32 字节 = 256 位（要求 ≥128 位）。落盘是 64 个小写十六进制字符。
const KEY_BYTES: usize = 32;

/// 派生只许直通那一把时用的标签（换了它，已经发出去的只许直通地址全部作废）。
const PASS_LABEL: &[u8] = b"ccm-relay/t";

/// 只许直通那一把：`HMAC-SHA256(根钥匙, "ccm-relay/t")` 的 64 位小写十六进制。门上与 `ccm` 插地址同一个函数（纯函数）。
pub(crate) fn pass_of(full: &SecretKey) -> SecretKey {
    let k = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, plain(full).as_bytes());
    let tag = ring::hmac::sign(&k, PASS_LABEL);
    key_from_text(&crate::common::digest::to_hex(tag.as_ref()))
        .expect("HMAC-SHA256 的 32 字节写成 64 位小写十六进制，形状恒对")
}

/// 派生路由钥匙时标签的前缀（后接路由那一截 `s/<家>/<号>`；换了它，已经发出去的 `/s/` 地址全部作废）。
const ROUTE_LABEL: &str = "ccm-relay/";

/// 一条目标（以 `/` 开头）那一条 `/s/` 路由那一截：`s/<家>/<号>`（来处段 · 真路径不算）。不是 `/s/` · 段不全 ⇒ `None`。
fn route_of_target(target: &str) -> Option<String> {
    let mut it = target.strip_prefix('/')?.split('/');
    let (mode, agent, account) = (it.next()?, it.next()?, it.next()?);
    let s = relay_route_core::RouteMode::Substitute.prefix();
    (format!("/{mode}/") == s && !agent.is_empty() && !account.is_empty())
        .then(|| format!("{mode}/{agent}/{account}"))
}

/// 路由钥匙：`HMAC-SHA256(根钥匙, "ccm-relay/s/<家>/<号>")` 的 64 位小写十六进制。门上与插地址同一个函数（纯函数）。
pub(crate) fn route_of(full: &SecretKey, route: &str) -> SecretKey {
    let k = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, plain(full).as_bytes());
    let tag = ring::hmac::sign(&k, format!("{ROUTE_LABEL}{route}").as_bytes());
    key_from_text(&crate::common::digest::to_hex(tag.as_ref()))
        .expect("HMAC-SHA256 的 32 字节写成 64 位小写十六进制，形状恒对")
}

/// 门上路由钥匙那一口（`comms_outward::RouteCheck`）：照目标里那一条 `/s/` 路由现派生，比对定长时间。不是 `/s/` ⇒ 不认。
pub(crate) fn route_check(full: SecretKey) -> comms_outward::RouteCheck {
    Box::new(move |seg, rest| {
        route_of_target(rest).is_some_and(|r| route_of(&full, &r).matches(seg))
    })
}

/// 门上那三把的比对口（全权 · 只许直通 · 路由），都从这一把根钥匙来。
pub(crate) fn door_keys(full: SecretKey) -> comms_outward::Keys {
    let for_routes = key_from_text(plain(&full)).expect("根钥匙读进来时形状已核过");
    comms_outward::Keys {
        pass: door_check(pass_of(&full)),
        route: route_check(for_routes),
        full: door_check(full),
    }
}

/// 根钥匙 ⇒ 那个范围的那一把（路由钥匙要那一条路由：`target` 是地址里口之后那一截）。
pub(crate) fn scoped(full: SecretKey, kind: KeyKind, target: &str) -> Option<SecretKey> {
    Some(match kind {
        KeyKind::Pass => pass_of(&full),
        KeyKind::Route => route_of(&full, &route_of_target(target)?),
    })
}

/// 一条构造口产物口之后那一截（`/s/…` · `/t/…`）。
fn target_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("http://127.0.0.1:")?;
    Some(&rest[rest.find('/')?..])
}

/// 这台盘上根钥匙派生出来的那一条 `/s/` 路由的路由钥匙的串（渲那一行时插它）；不是 `/s/` 地址 · 读不到 ⇒ `None`（**只读**）。
pub fn route_key_on_disk(home: &Path, url: &str) -> Option<String> {
    route_key_for_url(&read_key(&key_file(home)?)?, url)
}

/// 这把根钥匙派生出来的、那条 `/s/` 地址那一条路由的路由钥匙的串；不是 `/s/` 地址 ⇒ `None`。
pub(crate) fn route_key_for_url(full: &SecretKey, url: &str) -> Option<String> {
    let route = route_of_target(target_of(url)?)?;
    Some(plain(&route_of(full, &route)).to_string())
}

/// 这台的钥匙文件在 `home` 底下的那一份：分隔符照 `home` 自己的写法拼（[`crate::platform::paths::join_under`]），
/// Windows 上显示出来不混 `/`。
pub fn key_path(home: &Path) -> PathBuf {
    crate::platform::paths::home_join(home, relay_route_core::KEY_FILE_REL)
}

/// 读钥匙那两处用的落点：家说不出（空家）⇒ `None`，不读根上的那一份（判只在 `platform::paths::under_home`）。
fn key_file(home: &Path) -> Option<PathBuf> {
    crate::platform::paths::under_home(Some(home), relay_route_core::KEY_FILE_REL).ok()
}

/// 这台盘上根钥匙派生出来的只许直通那一把（[`pass_of`]）的串；读不到 ⇒ `None`（**只读**）。
pub fn pass_key_on_disk(home: &Path) -> Option<String> {
    read_key(&key_file(home)?).map(|full| plain(&pass_of(&full)).to_string())
}

/// 读回盘上那一把。不在 / 读不动 / 形状不对 ⇒ `None`（**只读**：探针与门都走这里）。
pub(crate) fn read_key(path: &Path) -> Option<SecretKey> {
    let text = |b: Vec<u8>| String::from_utf8(b).map_err(|e| e.to_string().into());
    match DOC.read_with(path, text) {
        crate::common::own_state::Read::Present(s) => key_from_text(&s),
        _ => None,
    }
}

/// 钥匙文件：缓存那一种、不是我们的 JSON（读不出来 ⇒ 当没有、[`ensure_key`] 重铸一把）。照声明表取。
const DOC: crate::common::own_state::Doc<String> =
    crate::common::own_state::Doc::of(&relay_route_core::KEY_FILE);

/// 给一条中转地址（构造口产物）插上这台盘上那条路由要的那一把钥匙（[`KeyKind::for_url`]，**只读**）⇒ agent 进程要的展开形
/// （环境变量里的、参数里的、用户自己贴进设置文件的那一段 —— 那里写不了 `$(cat …)`）。钥匙在这里插、不以裸值出本模块；
/// 钥匙文件不在 / 形状不对 / 地址不是构造口产物 ⇒ `None`。
pub fn keyed_with_key_on_disk(home: &Path, url: &str) -> Option<String> {
    let kind = KeyKind::for_url(url)?;
    let key = scoped(read_key(&key_file(home)?)?, kind, target_of(url)?)?;
    relay_route_core::keyed_base_url(url, plain(&key))
}

/// 读回盘上那一把，连同按读它的那个句柄量到的权限结论（`creds_core::perm`，凭据文件同一套判法）。不在 / 读不动 / 形状不对 ⇒ `None`。
fn read_key_checked(path: &Path) -> Option<(SecretKey, Verdict)> {
    let (f, v) = creds_core::perm::open_checked(path).ok()?;
    let s = std::io::read_to_string(f).ok()?;
    key_from_text(&s).map(|k| (k, v))
}

/// 中转起来时拿钥匙：读回；没有或坏了就铸一把新的落盘（经写句柄，家目录那一根：`~/`[`KEY_FILE_REL`](relay_route_core::KEY_FILE_REL)）。
/// 钥匙文件的权限结论随钥匙交回：宽了照实说、不拒、不自己改（改了不等于没漏，真要换钥匙会打断所有活会话）。
/// **本模块唯一的写口**（只在中转绑上口之后调，`relay/listen.rs`）。
pub(crate) fn ensure_key(own: &Own) -> Result<(SecretKey, Verdict), crate::common::said::Said> {
    let file = own.at_home(DOC.rel)?;
    let dir = own.home_dir()?;
    let path = file.as_path();
    if let Some(got) = read_key_checked(path) {
        return Ok(got);
    }
    // 读 → 铸 → 写整段在那个目录的跨进程锁里（`platform/lock.rs`），锁里再读一次：
    //   两个进程同时发现没钥匙时，只有先拿到锁的那一个铸，后一个读回它那一把。
    // 只建那一层、建的那一下就是 0700。挪到拿锁之前：锁的是这个目录，它得先在。
    own.ensure_dir(&dir).map_err(|e| {
        crate::common::said::Said::with_raw(
            copy_text(
                "reason.fs.writeFailed",
                &[
                    ("path", &dir.as_path().display().to_string()),
                    ("why", &copy_core::io_reason(e.kind())),
                ],
            ),
            &e,
        )
    })?;
    let held = own.lock(&dir)?;
    if let Some(got) = read_key_checked(path) {
        return Ok(got);
    }
    let k = mint()?;
    // 报错里只有路径，**永远没有钥匙本身**。
    own.write(&file, &held, plain(&k).as_bytes())?;
    let verdict = match creds_core::perm::open_checked(path) {
        Ok((_, v)) => v,
        Err(e) => creds_core::perm::open_failed(&e),
    };
    Ok((k, verdict))
}

/// 铸一把：OS 密码学随机数（经 `rustls` 已经带进来的 `ring`，不新增依赖）。
fn mint() -> Result<SecretKey, String> {
    let mut buf = [0u8; KEY_BYTES];
    rustls::crypto::ring::default_provider()
        .secure_random
        .fill(&mut buf)
        .map_err(|_| copy_text("beDoor.key.noRandom", &[]))?;
    key_from_text(&crate::common::digest::to_hex(&buf))
        .ok_or_else(|| copy_text("beDoor.key.noRandom", &[]))
}

// 判据共用的夹具（`TEST_KEY` · `test_key` · `seed_test_home`）住 `test_support`（本包与上层的判据共用）。
#[cfg(test)]
#[path = "../../../tests/backend/relay/key_tests.rs"]
mod key_tests;
