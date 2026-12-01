//! **`~/.ssh/config` 的解读住这里** —— 与拨号同一个家（本目录）。
//!
//! 一条帧命令 `ssh-config-import`（界面经 `chan.call(<local>, …)` 问本机常驻后端）：`Host` 行里非通配的别名逐个经系统 `ssh -G`
//! 解析（Include / Match / 通配都由它处理），按「同一台机器的多个地址」聚合成预览组，照本机后端自己那张机器表标出已在里面的那几组。
//!
//! monitor 一处 `.ssh` 都不读、不起 `ssh`。
//! 只读 `~/.ssh/config` 与 `~/.ssh/known_hosts`（公钥，[`user_known_keys`]），**不碰任何私钥文件**（`identityfile` 只问「在不在」，不读内容）。

use crate::platform::child::{Child, Deadline};
use crate::platform::fs::Ro;
use cap_core::{Cap, Over};
use copy_core::copy_text;
use serde::Serialize;

/// 命令级错误：`(code, message)`。
/// 失败：码 ＋ 那一句 ＋ 原话（`ssh -G` 自己说的 · 起不来时的系统报错，进复制详情）。
use crate::common::said::Said;

/// 一个别名解析出的有效连接参数（聚合之前的那一份）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedHost {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) user: String,
    /// 第一个**存在**的 IdentityFile（`~` 已展开）。都不存在 ⇒ `null`（用户可改走 agent）。
    pub(crate) key_path: Option<String>,
    /// `ssh -G` 的 `proxyjump`（`none` ⇒ `null`）。
    pub(crate) proxy_jump: Option<String>,
}

/// 预览组里的一个来源别名（界面「拆分」时据此还原成独立机器）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "SshImportMember",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")
    )
)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportMember {
    pub(crate) alias: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) proxy_jump: Option<String>,
}

/// 批量导入预览的一组：聚合后的一台建议机器（含多地址与来源成员）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(
    any(test, feature = "ts"),
    ts(
        export,
        rename = "SshImportGroup",
        export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")
    )
)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportGroup {
    pub(crate) label: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) user: String,
    pub(crate) key_path: Option<String>,
    /// 组内除 `host` 外的其余地址（去重；端口与组首不同则 `host:port`）。单机组为空。
    pub(crate) addresses: Vec<String>,
    /// 组内首个非空 proxyjump（别名）。
    pub(crate) jump: Option<String>,
    pub(crate) members: Vec<ImportMember>,
    /// 这一组已在机器表里（组里任一地址 ＋ 用户 ＋ 端口与表里某台的拨号地址相同；表是本机后端自己那一张）。
    pub(crate) in_list: bool,
    /// 预览那一行给人看的说明：地址 · 用户（空 ⇒「无用户名」）· 经跳板 · 备用地址几个（[`words_of`] 写，界面照抄）。
    pub(crate) summary: String,
    /// 拆开之后那一行：列各成员的别名。
    pub(crate) split_into: String,
    /// 「按地址拆成 ×N」那颗的字；成员只有一个 ⇒ 缺（不出那颗）。
    pub(crate) split_action: Option<String>,
}

/// 一组聚好之后，写它给人看的那几格（说明行 · 拆开那一行 · 拆分那颗）。
fn words_of(g: &mut ImportGroup) {
    let sep = copy_text("kit.text.sep", &[]);
    let mut parts = vec![g.host.clone()];
    parts.push(if g.user.is_empty() {
        copy_text("remote.preview.noUser", &[])
    } else {
        g.user.clone()
    });
    if let Some(j) = g.jump.as_deref().filter(|j| !j.is_empty()) {
        parts.push(copy_text("addMachine.ssh.jump", &[("jump", j)]));
    }
    if !g.addresses.is_empty() {
        parts.push(copy_text(
            "addMachine.ssh.addresses",
            &[("n", &g.addresses.len().to_string())],
        ));
    }
    g.summary = parts.join(&sep);
    let names: Vec<&str> = g.members.iter().map(|m| m.alias.as_str()).collect();
    g.split_into = copy_text("addMachine.ssh.splitInto", &[("names", &names.join(&sep))]);
    g.split_action = (g.members.len() > 1).then(|| {
        copy_text(
            "addMachine.ssh.split",
            &[("n", &g.members.len().to_string())],
        )
    });
}

