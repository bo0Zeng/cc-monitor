//! 要求：推送公钥是本机后端帧命令 `pubkey-push {machine}`（那一台按名字照机器表问，跳板照表找），
//! 写 `authorized_keys` 只经那台后端；那台后端不在 ⇒ 这件事不发生（先装后端），「monitor 零 SSH」。
//!
//! # 两条帧命令，两台各一条
//!
//! - **`pubkey-push {machine, pubKeyPath?}`**（本机常驻后端答）：读本机那份 `.pub`（显式给的 · 否则私钥同名 `.pub`）→
//!   [`sanitize_public_key`] → 问**那台后端** `authorized-keys-add {key}`；没问成照结局三态（没发出 `offline` · 那台说了 · 不知道 `unsure`），
//!   那一句照问不到的那一句。
//! - **`authorized-keys-add {key}`**（被写那台答）：[`plan_authorized_keys`] 算（同一把按算法 ＋ 主体认，带选项段的也算已有）
//!   → 经这台自己的文件管理面写（[`door::edit`]，CAS ＋ 建父目录）
//!   → `.ssh` 700 · `authorized_keys` 600。
//!
//! 校验 · 规划两个纯函数都在这里；界面那一侧没有 Tauri 命令做这件事。
//!
//! # 买不到的
//!
//! - 纯密码冷 onboarding：拨号只做 publickey / agent 鉴权（不做密码鉴权）⇒ 已有 key / agent 访问权、那台后端装上了，才追加 / 轮换新公钥。
//! - `pubKeyPath` 是本机那台的路径（界面 · 本机后端同一台）；读它不经文件管理面（那是「这台自己的用户文件」的写面，读本机一份公钥不写）。

use crate::platform::fs::Ro;
use copy_core::copy_text;

use crate::common::door::{self, Door};

/// 推送结果：key 是新加的还是本就存在。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "lowercase")]
pub(crate) enum PushOutcome {
    Added,
    Already,
}

/// `authorized_keys` 在家目录底下住哪。
const SSH_DIR: &str = ".ssh";
const AUTH_FILE: &str = "authorized_keys";

/// 本机那份 `.pub` 一次最多读多少（公钥一行几百字节；超了就不是公钥）：超了拒、回那一句，一个字节不推。
const PUB_READ_MAX: cap_core::Cap = cap_core::Cap {
    bytes: 64 * 1024,
    over: cap_core::Over::Reject,
};

/// 看着像一个公钥类型名（ssh 那几族：普通钥匙 · 证书 · 已弃用的 DSA 都算）：认 `authorized_keys` 一行里哪一格是钥匙、哪一格是选项段用；
/// 收不收由 [`accepted`] 判。选项名（`restrict` · `from=…` · `no-pty` …）一个都不以这几样打头。
fn is_key_type_name(t: &str) -> bool {
    t.starts_with("ssh-")
        || t.starts_with("ecdsa-sha2-")
        || t.starts_with("sk-ssh-")
        || t.starts_with("sk-ecdsa-")
        || t.starts_with("rsa-sha2-")
}

/// 收的那几种：ed25519 · ecdsa · rsa · 两种 sk。DSA（已弃用）· 证书 · 认不出的（`Other`）不收。
fn accepted(a: &russh::keys::ssh_key::Algorithm) -> bool {
    use russh::keys::ssh_key::Algorithm as A;
    matches!(
        a,
        A::Ed25519 | A::Ecdsa { .. } | A::Rsa { .. } | A::SkEd25519 | A::SkEcdsaSha2NistP256
    )
}

/// 校验公钥行时的拒绝原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SanitizeKeyErr {
    Empty,
    Multiline,
    ControlChars,
    UnknownType,
    /// 认得出、但不收的那几种：DSA（已弃用）· 证书。
    NotAccepted,
    NoBody,
    /// 主体里有 base64 以外的字符。
    BadBody,
    /// 主体字符集对，却解不开、或解出来的算法与类型名对不上。
    Unreadable,
}

