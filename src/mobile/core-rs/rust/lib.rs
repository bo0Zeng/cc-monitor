//! **手机嵌的 Rust 核心**（`libmobcore.so`）：只有 FFI 外壳。拨号 · 鉴权 · 复用 · 用法是后端同一份拨号核心（`ssh-dial`）。
//!
//! 边界是**手写 JNI、窄口、走消息**：一条链路就是拨号核心那一条（上行字节 → 下行阶段行 ＋ ack ＋ 字节），
//! Kotlin 只开 · 送 · 改窗口 · 关；分块传（`transfer.rs`）交的是文件描述符；回调三个：下行字节 · Keystore 签名 · 常驻流交的事（`Core.Sink`）。
//! 常驻流（重连 · 握手 · 版本门 · 在看名单 · 一问一答）整条在 `resident-client`（桌面同一份），宿主住 [`resident`]。
//! 不用 UniFFI / JNA（运行时多一份 JNA、两 ABI 多 2.2 MB，量过）。
//!
//! 进程里一份 tokio 多线程运行时（两个 worker，第一次用时建）；JNI 口不阻塞，只有 `searchAll` · `needsAll` 在调用方那条线程上
//! 等到各台都有结局才回（Kotlin 不在主线程上调）。Keystore 签名在阻塞线程上跑，不占那两个 worker。每个口在边界上接住 panic
//! （`panic = "unwind"`：嵌在 App 进程里，panic 不许 abort 整个 App）：Kotlin 声明成非空 `String` 的口兜底回空串（只经 `guarded_text`），
//! 声明成 `String?` 的回 null。

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::{JNIEnv, JavaVM};
use ssh_dial::env::{Credential, Env, ExternalSigner, Facts, HostKeys, KeySource};
use ssh_dial::sftp::WriteRules;
use ssh_dial::Said;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

pub mod attach;
pub mod batch;
mod busy;
pub mod column;
mod config_text;
mod copy;
mod host_keys;
pub mod install;
mod key_line;
mod keys;
mod listing;
pub mod menu;
pub mod outbox;
pub mod record;
pub mod resident;
pub mod stream;
pub mod transfer;

/// JNI 一个口：导出只按 `Core` 起名、Kotlin 只有 `Core.kt` 认识这份 `.so`。
#[cfg(test)]
#[path = "../../../../tests/mobile/core-rs/jni_surface_tests.rs"]
mod jni_surface_tests;

// ═══ 进程里的几样 ═══════════════════════════════════════════════════════════════

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("mobcore")
            .enable_all()
            .build()
            .expect("建不起 tokio 运行时")
    })
}

/// Kotlin 那一侧（`Core.Sink` 的实现）：JVM ＋ 那个对象的全局引用（工作线程上找不到 App 的类，只能按对象调方法）。
struct Sink {
    vm: JavaVM,
    obj: GlobalRef,
}

static SINK: OnceLock<Sink> = OnceLock::new();

impl Sink {
    /// 在当前线程上（必要时挂上 JVM）调一下；Kotlin 抛了就清掉、按「没答」算。
    fn call<T>(
        &self,
        f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
    ) -> Option<T> {
        let mut env = self.vm.attach_current_thread_as_daemon().ok()?;
        let r = f(&mut env, self.obj.as_obj());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return None;
        }
        r.ok()
    }

    /// 一条链路的下行字节（`None` ⇒ 这条链路收工了）。
    fn data(&self, handle: i64, bytes: Option<&[u8]>) {
        self.call(|env, obj| {
            let arr = match bytes {
                Some(b) => JObject::from(env.byte_array_from_slice(b)?),
                None => JObject::null(),
            };
            env.call_method(
                obj,
                "data",
                "(J[B)V",
                &[JValue::Long(handle), JValue::Object(&arr)],
            )?;
            Ok(())
        });
    }
}

impl Sink {
    /// 一台常驻流交的事（`resident.rs`）：`(那台的编号, 种类, 文本)`。
    fn resident(&self, handle: i64, kind: &str, body: &str) {
        self.call(|env, obj| {
            let k = env.new_string(kind)?;
            let b = env.new_string(body)?;
            env.call_method(
                obj,
                "resident",
                "(JLjava/lang/String;Ljava/lang/String;)V",
                &[JValue::Long(handle), JValue::Object(&k), JValue::Object(&b)],
            )?;
            Ok(())
        });
    }
}

fn on_resident() -> resident::OnEvent {
    Arc::new(|h, kind, body| {
        if let Some(s) = sink() {
            s.resident(h, kind, &body);
        }
    })
}

fn sink() -> Option<&'static Sink> {
    SINK.get()
}

// ═══ 宿主那一套：钥匙 · host key · 详情 · 写的规矩 ══════════════════════════════════

/// Kotlin 交进来的一样钥匙。同样的一把只存一份（按内容认）；拨号请求的 `key_path` 写它的编号。
#[derive(PartialEq)]
enum Key {
    Pem(String, Option<String>),
    Password(String),
    Keystore(String, russh::keys::PublicKey),
}

/// 表里一格：那把钥匙 ＋ 握着它的连接身份有几份（Kotlin 每份身份交进来一次 · 跟着换一条时多握一次 · 收掉时放一次）。
struct Held {
    key: Key,
    holders: usize,
}

fn keys() -> &'static Mutex<HashMap<String, Held>> {
    static K: OnceLock<Mutex<HashMap<String, Held>>> = OnceLock::new();
    K.get_or_init(Default::default)
}

/// 交进一把钥匙、握一份，回它的编号：同样的那一把已在表里 ⇒ 同一个编号、多握一份。
fn put_key(key: Key) -> String {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    let mut table = keys().lock().unwrap_or_else(|e| e.into_inner());
    if let Some((id, held)) = table.iter_mut().find(|(_, h)| h.key == key) {
        held.holders += 1;
        return id.clone();
    }
    let id = format!("k{}", NEXT.fetch_add(1, Ordering::Relaxed));
    table.insert(id.clone(), Held { key, holders: 1 });
    id
}

/// 多握一份 / 放掉一份；放掉的是最后一份 ⇒ 那把钥匙从表里删掉。编号不在表里 ⇒ `false`。
fn hold_key(id: &str, holding: bool) -> bool {
    let mut table = keys().lock().unwrap_or_else(|e| e.into_inner());
    let Some(held) = table.get_mut(id) else {
        return false;
    };
    if holding {
        held.holders += 1;
    } else {
        held.holders -= 1;
        if held.holders == 0 {
            table.remove(id);
        }
    }
    true
}

/// 编号 `id` 那一样是不是密码（机器条「用密码登录」那一行照它：[`deploy::machine::mark_signed_in`]）；不在表里 ⇒ 不是。
pub(crate) fn is_password(id: &str) -> bool {
    let table = keys().lock().unwrap_or_else(|e| e.into_inner());
    matches!(table.get(id).map(|h| &h.key), Some(Key::Password(_)))
}

struct PhoneKeys;

impl KeySource for PhoneKeys {
    fn credential(&self, key: &str) -> Result<Credential, Said> {
        let table = keys().lock().unwrap_or_else(|e| e.into_inner());
        match table.get(key).map(|h| &h.key) {
            Some(Key::Pem(pem, pass)) => ssh_dial::env::key_from_pem(key, pem, pass.as_deref()),
            Some(Key::Password(p)) => Ok(Credential::Password(p.clone())),
            Some(Key::Keystore(alias, public)) => {
                Ok(Credential::Signer(Arc::new(KeystoreSigner {
                    alias: alias.clone(),
                    public: public.clone(),
                })))
            }
            None => Err(ssh_dial::env::key_unreadable(key).into()),
        }
    }
}

/// Android Keystore 里不可导出的 P-256：签名回调进 Kotlin（`Sink.sign`，回 DER；换成 SSH 的格式是拨号核心的事）。
struct KeystoreSigner {
    alias: String,
    public: russh::keys::PublicKey,
}

impl ExternalSigner for KeystoreSigner {
    fn public_key(&self) -> russh::keys::PublicKey {
        self.public.clone()
    }

    fn sign(&self, data: Vec<u8>) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, Said>> + Send>> {
        let alias = self.alias.clone();
        sign_off_worker(move || {
            sink().and_then(|s| {
                s.call(|env, obj| {
                    let a = env.new_string(&alias)?;
                    let d = env.byte_array_from_slice(&data)?;
                    let r = env
                        .call_method(
                            obj,
                            "sign",
                            "(Ljava/lang/String;[B)[B",
                            &[JValue::Object(&a), JValue::Object(&d)],
                        )?
                        .l()?;
                    if r.is_null() {
                        return Ok(None);
                    }
                    Ok(Some(env.convert_byte_array(JByteArray::from(r))?))
                })
                .flatten()
            })
        })
    }
}

/// 签名那一下（`call`：调 Kotlin 的 `Sink.sign`，回 DER；`None` ＝ 没签成）包成拨号核心等的那个 future：
/// await 了才调，在阻塞线程上跑（StrongBox · 要用户认证的钥匙可能等很久，不占核心那两条工作线程）。
fn sign_off_worker(
    call: impl FnOnce() -> Option<Vec<u8>> + Send + 'static,
) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, Said>> + Send>> {
    Box::pin(async move {
        tokio::task::spawn_blocking(call)
            .await
            .ok()
            .flatten()
            .ok_or_else(|| Said::from(copy_core::copy_text("beConnect.auth.keyFailed", &[])))
    })
}

