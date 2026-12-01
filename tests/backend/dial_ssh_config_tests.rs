//! 「`ssh -G` 解析与 `~/.ssh/config` 读取搬进本机常驻后端」—— `dial/ssh_config.rs` 的规则判据（从 monitor `stream_source/tier1_tests.rs` 原样搬来）。
use super::*;

/// ★ 那一处读出来的东西**只许是别名**：配置里的敏感值一个都不许流出去。
///
/// 既有三条行为判据钉的是「别名抽得对」；本条钉反面 ——
/// 把 `IdentityFile` / `HostName` / `ProxyCommand` / `User` 一起喂进去，
/// 输出里**不许出现它们的值**。改法一旦变成「收集每条指令的第二个 token」，
/// 私钥路径与跳板机命令就会经 `ssh-config-aliases` 一路到前端。
#[test]
fn parse_host_aliases_never_leaks_sensitive_values() {
    let cfg = "\
Host box
    HostName 192.0.2.7
    User alice
    IdentityFile ~/.ssh/id_ed25519_secret
    ProxyCommand ssh -W %h:%p jump.example.com
    Port 2222
";
    let aliases = parse_host_aliases(cfg);
    assert_eq!(aliases, vec!["box"], "只该抽出别名本身");
    for leak in [
        "192.0.2.7",
        "alice",
        "id_ed25519_secret",
        "jump.example.com",
        "2222",
    ] {
        assert!(
            !aliases.iter().any(|a| a.contains(leak)),
            "别名清单里出现了 `{leak}` —— 那是 `~/.ssh/config` 里的敏感值，\n\
                 它会经 `ssh-config-aliases` 直接到前端（并被渲染/记日志）。\n\
                 抽取规则只该看 `Host` 行。"
        );
    }
}

/// host 别名解析：取 Host 行 token、排除通配 / `!`、去重保序、跳过非 Host 指令。
#[test]
fn parse_host_aliases_basics() {
    let cfg = "\
# comment
Host pi server1 server2
    HostName 1.2.3.4
    User pi

Host=eqsign
    Port 2222

Host *.internal wild*card prod ?q !neg
    User admin

Host prod
    User dup
";
    let aliases = parse_host_aliases(cfg);
    // pi/server1/server2 来自第一块；eqsign 用 `=` 分隔；prod 出现两次只留一次；
    // `*.internal` / `wild*card` / `?q` / `!neg` 全被通配/否定规则排除。
    assert_eq!(aliases, vec!["pi", "server1", "server2", "eqsign", "prod"]);
}

/// 排除字面量 `*`（catch-all）。
#[test]
fn parse_host_aliases_excludes_star() {
    let aliases = parse_host_aliases("Host *\n    User x\n");
    assert!(aliases.is_empty());
}

/// 没有任何 Host 指令 → 空。
#[test]
fn parse_host_aliases_empty_when_no_host() {
    let aliases = parse_host_aliases("# just comments\nUser nobody\nPort 22\n");
    assert!(aliases.is_empty());
}

// === F57：智能聚合 ===

fn rh(host: &str, key: Option<&str>, user: &str, pj: Option<&str>) -> ResolvedHost {
    ResolvedHost {
        host: host.into(),
        port: 22,
        user: user.into(),
        key_path: key.map(String::from),
        proxy_jump: pj.map(String::from),
    }
}

/// 预览那一组给人看的字由后端写好（界面照抄）：说明行 ＝ 地址 · 用户（空 ⇒「无用户名」）· 经跳板 · 备用地址几个；
/// 拆开之后那一行列各成员的别名；成员多于一个才有「按地址拆成 ×N」那颗。
#[test]
fn import_group_words_are_written_by_the_backend() {
    let sep = copy_text("kit.text.sep", &[]);
    let groups = aggregate_ssh_hosts(vec![
        (
            "devbox-lan".into(),
            rh("192.0.2.2", None, "user", Some("bastion")),
        ),
        (
            "devbox-wan".into(),
            rh("devbox.example.com", None, "user", None),
        ),
        ("pi".into(), rh("pi.local", None, "", None)),
    ]);
    let devbox = &groups[0];
    assert_eq!(
        devbox.summary,
        [
            "192.0.2.2".to_string(),
            "user".to_string(),
            copy_text("addMachine.ssh.jump", &[("jump", "bastion")]),
            copy_text("addMachine.ssh.addresses", &[("n", "1")]),
        ]
        .join(&sep)
    );
    assert_eq!(
        devbox.split_into,
        copy_text(
            "addMachine.ssh.splitInto",
            &[("names", &["devbox-lan", "devbox-wan"].join(&sep))]
        )
    );
    assert_eq!(
        devbox.split_action.as_deref(),
        Some(copy_text("addMachine.ssh.split", &[("n", "2")]).as_str())
    );
    let pi = &groups[1];
    assert_eq!(
        pi.summary,
        [
            "pi.local".to_string(),
            copy_text("remote.preview.noUser", &[])
        ]
        .join(&sep)
    );
    assert_eq!(pi.split_action, None);
}

