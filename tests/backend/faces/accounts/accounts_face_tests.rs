//! 账号库那几条命令走一遍真文件系统：临时家目录里造一个 `~/.claude`，经本进程的 `files-*`（只有 `files-home` 答临时目录）
//! 建库 · 加号 · 删号 · 核对 · 修复 · 隔离 · 回滚 · 别名文件，每一条都看盘上落成了什么。
//!
//! 夹具只造结构（目录 · 链接 · 几份小 JSON），凭据是写死的假串，邮箱是 `*.test`。
#![cfg(unix)]

use super::test_support::{answer, Answer};
use super::*;
use backend_control::sessions::launch::aliases::test_support::HomeDoor;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 这台合并后的别名清单（内置那几段 ＋ 用户配置文件里的）。
fn book(t: &Tmp) -> backend_control::sessions::launch::aliases::profile::Book {
    backend_control::sessions::launch::aliases::load(&HomeDoor(t.0.clone()))
        .expect("读清单")
        .book
}

/// 合并后的清单里有哪几段。
fn profile_names(t: &Tmp) -> Vec<String> {
    book(t).profiles.iter().map(|p| p.name.clone()).collect()
}

/// 那一段：基于谁 ＋ 自己写的 ccm 选项。
fn own(t: &Tmp, name: &str) -> (Option<String>, Vec<String>) {
    let b = book(t);
    let p = b.find(name).unwrap_or_else(|| panic!("没有 {name}"));
    (p.from.clone(), p.ccm_words())
}

fn sv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn tmp(tag: &str) -> Tmp {
    let h = test_home::scratch(tag);
    // 别名的链接指向这台的 ccm：放一个占位，链接才不是断的。
    let bin = h.join(backend_control::sessions::launch::aliases::links::bin_rel());
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("ccm"), "").unwrap();
    Tmp(h)
}

impl Tmp {
    fn p(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
    fn s(&self, rel: &str) -> String {
        self.p(rel).display().to_string()
    }
    fn write(&self, rel: &str, body: &str) {
        let p = self.p(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.p(rel)).unwrap_or_default()
    }
    fn is_link(&self, rel: &str) -> bool {
        std::fs::read_link(self.p(rel)).is_ok()
    }
    fn link_of(&self, rel: &str) -> String {
        std::fs::read_link(self.p(rel))
            .map(|t| t.display().to_string())
            .unwrap_or_default()
    }
    fn exists(&self, rel: &str) -> bool {
        self.is_link(rel) || self.p(rel).exists()
    }
    fn mode(&self, rel: &str) -> u32 {
        std::fs::metadata(self.p(rel)).unwrap().permissions().mode() & 0o777
    }
    fn chmod(&self, rel: &str, m: u32) {
        std::fs::set_permissions(self.p(rel), std::fs::Permissions::from_mode(m)).unwrap();
    }
    fn manifest(&self) -> Value {
        serde_json::from_str(&self.read(".cc-monitor/accounts/accounts.json"))
            .unwrap_or(Value::Null)
    }
}

/// 一台登录过 Claude 的机器：共享库里有身份（凭据 · 两份本机状态 · backups/）、几项共享的、几项排除的；`$HOME/.claude.json` 带登录邮箱。
fn machine(tag: &str) -> Tmp {
    let t = tmp(tag);
    t.write(".claude/.credentials.json", "{\"fake\":\"cred-d\"}");
    t.write(".claude/stats-cache.json", "{}");
    t.write(".claude/policy-limits.json", "{}");
    t.write(".claude/remote-settings.json.synced-at", "1");
    t.write(".claude/backups/one.json", "{}");
    t.write(".claude/skills/foo.md", "x");
    t.write(".claude/projects/p/MEMORY.md", "m");
    t.write(".claude/settings.json", "{\"theme\":\"dark\"}");
    t.write(".claude/CLAUDE.md", "c");
    t.write(".claude/accounts/keep", "k");
    t.write(".claude/settings.json.bak", "b");
    t.write(".claude/settings.json.bak-before-x", "b");
    t.write(
        ".claude.json",
        "{\"oauthAccount\":{\"emailAddress\":\"first@example.test\"},\"projects\":{}}",
    );
    t
}

/// 写 key 那一口收到的：其余几格（JSON）＋ 那把 key（只比是不是同一串，不取明文）。
type KeyLog = Mutex<Vec<(Value, creds_core::SecretKey)>>;

/// 这台 key 表落在临时家目录里的那一份。
fn key_table(t: &Tmp) -> PathBuf {
    t.p(".cc-monitor/apikey-credentials.json")
}

/// key 表里现有哪几个号。
fn key_ids(t: &Tmp) -> Vec<String> {
    file_face::account_ids_at(&key_table(t)).unwrap()
}

/// 门：写 key 那一口由调用方给，删 / 放回 / 在哪都落在临时目录那份表上。
fn call_door(
    t: &Tmp,
    set: &dyn Fn(&file_face::KeySetReq) -> Result<file_face::KeySet, Said>,
    cmd: &str,
    args: Value,
) -> Answer {
    call_through(&HomeDoor(t.0.clone()), t, set, cmd, args)
}

/// 同 [`call_door`]，文件那一扇门由调用方给（判据要在门里看每一问的那一刻）。
fn call_through(
    d: &dyn crate::common::door::Door,
    t: &Tmp,
    set: &dyn Fn(&file_face::KeySetReq) -> Result<file_face::KeySet, Said>,
    cmd: &str,
    args: Value,
) -> Answer {
    let table = key_table(t);
    let drop = |v: &Value| {
        file_face::answer_drop_at(
            &crate::platform::fs::Own::issue_data_at(table.parent().expect("表所在的那一层")),
            v,
        )
    };
    let restore = |v: &Value| {
        file_face::answer_restore_at(
            &crate::platform::fs::Own::issue_data_at(table.parent().expect("表所在的那一层")),
            v,
        )
    };
    let path = || Ok(table.clone());
    let keys = KeyDoor {
        set,
        drop: &drop,
        restore: &restore,
        path: &path,
    };
    answer(d, cmd, &args, &keys)
}

/// 写 key 那一口先记下入参，再真写进临时目录那份表。
fn call_with(t: &Tmp, keys: &KeyLog, cmd: &str, args: Value) -> Answer {
    let table = key_table(t);
    let set = |v: &file_face::KeySetReq| -> Result<file_face::KeySet, Said> {
        keys.lock().unwrap().push((
            json!({ "configDir": v.config_dir, "baseUrl": v.base_url }),
            v.key.clone().expect("建 API 号那一趟交了 key"),
        ));
        file_face::answer_set_at(
            &crate::platform::fs::Own::issue_data_at(table.parent().expect("表所在的那一层")),
            v,
        )
    };
    call_door(t, &set, cmd, args)
}

fn call(t: &Tmp, cmd: &str, args: Value) -> Answer {
    call_with(t, &Mutex::new(Vec::new()), cmd, args)
}

fn ok(t: &Tmp, cmd: &str, args: Value) -> Value {
    call(t, cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}：{e:?}"))
}

fn code(t: &Tmp, cmd: &str, args: Value) -> String {
    match call(t, cmd, args.clone()) {
        Ok(v) => panic!("{cmd} {args} 本该被拒，却成了：{v}"),
        Err(f) => cmd_wire::failed::Failed::code_or_fallback(f.code.clone()),
    }
}

/// 装一套：lab（从现有登录收成默认号）＋ x（订阅号，导入一份凭据）。
fn two_accounts(tag: &str) -> Tmp {
    let t = machine(tag);
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    t.write("snap/cred-x.json", "{\"fake\":\"cred-x\"}");
    ok(
        &t,
        "accounts-add",
        json!({ "name": "x", "kind": "subscription", "credFile": "~/snap/cred-x.json" }),
    );
    t
}

fn checks(v: &Value, level: &str) -> Vec<String> {
    v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["level"] == level)
        .map(|c| c["text"].as_str().unwrap().to_string())
        .collect()
}

fn verify(t: &Tmp) -> Value {
    ok(t, "accounts-verify", json!({}))
}

/// 目录下（不跟链接）每一项的 `(相对路径, 种类, 链接目标或内容)` —— 拿来比「回滚之后与之前逐项相同」。
/// 列目录借生产那一份只读原语（`platform::acct_view`），判据里不另写一份遍历。
fn tree(root: &Path) -> Vec<(String, String, String)> {
    use crate::platform::acct_view::{item, names, Item};
    let mut out = Vec::new();
    fn walk(base: &Path, p: &Path, out: &mut Vec<(String, String, String)>) {
        for n in names(p).unwrap_or_default() {
            let path = p.join(&n);
            let rel = path.strip_prefix(base).unwrap().display().to_string();
            if rel.contains(".backup-") {
                continue;
            }
            match item(&path) {
                Item::Link { target, .. } => out.push((rel, "link".into(), target)),
                Item::Dir { .. } => {
                    out.push((rel.clone(), "dir".into(), String::new()));
                    walk(base, &path, out);
                }
                _ => {
                    let body = std::fs::read_to_string(&path).unwrap_or_default();
                    // 清单里的 updatedAt 每写一次都变，比内容时去掉它。
                    let body = body
                        .lines()
                        .filter(|l| !l.contains("\"updatedAt\""))
                        .collect::<Vec<_>>()
                        .join("\n");
                    out.push((rel, "file".into(), body));
                }
            }
        }
    }
    walk(root, root, &mut out);
    out
}

// ───────────────────────────── 建账号库 ─────────────────────────────