/// 主机钥匙那份库（[`host_keys`]）：装核心时 Kotlin 交的那个路径，一个进程一份。
static BOOK: OnceLock<host_keys::PhoneHostKeys> = OnceLock::new();

/// 拨号核心认的那一口：转给 [`BOOK`]（还没装 ⇒ 一把都没有、记了也不留）。
struct Book;

impl HostKeys for Book {
    fn read(&self) -> Result<String, Said> {
        BOOK.get()
            .map_or(Ok(String::new()), host_keys::PhoneHostKeys::read)
    }

    fn rewrite(&self, edit: &mut dyn FnMut(&str) -> Option<String>) -> Result<(), Said> {
        BOOK.get().map_or(Ok(()), |b| b.rewrite(edit))
    }
}

/// 详情只写命令 · 码 · 原话（手机屏上「复制详情」用）；钟是这台手机的。
struct PhoneFacts;

impl Facts for PhoneFacts {
    fn detail(&self, cmd: &str, code: Option<&str>, raw: Option<&str>) -> String {
        ssh_dial::env::PlainFacts.detail(cmd, code, raw)
    }

    fn now(&self) -> std::time::SystemTime {
        std::time::SystemTime::now()
    }
}

/// 部署建目录收成的权限位：与后端交的 `own_dir::PRIVATE_DIR_MODE` 同值（本 crate 够不着后端，后端那边有一条判据钉相等）。
const DEPLOY_DIR_MODE: u32 = 0o700;

/// 装上手机那一套（一个进程一次）：钥匙在本表 · 主机钥匙那份库在 `known_hosts`（App 私有目录）· 没有 agent ·
/// 远端写只许部署那两处（文件屏走那台后端的 `files-*`，不经手机的 SFTP 写）。
fn install_env(known_hosts: std::path::PathBuf) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = BOOK.set(host_keys::PhoneHostKeys::new(known_hosts));
        let _ = ssh_dial::env::install(Env {
            keys: Box::new(PhoneKeys),
            host_keys: Box::new(Book),
            agent: None,
            facts: Box::new(PhoneFacts),
            files: WriteRules::Deploy {
                dir_mode: DEPLOY_DIR_MODE,
            },
        });
    });
}

// ═══ 钥匙本身（导入时派生公钥）═══════════════════════════════════════════════════════

/// 一把公钥（带上 [comment]）⇒ 交 Kotlin 的那一形：那一行 · 算法名 · 指纹（拨号核心那一份 `known_hosts::fingerprint`，桌面同一个）。
fn ssh_public(
    mut key: russh::keys::PublicKey,
    comment: &str,
) -> Option<cmd_wire::phone::SshPublicKey> {
    key.set_comment(comment);
    Some(cmd_wire::phone::SshPublicKey {
        line: key.to_openssh().ok()?,
        kind: key.algorithm().as_str().to_string(),
        fingerprint: ssh_dial::known_hosts::fingerprint(&key),
    })
}

/// 一段私钥 PEM（OpenSSH / PKCS#8 / …，不带口令）⇒ 它的公钥（[`ssh_public`]）。认不出 ⇒ `None`。
pub fn public_key_of(pem: &str, comment: &str) -> Option<cmd_wire::phone::SshPublicKey> {
    let key = russh::keys::decode_secret_key(pem, None).ok()?;
    ssh_public(key.public_key().clone(), comment)
}

/// 一个 P-256 未压缩点（`04 ‖ X ‖ Y`，Keystore 里那把的公钥）⇒ 它的公钥（[`ssh_public`]）。点坏了 ⇒ `None`。
pub fn public_key_of_point(point: &[u8], comment: &str) -> Option<cmd_wire::phone::SshPublicKey> {
    let ec = russh::keys::ssh_key::public::EcdsaPublicKey::from_sec1_bytes(point).ok()?;
    ssh_public(russh::keys::PublicKey::from(ec), comment)
}

/// 现生成一把软件 Ed25519（系统随机数做种子）：私钥 PEM（openssh-key-v1，无口令）· 它的公钥。
pub fn generate_ed25519(comment: &str) -> Option<cmd_wire::phone::KeyPair> {
    use ring::rand::SecureRandom as _;
    let mut seed = [0u8; 32];
    ring::rand::SystemRandom::new().fill(&mut seed).ok()?;
    let mut key = russh::keys::PrivateKey::from(
        russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&seed),
    );
    key.set_comment(comment);
    let pem = key.to_openssh(russh::keys::ssh_key::LineEnding::LF).ok()?;
    Some(cmd_wire::phone::KeyPair {
        pem: pem.to_string(),
        public: ssh_public(key.public_key().clone(), comment)?,
    })
}

/// 一段 `~/.ssh/config` 文本 ⇒ 可导入主机的 JSON 数组（解析住本核心 [`config_text`]）。
pub fn ssh_config_json(text: &str) -> String {
    serde_json::to_string(&config_text::parse(text)).unwrap_or_else(|_| "[]".to_string())
}

/// 手机那张机器表（`ssh_dial::machine::Host` 的 JSON 数组）；读不懂 ⇒ 契约错（不当空表）。
fn machine_table(table: &str) -> Result<Vec<ssh_dial::machine::Host>, ssh_dial::Said> {
    serde_json::from_str(table)
        .map_err(|e| ssh_dial::malformed_said(&format!("machine table: {e}")))
}

/// 手机那张机器表 ＋ 名字 ⇒ 组拨号的结局（[`cmd_wire::phone::DialPlan`]）：组法是拨号核心那一份（`ssh_dial::machine::request`，
/// 跳板一路照表找、成环 · 找不到 ⇒ 拒，不回落直连）。每一跳的 `key_path` 是那一行交进来的原值（手机写那台的编号）。
pub fn dial_plan_json(table: &str, name: &str) -> String {
    use cmd_wire::phone::DialPlan;
    let plan = machine_table(table)
        .and_then(|hosts| {
            ssh_dial::machine::request(&hosts, name, None, "stream", serde_json::json!({}))
        })
        .and_then(|v| {
            serde_json::from_value(v).map_err(|e| ssh_dial::malformed_said(&e.to_string()))
        })
        .map_or_else(
            |s| {
                let f = ssh_dial::fail(s, None);
                DialPlan::Refused {
                    said: f.said,
                    detail: f.detail,
                }
            },
            |request| DialPlan::Ready { request },
        );
    serde_json::to_string(&plan).unwrap_or_default()
}

/// 手机那张机器表 ⇒ 一台一行（名字是拨号核心算的，[`ssh_dial::machine::MachineRow`]）；读不懂 ⇒ 空串（两端契约对不上，不当一台都没有）。
pub fn machines_json(table: &str) -> String {
    let Ok(hosts) = machine_table(table) else {
        return String::new();
    };
    let rows: Vec<_> = hosts
        .into_iter()
        .map(ssh_dial::machine::MachineRow::of)
        .collect();
    serde_json::to_string(&rows).unwrap_or_default()
}

/// 编辑页那张表（连正在编的那一台，第 [`at`] 行）⇒ 判得怎样 ＋ 那一台展开的拨号地址（[`cmd_wire::phone::MachineCheck`]）。
/// 判法 · 说法与桌面 `machines-try` 同一处（`ssh_dial::machine::table_fault`）；表读不懂 ⇒ 空串（不当没毛病）。
pub fn machine_check_json(table: &str, at: usize) -> String {
    let Ok(hosts) = machine_table(table) else {
        return String::new();
    };
    let endpoints = hosts.get(at).map(|h| h.endpoints()).unwrap_or_default();
    let check = cmd_wire::phone::MachineCheck {
        fault: ssh_dial::machine::table_fault(&hosts),
        shown: endpoints.iter().map(ssh_dial::connect::label).collect(),
        endpoints,
    };
    serde_json::to_string(&check).unwrap_or_default()
}

/// 文件页选中这几项（`files-ls` 回包 `up` 里的原行）· 此刻那一台（[`resident::here`]）⇒ 顶栏 · ⋯ · 点一下做什么
/// （[`menu::PhoneMenu`]）；选中那几行读不动 ⇒ 空串（不按「什么都没选」出菜单）。
pub fn pick_menu_json(rows: &str, here: &pick_core::Here) -> String {
    let Ok(rows) = serde_json::from_str::<Vec<cmd_wire::files::LsEntry>>(rows) else {
        return String::new();
    };
    let picks: Vec<pick_core::PickIn> = rows.iter().map(pick_core::PickIn::of_ls).collect();
    let picks: Vec<pick_core::Pick> = picks.iter().map(pick_core::PickIn::pick).collect();
    serde_json::to_string(&menu::phone_menu(&picks, here)).unwrap_or_default()
}

/// 逐台问那一圈交来的：问哪几台（`{handle, origin}`：[`resident::open`] 回的编号 · 出口那一侧的机器 id，台序照给的）·
/// 每台等多久（`withinMs`）· 搜内容时搜的词（`q`）。称呼照那条流开的时候给的名字（[`resident::Host::of`]）。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AllAsk {
    hosts: Vec<AllHost>,
    within_ms: u64,
    #[serde(default)]
    q: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AllHost {
    handle: i64,
    origin: cmd_wire::Machine,
}

impl AllAsk {
    fn hosts(self) -> (Vec<resident::Host>, std::time::Duration, Option<String>) {
        let hosts = self
            .hosts
            .into_iter()
            .map(|h| resident::Host::of(h.handle, h.origin))
            .collect();
        (
            hosts,
            std::time::Duration::from_millis(self.within_ms.max(1)),
            self.q,
        )
    }
}