#[test]
fn alias_base_variants() {
    assert_eq!(alias_base("devbox-lan"), "devbox");
    assert_eq!(alias_base("devbox_wan"), "devbox");
    assert_eq!(alias_base("devbox.internal"), "devbox");
    assert_eq!(alias_base("pi"), "pi");
}

#[test]
fn aggregate_same_machine_multi_address() {
    // devbox-lan / devbox-wan 同 key+user+基名 → 聚合成 1 台多地址;pi 基名不同 → 独立。
    let groups = aggregate_ssh_hosts(vec![
        (
            "devbox-lan".into(),
            rh("192.0.2.2", Some("/k"), "user", None),
        ),
        (
            "devbox-wan".into(),
            rh("devbox.example.com", Some("/k"), "user", None),
        ),
        ("pi".into(), rh("pi.local", Some("/k"), "user", None)),
    ]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].label, "devbox");
    assert_eq!(groups[0].host, "192.0.2.2");
    assert_eq!(groups[0].addresses, vec!["devbox.example.com".to_string()]);
    let aliases: Vec<&str> = groups[0].members.iter().map(|m| m.alias.as_str()).collect();
    assert_eq!(aliases, vec!["devbox-lan", "devbox-wan"]);
    assert_eq!(groups[1].label, "pi");
    assert!(groups[1].addresses.is_empty(), "单机组无备用地址");
}

#[test]
fn aggregate_different_key_not_merged() {
    // 同基名但不同 key → 不聚合(一把 key 一台机)。
    let groups = aggregate_ssh_hosts(vec![
        ("web-a".into(), rh("1.1.1.1", Some("/ka"), "u", None)),
        ("web-b".into(), rh("2.2.2.2", Some("/kb"), "u", None)),
    ]);
    assert_eq!(groups.len(), 2, "不同 key → 独立");
    // F57-1：单成员组用**完整别名**当 label(否则都叫 web → 前端落卡碰撞丢一台)。
    assert_eq!(groups[0].label, "web-a");
    assert_eq!(groups[1].label, "web-b");
}

#[test]
fn parse_ssh_g_proxyjump_and_fields() {
    let with = parse_ssh_g_output(
        "hostname 1.2.3.4\nport 2222\nuser pi\nproxyjump bastion\n",
        "a",
    );
    assert_eq!(with.host, "1.2.3.4");
    assert_eq!(with.port, 2222);
    assert_eq!(with.user, "pi");
    assert_eq!(with.proxy_jump.as_deref(), Some("bastion"));
    // none(大小写不敏感)→ 无跳板;无 proxyjump 行 → None。
    assert_eq!(
        parse_ssh_g_output("hostname h\nproxyjump None\n", "a").proxy_jump,
        None
    );
    assert_eq!(
        parse_ssh_g_output("hostname h\nuser u\n", "a").proxy_jump,
        None
    );
    // hostname/port 缺 → 回退别名 / 22。
    let fb = parse_ssh_g_output("user u\n", "myalias");
    assert_eq!(fb.host, "myalias");
    assert_eq!(fb.port, 22);
}

#[test]
fn aggregate_proxyjump_and_dedup() {
    // 同 host 去重;jump 取组内首个非空 proxyjump。
    let groups = aggregate_ssh_hosts(vec![
        (
            "devbox-lan".into(),
            rh("192.0.2.2", Some("/k"), "u", Some("bastion")),
        ),
        ("devbox-wan".into(), rh("192.0.2.2", Some("/k"), "u", None)),
    ]);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].jump.as_deref(), Some("bastion"));
    assert!(groups[0].addresses.is_empty(), "同 host → 去重无额外地址");
}

