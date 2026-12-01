//! 账号清单（`~/.cc-monitor/accounts/accounts.json`，schema v1）的**模型与读写** —— 纯：文本进、文本出，不碰盘。
//! 账号库在哪由家决定，清单里不记它；每个号的 `configDir` 照旧写绝对路径。
//!
//! 盘上那一份是用户的活数据，原样接着用：认得的格改，认不得的格（顶层与每个号上的）原样留着写回去；
//! 形状不合规矩的号（名字或配置目录过不了）整条原样留着、不去动它。
//! 账号 0（「不设 `CLAUDE_CONFIG_DIR`」这个状态）不是注册项：读时丢掉、写时在数组末尾合成一条（没有 `configDir` 键）。
//! 读的那几处（换号 · 起会话 · 账号清单）要的是盘上原样那一面：号表 [`Manifest::book`]（含账号 0 那一条，照清单顺序）。
//! 这份文件全后端只经 `scan::manifest_at` 读（剥 BOM · 上限 · 版本闸在那里与这里），不另写解析器。

use acct_core::BARE_ACCOUNT;
use serde_json::{Map, Value};

/// 这份清单的声明（落点 · 读上限 · 版本只住声明表那一行 `relay_route_core::ACCOUNTS_MANIFEST_FILE`）：
/// 版本闸与写回的 `version` 都是它的版本（读的上限 `scan` 照同一行取）。
const MANIFEST_DOC: crate::common::own_state::Doc<Value> =
    crate::common::own_state::Doc::of(&relay_route_core::ACCOUNTS_MANIFEST_FILE);

/// 读得懂、也照写的那一版（不认的版本不是错误，是「这份清单不归本模块改」）。
const SCHEMA: u64 = MANIFEST_DOC.version() as u64;

/// 一个具名的号。
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub name: String,
    pub email: String,
    pub config_dir: String,
    pub is_default: bool,
    /// 盘上 `authKind` 那一格原样（缺席 = 旧清单 = 订阅号）。
    pub auth_kind: Option<String>,
    /// 号色那一格（令牌表 `--acct-c<格>` 的第几格）：加号时分（[`Manifest::with_colors`]），存在盘上 `color`；旧清单没有 ⇒ `None`，常驻那一个补一次。
    pub color: Option<u8>,
    /// 这个号是哪一家的号（盘上 `agent` 那一格，线上 `agent_kind`）；缺席 ⇒ `None`，归缺省那一家（`agents::account_kind`）。建号时照请求里的家写上。
    pub agent: Option<String>,
    /// 这个号上本模块不认得的键（原样写回）。
    pub extra: Map<String, Value>,
}

impl Account {
    pub(crate) fn is_api_key(&self) -> bool {
        acct_core::auth_kind_from_manifest(self.auth_kind.as_deref())
            == acct_core::AUTH_KIND_API_KEY
    }
}

/// 清单里的一条。
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Managed(Account),
    /// 形状不合规矩的那条：原样留着、原样写回，不参与任何改动。
    Kept(Value),
}

/// 整份清单。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Manifest {
    pub shared_store: Option<String>,
    pub entries: Vec<Entry>,
    /// 账号 0（写时合成的那一条）的号色：读时从那一条上取下来，写时放回去。
    pub zero_color: Option<u8>,
    /// 顶层本模块不认得的键（如 `claudeVersionPinned`），原样写回。
    pub extra: Map<String, Value>,
    /// 盘上 `updatedAt` 那一格（只读：写时由 [`Self::render`] 的 `updated_at` 重写）。
    pub updated_at: Option<String>,
    /// 这台的号表（只读那一面，全仓唯一的一张 `acct_core::AccountBook`）：盘上原样、照清单顺序、含账号 0 那一条；
    /// 换号 · 起会话 · 账号清单都照它列号。写时不经它（[`Self::render`] 只看上面那几格；改过的清单写回去、重读才更新）。
    pub book: acct_core::AccountBook,
}

