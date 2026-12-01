//! **这台机器上那份凭据文件的帧面读写口** —— 上游选择自己的状态，不是用户文件。
//!
//! # 它补的是哪一格
//!
//! 远端账号页建的 apikey 号，key 一直写进的是**本机**那份表（第三条）——
//! 远端会话用不上。那份文件要落在**会话跑的那台机器**上，而那台机器上唯一住着的是它的后端。
//! ⇒ 本模块是那台机器上这份文件**唯一的程序写者**：`apikey-key-set` 写一条账号的 key（只从 `stream/inbound/` 登记进来）；
//! 「表里有哪几行」（[`rows_at`]）只在这台后端里用（`accounts-list` 并表 · `ccm` 起会话），不出线。
//!
//! # 🔴 归属：上游选择自己的状态，**不是用户文件**（判清的全文住）
//!
//! 文件名、格式、落点都是本仓定的（`creds_core::store`），只有中转进程里的上游选择读它。
//! ⇒ 它**不走**文件管理那一面（`Face` · 路径解析 · 暂存区 —— 那是给用户文件的；上一版写「Claude 会话数据围栏」，
//!   FN1 之后那一面已不设会话文件围栏），
//! 写经 `Own`（后端自有状态：动词闭集就是它的方法表，句柄启动时造、顺着入口递下来）。
//!
//! # 每台机器上的写者恰好一个
//!
//! 每台（monitor 所在那台也一样）：那台的后端，就是本模块。monitor 自己不写这份文件，
//! 本机那台的 key 也经 `<local>` 那条长连接发 `apikey-key-set`（`src/frontend/ui/features/accounts/apikey-reads.ts`）。
//!
//! # 路径：与中转里的上游选择**同一个出处**
//!
//! 中转里的上游选择按 [`super::creds::resolve_path`] 找那份文件（数据目录根上，家目录取进程环境的 `HOME`）。
//! 本模块用**同一个函数、同一个取值器**（[`machine_path`]）。中转住常驻后端进程里（本机远端同形），
//! 两边读的是同一个进程环境 ⇒ 写的这一份与读的那一份是同一个路径 —— 构造上的事，
//! 不靠一个跨层传递的环境变量（中转那一层因此不必认识凭据文件的任何名字）。
//!
//! # 明文走哪、不走哪
//!
//! key 在 `args.key` 里进来（帧面：那条长连接的入方向；派生的 CLI 面：stdin），**一进来就包成
//! `SecretKey`**，落盘那一步由 `creds_core::store` 的纯函数拼（明文出口仍只在 `merge_key` 那一处）。
//! **不进 argv、不进 env、不进任何一行日志**；应答只回掩码。本模块一行 `tracing` 都没有。
//!
//! # 写法（与 monitor 那一侧 `KS10` 同一组性质）
//!
//! 写的那一刻读盘（不收调用方缓存的副本）· 只改 `accounts.<id>` 那一格、未知键一个不吃
//! （`store::merge_account_key`）· 顺序稳定（`store::to_pretty_json`）· 临时文件**出生即只给本人**
//! （`creds_core::perm::create_private`，O_EXCL）· 写满 · 落盘 · 原子改名 · 失败删自己的临时文件。
//! ⚠ 现有文件**解析不了 ⇒ 拒绝、不覆盖**（`bad_file`）：人手编打错一个逗号时，覆盖等于把他写的东西抹掉。

use crate::common::said::Said;
use crate::platform::fs::{Own, OwnPath};
use copy_core::copy_text;
use creds_core::store;
use creds_core::SecretKey;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// 本族的应答：`data` 或失败（码 ＋ 那一句 ＋ 下层原话，原话进复制详情）。
pub type FileFaceAnswer = Result<Value, Said>;

/// 这台机器上那份文件在哪 —— **与中转里的上游选择同一个出处**（`creds::resolve_path`，同一个进程环境；见模块头注）。
/// 自己拼一条路径 = 长出第二份规则，不做。推不出 ⇒ `Err`（那句话）。
pub fn machine_path() -> Result<PathBuf, String> {
    super::creds::resolve_path(&|k| std::env::var(k).ok())
}