/// 标出已在机器表里的那几组（判定只在这里：表里某台的任一拨号地址（[`ssh_dial::machine::Host::endpoints`]，端口缺省照拨号核心）
/// 与用户都对得上；地址与用户去首尾空白比、端口照数比）。
pub(crate) fn mark_in_list(groups: &mut [ImportGroup], table: &[ssh_dial::machine::Host]) {
    let same = |host: &str, port: u16, user: &str| {
        table.iter().any(|m| {
            m.user.trim() == user.trim()
                && m.endpoints()
                    .iter()
                    .any(|ep| ep.host == host.trim() && ep.port == port)
        })
    };
    for g in groups.iter_mut() {
        g.in_list = same(&g.host, g.port, &g.user)
            || g.members.iter().any(|m| same(&m.host, m.port, &g.user));
    }
}

/// 从 `~/.ssh/config` 文本里抽出非通配的 host 别名（纯函数）。
///
/// 逐行认 `Host`（大小写不敏感，关键字与别名间空白或 `=`）；排除含 `*` / `?` 的 pattern 与 `!` 否定；去重保序。
/// 不展开 `Include`、不解析 `Match`（真正的参数解析交给 `ssh -G`）。**只看 `Host` 行** —— 别的指令的值一个都不许流出去。
pub(crate) fn parse_host_aliases(content: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut aliases = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let keyword = parts.next().unwrap_or("");
        if !keyword.eq_ignore_ascii_case("host") {
            continue;
        }
        let rest = parts.next().unwrap_or("").trim();
        for tok in rest.split_whitespace() {
            if tok.contains('*') || tok.contains('?') || tok.starts_with('!') {
                continue;
            }
            if seen.insert(tok.to_string()) {
                aliases.push(tok.to_string());
            }
        }
    }
    aliases
}

/// 别名 allowlist（`^[A-Za-z0-9._@:-]+$`）：挡住 ssh 选项 / 参数注入。`-` 开头另挡（[`resolve`]）。
pub fn is_safe_alias(alias: &str) -> bool {
    !alias.is_empty()
        && alias
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | ':' | '-'))
}

/// `ssh -G <alias>` 的 stdout ⇒ [`ResolvedHost`]（纯逻辑）。`hostname` 缺省回退别名；`identityfile` 取第一个展开后存在的。
pub(crate) fn parse_ssh_g_output(stdout: &str, alias: &str) -> ResolvedHost {
    let mut host: Option<String> = None;
    let mut port: Option<u16> = None;
    let mut user: Option<String> = None;
    let mut key_path: Option<String> = None;
    let mut proxy_jump: Option<String> = None;
    for line in stdout.lines() {
        let mut it = line.splitn(2, char::is_whitespace);
        let key = it.next().unwrap_or("").trim().to_ascii_lowercase();
        let val = it.next().unwrap_or("").trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "hostname" => host = Some(val.to_string()),
            "port" => port = val.parse::<u16>().ok(),
            "user" => user = Some(val.to_string()),
            "identityfile" if key_path.is_none() => {
                let expanded = crate::platform::paths::expand_tilde(val);
                if expanded.exists() {
                    // 家名不是 UTF-8、展开写不成字 ⇒ 留用户那一写法（用的那一刻照家原样再展开），不有损拼。
                    key_path = Some(
                        expanded
                            .into_os_string()
                            .into_string()
                            .unwrap_or_else(|_| val.to_string()),
                    );
                }
            }
            "proxyjump" if !val.eq_ignore_ascii_case("none") => {
                proxy_jump = Some(val.to_string());
            }
            _ => {}
        }
    }
    ResolvedHost {
        host: host.unwrap_or_else(|| alias.to_string()),
        port: port.unwrap_or(22),
        user: user.unwrap_or_default(),
        key_path,
        proxy_jump,
    }
}