/// allowlist：合法字符通过，含空格 / 选项前缀 / shell 元字符的别名被拒。
///
/// 要求住址：`INVARIANTS §47`（外部值拼进 shell / 交给对端之前本侧先过放行判定）；①形。
#[test]
fn is_safe_alias_allowlist() {
    assert!(is_safe_alias("pi"));
    assert!(is_safe_alias("my-host.example.com"));
    assert!(is_safe_alias("user@host:22"));
    assert!(is_safe_alias("a_b.c-1"));

    assert!(!is_safe_alias(""));
    assert!(!is_safe_alias("has space"));
    assert!(!is_safe_alias("a;b")); // shell metachar
    assert!(!is_safe_alias("a$b"));
    assert!(!is_safe_alias("a/b")); // 路径分隔不在 allowlist
    assert!(!is_safe_alias("a&b"));
    // 以 `-` 开头本身在 allowlist 内（`-` 是合法字符），option-injection 由
    // `resolve` 里单独的 starts_with('-') 检查兜住，这里只验字符集。
    assert!(is_safe_alias("-oProxyCommand"));
}

/// 「成品的两侧对拍」：`ssh-config-import` 的线上形状 == 金样 `tests/__fixtures__/ssh-config.golden.json`
/// （界面那一侧的判据喂同一份）。成品由生产构造器出（聚合 ＋ 标「已在列表里」，经线上类型 `SshImported`）。
#[test]
fn the_import_product_matches_the_cross_language_golden() {
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("../__fixtures__/ssh-config.golden.json")).unwrap();
    let resolved = parse_ssh_g_output(
        "hostname 192.0.2.2\nport 2222\nuser user\nproxyjump bastion\nidentityfile /nonexistent/mig1-key\n",
        "devbox-lan",
    );
    let mut groups = aggregate_ssh_hosts(vec![
        ("devbox-lan".into(), resolved.clone()),
        (
            "devbox-wan".into(),
            rh("devbox.example.com", None, "user", None),
        ),
        ("pi".into(), rh("pi.local", None, "pi", None)),
    ]);
    // 列表里已有 devbox 的第二个地址那一台 ⇒ devbox 那一组「已在列表里」；pi 不在。
    mark_in_list(&mut groups, &[machine("devbox.example.com", "user", None)]);
    let got = serde_json::json!({
        "ssh-config-import": serde_json::to_value(SshImported { groups, partial: false }).unwrap(),
    });
    assert_eq!(got, golden, "成品的线上形状变了 ⇒ 金样同拍改");
}

/// 机器表里的一台（端口不给 ⇒ 不带那一键，照拨号核心的缺省）。
fn machine(host: &str, user: &str, port: Option<u16>) -> ssh_dial::machine::Host {
    let mut v = serde_json::json!({ "host": host, "user": user });
    if let Some(p) = port {
        v["port"] = p.into();
    }
    serde_json::from_value(v).unwrap()
}

/// 「已在列表里」照本机后端那张机器表、按地址 ＋ 用户 ＋ 端口认（不只按名字）：同地址换了用户 / 端口的不算；去首尾空白比；
/// 表里那台没写端口 ⇒ 照拨号核心的缺省比；备用地址也算。
#[test]
fn in_list_is_judged_by_host_user_and_port() {
    let mk = || aggregate_ssh_hosts(vec![("pi".into(), rh("pi.local", None, "pi", None))]);
    let mut backup = machine("other", "pi", None);
    backup.addresses = vec!["pi.local".into()];
    for (row, want) in [
        (machine("pi.local", "pi", None), true),
        (machine(" pi.local ", "pi ", Some(22)), true),
        (machine("pi.local", "root", None), false),
        (machine("pi.local", "pi", Some(2222)), false),
        (machine("other", "pi", None), false),
        (backup, true),
    ] {
        let mut g = mk();
        mark_in_list(&mut g, std::slice::from_ref(&row));
        assert_eq!(g[0].in_list, want, "{row:?}");
    }
}

/// `ssh -G` 没成那两形：句子只带别名与原因词，ssh 自己说的 · 系统报错进复制详情、不上句子。
#[test]
fn a_failed_ssh_g_keeps_what_ssh_said_out_of_the_sentence() {
    let e = ssh_g_exited("web", b"ssh: Could not resolve hostname web\n");
    assert_eq!(e.code.as_deref(), Some("failed"));
    assert_eq!(
        e.said,
        copy_text("beSshConfig.host.sshGExit", &[("alias", "web")])
    );
    assert_eq!(
        e.raw.as_deref(),
        Some("ssh: Could not resolve hostname web")
    );
}