/// ★ 预演一个字节都不写；真做：身份那几份搬进 `<库>/lab`、共享项全是链回共享库的链接、排除的不链、权限 0700 / 0600、
/// 清单 v1 的五格 ＋ 账号 0 在末尾且没有 `configDir` 键、别名文件里有 `labcc`。
#[test]
fn init_moves_the_identity_links_the_rest_and_writes_the_manifest_and_alias() {
    let t = machine("init");
    let before = tree(&t.0);
    let dry = ok(
        &t,
        "accounts-init",
        json!({ "name": "lab", "dryRun": true }),
    );
    assert_eq!(dry["applied"], false);
    let h = t.0.display().to_string();
    let (acct, lab, cl) = (
        format!("{h}/.cc-monitor/accounts"),
        format!("{h}/.cc-monitor/accounts/lab"),
        format!("{h}/.claude"),
    );
    let mut steps = vec![format!("创建目录 {acct}"), format!("创建目录 {lab}")];
    for (from, name) in [
        (format!("{cl}/.credentials.json"), ".credentials.json"),
        (format!("{h}/.claude.json"), ".claude.json"),
        (format!("{cl}/backups"), "backups"),
        (format!("{cl}/policy-limits.json"), "policy-limits.json"),
        (
            format!("{cl}/remote-settings.json.synced-at"),
            "remote-settings.json.synced-at",
        ),
        (format!("{cl}/stats-cache.json"), "stats-cache.json"),
    ] {
        steps.push(format!("移动文件 {from} → {lab}/{name}"));
    }
    steps.extend(["agents", "plans", "sessions"].map(|d| format!("创建目录 {cl}/{d}")));
    for name in [
        "CLAUDE.md",
        "agents",
        "plans",
        "projects",
        "sessions",
        "settings.json",
        "skills",
    ] {
        steps.push(format!("创建链接 {lab}/{name} → {cl}/{name}"));
    }
    steps
        .extend([".credentials.json", ".claude.json"].map(|f| format!("修改权限 {lab}/{f} → 600")));
    steps.push(format!("写入账号清单 {acct}/accounts.json"));
    assert_eq!(dry["steps"], json!(steps), "{dry}");
    assert_eq!(tree(&t.0), before, "预演动了盘");

    let got = ok(&t, "accounts-init", json!({ "name": "lab" }));
    assert_eq!(got["applied"], true);
    assert!(got["backup"].is_string());
    for moved in [
        ".credentials.json",
        "stats-cache.json",
        "policy-limits.json",
        "remote-settings.json.synced-at",
        ".claude.json",
    ] {
        assert!(
            t.p(&format!(".cc-monitor/accounts/lab/{moved}")).is_file(),
            "{moved} 没搬进来"
        );
        assert!(!t.is_link(&format!(".cc-monitor/accounts/lab/{moved}")));
    }
    assert!(
        t.p(".cc-monitor/accounts/lab/backups").is_dir()
            && !t.is_link(".cc-monitor/accounts/lab/backups")
    );
    assert!(!t.exists(".claude/.credentials.json"), "共享库里还留着凭据");
    assert!(!t.exists(".claude.json"), "$HOME/.claude.json 没迁走");
    for shared in ["skills", "projects", "settings.json", "CLAUDE.md"] {
        assert_eq!(
            t.link_of(&format!(".cc-monitor/accounts/lab/{shared}")),
            t.s(&format!(".claude/{shared}")),
            "{shared}"
        );
    }
    for excluded in [
        "accounts",
        "settings.json.bak",
        "settings.json.bak-before-x",
    ] {
        assert!(
            !t.exists(&format!(".cc-monitor/accounts/lab/{excluded}")),
            "{excluded} 被链了"
        );
    }
    assert_eq!(t.mode(".cc-monitor/accounts"), 0o700);
    assert_eq!(t.mode(".cc-monitor/accounts/lab"), 0o700);
    assert_eq!(t.mode(".cc-monitor/accounts/lab/.credentials.json"), 0o600);
    assert_eq!(t.mode(".cc-monitor/accounts/lab/.claude.json"), 0o600);
    assert_eq!(t.mode(".cc-monitor/accounts/accounts.json"), 0o600);
    let m = t.manifest();
    assert_eq!(m["version"], 1);
    assert_eq!(m["sharedStore"], t.s(".claude"));
    // 账号库在哪由家决定，清单不记它：顶层恰好这四格。
    let mut top: Vec<&str> = m.as_object().unwrap().keys().map(String::as_str).collect();
    top.sort_unstable();
    assert_eq!(top, ["accounts", "sharedStore", "updatedAt", "version"]);
    let accts = m["accounts"].as_array().unwrap();
    assert_eq!(accts.len(), 2);
    assert_eq!(
        accts[0],
        json!({ "name": "lab", "email": "first@example.test", "configDir": t.s(".cc-monitor/accounts/lab"),
                "isDefault": true, "mode": "isolated", "color": 0 })
    );
    assert_eq!(accts[1]["name"], "0");
    assert_eq!(accts[1]["color"], 1, "账号 0 也分到号色");
    assert!(
        accts[1].get("configDir").is_none(),
        "账号 0 不许有 configDir 键"
    );
    assert_eq!(accts[1]["mode"], "bare");
    assert!(
        !t.read(".cc-monitor/accounts/accounts.json")
            .contains("cred-d"),
        "清单里漏了凭据"
    );
    // 配置文件第一次建出来：首建那三段 ＋ 这个号的三段（基于 cc / cct / cch、只写自己的号；只在建号那一刻加）。
    assert_eq!(
        profile_names(&t),
        ["cc", "cct", "cch", "labcc", "labcct", "labcch"]
    );
    assert_eq!(
        own(&t, "labcc"),
        (Some("cc".into()), sv(&["--account", "lab"]))
    );
    assert_eq!(
        own(&t, "labcct"),
        (Some("cct".into()), sv(&["--account", "lab"]))
    );
    assert_eq!(
        std::fs::read_link(t.p(".cc-monitor/bin/labcct"))
            .unwrap()
            .display()
            .to_string(),
        "ccm",
        "不撞名的做成指向 ccm 的链接"
    );
    assert_eq!(
        got["aliases"][0]["added"],
        json!(["labcc", "labcct", "labcch"])
    );
    assert_eq!(got["aliasNames"], json!(["labcc", "labcct", "labcch"]));
}

/// 拒绝：已建过 · 名字不合规（空格 · `../` · `/` · 保留名 `0`）· 身份文件是链接（旧的软链切号方案）。拒了一个字节都不写。
#[test]
fn init_refusals_leave_nothing_behind() {
    let t = machine("init-no");
    for bad in ["bad name", "../evil", "x/y", "0", "-x", ""] {
        assert_eq!(
            code(&t, "accounts-init", json!({ "name": bad })),
            "refused",
            "{bad:?}"
        );
    }
    assert!(!t.exists(".cc-monitor/accounts"), "被拒后落了盘");
    assert_eq!(
        code(&t, "accounts-init", json!({ "nam": "lab" })),
        "bad_args"
    );
    assert_eq!(
        code(&t, "accounts-init", json!({ "name": "lab", "extra": 1 })),
        "bad_args"
    );

    std::fs::rename(t.p(".claude/.credentials.json"), t.p("real-cred.json")).unwrap();
    std::os::unix::fs::symlink(t.p("real-cred.json"), t.p(".claude/.credentials.json")).unwrap();
    assert_eq!(
        code(&t, "accounts-init", json!({ "name": "lab" })),
        "refused"
    );
    assert!(!t.exists(".cc-monitor/accounts"));

    let u = machine("init-twice");
    ok(&u, "accounts-init", json!({ "name": "lab" }));
    assert_eq!(code(&u, "accounts-init", json!({ "name": "e" })), "refused");
}

/// 空家目录（连 `~/.claude` 都没有）：共享库先建出来，默认号的目录也在。
#[test]
fn init_on_an_empty_home_creates_the_shared_root_too() {
    let t = tmp("empty");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    assert!(t.p(".claude").is_dir() && t.p(".cc-monitor/accounts/lab").is_dir());
    assert_eq!(t.manifest()["accounts"][0]["email"], "");
}

/// ★ 从没起过会话的家（`~/.claude` 里只有凭据，没有 `projects` · `sessions`）：建库 · 加号之后两个号里这两项都是链回共享库的链接、
/// 共享库里建出了目录 —— 不然那个号起的会话记录与在跑会话的登记落在号里，后端看不见。
/// 已经建好、缺这两条链接的旧库（lab 里留着一份自己的 `sessions`）：常驻那一个起来时那一步只补链、不挪 lab 那一份；
/// 人点「修复」才挪进共享库、两个号都链上。
#[test]
fn a_fresh_home_without_transcripts_still_gets_them_shared_and_old_libraries_are_relinked_on_start()
{
    let acct = |n: &str, rel: &str| format!(".cc-monitor/accounts/{n}/{rel}");
    let t = tmp("fresh");
    t.write(".claude/.credentials.json", "{\"fake\":\"cred-d\"}");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    t.write("snap/cred-x.json", "{\"fake\":\"cred-x\"}");
    ok(
        &t,
        "accounts-add",
        json!({ "name": "x", "kind": "subscription", "credFile": "~/snap/cred-x.json" }),
    );
    for d in ["projects", "sessions"] {
        assert!(t.p(&format!(".claude/{d}")).is_dir(), "共享库里没有 {d}");
        for n in ["lab", "x"] {
            assert_eq!(
                t.link_of(&acct(n, d)),
                t.s(&format!(".claude/{d}")),
                "{n}/{d}"
            );
        }
    }
    for n in ["lab", "x"] {
        for d in ["projects", "sessions"] {
            std::fs::remove_file(t.p(&acct(n, d))).unwrap();
        }
    }
    for d in ["projects", "sessions"] {
        std::fs::remove_dir_all(t.p(&format!(".claude/{d}"))).unwrap();
    }
    t.write(&acct("lab", "sessions/1.json"), "{}");
    backend_accounts::manage::wire::align_here(&HomeDoor(t.0.clone()));
    assert!(!t.is_link(&acct("lab", "sessions")), "对齐挪了 lab 的那份");
    assert!(t.is_link(&acct("x", "sessions")) && t.is_link(&acct("lab", "projects")));
    ok(&t, "accounts-repair", json!({}));
    assert_eq!(t.read(".claude/sessions/1.json"), "{}");
    for n in ["lab", "x"] {
        for d in ["projects", "sessions"] {
            assert!(t.is_link(&acct(n, d)), "{n}/{d} 没补上");
        }
    }
    assert_eq!(verify(&t)["pass"], true);
}

// ───────────────────────────── 加号 ─────────────────────────────