/// [`machine_path`]，推不出 ⇒ `None`：只拿落点往下交的那几处（清单成品 · 轮换 · 需手动）都问这一口。
pub fn machine_key_path() -> Option<PathBuf> {
    machine_path().ok()
}

/// 这台那份表里有哪几行（[`rows_at`]）。推不出路径 ⇒ 零条，同「读不动」那一形。
pub fn machine_rows() -> RoutedRows {
    machine_key_path().map(|p| rows_at(&p)).unwrap_or_default()
}

/// 表里有哪几行：装表真收进表的那几条账号 id（有序）。账号 id 是号目录末段、一台上只认一个号，读者问的都是自己手里那个号
/// ⇒ 照 id 问就是问那个号（那一行归哪一家照账号库认，只中转装表那一侧要，[`super::families`]）。
/// 同一次读表还交出哪几行是本地号（[`super::table::local_of`]，按（那一家的路由名, 号）问：号归哪一家不读账号库，由问的那一侧带着家来问）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutedRows {
    pub ids: Vec<String>,
    pub(super) local: std::collections::BTreeSet<(String, String)>,
}

impl RoutedRows {
    /// 号 `id` 在表里有没有那一行。
    pub fn has(&self, id: &str) -> bool {
        self.ids.iter().any(|r| r == id)
    }

    /// 那一家这个号那一行在表里、是本地号。
    pub fn local(&self, agent: &str, id: &str) -> bool {
        self.local.contains(&(agent.to_string(), id.to_string()))
    }
}

/// `apikey-key-set` 的入参。明文只在 `key` 里（帧面：长连接入方向；派生 CLI 面：stdin），解码那一刻就是 `SecretKey`。
/// 不收 `account`（账号 id 由这台后端按 `configDir` 推；不为旧形状留兼容）。
#[derive(Clone, serde::Deserialize)]
#[cfg_attr(test, derive(Debug))]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/accounts/")))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KeySetReq {
    /// 这个号的账号目录。
    pub config_dir: String,
    /// 明文。缺 / 空 ＝ 不碰那一格（只改端点 · 鉴权式 · 模型映射时已有 key 原样留着）；那一行写完没有 key 又不是 `none` ⇒ 拒。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional, type = "string"))]
    pub key: Option<SecretKey>,
    /// 这个账号的第三方端点：缺 / `null` / 空串 ＝ 不碰那一格（只配 key 时已有端点原样留着）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub base_url: Option<String>,
    /// 鉴权式（`cmd_wire::accounts::AuthStyle`）：缺 ＝ 不碰那一格；`none` ⇒ 不收 key、摘掉那一行的 key。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub auth_style: Option<cmd_wire::accounts::AuthStyle>,
    /// 模型名映射：给了的档照写，空串摘掉那一档，没给的不动。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional))]
    pub models: Option<cmd_wire::accounts::KeyModels>,
}

/// 写 key 读回的盘上事实（写完再读一遍）：只有掩码，后端建号那一趟在进程内取它。不上线：帧面 `apikey-key-set` 回空回执（界面写完重读那台）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeySet {
    /// 这一行 key 的掩码（只留末四位）；不发鉴权头的那一行没有 key ⇒ `None`。
    pub masked: Option<String>,
}

/// `apikey-key-set`：给**一个账号**写 key，写完读回，回掩码。`kind` ＝ 那个号是哪一家（线上的 kind，调用方照账号库认好交进来）。
/// `base_home` ＝ 那是账号 0 ⇒ 它的家（key 写那一家真读的那一份）。推不出路径 ⇒ 拒（一个字节不写）。
pub fn answer_set(
    req: &KeySetReq,
    own: &Own,
    kind: &str,
    base_home: Option<&Path>,
) -> Result<KeySet, Said> {
    answer_set_for(own, req, kind, base_home)
}

/// 那份表在写句柄底下的落点（数据目录根上的 [`super::creds::APIKEY_FILE_NAME`]，与 [`machine_path`] 同一处）。没有数据目录 ⇒ 拒。
fn own_file(own: &Own) -> Result<OwnPath, Said> {
    own.path(super::creds::APIKEY_FILE_NAME)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))
}