/// 别名基名前缀：首个 `-` / `_` / `.` 前的段（`devbox-lan` → `devbox`）。同机聚合判据之一。
pub(crate) fn alias_base(alias: &str) -> String {
    alias
        .split(['-', '_', '.'])
        .next()
        .unwrap_or(alias)
        .to_string()
}

/// 智能聚合：同 `(keyPath, user, 基名前缀)` 的多个别名判为**同一台机器的多个地址**，聚成一组；否则各自一组。保序。
/// 单成员组用完整别名当 `label`（否则 `prod-web` / `prod-db` 异 key 拆成两组却同名，落卡时会丢一台）。
pub(crate) fn aggregate_ssh_hosts(hosts: Vec<(String, ResolvedHost)>) -> Vec<ImportGroup> {
    type GKey = (Option<String>, String, String);
    let mut groups: Vec<(GKey, ImportGroup)> = Vec::new();
    for (alias, r) in hosts {
        let gkey: GKey = (r.key_path.clone(), r.user.clone(), alias_base(&alias));
        let member = ImportMember {
            alias,
            host: r.host.clone(),
            port: r.port,
            proxy_jump: r.proxy_jump.clone(),
        };
        if let Some((_, g)) = groups.iter_mut().find(|(k, _)| *k == gkey) {
            let addr = if r.port == g.port {
                r.host.clone()
            } else {
                format!("{}:{}", r.host, r.port)
            };
            if r.host != g.host && !g.addresses.contains(&addr) {
                g.addresses.push(addr);
            }
            g.members.push(member);
            if g.jump.is_none() {
                g.jump = r.proxy_jump.clone();
            }
        } else {
            groups.push((
                gkey,
                ImportGroup {
                    label: alias_base(&member.alias),
                    host: r.host.clone(),
                    port: r.port,
                    user: r.user.clone(),
                    key_path: r.key_path.clone(),
                    addresses: Vec::new(),
                    jump: r.proxy_jump.clone(),
                    members: vec![member],
                    in_list: false,
                    summary: String::new(),
                    split_into: String::new(),
                    split_action: None,
                },
            ));
        }
    }
    let mut out: Vec<ImportGroup> = groups.into_iter().map(|(_, g)| g).collect();
    for g in &mut out {
        if g.members.len() == 1 {
            g.label = g.members[0].alias.clone();
        }
        words_of(g);
    }
    out
}

/// 读 `~/.ssh/config` 的上限（手写的配置远小于它）；超了 ⇒ 日志里说是哪一份，当没有 config（列空）。
const SSH_CONFIG_CAP: Cap = Cap {
    bytes: 1 << 20,
    over: Over::SkipAndSay,
};

/// 读 `~/.ssh/config` 列别名。文件不在 / 读不了 / 超上限 ⇒ 空（没有 config 是正常的）。
pub fn list_aliases() -> Vec<String> {
    aliases_under(crate::platform::paths::home_dir().as_deref())
}

/// [`list_aliases`] 的本体：家目录是参数（照字节拼，家名不是 UTF-8 也读得到；判据拿临时目录喂）。家说不出 ⇒ 空。
pub(crate) fn aliases_under(home: Option<&std::path::Path>) -> Vec<String> {
    let Some(path) = home.map(|h| h.join(".ssh").join("config")) else {
        return Vec::new();
    };
    Ro::read_string_capped(path, SSH_CONFIG_CAP)
        .map(|c| parse_host_aliases(&c))
        .unwrap_or_default()
}

/// 读用户 `~/.ssh/known_hosts` 的上限（同 `~/.ssh/config` 一个量级）；超了 ⇒ 当没有。
pub const KNOWN_HOSTS_CAP: Cap = Cap {
    bytes: 1 << 20,
    over: Over::SkipAndSay,
};