/// ★ 订阅号从一份凭据导入：`0600` 的一份拷贝（源不动）· 共享项全链 · 身份之外那几份状态从共享库复制成它自己的（不是链接）·
/// `.claude.json` 不从别人那儿复制 · 清单追加 · 别名文件多一条 `xcc`、原来的 `labcc` 与用户自己的别名都在 · 导入了就不给登录那一行。
#[test]
fn add_imports_credentials_links_shared_items_and_updates_manifest_and_aliases() {
    let t = machine("add");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    // 用户自己手写进配置文件的一段：建号不碰它（整份逐字节不变）。
    let mine = "# 我的\n[mine]\nccm-tmux = true\n";
    t.write(".cc-monitor/profiles.toml", mine);
    t.write(".claude/stats-cache.json", "{\"tpl\":1}");
    t.write("snap/cred-x.json", "{\"fake\":\"cred-x\"}");
    t.chmod("snap/cred-x.json", 0o644);
    let got = ok(
        &t,
        "accounts-add",
        json!({ "name": "x", "kind": "subscription", "credFile": "~/snap/cred-x.json" }),
    );
    assert_eq!(got["applied"], true);
    assert_eq!(
        got["account"],
        json!({ "name": "x", "configDir": t.s(".cc-monitor/accounts/x") })
    );
    assert!(got.get("loginCmd").is_none());
    assert_eq!(
        t.read(".cc-monitor/accounts/x/.credentials.json"),
        "{\"fake\":\"cred-x\"}"
    );
    assert_eq!(t.mode(".cc-monitor/accounts/x/.credentials.json"), 0o600);
    assert_eq!(
        t.read("snap/cred-x.json"),
        "{\"fake\":\"cred-x\"}",
        "源被动了"
    );
    assert_eq!(t.mode(".cc-monitor/accounts/x"), 0o700);
    assert_eq!(
        t.link_of(".cc-monitor/accounts/x/skills"),
        t.s(".claude/skills")
    );
    assert!(!t.is_link(".cc-monitor/accounts/x/stats-cache.json"));
    assert_eq!(
        t.read(".cc-monitor/accounts/x/stats-cache.json"),
        "{\"tpl\":1}"
    );
    assert!(
        !t.exists(".cc-monitor/accounts/x/.claude.json"),
        "从别处种了身份"
    );
    let m = t.manifest();
    let names: Vec<&str> = m["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["lab", "x", "0"]);
    let have = profile_names(&t);
    for n in ["labcc", "xcc", "xcct", "mine"] {
        assert!(have.iter().any(|h| h == n), "少了 {n}：{have:?}");
    }
    assert_eq!(got["aliases"][0]["added"], json!(["xcc", "xcct", "xcch"]));
    assert_eq!(
        t.read(".cc-monitor/profiles.toml"),
        mine,
        "建号动了用户的配置文件"
    );
    // 新加的几条是链接：已开的终端马上能用，不叫人重读。
    for n in ["xcc", "xcct", "xcch"] {
        assert!(t.p(&format!(".cc-monitor/bin/{n}")).is_symlink(), "{n}");
    }

    // 两个号的身份互不覆盖：各写各的。
    t.write(
        ".cc-monitor/accounts/lab/.credentials.json",
        "{\"fake\":\"d2\"}",
    );
    assert_eq!(
        t.read(".cc-monitor/accounts/x/.credentials.json"),
        "{\"fake\":\"cred-x\"}"
    );
    // 共享是活的：共享库改一处，两个号都看得见；一个号写的落进共享库。
    t.write(".claude/skills/new.md", "n");
    assert!(
        t.p(".cc-monitor/accounts/lab/skills/new.md").is_file()
            && t.p(".cc-monitor/accounts/x/skills/new.md").is_file()
    );
    t.write(".cc-monitor/accounts/x/skills/from-x.md", "y");
    assert!(t.p(".claude/skills/from-x.md").is_file() && !t.is_link(".claude/skills/from-x.md"));
}

/// 没导入凭据的订阅号：建好就完，成品里不再带登录那一行（登录走 `login-start`；「⋯」里的逃生口另问 `accounts-login-cmd`）。
/// 那一行：名字与 ccm 都过了 quote。
#[test]
fn add_without_credentials_leaves_login_to_its_own_command() {
    let t = machine("add-login");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    let got = ok(
        &t,
        "accounts-add",
        json!({ "name": "b-2", "kind": "subscription", "isDefault": true }),
    );
    assert!(got.get("loginCmd").is_none(), "{got}");
    assert_eq!(got["aliasNames"], json!(["b2cc", "b2cct", "b2cch"]));
    let m = t.manifest();
    assert_eq!(m["accounts"][0]["isDefault"], false);
    assert_eq!(m["accounts"][1]["isDefault"], true);
    assert_eq!(
        ok(&t, "accounts-login-cmd", json!({ "name": "b-2" }))["cmd"],
        format!("'{}' -- --account 'b-2'", t.s(".cc-monitor/bin/ccm"))
    );
    assert_eq!(
        code(&t, "accounts-login-cmd", json!({ "name": "nope" })),
        "refused"
    );
}

/// 拒绝：没建库 · 重名 · 保留名 · 凭据源不在 / 是空文件 / 是链接 / 在家目录外 · 两种号的格混用。拒了不留半成品目录。
#[test]
fn add_refusals_leave_no_half_built_account() {
    let t = machine("add-no");
    assert_eq!(
        code(
            &t,
            "accounts-add",
            json!({ "name": "x", "kind": "subscription" })
        ),
        "not_enabled"
    );
    assert!(!t.exists(".cc-monitor/accounts"));
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    assert_eq!(
        code(
            &t,
            "accounts-add",
            json!({ "name": "lab", "kind": "subscription" })
        ),
        "refused"
    );
    assert_eq!(
        code(
            &t,
            "accounts-add",
            json!({ "name": "0", "kind": "subscription" })
        ),
        "refused"
    );
    t.write("snap/empty.json", "");
    std::os::unix::fs::symlink(t.p(".claude.json"), t.p("snap/link.json")).ok();
    for cred in [
        "~/snap/nope.json",
        "~/snap/empty.json",
        "~/snap/link.json",
        "/etc/hostname",
        "snap/rel.json",
        "~/../x",
    ] {
        assert_eq!(
            code(
                &t,
                "accounts-add",
                json!({ "name": "x", "kind": "subscription", "credFile": cred })
            ),
            "refused",
            "{cred}"
        );
        assert!(!t.exists(".cc-monitor/accounts/x"), "{cred}：留了半成品");
    }
    assert_eq!(
        code(
            &t,
            "accounts-add",
            json!({ "name": "x", "kind": "api-key", "credFile": "~/a" })
        ),
        "bad_args"
    );
    assert_eq!(
        code(
            &t,
            "accounts-add",
            json!({ "name": "x", "kind": "subscription", "key": "k" })
        ),
        "bad_args"
    );
    assert_eq!(
        code(&t, "accounts-add", json!({ "name": "x", "kind": "oauth" })),
        "bad_args"
    );
}

/// ★ API 号：清单写 `authKind: api-key`；key 在建好目录之后交给 apikey 表那一口（带 configDir 与 Base URL），回掩码；
/// 明文不进清单、不进应答。key 空 / 地址装不进表 ⇒ 建号之前就拒，一个字节不写。
#[test]
fn api_key_account_lands_its_key_in_the_apikey_table_not_in_the_manifest() {
    let t = machine("api");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    let keys = Mutex::new(Vec::new());
    let got = call_with(
        &t,
        &keys,
        "accounts-add",
        json!({ "name": "k", "kind": "api-key", "key": "sk-secret-abcd", "baseUrl": "https://api.example.test" }),
    )
    .unwrap();
    let masked = got["keyMasked"].as_str().unwrap();
    assert!(
        masked.ends_with("abcd") && !masked.contains("secret"),
        "{masked}"
    );
    assert!(got["keyProblem"].is_null());
    assert_eq!(key_ids(&t), vec!["k".to_string()]);
    assert!(got.get("loginCmd").is_none());
    let sent = keys.lock().unwrap();
    assert_eq!(
        sent.iter().map(|(v, _)| v.clone()).collect::<Vec<_>>(),
        vec![
            json!({ "configDir": t.s(".cc-monitor/accounts/k"), "baseUrl": "https://api.example.test" })
        ]
    );
    assert!(sent[0]
        .1
        .same_secret(&creds_core::SecretKey::new("sk-secret-abcd")));
    drop(sent);
    assert_eq!(t.manifest()["accounts"][1]["authKind"], "api-key");
    assert!(!t
        .read(".cc-monitor/accounts/accounts.json")
        .contains("sk-secret"));
    assert!(!got.to_string().contains("sk-secret"));
    // 核对不因 API 号没有订阅凭据而提示「没登录」：它那几条里一条提示都没有。
    let v = verify(&t);
    let k_warns: Vec<&Value> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["account"] == "k" && c["level"] == "warn")
        .collect();
    assert!(k_warns.is_empty(), "{k_warns:?}");

    for (key, base) in [("", None), ("   ", None), ("sk", Some("ftp://x.test"))] {
        let args = match base {
            Some(b) => json!({ "name": "k2", "kind": "api-key", "key": key, "baseUrl": b }),
            None => json!({ "name": "k2", "kind": "api-key", "key": key }),
        };
        assert_eq!(
            call(&t, "accounts-add", args).unwrap_err().code.as_deref(),
            Some("bad_args")
        );
        assert!(!t.exists(".cc-monitor/accounts/k2"));
    }
}

/// ★ 预演（不带 key）也判 Base URL：界面只交原样打的字、只画这一句（A5-5）。
/// 用不了 ⇒ `bad_args` 带那一句（明文非回环与协议不对各说各的）；留空 · 回环明文 · 前后带空格的好地址 ⇒ 预演过。一个字节不写。
#[test]
fn the_dry_run_judges_the_base_url_too() {
    let t = machine("api-dry");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    let dry = |b: &str| json!({ "name": "k", "kind": "api-key", "baseUrl": b, "dryRun": true });
    let mut said = Vec::new();
    for bad in [
        "ftp://x.test",
        "not a url",
        "http://api.example.test",
        "https://x.test/?q=1",
    ] {
        let e = call(&t, "accounts-add", dry(bad)).unwrap_err();
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{bad}");
        assert!(!e.said.trim().is_empty(), "{bad}：拒了却没说为什么");
        said.push(e.said);
    }
    assert_ne!(said[0], said[2], "明文非回环与协议不对说成了同一句");
    for good in [
        "",
        "   ",
        "https://api.example.test/v1",
        " http://127.0.0.1:11434 ",
    ] {
        ok(&t, "accounts-add", dry(good));
    }
    assert!(!t.exists(".cc-monitor/accounts/k"));
}

/// key 写不进去（表那一口拒了）：号照样建好，应答里说清 key 没写进去（界面据此让人在那一行重填）。
#[test]
fn a_key_that_does_not_land_is_said_not_swallowed() {
    let t = machine("api-fail");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    let key_set = |_: &file_face::KeySetReq| -> Result<file_face::KeySet, Said> {
        Err(crate::common::said::Said::new(
            "io_failed",
            "盘满了".to_string(),
        ))
    };
    let got = call_door(
        &t,
        &key_set,
        "accounts-add",
        json!({ "name": "k", "kind": "api-key", "key": "sk-1" }),
    )
    .unwrap();
    assert!(got["keyMasked"].is_null());
    assert!(got["keyProblem"].as_str().unwrap().contains("盘满了"));
    assert!(t.p(".cc-monitor/accounts/k").is_dir());
}

// ───────────────────────────── 删号 · 设默认 ─────────────────────────────

/// 删号只删它自己的目录，共享库一个字节不少；别名随之删掉。默认号不加 `force` 删不掉、账号 0 删不掉、不认识的号删不掉。
#[test]
fn remove_deletes_only_the_account_dir_and_its_alias() {
    let t = two_accounts("rm");
    t.write(".cc-monitor/accounts/x/skills/from-x.md", "y");
    let shared_before = tree(&t.p(".claude"));
    let got = ok(&t, "accounts-remove", json!({ "name": "x" }));
    assert_eq!(got["applied"], true);
    assert!(!t.exists(".cc-monitor/accounts/x"));
    assert_eq!(tree(&t.p(".claude")), shared_before, "共享库被动了");
    assert!(!profile_names(&t).iter().any(|n| n.starts_with("xcc")));
    assert!(profile_names(&t).iter().any(|n| n == "labcc"));
    assert!(
        !t.p(".cc-monitor/bin/xcc").is_symlink(),
        "删掉的那一段，链接也没了"
    );
    assert_eq!(got["aliases"][0]["removed"], json!(["xcc", "xcct", "xcch"]));
    assert_eq!(
        code(&t, "accounts-remove", json!({ "name": "lab" })),
        "refused"
    );
    assert!(t.p(".cc-monitor/accounts/lab").is_dir());
    assert_eq!(
        code(&t, "accounts-remove", json!({ "name": "0" })),
        "refused"
    );
    assert_eq!(
        code(&t, "accounts-remove", json!({ "name": "nope" })),
        "refused"
    );
}