/// 期限内没读完的别名（整批的期限用完 · 那一发卡住，码 `child_timed_out`）⇒ 读到的照交、`partial` 为真；
/// 别的读不出（配置写错 · 别名不合法）照「解析失败」跳过，不算只交了一部分。
#[test]
fn an_alias_that_ran_out_of_time_marks_the_import_partial() {
    let timed_out = || {
        Err(crate::common::said::Said::new(
            crate::platform::child::TIMED_OUT,
            "过了期限".to_string(),
        ))
    };
    let (groups, partial) = import_from(vec!["pi".into(), "slow".into()], |a| match a {
        "pi" => Ok(rh("pi.local", None, "pi", None)),
        _ => timed_out(),
    });
    assert_eq!(
        groups.iter().map(|g| g.label.as_str()).collect::<Vec<_>>(),
        ["pi"]
    );
    assert!(partial, "有别名没在期限内读完，却没说只交了一部分");

    let (groups, partial) = import_from(vec!["pi".into(), "bad".into()], |a| match a {
        "pi" => Ok(rh("pi.local", None, "pi", None)),
        _ => Err(ssh_g_exited("bad", b"")),
    });
    assert_eq!(groups.len(), 1);
    assert!(!partial, "解析失败的别名不算没读完");
}

/// 家目录名不是 UTF-8：`~/.ssh/config` 照字节拼、照实带，读得到里面的别名（有损拼出来的那一串指不到它）；家说不出 ⇒ 空。
#[cfg(unix)]
#[test]
fn aliases_are_read_under_a_home_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let base = std::env::temp_dir().join(format!("ccm-ssh-home-{}", std::process::id()));
    let home = base.join(std::ffi::OsStr::from_bytes(b"caf\xe9"));
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::write(
        home.join(".ssh").join("config"),
        "Host ledger\n  HostName ledger.example.test\n",
    )
    .unwrap();
    let got = aliases_under(Some(&home));
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(got, vec!["ledger".to_string()]);
    assert!(aliases_under(None).is_empty());
}

// ── 用户 known_hosts 里人核过的钥匙（`user_known_keys`）：家目录一律是临时目录里的假家，假文件 ──

fn kh_ep(host: &str, port: u16) -> ssh_dial::Endpoint {
    ssh_dial::Endpoint {
        host: host.into(),
        port,
    }
}

fn kh_key(seed: u8) -> String {
    let k = russh::keys::PrivateKey::from(
        russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&[seed; 32]),
    );
    let l = k.public_key().to_openssh().unwrap();
    l.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
}

/// 假家：`<临时>/<tag>/.ssh/known_hosts` 写 `text`（`None` ⇒ 不建那份）。
fn kh_home(tag: &str, text: Option<&[u8]>) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("ccm-ukh-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    if let Some(t) = text {
        std::fs::write(home.join(".ssh").join("known_hosts"), t).unwrap();
    }
    home
}

/// OpenSSH 自己算的散列行（同 `ssh_dial_known_hosts_tests` 那一对）：`a` 口 22 · `[b]:2222`。
const UKH_HASHED_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDQsv2glYYT5ROe4g3nudvYifaM3UcKiuwBO2qnJ88Jp";
const UKH_HASHED_A: &str = "|1|y5sTsb+sNpnfp6XLm/eYeWRG8N4=|NvNvHHLbRTA3rXdkrx5nHMlQZiw=";
const UKH_HASHED_B2222: &str = "|1|WirzDc5SCKMIGfz13CHjB9k5R+M=|gMpiNGN+Z8kyVoKtPDnEsJ2zdw4=";