/// 盘上一条号读成号表那一行。缺 `name` · 那几格类型不对 · `configDir` 过不了配置目录那一关（任一平台形：Windows 上的
/// `ccm --account` 也读这份）⇒ 这一条不列（写侧那一面照旧原样留着它）。
fn book_row_of(item: &Value) -> Option<acct_core::ManifestAccount> {
    let o = item.as_object()?;
    // 可缺的文本格：缺席 / null ⇒ `None`；是别的类型 ⇒ 这一条不列。
    let text = |k: &str| -> Option<Option<String>> {
        match o.get(k) {
            None | Some(Value::Null) => Some(None),
            Some(Value::String(s)) => Some(Some(s.clone())),
            Some(_) => None,
        }
    };
    let config_dir = text("configDir")?;
    if config_dir
        .as_deref()
        .is_some_and(|c| !acct_core::config_dir_ok(c))
    {
        return None;
    }
    Some(acct_core::ManifestAccount {
        name: o.get("name")?.as_str()?.to_string(),
        email: text("email")?,
        config_dir,
        is_default: match o.get("isDefault") {
            None => false,
            Some(v) => v.as_bool()?,
        },
        mode: text("mode")?,
        auth_kind: text("authKind")?,
        agent: text("agent")?,
    })
}

/// 顶层本模块认得（每次写都重算或原样处置）的键。
const TOP_KEYS: &[&str] = &["version", "updatedAt", "sharedStore", "accounts"];
/// 每个号上本模块认得的键。`mode` 每次写都按配置目录重算。
const ACCOUNT_KEYS: &[&str] = &[
    "name",
    "email",
    "configDir",
    "isDefault",
    "mode",
    "authKind",
    "color",
    "agent",
];

/// 号色几格：照令牌表现数 `--acct-c<格>:` 那几行（号色只在 `tokens.css` 写一次，界面 · 手机都照它）。
pub(crate) const COLOR_SLOTS: u8 =
    acct_slots(include_str!("../../../shared/theme/tokens.css").as_bytes());

/// 数 `--acct-c` 紧跟数字的定义有几条（编译期跑）。
const fn acct_slots(css: &[u8]) -> u8 {
    const NEEDLE: &[u8] = b"--acct-c";
    let mut n: u8 = 0;
    let mut i = 0;
    while i + NEEDLE.len() < css.len() {
        let mut j = 0;
        while j < NEEDLE.len() && css[i + j] == NEEDLE[j] {
            j += 1;
        }
        if j == NEEDLE.len() {
            let mut k = i + j;
            while k < css.len() && css[k].is_ascii_digit() {
                k += 1;
            }
            if k > i + j && k < css.len() && css[k] == b':' {
                n += 1;
            }
        }
        i += 1;
    }
    n
}

/// 号色格都用了时的兜底：名字 ⇒ 一格（FNV-1a 32 位，模 [`COLOR_SLOTS`]）。号色只在这里按名字算，界面只画清单里那一格。
pub fn color_fallback(name: &str) -> u8 {
    let h = cmd_wire::fnv::fnv1a32(name.as_bytes());
    u8::try_from(h % u32::from(COLOR_SLOTS)).unwrap_or(0)
}

/// 盘上 `color` 那一格：在 `0..COLOR_SLOTS` 里的整数才认，别的当没有（会被重新分）。
fn color_of(v: &Value) -> Option<u8> {
    v.get("color")
        .and_then(Value::as_u64)
        .and_then(|c| u8::try_from(c).ok())
        .filter(|c| *c < COLOR_SLOTS)
}

/// 一个名字能不能当账号名（与 `ccm … --account <名>` 同一条规则）。
pub(crate) fn name_ok(name: &str) -> bool {
    shell_quote_core::account_name_ok(name)
}

/// 账号目录能不能交给下游拼命令（这台那一形：绝对 · 无 `..` · 无元字符 / 控制符 / 视觉欺骗字符；平台差异住 `platform::acct_view`）。
pub(crate) fn config_dir_ok(dir: &str) -> bool {
    crate::platform::acct_view::config_dir_ok(dir)
}