/// ★ 删号 ⇒ 每份策略的号列表里摘掉它那一行（只重写头：说明与代码逐字节不变，其余行原样）；没列它的那份不动。
#[test]
fn remove_takes_the_account_off_every_strategy_list() {
    use backend_accounts::rotation::setup::{samples, script};
    let t = two_accounts("rm-strat");
    let with = |accounts: Value| {
        let src = samples::of(0);
        let mut head = script::parse(src).expect("读得懂").head;
        head.settings["accounts"] = accounts;
        script::with_head(src, &head).expect("头")
    };
    let listed = json!([{"start": true}, {"id": "x", "delay": 5}, {"id": "lab", "delay": 9}]);
    t.write(".cc-monitor/strategies/p.rhai", &with(listed.clone()));
    t.write(
        ".cc-monitor/strategies/q.rhai",
        &with(json!([{"id": "x"}, {"id": "lab"}])),
    );
    let other = with(json!([{"start": true}, {"id": "lab"}]));
    t.write(".cc-monitor/strategies/r.rhai", &other);
    let below = |text: &str| text.split_once("\n---*/").map(|x| x.1.to_string());
    let above = |text: &str| text.split_once("/*--- rotation").map(|x| x.0.to_string());
    let before = t.read(".cc-monitor/strategies/p.rhai");
    ok(&t, "accounts-remove", json!({ "name": "x" }));
    let accounts = |id: &str| {
        script::parse(&t.read(&format!(".cc-monitor/strategies/{id}.rhai")))
            .expect("读得懂")
            .head
            .settings["accounts"]
            .clone()
    };
    assert_eq!(
        accounts("p"),
        json!([{"start": true}, {"id": "lab", "delay": 9}])
    );
    assert_eq!(accounts("q"), json!([{"id": "lab"}]));
    let after = t.read(".cc-monitor/strategies/p.rhai");
    assert_eq!(below(&after), below(&before), "代码动了");
    assert_eq!(above(&after), above(&before), "说明动了");
    assert_eq!(
        t.read(".cc-monitor/strategies/r.rhai"),
        other,
        "没列它的那份动了"
    );
}

/// 删掉默认号（带 `force`）⇒ 剩下的第一个号接着当默认；设默认只改清单那一格。
#[test]
fn default_moves_on_remove_and_can_be_set() {
    let t = two_accounts("def");
    ok(&t, "accounts-set-default", json!({ "name": "x" }));
    let m = t.manifest();
    assert_eq!(
        (
            m["accounts"][0]["isDefault"].clone(),
            m["accounts"][1]["isDefault"].clone()
        ),
        (json!(false), json!(true))
    );
    let again = ok(&t, "accounts-set-default", json!({ "name": "x" }));
    assert_eq!(again["applied"], false, "已是默认还改了一遍");
    let got = ok(&t, "accounts-remove", json!({ "name": "x", "force": true }));
    assert!(got["notes"].to_string().contains("lab"), "{got}");
    assert_eq!(t.manifest()["accounts"][0]["isDefault"], true);
}

/// 删 API 号：key 表里它那一行跟着清掉（第一步，进同一份备份），表里别的号不动；回滚把那一行原样放回来。
#[test]
fn removing_an_api_account_drops_its_key_row_and_rollback_puts_it_back() {
    let t = machine("rmk");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    for (name, key) in [("k1", "sk-first-1111"), ("k2", "sk-second-2222")] {
        ok(
            &t,
            "accounts-add",
            json!({ "name": name, "kind": "api-key", "key": key, "baseUrl": "https://api.example.test" }),
        );
    }
    assert_eq!(key_ids(&t), vec!["k1".to_string(), "k2".to_string()]);
    let before = t.read(".cc-monitor/apikey-credentials.json");
    let preview = ok(
        &t,
        "accounts-remove",
        json!({ "name": "k1", "dryRun": true }),
    );
    assert!(
        preview["steps"][0]
            .as_str()
            .unwrap()
            .contains("apikey-credentials.json"),
        "{preview}"
    );
    assert_eq!(
        t.read(".cc-monitor/apikey-credentials.json"),
        before,
        "预演动了 key 表"
    );

    let got = ok(&t, "accounts-remove", json!({ "name": "k1" }));
    assert_eq!(key_ids(&t), vec!["k2".to_string()], "{got}");
    let table = t.read(".cc-monitor/apikey-credentials.json");
    // key 只住号目录那一格（`.claude.json` 的 `primaryApiKey`），表里一把都没有。
    assert!(!table.contains("sk-first-1111") && !table.contains("sk-second-2222"));
    assert!(t
        .read(".cc-monitor/accounts/k2/.claude.json")
        .contains("sk-second-2222"));
    assert_eq!(t.mode(".cc-monitor/apikey-credentials.json"), 0o600);
    assert!(!t.exists(".cc-monitor/accounts/k1"));

    let back = ok(&t, "accounts-rollback", json!({ "backup": got["backup"] }));
    assert_eq!(back["applied"], true, "{back}");
    assert_eq!(key_ids(&t), vec!["k1".to_string(), "k2".to_string()]);
    let doc: Value = serde_json::from_str(&t.read(".cc-monitor/apikey-credentials.json")).unwrap();
    assert_eq!(
        doc["accounts"]["k1"]["base_url"],
        "https://api.example.test"
    );
    assert!(t.p(".cc-monitor/accounts/k1").is_dir());
    assert!(t
        .read(".cc-monitor/accounts/k1/.claude.json")
        .contains("sk-first-1111"));
}

/// 删订阅号不碰 key 表：表里那几行、那份文件一个字节不变（它本来就没有那个号那一行）。
#[test]
fn removing_a_subscription_account_leaves_the_key_table_alone() {
    let t = two_accounts("rm-sub");
    ok(
        &t,
        "accounts-add",
        json!({ "name": "k", "kind": "api-key", "key": "sk-only-3333", "baseUrl": "https://api.example.test" }),
    );
    let before = t.read(".cc-monitor/apikey-credentials.json");
    assert!(before.contains("\"k\""));
    assert!(t
        .read(".cc-monitor/accounts/k/.claude.json")
        .contains("sk-only-3333"));
    let got = ok(&t, "accounts-remove", json!({ "name": "x" }));
    assert!(
        !got["steps"].to_string().contains("apikey-credentials"),
        "{got}"
    );
    assert_eq!(t.read(".cc-monitor/apikey-credentials.json"), before);
    assert_eq!(key_ids(&t), vec!["k".to_string()]);
}

/// 设默认 · 修复 · 核对的拒绝形：不认得的号 ⇒ `refused`；多给参数 ⇒ `bad_args`；还没有账号库 ⇒ `not_enabled`。被拒的那几趟盘上一个字节不动。
#[test]
fn set_default_repair_and_verify_refuse_what_they_cannot_do() {
    let t = two_accounts("refuse3");
    let before = tree(&t.0);
    assert_eq!(
        code(&t, "accounts-set-default", json!({ "name": "nope" })),
        "refused"
    );
    assert_eq!(
        code(&t, "accounts-verify", json!({ "names": ["lab"] })),
        "bad_args"
    );
    assert_eq!(
        code(&t, "accounts-repair", json!({ "force": true })),
        "bad_args"
    );
    assert_eq!(tree(&t.0), before, "被拒的那几趟动了盘");
    let empty = machine("refuse3-empty");
    let empty_before = tree(&empty.0);
    assert_eq!(code(&empty, "accounts-repair", json!({})), "not_enabled");
    assert_eq!(
        code(&empty, "accounts-set-default", json!({ "name": "lab" })),
        "not_enabled"
    );
    assert_eq!(tree(&empty.0), empty_before, "没有账号库时动了盘");
}

// ───────────────────────────── 核对 ─────────────────────────────

/// 装好的一套核下来是 PASS：账号 0 没登录 · 各号邮箱互不相同（只有一个号有邮箱时跳过）· 链接全在。
#[test]
fn a_fresh_setup_verifies_clean() {
    let t = two_accounts("v-ok");
    t.write(
        ".cc-monitor/accounts/x/.claude.json",
        "{\"oauthAccount\":{\"emailAddress\":\"second@example.test\"}}",
    );
    // 号的 `.claude.json` 是机密项（登录身份）：只给本人，同号里别的机密项（宽了核对报致命，见下面那条）。
    t.chmod(".cc-monitor/accounts/x/.claude.json", 0o600);
    let v = verify(&t);
    assert_eq!(v["pass"], true, "{v}");
    // 两个号的邮箱都读到了（`ok` 级不上线）⇒ 不出「不足两个号、跳过」那一条。
    let too_few = copy_core::copy_text("beAcctVerify.iso.tooFew", &[]);
    assert!(!checks(&v, "skip").contains(&too_few), "{v}");
    assert_eq!(checks(&v, "fail"), Vec::<String>::new());
}

/// ★ 核对只读：号里缺两条共享链接 ⇒ `accounts-verify` 跑完账号库逐项不变、报一条缺链致命；
/// 补链归「修复」：`accounts-repair` 链上之后再核就过。成品只列没过的条，`total` 数这一趟一共核了几条。
#[test]
fn verify_only_reads_and_repair_fills_the_missing_links() {
    let t = two_accounts("v-read");
    for n in ["skills", "plans"] {
        std::fs::remove_file(t.p(&format!(".cc-monitor/accounts/x/{n}"))).unwrap();
    }
    let before = tree(&t.0);
    let v = verify(&t);
    assert_eq!(tree(&t.0), before, "核对动了盘");
    assert_eq!(v["pass"], false, "{v}");
    let missing = copy_core::copy_text("beAcctVerify.acct.linkMissing", &[("n", "2")]);
    assert_eq!(checks(&v, "fail"), vec![missing], "{v}");
    assert_eq!(
        checks(&v, "ok"),
        Vec::<String>::new(),
        "ok 级的还在逐条列：{v}"
    );
    let listed = v["checks"].as_array().unwrap().len() as u64;
    assert!(v["total"].as_u64().unwrap() > listed, "{v}");
    ok(&t, "accounts-repair", json!({}));
    for n in ["skills", "plans"] {
        assert!(
            t.is_link(&format!(".cc-monitor/accounts/x/{n}")),
            "修复没链上 {n}"
        );
    }
    assert_eq!(verify(&t)["pass"], true);
}