/// 不发鉴权头的号、又没给 key 时，号目录那一格写的值：那一家没有登录凭据就当没登录（Claude Code 弹「选登录方式」），
/// 这一格只给那一家看；那一行上去的请求一个鉴权头都不带（`dispatch_auth`）。
pub const NO_AUTH_KEY: &str = "cc-monitor-no-auth";

/// 同 [`answer_set_for`]，号归缺省那一家（账号库里清单没写 `agent` 的号那一家）。只给判据与改账号库那几条的夹具（本包测试档 · 上层开 `test-support`）。
#[cfg(any(test, feature = "test-support"))]
pub fn answer_set_at(own: &Own, req: &KeySetReq) -> Result<KeySet, Said> {
    answer_set_for(
        own,
        req,
        crate::agents::account_kind(None).unwrap_or_default(),
        None,
    )
}

/// [`answer_set`] 的本体，写句柄是参数（判据拿落在临时目录上的那一份喂它，不碰真家目录）。
///
/// key 只住号目录里那一家存 key 的那一格（`oauth::store::put_api_key`：那一家自己选 key 登录写的同一格，连同首启那一格）；
/// 这台 key 表只记那一行不机密的几样（端点 · 鉴权式 · 模型映射），表里旧的那一格 key 写的时候顺手摘掉。
/// 这一趟只给了 key、表里又没有那一行 ⇒ 不建那一行（官方端点的 key 号不经 key 表）。
pub fn answer_set_for(
    own: &Own,
    req: &KeySetReq,
    kind: &str,
    base_home: Option<&Path>,
) -> Result<KeySet, Said> {
    let file = own_file(own)?;
    let path = file.as_path();
    // 账号 id 由**这台后端**按全仓唯一那份规则推（`acct_core::apikey_account_id_of_dir`，起会话那一侧 `endpoint.rs` 调的同一个）。
    let account_id = account_of(&req.config_dir)?;
    let account = account_id.as_str();
    let face = crate::agents::accounts_face_among(crate::agents::REGISTRY, kind);
    let key_file = face.as_ref().and_then(|f| {
        crate::accounts::oauth::store::key_file(Path::new(&req.config_dir), base_home, f)
    });
    let (Some(face), Some(key_file)) = (face, key_file) else {
        return Err(Said::new(
            "unsupported",
            copy_text("beOauthStore.apiKey.noCell", &[]),
        ));
    };
    // Base URL（加账号表单 apikey 那一支的第二格）：缺席 / null / 空串 = **不碰那一格**
    //   （只配 key 时已有端点原样留着）；给了就先过**与装表同一个谓词**（`upstream_url_core::usable`：
    //   写得进去、却装不进表 ⇒ 那一行永远用不了），不对 ⇒ 整次不写（key 也不落）。
    let base_url = req
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let key = req.key.as_ref().filter(|k| k.is_configured());
    let style = auth_style_of(req.auth_style);
    // 号目录里原来有没有 key · 表里那一行是不是不发头（只改端点 · 映射时 key 不必再交）。
    let row = read_doc(path)?.and_then(|doc| {
        store::read_accounts(&doc)
            .into_iter()
            .find(|e| e.id == account)
    });
    let had_key = crate::accounts::oauth::store::api_key_at(&key_file, &face).is_some();
    let was = Was {
        key: had_key,
        no_auth: row.as_ref().is_some_and(|e| {
            e.auth_style == store::AuthStyleSetting::Known(store::AuthStyle::NoAuth)
        }),
    };
    check_inputs(key, style, was, base_url)?;
    let no_auth = style.map_or(was.no_auth, |s| s == store::AuthStyle::NoAuth);
    let models = req.models.as_ref().map(|m| store::Models {
        main: m.main.clone(),
        small: m.small.clone(),
        subagent: m.subagent.clone(),
    });
    match key {
        Some(k) => crate::accounts::oauth::store::put_api_key(own, &key_file, &face, k)?,
        None if no_auth && !had_key => crate::accounts::oauth::store::put_api_key(
            own,
            &key_file,
            &face,
            &SecretKey::new(NO_AUTH_KEY),
        )?,
        None => {}
    }
    if row.is_some() || style.is_some() || base_url.is_some() || models.is_some() {
        write_at(own, &file, account, style, base_url, models.as_ref())?;
    }
    // 回的是**盘上的事实**：写完再读一遍号目录那一格，取掩码；不发头的那一行不回掩码。
    let back = crate::accounts::oauth::store::api_key_at(&key_file, &face);
    match back {
        _ if no_auth => Ok(KeySet { masked: None }),
        Some(k) => Ok(KeySet {
            masked: Some(k.masked()),
        }),
        None => Err(Said::new(
            "io_failed",
            copy_text(
                "beUpstreamFileFace.keySet.notReadBack",
                &[
                    ("path", &key_file.display().to_string()),
                    ("account", &format!("{account:?}")),
                ],
            ),
        )),
    }
}