impl SanitizeKeyErr {
    pub(crate) fn into_said(self) -> String {
        match self {
            Self::Empty => copy_text("rsPubkey.sanitizePublicKey.empty", &[]),
            Self::Multiline => copy_text("rsPubkey.sanitizePublicKey.multiline", &[]),
            Self::ControlChars => copy_text("rsPubkey.sanitizePublicKey.controlChars", &[]),
            Self::UnknownType => copy_text("rsPubkey.sanitizePublicKey.unknownType", &[]),
            Self::NotAccepted => copy_text("rsPubkey.sanitizePublicKey.notAccepted", &[]),
            Self::NoBody => copy_text("rsPubkey.sanitizePublicKey.noBody", &[]),
            Self::BadBody => copy_text("rsPubkey.sanitizePublicKey.badBody", &[]),
            Self::Unreadable => copy_text("rsPubkey.sanitizePublicKey.unreadable", &[]),
        }
    }
}

/// 校验 ＋ 规范化公钥行。取**唯一**非空行（多于一行非空 ⇒ `Err`，防第二行注入）；去首尾空白；
/// 拒空 / 含控制字符；类型名得是收的那几种（[`accepted`]：DSA · 证书不收），主体得照 OpenSSH 解得开、
/// 里面写的算法跟类型名对得上（`PublicKey::from_openssh`）。回规范化单行 key。**纯函数**。
pub(crate) fn sanitize_public_key(raw: &str) -> Result<String, SanitizeKeyErr> {
    let non_empty: Vec<&str> = raw
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    match non_empty.len() {
        0 => return Err(SanitizeKeyErr::Empty),
        1 => {}
        _ => return Err(SanitizeKeyErr::Multiline),
    }
    let key = non_empty[0];
    if key.chars().any(|c| c.is_control()) {
        return Err(SanitizeKeyErr::ControlChars);
    }
    let (ktype, rest) = split_field(key);
    let (blob, comment) = split_field(rest);
    // 证书的类型名（OpenSSH 一律 `*-cert-v01@openssh.com`）解析出来是 `Other`，先认它：不收。
    if ktype.ends_with("-cert-v01@openssh.com") {
        return Err(SanitizeKeyErr::NotAccepted);
    }
    match russh::keys::ssh_key::Algorithm::new(ktype) {
        Ok(a) if accepted(&a) => {}
        // 认得出、却不在名单里（DSA）；`Other` 是认不出的名字，归认不出。
        Ok(a) if !matches!(a, russh::keys::ssh_key::Algorithm::Other(_)) => {
            return Err(SanitizeKeyErr::NotAccepted)
        }
        _ => return Err(SanitizeKeyErr::UnknownType),
    }
    if blob.is_empty() {
        return Err(SanitizeKeyErr::NoBody);
    }
    if !blob
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        return Err(SanitizeKeyErr::BadBody);
    }
    // 三格之间多余的空格并成一个（解析只认单个空格做分隔；写进那台的也是这一形）。
    let line = if comment.is_empty() {
        format!("{ktype} {blob}")
    } else {
        format!("{ktype} {blob} {comment}")
    };
    // 解一遍：截了一截 · 换了类型名 · 不是一把钥匙的主体都在这里拒；解出来的算法再过一次名单（类型名与主体已核过一致）。
    match russh::keys::PublicKey::from_openssh(&line) {
        Ok(k) if accepted(&k.algorithm()) => Ok(line),
        _ => Err(SanitizeKeyErr::Unreadable),
    }
}