/// 几台的搜内容问一圈、合成一份（[`resident::search_all`]）：`AllAsk`（带 `q`）⇒ `Merged`。在调用方的线程上等到各台都有结局；
/// 读不动 · 没带 `q` ⇒ 空串。
pub fn search_all_json(data: &str) -> String {
    let Ok(ask) = serde_json::from_str::<AllAsk>(data) else {
        return String::new();
    };
    let (hosts, within, Some(q)) = ask.hosts() else {
        return String::new();
    };
    let merged = runtime().block_on(resident::search_all(&q, hosts, move |h, cmd, args| {
        resident::ask_one(h, cmd, args, within)
    }));
    serde_json::to_string(&merged).unwrap_or_default()
}

/// 几台的组合成一份：`{answered: [{origin, reply}]}`（`reply` ＝ 那台 `groups-here` 回包原样，照机器表先后）⇒ `GroupsRead`。
/// 合的那一步是本机后端 `groups-read` 调的同一份（`face_core::groups::merge`）：手机逐台直连问完，在这里照组 id 合一次。
/// 某台那一片照类型解不开 ⇒ 那台读不到（serde 那一句）、别台照合；整份读不动 ⇒ 空串。
pub fn groups_merge_json(data: &str) -> String {
    use cmd_wire::sessions::groups::{GroupsHere, GroupsMachine};
    use cmd_wire::sessions::history::listing::HistoryMachineRead;
    use face_core::groups::Half;
    let Ok(mut ask) = serde_json::from_str::<serde_json::Value>(data) else {
        return String::new();
    };
    let Ok(all) = serde_json::from_value::<Vec<serde_json::Value>>(ask["answered"].take()) else {
        return String::new();
    };
    let mut halves = Vec::new();
    let mut heads = Vec::new();
    for mut one in all {
        let Ok(origin) = serde_json::from_value::<cmd_wire::Machine>(one["origin"].take()) else {
            return String::new();
        };
        let (half, read) = match serde_json::from_value::<GroupsHere>(one["reply"].take()) {
            Ok(h) => (Half::Now(h), HistoryMachineRead::Ok { notice: None }),
            Err(e) => (
                Half::None,
                HistoryMachineRead::Failed { why: e.to_string() },
            ),
        };
        heads.push(GroupsMachine {
            origin: origin.clone(),
            read,
        });
        halves.push((origin, half));
    }
    serde_json::to_string(&face_core::groups::merge(&halves, heads)).unwrap_or_default()
}

/// 几台的需手动问一圈、合成一份（[`resident::needs_all`]）：`AllAsk` ⇒ `NeedsMerged`。在调用方的线程上等到各台都有结局；读不动 ⇒ 空串。
pub fn needs_all_json(data: &str) -> String {
    let Ok(ask) = serde_json::from_str::<AllAsk>(data) else {
        return String::new();
    };
    let (hosts, within, _) = ask.hosts();
    let merged = runtime().block_on(resident::needs_all(hosts, move |h, cmd, args| {
        resident::ask_one(h, cmd, args, within)
    }));
    serde_json::to_string(&merged).unwrap_or_default()
}

/// 会话屏勾上的那几台 ⇒ 并好的一列（[`column::ChatsColumnAsk`] ⇒ [`column::ChatsColumn`]；并法是本机后端并历史页那一份，`face_core::column`）；
/// 各行删除确认那一句照那台的称呼重写（`face_core::history_asks::delete_ask_named`）。读不动 ⇒ 空串。
pub fn chats_column_json(ask: &str) -> String {
    serde_json::from_str::<column::ChatsColumnAsk>(ask)
        .map(|a| serde_json::to_string(&column::column(&a)).unwrap_or_default())
        .unwrap_or_default()
}

// ═══ 链路表 ═════════════════════════════════════════════════════════════════════

struct Link {
    up: mpsc::UnboundedSender<Vec<u8>>,
    resize: mpsc::UnboundedSender<(u32, u32)>,
    task: tokio::task::JoinHandle<()>,
}

fn links() -> &'static Mutex<HashMap<i64, Link>> {
    static L: OnceLock<Mutex<HashMap<i64, Link>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

/// 下行字节交到哪（`None` ⇒ 这条链路收工了）。
pub type OnData = Arc<dyn Fn(i64, Option<&[u8]>) + Send + Sync>;

/// 开一条链路（拨号请求 JSON，组好的那一形，同拨号核心 `DialRequest`）。回编号；请求读不动 ⇒ `Err(原话)`。
pub fn open_link(request: &str, on_data: OnData) -> Result<i64, String> {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    let req: ssh_dial::DialRequest = serde_json::from_str(request).map_err(|e| e.to_string())?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (up_tx, mut up_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let (resize_tx, resize_rx) = mpsc::unbounded_channel();
    let rt = runtime();
    let _guard = rt.enter();
    let (mut up_w, up_r) = tokio::io::duplex(256 * 1024);
    let (mut down_w, mut down_r) = tokio::io::duplex(256 * 1024);
    // 上行：Kotlin 送来的块按序写进链路；Kotlin 关了（发端没了）⇒ 上行 EOF。
    rt.spawn(async move {
        while let Some(b) = up_rx.recv().await {
            if up_w.write_all(&b).await.is_err() {
                break;
            }
        }
    });
    // 开的那一段照共用循环那一个期限（[`opened_within`]）；开成 / 没开成写成交给 Kotlin 的阶段行与那一行 ack，开成之后按用法对拷。
    let task = rt.spawn(async move {
        let stages = ssh_dial::StageSink::new(req.stages);
        let control = ssh_dial::uses::Control {
            resize: Some(resize_rx),
        };
        let progress = resident_client::feed::Progress::default();
        let opened = opened_within(
            &progress,
            ssh_dial::uses::open(&req, &stages, |_| progress.step()),
        )
        .await;
        let ack = match &opened {
            Ok(o) => o.ack(),
            Err(f) => ssh_dial::failed_ack(f.clone()),
        };
        if ssh_dial::write_stages_then_ack(&mut down_w, &stages, &ack)
            .await
            .is_ok()
        {
            if let Ok(o) = opened {
                o.pump(up_r, &mut down_w, control).await;
            }
        }
        let _ = down_w.shutdown().await;
    });
    // 下行：读到的块原样交给 Kotlin；链路收工（含被 [`close_link`] 收掉）⇒ 交一个「没了」。
    rt.spawn(async move {
        let mut buf = vec![0u8; 32 * 1024];
        loop {
            match down_r.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => on_data(id, Some(&buf[..n])),
            }
        }
        on_data(id, None);
    });
    links().lock().unwrap_or_else(|e| e.into_inner()).insert(
        id,
        Link {
            up: up_tx,
            resize: resize_tx,
            task,
        },
    );
    Ok(id)
}

/// **Kotlin 开的每一条链路（握着的那条 · 终端 · 文件 · 一次性 exec），开成之前那一段**：拨号核心每报一步进展就重新计拨号期限
/// （`resident_client::feed::dial_within`，共用循环开常驻流那一拨同一处；Kotlin 一个数都不写）。一步都没来的那个期限 ⇒
/// 当没开成（`reason: timeout`），那一拨随 `dial` 被丢掉一并收掉（挂在 SYN · banner 上的那条不留着占这个身份的拨号锁）。
async fn opened_within<T>(
    progress: &resident_client::feed::Progress,
    dial: impl std::future::Future<Output = Result<T, ssh_dial::DialFail>>,
) -> Result<T, ssh_dial::DialFail> {
    resident_client::feed::dial_within(progress, dial)
        .await
        .unwrap_or_else(|| {
            Err(ssh_dial::DialFail {
                said: copy_core::copy_text("reason.link.noAnswer", &[]),
                detail: Some(format!(
                    "{}s",
                    resident_client::backoff::DIAL_WITHIN.as_secs()
                )),
                fingerprint: None,
                reason: Some(ssh_dial::Why::Timeout),
                key_type: None,
                expected_fingerprint: None,
                maybe_sent: false,
            })
        })
}

/// 往一条链路上行送字节。链路不在 ⇒ `false`。
pub fn send_link(id: i64, bytes: Vec<u8>) -> bool {
    links()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&id)
        .is_some_and(|l| l.up.send(bytes).is_ok())
}

/// 改 PTY 窗口（只有 `use: shell` 那一形认它）。
pub fn resize_link(id: i64, cols: u32, rows: u32) {
    if let Some(l) = links().lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
        let _ = l.resize.send((cols, rows));
    }
}

/// 关一条链路：上行 EOF ＋ 收掉那一趟（池里那条连接别的链路还在用就留着）。
pub fn close_link(id: i64) {
    if let Some(l) = links()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id)
    {
        drop(l.up);
        l.task.abort();
    }
}

// ═══ JNI 口（`com.ccmonitor.mobile.core.rs.Core`）═════════════════════════════════════

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(s).ok().map(Into::into)
}