/// 入参里的鉴权式那一格（线上的闭集，认不出的词解码那一下就拒）⇒ key 表那一格的那一个；缺 ⇒ `None`。
pub fn auth_style_of(wire: Option<cmd_wire::accounts::AuthStyle>) -> Option<store::AuthStyle> {
    use cmd_wire::accounts::AuthStyle as W;
    wire.map(|w| match w {
        W::Bearer => store::AuthStyle::Bearer,
        W::XApiKey => store::AuthStyle::XApiKey,
        W::None => store::AuthStyle::NoAuth,
    })
}

/// key 表那一格 ⇒ 线上的那一个（[`auth_style_of`] 的逆）。
fn wire_style_of(s: store::AuthStyle) -> cmd_wire::accounts::AuthStyle {
    use cmd_wire::accounts::AuthStyle as W;
    match s {
        store::AuthStyle::Bearer => W::Bearer,
        store::AuthStyle::XApiKey => W::XApiKey,
        store::AuthStyle::NoAuth => W::None,
    }
}

/// 入参里那个号的账号 id：按 `configDir` 推（`acct_core::apikey_account_id_of_dir`，起会话那一侧 `endpoint.rs` 调的同一个）。
/// 推出来的 id 还要过装表那一步**同一个谓词**：写得进去、却装不进表 ⇒ 那一行的请求永远 404。
fn account_of(config_dir: &str) -> Result<String, Said> {
    let account = acct_core::apikey_account_id_of_dir(config_dir).ok_or_else(|| {
        Said::new(
            "bad_args",
            copy_text(
                "beUpstreamFileFace.keySet.noAccount",
                &[("dir", &format!("{config_dir:?}"))],
            ),
        )
    })?;
    if !backend_relay::segment_is_safe(&account) {
        return Err(crate::common::said::Said::new(
            "bad_args",
            copy_text(
                "beUpstreamFileFace.keySet.badId",
                &[("account", &format!("{account:?}"))],
            ),
        ));
    }
    Ok(account)
}

/// 删号 · 回滚那两口（改账号库那几条的内层，不上线）入参里的 `configDir`；不收 `account`（不为旧形状留兼容）。
fn config_dir_arg(args: &Value) -> Result<&str, Said> {
    if args.get("account").is_some() {
        return Err(crate::common::said::Said::new(
            "bad_args",
            crate::common::contract::malformed_said(
                "`account` is not accepted; the account id is derived from `configDir`",
            ),
        ));
    }
    args.get("configDir")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            crate::common::said::Said::new(
                "bad_args",
                crate::common::contract::malformed_said("missing `configDir` (string)"),
            )
        })
}

/// 删号那一步：摘掉一个号那一行（账号 id 按 `configDir` 推，同 [`answer_set`]）。那一行本来就不在 ⇒ 一个字节不写。
pub fn answer_drop(args: &Value, own: &Own) -> FileFaceAnswer {
    answer_drop_at(own, args)
}

/// [`answer_drop`] 的本体，写句柄是参数。
pub fn answer_drop_at(own: &Own, args: &Value) -> FileFaceAnswer {
    let file = own_file(own)?;
    let account = account_of(config_dir_arg(args)?)?;
    let dropped = rewrite_at(own, &file, &|cur| {
        let has = cur
            .get(store::ACCOUNTS_FIELD)
            .and_then(Value::as_object)
            .is_some_and(|m| m.contains_key(&account));
        has.then(|| store::remove_account(cur, &account))
    })?;
    Ok(json!({ "account": account, "dropped": dropped }))
}