/// `authorized_keys` 里的分隔：OpenSSH 只认空格与制表符（别的空白字符不算分隔）。
fn is_sep(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// 去掉打头的分隔，切下头一格：(那一格, 剩下的、去掉打头分隔)。
fn split_field(s: &str) -> (&str, &str) {
    let s = s.trim_start_matches(is_sep);
    let end = s.find(is_sep).unwrap_or(s.len());
    (&s[..end], s[end..].trim_start_matches(is_sep))
}

/// `authorized_keys` 一行里生效的那把钥匙（算法名 ＋ 主体）：空行 · `#` 注释行 ⇒ `None`；行首的选项段跳过
/// （照 OpenSSH：引号里的分隔不算，`\"` 是转义的引号）；首尾空白 · 行尾 `\r` 不算。
/// 选项段里有 `cert-authority` 的那一行只把这把钥匙当签证书的 CA、拿它直接登录不认 ⇒ `None`（不算已有）。
/// 认不出钥匙那一格（引号没闭合 · 只有选项）⇒ `None`。**纯函数**。
fn key_of_line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_matches(|c| is_sep(c) || c == '\r');
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let rest = if is_key_type_name(split_field(line).0) {
        line
    } else {
        let end = options_end(line);
        if is_ca_only(&line[..end]) {
            return None;
        }
        &line[end..]
    };
    let (ktype, rest) = split_field(rest);
    let (blob, _) = split_field(rest);
    (is_key_type_name(ktype) && !blob.is_empty()).then_some((ktype, blob))
}

/// 行首选项段在哪儿结束（照 OpenSSH 的 sshkey_advance_past_options：`\"` 两个字一起跳过、引号内外都算；
/// 引号外头一个分隔就是结尾；没有 ⇒ 行尾）。
fn options_end(line: &str) -> usize {
    let mut quoted = false;
    let mut chars = line.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|&(_, n)| n == '"') {
            chars.next();
        } else if c == '"' {
            quoted = !quoted;
        } else if !quoted && is_sep(c) {
            return i;
        }
    }
    line.len()
}

/// 选项段里有没有 `cert-authority`（选项名不分大小写；引号里的不算选项名）。
fn is_ca_only(options: &str) -> bool {
    let mut quoted = false;
    let mut start = 0;
    let mut names = Vec::new();
    let mut chars = options.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|&(_, n)| n == '"') {
            chars.next();
        } else if c == '"' {
            quoted = !quoted;
        } else if !quoted && c == ',' {
            names.push(&options[start..i]);
            start = i + 1;
        }
    }
    names.push(&options[start..]);
    names.iter().any(|o| {
        o.split('=')
            .next()
            .is_some_and(|n| n.eq_ignore_ascii_case("cert-authority"))
    })
}

/// 两格（算法名 ＋ 主体）是不是同一把钥匙：字面相同，或两边都解得开、解出来的钥匙相同。
fn same_key(a: (&str, &str), b: (&str, &str)) -> bool {
    if a == b {
        return true;
    }
    let parse =
        |(t, k): (&str, &str)| russh::keys::PublicKey::from_openssh(&format!("{t} {k}")).ok();
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => x.key_data() == y.key_data(),
        _ => false,
    }
}

/// 把一行公钥并进 `authorized_keys` 的原文：已有**同一把钥匙**（算法名 ＋ 主体相同，[`key_of_line`]；
/// 带选项段的 · 注释不同的都算）⇒ `Already`、不写 —— 不追加一行没有限制的，把那一行上的限制绕开；
/// 否则末行没换行先补一个再追加 ⇒ `Added`。**纯函数**。
pub(crate) fn plan_authorized_keys(
    existing: Option<&str>,
    key: &str,
) -> (PushOutcome, Option<String>) {
    let text = existing.unwrap_or("");
    if let Some(ours) = key_of_line(key) {
        if text
            .lines()
            .filter_map(key_of_line)
            .any(|theirs| same_key(ours, theirs))
        {
            return (PushOutcome::Already, None);
        }
    }
    let sep = if !text.is_empty() && !text.ends_with('\n') {
        "\n"
    } else {
        ""
    };
    (PushOutcome::Added, Some(format!("{text}{sep}{key}\n")))
}