/// 用户自己那份 `~/.ssh/known_hosts` 里终端 `ssh` 记过的、点着这台任一地址的钥匙（`算法 base64`，去重保序）。
/// 认行的规矩同拨号核心那份库（[`ssh_dial::known_hosts::known`]：明文行 · 散列行 · `[地址]:口`；注释 · `@` 标记行 · 通配不认）；
/// 被 `@revoked` 列过的那一把一律不收（用户那份与系统那份 `ssh_known_hosts` 里的都算；按钥匙本身的指纹比，不按文字比；
/// 同一把在别的行里也不收）。KRL 吊销表（`RevokedHostKeys`）不读：这一读只免首见确认，连上时终端 `ssh` 照它自己的规矩再判。
/// 路径由家目录（`Path`）拼、不经字符串，家名不是 UTF-8 也照原样读；读不到 · 超上限 · 内容不是 UTF-8 ⇒ 空（这一读只是让人少核一遍，读不成照首见确认走）。
/// 只读公钥，不碰私钥。
pub fn user_known_keys(home: &std::path::Path, addrs: &[ssh_dial::Endpoint]) -> Vec<String> {
    let system = std::path::Path::new(&crate::platform::ssh_client::system_config())
        .with_file_name("ssh_known_hosts");
    user_known_keys_with(home, &system, addrs)
}

/// [`user_known_keys`] 的本体：系统那份 known_hosts 在哪是参数（判据拿临时目录里的假文件喂）。
pub(crate) fn user_known_keys_with(
    home: &std::path::Path,
    system: &std::path::Path,
    addrs: &[ssh_dial::Endpoint],
) -> Vec<String> {
    let path = home.join(".ssh").join("known_hosts");
    let Ok(text) = Ro::read_string_capped(path, KNOWN_HOSTS_CAP) else {
        return Vec::new();
    };
    let system = Ro::read_string_capped(system, KNOWN_HOSTS_CAP).unwrap_or_default();
    // 吊销行 `@revoked <主机名段> <算法> <base64>`：钥匙照拨号核心那一读解出来（借一个占位主机名），按指纹收。
    let probe = [ssh_dial::Endpoint {
        host: "revoked".into(),
        port: 22,
    }];
    let revoked: std::collections::HashSet<String> = text
        .lines()
        .chain(system.lines())
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            (f.next() == Some("@revoked")).then(|| f.skip(1).take(2).collect::<Vec<_>>().join(" "))
        })
        .flat_map(|k| ssh_dial::known_hosts::known(&format!("revoked {k}"), &probe))
        .map(|k| ssh_dial::known_hosts::fingerprint(&k))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for k in ssh_dial::known_hosts::known(&text, addrs) {
        if revoked.contains(&ssh_dial::known_hosts::fingerprint(&k)) {
            continue;
        }
        let Ok(line) = k.to_openssh() else {
            continue;
        };
        let key = line
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// `ssh -G` 一发的期限（只读配置、不建连接，正常毫秒级；整批的上限见 [`SSH_IMPORT_CAP`]）。
const SSH_G_WITHIN: Deadline = Deadline::secs(5);

/// 用系统 `ssh -G <alias>` 解析一个别名。别名先过 allowlist、`-` 开头另挡；argv 直传、不过 shell。
/// `ssh -G` 只读配置、不建连接。
pub(crate) fn resolve(alias: &str) -> Result<ResolvedHost, Said> {
    let alias = alias.trim();
    if !is_safe_alias(alias) {
        return Err(crate::common::said::Said::new(
            "bad_alias",
            copy_text("beSshConfig.host.badAlias", &[("alias", alias)]),
        ));
    }
    if alias.starts_with('-') {
        return Err(crate::common::said::Said::new(
            "bad_alias",
            copy_text("beSshConfig.host.dashAlias", &[]),
        ));
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "`ssh -G <别名>`：OpenSSH 只解析 `~/.ssh/config` 打出有效参数，不建连接、不写文件；别名先过 allowlist，argv 不过 shell"
    )]
    let out = Child::new("ssh")
        .arg("-G")
        .arg(alias)
        .run(SSH_G_WITHIN)
        .map_err(|e| {
            let (code, said) = e.into_cmd_said("failed", |why| {
                copy_text("beSshConfig.host.sshGFailed", &[("why", why)])
            });
            crate::common::said::Said::new(code, said)
        })?;
    if !out.status.success() {
        return Err(ssh_g_exited(alias, &out.stderr));
    }
    Ok(parse_ssh_g_output(
        &String::from_utf8_lossy(&out.stdout),
        alias,
    ))
}