/// 回滚那一步：从 `from`（删号之前备份下来的那一份）把一个号那一行放回去；表里别的行不动。`from` 里没有它 ⇒ 拒。
pub fn answer_restore(args: &Value, own: &Own) -> FileFaceAnswer {
    answer_restore_at(own, args)
}

/// [`answer_restore`] 的本体，写句柄是参数。
pub fn answer_restore_at(own: &Own, args: &Value) -> FileFaceAnswer {
    let file = own_file(own)?;
    let account = account_of(config_dir_arg(args)?)?;
    let from = args.get("from").and_then(Value::as_str).ok_or_else(|| {
        Said::new(
            "bad_args",
            crate::common::contract::malformed_said("missing `from` (string)"),
        )
    })?;
    let saved = read_doc(Path::new(from))?.unwrap_or_default();
    let has = saved
        .get(store::ACCOUNTS_FIELD)
        .and_then(Value::as_object)
        .is_some_and(|m| m.contains_key(&account));
    if !has {
        return Err(crate::common::said::Said::new(
            "io_failed",
            copy_text(
                "beUpstreamFileFace.restore.notSaved",
                &[("from", from), ("account", &account)],
            ),
        ));
    }
    rewrite_at(own, &file, &|cur| {
        Some(store::restore_account(cur, &account, &saved))
    })?;
    Ok(json!({ "account": account, "restored": true }))
}

/// 删号之前留备份那一步：`path` 那份表里 `configDir` 那个号那一行，拼成只含这一行的一份表（同表的写法；回滚那一口 [`answer_restore`]
/// 从它取回这一行）。只读；表里没有这一行 · 文件不在 ⇒ `None`；读不出 · 解析不了 ⇒ `Err`。别的号那几行一行都不带。
pub fn one_row_text(path: &Path, config_dir: &str) -> Result<Option<String>, Said> {
    let account = account_of(config_dir)?;
    let Some(doc) = read_doc(path)? else {
        return Ok(None);
    };
    let has = doc
        .get(store::ACCOUNTS_FIELD)
        .and_then(Value::as_object)
        .is_some_and(|m| m.get(&account).is_some_and(Value::is_object));
    Ok(has.then(|| store::to_pretty_json(&store::restore_account(&Map::new(), &account, &doc))))
}

/// 表里现有哪几个号（`accounts` 底下的键，按名排）。只读；文件不在 ⇒ 零个；解析不了 ⇒ `Err`（那句话）。
pub fn account_ids_at(path: &Path) -> Result<Vec<String>, String> {
    let doc = read_doc(path).map_err(|f| f.said)?.unwrap_or_default();
    let mut ids: Vec<String> = doc
        .get(store::ACCOUNTS_FIELD)
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    ids.sort();
    Ok(ids)
}

/// 这个号此刻的样子（写之前读的）：号目录里有没有 key · 表里那一行是不是不发头。都没有 ⇒ 两格都假。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Was {
    pub key: bool,
    pub no_auth: bool,
}

/// 一把 key ＋ 鉴权式 ＋ 一个 Base URL 写不写得进去 —— [`answer_set_for`] 落盘前判的就是这一条；
/// 建 API 号那一趟在建目录**之前**先问它（`was` 给默认：还没有那个号），免得号建好了 key 却写不进去。
/// - 写完是不发头（这一趟说 `none`，或没说而原来就是）⇒ key 可给可不给（只给那一家看、免得弹登录）。
/// - 别的 ⇒ 要有 key（这一趟给的，或号目录里原来的；原来不发头的那个号换成发头要重给 key）。
/// - 装不进表的地址 ⇒ 拒。
pub fn check_inputs(
    key: Option<&SecretKey>,
    style: Option<creds_core::store::AuthStyle>,
    was: Was,
    base_url: Option<&str>,
) -> Result<(), Said> {
    use creds_core::store::AuthStyle;
    let key = key.filter(|k| k.is_configured());
    let no_auth = match style {
        Some(s) => s == AuthStyle::NoAuth,
        None => was.no_auth,
    };
    let keeps_old = was.key && !was.no_auth;
    if !no_auth && key.is_none() && !keeps_old {
        return Err(crate::common::said::Said::new(
            "bad_args",
            copy_text("beUpstreamFileFace.keySet.emptyKey", &[]),
        ));
    }
    if let Some(url) = base_url.map(str::trim).filter(|u| !u.is_empty()) {
        super::table::base_if_usable(url).map_err(|why| Said::new("bad_args", why.to_string()))?;
    }
    Ok(())
}