/// `authorized-keys-add {key}`（被写那台）：算 → 经这台自己的文件管理面写 → 收紧权限。
pub(crate) fn answer_add(
    d: &dyn Door,
    req: &KeyAddReq,
) -> Result<KeyAdded, crate::common::said::Said> {
    let key = sanitize_public_key(&req.key)
        .map_err(|e| crate::common::said::Said::new("refused", e.into_said()))?;
    let home = door::home(d).map_err(|e| e.recoded("io_failed"))?;
    let rel = format!("{SSH_DIR}/{AUTH_FILE}");
    let mut outcome = PushOutcome::Already;
    door::edit(d, &home, &rel, false, true, |existing| {
        let (o, next) = plan_authorized_keys(existing, &key);
        outcome = o;
        Ok(next)
    })
    .map_err(|e| e.recoded("io_failed"))?;
    door::chmod(d, &home, SSH_DIR, 0o700)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    door::chmod(d, &home, &rel, 0o600)
        .map_err(|e| crate::common::said::Said::new("io_failed", e))?;
    Ok(KeyAdded {
        outcome,
        said: added_said(outcome),
    })
}

/// 被写那台说的那一句（不带路径：手机推的是手上那把，没有本机文件）。**纯函数**。
pub(crate) fn added_said(outcome: PushOutcome) -> String {
    match outcome {
        PushOutcome::Added => copy_text("mobKeyPush.result.added", &[]),
        PushOutcome::Already => copy_text("mobKeyPush.result.already", &[]),
    }
}

/// `authorized-keys-add` 的入参：一行公钥（本条自己也校验一遍）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(deny_unknown_fields)]
pub struct KeyAddReq {
    pub(crate) key: String,
}

/// `authorized-keys-add` 的应答。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct KeyAdded {
    /// 加上了 · 本来就有：本机后端照它配带路径的那一句（[`pushed_said`]）。
    pub(crate) outcome: PushOutcome,
    /// 屏上那一句（不带路径，[`added_said`]）：手机照摆。
    pub(crate) said: String,
}

crate::wire::typed::codes! {
    /// `authorized-keys-add` 的码：那一行不是一把公钥 · 读写那份文件没成。
    pub enum KeyAddErr {
        Refused = "refused",
        IoFailed = "io_failed",
    }
}

/// `authorized-keys-add`（被写那台答）：算经本文件，写经文件管理面（CAS ＋ 建父目录 ＋ 700 / 600）。
pub struct AuthorizedKeysAdd;

impl crate::wire::typed::Command for AuthorizedKeysAdd {
    const NAME: &'static str = "authorized-keys-add";
    type Req = KeyAddReq;
    type Reply = KeyAdded;
    type Err = KeyAddErr;
}

impl crate::wire::typed::Handle for AuthorizedKeysAdd {
    type Needs = crate::wire::typed::needs::Files;
    fn run(
        req: KeyAddReq,
        cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> impl std::future::Future<Output = Result<KeyAdded, KeyAddErr>> + Send + 'static {
        let (_cx, needs) = cx.split();
        async move {
            let files = needs;

            answer_add(files, &req).map_err(crate::wire::typed::of_fail_with(KeyAddErr::IoFailed))
        }
    }
}

/// 本机那份 `.pub` 在哪：显式给的 ⇒ 它；否则私钥同名 `.pub`；都没有 ⇒ 说一句（界面让用户挑文件）。**纯函数**。
pub(crate) fn pub_key_path(
    explicit: Option<&str>,
    key_path: Option<&str>,
) -> Result<String, String> {
    explicit
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .or_else(|| {
            key_path
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(|kp| format!("{kp}.pub"))
        })
        .ok_or_else(|| copy_text("rsPubkey.pushPublicKey.noKey", &[]))
}

/// 问那台的那一条路（生产 = [`Wire`]；判据用替身数「问了谁、交了什么」）。
pub(crate) trait Reach: Send + Sync {
    /// 问那台后端 `authorized-keys-add {key}`，回它的结局；问不到 ⇒ 那一码那一句（跳板不对 ⇒ `bad_jump`）。
    fn ask_add<'a>(
        &'a self,
        machine: &'a str,
        key: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<PushOutcome, crate::common::said::Said>>
                + Send
                + 'a,
        >,
    >;
}