/// ★ 链指错地方 ⇒ 核对报出来（致命）；修复把它改回来。
#[test]
fn a_link_pointing_elsewhere_is_caught_by_verify() {
    let t = two_accounts("v-wrong");
    std::fs::remove_file(t.p(".cc-monitor/accounts/x/skills")).unwrap();
    std::os::unix::fs::symlink(t.p("elsewhere"), t.p(".cc-monitor/accounts/x/skills")).unwrap();
    let v = verify(&t);
    assert_eq!(v["pass"], false);
    let fails = checks(&v, "fail");
    assert!(
        fails
            .iter()
            .any(|f| f.contains("skills") && f.contains(&t.s("elsewhere"))),
        "{fails:?}"
    );
}

/// 其余几种致命：身份文件是链接（串号）· 凭据权限不对 · 号的目录权限不对 · 缺链接 · 共享项在号里是实体文件 · 两个号邮箱相同。
#[test]
fn verify_fails_on_each_broken_invariant() {
    type Case = (&'static str, fn(&Tmp), &'static str);
    let cases: &[Case] = &[
        (
            "identity-link",
            |t| {
                t.write(".claude/stats-cache.json", "{}");
                std::os::unix::fs::symlink(
                    t.p(".claude/stats-cache.json"),
                    t.p(".cc-monitor/accounts/x/stats-cache.json"),
                )
                .unwrap();
            },
            "stats-cache.json",
        ),
        (
            "cred-mode",
            |t| t.chmod(".cc-monitor/accounts/x/.credentials.json", 0o644),
            "644",
        ),
        (
            "dir-mode",
            |t| test_home::set_dir_mode(&t.p(".cc-monitor/accounts/x"), 0o755),
            "755",
        ),
        (
            "entity",
            |t| {
                std::fs::remove_file(t.p(".cc-monitor/accounts/x/CLAUDE.md")).unwrap();
                t.write(".cc-monitor/accounts/x/CLAUDE.md", "own");
            },
            "CLAUDE.md",
        ),
        (
            "dup-email",
            |t| {
                t.write(
                    ".cc-monitor/accounts/x/.claude.json",
                    "{\"oauthAccount\":{\"emailAddress\":\"first@example.test\"}}",
                );
            },
            "first@example.test",
        ),
    ];
    for (tag, breakit, needle) in cases {
        let t = two_accounts(&format!("v-{tag}"));
        assert_eq!(verify(&t)["pass"], true, "{tag}：坏之前就不绿");
        breakit(&t);
        let v = verify(&t);
        let fails = checks(&v, "fail");
        assert!(fails.iter().any(|f| f.contains(needle)), "{tag}：{fails:?}");
    }
    // 缺一条共享链接 ⇒ 核对只读：照实报缺，不替人补（补链走「修复」）。
    let t = two_accounts("v-missing");
    std::fs::remove_file(t.p(".cc-monitor/accounts/x/CLAUDE.md")).unwrap();
    let v = verify(&t);
    assert_eq!(v["pass"], false, "{v}");
    assert!(
        !t.exists(".cc-monitor/accounts/x/CLAUDE.md"),
        "核对替人补了"
    );
}

/// 空家目录上建的库：共享库里只有建库时建出来的那几个共用目录，号都链上了 ⇒ 不报致命（会话记录照样共用）；
/// 源头就是断链 ⇒ 只提示（修复修不了，要到共享库里处理）。
#[test]
fn verify_on_empty_shared_and_broken_sources() {
    let t = tmp("v-empty");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    let v = verify(&t);
    assert!(checks(&v, "fail").is_empty(), "{v}");

    let u = two_accounts("v-src");
    std::os::unix::fs::symlink(u.p("gone"), u.p(".claude/jobs")).unwrap();
    ok(&u, "accounts-repair", json!({}));
    assert!(u.is_link(".cc-monitor/accounts/lab/jobs"), "断链项也该链上");
    let v = verify(&u);
    assert_eq!(v["pass"], true, "{v}");
    assert!(checks(&v, "warn").iter().any(|w| w.contains("jobs")));
    let again = ok(&u, "accounts-repair", json!({}));
    assert_eq!(again["applied"], false, "断链让修复来回翻：{again}");
}

// ───────────────────────────── 修复 ─────────────────────────────

/// ★ 修复：补缺的链 · 改指错的链 · 清共享库里已删掉的残链 · 共享库新长的项补链 · 权限改回 0700 / 0600 · 邮箱按 `.claude.json` 刷新；
/// **别名不回补**（清单只跟着账号表里号的增减走，删掉的别名文件就是不在）；
/// 再跑一次一个字节不写（幂等）。
#[test]
fn repair_restores_every_invariant_and_is_idempotent() {
    let t = two_accounts("repair");
    std::fs::remove_file(t.p(".cc-monitor/accounts/x/CLAUDE.md")).unwrap();
    std::fs::remove_file(t.p(".cc-monitor/accounts/x/skills")).unwrap();
    std::os::unix::fs::symlink(t.p("elsewhere"), t.p(".cc-monitor/accounts/x/skills")).unwrap();
    t.write(".claude/downloads/a", "a");
    t.write(".claude/bridge-spawn/a", "a");
    std::os::unix::fs::symlink(
        t.p(".claude/retired"),
        t.p(".cc-monitor/accounts/lab/retired"),
    )
    .unwrap();
    test_home::set_dir_mode(&t.p(".cc-monitor/accounts/x"), 0o755);
    t.chmod(".cc-monitor/accounts/x/.credentials.json", 0o644);
    t.write(
        ".cc-monitor/accounts/x/.claude.json",
        "{\"oauthAccount\":{\"emailAddress\":\"second@example.test\"}}",
    );
    std::fs::remove_file(t.p(".cc-monitor/aliases.sh")).unwrap();

    let got = ok(&t, "accounts-repair", json!({}));
    assert_eq!(got["applied"], true);
    assert_eq!(
        t.link_of(".cc-monitor/accounts/x/CLAUDE.md"),
        t.s(".claude/CLAUDE.md")
    );
    assert_eq!(
        t.link_of(".cc-monitor/accounts/x/skills"),
        t.s(".claude/skills")
    );
    for a in ["lab", "x"] {
        assert_eq!(
            t.link_of(&format!(".cc-monitor/accounts/{a}/downloads")),
            t.s(".claude/downloads"),
            "{a}"
        );
        assert!(
            !t.exists(&format!(".cc-monitor/accounts/{a}/bridge-spawn")),
            "{a}：认不得的项被链了"
        );
    }
    assert!(!t.exists(".cc-monitor/accounts/lab/retired"));
    assert_eq!(t.mode(".cc-monitor/accounts/x"), 0o700);
    assert_eq!(t.mode(".cc-monitor/accounts/x/.credentials.json"), 0o600);
    assert_eq!(t.manifest()["accounts"][1]["email"], "second@example.test");
    assert!(!t.exists(".cc-monitor/aliases.sh"), "修复回补了别名");
    assert_eq!(got["aliases"], json!([]));
    assert_eq!(verify(&t)["pass"], true);

    let before = tree(&t.0);
    let again = ok(&t, "accounts-repair", json!({}));
    assert_eq!(again["applied"], false, "{again}");
    assert!(again["backup"].is_null());
    assert_eq!(tree(&t.0), before);
}

/// 身份那几项在号里还是链向共享库的链接 ⇒ 修复把它**复制**成这个号自己的一份（不是删掉）；共享库那份留着。
#[test]
fn repair_privatises_a_linked_identity_item_instead_of_deleting_it() {
    let t = two_accounts("repair-iso");
    t.write(".claude/stats-cache.json", "{\"s\":1}");
    std::os::unix::fs::symlink(
        t.p(".claude/stats-cache.json"),
        t.p(".cc-monitor/accounts/x/stats-cache.json"),
    )
    .unwrap();
    ok(&t, "accounts-repair", json!({}));
    assert!(!t.is_link(".cc-monitor/accounts/x/stats-cache.json"));
    assert_eq!(
        t.read(".cc-monitor/accounts/x/stats-cache.json"),
        "{\"s\":1}"
    );
    assert_eq!(t.read(".claude/stats-cache.json"), "{\"s\":1}");
    t.write(".cc-monitor/accounts/x/stats-cache.json", "{\"mine\":1}");
    assert_eq!(
        t.read(".claude/stats-cache.json"),
        "{\"s\":1}",
        "改自己那一份写回了共享库"
    );
}

// ───────────────────────────── 回滚 ─────────────────────────────

/// ★ 修复之前那一刻可以原样回去：修复前后各拍一张（不跟链接的）目录树，回滚之后与修复前逐项相同。
#[test]
fn rollback_returns_to_the_state_before_a_repair() {
    let t = two_accounts("rb-repair");
    std::fs::remove_file(t.p(".cc-monitor/accounts/x/skills")).unwrap();
    std::os::unix::fs::symlink(t.p("elsewhere"), t.p(".cc-monitor/accounts/x/skills")).unwrap();
    t.chmod(".cc-monitor/accounts/x/.credentials.json", 0o600);
    let before = tree(&t.0);
    let fixed = ok(&t, "accounts-repair", json!({}));
    let id = fixed["backup"].as_str().unwrap().to_string();
    assert_ne!(tree(&t.0), before);
    let dry = ok(
        &t,
        "accounts-rollback",
        json!({ "backup": id, "dryRun": true }),
    );
    assert_eq!(dry["backup"], id.as_str());
    assert!(!dry["steps"].as_array().unwrap().is_empty());
    let back = ok(&t, "accounts-rollback", json!({ "backup": id }));
    assert_eq!(back["applied"], true);
    let after: Vec<_> = tree(&t.0)
        .into_iter()
        .filter(|(p, _, _)| !p.starts_with(".cc-monitor"))
        .collect();
    let want: Vec<_> = before
        .into_iter()
        .filter(|(p, _, _)| !p.starts_with(".cc-monitor"))
        .collect();
    assert_eq!(after, want);
    assert_eq!(t.link_of(".cc-monitor/accounts/x/skills"), t.s("elsewhere"));
}

/// ★ 还原是条件写：头一回其实成了、回执丢了，照同一个编号再交一次 ⇒ 不再动、也不去还原更早的那一份，照原步骤回、标明是重放。
#[test]
fn rolling_back_the_same_backup_again_changes_nothing() {
    let t = two_accounts("rb-again");
    let id = ok(&t, "accounts-remove", json!({ "name": "x" }))["backup"]
        .as_str()
        .unwrap()
        .to_string();
    let done = ok(&t, "accounts-rollback", json!({ "backup": id }));
    assert_eq!(done["applied"], true, "{done}");
    assert!(t.p(".cc-monitor/accounts/x").is_dir());
    let after = tree(&t.0);
    let again = ok(&t, "accounts-rollback", json!({ "backup": id }));
    assert_eq!(tree(&t.0), after, "同一个编号再交一次又动了盘");
    assert!(
        t.p(".cc-monitor/accounts/x").is_dir(),
        "还原了更早的那一份（建号那一趟）"
    );
    assert_eq!(again["applied"], true, "{again}");
    assert_eq!(again["backup"], id.as_str());
    assert_eq!(again["steps"], done["steps"]);
    assert!(
        again["notes"].to_string().contains(&id),
        "没标明是重放：{again}"
    );
}