/// ★★**「表里有哪几行」的唯一住址** = 上游选择装表那一步（`table::build`，中转装表同一个函数、
/// 同一张每 agent 默认上游）**真收进表**的那几行的 id。
///
/// 只筛「id 当不当得了路由段」不够：装表还会因为 `base_url` 解析不了 · 明文非回环 · `auth_style` 认不出 · 「不发头」却配了 key 把一行丢出表 ⇒
/// 那一行界面说「经本机中转」、起会话注入 `/s/`，中转却 404（头注自认的残留）。今天两处读者
/// （`accounts-list` 并表 · `ccm` 起会话）都读这一份 ⇒ 与中转同答。
///
/// **读不动 / 解析不了 ⇒ 零条**：零条的正确行为就是「谁都不按 apikey 号算」，把一份坏文件变成一次清单失败，
/// 是拿一个能用的状态去换一条报错。
/// ⚠ 与中转的一处差别（照实写）：中转遇到坏文件**保留上一张表**（`Accounts::refresh_if_changed`），这里答零条。
/// 默认上游的环境旋钮认不出（那一刻中转也起不来）⇒ 同样零条。
pub fn rows_at(path: &Path) -> RoutedRows {
    rows_at_with(path, &|k| std::env::var(k).ok())
}

/// [`rows_at`] 的本体：环境取值器注入（判据不改进程环境）。
pub(crate) fn rows_at_with(path: &Path, get: &dyn Fn(&str) -> Option<String>) -> RoutedRows {
    let mut loaded = super::creds::load(path);
    if loaded.problem.is_some() {
        return RoutedRows::default();
    }
    let Some(upstreams) = super::Upstreams::from_env(get) else {
        return RoutedRows::default();
    };
    // 本地号每一家各比一遍那一家的默认上游（装表只把一行挂在一家名下，这里要的是「若归那一家」）；进不了表的行下面滤掉。
    let mut local = std::collections::BTreeSet::new();
    for e in &loaded.accounts {
        for (agent, pick) in &upstreams.by_agent {
            if super::table::local_of(e.base_url.as_deref(), pick.for_names(&[]), &e.models) {
                local.insert((agent.to_string(), e.id.clone()));
            }
        }
    }
    // 收不收只看这一行自己（id · 端点 · 鉴权式），跟它归哪一家无关 ⇒ 不读账号库，照库里没有的号（缺省那一家）收。
    let family = super::families(crate::agents::REGISTRY, None);
    let (table, _, _) = super::table::build(
        std::mem::take(&mut loaded.accounts),
        &upstreams.placer(&family),
    );
    let ids: Vec<String> = table.keys().into_iter().map(|(_, id)| id).collect();
    local.retain(|(_, id)| ids.contains(id));
    RoutedRows { ids, local }
}

/// 这台那份表里一行的**给人看的那几格**：账号 id · 端点 · 鉴权式 · 模型名映射。key 不在这份表里（掩码照号目录那一格，`oauth::store::key_masked`）。
#[derive(Debug, Clone, PartialEq)]
pub struct KeyFact {
    pub id: String,
    pub base_url: Option<String>,
    /// 鉴权式（没写 ⇒ 缺省那一个）；文件里写了认不出的词 ⇒ `None`（那一行装不进表）。
    pub auth_style: Option<cmd_wire::accounts::AuthStyle>,
    /// 模型名映射。
    pub models: store::Models,
}

/// `path` 那份表里每一行的 [`KeyFact`]（`accounts-list` 给每个 API 号带出去；这台那一份的路径是 [`machine_path`]）。
/// 读不动 / 解析不了 ⇒ 零条（坏文件不出声，同上）。
pub fn key_facts_at(path: &Path) -> Vec<KeyFact> {
    let Ok(Some(doc)) = read_doc(path) else {
        return Vec::new();
    };
    store::read_accounts(&doc)
        .into_iter()
        .map(|e| KeyFact {
            base_url: e.base_url,
            auth_style: match e.auth_style {
                store::AuthStyleSetting::Absent => Some(wire_style_of(store::AuthStyle::DEFAULT)),
                store::AuthStyleSetting::Known(s) => Some(wire_style_of(s)),
                store::AuthStyleSetting::Unknown => None,
            },
            models: e.models,
            id: e.id,
        })
        .collect()
}