/// 生产那一条路：`remote_ask`（按名字照机器表问那台后端）。
pub(crate) struct Wire;

impl Reach for Wire {
    fn ask_add<'a>(
        &'a self,
        machine: &'a str,
        key: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<PushOutcome, crate::common::said::Said>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            // 先组拨号：组不出（机器表里没有 · 那一项写坏了）就是一问都没发 ⇒ `offline`；跳板不对照交 `bad_jump`（同 `remote_ask::hop`）。
            crate::dial::remote_ask::REACH
                .dial(machine)
                .map_err(|s| match s.code.as_deref() {
                    Some("bad_jump") => s,
                    _ => s.recoded("offline"),
                })?;
            let req = KeyAddReq {
                key: key.to_string(),
            };
            crate::dial::remote_ask::ask_json::<AuthorizedKeysAdd>(
                machine,
                &req,
                // 回包里没有时刻（只有 `outcome` 与 `said`）。
                &crate::common::time::Tz::default(),
                &crate::dial::remote_ask::REACH,
                &crate::dial::remote_ask::DialRemote,
            )
            .await
            .map(|r| r.outcome)
        })
    }
}

/// `pubkey-push` 的入参：那一台（按它的名字照机器表问；私钥那一格给默认的 `.pub`）＋ 本机那份 `.pub` 的路径。
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PubkeyPushReq {
    /// 设置页表单里那台（问的是机器表里同名那一台）。
    pub(crate) machine: crate::dial::Host,
    /// 本机那份 `.pub` 的路径；缺 / 空 ⇒ 私钥同名 `.pub`（两样都没有 ⇒ `refused`，界面让人挑文件）。
    #[serde(default)]
    #[cfg_attr(any(test, feature = "ts"), ts(optional = nullable))]
    pub(crate) pub_key_path: Option<String>,
}

/// `pubkey-push` 的应答。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
#[serde(rename_all = "camelCase")]
pub struct PubkeyPushed {
    /// 屏上那一句：加上了 · 本来就有，都带推的是哪一份（[`pushed_said`]）；界面照摆。
    pub(crate) said: String,
}

crate::wire::typed::codes! {
    /// `pubkey-push` 的码（问那台没问成的照结局三态分，[`ask_failed`]）。
    pub enum PushErr {
        /// 跳板查无 / 成环：一问都没发。
        BadJump = "bad_jump",
        /// 那份 `.pub` 找不到 / 不是公钥（本机拒的，或那台拒的）。
        Refused = "refused",
        /// 那台说没加上（写那份文件没成）。
        Failed = "failed",
        /// 那条命令没到那台跑（机器表里没有 · 通道没开起来 · 那台后端不认这条命令）：那台一个字节没写。
        Offline = "offline",
        /// 交出去之后没等到能读的回话（链路中途断 · 回话超时 · 回包解不出）：那台加没加上不知道，再推一次无害（同一把认得出）。
        Unsure = "unsure",
    }
}

/// 问那台没问成的那一份 ⇒ 结局三态（`remote_ask::three_state`）：那台说了的（跳板不对 · 不是公钥 · 写盘没成）照交，
/// 写盘没成的 `io_failed` 先换成这一条的 `failed`；能证明没发出 ⇒ `offline`；别的 ⇒ `unsure`。那一句照下层的。
fn ask_failed(s: crate::common::said::Said) -> crate::common::said::Said {
    // 那台说的：写盘没成 · 入参在分派前就被拒（钥匙一定没写）⇒ 这一条的 `failed`。
    let s = match s.code.as_deref() {
        Some("io_failed" | "bad_args") => s.recoded("failed"),
        _ => s,
    };
    crate::dial::remote_ask::three_state(s, &["bad_jump", "refused", "failed", "offline"])
}