/// ★ 明文行 · 散列行 · `[地址]:口` 都按地址认出；别台的行 · 注释 · 通配行 · `@cert-authority` 不收。
#[test]
fn user_known_keys_reads_plain_hashed_and_ported_lines_for_that_machine_only() {
    let (k1, k2, k3) = (kh_key(1), kh_key(2), kh_key(3));
    let text = format!(
        "# g.lan {k3}\n\
         g.lan,192.0.2.9 {k1}\n\
         [192.0.2.5]:2222 {k2}\n\
         *.lan {k3}\n\
         @cert-authority g.lan {k3}\n\
         other.lan {k3}\n\
         {UKH_HASHED_A} {UKH_HASHED_KEY}\n\
         {UKH_HASHED_B2222} {UKH_HASHED_KEY}\n"
    );
    let home = kh_home("plain", Some(text.as_bytes()));
    let got = user_known_keys(&home, &[kh_ep("g.lan", 22), kh_ep("192.0.2.5", 2222)]);
    assert_eq!(got, vec![k1.clone(), k2.clone()], "认错了行");
    assert!(
        !got.contains(&k3),
        "注释 · 通配 · @cert-authority · 别台那一把被收了"
    );
    assert_eq!(
        user_known_keys(&home, &[kh_ep("a", 22)]),
        vec![UKH_HASHED_KEY.to_string()],
        "散列行没认出"
    );
    assert_eq!(
        user_known_keys(&home, &[kh_ep("b", 2222)]),
        vec![UKH_HASHED_KEY.to_string()],
        "非 22 口的散列行没认出"
    );
    assert!(
        user_known_keys(&home, &[kh_ep("b", 22)]).is_empty(),
        "口不同也认了"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// ★ 被 `@revoked` 列过的那一把一律不收：同一把另有一行明文点着这台也不收（攻击形：吊销了的钥匙借明文行混进来）。
#[test]
fn user_known_keys_never_takes_a_revoked_key() {
    let (bad, good) = (kh_key(7), kh_key(8));
    let text = format!("@revoked * {bad}\ng.lan {bad}\ng.lan {good}\n");
    let home = kh_home("revoked", Some(text.as_bytes()));
    assert_eq!(user_known_keys(&home, &[kh_ep("g.lan", 22)]), vec![good]);
    let only = format!("g.lan {bad}\n@revoked g.lan {bad}\n");
    std::fs::write(home.join(".ssh").join("known_hosts"), only).unwrap();
    assert!(
        user_known_keys(&home, &[kh_ep("g.lan", 22)]).is_empty(),
        "吊销行在后面也得认"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 读不成都当空、不报错：文件不在 · 那一格是目录 · 超上限 · 内容不是 UTF-8。
#[test]
fn user_known_keys_is_empty_when_the_file_cannot_be_read() {
    let k = kh_key(4);
    let at = [kh_ep("g.lan", 22)];
    let home = kh_home("absent", None);
    assert!(user_known_keys(&home, &at).is_empty());
    std::fs::create_dir_all(home.join(".ssh").join("known_hosts")).unwrap();
    assert!(user_known_keys(&home, &at).is_empty(), "目录当文件读了");
    let _ = std::fs::remove_dir_all(&home);
    let mut big = format!("g.lan {k}\n").into_bytes();
    big.resize(KNOWN_HOSTS_CAP.bytes as usize + 1, b'#');
    let home = kh_home("big", Some(&big));
    assert!(user_known_keys(&home, &at).is_empty(), "超上限照读了");
    let _ = std::fs::remove_dir_all(&home);
    let mut bad = format!("g.lan {k}\n").into_bytes();
    bad.extend_from_slice(b"# \xff\xfe\n");
    let home = kh_home("notutf8", Some(&bad));
    assert!(
        user_known_keys(&home, &at).is_empty(),
        "不是 UTF-8 的那份照读了"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// 家名不是 UTF-8：路径照字节拼，照样认出里面那一行。
#[cfg(unix)]
#[test]
fn user_known_keys_reads_under_a_home_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let k = kh_key(5);
    let base = std::env::temp_dir().join(format!("ccm-ukh-nu-{}", std::process::id()));
    let home = base.join(std::ffi::OsStr::from_bytes(b"caf\xe9"));
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    std::fs::write(
        home.join(".ssh").join("known_hosts"),
        format!("g.lan {k}\n"),
    )
    .unwrap();
    let got = user_known_keys(&home, &[kh_ep("g.lan", 22)]);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(got, vec![k]);
}

/// ★ 系统那份 `ssh_known_hosts` 里的 `@revoked` 也算：用户那份明文点着这台也不收；吊销按指纹比，同一把带不带注释都认得。
#[test]
fn user_known_keys_honours_revocations_in_the_system_file_by_fingerprint() {
    let (bad, good) = (kh_key(11), kh_key(12));
    let home = kh_home(
        "sysrev",
        Some(format!("g.lan {bad} me@box\ng.lan {good}\n").as_bytes()),
    );
    let system = home.join("ssh_known_hosts");
    std::fs::write(&system, format!("@revoked * {bad} some comment\n")).unwrap();
    let at = [kh_ep("g.lan", 22)];
    assert_eq!(
        user_known_keys_with(&home, &system, &at),
        vec![good.clone()]
    );
    // 系统那份不在 ⇒ 照用户那份。
    assert_eq!(
        user_known_keys_with(&home, &home.join("nope"), &at),
        vec![bad, good]
    );
    let _ = std::fs::remove_dir_all(&home);
}