/// 上游选择的凭据表：状态（读不出来 ⇒ `io_failed`、不覆盖；落点 · 读上限照表）。读成原文，解析那一步自己的话照说（`bad_file`）。
const KEY_FILE: crate::common::own_state::Doc<String> =
    crate::common::own_state::Doc::of(&relay_route_core::APIKEY_CREDENTIALS_FILE);

/// 读一次、解析一次。`Ok(None)` = 文件不在（还没配）；空文件 = 空对象。
fn read_doc(path: &Path) -> Result<Option<Map<String, Value>>, Said> {
    use crate::common::own_state::Read;
    let raw = match KEY_FILE.read_with(path, |b| Ok(String::from_utf8_lossy(&b).into_owned())) {
        Read::Present(s) => s,
        Read::Absent => return Ok(None),
        Read::Unreadable(why) => return Err(crate::common::said::Said::new("io_failed", why)),
    };
    store::parse(&raw)
        .map(Some)
        .map_err(|e| crate::common::said::Said::new("bad_file", e.said(path)))
}

/// 写一个号那一行不机密的几样（鉴权式 · Base URL · 模型名映射）：同一个合并函数、只改这一条的那几格；
/// 那一行里旧的 key 那一格摘掉（key 只住号目录）。
fn write_at(
    own: &Own,
    file: &OwnPath,
    id: &str,
    style: Option<store::AuthStyle>,
    base_url: Option<&str>,
    models: Option<&store::Models>,
) -> Result<(), Said> {
    // 本机那一份也由（本机）后端的这一处写，monitor 那侧的写口删了。
    rewrite_at(own, file, &|current| {
        let mut doc = store::drop_account_key(current, id);
        if let Some(s) = style {
            doc = store::merge_account_auth_style(&doc, id, s);
        }
        if let Some(url) = base_url {
            doc = store::merge_account_base_url(&doc, id, url);
        }
        if let Some(m) = models {
            doc = store::merge_account_models(&doc, id, m);
        }
        Some(doc)
    })
    .map(|_| ())
}

/// [`rewrite_at`] 收的那一步改动：拿写的这一刻读到的那一份，回新的那一份；回 `None` ⇒ 不用写。
type Rewrite<'a> = &'a dyn Fn(&Map<String, Value>) -> Option<Map<String, Value>>;

/// **这台机器上唯一的写者**（经 `Own`：建那一层目录 · 原子写 · 删 · 改名）。
/// `change` 回 `None` ⇒ 一个字节不动（回 `false`）。
fn rewrite_at(own: &Own, file: &OwnPath, change: Rewrite) -> Result<bool, Said> {
    let path = file.as_path();
    let dir = own.root().ok_or_else(|| {
        crate::common::said::Said::new("io_failed", copy_text("beOwnState.path.noHome", &[]))
    })?;
    // 只建**这一层**（数据目录 `~/.cc-monitor`，也是后端的家）：建的那一下只给本人；父目录是家目录，不在就说出来、不替它建。
    if let Err(e) = own.ensure_dir(&dir) {
        return Err(crate::common::said::Said::new(
            "io_failed",
            crate::common::said::Said::with_raw(
                copy_text(
                    "reason.fs.writeFailed",
                    &[
                        ("path", &dir.as_path().display().to_string()),
                        ("why", &copy_core::io_reason(e.kind())),
                    ],
                ),
                &e,
            ),
        ));
    }
    // 读—改—写整段在那个目录的跨进程锁里（`platform/lock.rs`）：两个后端进程同时给两个号写 key，
    //   从前后写的那一份整份盖掉先写的那一格（这一份连进程内锁都没有）。
    let held = own
        .lock(&dir)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    // ★ 写的这一刻读盘。解析不了 ⇒ `bad_file`，**不覆盖**。
    let current = read_doc(path)?.unwrap_or_default();
    let Some(merged) = change(&current) else {
        return Ok(false);
    };
    let text = store::to_pretty_json(&merged);
    // 出生即只给本人（`own_state`）：先按 umask 建出来再收窄，中间那一段里已经有明文了。
    own.write(file, &held, text.as_bytes())
        .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    Ok(true)
}