/// 不带编号就不还原（编号只由这台发；不再有「最近一份」那一支）。
#[test]
fn rollback_without_a_backup_name_is_refused() {
    let t = two_accounts("rb-noid");
    ok(&t, "accounts-remove", json!({ "name": "x" }));
    assert_eq!(code(&t, "accounts-rollback", json!({})), "bad_args");
    assert_eq!(
        code(&t, "accounts-rollback", json!({ "dryRun": true })),
        "bad_args"
    );
    assert!(!t.exists(".cc-monitor/accounts/x"));
}

/// 回滚建库那一趟：凭据回到共享库、`$HOME/.claude.json` 回来、号的目录与清单没了、别名随之删掉。
#[test]
fn rollback_of_init_puts_the_identity_back() {
    let t = machine("rb-init");
    let got = ok(&t, "accounts-init", json!({ "name": "lab" }));
    let id = got["backup"].as_str().unwrap().to_string();
    ok(&t, "accounts-rollback", json!({ "backup": id }));
    assert_eq!(t.read(".claude/.credentials.json"), "{\"fake\":\"cred-d\"}");
    assert!(t.p(".claude.json").is_file());
    assert!(t.p(".claude/backups/one.json").is_file());
    assert!(!t.exists(".cc-monitor/accounts/lab"));
    assert!(!t.exists(".cc-monitor/accounts/accounts.json"));
    assert!(!profile_names(&t).iter().any(|n| n == "labcc"));
}

/// 回滚一次删号 ⇒ 号回来了，它的两条也按建号加回（清单只跟着账号表里号的增减走）；用户改过名的那条不重复加。
#[test]
fn rollback_of_a_removal_brings_the_accounts_aliases_back() {
    let t = two_accounts("rb-rm");
    let got = ok(&t, "accounts-remove", json!({ "name": "x" }));
    let id = got["backup"].as_str().unwrap().to_string();
    assert!(!profile_names(&t).iter().any(|n| n == "xcc"));
    let back = ok(&t, "accounts-rollback", json!({ "backup": id }));
    assert_eq!(back["aliases"][0]["added"], json!(["xcc", "xcct", "xcch"]));
    assert!(profile_names(&t).iter().any(|n| n == "xcct"));
}

/// 回滚的安全：备份名只收时间戳字符集（`..` · `/` 一律拒）；撤销清单里指到三个根之外的还原条目跳过、其余照做、整趟报「部分没做成」。
#[test]
fn rollback_refuses_traversal_and_skips_out_of_bounds_entries() {
    let t = machine("rb-safe");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    for bad in ["../evil", "a/b", "20260101-000000..x", ""] {
        assert_eq!(
            code(&t, "accounts-rollback", json!({ "backup": bad })),
            "refused",
            "{bad:?}"
        );
    }
    t.write("victim/precious.txt", "p");
    let name = crate::platform::acct_view::names(&t.p(".cc-monitor/accounts"))
        .unwrap()
        .into_iter()
        .find(|n| n.starts_with(".backup-"))
        .unwrap();
    let id = name.trim_start_matches(".backup-").to_string();
    let bk = t.p(&format!(".cc-monitor/accounts/{name}"));
    let undo = std::fs::read_to_string(bk.join("undo.tsv")).unwrap();
    std::fs::write(
        bk.join("undo.tsv"),
        format!("RESTORE\t/etc/passwd\nDELETE\t{}\n{undo}", t.s("victim")),
    )
    .unwrap();
    let e = call(&t, "accounts-rollback", json!({ "backup": id })).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("io_failed"));
    assert!(t.p("victim/precious.txt").is_file(), "越界的删除照做了");
    assert_eq!(
        t.read(".claude/.credentials.json"),
        "{\"fake\":\"cred-d\"}",
        "合法条目被挡住了"
    );
}

// ───────────────────────────── 别名文件 ─────────────────────────────

/// 配置文件整份写坏了 ⇒ 不动它、也不重生成（等人先改好），应答里说一句；账号那一趟照样成。
#[test]
fn a_profiles_file_with_a_mistake_is_left_alone() {
    let t = machine("alias-odd");
    t.write(".cc-monitor/profiles.toml", "[[[ not toml\n");
    let got = ok(&t, "accounts-init", json!({ "name": "lab" }));
    assert_eq!(t.read(".cc-monitor/profiles.toml"), "[[[ not toml\n");
    assert_eq!(got["aliases"][0]["changed"], false);
    assert!(got["aliases"][0]["note"].is_string());
    assert!(t.p(".cc-monitor/accounts/lab").is_dir());
}

/// 名字被用户别的别名占着（参数不一样）⇒ 不盖它、回执里说跳过了它；另一条照加。
#[test]
fn a_user_alias_with_the_same_name_is_not_overwritten() {
    let t = machine("alias-taken");
    t.write(".cc-monitor/profiles.toml", "[labcc]\nccm-tmux = true\n");
    let got = ok(&t, "accounts-init", json!({ "name": "lab" }));
    assert_eq!(
        own(&t, "labcc"),
        (None, sv(&["--ccm-tmux"])),
        "用户那一条没被盖"
    );
    assert_eq!(got["aliases"][0]["skipped"], json!(["labcc"]));
    assert_eq!(got["aliases"][0]["added"], json!(["labcct", "labcch"]));
}

// ───────────────────────────── 现有账号库原样接着用 ─────────────────────────────

/// 盘上那份清单里本模块不认得的格（顶层 · 每个号上）、形状不合规矩的号，改一趟之后原样都在；BOM 照读。
#[test]
fn an_existing_manifest_keeps_what_it_does_not_understand() {
    let t = machine("keep");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    let m = t.manifest();
    let mut v = m.clone();
    v["claudeVersionPinned"] = json!("2.1.200");
    v["accounts"][0]["note"] = json!("mine");
    v["accounts"]
        .as_array_mut()
        .unwrap()
        .insert(1, json!({ "name": "weird", "configDir": "relative/dir" }));
    std::fs::write(
        t.p(".cc-monitor/accounts/accounts.json"),
        format!("\u{feff}{v}"),
    )
    .unwrap();
    ok(
        &t,
        "accounts-add",
        json!({ "name": "x", "kind": "subscription" }),
    );
    let after = t.manifest();
    assert_eq!(after["claudeVersionPinned"], "2.1.200");
    assert_eq!(after["accounts"][0]["note"], "mine");
    assert_eq!(
        after["accounts"][1],
        json!({ "name": "weird", "configDir": "relative/dir" })
    );
    assert_eq!(after["accounts"][2]["name"], "x");
    assert_eq!(after["accounts"][3]["name"], "0");
    assert_eq!(
        code(
            &t,
            "accounts-add",
            json!({ "name": "weird", "kind": "subscription" })
        ),
        "refused"
    );
}

// ───────────────────────────── 端到端 ─────────────────────────────

/// ★ 端到端：空家目录 ⇒ 建库 ⇒ 加两个号（一个从假凭据导入）⇒ 别名文件自动出现且格式对 ⇒ 弄坏一个链接 ⇒ 核对报出来 ⇒ 修复 ⇒ 回滚到修复前。
#[test]
fn end_to_end_from_an_empty_home() {
    let t = tmp("e2e");
    t.write(".claude/skills/s.md", "s");
    t.write(".claude/settings.json", "{}");
    ok(&t, "accounts-init", json!({ "name": "main" }));
    t.write("snap/c.json", "{\"fake\":\"c\"}");
    ok(
        &t,
        "accounts-add",
        json!({ "name": "work", "kind": "subscription", "credFile": "~/snap/c.json" }),
    );
    ok(
        &t,
        "accounts-add",
        json!({ "name": "side-2", "kind": "subscription" }),
    );
    for (n, acct) in [
        ("maincc", "main"),
        ("workcc", "work"),
        ("side2cc", "side-2"),
    ] {
        assert_eq!(own(&t, n).1, sv(&["--account", acct]), "{n}");
    }
    assert_eq!(verify(&t)["pass"], true);
    std::fs::remove_file(t.p(".cc-monitor/accounts/work/skills")).unwrap();
    std::os::unix::fs::symlink(t.p("wrong"), t.p(".cc-monitor/accounts/work/skills")).unwrap();
    let before_fix = tree(&t.p(".cc-monitor/accounts"));
    assert_eq!(verify(&t)["pass"], false);
    let fixed = ok(&t, "accounts-repair", json!({}));
    assert_eq!(verify(&t)["pass"], true);
    ok(
        &t,
        "accounts-rollback",
        json!({ "backup": fixed["backup"] }),
    );
    assert_eq!(tree(&t.p(".cc-monitor/accounts")), before_fix);
    assert_eq!(verify(&t)["pass"], false);
}