fn new_jstring(env: &JNIEnv, text: impl AsRef<str>) -> jstring {
    env.new_string(text)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn guarded<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// Kotlin 声明成非空 `String` 的口一律经这里回：`f` panic ⇒ 空串，不回 null（null 流进非空变量要到别处才抛 NPE）。
/// 声明成 `String?` 的口不走这里。建不出 Java 字串（JVM 那一侧已挂着异常）⇒ null，回到 Kotlin 抛的是那个异常、落不进变量。
fn guarded_text<'l>(env: &mut JNIEnv<'l>, f: impl FnOnce(&mut JNIEnv<'l>) -> String) -> jstring {
    let text = guarded(String::new(), || f(env));
    new_jstring(env, text)
}

/// 会话列表副本（[`listing`]）：装核心时 Kotlin 交的那个目录，一个进程一份。
static LISTS: OnceLock<listing::Lists> = OnceLock::new();

/// `Core.init(sink, knownHosts, lists)`：记下 Kotlin 那一侧、装上手机那一套（主机钥匙那份库在 `knownHosts`，会话列表副本在 `lists` 目录）。只认第一次。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_init<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    sink_obj: JObject<'l>,
    known_hosts: JString<'l>,
    lists: JString<'l>,
) {
    guarded((), || {
        if SINK.get().is_none() {
            if let (Ok(vm), Ok(obj)) = (env.get_java_vm(), env.new_global_ref(sink_obj)) {
                let _ = SINK.set(Sink { vm, obj });
            }
        }
        if let Some(p) = string(&mut env, &known_hosts) {
            install_env(p.into());
        }
        if let Some(d) = string(&mut env, &lists) {
            let _ = LISTS.set(listing::Lists::new(d.into()));
        }
    });
}

/// 整份那一答 ⇒ 交 Kotlin 的那一行（JSON）；没有 ⇒ 空串。
fn list_json(p: Option<listing::ListPatch>) -> String {
    p.and_then(|p| serde_json::to_string(&p).ok())
        .unwrap_or_default()
}

/// `Core.listingHeld(host)`：这台手上那一份会话列表，摊成整份那一答（`SyncPatch`，`whole`）；没问过 · 核心没装 ⇒ 空串。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_listingHeld<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    host: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let held = string(env, &host).and_then(|h| LISTS.get()?.held(&h));
        list_json(held)
    })
}

/// `Core.listingKeep(host, reply)`：那台 `history-list` 不带筛选那一问的回包（`data` 的 JSON）换上、存盘，回换好的整份；读不动 ⇒ 空串、手上那一份不动。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_listingKeep<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    host: JString<'l>,
    reply: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let (Some(h), Some(r)) = (string(env, &host), string(env, &reply)) else {
            return String::new();
        };
        let kept = serde_json::from_str(&r)
            .ok()
            .and_then(|v| LISTS.get()?.keep(&h, &v));
        list_json(kept)
    })
}

/// `Core.listingForget(host)`：删了一台，它的会话列表副本一并丢掉。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_listingForget<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    host: JString<'l>,
) {
    guarded((), || {
        if let (Some(h), Some(l)) = (string(&mut env, &host), LISTS.get()) {
            l.forget(&h);
        }
    });
}

/// `Core.forgetHost(host, port)`：忘掉这台的主机钥匙（「钥匙变了」页上点了才调）。写不成 ⇒ `false`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_forgetHost<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    host: JString<'l>,
    port: jint,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let (Some(h), Ok(p)) = (string(&mut env, &host), u16::try_from(port)) else {
            return JNI_FALSE;
        };
        match BOOK.get().map(|b| b.forget(&h, p)) {
            Some(Ok(())) => JNI_TRUE,
            _ => JNI_FALSE,
        }
    })
}

/// `Core.putPassword(password)`：握一份，回编号；读不动 ⇒ `null`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_putPassword<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    password: JString<'l>,
) -> jstring {
    guarded(std::ptr::null_mut(), || match string(&mut env, &password) {
        Some(p) => new_jstring(&env, put_key(Key::Password(p))),
        None => std::ptr::null_mut(),
    })
}

/// `Core.putPem(pem, passphrase?)`：握一份，回编号；读不动 ⇒ `null`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_putPem<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    pem: JByteArray<'l>,
    passphrase: JString<'l>,
) -> jstring {
    guarded(std::ptr::null_mut(), || {
        let pass = string(&mut env, &passphrase);
        let pem = env
            .convert_byte_array(&pem)
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
        match pem {
            Some(pem) => new_jstring(&env, put_key(Key::Pem(pem, pass))),
            None => std::ptr::null_mut(),
        }
    })
}

/// `Core.putKeystore(alias, sec1Point)`：公钥是 P-256 的未压缩点（`04 ‖ X ‖ Y`）。握一份，回编号；认不出那个点 ⇒ `null`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_putKeystore<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    alias: JString<'l>,
    point: JByteArray<'l>,
) -> jstring {
    guarded(std::ptr::null_mut(), || {
        let pt = env.convert_byte_array(&point).ok();
        let (Some(alias), Some(pt)) = (string(&mut env, &alias), pt) else {
            return std::ptr::null_mut();
        };
        let Ok(ec) = russh::keys::ssh_key::public::EcdsaPublicKey::from_sec1_bytes(&pt) else {
            return std::ptr::null_mut();
        };
        new_jstring(
            &env,
            put_key(Key::Keystore(alias, russh::keys::PublicKey::from(ec))),
        )
    })
}

/// `Core.holdKey(id, holding)`：多握一份 / 放掉一份（最后一份放掉 ⇒ 删）。编号不在 ⇒ `false`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_holdKey<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    id: JString<'l>,
    holding: jboolean,
) -> jboolean {
    guarded(JNI_FALSE, || match string(&mut env, &id) {
        Some(id) if hold_key(&id, holding != JNI_FALSE) => JNI_TRUE,
        _ => JNI_FALSE,
    })
}

/// 一把公钥 ⇒ 它的 JSON（[`cmd_wire::phone::SshPublicKey`]）；没有 ⇒ `null`。
fn public_or_null(env: &JNIEnv, key: Option<cmd_wire::phone::SshPublicKey>) -> jstring {
    match key.and_then(|k| serde_json::to_string(&k).ok()) {
        Some(json) => new_jstring(env, json),
        None => std::ptr::null_mut(),
    }
}

/// `Core.publicKeyOf(pem, comment)`：导入一把私钥时派生它的公钥（JSON [`cmd_wire::phone::SshPublicKey`]）；认不出 ⇒ `null`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_publicKeyOf<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    pem: JByteArray<'l>,
    comment: JString<'l>,
) -> jstring {
    guarded(std::ptr::null_mut(), || {
        let pem = env
            .convert_byte_array(&pem)
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
        let comment = string(&mut env, &comment).unwrap_or_default();
        public_or_null(&env, pem.and_then(|p| public_key_of(&p, &comment)))
    })
}

/// `Core.publicKeyOfPoint(point, comment)`：Keystore 里那把（P-256 未压缩点）的公钥（JSON [`cmd_wire::phone::SshPublicKey`]）；点坏了 ⇒ `null`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_publicKeyOfPoint<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    point: JByteArray<'l>,
    comment: JString<'l>,
) -> jstring {
    guarded(std::ptr::null_mut(), || {
        let pt = env.convert_byte_array(&point).ok();
        let comment = string(&mut env, &comment).unwrap_or_default();
        public_or_null(&env, pt.and_then(|p| public_key_of_point(&p, &comment)))
    })
}

/// `Core.generateEd25519(comment)`：回 JSON [`cmd_wire::phone::KeyPair`]；生成不了 ⇒ `null`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_generateEd25519<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    comment: JString<'l>,
) -> jstring {
    guarded(std::ptr::null_mut(), || {
        let comment = string(&mut env, &comment).unwrap_or_default();
        match generate_ed25519(&comment).and_then(|k| serde_json::to_string(&k).ok()) {
            Some(json) => new_jstring(&env, json),
            None => std::ptr::null_mut(),
        }
    })
}

/// `Core.parseSshConfig(text)`：可导入主机的 JSON 数组（`alias` · `host_name` · `port` · `user` · `identity_file`）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_parseSshConfig<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    text: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &text).unwrap_or_default();
        ssh_config_json(&text)
    })
}

/// `Core.dialPlan(table, name)`：照机器表按名字组拨号的结局（[`dial_plan_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_dialPlan<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    table: JString<'l>,
    name: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let table = string(env, &table).unwrap_or_default();
        let name = string(env, &name).unwrap_or_default();
        dial_plan_json(&table, &name)
    })
}

/// `Core.machines(table)`：机器表一台一行、带拨号核心算的名字（[`machines_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_machines<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    table: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let table = string(env, &table).unwrap_or_default();
        machines_json(&table)
    })
}

/// `Core.machineCheck(table, at)`：编辑页那张表判得怎样 ＋ 第 `at` 台展开的地址（[`machine_check_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_machineCheck<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    table: JString<'l>,
    at: jint,
) -> jstring {
    guarded_text(&mut env, |env| {
        let table = string(env, &table).unwrap_or_default();
        machine_check_json(&table, usize::try_from(at).unwrap_or(usize::MAX))
    })
}

/// `Core.pickMenu(handle, rows)`：文件页选中这几项（`files-ls` 的原行）⇒ 顶栏 · ⋯ · 点一下做什么（[`pick_menu_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_pickMenu<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    rows: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &rows).unwrap_or_default();
        pick_menu_json(&text, &resident::here(handle))
    })
}

/// `Core.chmodAsk(want)`：改权限那一框（几项名 ＋ 逐项权限位 ⇒ 标题 · 那一行 · 预填，[`batch::chmod_ask`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_chmodAsk<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    want: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let want = string(env, &want).unwrap_or_default();
        batch::chmod_ask(&want)
    })
}

/// `Core.searchAll(data)`：几台的搜内容问一圈、合成一份（[`search_all_json`]；等各台都有结局才回，不在主线程上调）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_searchAll<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    data: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &data).unwrap_or_default();
        search_all_json(&text)
    })
}