/// `pubkey-push`（本机常驻后端答）：见头注。真异步（问那台）。
pub struct PubkeyPush;

impl crate::wire::typed::Command for PubkeyPush {
    const NAME: &'static str = "pubkey-push";
    type Req = PubkeyPushReq;
    type Reply = PubkeyPushed;
    type Err = PushErr;
}

impl crate::wire::typed::Handle for PubkeyPush {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        req: PubkeyPushReq,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<PubkeyPushed, PushErr> {
        answer_push(&req, &Wire, &read_local_pub)
            .await
            .map_err(crate::wire::typed::of_fail_with(PushErr::Failed))
    }
}

/// `pubkey-push` 的本体（问那台 · 读 `.pub` 由调用方给，判据用替身）。问那台没问成的照结局三态交（[`ask_failed`]）。
pub(crate) async fn answer_push(
    req: &PubkeyPushReq,
    reach: &dyn Reach,
    read_pub: &(dyn Fn(&str) -> Result<String, crate::common::said::Said> + Send + Sync),
) -> Result<PubkeyPushed, crate::common::said::Said> {
    let machine = &req.machine;
    let path = pub_key_path(req.pub_key_path.as_deref(), machine.key())
        .map_err(|e| crate::common::said::Said::new("refused", e))?;
    let key = match sanitize_public_key(&read_pub(&path)?) {
        Ok(k) => k,
        Err(SanitizeKeyErr::UnknownType) => {
            return Err(crate::common::said::Said::new(
                "refused",
                copy_text("rsPubkey.pushPublicKey.unknownType", &[("path", &path)]),
            ));
        }
        Err(e) => return Err(crate::common::said::Said::new("refused", e.into_said())),
    };
    let outcome = reach
        .ask_add(machine.name(), &key)
        .await
        .map_err(ask_failed)?;
    Ok(PubkeyPushed {
        said: pushed_said(outcome, &path),
    })
}

/// 推成了的那一句（`path` ＝ 推的那一份 `.pub`）。**纯函数**。
pub(crate) fn pushed_said(outcome: PushOutcome, path: &str) -> String {
    match outcome {
        PushOutcome::Added => copy_text("machineCard.pushKey.added", &[("path", path)]),
        PushOutcome::Already => copy_text("machineCard.pushKey.already", &[("path", path)]),
    }
}

/// 生产那一个读口：本机那份 `.pub`（有界，超了就不是公钥）；`~` 按这台家目录展开（[`read_pub_file`]）。
pub(crate) fn read_local_pub(path: &str) -> Result<String, crate::common::said::Said> {
    read_pub_file(path, crate::platform::paths::home_dir().as_deref())
}

/// `path` 那份 `.pub`：打头的 `~` 按 `home` 展开再读（[`crate::platform::paths::expand_tilde_from`]）；说给人看的路径照用户写的。
pub(crate) fn read_pub_file(
    path: &str,
    home: Option<&std::path::Path>,
) -> Result<String, crate::common::said::Said> {
    let at = crate::platform::paths::expand_tilde_from(path, home);
    let said = |why: &str| {
        crate::common::said::Said::new(
            "refused",
            copy_text("reason.fs.readFailed", &[("path", path), ("why", why)]),
        )
    };
    // 句子只带原因词；系统原话进原话。
    let io =
        |e: std::io::Error| said(&copy_core::io_reason(e.kind())).and_raw(Some(&e.to_string()));
    let meta = Ro::metadata(&at).map_err(io)?;
    if meta.len() > PUB_READ_MAX.bytes {
        return Err(said(&copy_text("bePubkey.read.tooBig", &[])));
    }
    Ro::read_string_capped(&at, PUB_READ_MAX).map_err(|e| said(&e.said).and_raw(e.raw.as_deref()))
}

#[cfg(test)]
#[path = "../../../../tests/backend/control/machines/pubkey_tests.rs"]
mod tests;