impl Manifest {
    /// 解析盘上那份。版本不是 1 / 不是 JSON 对象 ⇒ `Err`（这份清单不归本模块改）。
    pub(crate) fn parse(text: &str) -> Result<Manifest, String> {
        let body = text.strip_prefix('\u{feff}').unwrap_or(text);
        let root: Value = serde_json::from_str(body).map_err(|e| {
            crate::common::said::IntoNote::into_note(crate::common::said::Said::with_raw(
                copy_core::copy_text("beAccountsQuery.loadManifest.badJson", &[]),
                e,
            ))
        })?;
        let Value::Object(obj) = root else {
            return Err(copy_core::copy_text("beAcctModel.parse.notObject", &[]));
        };
        match obj.get("version").and_then(Value::as_u64) {
            Some(v) if v == SCHEMA => {}
            Some(v) => {
                return Err(copy_core::copy_text(
                    "beAccountsQuery.loadManifest.badVersion",
                    &[("v", &v.to_string())],
                ));
            }
            None => {
                return Err(copy_core::copy_text(
                    "beAccountsQuery.loadManifest.noVersion",
                    &[],
                ))
            }
        }
        let text_of = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
        let mut m = Manifest {
            shared_store: text_of("sharedStore"),
            updated_at: text_of("updatedAt"),
            ..Manifest::default()
        };
        for (k, v) in &obj {
            if !TOP_KEYS.contains(&k.as_str()) {
                m.extra.insert(k.clone(), v.clone());
            }
        }
        if let Some(arr) = obj.get("accounts").and_then(Value::as_array) {
            m.book.accounts = arr.iter().filter_map(book_row_of).collect();
            for item in arr {
                if is_zero_entry(item) {
                    m.zero_color = color_of(item);
                    continue;
                }
                m.entries.push(match account_of(item) {
                    Some(a) => Entry::Managed(a),
                    None => Entry::Kept(item.clone()),
                });
            }
        }
        Ok(m)
    }

    /// 写回去的全文。`zero_email` = 账号 0 此刻的登录邮箱（`$HOME/.claude.json` 里读的；没有就空串）。
    pub(crate) fn render(&self, shared_store: &str, zero_email: &str, updated_at: &str) -> String {
        let mut top: Vec<(String, Value)> = vec![
            ("version".into(), Value::from(SCHEMA)),
            ("updatedAt".into(), Value::from(updated_at)),
            ("sharedStore".into(), Value::from(shared_store)),
        ];
        top.extend(self.extra.iter().map(|(k, v)| (k.clone(), v.clone())));
        let mut rows: Vec<String> = self
            .entries
            .iter()
            .map(|e| match e {
                Entry::Kept(v) => v.to_string(),
                Entry::Managed(a) => {
                    let mut kv: Vec<(String, Value)> = vec![
                        ("name".into(), Value::from(a.name.as_str())),
                        ("email".into(), Value::from(a.email.as_str())),
                        ("configDir".into(), Value::from(a.config_dir.as_str())),
                        ("isDefault".into(), Value::from(a.is_default)),
                        (
                            "mode".into(),
                            Value::from(if a.config_dir == shared_store {
                                "in-place"
                            } else {
                                "isolated"
                            }),
                        ),
                    ];
                    if let Some(k) = &a.auth_kind {
                        kv.push(("authKind".into(), Value::from(k.as_str())));
                    }
                    if let Some(c) = a.color {
                        kv.push(("color".into(), Value::from(c)));
                    }
                    if let Some(k) = &a.agent {
                        kv.push(("agent".into(), Value::from(k.as_str())));
                    }
                    kv.extend(a.extra.iter().map(|(k, v)| (k.clone(), v.clone())));
                    inline_object(&kv)
                }
            })
            .collect();
        let mut zero: Vec<(String, Value)> = vec![
            ("name".into(), Value::from(BARE_ACCOUNT)),
            ("email".into(), Value::from(zero_email)),
            ("isDefault".into(), Value::from(false)),
            ("mode".into(), Value::from("bare")),
        ];
        if let Some(c) = self.zero_color {
            zero.push(("color".into(), Value::from(c)));
        }
        rows.push(inline_object(&zero));
        let mut out = String::from("{\n");
        for (k, v) in &top {
            out.push_str(&format!("  {}: {},\n", Value::from(k.as_str()), v));
        }
        out.push_str("  \"accounts\": [\n");
        out.push_str(
            &rows
                .iter()
                .map(|r| format!("    {r}"))
                .collect::<Vec<_>>()
                .join(",\n"),
        );
        out.push_str("\n  ]\n}\n");
        out
    }