/// `Core.attach(handle, op)`：聊天输入框上方那一排附件（[`attach::attach`]：`AttachDo` ⇒ `AttachDone`）；
/// 那一排每变一次经 `Sink.resident(handle, "attach", …)` 交回。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_attach<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    op: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &op).unwrap_or_default();
        let _rt = runtime().enter();
        attach::attach(handle, &text, on_resident())
    })
}

/// `Core.chatsColumn(ask)`：会话屏几台并成一列（[`chats_column_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_chatsColumn<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    ask: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &ask).unwrap_or_default();
        chats_column_json(&text)
    })
}

/// `Core.groupsMerge(data)`：几台的组合成一份（[`groups_merge_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_groupsMerge<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    data: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &data).unwrap_or_default();
        groups_merge_json(&text)
    })
}

/// `Core.needsAll(data)`：几台的需手动问一圈、合成一份（[`needs_all_json`]；等各台都有结局才回，不在主线程上调）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_needsAll<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    data: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        let text = string(env, &data).unwrap_or_default();
        needs_all_json(&text)
    })
}

// 待发那几口（[`outbox`]：转调 `face_core::outbox`）：入参一行 JSON ⇒ 回一行 JSON；读不动 ⇒ 空串。

/// `Core.outboxPutTry(reply)`：投一句的回包 ⇒ 那一问的结局（[`outbox::put_try_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_outboxPutTry<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    reply: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        outbox::put_try_json(&string(env, &reply).unwrap_or_default())
    })
}

/// `Core.outboxSettle(ask)`：交一次的结局落到那一句上（[`outbox::settle_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_outboxSettle<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    ask: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        outbox::settle_json(&string(env, &ask).unwrap_or_default())
    })
}

/// `Core.outboxDue(ask)`：那台接上，逐句该做的（[`outbox::due_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_outboxDue<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    ask: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        outbox::due_json(&string(env, &ask).unwrap_or_default())
    })
}

/// `Core.outboxWithdrawPlan(item)`：撤一句问不问那台（[`outbox::withdraw_plan_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_outboxWithdrawPlan<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    item: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        outbox::withdraw_plan_json(&string(env, &item).unwrap_or_default())
    })
}

/// `Core.outboxWithdrawEnd(ask)`：撤那一问的答复 ⇒ 结局（[`outbox::withdraw_end_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_outboxWithdrawEnd<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    ask: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        outbox::withdraw_end_json(&string(env, &ask).unwrap_or_default())
    })
}

/// `Core.outboxRows(ask)`：输入框上方那一排（[`outbox::rows_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_outboxRows<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    ask: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        outbox::rows_json(&string(env, &ask).unwrap_or_default())
    })
}

/// `Core.outboxEdits(ask)`：编辑框［回退并发送］灰不灰（[`outbox::edits_json`]）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_outboxEdits<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    ask: JString<'l>,
) -> jstring {
    guarded_text(&mut env, |env| {
        outbox::edits_json(&string(env, &ask).unwrap_or_default())
    })
}

/// `Core.open(request)`：回链路编号；请求读不动 ⇒ 0（Kotlin 当它开不成）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_open<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    request: JString<'l>,
) -> jlong {
    guarded(0, || {
        let Some(req) = string(&mut env, &request) else {
            return 0;
        };
        let on_data: OnData = Arc::new(|id, b| {
            if let Some(s) = sink() {
                s.data(id, b);
            }
        });
        open_link(&req, on_data).unwrap_or(0)
    })
}

/// `Core.send(handle, bytes)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_send<'l>(
    env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    bytes: JByteArray<'l>,
) -> jboolean {
    guarded(JNI_FALSE, || match env.convert_byte_array(&bytes) {
        Ok(b) => {
            if send_link(handle, b) {
                JNI_TRUE
            } else {
                JNI_FALSE
            }
        }
        Err(_) => JNI_FALSE,
    })
}

/// `Core.resize(handle, cols, rows)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_resize<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    cols: jint,
    rows: jint,
) {
    guarded((), || {
        resize_link(
            handle,
            u32::try_from(cols).unwrap_or(80),
            u32::try_from(rows).unwrap_or(24),
        );
    });
}

/// `Core.close(handle)`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_close<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
) {
    guarded((), || close_link(handle));
}

// ═══ 常驻流的口（`resident.rs`；`Core.resident*`）═══════════════════════════════════════

/// `Core.residentOpen(machine, mine, tz)`：看一台，回编号；`tz` 读不出 ⇒ 不起那一台、回 0（编号从 1 起，0 ＝ 没成）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentOpen<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    machine: JString<'l>,
    mine: JString<'l>,
    tz: JString<'l>,
) -> jlong {
    guarded(0, || {
        let machine = string(&mut env, &machine).unwrap_or_default();
        let mine = string(&mut env, &mine);
        let Some(tz) = string(&mut env, &tz) else {
            return 0;
        };
        let _rt = runtime().enter();
        resident::open(machine, mine, tz, on_resident())
    })
}

/// `Core.residentSsh(handle, request)`：SSH 那层此刻的连接（拨号请求 JSON；`null` ⇒ 没通）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentSsh<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    request: JString<'l>,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let req = string(&mut env, &request);
        let _rt = runtime().enter();
        if resident::ssh(handle, req.as_deref()) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    })
}

/// `Core.residentCall(handle, cmd, args, withinMs)`：回问答编号（结局经 `Sink.resident(…, "reply", …)`）；这台不在 ⇒ 0。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentCall<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    cmd: JString<'l>,
    args: JString<'l>,
    within_ms: jlong,
) -> jlong {
    guarded(0, || {
        let (Some(cmd), Some(args)) = (string(&mut env, &cmd), string(&mut env, &args)) else {
            return 0;
        };
        let _rt = runtime().enter();
        resident::call(
            handle,
            cmd,
            &args,
            u64::try_from(within_ms).unwrap_or(0),
            on_resident(),
        )
    })
}

/// `Core.residentWatch(handle, sid, holding)`：多一处 / 少一处在看这条会话。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentWatch<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    sid: JString<'l>,
    holding: jboolean,
) {
    guarded((), || {
        if let Some(sid) = string(&mut env, &sid) {
            resident::watch(handle, &sid, holding != JNI_FALSE);
        }
    });
}

/// `Core.residentBranchRead(handle, sid, path, at, sum)`：[sid] 那条会话的主线外清单冷读完了，读到 `path` 的第 `at` 条、摘要 `sum`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentBranchRead<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    sid: JString<'l>,
    path: JString<'l>,
    at: jlong,
    sum: JString<'l>,
) {
    guarded((), || {
        let (Some(sid), Some(path), Some(sum)) = (
            string(&mut env, &sid),
            string(&mut env, &path),
            string(&mut env, &sum),
        ) else {
            return;
        };
        resident::branch_read(
            handle,
            cmd_wire::sessions::record::watch::BranchHeld {
                sid,
                path: Some(path),
                at: u64::try_from(at).unwrap_or(0),
                sum: Some(sum),
            },
        );
    });
}

/// `Core.residentKick(handle, retry)`：［重试］（`retry`）· 回前台 / 网络变了。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentKick<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    retry: jboolean,
) {
    guarded((), || resident::kick(handle, retry != JNI_FALSE));
}

/// `Core.residentRestart(handle)`：重启那台的常驻（插件页「重启」，`Feed::restart`）；在当前运行时上起一趟，结局经 `Sink.resident(…, "restart", …)` 交回 ——
/// 成了 ⇒ `null`；没成 ⇒ 线上 `Failed`（那台写好的那一句 · 复制详情）；过了 [`RESTART_WITHIN`] 没回 · 那一趟半路崩了 ⇒ 无应答那一句。
/// 结局恒交一回（Kotlin 那一侧不另设期限）。那台不在 ⇒ `false`（不起）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentRestart<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let Some(feed) = resident::feed(handle) else {
            return JNI_FALSE;
        };
        let on = on_resident();
        let _rt = runtime().enter();
        let machine = feed.machine().to_string();
        let job =
            tokio::spawn(async move { tokio::time::timeout(RESTART_WITHIN, feed.restart()).await });
        tokio::spawn(async move {
            let failed = |code: &str, said: String, detail: Option<String>, raw: Option<&str>| {
                let detail = detail.unwrap_or_else(|| {
                    ssh_dial::env::get()
                        .facts
                        .detail("restart", Some(code), raw)
                });
                serde_json::to_string(&cmd_wire::failed::Failed {
                    code: code.to_string(),
                    said,
                    detail,
                    data: None,
                })
                .unwrap_or_default()
            };
            let body = match job.await {
                Ok(Ok(Ok(()))) => "null".to_string(),
                Ok(Ok(Err(p))) => {
                    let detail = p.copy_detail();
                    let raw = (!p.raw.is_empty()).then_some(p.raw.as_str());
                    failed("stop_failed", p.said.clone(), detail, raw)
                }
                // 过了期限 · 那一趟崩了：都是「那台没答」。
                Ok(Err(_)) | Err(_) => failed(
                    "timeout",
                    copy_core::copy_text("front.body.timeout", &[("machine", &machine)]),
                    None,
                    None,
                ),
            };
            on(handle, "restart", body);
        });
        JNI_TRUE
    })
}

/// 重启那一趟（停 · 收尾宽限 · 回话）最多等这么久，过了算那台没答。
const RESTART_WITHIN: std::time::Duration = std::time::Duration::from_secs(90);