/// ★ 旧 key 表里的 key 一次搬进号目录（唯一一处；中转装表之前调，`super::Booted`）。key 只住号目录里那一家存 key 的那一格，
/// 这台 key 表只留端点 · 鉴权式 · 模型名映射。表里带 key 的每一行：
/// - 账号库里对不上号（`super::key_home` 答不出）⇒ 那一行原样留着，出一句；
/// - 号目录里已经是同一把 ⇒ 认它，只从表里摘；号目录里是另一把 ⇒ 照号目录（那一家自己登录写的算数），出一句，从表里摘；
/// - 号目录里没有 ⇒ 写进去（连同首启那一格，`oauth::store::put_api_key`）再从表里摘。
///
/// 有一个号写不成 ⇒ 表整份不动（下次起来再搬）。答说了几句（判据数得着；一个字节的 key 都不进这几句）。
pub fn migrate_keys(
    own: &Own,
    book: Option<&acct_core::AccountBook>,
    home: Option<&Path>,
    out: &mut dyn std::io::Write,
) -> usize {
    use copy_core::{Discard, Why};
    let Ok(file) = own_file(own) else {
        return 0;
    };
    let Ok(Some(doc)) = read_doc(file.as_path()) else {
        return 0;
    };
    let mut said = 0usize;
    let mut moved: Vec<String> = Vec::new();
    let mut failed = false;
    for r in store::read_accounts(&doc) {
        let Some(key) = r.key.filter(SecretKey::is_configured) else {
            continue;
        };
        let Some((face, key_file)) = super::key_home(book, home, &r.id) else {
            writeln!(
                out,
                "[apikey] key move: no matching account for row {:?}; its key stays in the table",
                r.id
            )
            .discard(Why::Diag);
            said += 1;
            continue;
        };
        match crate::accounts::oauth::store::api_key_at(&key_file, &face) {
            Some(there) if there.same_secret(&key) => moved.push(r.id),
            Some(_) => {
                writeln!(
                    out,
                    "[apikey] key move: account {:?} already holds a different key; keeping that one",
                    r.id
                )
                .discard(Why::Diag);
                said += 1;
                moved.push(r.id);
            }
            None => match crate::accounts::oauth::store::put_api_key(own, &key_file, &face, &key) {
                Ok(()) => moved.push(r.id),
                Err(fail) => {
                    writeln!(
                        out,
                        "[apikey] key move: account {:?} could not be written: {}",
                        r.id,
                        fail.logged()
                    )
                    .discard(Why::Diag);
                    said += 1;
                    failed = true;
                }
            },
        }
    }
    if failed {
        writeln!(
            out,
            "[apikey] key move: not every key could be moved; the table is left as it is and the move is tried again next start"
        )
        .discard(Why::Diag);
        return said + 1;
    }
    if moved.is_empty() {
        return said;
    }
    let done = rewrite_at(own, &file, &|current| {
        let mut doc = current.clone();
        for id in &moved {
            // 顶层那一把（旧的单 key 文件，读成 `default` 那一行）：摘掉 key，顶层的端点挪进 `accounts.default`，那一行照旧在表里。
            if id == store::LEGACY_ACCOUNT_ID && doc.contains_key(store::KEY_FIELD) {
                doc.remove(store::KEY_FIELD);
                if let Some(url) = doc
                    .remove(store::BASE_URL_FIELD)
                    .and_then(|v| v.as_str().map(str::to_string))
                {
                    doc = store::merge_account_base_url(&doc, id, &url);
                }
            }
            doc = store::drop_account_key(&doc, id);
        }
        Some(doc)
    });
    if let Err(fail) = done {
        writeln!(
            out,
            "[apikey] key move: keys are in the account directories but the table could not be rewritten: {}",
            fail.logged()
        )
        .discard(Why::Diag);
        said += 1;
    }
    said
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/relay/file_face_tests.rs"]
mod tests;