/// `ssh -G` 退了非 0：句子只说哪个别名，ssh 自己说的那句进复制详情。
pub(crate) fn ssh_g_exited(alias: &str, stderr: &[u8]) -> Said {
    crate::common::said::Said::new(
        "failed",
        copy_text("beSshConfig.host.sshGExit", &[("alias", alias)]),
    )
    .and_raw(Some(&String::from_utf8_lossy(stderr)))
}

/// 批量导入：列全部别名、逐个 `ssh -G`（保序）、聚合成预览组（[`import_from`]）。
pub(crate) fn import() -> (Vec<ImportGroup>, bool) {
    import_from(list_aliases(), resolve)
}

/// 逐个解析、聚合成预览组；解析失败的别名跳过（best-effort）。第二格：有别名在期限内没读完（码 `child_timed_out`）⇒ 只交了一部分。
pub(crate) fn import_from(
    aliases: Vec<String>,
    mut resolve: impl FnMut(&str) -> Result<ResolvedHost, Said>,
) -> (Vec<ImportGroup>, bool) {
    let mut partial = false;
    let resolved: Vec<(String, ResolvedHost)> = aliases
        .into_iter()
        .filter_map(|a| match resolve(&a) {
            Ok(r) => Some((a, r)),
            Err(e) => {
                partial |= e.code.as_deref() == Some(crate::platform::child::TIMED_OUT);
                None
            }
        })
        .collect();
    (aggregate_ssh_hosts(resolved), partial)
}

/// `ssh-config-import` 整条命令总期限的上限（每个别名一发 `ssh -G`，整批共用；用完了剩下的别名各自超时、照「解析失败」跳过）。
pub const SSH_IMPORT_CAP: Deadline = Deadline::secs(28);

/// `ssh-config-import` 的应答：聚合成的预览组（每组带上「已在列表里」）。
#[derive(Debug, Serialize)]
#[cfg_attr(any(test, feature = "ts"), derive(ts_rs::TS))]
#[cfg_attr(any(test, feature = "ts"), ts(export, export_to = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/ui/generated/machines/")))]
pub struct SshImported {
    pub(crate) groups: Vec<ImportGroup>,
    /// 有别名在期限内没读完（整批的期限用完 · 那一发卡住）：`groups` 只是读到的那一部分。
    pub(crate) partial: bool,
}

crate::wire::typed::codes! {
    /// `ssh-config-import` 只有 `bad_args`（解析失败的别名照跳过，不整条回错）。
    pub enum ImportErr {}
}

/// `ssh-config-import`：批量导入预览。阻塞档：读一份文件 ／ 逐个起 `ssh -G`（只读配置、不建连接）并等它退出。
pub struct SshConfigImport;

impl crate::wire::typed::Command for SshConfigImport {
    const NAME: &'static str = "ssh-config-import";
    type Req = crate::wire::typed::NoArgs;
    type Reply = SshImported;
    type Err = ImportErr;
}

impl crate::wire::typed::Handle for SshConfigImport {
    type Needs = crate::wire::typed::needs::Nothing;
    async fn run(
        _req: crate::wire::typed::NoArgs,
        _cx: crate::wire::typed::Cx<Self::Needs>,
    ) -> Result<SshImported, ImportErr> {
        let (mut groups, partial) = import();
        mark_in_list(&mut groups, &super::machines::machines_now());
        Ok(SshImported { groups, partial })
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/dial_ssh_config_tests.rs"]
mod tests;