/// ★ 号色：加号时分第一个空格（名字哈希同格的 team / lab 不同色）；删一个号别人的色不动。
/// 旧清单（没有 `color`）由常驻那一个补一次（`colors_here`）：照库序分、写回清单；补过再调不动盘。
#[test]
fn account_colors_are_assigned_on_add_kept_on_remove_and_filled_in_once() {
    let t = machine("colors");
    ok(&t, "accounts-init", json!({ "name": "team" }));
    ok(
        &t,
        "accounts-add",
        json!({ "name": "lab", "kind": "subscription" }),
    );
    ok(
        &t,
        "accounts-add",
        json!({ "name": "work", "kind": "subscription" }),
    );
    let color = |t: &Tmp, name: &str| {
        t.manifest()["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == name)
            .map(|a| a["color"].clone())
            .unwrap_or(Value::Null)
    };
    assert_eq!(
        [
            color(&t, "team"),
            color(&t, "0"),
            color(&t, "lab"),
            color(&t, "work")
        ],
        [json!(0), json!(1), json!(2), json!(3)]
    );
    ok(&t, "accounts-remove", json!({ "name": "lab" }));
    assert_eq!(
        [color(&t, "team"), color(&t, "work")],
        [json!(0), json!(3)],
        "删号不挪别人的色"
    );
    // 旧清单：把色都抹掉 ⇒ 补一次。
    let path = ".cc-monitor/accounts/accounts.json";
    let mut old = t.manifest();
    for a in old["accounts"].as_array_mut().unwrap() {
        a.as_object_mut().unwrap().remove("color");
    }
    t.write(path, &old.to_string());
    backend_accounts::manage::wire::colors_here(&HomeDoor(t.0.clone()));
    assert_eq!(
        [color(&t, "team"), color(&t, "work"), color(&t, "0")],
        [json!(0), json!(1), json!(2)],
        "照库序补：{}",
        t.read(path)
    );
    let text = t.read(path);
    backend_accounts::manage::wire::colors_here(&HomeDoor(t.0.clone()));
    assert_eq!(t.read(path), text, "补过再调不动盘");
}

/// 号里留着一份自己的计划目录（Claude Code 头一回用时共享库里还没有，就建在了号里）：修复把那一份挪进共享库、两个号都链上，
/// 核对转绿；回滚把号里那一份照备份取回，共享库里挪过去的那一份留着（回滚只删账号库里的东西）。
#[test]
fn repair_lifts_the_one_account_copy_of_an_on_demand_shared_dir_into_the_shared_store() {
    let t = two_accounts("lift");
    let acct = |n: &str, rel: &str| format!(".cc-monitor/accounts/{n}/{rel}");
    for n in ["lab", "x"] {
        std::fs::remove_file(t.p(&acct(n, "plans"))).unwrap();
    }
    std::fs::remove_dir_all(t.p(".claude/plans")).unwrap();
    t.write(&acct("lab", "plans/a-plan.md"), "计划（夹具句）");
    let fixed = ok(&t, "accounts-repair", json!({}));
    assert_eq!(
        t.read(".claude/plans/a-plan.md"),
        "计划（夹具句）",
        "{fixed}"
    );
    // 同一个盘上挪是改名：备份里不留整份拷贝。
    let bk = format!(
        ".cc-monitor/accounts/.backup-{}/root{}",
        fixed["backup"].as_str().unwrap(),
        t.s(&acct("lab", "plans"))
    );
    assert!(!t.exists(&bk), "挪之前整份拷了一次备份：{bk}");
    for n in ["lab", "x"] {
        assert!(t.is_link(&acct(n, "plans")), "{n} 没链上");
        assert_eq!(t.read(&acct(n, "plans/a-plan.md")), "计划（夹具句）");
    }
    let v = verify(&t);
    assert_eq!(v["pass"], true, "{v}");
    ok(
        &t,
        "accounts-rollback",
        json!({ "backup": fixed["backup"] }),
    );
    assert!(
        !t.is_link(&acct("lab", "plans")),
        "回滚之后号里那一份没取回"
    );
    assert_eq!(t.read(&acct("lab", "plans/a-plan.md")), "计划（夹具句）");
    assert_eq!(t.read(".claude/plans/a-plan.md"), "计划（夹具句）");
}

/// ★ 升级那一步（常驻那一个起来时，`align_here`）：旧账号库里没有 agents · plans 那两条链接、lab 里留着一份自己的 plans ⇒
/// 对齐不挪号里的实体：agents · plans 在共享库里各建一份空的，x 两条都链上，lab 只链 agents、它那份 plans 一个字节不动；
/// 体检不报致命，只一条提示点名 lab。人点「修复」⇒ 共享库里那份空的 plans 摘掉、lab 那一份挪过去，两个号都链上，体检不再说这两项。
/// 接好之后再调不动盘（不另留备份）。两个号各有一份自己的 agents ⇒ 不合并、两个号都不动，体检不报致命，只一条提示点名这两个号。
#[test]
fn the_upgrade_step_links_the_on_demand_shared_dirs_so_the_checkup_has_nothing_to_say_about_them() {
    let t = two_accounts("od-up");
    let acct = |n: &str, rel: &str| format!(".cc-monitor/accounts/{n}/{rel}");
    let old_layout = |t: &Tmp| {
        for n in ["lab", "x"] {
            for d in ["agents", "plans"] {
                std::fs::remove_file(t.p(&acct(n, d))).unwrap();
            }
        }
        for d in ["agents", "plans"] {
            std::fs::remove_dir_all(t.p(&format!(".claude/{d}"))).unwrap();
        }
    };
    let about = |v: &Value, item: &str| -> Vec<String> {
        ["fail", "warn"]
            .iter()
            .flat_map(|l| checks(v, l))
            .filter(|c| c.contains(item))
            .collect()
    };
    old_layout(&t);
    t.write(&acct("lab", "plans/a-plan.md"), "计划（夹具句）");
    backend_accounts::manage::wire::align_here(&HomeDoor(t.0.clone()));
    assert!(!t.is_link(&acct("lab", "plans")), "对齐挪了 lab 的那份");
    assert_eq!(t.read(&acct("lab", "plans/a-plan.md")), "计划（夹具句）");
    assert!(!t.exists(".claude/plans/a-plan.md"));
    assert!(t.is_link(&acct("lab", "agents")) && t.is_link(&acct("x", "agents")));
    assert!(t.is_link(&acct("x", "plans")));
    let v = verify(&t);
    assert_eq!(v["pass"], true, "{v}");
    let said = about(&v, "plans");
    assert!(
        said.len() == 1 && checks(&v, "warn").contains(&said[0]) && said[0].contains("lab"),
        "{said:?}"
    );
    ok(&t, "accounts-repair", json!({}));
    assert_eq!(t.read(".claude/plans/a-plan.md"), "计划（夹具句）");
    for n in ["lab", "x"] {
        for d in ["agents", "plans"] {
            assert!(t.is_link(&acct(n, d)), "{n}/{d} 没链上");
        }
    }
    let v = verify(&t);
    assert_eq!(v["pass"], true, "{v}");
    for d in ["agents", "plans"] {
        assert!(
            about(&v, d).is_empty(),
            "升级后体检还在说 {d}：{:?}",
            about(&v, d)
        );
    }
    let settled = tree(&t.0);
    backend_accounts::manage::wire::align_here(&HomeDoor(t.0.clone()));
    assert_eq!(tree(&t.0), settled, "接好之后再调又动了盘");

    // 两个号各有一份自己的 agents：不合并。
    let u = two_accounts("od-two");
    old_layout(&u);
    u.write(&acct("lab", "agents/a.md"), "甲（夹具句）");
    u.write(&acct("x", "agents/b.md"), "乙（夹具句）");
    backend_accounts::manage::wire::align_here(&HomeDoor(u.0.clone()));
    for n in ["lab", "x"] {
        assert!(!u.is_link(&acct(n, "agents")), "{n} 那份被动了");
        assert!(u.is_link(&acct(n, "plans")), "{n}/plans 没链上");
    }
    assert_eq!(u.read(&acct("lab", "agents/a.md")), "甲（夹具句）");
    assert_eq!(u.read(&acct("x", "agents/b.md")), "乙（夹具句）");
    let v = verify(&u);
    assert_eq!(v["pass"], true, "两份各自的只提示、不报致命：{v}");
    let said = about(&v, "agents");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        checks(&v, "warn").contains(&said[0]) && said[0].contains("lab") && said[0].contains('x'),
        "{said:?}"
    );
}

/// ★ 鉴权式是线上的闭集（`bearer` · `x-api-key` · `none`）：建号入参写了别的词 ⇒ 解码那一下就拒，不进后端再判；
/// 认得的三个原样往返（界面照生成的类型画，不自己写死这三个字）。
#[test]
fn the_auth_style_is_a_closed_set_on_the_wire() {
    let args = |style: &str| {
        serde_json::from_value::<cmd_wire::accounts::AccountAddArgs>(serde_json::json!({
            "name": "k1",
            "kind": "api-key",
            "authStyle": style,
        }))
    };
    assert!(args("bogus").is_err(), "认不出的鉴权式过了解码");
    for word in ["bearer", "x-api-key", "none"] {
        let a = args(word).unwrap_or_else(|e| panic!("{word} 该认得：{e}"));
        assert_eq!(
            serde_json::to_value(a.auth_style).expect("写回"),
            serde_json::json!(word)
        );
        // 线上的词就是 key 表那一格的词（两边的闭集逐个对过来，词不许走样）。
        assert_eq!(
            backend_accounts::relay::file_face::auth_style_of(a.auth_style)
                .map(creds_core::store::AuthStyle::field_value),
            Some(word),
            "线上 {word} 对到 key 表成了别的词"
        );
    }
}

/// ★ 写 key 之前照这台账号库认号目录（`account_of_dir`）：具名号照清单那一格认出那一家；账号 0（那一家的共享根）⇒ 带上家
/// （key 写那一家真读的那一份）；认不出 ⇒ `None`（写口照实拒、不当成缺省那一家写）。
#[test]
fn a_key_is_written_only_for_a_directory_the_library_knows() {
    let home = test_home::scratch("acct-of-dir");
    let accts = crate::platform::paths::home_join(&home, relay_route_core::ACCOUNTS_DIR_REL);
    std::fs::create_dir_all(&accts).unwrap();
    let cx = accts.join("cx");
    std::fs::write(
        accts.join(relay_route_core::ACCOUNTS_MANIFEST_NAME),
        json!({"version": 1, "accounts": [
            {"name": "base", "isDefault": true, "mode": "isolated"},
            {"name": "cx", "configDir": cx.display().to_string(), "agent": "codex", "mode": "isolated"}
        ]})
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        super::account_of_dir(&home, &cx.display().to_string()),
        Some(("codex", None))
    );
    let claude_root = home.join(".claude").display().to_string();
    assert_eq!(
        super::account_of_dir(&home, &claude_root),
        Some(("claude", Some(home.clone())))
    );
    assert_eq!(
        super::account_of_dir(&home, "/nowhere/acct"),
        None,
        "认不出却认了"
    );
}

// ───────────────────────────── 凭据落盘：备份只一行 · 复制出生不宽 · 机密项权限 ─────────────────────────────

/// 删 API 号：备份里那一份 key 表只有被删的那个号那一行（别的号那几行不进备份）、只给本人；回滚照旧放回那一行，另一个号不动。
#[test]
fn removing_an_api_account_backs_up_only_its_own_key_row() {
    let t = machine("rmk-row");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    for (name, key) in [("k1", "sk-first-1111"), ("k2", "sk-second-2222")] {
        ok(
            &t,
            "accounts-add",
            json!({ "name": name, "kind": "api-key", "key": key, "baseUrl": "https://api.example.test" }),
        );
    }
    let got = ok(&t, "accounts-remove", json!({ "name": "k1" }));
    let bk = format!(
        ".cc-monitor/accounts/.backup-{}/root{}",
        got["backup"].as_str().expect("留了备份"),
        key_table(&t).display()
    );
    let saved: Value = serde_json::from_str(&t.read(&bk)).expect("备份里那一份读得懂");
    let ids: Vec<&String> = saved["accounts"]
        .as_object()
        .expect("accounts")
        .keys()
        .collect();
    assert_eq!(ids, ["k1"], "备份里不止被删那一行：{saved}");
    assert_eq!(t.mode(&bk), 0o600);
    let back = ok(&t, "accounts-rollback", json!({ "backup": got["backup"] }));
    assert_eq!(back["applied"], true, "{back}");
    assert_eq!(key_ids(&t), vec!["k1".to_string(), "k2".to_string()]);
}

/// 看门里每一次复制（`files-copy`）落在什么样的目录里：落点所在那一层的权限位 · 里面除了它还有几项（复制之前数）。
struct CopyWatch {
    inner: HomeDoor,
    seen: Mutex<Vec<(String, u32, usize)>>,
}