/// `Core.deploy(handle, slots)`：给那台装 / 升级后端（`slots` = 包里那几格解到的文件，JSON）；事经 `Sink.resident(…, "deploy", …)` 交回。
/// 那台不在 · 正在装 ⇒ `false`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_deploy<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    slots: JString<'l>,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let slots = string(&mut env, &slots).unwrap_or_default();
        let _rt = runtime().enter();
        if install::start(handle, &slots, on_resident()) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    })
}

/// Kotlin 交来的文件描述符（`ParcelFileDescriptor.detachFd()`）⇒ 归核心的一份文件，用完就关。不是 unix ⇒ 没有这一说。
pub(crate) fn file_of(fd: jint) -> Option<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::fd::FromRawFd as _;
        // SAFETY: Kotlin 交出（detach）了这个描述符的所有权，此后只有这一份 `File` 持有它。
        (fd >= 0).then(|| unsafe { std::fs::File::from_raw_fd(fd) })
    }
    #[cfg(not(unix))]
    {
        let _ = fd;
        None
    }
}

/// `Core.transferRead(handle, path, cap, withinMs, stream)`：那台的 `path`（线上 `WirePath` 的 JSON）逐块读回、过 `cap` 就停（`transfer.rs`）；
/// 读回的字节写进 Kotlin 占好的编号 `stream` 那一条流（头一回额度是核心这一侧的一段），读完好好关；回问答编号，走到哪经 `moved`、结局（`{bytes, undecodable}`）经 `reply` 交回。
/// 这台不在 · 路径读不出 ⇒ 0（那一条流 Kotlin 自己关）。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_transferRead<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    path: JString<'l>,
    cap: jlong,
    within_ms: jlong,
    stream: jlong,
) -> jlong {
    guarded(0, || {
        let Some(path) = string(&mut env, &path)
            .and_then(|p| serde_json::from_str::<cmd_wire::files::WirePath>(&p).ok())
        else {
            return 0;
        };
        let _rt = runtime().enter();
        transfer::read(
            handle,
            path,
            u64::try_from(cap).unwrap_or(0),
            u64::try_from(within_ms).unwrap_or(0),
            stream,
            on_resident(),
        )
    })
}

/// `Core.transferStop(id)`：撤问答编号 `id` 那一趟（［停］）：在问的那一块当场丢下，本机那一份不再写；之后不回结局那一行。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_transferStop<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    id: jlong,
) {
    guarded((), || {
        transfer::halt(id);
    });
}

/// `Core.batchStart(handle, want)`：起一组（`batch.rs::plan_of` 那几种「要做什么」，入参由核心拼；`{kept}` ⇒ 接回落盘的那一组；
/// `{upload}` ⇒ 上传那一组，交来的描述符归核心）；回编号，进度 · 同名那一问 · 结局经 `Sink.resident(…, "batch", …)` 回来，
/// 落盘那一份经 `"batch_keep"`。这台不在（`handle` 为 0 也算）· 读不动 ⇒ 0，交来的描述符照关。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_batchStart<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    want: JString<'l>,
) -> jlong {
    guarded(0, || {
        let Some(want) = string(&mut env, &want) else {
            return 0;
        };
        let _rt = runtime().enter();
        batch::start(handle, &want, on_resident())
    })
}

/// `Core.batchAnswer(id, answer)`：同名那一问的答（`{all}` · `{each}`；`null` ⇒ 取消）。没人在等 ⇒ `false`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_batchAnswer<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    id: jlong,
    answer: JString<'l>,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let text = string(&mut env, &answer);
        if batch::answer(id, text.as_deref()) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    })
}

/// `Core.batchStop(id)`：撤这一组（同一张票发 `files-batch-stop`）。那一组不在 ⇒ `false`。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_batchStop<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    id: jlong,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let _rt = runtime().enter();
        if batch::stop(id) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    })
}

/// `Core.residentClose(handle)`：不再看这台。
#[no_mangle]
pub extern "system" fn Java_com_ccmonitor_mobile_core_rs_Core_residentClose<'l>(
    _env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
) {
    guarded((), || resident::close(handle));
}

#[cfg(test)]
mod tests {
    use resident_client::backoff::DIAL_WITHIN;

    /// 手机那张机器表（Room 一行一台，`keyPath` 写 Room 那台的 id）：照它交给核心的那一形。
    fn room(rows: &[(&str, &str, &str)]) -> String {
        let v: Vec<serde_json::Value> = rows
            .iter()
            .map(|(id, label, jump)| {
                serde_json::json!({"label": label, "host": format!("{label}.lan"), "port": 22, "user": "u",
                    "keyPath": id, "addresses": ["192.0.2.9:2222"], "jump": jump, "connect": true})
            })
            .collect();
        serde_json::to_string(&v).unwrap()
    }

    /// Room 里 A→B→A：连 A ⇒ 拒（之前手机截成 A→B 照连）；拒的那一句是拨号核心那一句。
    #[test]
    fn a_jump_loop_in_the_room_table_is_refused() {
        let table = room(&[("id-a", "A", "B"), ("id-b", "B", "A")]);
        let plan: cmd_wire::phone::DialPlan =
            serde_json::from_str(&super::dial_plan_json(&table, "A")).unwrap();
        let cmd_wire::phone::DialPlan::Refused { said, .. } = plan else {
            panic!("A→B→A 该拒")
        };
        assert_eq!(said, copy_core::copy_text("beMachine.jump.loop", &[]));
    }

    /// 契约错（表读不懂 · 表里没有那台）⇒ 那一句只有「请求格式不对」，英文诊断进复制详情（同桌面），不夹在句子里。
    #[test]
    fn a_contract_refusal_keeps_its_diagnostic_in_the_detail() {
        for (table, diag) in [
            ("{".to_string(), "machine table"),
            (room(&[("id-b", "B", "")]), "no machine named `A`"),
        ] {
            let plan: cmd_wire::phone::DialPlan =
                serde_json::from_str(&super::dial_plan_json(&table, "A")).unwrap();
            let cmd_wire::phone::DialPlan::Refused { said, detail } = plan else {
                panic!("{table} 该拒")
            };
            assert_eq!(said, copy_core::copy_text("beContract.malformed.say", &[]));
            let detail = detail.unwrap_or_default();
            assert!(detail.contains(diag), "诊断没进详情：{detail}");
        }
    }

    /// 跳板找不到 · 表读不懂也拒；一跳照表组好：地址展开在核心（备用地址跟在首选后面），每一跳的 `key_path` 是那台的 id。
    #[test]
    fn the_room_table_plans_a_dial_by_name() {
        let refused = |table: &str| {
            matches!(
                serde_json::from_str(&super::dial_plan_json(table, "A")).unwrap(),
                cmd_wire::phone::DialPlan::Refused { .. }
            )
        };
        assert!(refused(&room(&[("id-a", "A", "Z")])));
        assert!(refused("{"));
        let table = room(&[("id-a", "A", "B"), ("id-b", "B", "")]);
        let plan: cmd_wire::phone::DialPlan =
            serde_json::from_str(&super::dial_plan_json(&table, "A")).unwrap();
        let cmd_wire::phone::DialPlan::Ready { request } = plan else {
            panic!("A→B 该组得出来")
        };
        assert_eq!(
            (request.host.as_str(), request.key_path.as_deref()),
            ("A.lan", Some("id-a"))
        );
        assert_eq!(
            request
                .endpoints
                .iter()
                .map(|e| format!("{}:{}", e.host, e.port))
                .collect::<Vec<_>>(),
            ["A.lan:22", "192.0.2.9:2222"]
        );
        let hop = request.jump.expect("经 B");
        assert_eq!(
            (
                hop.host.as_str(),
                hop.key_path.as_deref(),
                hop.jump.is_none()
            ),
            ("B.lan", Some("id-b"), true)
        );
    }