    pub fn managed(&self) -> impl Iterator<Item = &Account> {
        self.entries.iter().filter_map(|e| match e {
            Entry::Managed(a) => Some(a),
            Entry::Kept(_) => None,
        })
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Account> {
        self.managed().find(|a| a.name == name)
    }

    /// 这个名字在清单里有没有人占着（含原样留着的那几条）。
    pub(crate) fn name_taken(&self, name: &str) -> bool {
        self.entries.iter().any(|e| match e {
            Entry::Managed(a) => a.name == name,
            Entry::Kept(v) => v.get("name").and_then(Value::as_str) == Some(name),
        })
    }

    /// 加一个号（追加在末尾：按下标取账号的地方下标都不变）；它（与还没有色的号）分到号色（[`Manifest::with_colors`]）。
    pub(crate) fn with_added(&self, a: Account) -> Manifest {
        let mut m = self.clone();
        m.entries.push(Entry::Managed(a));
        m.with_colors()
    }

    /// 还有号没分到号色（账号 0 也算）：旧清单 ⇒ 常驻那一个补一次。
    pub(crate) fn needs_colors(&self) -> bool {
        self.zero_color.is_none() || self.managed().any(|a| a.color.is_none())
    }

    /// 给没有号色的号分色（唯一一处）：照库序（具名的号在前、账号 0 在末尾），每个分第一个没人占的格；
    /// 已有的色不动（删号不挪别人的色），原样留着那几条占的格也不给；号色格都占了 ⇒ 按名字哈希兜底（[`color_fallback`]）。
    pub fn with_colors(&self) -> Manifest {
        let mut m = self.clone();
        let mut taken: Vec<u8> = m
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::Managed(a) => a.color,
                Entry::Kept(v) => color_of(v),
            })
            .chain(m.zero_color)
            .collect();
        let mut pick = |name: &str| {
            let c = (0..COLOR_SLOTS)
                .find(|c| !taken.contains(c))
                .unwrap_or_else(|| color_fallback(name));
            taken.push(c);
            c
        };
        for e in &mut m.entries {
            if let Entry::Managed(a) = e {
                if a.color.is_none() {
                    a.color = Some(pick(&a.name));
                }
            }
        }
        if m.zero_color.is_none() {
            m.zero_color = Some(pick(BARE_ACCOUNT));
        }
        m
    }

    /// 只留一个默认号。
    pub(crate) fn with_default(&self, name: &str) -> Manifest {
        let mut m = self.clone();
        for e in &mut m.entries {
            if let Entry::Managed(a) = e {
                a.is_default = a.name == name;
            }
        }
        m
    }

    /// 删一个号；删掉的是默认号而还有别的号 ⇒ 第一个号接着当默认（`ccm` 裸起要有个默认号）。
    /// 回 `(新清单, 新默认号)`。
    pub fn without(&self, name: &str) -> (Manifest, Option<String>) {
        let was_default = self.find(name).is_some_and(|a| a.is_default);
        let mut m = self.clone();
        m.entries
            .retain(|e| !matches!(e, Entry::Managed(a) if a.name == name));
        if was_default {
            if let Some(first) = m.managed().next().map(|a| a.name.clone()) {
                return (m.with_default(&first), Some(first));
            }
        }
        (m, None)
    }

    /// 改一个号的邮箱。
    pub(crate) fn with_email(&self, name: &str, email: &str) -> Manifest {
        let mut m = self.clone();
        for e in &mut m.entries {
            if let Entry::Managed(a) = e {
                if a.name == name {
                    a.email = email.to_string();
                }
            }
        }
        m
    }
}

/// 账号 0 那一条：名字是 `0`、没有 `configDir` 键（写时合成的，读回时丢掉）。
fn is_zero_entry(v: &Value) -> bool {
    v.get("name").and_then(Value::as_str) == Some(BARE_ACCOUNT) && v.get("configDir").is_none()
}

/// 一条认得出来的号；名字 / 配置目录过不了规矩 ⇒ `None`（整条原样留着）。
fn account_of(v: &Value) -> Option<Account> {
    let o = v.as_object()?;
    let name = o.get("name")?.as_str()?;
    let dir = o.get("configDir")?.as_str()?;
    if !name_ok(name) || !config_dir_ok(dir) {
        return None;
    }
    let email = match o.get("email") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return None,
    };
    let is_default = match o.get("isDefault") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return None,
    };
    let auth_kind = match o.get("authKind") {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return None,
    };
    let agent = match o.get("agent") {
        None => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return None,
    };
    let extra = o
        .iter()
        .filter(|(k, _)| !ACCOUNT_KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Some(Account {
        name: name.to_string(),
        email,
        config_dir: dir.trim_end_matches('/').to_string(),
        is_default,
        auth_kind,
        color: color_of(v),
        agent,
        extra,
    })
}

/// 一个 JSON 对象写成一行，键按给的顺序。
fn inline_object(kv: &[(String, Value)]) -> String {
    let body: Vec<String> = kv
        .iter()
        .map(|(k, v)| format!("{}: {}", Value::from(k.as_str()), v))
        .collect();
    format!("{{ {} }}", body.join(", "))
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/manage/model_tests.rs"]
mod tests;