impl crate::common::door::Door for CopyWatch {
    fn home(&self, r: cmd_wire::files::HomeReq) -> Result<cmd_wire::files::FilesPathReply, Said> {
        self.inner.home(r)
    }
    fn stat(&self, r: cmd_wire::files::StatReq) -> Result<cmd_wire::files::StatReply, Said> {
        self.inner.stat(r)
    }
    fn ls(&self, r: cmd_wire::files::LsReq) -> Result<cmd_wire::files::LsReply, Said> {
        self.inner.ls(r)
    }
    fn peek(
        &self,
        r: cmd_wire::files::FilesPeekReq,
    ) -> Result<cmd_wire::files::FilesPeekReply, Said> {
        self.inner.peek(r)
    }
    fn put(&self, r: cmd_wire::files::FilesPutReq) -> Result<cmd_wire::files::FilesPutReply, Said> {
        self.inner.put(r)
    }
    fn delete(
        &self,
        r: cmd_wire::files::FilesDeleteReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        self.inner.delete(r)
    }
    fn copy(
        &self,
        r: cmd_wire::files::FilesCopyReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        let root = PathBuf::from(String::from_utf8_lossy(r.root.bytes()).into_owned());
        for it in &r.items {
            let to = root.join(String::from_utf8_lossy(it.to.bytes()).into_owned());
            let parent = to.parent().expect("落点有上一层").to_path_buf();
            let mode = std::fs::metadata(&parent)
                .map(|m| m.permissions().mode() & 0o777)
                .unwrap_or(0);
            let others = if parent.is_dir() {
                test_home::list(&parent).len()
            } else {
                0
            };
            self.seen
                .lock()
                .unwrap()
                .push((to.display().to_string(), mode, others));
        }
        self.inner.copy(r)
    }
    fn mkdir(
        &self,
        r: cmd_wire::files::FilesMkdirReq,
    ) -> Result<cmd_wire::files::FilesPathReply, Said> {
        self.inner.mkdir(r)
    }
    fn link(
        &self,
        r: cmd_wire::files::FilesLinkReq,
    ) -> Result<cmd_wire::files::FilesPathReply, Said> {
        self.inner.link(r)
    }
    fn rename_to(
        &self,
        r: cmd_wire::files::FilesRenameReq,
    ) -> Result<cmd_wire::files::FilesPathReply, Said> {
        self.inner.rename_to(r)
    }
    fn chmod(
        &self,
        r: cmd_wire::files::FilesChmodReq,
    ) -> Result<cmd_wire::files::batch::BatchReply, Said> {
        self.inner.chmod(r)
    }
}

/// 号目录里的那几次复制（备份那几份不算）：每一次都落在一层只给本人、里面没别的东西的目录里 ⇒ 抄来的宽权限位那一刻别人走不进去。
fn copies_into_accounts(w: &CopyWatch) -> Vec<(String, u32, usize)> {
    w.seen
        .lock()
        .unwrap()
        .iter()
        .filter(|(to, ..)| !to.contains(".backup-"))
        .cloned()
        .collect()
}

/// ★ 导入凭据（源是 0644）与私有化（修复把链着共享库的身份项复制成号自己的一份）：门里复制那一下落在一层新建的、
/// 只给本人的空目录里；上位之后 0600，那一层不留。
#[test]
fn copies_of_credentials_are_born_where_no_one_else_can_reach() {
    let t = machine("copy-born");
    ok(&t, "accounts-init", json!({ "name": "lab" }));
    t.write("snap/cred-x.json", "{\"fake\":\"cred-x\"}");
    t.chmod("snap/cred-x.json", 0o644);
    let w = CopyWatch {
        inner: HomeDoor(t.0.clone()),
        seen: Mutex::new(Vec::new()),
    };
    let set = |_: &file_face::KeySetReq| -> Result<file_face::KeySet, Said> {
        panic!("这一趟不写 key")
    };
    call_through(
        &w,
        &t,
        &set,
        "accounts-add",
        json!({ "name": "x", "kind": "subscription", "credFile": "~/snap/cred-x.json" }),
    )
    .expect("加号");
    // 私有化：x 的一份身份项换成链向共享库的链接，修复把它复制回来。
    t.write(".claude/stats-cache.json", "{\"s\":1}");
    std::fs::remove_file(t.p(".cc-monitor/accounts/x/stats-cache.json")).ok();
    std::os::unix::fs::symlink(
        t.p(".claude/stats-cache.json"),
        t.p(".cc-monitor/accounts/x/stats-cache.json"),
    )
    .unwrap();
    call_through(&w, &t, &set, "accounts-repair", json!({})).expect("修复");
    let seen = copies_into_accounts(&w);
    for want in [".credentials.json", "stats-cache.json"] {
        assert!(
            seen.iter().any(|(to, ..)| to.ends_with(want)),
            "{want} 没经门复制：{seen:?}"
        );
    }
    for (to, mode, others) in &seen {
        assert_eq!(*mode, 0o700, "{to} 落的那一层不是只给本人");
        assert_eq!(
            *others, 0,
            "{to} 落在一层有别的东西的目录里（不是新建的那一层）"
        );
    }
    assert_eq!(t.mode(".cc-monitor/accounts/x/.credentials.json"), 0o600);
    assert_eq!(t.mode(".cc-monitor/accounts/x/stats-cache.json"), 0o600);
    assert!(!t.is_link(".cc-monitor/accounts/x/stats-cache.json"));
    let left: Vec<String> = test_home::list(&t.p(".cc-monitor/accounts/x"))
        .into_iter()
        .filter(|n| n.contains("ccm") || n.contains(".tmp"))
        .collect();
    assert_eq!(left, Vec::<String>::new(), "复制用的那一层没收干净");
}

/// ★ 机密项（不只凭据那一份）权限过宽 ⇒ 核对一条致命、那一句说宽在哪；修复改回 0600。
#[test]
fn a_secret_identity_item_that_is_too_wide_fails_and_repair_narrows_it() {
    let t = two_accounts("secret-wide");
    t.chmod(".cc-monitor/accounts/lab/.claude.json", 0o644);
    let v = verify(&t);
    assert_eq!(v["pass"], false, "{v}");
    let fails = checks(&v, "fail");
    assert!(fails.iter().any(|f| f.contains("644")), "{fails:?}");
    ok(&t, "accounts-repair", json!({}));
    assert_eq!(t.mode(".cc-monitor/accounts/lab/.claude.json"), 0o600);
    assert_eq!(verify(&t)["pass"], true);
}

/// ★ 凭据 0400（只本人可读）也是只给本人：核对不报、修复不去改它。
#[test]
fn credentials_readable_only_by_the_owner_pass_and_are_left_alone() {
    let t = two_accounts("secret-0400");
    t.chmod(".cc-monitor/accounts/x/.credentials.json", 0o400);
    let v = verify(&t);
    assert_eq!(v["pass"], true, "{:?}", checks(&v, "fail"));
    let got = ok(&t, "accounts-repair", json!({}));
    assert_eq!(
        t.mode(".cc-monitor/accounts/x/.credentials.json"),
        0o400,
        "{got}"
    );
}

/// 照生产那样把一条交给本体（`change`），「号没了」那一口换成记下号名的替身：回（应答，记下的号名）。
fn gone_through(t: &Tmp, req: wire::Request) -> (Result<AccountChange, Said>, Vec<String>) {
    let table = key_table(t);
    let set = |_: &file_face::KeySetReq| -> Result<file_face::KeySet, Said> {
        unreachable!("这几条不写 key")
    };
    let own = || crate::platform::fs::Own::issue_data_at(table.parent().expect("表所在的那一层"));
    let drop = |v: &Value| file_face::answer_drop_at(&own(), v);
    let restore = |v: &Value| file_face::answer_restore_at(&own(), v);
    let path = || Ok(table.clone());
    let keys = KeyDoor {
        set: &set,
        drop: &drop,
        restore: &restore,
        path: &path,
    };
    let seen = Mutex::new(Vec::new());
    let gone = |name: &str| {
        seen.lock().unwrap().push(name.to_string());
        Vec::new()
    };
    let got = change(&HomeDoor(t.0.clone()), req, &keys, &gone);
    (got, seen.into_inner().unwrap())
}

/// ★ 号从账号表里没了（删号 · 回滚掉一个刚建的号）⇒ `change` 交给「号没了」那一口的号名恰是没了的那一个（默认模型那一条由那一口清）。
#[test]
fn the_gone_hook_hears_exactly_the_accounts_that_left_the_table() {
    let t = two_accounts("gone-remove");
    let (got, seen) = gone_through(
        &t,
        wire::Request::Remove(serde_json::from_value(json!({ "name": "x" })).unwrap()),
    );
    assert!(got.is_ok(), "{got:?}");
    assert_eq!(seen, ["x"], "删号那一趟");
    t.write("snap/cred-y.json", "{\"fake\":\"cred-y\"}");
    let added = ok(
        &t,
        "accounts-add",
        json!({ "name": "y", "kind": "subscription", "credFile": "~/snap/cred-y.json" }),
    );
    let backup = added["backup"].clone();
    let (got, seen) = gone_through(
        &t,
        wire::Request::Rollback(serde_json::from_value(json!({ "backup": backup })).unwrap()),
    );
    assert!(got.is_ok(), "{got:?}");
    assert_eq!(seen, ["y"], "回滚掉刚建的号那一趟");
}

/// ★ 清默认模型那一口（`forget_model_in`）：记着那个号 ⇒ 那一条没了、别的号那一条留着、不说话；
/// 偏好那份读不懂 ⇒ 原样不动，回恰一句（进删号回包的 `notes`，不吞）。
#[test]
fn forgetting_a_gone_accounts_model_touches_only_that_entry_and_says_when_it_cannot() {
    let t = tmp("forget-model");
    let home = t.0.clone();
    let own = crate::platform::fs::Own::issue_at(&home);
    let path = crate::common::machine_prefs::path_in(&home);
    // 偏好还没有 ⇒ 不为删号新建一份。
    assert_eq!(
        forget_model_in(Some(&home), &own, "x"),
        Vec::<String>::new()
    );
    assert!(!path.exists(), "删号凭空写了一份偏好");
    let req: crate::control::machine_prefs::PrefsSet =
        serde_json::from_value(json!({ "models": { "x": "opus", "lab": "sonnet" } })).unwrap();
    crate::control::machine_prefs::answer_set_in(Some(&home), &own, &req).unwrap();
    assert_eq!(
        forget_model_in(Some(&home), &own, "x"),
        Vec::<String>::new()
    );
    let models = crate::control::machine_prefs::read_at(&path).prefs().models;
    assert_eq!(models.keys().collect::<Vec<_>>(), ["lab"], "{models:?}");
    std::fs::write(&path, "{ 读不懂").unwrap();
    let notes = forget_model_in(Some(&home), &own, "lab");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("lab"), "那一句没说是哪个号：{notes:?}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{ 读不懂",
        "读不懂的那份被盖了"
    );
}