    /// 一张表 ⇒ 一台一行（名字是拨号核心算的）；判第几台：表那一道的毛病（桌面同一句）· 这一台展开的地址。
    #[test]
    fn the_table_reads_back_named_and_checked() {
        let table = room(&[("id-a", "", ""), ("id-b", "B", "")]);
        let rows: Vec<ssh_dial::machine::MachineRow> =
            serde_json::from_str(&super::machines_json(&table)).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            [".lan", "B"]
        );
        let twin = room(&[("id-a", "B", ""), ("id-b", "B", "")]);
        let c: cmd_wire::phone::MachineCheck =
            serde_json::from_str(&super::machine_check_json(&twin, 1)).unwrap();
        assert_eq!(
            c.fault.map(|f| (f.code, f.said)),
            Some((
                cmd_wire::machine::MachineFaultCode::NameTaken,
                copy_core::copy_text("addMachine.err.taken", &[("name", "B")])
            ))
        );
        assert_eq!(c.endpoints.len(), 2);
        let fine: cmd_wire::phone::MachineCheck =
            serde_json::from_str(&super::machine_check_json(&table, 1)).unwrap();
        assert_eq!(fine.fault, None);
    }

    /// 编辑页预览那一串是拨号核心写的：v6 加方括号；端口不交 ⇒ 缺省那一个（只在拨号核心）。
    #[test]
    fn the_check_writes_each_address_line() {
        let table = r#"[{"host":"2001:db8::1","user":"u","addresses":["h.lan:2222"]}]"#;
        let c: cmd_wire::phone::MachineCheck =
            serde_json::from_str(&super::machine_check_json(table, 0)).unwrap();
        assert_eq!(c.shown, ["[2001:db8::1]:22", "h.lan:2222"]);
        assert_eq!(c.shown.len(), c.endpoints.len());
    }

    /// 文件页那一问：交进 `files-ls` 的原行 ⇒ 顶栏 · ⋯（每项四格）· 点一下做什么；那台断着 ⇒ 灰着说离线；读不动 ⇒ 什么都不给。
    #[test]
    fn the_pick_menu_reads_the_ls_rows_as_they_came() {
        let rows = r#"[{"path":"/h/docs","shown":"~/docs","name":"docs","kind":"dir","class":"folder","type_text":"","mtime_secs":12}]"#;
        let up = pick_core::Here::default();
        let v: serde_json::Value = serde_json::from_str(&super::pick_menu_json(rows, &up)).unwrap();
        assert_eq!(v["bar"][0]["id"], "download");
        assert_eq!(v["bar"][0]["enabled"], false);
        assert!(v["bar"][0]["why"]
            .as_str()
            .is_some_and(|w| w.contains("docs")));
        assert_eq!(v["more"][0].as_object().map(|o| o.len()), Some(4));
        assert_eq!(v["tap"], "open");
        let off = pick_core::Here {
            offline: Some(pick_core::Cut::Machine),
            unavailable: vec![],
        };
        let v: serde_json::Value =
            serde_json::from_str(&super::pick_menu_json(rows, &off)).unwrap();
        assert_eq!(
            v["more"][0]["why"],
            copy_core::copy_text("link.machine.readOnly", &[])
        );
        assert_eq!(
            super::pick_menu_json("{", &up),
            "",
            "选中那几行读不动 ⇒ 空串（契约错），不按「什么都没选」出菜单"
        );
    }

    /// 🔴 几个 JSON 口读不动一律回空串（Kotlin 那一侧照它报两端契约对不上），不交一份合法的空值冒充正常：
    /// 机器表读不懂 ≠ 一台都没有 · ≠ 没毛病。
    #[test]
    fn an_unreadable_input_comes_back_empty_not_as_a_valid_nothing() {
        for (what, got) in [
            ("machines", super::machines_json("nope")),
            ("machine_check", super::machine_check_json("nope", 0)),
            (
                "pick_menu",
                super::pick_menu_json("[1]", &pick_core::Here::default()),
            ),
        ] {
            assert_eq!(got, "", "{what}：读不动该回空串");
        }
        // 正控：读得懂的空表照回空表。
        assert_eq!(super::machines_json("[]"), "[]");
    }

    use std::time::Duration;

    /// **Keystore 签名不占核心的工作线程**：一个工作线程的运行时里，签名那一下要等同一运行时上另一件异步活放行才回 ⇒ 照样签成。
    /// 签名占着那条工作线程，放行的那件活就排不上，签名那一下等满兜底的那个数（`guard_core::wall::CEILING`）当没签成（红在这里，不挂死）。
    #[test]
    fn a_keystore_signature_does_not_hold_the_worker_thread() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("建运行时");
        let got = rt.block_on(async {
            let (started_tx, started_rx) = tokio::sync::oneshot::channel::<()>();
            let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
            let release = tokio::spawn(async move {
                if started_rx.await.is_ok() {
                    go_tx.send(()).ok();
                }
            });
            let signed = tokio::spawn(async move {
                super::sign_off_worker(move || {
                    started_tx.send(()).ok();
                    go_rx
                        .recv_timeout(guard_core::wall::CEILING)
                        .ok()
                        .map(|()| vec![0x30, 0x00])
                })
                .await
            })
            .await
            .expect("签名那一件");
            release.await.expect("放行那一件");
            signed
        });
        rt.shutdown_background();
        assert_eq!(
            got.ok(),
            Some(vec![0x30, 0x00]),
            "签名占住了唯一那条工作线程"
        );
    }

    /// 造出签名的 future、不 await ⇒ 签名那一下没被调（调 Kotlin 是 await 之后的事，不在造它的那条线程上同步跑）。
    #[test]
    fn making_the_sign_future_does_not_call_kotlin() {
        let called = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let c = std::sync::Arc::clone(&called);
        let fut = super::sign_off_worker(move || {
            c.store(true, std::sync::atomic::Ordering::SeqCst);
            None
        });
        assert!(
            !called.load(std::sync::atomic::Ordering::SeqCst),
            "还没 await 就调了 Kotlin 的签名"
        );
        drop(fut);
    }

    /// 一拨替身：每隔 `gaps` 秒报一步进展，`then` ＝ 最后开成（`true`）还是从此不动（`false`）；交 [`super::opened_within`]，
    /// 回它的结局 ＋ 在虚拟钟上用了多久。
    async fn within_of(gaps: Vec<u64>, then: bool) -> (Result<(), ssh_dial::DialFail>, Duration) {
        let progress = resident_client::feed::Progress::default();
        let p = progress.clone();
        let dial = async move {
            for gap in gaps {
                tokio::time::sleep(Duration::from_secs(gap)).await;
                p.step();
            }
            if !then {
                std::future::pending::<()>().await;
            }
            Ok(())
        };
        let t0 = tokio::time::Instant::now();
        let got = super::opened_within(&progress, dial).await;
        (got, t0.elapsed())
    }

    /// **Kotlin 开的每一条链路，开成之前照共用循环那一个期限**（`resident_client::feed::dial_within`）：慢链路上每一步隔 8 秒、合计远超
    /// 期限也照样等到开成（进展是拨号核心交的回调，Kotlin 一行也看不到）。
    #[tokio::test(start_paused = true)]
    async fn a_slow_dial_that_keeps_moving_gets_opened() {
        let (got, took) = within_of(vec![8, 8, 8, 8], true).await;
        assert!(got.is_ok(), "{got:?}");
        assert_eq!(took, Duration::from_secs(32));
    }

    /// 一步都不动的那一拨：最后一步之后 [`DIAL_WITHIN`] 当没开成（原因 `timeout`，那一句是拨号超时那一句），那一拨随之收掉
    /// （挂在 SYN · banner 上的那一条不留着占这个身份的拨号锁）。
    #[tokio::test(start_paused = true)]
    async fn a_dial_that_stops_moving_fails_with_timeout_one_window_after_its_last_step() {
        let (got, took) = within_of(vec![3], false).await;
        assert_eq!(took, Duration::from_secs(3) + DIAL_WITHIN);
        let f = got.expect_err("不动的那一拨居然开成了");
        assert_eq!(f.reason, Some(cmd_wire::machine::Why::Timeout));
        assert_eq!(f.said, copy_core::copy_text("reason.link.noAnswer", &[]));
    }

    /// 表里与 `key` 同样的那一把有几格、共被握着几份。
    fn copies_of(key: &super::Key) -> (usize, usize) {
        let table = super::keys().lock().unwrap();
        let same: Vec<_> = table.values().filter(|h| h.key == *key).collect();
        (same.len(), same.iter().map(|h| h.holders).sum())
    }

    /// **钥匙表跟着连接身份走**：同一把钥匙连 20 次（每次交进来一份）表里也只一格；每份身份收掉时放一份，
    /// 全放掉 ⇒ 表里没有它、拨号核心再要它就拿不到（报读不动那一句）。
    #[test]
    fn a_key_put_for_every_dial_is_stored_once_and_gone_when_the_last_holder_lets_go() {
        use ssh_dial::env::KeySource as _;
        let pw = || super::Key::Password("pw-held-20-times".into());
        let ids: Vec<String> = (0..20).map(|_| super::put_key(pw())).collect();
        assert!(ids.iter().all(|id| *id == ids[0]), "{ids:?}");
        assert_eq!(copies_of(&pw()), (1, 20));
        assert!(matches!(
            super::PhoneKeys.credential(&ids[0]),
            Ok(ssh_dial::env::Credential::Password(p)) if p == "pw-held-20-times"
        ));
        for id in &ids {
            assert!(super::hold_key(id, false));
        }
        assert_eq!(copies_of(&pw()), (0, 0));
        assert!(!super::hold_key(&ids[0], true));
        assert!(super::PhoneKeys.credential(&ids[0]).is_err());
    }

    /// 两把不同的钥匙各一格、编号不同；跟着换一条时多握的那一份也要放掉，表里才没有它。
    #[test]
    fn different_keys_get_their_own_ids_and_an_extra_hold_needs_its_own_release() {
        let a = super::put_key(super::Key::Pem("pem-a".into(), None));
        let b = super::put_key(super::Key::Pem("pem-a".into(), Some("pass".into())));
        assert_ne!(a, b);
        assert!(super::hold_key(&a, true));
        assert!(super::hold_key(&a, false));
        assert_eq!(copies_of(&super::Key::Pem("pem-a".into(), None)), (1, 1));
        assert!(super::hold_key(&a, false));
        assert!(super::hold_key(&b, false));
        assert_eq!(copies_of(&super::Key::Pem("pem-a".into(), None)), (0, 0));
        assert_eq!(
            copies_of(&super::Key::Pem("pem-a".into(), Some("pass".into()))),
            (0, 0)
        );
    }

    /// 手机进程装的写规矩是部署那一种（只许后端那两处，建出来的目录收成只给本人）：文件屏走那台后端的 `files-*`，
    /// 手机自己经 SFTP 只剩部署要写的那两处。
    #[test]
    fn the_phone_installs_the_deploy_write_rule() {
        super::install_env(
            std::env::temp_dir()
                .join(format!("mobcore-env-{}", std::process::id()))
                .join("known_hosts"),
        );
        assert!(ssh_dial::env::installed());
        assert_eq!(
            ssh_dial::env::get().files,
            ssh_dial::sftp::WriteRules::Deploy {
                dir_mode: super::DEPLOY_DIR_MODE
            }
        );
    }

    /// 交 Kotlin 的那一形对得上那把钥匙：那一行逐字是它的 OpenSSH 形、算法名是它的、指纹是拨号核心那一份（桌面同一个）。
    fn assert_is(got: &cmd_wire::phone::SshPublicKey, key: &russh::keys::PublicKey, kind: &str) {
        assert_eq!(got.line, key.to_openssh().unwrap());
        assert_eq!(got.kind, kind);
        assert_eq!(got.fingerprint, ssh_dial::known_hosts::fingerprint(key));
        assert!(
            got.fingerprint.starts_with("SHA256:") && got.fingerprint.len() == 50,
            "{got:?}"
        );
    }

    /// 导入时派生公钥：一把 OpenSSH 格式的私钥 ⇒ 它自己的公钥（那一行 · 算法 · 指纹）；乱码 ⇒ `None`。
    #[test]
    fn the_public_key_of_a_private_key_is_its_own_public_key() {
        let key = russh::keys::PrivateKey::from(
            russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&[7u8; 32]),
        );
        let pem = key
            .to_openssh(russh::keys::ssh_key::LineEnding::LF)
            .unwrap();
        let mut want = key.public_key().clone();
        want.set_comment("phone");
        let got = super::public_key_of(&pem, "phone").expect("认不出");
        assert_is(&got, &want, "ssh-ed25519");
        assert_eq!(super::public_key_of("not a key", ""), None);
    }

    /// Keystore 那把：P-256 未压缩点 ⇒ 它的公钥（`ecdsa-sha2-nistp256` · 指纹同一份）；点坏了 ⇒ `None`。
    #[test]
    fn the_public_key_of_a_p256_point_is_that_key() {
        let rng = ring::rand::SystemRandom::new();
        let alg = &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING;
        let pkcs8 = ring::signature::EcdsaKeyPair::generate_pkcs8(alg, &rng).unwrap();
        let pair = ring::signature::EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng).unwrap();
        use ring::signature::KeyPair as _;
        let point = pair.public_key().as_ref().to_vec();
        let got = super::public_key_of_point(&point, "phone@ks").expect("认不出那个点");
        let mut want = russh::keys::PublicKey::from(
            russh::keys::ssh_key::public::EcdsaPublicKey::from_sec1_bytes(&point).unwrap(),
        );
        want.set_comment("phone@ks");
        assert_is(&got, &want, "ecdsa-sha2-nistp256");
        assert!(got.line.ends_with(" phone@ks"), "{got:?}");
        assert_eq!(super::public_key_of_point(&[4u8; 10], ""), None);
    }

    /// 现生成的那一把：私钥解得回来、公钥就是它的公钥（同一形）、两把不一样（真随机）。
    #[test]
    fn a_generated_key_round_trips_and_is_fresh() {
        let pair = super::generate_ed25519("phone").expect("生成不了");
        assert!(pair.pem.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
        assert_eq!(
            super::public_key_of(&pair.pem, "phone").as_ref(),
            Some(&pair.public)
        );
        assert_eq!(pair.public.kind, "ssh-ed25519");
        assert!(
            pair.public.line.starts_with("ssh-ed25519 ") && pair.public.line.ends_with(" phone"),
            "{:?}",
            pair.public
        );
        assert_ne!(
            super::generate_ed25519("").unwrap().public,
            super::generate_ed25519("").unwrap().public
        );
        let hosts: serde_json::Value =
            serde_json::from_str(&super::ssh_config_json("Host a\n Port 2200")).unwrap();
        assert_eq!(hosts[0]["alias"], "a");
        assert_eq!(hosts[0]["port"], 2200);
    }

    /// **看门狗到期 ⇒ 拨号核心里那条 TCP 没了**：一条还没等到 ack 的链路（对面接了 TCP、一个字节都不说：黑洞那一形）被关
    /// （Kotlin 那一侧握手看门狗到点 ⇒ `Core.close`），那一拨在核心里跟着收掉，对面看到这条 TCP 关了 —— 不留一拨挂着占拨号锁。
    #[test]
    fn closing_a_link_before_its_ack_takes_its_tcp_down() {
        let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = sock.local_addr().unwrap().port();
        let req =
            serde_json::json!({ "host": "127.0.0.1", "port": port, "user": "u", "use": "hold" });
        let id =
            super::open_link(&req.to_string(), std::sync::Arc::new(|_, _| {})).expect("开不成");
        let (mut peer, _) = sock.accept().expect("核心没拨过来");
        peer.set_read_timeout(Some(guard_core::wall::CEILING))
            .unwrap();
        super::close_link(id);
        let mut buf = [0u8; 256];
        loop {
            match std::io::Read::read(&mut peer, &mut buf) {
                Ok(0) => break,
                Ok(_) => continue, // 核心先发的 SSH 头
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break,
                Err(e) => panic!("关了链路，那条 TCP 还在（{e}）"),
            }
        }
    }

    /// 链路表：读不动的请求开不成；开成的链路先交下行字节、收工时交一个「没了」；关掉之后再送 ⇒ `false`。
    #[test]
    fn a_link_opens_reports_its_end_and_refuses_sends_once_closed() {
        assert!(super::open_link("not json", std::sync::Arc::new(|_, _| {})).is_err());
        let (tx, rx) = std::sync::mpsc::channel::<Option<Vec<u8>>>();
        let tx = std::sync::Mutex::new(tx);
        // 拨一个绑着不听的本机口：拨号失败的 ack 先到，链路随后收工。
        let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = sock.local_addr().unwrap().port();
        drop(sock);
        let req = serde_json::json!({
            "host": "127.0.0.1", "port": port, "user": "u",
            "use": "capture", "capture": {"max_bytes": 10}
        });
        let id = super::open_link(
            &req.to_string(),
            std::sync::Arc::new(move |_, b: Option<&[u8]>| {
                let _ = tx.lock().unwrap().send(b.map(<[u8]>::to_vec));
            }),
        )
        .expect("开不成");
        let mut got = Vec::new();
        while let Some(b) = rx.recv().expect("链路没交「没了」就断了") {
            got.extend(b);
        }
        let first = got.split(|b| *b == b'\n').next().unwrap();
        let ack: serde_json::Value = serde_json::from_slice(first).unwrap();
        assert_eq!(ack["ok"], false, "{ack}");
        super::close_link(id);
        assert!(!super::send_link(id, b"x".to_vec()));
    }

    /// 组几台合一份：B 把 C 上的 c 与 E 上的 e 收成 g1，E 那一片的名字更新 ⇒ 手机核心并出一组 g1、名字「乙」、组员 c · e
    /// （`face_core::groups::merge` 那一份，本机后端 `groups-read` 调的同一个）；某台那一片解不开 ⇒ 那台读不到、别台照合。
    #[test]
    fn the_phone_merges_group_slices_by_group_id() {
        use serde_json::{json, Value};
        let face =
            serde_json::to_value(face_core::book::unseen(cmd_wire::cells::Words("f".into())))
                .unwrap();
        let slice = |name: &str, named: i64, sid: &str| {
            json!({
                "groups": [{"id": "g1", "name": name, "made": 1, "named": named}],
                "members": [{"sid": sid, "groups": ["g1"], "pinned": false, "face": face,
                    "facts": {"title": sid, "cwd": null, "record": null, "account": null, "bg": false, "at": null}}],
            })
        };
        let text = json!({"answered": [
            {"origin": "C", "reply": slice("甲", 1, "c")},
            {"origin": "E", "reply": slice("乙", 2, "e")},
            {"origin": "F", "reply": {"groups": 3}},
        ]})
        .to_string();
        let got: Value = serde_json::from_str(&super::groups_merge_json(&text)).unwrap();
        let groups = got["groups"].as_array().expect("groups");
        assert_eq!(groups.len(), 1, "同一个组 id 并成一组：{got}");
        assert_eq!(groups[0]["id"], "g1");
        assert_eq!(groups[0]["name"], "乙", "名字取 named 新的那片");
        let who: Vec<(&str, &str)> = groups[0]["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| (m["origin"].as_str().unwrap(), m["sid"].as_str().unwrap()))
            .collect();
        assert_eq!(who, [("C", "c"), ("E", "e")]);
        let heads: Vec<&str> = got["machines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["read"]["is"].as_str().unwrap())
            .collect();
        assert_eq!(heads, ["ok", "ok", "failed"], "解不开的那台照实说读不到");
        assert_eq!(super::groups_merge_json("不是 JSON"), "");
    }

    /// 逐台问那一圈的入参读不动 · 搜内容没带词 ⇒ 空串（不当合好的一份没有）；问的台不在 ⇒ 那台断着、照合。
    #[test]
    fn the_ask_all_inputs_are_read_strictly() {
        use serde_json::{json, Value};
        assert_eq!(super::needs_all_json("不是 JSON"), "");
        assert_eq!(super::search_all_json("不是 JSON"), "");
        let gone = json!({"hosts": [{"handle": -9, "origin": "m"}], "withinMs": 5});
        assert_eq!(
            super::search_all_json(&gone.to_string()),
            "",
            "搜内容没带词"
        );
        let got: Value = serde_json::from_str(&super::needs_all_json(&gone.to_string())).unwrap();
        assert_eq!(got["down"][0]["said"], copy_core::offline("m"), "{got}");
        let extra = json!({"hosts": [], "withinMs": 5, "reading": true});
        assert_eq!(
            super::needs_all_json(&extra.to_string()),
            "",
            "多一格 ⇒ 两端对不上"
        );
    }
}
