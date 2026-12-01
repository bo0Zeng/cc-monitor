//! 要求：设置「扩展」页 —— 各台目录合成「条目 × 机器」一张表、每格的点 · 那台上的各处 · 「装到…」能装到哪几处都由后端判（界面只画，线上没有摘要）；
//! 装 / 卸跨两台走同一对枢纽命令，装到哪由用户选（skill：全局 / 项目；MCP：只项目，全局由后端拒），看过之后源变了 ⇒ `stale`、目标零写；
//! 卸：cc-monitor 装的按装记录撤，不是的先备份再删；备注随目录同步到别的后端；cc-bus 是自带的一行，装它用被写那台二进制里那一份。
use super::*;

/// 卸那一对的入参仍用 JSON 写：经 `typed::take` 解成入参类型（同帧面那一跳；形状不对 ⇒ `bad_args`），回包写成 JSON 比。
fn answer_uninstall_preview(
    d: &dyn Door,
    env: &TestEnv,
    a: &Value,
) -> Result<Value, crate::common::said::Said> {
    let req = crate::wire::typed::take(a)?;
    super::answer_uninstall_preview(d, &env.env(), &req).map(|r| serde_json::to_value(r).unwrap())
}

fn answer_uninstall_apply(
    d: &dyn Door,
    env: &TestEnv,
    record: Record,
    a: &Value,
) -> Result<Value, crate::common::said::Said> {
    let req = crate::wire::typed::take(a)?;
    super::answer_uninstall_apply(d, &env.env(), record, &req)
        .map(|r| serde_json::to_value(r).unwrap())
}

/// 一台机器上一家的扩展住哪（夹具那一份：临时目录 · 替身家）；交给本体时现拼成 [`Env`]（用户级 skill 根经 `Roots` 覆盖）。
struct TestEnv {
    skills: Option<PathBuf>,
    user_mcp: Option<PathBuf>,
    ledger: Option<PathBuf>,
    home: Option<PathBuf>,
    reg: &'static [crate::agents::Adapter],
    /// 规整后的家（默认那一家 ⇒ 缺）。
    agent: Option<cmd_wire::AgentKind>,
}

impl TestEnv {
    fn env(&self) -> Env<'_> {
        Env {
            roots: crate::assets::skill_install::Roots {
                registry: self.reg,
                user: self.skills.as_deref(),
            },
            agent: self.agent.clone(),
            ledger: self.ledger.clone(),
            home: self.home.clone(),
            run: &no_plugin_commands,
        }
    }
}

/// 夹具里不跑插件命令（要跑的那几条判据自己交记账的替身）。
fn no_plugin_commands(
    _: &[String],
) -> Result<crate::assets::plugin_exec::Ran, crate::platform::child::ChildFail> {
    Err(crate::platform::child::ChildFail::Io(
        std::io::Error::other("判据里不跑插件命令"),
    ))
}
use crate::assets::asset_catalog::{Scanned, Snapshot, Visits};
use crate::assets::hub::tests::{ap, pv};
use crate::assets::mcp_sync::{Facts, There};
use crate::common::said::Said;
use crate::control::sessions::launch::aliases::test_support::HomeDoor;
use crate::dial::remote_ask::{Remote, Table};
use crate::wire::typed::Here;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// 判据仍用 JSON 写入参：经 `typed::take` 解成入参类型（同帧面那一跳），回包序列化回 JSON 比。
fn via<R: serde::de::DeserializeOwned, T: serde::Serialize>(
    args: &Value,
    f: impl FnOnce(&R) -> Result<T, crate::common::said::Said>,
) -> Result<Value, crate::common::said::Said> {
    let req = crate::wire::typed::take::<R>(args)?;
    f(&req).map(|t| serde_json::to_value(t).unwrap())
}

/// 写句柄：家目录 ＝ 那份目录文件上两级（`<家>/.cc-monitor/assets-catalog.json`）。
fn own_at(file: &std::path::Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_at(
        file.parent()
            .and_then(std::path::Path::parent)
            .expect("两级"),
    )
}

struct NoFacts;
impl Facts for NoFacts {
    fn path(&self, _p: &str) -> There {
        There::Absent
    }
    fn command(&self, _name: &str) -> Option<bool> {
        None
    }
}

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ext-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ───────────────────────── 表的判定（纯） ─────────────────────────

fn asset(kind: ExtKind, name: &str, digest: &str, project: Option<&str>) -> Asset {
    Asset {
        agent: None,
        kind,
        name: name.into(),
        project: project.map(str::to_string),
        dir: Some(format!("/d/{name}")),
        digest: digest.into(),
        summary: json!({ "description": format!("about {name}") }),
        off: false,
    }
}

fn snap(label: &str, assets: Vec<Asset>, projects: &[&str]) -> Snapshot {
    Snapshot {
        label: label.into(),
        gen: 1,
        seen_at: 0,
        assets,
        project_dirs: projects.iter().map(|p| p.to_string()).collect(),
        notes: BTreeMap::new(),
        shared_mcp: false,
        ccm: None,
    }
}

fn at_s(l: &ExtLoc) -> &str {
    l.project().unwrap_or("user")
}

/// 一格压成一句好比的话：点 · 各处（态，`+卸` = 有卸载，`!` = 不能卸、说了为什么）· 「装到…」（来源 · 建议的那一处 · 各选项，`✗` = 不可选）或没有它的那一句。
fn brief(c: &ExtCell) -> String {
    let st = |s: ExtState| {
        serde_json::to_value(s)
            .unwrap()
            .as_str()
            .unwrap()
            .to_string()
    };
    let places: Vec<String> = c
        .places
        .iter()
        .map(|p| {
            let mark = if p.uninstall {
                "+卸"
            } else if p.note.is_some() {
                "!"
            } else {
                ""
            };
            format!("{}={}{mark}", at_s(&p.at), st(p.state))
        })
        .collect();
    let tail = match &c.bring {
        None => format!("note:{}", c.note.clone().unwrap_or_default()),
        Some(b) => format!(
            "bring<{}@{}>@{} [{}]",
            b.from.as_deref().unwrap_or("here"),
            at_s(&b.scope.from),
            at_s(&b.scope.to),
            b.targets
                .iter()
                .map(|t| format!("{}{}", at_s(&t.at), if t.ok { "" } else { "✗" }))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    };
    format!("{}:{} {tail}", st(c.state), places.join(","))
}

/// ★ 表格判据：持有人最多的那一版算「这一版」、打平时本机优先 · 只在项目里有 ⇒ `project` · 每台展开成各处（全局一行 ＋ 每个装着它的项目）·
/// 用户级 MCP 只读（那一处没有卸载、「装到…」里全局不可选）· 来源那一处不可选 · 建议的落点与来源同级、不行就挑第一个能选的 ·
/// 没连上的那台没有「装到…」也没有卸载 · MCP 那台没项目就说出来 · 自带的 cc-bus 永远有一行、只装全局 · 「新见到」只标上次来看之后第一次见到的。
#[test]
fn the_table_judges_every_cell_place_and_target() {
    let n = |k: &str| copy_text(k, &[]);
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![
                asset(ExtKind::Skill, "s-major", "d1", None),
                asset(ExtKind::Skill, "s-tie", "dA", None),
                asset(ExtKind::Mcp, "m-user", "m1", None),
                asset(ExtKind::Mcp, "m-proj", "m2", Some("/h/p")),
            ],
            &["/h/p", "/shared"],
        ),
    );
    cat.machines.insert(
        "r1".into(),
        snap(
            "u@r1",
            vec![
                asset(ExtKind::Skill, "s-major", "d1", None),
                asset(ExtKind::Skill, "s-tie", "dB", None),
                asset(ExtKind::Skill, "s-proj", "d9", Some("/shared")),
            ],
            &[],
        ),
    );
    cat.machines.insert(
        "r2".into(),
        snap(
            "u@r2",
            vec![asset(ExtKind::Skill, "s-major", "d2", None)],
            &["/x"],
        ),
    );
    cat.known = [
        ("skill/s-major", 5u64),
        ("skill/s-tie", 5),
        ("skill/s-proj", 50),
        ("mcp/m-user", 5),
        ("mcp/m-proj", 5),
    ]
    .iter()
    .map(|(k, t)| (k.to_string(), *t))
    .collect();
    cat.visits = Visits { prev: 10, last: 60 };
    let reach = vec![("devbox".to_string(), Some("r1".to_string()))];
    let list = table(&cat, &reach);
    let names: Vec<(Option<String>, bool, bool, String)> = list
        .machines
        .iter()
        .map(|m| (m.key.clone(), m.here, m.reachable, m.name.clone()))
        .collect();
    assert_eq!(
        names,
        vec![
            (
                None,
                true,
                true,
                copy_core::machine_word(&cmd_wire::Machine::local())
            ),
            (Some("devbox".into()), false, true, "devbox".into()),
            (None, false, false, "u@r2".into()),
        ],
        "本机在前、名字经 machine_word；认得出的用可达表里的名字；没连上的用它自报的称呼"
    );
    // 自己发版的那两样（planned-build · code-picture）另有判据（`a_known_extension_…`）。
    let rows: Vec<&ExtRow> = list
        .rows
        .iter()
        .filter(|r| !is_release(r.kind, &r.name, r.agent.as_ref()))
        .collect();
    let got: Vec<(String, bool, Vec<String>)> = rows
        .iter()
        .map(|r| (r.name.clone(), r.new, r.cells.iter().map(brief).collect()))
        .collect();
    let off = format!("note:{}", n("kit.offline.later"));
    let no_proj = format!("note:{}", n("beExt.note.noProject"));
    let want: Vec<(String, bool, Vec<String>)> = vec![
        (
            "ccm".into(),
            false,
            vec![
                "missing:user=missing bring<here@user>@user [user /h/p✗ /shared✗]".into(),
                "missing:user=missing bring<here@user>@user [user]".into(),
                format!("missing:user=missing {off}"),
            ],
        ),
        (
            "m-proj".into(),
            false,
            vec![
                "project:user=missing,/h/p=same+卸 bring<here@/h/p>@/shared [user✗ /h/p✗ /shared]"
                    .into(),
                format!("missing:user=missing {no_proj}"),
                format!("missing:user=missing {off}"),
            ],
        ),
        (
            "m-user".into(),
            false,
            vec![
                "same:user=same! bring<here@user>@/h/p [user✗ /h/p /shared]".into(),
                format!("missing:user=missing {no_proj}"),
                format!("missing:user=missing {off}"),
            ],
        ),
        (
            "s-major".into(),
            false,
            vec![
                "same:user=same+卸 bring<here@user>@/h/p [user✗ /h/p /shared]".into(),
                "same:user=same+卸 bring<here@user>@user [user]".into(),
                format!("differs:user=differs {off}"),
            ],
        ),
        (
            "s-proj".into(),
            true,
            vec![
                "missing:user=missing bring<devbox@/shared>@/shared [user /h/p /shared]".into(),
                "project:user=missing,/shared=same+卸 bring<devbox@/shared>@user [user]".into(),
                format!("missing:user=missing {off}"),
            ],
        ),
        (
            "s-tie".into(),
            false,
            vec![
                "same:user=same+卸 bring<here@user>@/h/p [user✗ /h/p /shared]".into(),
                "differs:user=differs+卸 bring<here@user>@user [user]".into(),
                format!("missing:user=missing {off}"),
            ],
        ),
    ];
    assert_eq!(got, want);
    // 不可选的那几项各说为什么（同一句话只住后端一处）。
    let m_user = &rows[2].cells[0];
    assert_eq!(m_user.places[0].note, Some(n("beExt.note.userMcpReadOnly")));
    let targets = &m_user.bring.as_ref().unwrap().targets;
    assert_eq!(targets[0].note, Some(n("beExt.note.userMcpReadOnly")));
    let cc = rows[0];
    assert_eq!(
        cc.known,
        Some(ExtKnown {
            from: n("beExt.from.builtin"),
            note: Some(n("beExt.builtin.ccm")),
            hooks: true
        })
    );
    assert!(rows[1..].iter().all(|r| r.known.is_none()));
    let cc_bring = cc.cells[0].bring.as_ref().unwrap();
    assert_eq!(
        cc_bring.targets[1].note,
        Some(n("beExt.target.builtinUserOnly"))
    );
    let wire = serde_json::to_string(&list).unwrap();
    assert!(
        !wire.contains("digest") && !wire.contains("\"d1\""),
        "线上带了摘要：界面就有东西可比了"
    );
    // 正控：摘要确实在目录里（不是因为本来就没有才看不到）。
    assert!(serde_json::to_string(&cat).unwrap().contains("\"d1\""));
    // 从没来看过（prev = 0）⇒ 一条都不标「新」。
    cat.visits = Visits { prev: 0, last: 60 };
    assert!(table(&cat, &reach).rows.iter().all(|r| !r.new));
}

/// 一个扩展常常是「一个 skill ＋ 一个同名 MCP」两样东西（用法说明 ＋ 干活的服务器，code-picture 就是这一形）：
/// 表按（类，名）分行 ⇒ 两条都列出来、各判各的格，不因为同名并成一行或互相盖掉。
#[test]
fn a_skill_and_an_mcp_with_the_same_name_are_listed_as_two_rows() {
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![
                asset(ExtKind::Skill, "code-picture", "d1", None),
                asset(ExtKind::Mcp, "code-picture", "m1", Some("/h/p")),
            ],
            &["/h/p"],
        ),
    );
    let list = table(&cat, &[]);
    let same = format!("note:{}", copy_text("beExt.card.sameMachine", &[]));
    let got: Vec<(Value, String, Vec<String>)> = list
        .rows
        .iter()
        .filter(|r| r.name == "code-picture")
        .map(|r| {
            (
                serde_json::to_value(r.kind).unwrap(),
                r.name.clone(),
                r.cells.iter().map(brief).collect(),
            )
        })
        .collect();
    // skill 那一行是认得的（排在表顶），MCP 那一行照常。
    assert_eq!(
        got,
        vec![
            (
                json!("skill"),
                "code-picture".to_string(),
                vec!["same:user=same+卸 bring<here@user>@/h/p [user✗ /h/p]".to_string()]
            ),
            (
                json!("mcp"),
                "code-picture".to_string(),
                vec![format!("project:user=missing,/h/p=same+卸 {same}")]
            ),
        ]
    );
}

// ───────────────────────── 两台：本机 ＋ 一台假远端 ─────────────────────────

/// 一台机器 = 一个临时家目录（skill 根 · 用户级 MCP · 装记录 · 目录文件 · 一个开过会话的项目）。
struct M {
    env: TestEnv,
    cat: PathBuf,
    label: &'static str,
    proj: PathBuf,
}

fn machine(base: &Path, tag: &'static str) -> M {
    let home = base.join(tag);
    for d in [".cc-monitor", ".claude/skills", "proj"] {
        std::fs::create_dir_all(home.join(d)).unwrap();
    }
    M {
        env: TestEnv {
            skills: Some(home.join(".claude/skills")),
            user_mcp: Some(home.join(".claude.json")),
            ledger: Some(home.join(".cc-monitor/skill-installs.json")),
            home: Some(home.clone()),
            reg: crate::agents::REGISTRY,
            agent: None,
        },
        cat: home.join(".cc-monitor/assets-catalog.json"),
        label: tag,
        proj: home.join("proj"),
    }
}

impl M {
    /// 这台的门：家目录是这台的临时家（不碰真机）。
    fn door(&self) -> HomeDoor {
        HomeDoor(self.env.home.clone().unwrap())
    }
    fn projects(&self) -> Vec<String> {
        vec![self.proj.display().to_string()]
    }
    fn scan(&self) -> Scanned {
        let s = crate::agents::claudecode::assets::scan_at(
            self.env.skills.as_deref(),
            self.env.user_mcp.as_deref(),
            &self.projects(),
        );
        let (assets, problems) = asset_catalog::assets_from(&[s]);
        let home = self.env.home.clone().unwrap();
        Scanned {
            assets,
            projects: self.projects(),
            problems,
            shared_mcp: crate::accounts::manage::mcp_share_exec::store_path_in(&home).is_some(),
        }
    }
    fn refresh(&self, incoming: Option<BTreeMap<String, Snapshot>>) -> Catalog {
        asset_catalog::update_with(
            &own_at(&self.cat),
            self.scan(),
            self.label,
            incoming,
            false,
            100,
        )
        .expect("目录记不下")
        .0
    }
    /// 这台跑一条内层命令（与生产那几条同一个本体，只是根换成这台的临时家目录）。
    fn inner(&self, cmd: &str, args: &Value) -> Result<Value, crate::common::said::Said> {
        let skills = self.env.skills.clone().unwrap();
        let ledger = self.env.ledger.clone().unwrap();
        // 用户级根换成这台的临时家；项目级照项目目录由本体自己算。
        let roots = crate::assets::skill_install::Roots {
            registry: crate::agents::REGISTRY,
            user: Some(&skills),
        };
        let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
            crate::control::machines::skill_ledger::record_at(
                &crate::platform::fs::Own::issue_at(
                    ledger.parent().and_then(std::path::Path::parent).unwrap(),
                ),
                &crate::assets::skill_install::Roots::here_with(Some(&skills)).finder(),
                a,
            )
        };
        let r = match cmd {
            "skill-read" => via(args, |r| {
                super::super::skill_install::answer_read_at(roots, r)
            }),
            "skill-install-plan" => via(args, |r| {
                super::super::skill_install::answer_plan_with(&NoFacts, roots, r)
            }),
            "skill-install-apply" => via(args, |r| {
                super::super::skill_flow::answer_install(
                    &self.door(),
                    &NoFacts,
                    crate::assets::skill_install::Roots::here_with(Some(&skills)),
                    &record,
                    r,
                )
            }),
            "mcp-sync-source" => via(args, |r| {
                super::super::mcp_sync_flow::answer_source(
                    &self.door(),
                    self.env.user_mcp.as_deref(),
                    r,
                )
            }),
            "mcp-sync-preview" => via(args, |r| {
                super::super::mcp_sync_flow::answer_preview(&self.door(), &NoFacts, r)
            }),
            "mcp-sync-apply" => via(args, |r| {
                super::super::mcp_sync_flow::answer_apply(&self.door(), &record, r)
            }),
            "ccm-skill-state" => Ok(serde_json::to_value(
                crate::control::machines::ccm_skill::state_at(&super::builtin_set(), &skills),
            )
            .unwrap()),
            "ccm-skill-install" => crate::control::machines::ccm_skill::install_at(
                &self.door(),
                &super::builtin_set(),
                &skills,
                &record,
            )
            .map(|t| serde_json::to_value(t).unwrap()),
            other => Err(crate::common::said::Said::new(
                "unknown_command",
                other.to_string(),
            )),
        };
        r
    }
}

/// 本机那一跳：这台自己。
struct HereM(Arc<M>);
impl Here for HereM {
    fn viewer_tz(&self) -> crate::common::time::Tz {
        Default::default()
    }
    fn ask(&self, cmd: &str, args: Value) -> Result<Value, crate::common::said::Said> {
        self.0.inner(cmd, &args)
    }
}

/// 远端那一跳：从命令行里认出子命令、参数从 stdin 那一行读，交那台自己跑；记下被叫了哪几条。
struct RemoteM(Arc<M>, Mutex<Vec<String>>);
impl Remote for RemoteM {
    fn run<'a>(
        &'a self,
        _dial: &'a Value,
        _command: String,
        _stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        Box::pin(async { Err("走 run_coded".to_string()) })
    }
    fn run_coded<'a>(
        &'a self,
        _dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        let flag = command
            .split(" -- ")
            .nth(1)
            .and_then(|t| t.split('\'').nth(1))
            .unwrap_or_default()
            .trim_start_matches('-')
            .to_string();
        self.1.lock().unwrap().push(flag.clone());
        let args: Value = serde_json::from_str(stdin.as_deref().unwrap_or("null").trim()).unwrap();
        let out = self.0.inner(&flag, &args);
        Box::pin(async move { out.map(|v| v.to_string()) })
    }
}

struct Two {
    a: Arc<M>,
    b: Arc<M>,
    here: Arc<dyn Here>,
    remote: RemoteM,
    reach: Table,
}

fn two(tag: &str) -> (PathBuf, Two) {
    two_with(tag, |_| {})
}

/// 同 [`two`]，被写的那台（b）在包成 `Arc` 之前先交 `prep` 改一改（比如给它建账号库）。
fn two_with(tag: &str, prep: impl FnOnce(&mut M)) -> (PathBuf, Two) {
    let base = temp(tag);
    let a = Arc::new(machine(&base, "a"));
    let mut b = machine(&base, "b");
    prep(&mut b);
    let b = Arc::new(b);
    let reach = Table::of(vec![
        <crate::dial::Host as serde::Deserialize>::deserialize(
            &json!({"label": "laptop", "host": "h", "port": 22, "user": "u", "keyPath": "/k"}),
        )
        .unwrap(),
    ]);
    let here: Arc<dyn Here> = Arc::new(HereM(a.clone()));
    let remote = RemoteM(b.clone(), Mutex::new(Vec::new()));
    (
        base,
        Two {
            a,
            b,
            here,
            remote,
            reach,
        },
    )
}

impl Two {
    /// 各台现扫一次、B 的那份并进 A（同步那一跳由 `asset_sync` 的判据管），A 出表。
    fn list(&self) -> ExtList {
        let cb = self.b.refresh(None);
        let ca = self.a.refresh(Some(cb.machines.clone()));
        self.reach.set_peer("laptop", &cb.self_id);
        table(&ca, &reach_of(&self.reach))
    }
    fn cell(&self, list: &ExtList, name: &str, at: usize) -> ExtCell {
        list.rows
            .iter()
            .find(|r| r.name == name)
            .expect("表里没有这一行")
            .cells[at]
            .clone()
    }
}

/// 那一格「装到…」的来源与建议的那一处。
fn bring_of(c: &ExtCell) -> (Option<String>, ExtScope) {
    let b = c.bring.as_ref().expect("这一格没有「装到…」");
    (b.from.clone(), b.scope.clone())
}

/// 那一格里能卸的那一处（只许一处）。
fn removable(c: &ExtCell) -> ExtLoc {
    let at: Vec<&ExtPlace> = c.places.iter().filter(|p| p.uninstall).collect();
    assert_eq!(at.len(), 1, "该有且只有一处能卸：{c:?}");
    at[0].at.clone()
}

/// ★ 端到端：本机有个 skill、假远端没有 —— 表上远端那一格 ○ → 装（中途改源 ⇒ `stale`、远端零写）→ ● → 卸 → ○。
#[tokio::test]
async fn a_skill_goes_to_the_other_machine_and_comes_back_off() {
    let (base, t) = two("e2e-skill");
    let src = t.a.env.skills.clone().unwrap().join("demo");
    std::fs::create_dir_all(src.join("lib")).unwrap();
    std::fs::write(src.join("SKILL.md"), "---\ndescription: d\n---\n").unwrap();
    std::fs::write(src.join("lib/x.txt"), "one\n").unwrap();

    let list = t.list();
    assert_eq!(list.machines[1].key.as_deref(), Some("laptop"));
    assert_eq!(t.cell(&list, "demo", 0).state, ExtState::Same);
    let there = t.cell(&list, "demo", 1);
    assert_eq!(there.state, ExtState::Missing);
    let (from, scope) = bring_of(&there);
    assert_eq!(from, None, "来源是本机");
    assert_eq!(scope.to, ExtLoc::User, "来源在全局 ⇒ 建议装到全局");
    let args =
        json!({ "kind": "skill", "name": "demo", "from": from, "to": "laptop", "scope": scope });

    let card = pv(&t.here, &args, &t.reach, &t.remote).await.expect("看卡");
    assert_eq!(card["writes"], json!(["SKILL.md", "lib/x.txt"]));
    // 看过之后源变了 ⇒ `stale`，远端一个字节不写。
    std::fs::write(src.join("lib/x.txt"), "two\n").unwrap();
    let mut apply = args.clone();
    apply["tokens"] = card["tokens"].clone();
    let e = ap(&t.here, &apply, &t.reach, &t.remote)
        .await
        .expect_err("源变了还装了");
    assert_eq!(e.code.as_deref(), Some("stale"));
    let dst = t.b.env.skills.clone().unwrap().join("demo");
    assert!(!dst.exists(), "stale 了远端还多出了目录");
    assert!(
        !t.b.env.ledger.clone().unwrap().exists(),
        "stale 了远端还记了账"
    );
    assert!(
        !t.remote
            .1
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "skill-install-apply"),
        "stale 了还叫远端去写"
    );

    let card = pv(&t.here, &args, &t.reach, &t.remote).await.expect("重看");
    apply["tokens"] = card["tokens"].clone();
    let done = ap(&t.here, &apply, &t.reach, &t.remote)
        .await
        .expect("装不上");
    assert_eq!(done["changed"], json!(["SKILL.md", "lib/x.txt"]));
    assert_eq!(
        std::fs::read_to_string(dst.join("lib/x.txt")).unwrap(),
        "two\n"
    );

    let list = t.list();
    let there = t.cell(&list, "demo", 1);
    assert_eq!(there.state, ExtState::Same, "装完那一格没变 ●");
    let at = removable(&there);

    // 卸在被卸那台上判、写（界面直问那台）：装记录里有 ⇒ 只撤装时写的。
    let u = json!({ "kind": "skill", "name": "demo", "at": at });
    let card = answer_uninstall_preview(&t.b.door(), &t.b.env, &u).expect("卸之前那张卡");
    assert_eq!(card["recorded"], true);
    assert_eq!(card["files"], json!(["SKILL.md", "lib/x.txt"]));
    let mut ua = u.clone();
    ua["token"] = card["token"].clone();
    let ledger = t.b.env.ledger.clone().unwrap();
    let skills = t.b.env.skills.clone().unwrap();
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &crate::platform::fs::Own::issue_at(
                ledger.parent().and_then(std::path::Path::parent).unwrap(),
            ),
            &crate::assets::skill_install::Roots::here_with(Some(&skills)).finder(),
            a,
        )
    };
    answer_uninstall_apply(&t.b.door(), &t.b.env, &record, &ua).expect("卸不掉");
    assert!(!dst.exists(), "装时建的目录没收掉");

    let list = t.list();
    assert_eq!(
        t.cell(&list, "demo", 1).state,
        ExtState::Missing,
        "卸完那一格没变 ○"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ 端到端（MCP）：本机项目里的一条带密钥 → 装进远端的项目：卡上是待填、远端写下的是用户填的值、来源的值一个字都没过去；
/// 表上那一格 ◎（只在项目里）；卸 ⇒ 按装记录撤、○。
#[tokio::test]
async fn an_mcp_entry_goes_over_without_its_secret_and_comes_back_off() {
    let (base, t) = two("e2e-mcp");
    std::fs::write(
        t.a.proj.join(".mcp.json"),
        json!({ "mcpServers": { "m": { "command": "srv", "env": { "KEY": "secret-A" } } } })
            .to_string(),
    )
    .unwrap();
    let list = t.list();
    let there = t.cell(&list, "m", 1);
    assert_eq!(there.state, ExtState::Missing);
    let (from, scope) = bring_of(&there);
    assert_eq!(
        scope.to,
        ExtLoc::Project {
            dir: t.b.proj.display().to_string()
        },
        "MCP 只装进项目：替那台先挑了它开过会话的那一个"
    );
    let args = json!({ "kind": "mcp", "name": "m", "from": from, "to": "laptop", "scope": scope });
    let card = pv(&t.here, &args, &t.reach, &t.remote).await.expect("看卡");
    assert_eq!(
        card["slots"],
        json!([{ "field": "env", "key": "KEY", "kept": false }])
    );
    assert!(
        !card.to_string().contains("secret-A"),
        "卡上有来源的密钥：{card}"
    );
    let mut apply = args.clone();
    apply["tokens"] = card["tokens"].clone();
    let e = ap(&t.here, &apply, &t.reach, &t.remote)
        .await
        .expect_err("没填值也装了");
    assert_eq!(e.code.as_deref(), Some("needs_input"));
    apply["fill"] = json!({ "env": { "KEY": "typed-B" } });
    ap(&t.here, &apply, &t.reach, &t.remote)
        .await
        .expect("装不上");
    let written = std::fs::read_to_string(t.b.proj.join(".mcp.json")).unwrap();
    assert!(
        written.contains("typed-B") && !written.contains("secret-A"),
        "{written}"
    );

    let list = t.list();
    let there = t.cell(&list, "m", 1);
    assert_eq!(there.state, ExtState::Project, "装进项目之后那一格是 ◎");
    let at = removable(&there);
    let u = json!({ "kind": "mcp", "name": "m", "at": at });
    let card = answer_uninstall_preview(&t.b.door(), &t.b.env, &u).unwrap();
    assert_eq!(
        (card["recorded"].clone(), card["backup"].clone()),
        (json!(true), Value::Null)
    );
    let mut ua = u.clone();
    ua["token"] = card["token"].clone();
    let ledger = t.b.env.ledger.clone().unwrap();
    let skills = t.b.env.skills.clone().unwrap();
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &crate::platform::fs::Own::issue_at(
                ledger.parent().and_then(std::path::Path::parent).unwrap(),
            ),
            &crate::assets::skill_install::Roots::here_with(Some(&skills)).finder(),
            a,
        )
    };
    answer_uninstall_apply(&t.b.door(), &t.b.env, &record, &ua).expect("卸不掉");
    let list = t.list();
    assert_eq!(t.cell(&list, "m", 1).state, ExtState::Missing);
    assert!(
        crate::control::machines::skill_ledger::load_at(&ledger)
            .unwrap()
            .mcp
            .is_empty(),
        "卸完没从装记录里摘掉"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ 装到哪由用户选（正）：本机全局里的一个 skill，在远端那一格「装到…」里全局与那台的项目都能选；选项目 ⇒ 写进那个项目的
/// `.claude/skills/<名>/`，那一格变 ◎、那一处可卸，全局那一处照旧「没有」。
#[tokio::test]
async fn a_user_level_skill_goes_into_a_project_on_the_other_machine() {
    let (base, t) = two("into-project");
    let src = t.a.env.skills.clone().unwrap().join("demo");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("SKILL.md"), "---\ndescription: d\n---\n").unwrap();
    let list = t.list();
    let there = t.cell(&list, "demo", 1);
    let b = there.bring.clone().expect("缺的那一格没有「装到…」");
    let proj = ExtLoc::Project {
        dir: t.b.proj.display().to_string(),
    };
    assert_eq!(
        b.targets
            .iter()
            .map(|x| (x.at.clone(), x.ok))
            .collect::<Vec<_>>(),
        vec![(ExtLoc::User, true), (proj.clone(), true)],
        "skill：全局与那台开过会话的项目都能选"
    );
    let args = json!({ "kind": "skill", "name": "demo", "from": b.from, "to": "laptop",
        "scope": { "from": b.scope.from, "to": proj } });
    let card = pv(&t.here, &args, &t.reach, &t.remote).await.expect("看卡");
    let mut apply = args.clone();
    apply["tokens"] = card["tokens"].clone();
    ap(&t.here, &apply, &t.reach, &t.remote)
        .await
        .expect("装不进项目");
    assert!(t.b.proj.join(".claude/skills/demo/SKILL.md").is_file());
    assert!(
        !t.b.env.skills.clone().unwrap().join("demo").exists(),
        "选的是项目，却写进了全局"
    );
    let there = t.cell(&t.list(), "demo", 1);
    assert_eq!(there.state, ExtState::Project);
    assert_eq!(
        brief(&there).split(' ').next().unwrap(),
        format!("project:user=missing,{}=same+卸", t.b.proj.display())
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ MCP 选全局 ⇒ 后端拒（反）：卡上那一项显示但不可选；就算界面硬交上来，枢纽也在发出任何一跳之前拒掉（来源与被写那台都没被问）。
/// 自带的 cc-bus 选项目同样拒。
#[tokio::test]
async fn the_hub_refuses_a_target_the_table_greys_out() {
    let (base, t) = two("refuse-user");
    std::fs::write(
        t.a.proj.join(".mcp.json"),
        json!({ "mcpServers": { "m": { "command": "srv" } } }).to_string(),
    )
    .unwrap();
    let list = t.list();
    let b = t
        .cell(&list, "m", 1)
        .bring
        .expect("那台有项目，该有「装到…」");
    assert_eq!(
        (
            b.targets[0].at.clone(),
            b.targets[0].ok,
            b.targets[0].note.clone()
        ),
        (
            ExtLoc::User,
            false,
            Some(copy_text("beExt.note.userMcpReadOnly", &[]))
        )
    );
    let user = json!({ "level": "user" });
    for (kind, name, to, why) in [
        ("mcp", "m", user.clone(), "beExt.note.userMcpReadOnly"),
        (
            "skill",
            "ccm",
            json!({ "level": "project", "dir": t.b.proj.display().to_string() }),
            "beExt.target.builtinUserOnly",
        ),
    ] {
        let args = json!({ "kind": kind, "name": name, "from": b.from, "to": "laptop",
            "scope": { "from": b.scope.from, "to": to }, "tokens": { "source": "s", "target": null } });
        let e = pv(&t.here, &args, &t.reach, &t.remote)
            .await
            .expect_err("不可选的那一处也给看卡了");
        assert_eq!(
            (e.code.as_deref(), e.said),
            (Some("refused"), copy_text(why, &[]))
        );
        let e = ap(&t.here, &args, &t.reach, &t.remote)
            .await
            .expect_err("不可选的那一处也给装了");
        assert_eq!(e.code.as_deref(), Some("refused"));
    }
    assert!(
        !t.remote
            .1
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "mcp-sync-apply" || c.starts_with("ccm-skill-")),
        "拒了还叫那台去写 / 去看 cc-bus"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// 在这台的临时家目录里经账号库那一层的本体建库（z）、加一个号（b），每一步之后同步一趟共用的 MCP（同帧面那一跳建完号做的那一步）；
/// 之后它的用户级 MCP 就是各账号共用的那一份。夹具只造结构：登录状态是写死的假邮箱。
#[cfg(unix)]
fn make_library(m: &mut M) {
    use crate::accounts::manage::{mcp_share_exec, wire};
    let home = m.env.home.clone().unwrap();
    let w = |rel: &str, body: &str| {
        let p = home.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    };
    w(".claude/.credentials.json", "{\"fake\":\"cred\"}");
    w(".claude/settings.json", "{}");
    w(
        ".claude.json",
        &json!({ "oauthAccount": { "emailAddress": "z@example.test" }, "mcpServers": {} })
            .to_string(),
    );
    let d = HomeDoor(home.clone());
    fn take<R: serde::de::DeserializeOwned>(v: Value) -> R {
        crate::wire::typed::take(&v).expect("入参")
    }
    let init = wire::run_change(
        &d,
        &wire::Request::Init(take(json!({ "name": "z" }))),
        None,
        &Vec::new,
    )
    .expect("建库");
    assert!(init.change.applied, "{:?}", init.change);
    mcp_share_exec::sync(&d).expect("建库之后同步共用的 MCP");
    wire::run_change(
        &d,
        &wire::Request::Add(take(json!({ "name": "b", "kind": "subscription" }))),
        None,
        &Vec::new,
    )
    .expect("加号");
    mcp_share_exec::sync(&d).expect("加号之后同步共用的 MCP");
    let store = crate::accounts::manage::mcp_share_exec::store_path_in(&home)
        .expect("建了库却没有共用的那一份");
    m.env.user_mcp = Some(store);
}

/// 各账号共用的那一份里此刻有哪几个名字（经帧命令那一侧读，异源于扩展页）。
#[cfg(unix)]
fn shared_names(m: &M) -> Vec<String> {
    crate::accounts::manage::mcp_share_exec::read(&m.door())
        .expect("读共用的那一份")
        .servers
        .into_iter()
        .map(|s| s.name)
        .collect()
}

/// ★ 有账号库的那台：MCP「装到全局」能选；装 ⇒ 写进那台各账号共用的那一份（所有号都有）、卡上说清删除只有一条路与什么时候用上；
/// 从全局卸 ⇒ 共用的那一份里没了。没有账号库的那台全局不可选由 `the_hub_refuses_a_target_the_table_greys_out` 钉。
#[cfg(unix)]
#[tokio::test]
async fn an_mcp_entry_goes_global_into_the_shared_set_and_comes_back_off() {
    let (base, t) = two_with("mcp-global", make_library);
    std::fs::write(
        t.a.proj.join(".mcp.json"),
        json!({ "mcpServers": { "m": { "command": "srv", "env": { "KEY": "secret-A" } } } })
            .to_string(),
    )
    .unwrap();
    let list = t.list();
    let row = list
        .rows
        .iter()
        .find(|r| r.name == "m")
        .expect("表里没有 m");
    let there = row.cells[1].bring.clone().expect("有库的那台该有「装到…」");
    assert_eq!(
        (there.targets[0].at.clone(), there.targets[0].ok),
        (ExtLoc::User, true),
        "有账号库的那台：全局可选"
    );
    let args = json!({ "kind": "mcp", "name": "m", "from": there.from, "to": "laptop",
        "scope": { "from": there.scope.from, "to": { "level": "user" } } });
    let card = pv(&t.here, &args, &t.reach, &t.remote).await.expect("看卡");
    // 逐条比字符串本身（不比 JSON 文本：句子里有换行时 JSON 里是转义的 `\n`）。
    let suspects: Vec<&str> = card["suspects"]
        .as_array()
        .expect("suspects 是数组")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for k in [
        "beExt.card.sharedDeleteHere",
        "beExt.card.sharedNewSessions",
    ] {
        assert!(
            suspects.iter().any(|s| s.contains(&copy_text(k, &[]))),
            "卡上缺一句 {k}：{suspects:?}"
        );
    }
    let mut apply = args.clone();
    apply["tokens"] = card["tokens"].clone();
    apply["fill"] = json!({ "env": { "KEY": "typed-B" } });
    ap(&t.here, &apply, &t.reach, &t.remote)
        .await
        .expect("装不到全局");
    assert_eq!(
        shared_names(&t.b),
        vec!["m".to_string()],
        "共用的那一份里没有它"
    );
    let cell = t.cell(&t.list(), "m", 1);
    assert_eq!(cell.places[0].at, ExtLoc::User);
    assert!(cell.places[0].uninstall, "全局那一处该能卸：{cell:?}");

    let u = json!({ "kind": "mcp", "name": "m", "at": { "level": "user" } });
    let ucard = answer_uninstall_preview(&t.b.door(), &t.b.env, &u).expect("卸之前那张卡");
    assert_eq!(
        ucard["said"],
        copy_text("beExt.uninstall.mcpShared", &[("name", "m")])
    );
    let mut ua = u.clone();
    ua["token"] = ucard["token"].clone();
    let ledger = t.b.env.ledger.clone().unwrap();
    let skills = t.b.env.skills.clone().unwrap();
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &crate::platform::fs::Own::issue_at(
                ledger.parent().and_then(std::path::Path::parent).unwrap(),
            ),
            &crate::assets::skill_install::Roots::here_with(Some(&skills)).finder(),
            a,
        )
    };
    answer_uninstall_apply(&t.b.door(), &t.b.env, &record, &ua).expect("从全局卸不掉");
    assert_eq!(
        shared_names(&t.b),
        Vec::<String>::new(),
        "卸完共用的那一份里还有它"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ 备注随目录同步：一台上写的备注记在它自己那一格，整份并进另一台之后那一行带着它；另一台后来改的（`rev` 更大）压过前一条；
/// 清掉（空串）也照样传过去。
#[test]
fn a_note_travels_with_the_catalog_to_the_other_backend() {
    let (base, t) = two("note");
    let key = asset_catalog::entry_key(None, ExtKind::Skill, "ccm", None);
    let (ca, changed) = asset_catalog::note_with(
        &key,
        "  先装钩子  ",
        &own_at(&t.a.cat),
        "a",
        &|| t.a.scan(),
        101,
    )
    .unwrap();
    assert!(changed);
    let row = |cat: &Catalog| {
        table(cat, &[])
            .rows
            .into_iter()
            .find(|r| r.name == "ccm")
            .unwrap()
            .note
    };
    assert_eq!(row(&ca), Some("先装钩子".to_string()));
    let cb = t.b.refresh(Some(ca.machines.clone()));
    assert_eq!(
        row(&cb),
        Some("先装钩子".to_string()),
        "备注没随目录到另一台"
    );
    let (cb, _) =
        asset_catalog::note_with(&key, "改过了", &own_at(&t.b.cat), "b", &|| t.b.scan(), 102)
            .unwrap();
    let ca = t.a.refresh(Some(cb.machines.clone()));
    assert_eq!(
        row(&ca),
        Some("改过了".to_string()),
        "后写的那一条没压过前一条"
    );
    let (ca, _) =
        asset_catalog::note_with(&key, "", &own_at(&t.a.cat), "a", &|| t.a.scan(), 103).unwrap();
    assert_eq!(row(&ca), None);
    let cb = t.b.refresh(Some(ca.machines.clone()));
    assert_eq!(row(&cb), None, "清掉的那一下没传过去");
    // 同样的字再存一次：目录不变（不扇出）。
    let (_, again) =
        asset_catalog::note_with(&key, "", &own_at(&t.a.cat), "a", &|| t.a.scan(), 104).unwrap();
    assert!(!again);
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ cc-bus 是自带的一行：没人装过也在表上；「装到…」交被写那台用它自己二进制里那一份装（不从别的机器拿）；
/// 装完那一格 ●（与本机后端带的那一版相同）、全局那一处可卸（装记录里有）。
#[tokio::test]
async fn cc_bus_installs_from_the_target_binary_and_shows_as_this_version() {
    let (base, t) = two("ccm");
    let list = t.list();
    let there = t.cell(&list, "ccm", 1);
    assert_eq!(there.state, ExtState::Missing);
    let (from, scope) = bring_of(&there);
    let args =
        json!({ "kind": "skill", "name": "ccm", "from": from, "to": "laptop", "scope": scope });
    let card = pv(&t.here, &args, &t.reach, &t.remote).await.expect("看卡");
    assert_eq!(card["unchanged"], false);
    assert_eq!(card["suspects"], json!([]), "那台原来没有 ⇒ 不用备份");
    let mut apply = args.clone();
    apply["tokens"] = card["tokens"].clone();
    let done = ap(&t.here, &apply, &t.reach, &t.remote)
        .await
        .expect("装不上");
    assert_eq!(done["changed"], card["writes"]);
    assert_eq!(
        t.remote.1.lock().unwrap().clone(),
        vec!["ccm-skill-state", "ccm-skill-state", "ccm-skill-install"],
        "自带的那一个只问被写那台"
    );
    let there = t.cell(&t.list(), "ccm", 1);
    assert_eq!(there.state, ExtState::Same, "装完那一格没变 ●");
    assert_eq!(removable(&there), ExtLoc::User);
    let card = pv(&t.here, &args, &t.reach, &t.remote).await.unwrap();
    assert_eq!(card["unchanged"], true, "装好之后再看：没有要写的");
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ 扫描判据：全仓生产代码里提到 agent 设置文件（`settings.json`）的那几份 == 登记的只读那几份，而且它们一个写盘的写法都没有。
/// 正控：同一把尺子认得出一段现造的「往 settings.json 写」，也认得出一份真在写盘的模块。
#[test]
fn no_production_code_writes_the_agent_settings_file() {
    const NEEDLE: &str = "settings.json";
    const WRITES: &[&str] = &[
        "fs::write",
        "File::create",
        "OpenOptions",
        "write_all",
        "door::put",
        "fs::rename",
        "door::rename",
    ];
    const READ_ONLY: &[&str] = &[
        // 每号各一份的那张表里有 `remote-settings.json`（字样同针，不是那份设置文件）。
        "src/backend/agents/claudecode/accounts.rs",
        // 本机 managed 策略文件 `managed-settings.json`（只读：起会话前看它许不许加载会话插件）。
        "src/backend/agents/claudecode/asks.rs",
        // 读插件开关：远端下发的那份 `remote-settings.json` 与各级设置里的 `enabledPlugins`（只读）。
        "src/backend/agents/claudecode/assets.rs",
        "src/backend/agents/claudecode/footprint.rs",
        "src/backend/agents/claudecode/paths.rs",
    ];
    let code = |text: &str| guard_core::strip_comment_lines(text);
    let writes = |text: &str| WRITES.iter().any(|w| text.contains(w));
    let repo = guard_core::addr::repo_root();
    let files: Vec<(PathBuf, String)> =
        guard_core::scan_tree_excluding(&repo.join("src"), &["rs", "ts"], &[]);
    let mut seen: Vec<String> = files
        .iter()
        .filter(|(_, text)| code(text).contains(NEEDLE))
        .map(|(p, _)| {
            p.strip_prefix(&repo)
                .unwrap_or(p)
                .display()
                .to_string()
                .replace('\\', "/")
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen, READ_ONLY,
        "提到 settings.json 的生产代码多了 / 少了一份"
    );
    for (p, text) in &files {
        if code(text).contains(NEEDLE) {
            assert!(
                !writes(&code(text)),
                "{} 提到 settings.json 又有写盘的写法",
                p.display()
            );
        }
    }
    // 正控：现造一段往 settings.json 写的代码 ⇒ 两条都认得出。
    let fake =
        "let p = home.join(\".claude/settings.json\");\nstd::fs::write(&p, b\"{}\").unwrap();";
    assert!(code(fake).contains(NEEDLE) && writes(&code(fake)));
    let writer = files
        .iter()
        .find(|(p, _)| *p == repo.join("src/backend/platform/fs/own.rs"))
        .expect("正控：后端自有状态文件原子写的那一处不在扫描范围里");
    assert!(
        writes(&code(&writer.1)),
        "正控：写法表认不出一份真在写盘的模块"
    );
}

/// 那一句话里的路径（按文案表那一句的前后两截切出来，不另写一份拼法）。
fn said_path(note: &Value, key: &str) -> PathBuf {
    let tpl = copy_text(key, &[("path", "\u{0}")]);
    let (pre, post) = tpl.split_once('\u{0}').expect("那一句没有 {path}");
    let note = note.as_str().expect("没说放到了哪");
    PathBuf::from(
        note.strip_prefix(pre)
            .and_then(|r| r.strip_suffix(post))
            .unwrap_or_else(|| panic!("认不出那一句：{note}")),
    )
}

/// 不是 cc-monitor 装的：卡上明说、先挪 / 抄进备份再删；看过之后变了 ⇒ `stale`、一个字节不动。
#[test]
fn a_foreign_skill_or_mcp_entry_is_backed_up_before_it_goes() {
    let base = temp("foreign");
    let m = machine(&base, "m");
    let dir = m.env.skills.clone().unwrap().join("mine");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("SKILL.md"), "mine\n").unwrap();
    let record = |_: &crate::control::machines::skill_ledger::RecordReq| Ok(Default::default());
    let u = json!({ "kind": "skill", "name": "mine", "at": { "level": "user" } });
    let card = answer_uninstall_preview(&m.door(), &m.env, &u).unwrap();
    assert_eq!(card["recorded"], false);
    assert_eq!(
        std::path::Path::new(card["backup"].as_str().unwrap()).file_name(),
        Some(std::ffi::OsStr::new("backups")),
        "{card}"
    );
    let mut ua = u.clone();
    ua["token"] = card["token"].clone();
    std::fs::write(dir.join("SKILL.md"), "edited\n").unwrap();
    let e = answer_uninstall_apply(&m.door(), &m.env, &record, &ua).expect_err("变了还删了");
    assert_eq!(e.code.as_deref(), Some("stale"));
    assert!(dir.join("SKILL.md").exists());
    let card = answer_uninstall_preview(&m.door(), &m.env, &u).unwrap();
    ua["token"] = card["token"].clone();
    let done = answer_uninstall_apply(&m.door(), &m.env, &record, &ua).expect("卸不掉");
    assert!(!dir.exists(), "没删");
    let backups = m
        .env
        .home
        .clone()
        .unwrap()
        .join(relay_route_core::EXT_BACKUPS_DIR_REL);
    let kept = said_path(&done["note"], "beExt.uninstall.movedTo");
    assert!(kept.starts_with(&backups), "{kept:?} 不在备份目录里");
    assert_eq!(
        std::fs::read_to_string(kept.join("SKILL.md")).unwrap(),
        "edited\n",
        "挪进备份的是卸之前那一份"
    );

    std::fs::write(
        m.proj.join(".mcp.json"),
        json!({ "mcpServers": { "x": { "command": "c" }, "y": { "command": "d" } } }).to_string(),
    )
    .unwrap();
    let u = json!({ "kind": "mcp", "name": "x", "at": { "level": "project", "dir": m.proj.display().to_string() } });
    let card = answer_uninstall_preview(&m.door(), &m.env, &u).unwrap();
    assert_eq!(card["recorded"], false);
    assert_eq!(card["backup"], Value::Null, "MCP 不另抄备份：{card}");
    let mut ua = u.clone();
    ua["token"] = card["token"].clone();
    let count = || crate::platform::fs::Ro::read_dir(&backups).map_or(0, |d| d.count());
    assert_eq!(count(), 1, "正控：skill 那一份挪进来了");
    let done = answer_uninstall_apply(&m.door(), &m.env, &record, &ua).expect("卸不掉");
    assert_eq!(count(), 1, "MCP 也另抄了一份进备份目录");
    let after: Value =
        serde_json::from_str(&std::fs::read_to_string(m.proj.join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(
        after["mcpServers"],
        json!({ "y": { "command": "d" } }),
        "别的条目动了"
    );
    // 原文只记在装记录里（撤回那一条判据钉）：不另抄、不说抄到了哪。
    assert_eq!(done["note"], Value::Null, "{done}");
    // 这台没建账号库：用户级 MCP 只读，卸也拒。
    let e = answer_uninstall_preview(
        &m.door(),
        &m.env,
        &json!({ "kind": "mcp", "name": "x", "at": { "level": "user" } }),
    )
    .expect_err("用户级也给卸");
    assert_eq!(e.code.as_deref(), Some("refused"));
    let _ = std::fs::remove_dir_all(&base);
}

/// 门只收字：家目录 · skill 目录 · 里面的文件名不是合法 UTF-8 ⇒ 卸那一对照实拒，
/// 不换成替换字符拼出一个指到别处的路径，也一个字节不动。
#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_is_refused_not_rewritten() {
    use std::os::unix::ffi::OsStrExt as _;
    let base = temp("not-utf8");
    let odd = |p: &Path, b: &[u8]| p.join(std::ffi::OsStr::from_bytes(b));
    let u = json!({ "kind": "skill", "name": "mine", "at": { "level": "user" } });
    let record = |_: &crate::control::machines::skill_ledger::RecordReq| Ok(Default::default());
    // 家名不是 UTF-8（skill 在它底下）· 家是字、skill 里一份文件名不是。
    for (shape, home, odd_file) in [
        ("家名", odd(&base, b"h\xff"), false),
        ("文件名", base.join("h"), true),
    ] {
        let mut m = machine(&base, "m");
        m.env.home = Some(home.clone());
        m.env.skills = Some(home.join("skills"));
        m.env.ledger = Some(base.join("ledger.json"));
        let dir = home.join("skills").join("mine");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), "mine\n").unwrap();
        if odd_file {
            std::fs::write(odd(&dir, b"x\xfe.md"), "x\n").unwrap();
        }
        let door = HomeDoor(base.clone());
        let e = answer_uninstall_preview(&door, &m.env, &u).expect_err(shape);
        assert_eq!(e.code.as_deref(), Some("refused"), "{shape}：{e:?}");
        let mut ua = u.clone();
        ua["token"] = json!("t");
        let e = answer_uninstall_apply(&door, &m.env, &record, &ua).expect_err(shape);
        assert_eq!(e.code.as_deref(), Some("refused"), "{shape}：{e:?}");
        assert!(dir.join("SKILL.md").exists(), "{shape}：拒了还动了");
        let _ = std::fs::remove_dir_all(&home);
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// 删一条用户自己写的项目级 MCP 条目 ⇒ 装记录记下删之前的原文（进「改过的用户文件」）；撤回 ⇒ 字节与删之前逐字节相同。
#[test]
fn removing_a_users_own_mcp_entry_is_recorded_and_revert_restores_the_bytes() {
    let base = temp("drop-revert");
    let m = machine(&base, "m");
    let ledger = m.env.ledger.clone().unwrap();
    let own = own_at(&ledger);
    let record = |r: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &own,
            &crate::assets::skill_install::Roots::here_with(None).finder(),
            r,
        )
    };
    let file = m.proj.join(".mcp.json");
    let mine = "{\n  \"mcpServers\": {\n    \"x\": {\"command\": \"c\"},\n    \"y\": {\"command\": \"d\"}\n  }\n}\n";
    std::fs::write(&file, mine).unwrap();
    let u = json!({ "kind": "mcp", "name": "x", "at": { "level": "project", "dir": m.proj.display().to_string() } });
    let card = answer_uninstall_preview(&m.door(), &m.env, &u).unwrap();
    let mut ua = u.clone();
    ua["token"] = card["token"].clone();
    let done = answer_uninstall_apply(&m.door(), &m.env, &record, &ua).expect("卸不掉");
    assert_ne!(std::fs::read_to_string(&file).unwrap(), mine, "正控：删了");
    let touched = crate::control::machines::skill_ledger::load_at(&ledger)
        .unwrap()
        .touched;
    let path = done["path"].as_str().unwrap();
    assert_eq!(touched.keys().collect::<Vec<_>>(), [path], "删了没记账");
    crate::assets::mcp_sync_flow::revert_project(&m.door(), &ledger, &record, path)
        .expect("撤不回");
    assert_eq!(std::fs::read(&file).unwrap(), mine.as_bytes());
    assert!(crate::control::machines::skill_ledger::load_at(&ledger)
        .unwrap()
        .touched
        .is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

/// 旧的两套枢纽命令名（连字符与下划线两种写法，名字现拼、免得本文件自己命中）在仓里零出现
/// （BUILD_ID 的子命令历史那张表是冻结的旧记录，照原样留）。正控：同一把尺子数得出新那一套。
#[test]
fn the_old_hub_command_names_are_gone_from_the_repo() {
    let repo = guard_core::addr::repo_root();
    let old: Vec<String> = ["skill-install", "mcp-sync"]
        .iter()
        .flat_map(|p| [format!("{p}-hub-"), format!("{}_hub_", p.replace('-', "_"))])
        .collect();
    let files = guard_core::scan_tree_excluding(
        &repo,
        &["rs", "ts", "md", "json", "py", "sh", "toml", "tsv"],
        &["tests/backend/build_id_guard.rs"],
    );
    let hits: Vec<String> = files
        .iter()
        .filter(|(_, text)| old.iter().any(|n| text.contains(n.as_str())))
        .map(|(p, _)| p.display().to_string())
        .collect();
    assert_eq!(hits, Vec::<String>::new(), "旧的枢纽命令名还在");
    let new_pair = files
        .iter()
        .filter(|(_, text)| text.contains(concat!("ext-hub", "-preview")))
        .count();
    assert!(new_pair > 0, "正控没过：尺子数不出新那一套");
}

/// ★ 跨语言金样：一趟「装上 → 卸掉」的五份线上成品（表 · 确认卡 · 装完 · 卸之前那张卡 · 卸完）== `ext-flow.golden.json`；
/// 界面的解码器（`ext-reads.ts`）读同一份。临时目录那一截换成 `<BASE>`；只采结构（占位名、占位正文）。
#[tokio::test]
async fn the_wire_matches_the_cross_language_golden() {
    let (base, t) = two("golden");
    let src = t.a.env.skills.clone().unwrap().join("demo");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("SKILL.md"), "---\ndescription: d\n---\n").unwrap();
    let list = t.list();
    let (from, scope) = bring_of(&t.cell(&list, "demo", 1));
    let args =
        json!({ "kind": "skill", "name": "demo", "from": from, "to": "laptop", "scope": scope });
    let card = pv(&t.here, &args, &t.reach, &t.remote).await.unwrap();
    let mut apply = args.clone();
    apply["tokens"] = card["tokens"].clone();
    let done = ap(&t.here, &apply, &t.reach, &t.remote).await.unwrap();
    let u = json!({ "kind": "skill", "name": "demo", "at": { "level": "user" } });
    let ucard = answer_uninstall_preview(&t.b.door(), &t.b.env, &u).unwrap();
    let mut ua = u.clone();
    ua["token"] = ucard["token"].clone();
    let ledger = t.b.env.ledger.clone().unwrap();
    let skills = t.b.env.skills.clone().unwrap();
    let record = |a: &crate::control::machines::skill_ledger::RecordReq| {
        crate::control::machines::skill_ledger::record_at(
            &crate::platform::fs::Own::issue_at(
                ledger.parent().and_then(std::path::Path::parent).unwrap(),
            ),
            &crate::assets::skill_install::Roots::here_with(Some(&skills)).finder(),
            a,
        )
    };
    let udone = answer_uninstall_apply(&t.b.door(), &t.b.env, &record, &ua).unwrap();
    let got = json!({
        "list": serde_json::to_value(&list).unwrap(),
        "card": card,
        "done": done,
        "uninstallCard": ucard,
        "uninstallDone": udone,
    });
    let got: Value = serde_json::from_str(
        &got.to_string()
            .replace(&*base.display().to_string(), "<BASE>"),
    )
    .unwrap();
    let path = guard_core::addr::repo_root().join("tests/__fixtures__/ext-flow.golden.json");
    let want: Value = serde_json::from_str(
        &std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("读不到金样 {path:?}：{e}")),
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(
        got["list"], want["list"],
        "表的线上形状变了 —— 真改了就重打金样（界面解码器读同一份）"
    );
    for k in ["card", "done", "uninstallCard", "uninstallDone"] {
        assert_eq!(got[k], want[k], "`{k}` 的线上形状变了");
    }
}

/// 「装到几台」那一对（`ext-hub-preview` / `-apply`）的回包是界面读的线上形：换形前后逐字节不许变。
/// 换形之前用旧代码跑出来、钉成字面量（临时目录换 `<BASE>`）；没有重写开关。
/// 勾远端那一台（看卡 · 装）；再勾上本机（与来源同一处 ⇒ 没有共同的那一处）。
#[tokio::test]
async fn the_many_hub_pair_keeps_its_wire_bytes() {
    let (base, t) = two("many-wire");
    let src = t.a.env.skills.clone().unwrap().join("demo");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("SKILL.md"), "---\ndescription: d\n---\n").unwrap();
    let cb = t.b.refresh(None);
    let ca = t.a.refresh(Some(cb.machines.clone()));
    t.reach.set_peer("laptop", &cb.self_id);
    let current = move |_visit: bool| Ok((ca.clone(), Vec::new()));
    let b = base.display().to_string();
    let wire = |v: Value| v.to_string().replace(&*b, "<BASE>");
    // 入参照旧用 JSON 写、经 `typed::take` 解成入参类型（同帧面那一跳）。
    use crate::assets::hub_wire::{HubApplyReq, HubReq};
    use crate::wire::typed::take;
    let ask =
        |to: Value| take::<HubReq>(&json!({ "kind": "skill", "name": "demo", "to": to })).unwrap();
    let pre = crate::assets::hub::ext_preview_many(
        &t.here,
        &ask(json!(["laptop"])),
        &t.reach,
        &t.remote,
        &current,
    )
    .await
    .unwrap();
    assert_eq!(wire(json!(pre)), MANY_PREVIEW);
    let card = pre.machines[0].card.clone().unwrap();
    let apply = take::<HubApplyReq>(
        &json!({ "kind": "skill", "name": "demo", "to": ["laptop"], "place": pre.place,
                              "tokens": { "laptop": card.tokens }, "fill": {} }),
    )
    .unwrap();
    let done = crate::assets::hub::ext_apply_many(&t.here, &apply, &t.reach, &t.remote, &current)
        .await
        .unwrap();
    assert_eq!(wire(json!(done)), MANY_APPLY);
    // 两台没有共同的那一处 ⇒ 各台各说一句、`place` 为 `null`。
    let none = crate::assets::hub::ext_preview_many(
        &t.here,
        &ask(json!(["laptop", null])),
        &t.reach,
        &t.remote,
        &current,
    )
    .await
    .unwrap();
    assert_eq!(wire(json!(none)), MANY_NO_PLACE);
    let _ = std::fs::remove_dir_all(&base);
}

/// 「装到几台」：界面交回的 `tokens` 里没有勾上的那一台（看卡时那台没出卡、装时又出了）⇒ 那一台说「重看再装」那句（文案表里的正式说法），
/// 不把线上键名放上卡，也不写那一台。
#[tokio::test]
async fn a_machine_without_a_token_is_told_to_look_again() {
    let (base, t) = two("many-no-token");
    let src = t.a.env.skills.clone().unwrap().join("demo");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("SKILL.md"), "---\ndescription: d\n---\n").unwrap();
    let cb = t.b.refresh(None);
    let ca = t.a.refresh(Some(cb.machines.clone()));
    t.reach.set_peer("laptop", &cb.self_id);
    let current = move |_visit: bool| Ok((ca.clone(), Vec::new()));
    use crate::assets::hub_wire::HubApplyReq;
    use crate::wire::typed::take;
    let apply = take::<HubApplyReq>(&json!({ "kind": "skill", "name": "demo", "to": ["laptop"],
        "place": { "level": "user" }, "tokens": {}, "fill": {} }))
    .unwrap();
    let done = crate::assets::hub::ext_apply_many(&t.here, &apply, &t.reach, &t.remote, &current)
        .await
        .unwrap();
    let m = &done.machines[0];
    assert!(m.done.is_none(), "没看过卡的那台也装了：{m:?}");
    let said = m.error.clone().unwrap_or_default();
    assert_eq!(said, copy_text("beExt.apply.changed", &[]), "{said}");
    assert!(!said.contains("tokens"), "线上键名上了卡：{said}");
    assert!(
        !t.b.env.skills.clone().unwrap().join("demo").exists(),
        "那台被写了"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// 远端那一跳：交给那台跑一条，回包里去掉一格（那台后端版本不同）。
struct ShortReply(RemoteM, &'static str, &'static str);
impl Remote for ShortReply {
    fn run<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        self.0.run(dial, command, stdin)
    }
    fn run_coded<'a>(
        &'a self,
        dial: &'a Value,
        command: String,
        stdin: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<String, Said>> + Send + 'a>> {
        let hit = command.contains(&format!("'--{}'", self.1));
        let drop = self.2;
        let out = self.0.run_coded(dial, command, stdin);
        Box::pin(async move {
            let s = out.await?;
            if !hit {
                return Ok(s);
            }
            let mut v: Value = serde_json::from_str(s.trim()).unwrap();
            v.as_object_mut().unwrap().remove(drop);
            Ok(v.to_string())
        })
    }
}

/// 「装到几台」：那台装完回的包解不出（后端版本不同）⇒ 那一台说「{机器} 后端版本不同」（同内层那一跳），解码器那句不上卡；别台不受牵连。
#[tokio::test]
async fn a_done_that_does_not_parse_says_that_backend_differs() {
    let (base, t) = two("many-short-done");
    let src = t.a.env.skills.clone().unwrap().join("demo");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("SKILL.md"), "---\ndescription: d\n---\n").unwrap();
    let cb = t.b.refresh(None);
    let ca = t.a.refresh(Some(cb.machines.clone()));
    t.reach.set_peer("laptop", &cb.self_id);
    let current = move |_visit: bool| Ok((ca.clone(), Vec::new()));
    use crate::assets::hub_wire::{HubApplyReq, HubReq};
    use crate::wire::typed::take;
    let pre = crate::assets::hub::ext_preview_many(
        &t.here,
        &take::<HubReq>(&json!({ "kind": "skill", "name": "demo", "to": ["laptop"] })).unwrap(),
        &t.reach,
        &t.remote,
        &current,
    )
    .await
    .unwrap();
    let card = pre.machines[0].card.clone().unwrap();
    let apply = take::<HubApplyReq>(&json!({ "kind": "skill", "name": "demo", "to": ["laptop"],
        "place": pre.place, "tokens": { "laptop": card.tokens }, "fill": {} }))
    .unwrap();
    let Two { remote, .. } = t;
    let short = ShortReply(remote, "skill-install-apply", "written");
    let done = crate::assets::hub::ext_apply_many(&t.here, &apply, &t.reach, &short, &current)
        .await
        .unwrap();
    let m = &done.machines[0];
    assert!(m.done.is_none(), "半截回包也拼了结局：{m:?}");
    assert_eq!(
        m.error.as_deref(),
        Some(copy_core::backend_differs("laptop").as_str())
    );
    // 解码器那一句进那一台的 `detail`（界面那一行的复制详情带上它），不上卡。
    let detail = m.detail.as_deref().expect("那一台没带原话");
    assert!(detail.starts_with("skill-install-apply: "), "{detail}");
    let _ = std::fs::remove_dir_all(&base);
}

// 第四手（batch8-6d）换形：每台多一格 `detail`（那一台的原话，进那一行的复制详情；没有 ⇒ `null`），这三份只多了这一格，其余逐字节同换形之前。
const MANY_PREVIEW: &str = r#"{"machines":[{"card":{"config":null,"kind":"skill","name":"demo","path":"<BASE>/b/.claude/skills/demo","slots":[],"stop":null,"suspects":[],"tokens":{"source":"f8dce283cc18be65","target":"9c3ddcd3288c214b"},"unchanged":false,"writes":["SKILL.md"]},"detail":null,"error":null,"files":["<BASE>/b/.claude/skills/demo · SKILL.md"],"name":"laptop","to":"laptop"}],"place":{"level":"user"},"places":[{"at":{"level":"user"},"note":null,"ok":true},{"at":{"dir":"<BASE>/b/proj","level":"project"},"note":null,"ok":true}],"slots":[]}"#;
const MANY_APPLY: &str = r#"{"machines":[{"detail":null,"done":{"changed":["SKILL.md"],"note":null,"path":"<BASE>/b/.claude/skills/demo"},"error":null,"name":"laptop","to":"laptop","unsure":false}]}"#;
const MANY_NO_PLACE: &str = r#"{"machines":[{"card":null,"detail":null,"error":"勾选的机器无共同的可安装位置","files":[],"name":"laptop","to":"laptop"},{"card":null,"detail":null,"error":"勾选的机器无共同的可安装位置","files":[],"name":"本机","to":null}],"place":null,"places":[{"at":{"level":"user"},"note":"来源与目标相同","ok":false},{"at":{"dir":"<BASE>/b/proj","level":"project"},"note":"本机无此位置","ok":false},{"at":{"dir":"<BASE>/a/proj","level":"project"},"note":"laptop 无此位置","ok":false}],"slots":[]}"#;

/// 解调用方给的 ExtLoc 失败时，拒绝体里不回显入参原值（哨兵串）。
#[test]
fn ext_loc_judged_bad_args_omits_sentinel_value_from_rejection() {
    let sentinel = "SENTINEL_SECRET_TOKEN_EXT_LOC_54321";
    let bad_val = serde_json::json!({ "level": sentinel });
    let fail = ExtLoc::shape_of(Some(&bad_val), "place").expect_err("应当因位置格式错误拒绝");
    let rejection = format!("{} {:?}", fail.said, fail.raw);
    assert!(
        !rejection.contains(sentinel),
        "拒绝体中泄露了哨兵串原值：{rejection}"
    );
    assert!(
        rejection.contains("place"),
        "拒绝体应包含字段名：{rejection}"
    );
}

/// ★ 插件一格：用户级开着 ⇒ 与「这一版」比（`same` / `differs`）· 用户级关着、项目里开着 ⇒ `project` · 装着却都关着 ⇒ `off` · 没有 ⇒ `missing`。
/// 没声明插件那一格的家，插件只读：哪一格都没有「装到…」也没有「卸载」，说同一句为什么；每处带自己那一句（版本 · 开关 · 出处）。卸载那条命令收到它的插件 ⇒ 拒。
#[test]
fn a_plugin_cell_says_on_off_or_project_and_offers_no_install() {
    // 没声明插件那一格的家：第二家替身（注册了、`plugin_cells` 是 None）。
    let reg = crate::agents::fake::two_families();
    let said = crate::agents::family_said_among(reg, "fake2");
    let ro = copy_text("beExt.note.pluginReadOnly", &[("family", &said)]);
    let plugin = |digest: &str, project: Option<&str>, off: bool| Asset {
        off,
        agent: Some(cmd_wire::AgentKind::from("fake2")),
        summary: json!({ "market": "mkt", "version": "1.0", "from": "user",
                         "parts": { "skills": ["triage"], "commands": [], "agents": [], "hooks": ["Stop"], "mcp": [] } }),
        ..asset(ExtKind::Plugin, "github", digest, project)
    };
    let mut cat = asset_catalog::fresh("h".into());
    let reach: Vec<(String, Option<String>)> = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|k| (k.to_string(), Some(k.to_string())))
        .collect();
    cat.machines.insert("h".into(), snap("me@h", vec![], &[]));
    cat.machines
        .insert("a".into(), snap("a", vec![plugin("p1", None, false)], &[]));
    cat.machines
        .insert("b".into(), snap("b", vec![plugin("p1", None, false)], &[]));
    cat.machines
        .insert("c".into(), snap("c", vec![plugin("p2", None, false)], &[]));
    cat.machines.insert(
        "d".into(),
        snap(
            "d",
            vec![plugin("p1", None, true), plugin("p1", Some("/w"), false)],
            &["/w"],
        ),
    );
    cat.machines
        .insert("e".into(), snap("e", vec![plugin("p1", None, true)], &[]));
    let list = table_among(reg, &cat, &reach);
    let row = list
        .rows
        .iter()
        .find(|r| r.kind == ExtKind::Plugin && r.name == "github")
        .expect("插件那一行");
    // 字都由后端写：种类那一格 · 每个点与每一处那一句（「只在项目里」带上项目）· 图例有插件行才多「关着」。
    let n = |k: &str| copy_text(k, &[]);
    assert_eq!(row.kind_said, n("beExt.kind.plugin"));
    assert_eq!(row.cells[5].said, n("beExt.state.off"));
    assert_eq!(row.cells[4].places[0].said, n("beExt.state.off"));
    assert_eq!(
        row.cells[4].said,
        copy_text("beExt.state.project", &[("dirs", "/w")])
    );
    let legend: Vec<(ExtState, String)> = list
        .legend
        .iter()
        .map(|g| (g.state, g.said.clone()))
        .collect();
    assert_eq!(
        legend,
        vec![
            (ExtState::Same, n("beExt.legend.same")),
            (ExtState::Differs, n("beExt.legend.differs")),
            (ExtState::Missing, n("reason.spawn.notInstalled")),
            (ExtState::Project, n("beExt.legend.project")),
            (ExtState::Off, n("beExt.state.off")),
        ]
    );
    let mut no_plugin = asset_catalog::fresh("h".into());
    no_plugin.machines.insert(
        "h".into(),
        snap("me@h", vec![asset(ExtKind::Skill, "s", "d", None)], &[]),
    );
    assert!(
        !table(&no_plugin, &[])
            .legend
            .iter()
            .any(|g| g.state == ExtState::Off),
        "没有插件行也列了「关着」"
    );
    let got: Vec<String> = row.cells.iter().map(brief).collect();
    let note = format!("note:{ro}");
    assert_eq!(
        got,
        vec![
            format!("missing:user=missing {note}"),
            format!("same:user=same {note}"),
            format!("same:user=same {note}"),
            format!("differs:user=differs {note}"),
            format!("project:user=off,/w=same {note}"),
            format!("off:user=off {note}"),
        ]
    );
    assert!(row.cells.iter().all(|c| c.bring.is_none()));
    let line = row.cells[1].places[0].line.clone().expect("那一处的那一句");
    assert_eq!(
        line,
        copy_text(
            "beExt.plugin.line",
            &[
                ("version", "1.0"),
                ("on", &copy_text("beExt.plugin.on", &[])),
                ("from", &copy_text("beExt.plugin.fromUser", &[])),
            ],
        )
    );
    let labels: Vec<String> = row.detail.iter().map(|d| d.label.clone()).collect();
    assert_eq!(
        labels,
        [
            "beExt.detail.market",
            "beExt.detail.version",
            "beExt.part.skills",
            "beExt.part.hooks"
        ]
        .iter()
        .map(|k| copy_text(k, &[]))
        .collect::<Vec<_>>()
    );
    // 卸载那条命令收到没声明那一家的插件 ⇒ 拒。
    let d = temp("plugin-uninstall");
    let reg = crate::agents::fake::two_families();
    let env = TestEnv {
        home: Some(d.clone()),
        skills: None,
        user_mcp: None,
        ledger: None,
        reg,
        agent: Some(cmd_wire::AgentKind::from("fake2")),
    };
    let door = HomeDoor(d.clone());
    let e = answer_uninstall_preview(
        &door,
        &env,
        &json!({ "kind": "plugin", "name": "github", "agent": "fake2", "at": { "level": "user" } }),
    )
    .expect_err("插件给卸了");
    let said = crate::agents::family_said_among(reg, "fake2");
    assert_eq!(
        (e.code.as_deref(), e.said),
        (
            Some("refused"),
            copy_text("beExt.note.pluginReadOnly", &[("family", &said)])
        )
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 声明了插件那一格的家：卸之前那张卡写要跑的那一行、记号是列出来的那一条；确认 ⇒ 跑删那一行（名字恰在里面），
/// 看卡之后列出来的那一条变了 ⇒ `stale`、一行都不跑；列里没有它 ⇒ `not_found`；项目那一级 ⇒ 拒。
#[test]
fn a_declared_familys_plugin_is_removed_by_its_own_command() {
    use crate::assets::plugin_exec::Ran;
    use std::cell::RefCell;
    let d = temp("plugin-remove");
    let door = HomeDoor(d.clone());
    // 替身家的写法（`shelf/widget`）与界面交来的光名字（`widget`）不同：删交的是那一家列出来的写法。
    let roster = RefCell::new("shelf/widget 1.0 on\n".to_string());
    let seen: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
    let run = |argv: &[String]| -> Result<Ran, crate::platform::child::ChildFail> {
        seen.borrow_mut().push(argv.to_vec());
        Ok(Ran {
            code: Some(0),
            stdout: if argv.last().map(String::as_str) == Some("roster") {
                roster.borrow().clone()
            } else {
                String::new()
            },
            stderr: String::new(),
        })
    };
    let env = Env {
        roots: crate::assets::skill_install::Roots {
            registry: crate::agents::fake::two_families(),
            user: None,
        },
        agent: None,
        ledger: None,
        home: Some(d.clone()),
        run: &run,
    };
    // 行上带来源（那一家的写法）：卸照它找那一条。
    let req = |name: &str, at: Value| -> ExtUninstallReq {
        crate::wire::typed::take(
            &json!({ "kind": "plugin", "name": name, "source": format!("shelf/{name}"), "at": at }),
        )
        .unwrap()
    };
    let user = json!({ "level": "user" });
    let card = super::answer_uninstall_preview(&door, &env, &req("widget", user.clone()))
        .expect("声明了 ⇒ 出卡");
    assert_eq!(card.path, "fakeagent gadget drop shelf/widget");
    assert_eq!(card.files, ["widget"]);
    assert_eq!(card.backup, None);
    assert_eq!(
        card.said,
        copy_text(
            "beExt.uninstall.pluginByCommand",
            &[("cmd", "fakeagent gadget drop shelf/widget")]
        )
    );
    let noop = |_: &crate::control::machines::skill_ledger::RecordReq| -> Result<_, Said> {
        Ok(Default::default())
    };
    let apply = |token: &str| -> ExtUninstallApplyReq {
        crate::wire::typed::take(&json!({ "kind": "plugin", "name": "widget",
                                          "source": "shelf/widget", "at": user, "token": token }))
        .unwrap()
    };
    // 看卡之后变了（关掉了）⇒ stale，不跑删。
    *roster.borrow_mut() = "shelf/widget 1.0 off\n".into();
    seen.borrow_mut().clear();
    let e = super::answer_uninstall_apply(&door, &env, &noop, &apply(&card.token))
        .expect_err("变了还删");
    assert_eq!(e.code.as_deref(), Some("stale"));
    assert!(seen
        .borrow()
        .iter()
        .all(|a| !a.contains(&"drop".to_string())));
    *roster.borrow_mut() = "shelf/widget 1.0 on\n".into();
    let done =
        super::answer_uninstall_apply(&door, &env, &noop, &apply(&card.token)).expect("确认 ⇒ 删");
    assert!(seen
        .borrow()
        .iter()
        .any(|a| a == &["fakeagent", "gadget", "drop", "shelf/widget"]));
    assert_eq!(done.changed, ["shelf/widget"]);
    let e = super::answer_uninstall_preview(&door, &env, &req("lamp", user.clone()))
        .expect_err("列里没有");
    assert_eq!(e.code.as_deref(), Some("not_found"));
    let e = super::answer_uninstall_preview(
        &door,
        &env,
        &req(
            "widget",
            json!({ "level": "project", "dir": d.display().to_string() }),
        ),
    )
    .expect_err("项目那一级");
    assert_eq!(e.code.as_deref(), Some("refused"));
    // 自己发版的那一样是拷进 skills 目录的那一份，不经那一家的插件命令卸：拒，一行不跑。
    seen.borrow_mut().clear();
    let e = super::answer_uninstall_preview(&door, &env, &req("planned-build", user.clone()))
        .expect_err("自己发版的插件给卸了");
    assert_eq!(
        (e.code.as_deref(), e.said),
        (
            Some("refused"),
            copy_text("beExt.uninstall.releasePlugin", &[])
        )
    );
    assert!(seen.borrow().is_empty(), "拒了还跑命令");
    // 只读那一句只说没声明的那一家。
    assert_eq!(
        read_only_among(crate::agents::fake::two_families(), ExtKind::Plugin, None),
        None
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 那一家列出来同一个光名字两条（写法不同）：卸照行上带的来源（那一家的写法）找那一条、只删它；
/// 插件不带来源 ⇒ 入参错，一条删都不跑（不照光名字猜、不取第一条）。
#[test]
fn a_plugin_is_uninstalled_by_its_rows_source_not_its_bare_name() {
    use crate::assets::plugin_exec::Ran;
    use std::cell::RefCell;
    let d = temp("plugin-dup");
    let door = HomeDoor(d.clone());
    let seen: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
    let run = |argv: &[String]| -> Result<Ran, crate::platform::child::ChildFail> {
        seen.borrow_mut().push(argv.to_vec());
        Ok(Ran {
            code: Some(0),
            stdout: if argv.last().map(String::as_str) == Some("roster") {
                "shelf/widget 1.0 on\nrack/widget 2.0 on\n".to_string()
            } else {
                String::new()
            },
            stderr: String::new(),
        })
    };
    let env = Env {
        roots: crate::assets::skill_install::Roots {
            registry: crate::agents::fake::two_families(),
            user: None,
        },
        agent: None,
        ledger: None,
        home: Some(d.clone()),
        run: &run,
    };
    let user = json!({ "level": "user" });
    let noop = |_: &crate::control::machines::skill_ledger::RecordReq| -> Result<_, Said> {
        Ok(Default::default())
    };
    // 不带来源 ⇒ 说不出是哪一条：入参错，一条删都不跑（不照光名字猜）。
    let bare: ExtUninstallReq =
        crate::wire::typed::take(&json!({ "kind": "plugin", "name": "widget", "at": user }))
            .unwrap();
    let e = super::answer_uninstall_preview(&door, &env, &bare).expect_err("没带来源给了卡");
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    // 带了 rack 那一行的来源 ⇒ 卡与删都只认那一条。
    let req: ExtUninstallReq = crate::wire::typed::take(
        &json!({ "kind": "plugin", "name": "widget", "source": "rack/widget", "at": user }),
    )
    .unwrap();
    let card = super::answer_uninstall_preview(&door, &env, &req).expect("带来源却没给卡");
    assert_eq!(card.path, "fakeagent gadget drop rack/widget");
    let apply: ExtUninstallApplyReq = crate::wire::typed::take(&json!({ "kind": "plugin",
        "name": "widget", "source": "rack/widget", "at": user, "token": card.token }))
    .unwrap();
    let done = super::answer_uninstall_apply(&door, &env, &noop, &apply).expect("确认却没删");
    assert_eq!(done.changed, ["rack/widget"]);
    let drops: Vec<Vec<String>> = seen
        .borrow()
        .iter()
        .filter(|a| a.contains(&"drop".to_string()))
        .cloned()
        .collect();
    assert_eq!(
        drops,
        [["fakeagent", "gadget", "drop", "rack/widget"]
            .map(String::from)
            .to_vec()],
        "删的不只是那一行的那一条"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ cc-monitor 认得的三样（planned-build · code-picture · cc-bus）一张表列着、各写来源，排在表顶、哪台都没装也在：
/// 一台没装 ⇒ 那一格「推荐 · 未装」、带「装到…」（从发布处来：各台里最新的那一版，不是持有人最多的那一版）；
/// 装了 ⇒ 同一行那一格「已装 · 版本」，不另起一行。
#[test]
fn a_known_extension_is_recommended_where_missing_and_shows_its_version_where_installed() {
    let pb = |digest: &str, version: &str| Asset {
        summary: json!({ "version": version, "from": "manifest",
                         "parts": { "skills": ["planned-build"], "hooks": ["Stop"] } }),
        ..asset(ExtKind::Plugin, "planned-build", digest, None)
    };
    // 什么都没装：三样照列，按表里的次序排在最前，各写来源。
    let mut empty = asset_catalog::fresh("h".into());
    empty.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![asset(ExtKind::Skill, "a-skill", "d", None)],
            &[],
        ),
    );
    let list = table(&empty, &[]);
    let head: Vec<(ExtKind, String, Option<String>)> = list
        .rows
        .iter()
        .map(|r| {
            (
                r.kind,
                r.name.clone(),
                r.known.as_ref().map(|k| k.from.clone()),
            )
        })
        .collect();
    let release = copy_text("beExt.from.release", &[]);
    assert_eq!(
        head,
        vec![
            (
                ExtKind::Plugin,
                "planned-build".into(),
                Some(release.clone())
            ),
            (ExtKind::Skill, "code-picture".into(), Some(release.clone())),
            (
                ExtKind::Skill,
                "ccm".into(),
                Some(copy_text("beExt.from.builtin", &[]))
            ),
            (ExtKind::Skill, "a-skill".into(), None),
        ]
    );
    // 组头那一句也由后端写（界面只在带 known 的那几行前面放它）。
    assert_eq!(list.known_title, copy_text("beExt.list.known", &[]));
    let recommended = copy_text("beExt.state.recommended", &[]);
    assert!(list.rows[..3]
        .iter()
        .all(|r| r.cells[0].state == ExtState::Missing && r.cells[0].said == recommended));
    // 本机装着 0.5.3（两台）· 一台装着 0.5.4 · 一台没装：「这一版」是最新的 0.5.4，不是人多的 0.5.3。
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines
        .insert("h".into(), snap("me@h", vec![pb("old", "0.5.3")], &[]));
    cat.machines
        .insert("a".into(), snap("a", vec![pb("old", "0.5.3")], &[]));
    cat.machines
        .insert("b".into(), snap("b", vec![pb("new", "0.5.10")], &[]));
    cat.machines.insert("c".into(), snap("c", vec![], &["/w"]));
    let reach: Vec<(String, Option<String>)> = ["a", "b", "c"]
        .iter()
        .map(|k| (k.to_string(), Some(k.to_string())))
        .collect();
    let list = table(&cat, &reach);
    let rows: Vec<&ExtRow> = list
        .rows
        .iter()
        .filter(|r| r.name == "planned-build")
        .collect();
    assert_eq!(rows.len(), 1, "装了的另起了一行");
    let row = rows[0];
    let got: Vec<String> = row.cells.iter().map(brief).collect();
    assert_eq!(
        got,
        vec![
            "differs:user=differs bring<b@user>@user [user]".to_string(),
            "differs:user=differs bring<b@user>@user [user]".to_string(),
            format!(
                "same:user=same note:{}",
                copy_text("beExt.card.sameMachine", &[])
            ),
            "missing:user=missing bring<b@user>@user [user]".to_string(),
        ]
    );
    assert_eq!(row.cells[3].said, recommended);
    assert_eq!(
        row.cells[2].said,
        copy_text("beExt.state.sameVersion", &[("version", "0.5.10")])
    );
    // 认得的插件不能从这里卸（卸照 Claude Code 自己的办法），也不替人默认装：没有一处是「装着」以外的样子被改写。
    assert!(row
        .cells
        .iter()
        .all(|c| c.places.iter().all(|p| !p.uninstall)));
}

// ───────────────────────── 照请求里的家（两个替身家） ─────────────────────────

/// ★ 两家同名 skill ⇒ 表里两行、各带家（默认那一家那一行不写家，线上形同只有一家时）；行上「新见到」照带家的条目键判。
#[test]
fn two_families_with_a_same_named_skill_are_two_rows_each_with_its_family() {
    let mut cat = asset_catalog::fresh("h".into());
    let mut second = asset(ExtKind::Skill, "demo", "d2", None);
    second.agent = Some(cmd_wire::AgentKind::from("fake2"));
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![asset(ExtKind::Skill, "demo", "d1", None), second],
            &[],
        ),
    );
    cat.visits.prev = 5;
    cat.known.insert(
        asset_catalog::entry_key(Some("fake2"), ExtKind::Skill, "demo", None),
        9,
    );
    let list = table(&cat, &[]);
    let rows: Vec<Value> = list
        .rows
        .iter()
        .filter(|r| r.name == "demo")
        .map(|r| serde_json::to_value(r).unwrap())
        .collect();
    let got: Vec<(Option<Value>, Value, Value)> = rows
        .iter()
        .map(|r| {
            (
                r.get("agent").cloned(),
                r["new"].clone(),
                r["cells"][0]["state"].clone(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (None, json!(false), json!("same")),
            (Some(json!("fake2")), json!(true), json!("same")),
        ],
        "两家同名的 skill 没分成各带家的两行"
    );
}

/// 一台家里一个项目，两家各在自己的项目级根底下有一份同名 skill（不是 cc-monitor 装的）。
fn two_family_project(tag: &str) -> (PathBuf, PathBuf) {
    let d = temp(tag);
    let proj = d.join("proj");
    for root in [
        crate::agents::fake::project_skills_root(&proj),
        crate::agents::fake::second_project_skills_root(&proj),
    ] {
        std::fs::create_dir_all(root.join("demo")).unwrap();
        std::fs::write(root.join("demo/SKILL.md"), format!("{}\n", root.display())).unwrap();
    }
    std::fs::create_dir_all(d.join(".cc-monitor")).unwrap();
    (d, proj)
}

fn family_env(home: &Path, agent: Option<&str>) -> TestEnv {
    TestEnv {
        skills: None,
        user_mcp: None,
        ledger: Some(home.join(".cc-monitor/skill-installs.json")),
        home: Some(home.to_path_buf()),
        reg: crate::agents::fake::two_families(),
        agent: agent.map(cmd_wire::AgentKind::from),
    }
}

/// ★ 卸照请求里的家：指名第二家 ⇒ 卡上 · 卸掉的是第二家那一份、卡带回家；不指名 ⇒ 默认那一家，卡上不多出 `agent`
/// （旧对端不带 `agent` 的帧照收）；认不出的家 ⇒ `bad_args`，不退回默认那一家。
#[test]
fn uninstall_follows_the_requested_family() {
    let (d, proj) = two_family_project("uninstall-two-families");
    let door = HomeDoor(d.clone());
    let at = json!({ "level": "project", "dir": proj.display().to_string() });
    let first = crate::agents::fake::project_skills_root(&proj).join("demo");
    let second = crate::agents::fake::second_project_skills_root(&proj).join("demo");
    let args = |agent: Option<&str>| {
        let mut a = json!({ "kind": "skill", "name": "demo", "at": at });
        if let Some(k) = agent {
            a["agent"] = json!(k);
        }
        a
    };
    let card =
        answer_uninstall_preview(&door, &family_env(&d, Some("fake2")), &args(Some("fake2")))
            .expect("第二家那一份卸不了");
    assert_eq!(
        (card["path"].clone(), card.get("agent").cloned()),
        (json!(second.display().to_string()), Some(json!("fake2"))),
        "指名第二家，卡上不是第二家那一份"
    );
    let plain = answer_uninstall_preview(&door, &family_env(&d, None), &args(None))
        .expect("默认那一家卸不了");
    assert_eq!(
        (plain["path"].clone(), plain.get("agent").cloned()),
        (json!(first.display().to_string()), None),
        "不带 agent 不是默认那一家，或卡上多出了 agent"
    );
    let mut apply = args(Some("fake2"));
    apply["token"] = card["token"].clone();
    let noop = |_: &crate::control::machines::skill_ledger::RecordReq| -> Result<_, Said> {
        Ok(Default::default())
    };
    answer_uninstall_apply(&door, &family_env(&d, Some("fake2")), &noop, &apply)
        .expect("第二家那一份没卸成");
    assert!(!second.exists(), "第二家那一份还在");
    assert!(first.join("SKILL.md").exists(), "卸第二家却动了默认那一家");
    let e = Env::here(Some(&cmd_wire::AgentKind::from("nope")))
        .err()
        .expect("认不出的家退回了默认那一家");
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    let _ = std::fs::remove_dir_all(&d);
}

/// 一台 `h` 上两家各有一份同名的 `demo`（默认那一家 · `fake2`）。
fn two_family_catalog() -> Catalog {
    let mut cat = asset_catalog::fresh("h".into());
    let mut second = asset(ExtKind::Skill, "demo", "d2", None);
    second.agent = Some(cmd_wire::AgentKind::from("fake2"));
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![asset(ExtKind::Skill, "demo", "d1", None), second],
            &[],
        ),
    );
    cat
}

/// ★ 备注写在带家的那一行上：给第二家那一行写备注 ⇒ 只那一行带备注（行上读的键与写的键同一个）；
/// 不带 `agent` 的帧照收，写的是默认那一家那一行。
#[test]
fn a_note_lands_on_the_row_of_its_family() {
    let cat = std::cell::RefCell::new(two_family_catalog());
    let write = |k: &str, t: &str| -> Result<Catalog, Said> {
        asset_catalog::set_note(&mut cat.borrow_mut(), k, t, 1);
        Ok(cat.borrow().clone())
    };
    let notes = |c: &Catalog| -> Vec<(Option<String>, Option<String>)> {
        table(c, &[])
            .rows
            .iter()
            .filter(|r| r.name == "demo")
            .map(|r| (r.agent.as_deref().map(str::to_string), r.note.clone()))
            .collect()
    };
    let req: ExtNoteReq = crate::wire::typed::take(
        &json!({ "kind": "skill", "name": "demo", "agent": "fake2", "text": "第二家的" }),
    )
    .expect("带 agent 的备注帧收不下");
    let got = answer_note_among(crate::agents::fake::two_families(), &req, &write).unwrap();
    assert_eq!(got.note.as_deref(), Some("第二家的"));
    assert_eq!(
        notes(&cat.borrow()),
        vec![
            (None, None),
            (Some("fake2".into()), Some("第二家的".into()))
        ],
        "第二家那一行的备注没落在它那一行上"
    );
    let plain: ExtNoteReq =
        crate::wire::typed::take(&json!({ "kind": "skill", "name": "demo", "text": "默认的" }))
            .expect("旧对端不带 agent 的帧收不下");
    answer_note_among(crate::agents::fake::two_families(), &plain, &write).unwrap();
    assert_eq!(
        notes(&cat.borrow()),
        vec![
            (None, Some("默认的".into())),
            (Some("fake2".into()), Some("第二家的".into()))
        ],
        "不带 agent 没写到默认那一家那一行"
    );
}

/// ★ 卸项目级 MCP 照那一家：指名第二家 ⇒ 卡上 · 卸掉的是第二家那份行式配置里那一行，别的行一字不变；
/// 默认那一家那一份一个字节不动。
#[test]
fn uninstalling_a_project_mcp_edits_the_requested_familys_file() {
    let (d, proj) = two_family_project("uninstall-mcp-two-families");
    let door = HomeDoor(d.clone());
    let first = proj.join(".fake-mcp.json");
    let second = proj.join("fake2-mcp.conf");
    let first_text = "server x {\"command\":\"a\"}\n";
    let second_text =
        "# 我的设置\nserver x {\"command\":\"c\"}\nlevel 3\nserver y {\"command\":\"d\"}\n";
    std::fs::write(&first, first_text).unwrap();
    std::fs::write(&second, second_text).unwrap();
    let env = |agent: Option<&str>| TestEnv {
        reg: crate::agents::fake::two_families(),
        ..family_env(&d, agent)
    };
    let args = json!({ "kind": "mcp", "name": "x", "agent": "fake2", "at": { "level": "project", "dir": proj.display().to_string() } });
    let card =
        answer_uninstall_preview(&door, &env(Some("fake2")), &args).expect("第二家那一份卸不了");
    assert_eq!(
        (card["path"].clone(), card.get("agent").cloned()),
        (json!(second.display().to_string()), Some(json!("fake2"))),
        "卡上不是第二家那一份"
    );
    let mut apply = args.clone();
    apply["token"] = card["token"].clone();
    let noop = |_: &crate::control::machines::skill_ledger::RecordReq| -> Result<_, Said> {
        Ok(Default::default())
    };
    answer_uninstall_apply(&door, &env(Some("fake2")), &noop, &apply).expect("第二家那一条没卸成");
    assert_eq!(
        std::fs::read_to_string(&second).unwrap(),
        "# 我的设置\nlevel 3\nserver y {\"command\":\"d\"}\n",
        "第二家那份不是只少了那一行"
    );
    assert_eq!(
        std::fs::read_to_string(&first).unwrap(),
        first_text,
        "卸第二家却动了默认那一家的文件"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 「推荐 · 未装」只属默认那一家：第二家在一台上装了一个与推荐项同名的 skill ⇒ 它那一行别的台不标推荐；
/// 默认那一家那一行（哪台都没装）照旧每格都说推荐。
#[test]
fn recommended_is_said_only_on_the_default_familys_row() {
    let mut cat = asset_catalog::fresh("h".into());
    let mut theirs = asset(ExtKind::Skill, "code-picture", "d2", None);
    theirs.agent = Some(cmd_wire::AgentKind::from("fake2"));
    cat.machines
        .insert("h".into(), snap("me@h", vec![theirs], &[]));
    cat.machines.insert("a".into(), snap("a", vec![], &[]));
    let reach = vec![("a".to_string(), Some("a".to_string()))];
    let list = table(&cat, &reach);
    let recommended = copy_text("beExt.state.recommended", &[]);
    let said: Vec<(Option<String>, Vec<bool>)> = list
        .rows
        .iter()
        .filter(|r| r.name == "code-picture")
        .map(|r| {
            (
                r.agent.as_deref().map(str::to_string),
                r.cells.iter().map(|c| c.said == recommended).collect(),
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            (None, vec![true, true]),
            (Some("fake2".into()), vec![false, false]),
        ],
        "第二家同名那一行也标了推荐，或默认那一家的推荐格变了"
    );
}

/// ★ 表上照带家的行认：第二家项目级的 MCP 行给「装到…」，落点里全局那一处拒（全局那一份只认默认那一家）、项目那一处可选；
/// 第二家全局那一级的 MCP 行没有「装到…」、说那一句。默认那一家同名那一行照给。
/// 自己发版的例外只属默认那一家：默认那一家的 planned-build 插件给「装到…」，第二家同名插件只读。
#[test]
fn bring_is_judged_on_the_familys_row() {
    let mut cat = asset_catalog::fresh("h".into());
    let fake2 = || Some(cmd_wire::AgentKind::from("fake2"));
    let mut mcp2 = asset(ExtKind::Mcp, "x", "m2", Some("/p"));
    mcp2.agent = fake2();
    let mut glob2 = asset(ExtKind::Mcp, "g", "g2", None);
    glob2.agent = fake2();
    let mut pb2 = asset(ExtKind::Plugin, "planned-build", "p2", None);
    pb2.agent = fake2();
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![
                asset(ExtKind::Mcp, "x", "m1", Some("/p")),
                mcp2,
                glob2,
                asset(ExtKind::Plugin, "planned-build", "p1", None),
                pb2,
            ],
            &["/p"],
        ),
    );
    cat.machines.insert("a".into(), snap("a", vec![], &["/q"]));
    let reach = vec![("a".to_string(), Some("a".to_string()))];
    let list = table(&cat, &reach);
    let row = |kind: ExtKind, name: &str, second: bool| {
        list.rows
            .iter()
            .find(|r| r.kind == kind && r.name == name && r.agent.is_some() == second)
            .unwrap_or_else(|| panic!("没有 {name}（第二家 {second}）那一行"))
    };
    // 「a」那一格（第二列）。
    let a = |r: &ExtRow| (r.cells[1].bring.is_some(), r.cells[1].note.clone());
    assert_eq!(
        a(row(ExtKind::Mcp, "x", false)).0,
        true,
        "默认那一家的 MCP 没给装到…"
    );
    let family = copy_text("beExt.note.userMcpFamily", &[]);
    let bring = row(ExtKind::Mcp, "x", true).cells[1]
        .bring
        .clone()
        .expect("第二家项目级的 MCP 没给装到…");
    let targets: Vec<(ExtLoc, Option<String>)> = bring
        .targets
        .iter()
        .map(|t| (t.at.clone(), t.note.clone()))
        .collect();
    assert_eq!(
        targets,
        vec![
            (ExtLoc::User, Some(family.clone())),
            (ExtLoc::Project { dir: "/q".into() }, None),
        ],
        "第二家项目级 MCP 的落点：全局那一处没拒，或项目那一处不可选"
    );
    assert_eq!(
        bring.scope.to,
        ExtLoc::Project { dir: "/q".into() },
        "建议的落点不是那台的项目"
    );
    assert_eq!(
        a(row(ExtKind::Mcp, "g", true)),
        (false, Some(family)),
        "第二家全局那一级的 MCP 也给了装到…，或没说为什么"
    );
    assert_eq!(
        a(row(ExtKind::Plugin, "planned-build", false)).0,
        true,
        "默认那一家的 planned-build 没走自己发版的例外"
    );
    assert_eq!(
        a(row(ExtKind::Plugin, "planned-build", true)),
        (
            false,
            Some(copy_text(
                "beExt.note.pluginReadOnly",
                &[("family", &copy_text("rsAgents.family.unsaid", &[]))]
            ))
        ),
        "第二家同名插件也走了自己发版的例外（它不在生产注册表里 ⇒ 叫法照实说名称未声明）"
    );
}

/// ★ 家先规整：指名默认那一家 ⇒ 与不指名同一份（`Env` 里记成缺，卡上不多出 `agent`）。
#[test]
fn naming_the_default_family_is_stored_as_none() {
    let default =
        crate::agents::asset_default_among(crate::agents::REGISTRY).expect("这台有默认那一家");
    let env = Env::here(Some(&cmd_wire::AgentKind::from(default))).expect("指名默认那一家给拒了");
    assert_eq!(env.agent, None, "指名默认那一家没规整成缺");
}

/// ★ 备注也先规整家：指名默认那一家 ⇒ 写到默认那一家那一行；认不出的家 ⇒ `bad_args`、一笔不写。
#[test]
fn a_note_naming_the_default_family_or_an_unknown_one() {
    let cat = std::cell::RefCell::new(two_family_catalog());
    let wrote = std::cell::Cell::new(0);
    let write = |k: &str, t: &str| -> Result<Catalog, Said> {
        wrote.set(wrote.get() + 1);
        asset_catalog::set_note(&mut cat.borrow_mut(), k, t, 1);
        Ok(cat.borrow().clone())
    };
    let take = |v: Value| -> ExtNoteReq { crate::wire::typed::take(&v).unwrap() };
    let reg = crate::agents::fake::two_families();
    answer_note_among(
        reg,
        &take(json!({ "kind": "skill", "name": "demo", "agent": "fake", "text": "默认的" })),
        &write,
    )
    .unwrap();
    let notes: Vec<(Option<String>, Option<String>)> = table(&cat.borrow(), &[])
        .rows
        .iter()
        .filter(|r| r.name == "demo")
        .map(|r| (r.agent.as_deref().map(str::to_string), r.note.clone()))
        .collect();
    assert_eq!(
        notes,
        vec![(None, Some("默认的".into())), (Some("fake2".into()), None)],
        "指名默认那一家的备注没落在默认那一家那一行"
    );
    let n = wrote.get();
    let e = answer_note_among(
        reg,
        &take(json!({ "kind": "skill", "name": "demo", "agent": "ghost", "text": "x" })),
        &write,
    )
    .expect_err("认不出的家也写了备注");
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    assert_eq!(wrote.get(), n, "认不出的家也落了一笔");
}

/// ★ 那一家没声明项目级 MCP 文件 ⇒ 卸那一条 `bad_args`，不退回默认那一家，两份文件都不动。
#[test]
fn uninstalling_a_project_mcp_of_a_family_without_one_is_bad_args() {
    let (d, proj) = two_family_project("uninstall-mcp-no-file");
    let door = HomeDoor(d.clone());
    let first = proj.join(".fake-mcp.json");
    let text = "server x {\"command\":\"a\"}\n";
    std::fs::write(&first, text).unwrap();
    static NONE: std::sync::OnceLock<Vec<crate::agents::Adapter>> = std::sync::OnceLock::new();
    let reg = NONE.get_or_init(|| {
        let fam = |kind, env, wrapper, default| {
            crate::agents::fake::family_row(kind, env, wrapper, default, || None)
        };
        let mut assets = crate::agents::fake::ASSETS_B;
        assets.project_mcp_file = "";
        let second = crate::agents::Adapter {
            assets: Some(assets),
            ..fam("fake2", "CCM_FAKE_B", "fakeb", false)
        };
        vec![fam("fake", "CCM_FAKE_A", "fakea", true), second]
    });
    let env = TestEnv {
        reg,
        ..family_env(&d, Some("fake2"))
    };
    let args = json!({ "kind": "mcp", "name": "x", "agent": "fake2", "at": { "level": "project", "dir": proj.display().to_string() } });
    let e =
        answer_uninstall_preview(&door, &env, &args).expect_err("没声明项目级 MCP 的家也给卸了");
    assert_eq!(e.code.as_deref(), Some("bad_args"), "{}", e.said);
    assert_eq!(
        std::fs::read_to_string(&first).unwrap(),
        text,
        "动了默认那一家的文件"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 项目级 MCP 读不懂 ⇒ 卸那一句带上是哪份文件（不只一个原因片段）。
#[test]
fn an_unreadable_project_mcp_says_which_file() {
    let (d, proj) = two_family_project("uninstall-mcp-unreadable");
    let door = HomeDoor(d.clone());
    let second = proj.join("fake2-mcp.conf");
    std::fs::write(&second, "server x {坏的\n").unwrap();
    let env = TestEnv {
        reg: crate::agents::fake::two_families(),
        ..family_env(&d, Some("fake2"))
    };
    let args = json!({ "kind": "mcp", "name": "x", "agent": "fake2", "at": { "level": "project", "dir": proj.display().to_string() } });
    let e = answer_uninstall_preview(&door, &env, &args).expect_err("读不懂也给卸了");
    assert_eq!(e.code.as_deref(), Some("bad_file"), "{}", e.said);
    assert!(
        e.said.contains(&*second.display().to_string()),
        "那一句没说是哪份文件：{}",
        e.said
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 两家同名 ⇒ 每行带那一家的叫法（后端写好的成品，照注册表里那一家行头上的名字；说不出的家照实说名称未声明、不露 kind）；
/// 只一家 ⇒ 不给这一格（线上形同只有一家时）。
#[test]
fn rows_say_their_family_when_more_than_one_family_is_listed() {
    let saids = |cat: &Catalog| -> Vec<(Option<String>, Option<Value>)> {
        table(cat, &[])
            .rows
            .iter()
            .filter(|r| r.name == "demo")
            .map(|r| {
                (
                    r.agent.as_deref().map(str::to_string),
                    serde_json::to_value(r).unwrap().get("agentSaid").cloned(),
                )
            })
            .collect()
    };
    let default =
        crate::agents::asset_default_among(crate::agents::REGISTRY).expect("这台有默认那一家");
    assert_eq!(
        saids(&two_family_catalog()),
        vec![
            (
                None,
                Some(json!(crate::agents::family_said_among(
                    crate::agents::REGISTRY,
                    default
                )))
            ),
            (
                Some("fake2".into()),
                Some(json!(copy_text("rsAgents.family.unsaid", &[])))
            ),
        ],
        "两家同名的行没各显各家的叫法"
    );
    let mut one = asset_catalog::fresh("h".into());
    one.machines.insert(
        "h".into(),
        snap("me@h", vec![asset(ExtKind::Skill, "demo", "d1", None)], &[]),
    );
    assert_eq!(saids(&one), vec![(None, None)], "只一家也多出了家名那一格");
}

/// ★ 「不止一家」数的是认出来的家：缺家的那行认默认那一家，明写默认那一家的行与它同一家 ⇒ 只一家，不写叫法；
/// 再来一行别家的 ⇒ 两家，缺家的那行写默认那一家的叫法（同账号页 MCP 那一份，判法只一处）。
#[test]
fn a_row_naming_the_default_family_is_the_same_family_as_one_naming_none() {
    let reg = crate::agents::fake::two_families();
    let saids = |rows: Vec<Asset>| -> Vec<(Option<String>, Option<String>)> {
        let mut cat = asset_catalog::fresh("h".into());
        cat.machines.insert("h".into(), snap("me@h", rows, &[]));
        table_among(reg, &cat, &[])
            .rows
            .into_iter()
            .filter(|r| r.name.starts_with("demo"))
            .map(|r| (r.agent.as_deref().map(str::to_string), r.agent_said))
            .collect()
    };
    let mut named = asset(ExtKind::Skill, "demo-b", "d2", None);
    named.agent = Some(cmd_wire::AgentKind::from("fake"));
    let unnamed = asset(ExtKind::Skill, "demo-a", "d1", None);
    assert_eq!(
        saids(vec![unnamed.clone(), named.clone()]),
        vec![(None, None), (Some("fake".into()), None)],
        "明写默认那一家当成了另一家"
    );
    let mut other = asset(ExtKind::Skill, "demo-c", "d3", None);
    other.agent = Some(cmd_wire::AgentKind::from("fake2"));
    let said = |k: &str| Some(crate::agents::family_said_among(reg, k));
    assert_eq!(
        saids(vec![unnamed, named, other]),
        vec![
            (None, said("fake")),
            (Some("fake".into()), said("fake")),
            (Some("fake2".into()), said("fake2")),
        ]
    );
}

/// ★ 第二家的用户级 MCP 不经这里卸（各号共用的那一份是默认那一家的；第二家那一格读的是它自己那份）：
/// 有账号库的那台，表上第二家那一处不给「卸载」、说为什么；默认那一家同名那一处照给。
#[test]
fn a_second_familys_user_mcp_offers_no_uninstall() {
    let mut cat = asset_catalog::fresh("h".into());
    let mut second = asset(ExtKind::Mcp, "x", "m2", None);
    second.agent = Some(cmd_wire::AgentKind::from("fake2"));
    let mut s = snap(
        "me@h",
        vec![asset(ExtKind::Mcp, "x", "m1", None), second],
        &[],
    );
    s.shared_mcp = true;
    cat.machines.insert("h".into(), s);
    let list = table(&cat, &[]);
    let user_place = |second: bool| {
        let r = list
            .rows
            .iter()
            .find(|r| r.kind == ExtKind::Mcp && r.name == "x" && r.agent.is_some() == second)
            .unwrap_or_else(|| panic!("没有 x（第二家 {second}）那一行"));
        let p = &r.cells[0].places[0];
        assert_eq!(p.at, ExtLoc::User);
        (p.uninstall, p.note.clone())
    };
    assert_eq!(
        user_place(false),
        (true, None),
        "默认那一家的全局 MCP 不给卸了"
    );
    assert_eq!(
        user_place(true),
        (false, Some(copy_text("beExt.note.userMcpFamily", &[]))),
        "第二家的全局 MCP 也给了卸载，或没说为什么"
    );
}

/// ★ 指名第二家卸用户级 MCP ⇒ 拒（看卡 · 卸都拒），各号共用的那一份（默认那一家的）一字不变、那一条还在。
#[cfg(unix)]
#[test]
fn uninstalling_a_second_familys_user_mcp_leaves_the_shared_set_alone() {
    let base = temp("uninstall-user-mcp-second");
    let mut m = machine(&base, "b");
    make_library(&mut m);
    let door = m.door();
    crate::accounts::manage::mcp_share_exec::put(&door, "x", &json!({ "command": "srv" }))
        .expect("共用的那一份放不进 x");
    let store = m.env.user_mcp.clone().unwrap();
    let before = std::fs::read_to_string(&store).unwrap();
    let env = TestEnv {
        skills: m.env.skills.clone(),
        user_mcp: m.env.user_mcp.clone(),
        ledger: m.env.ledger.clone(),
        home: m.env.home.clone(),
        reg: crate::agents::fake::two_families(),
        agent: Some(cmd_wire::AgentKind::from("fake2")),
    };
    let args = json!({ "kind": "mcp", "name": "x", "agent": "fake2", "at": { "level": "user" } });
    let want = (
        Some("refused".to_string()),
        copy_text("beExt.note.userMcpFamily", &[]),
    );
    let e = answer_uninstall_preview(&door, &env, &args).expect_err("第二家的全局 MCP 也给了卸卡");
    assert_eq!((e.code.clone(), e.said.clone()), want, "看卡没照第二家拒");
    let mut apply = args.clone();
    apply["token"] = json!(crate::common::digest::fnv_digest(&before));
    let noop = |_: &crate::control::machines::skill_ledger::RecordReq| -> Result<_, Said> {
        Ok(Default::default())
    };
    let e =
        answer_uninstall_apply(&door, &env, &noop, &apply).expect_err("第二家的全局 MCP 也卸了");
    assert_eq!((e.code, e.said), want, "卸没照第二家拒");
    assert_eq!(
        std::fs::read_to_string(&store).unwrap(),
        before,
        "卸第二家却动了各号共用的那一份"
    );
    assert_eq!(
        shared_names(&m),
        vec!["x".to_string()],
        "共用的那一份里 x 没了"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ 声明了插件那一格的家：表上的「卸载」「装到…」只给经那一家插件命令管的（目录里标了 `byCommand` 为真的）；
/// 标了假的不给、说不经插件命令管；没标的（列不出 · 旧对端）也不给、照实说列不出；
/// 标了真、条目上却没有那一家的写法（旧对端扫出的那一形）⇒ 当缺，同列不出。
#[test]
fn only_plugins_its_family_lists_get_uninstall_and_bring() {
    let reg = crate::agents::fake::two_families();
    let keyless = |name: &str, by: Option<bool>| {
        let mut a = asset(ExtKind::Plugin, name, "p1", None);
        a.summary = json!({ "market": "m", "version": "1", "from": "user" });
        if let Some(b) = by {
            a.summary[crate::assets::plugin_exec::BY_COMMAND] = json!(b);
        }
        a
    };
    let plugin = |name: &str, by: Option<bool>| {
        let mut a = keyless(name, by);
        a.summary[crate::assets::plugin_exec::KEY] = json!(format!("shelf/{name}"));
        a
    };
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![
                plugin("widget", Some(true)),
                plugin("lamp", Some(false)),
                plugin("old", None),
                keyless("bare", Some(true)),
            ],
            &[],
        ),
    );
    cat.machines.insert("a".into(), snap("a", vec![], &[]));
    let reach = vec![("a".to_string(), Some("a".to_string()))];
    let list = table_among(reg, &cat, &reach);
    let row = |name: &str| {
        list.rows
            .iter()
            .find(|r| r.kind == ExtKind::Plugin && r.name == name)
            .unwrap_or_else(|| panic!("没有 {name} 那一行"))
    };
    let widget = row("widget");
    assert!(widget.cells[0].places[0].uninstall, "列表里有的没给卸载");
    assert!(widget.cells[1].bring.is_some(), "列表里有的没给装到…");
    let not = copy_text("beExt.plugin.notByCommand", &[]);
    let unlisted = copy_text("beExt.plugin.unlisted", &[]);
    assert_ne!(not, unlisted, "两句该是两把键");
    for (name, not) in [("lamp", &not), ("old", &unlisted), ("bare", &unlisted)] {
        let r = row(name);
        assert!(!r.cells[0].places[0].uninstall, "{name} 给了卸载");
        assert_eq!(r.cells[0].places[0].note.as_deref(), Some(not.as_str()));
        assert!(r.cells[1].bring.is_none(), "{name} 给了装到…");
        assert_eq!(r.cells[1].note.as_deref(), Some(not.as_str()));
    }
    // 有写法的那几行带上来源（写法 ＋ 照市场写好的那一句）；没写法的（旧对端）不带。
    assert_eq!(
        widget.source,
        Some(ExtSource {
            key: Some("shelf/widget".into()),
            said: copy_text("beExt.row.source", &[("market", "m")]),
        })
    );
    assert_eq!(
        row("bare").source.as_ref().and_then(|s| s.key.as_deref()),
        None,
        "没写法的那一行编了来源"
    );
}

/// ★ 同一个光名字在那一家装着两条（两个市场来的）⇒ 表上两行、不取第一条：各带各的来源（写法 · 市场），
/// 各自那一格照自己那一条判（版本各对、各给卸载与「装到…」）；同一来源在两台 ⇒ 仍是一行。
#[test]
fn same_name_plugins_from_two_markets_are_two_rows_each_with_its_source() {
    let reg = crate::agents::fake::two_families();
    let plugin = |market: &str, version: &str| {
        let mut a = asset(ExtKind::Plugin, "widget", &format!("d-{market}"), None);
        a.summary = json!({
            (crate::assets::plugin_exec::KEY): format!("{market}/widget"),
            (crate::assets::plugin_exec::BY_COMMAND): true,
            "market": market,
            "version": version,
            "from": "user",
        });
        a
    };
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![plugin("shelf", "1.0"), plugin("rack", "2.0")],
            &[],
        ),
    );
    cat.machines
        .insert("a".into(), snap("a", vec![plugin("rack", "2.0")], &[]));
    let reach = vec![("a".to_string(), Some("a".to_string()))];
    let list = table_among(reg, &cat, &reach);
    let rows: Vec<&ExtRow> = list
        .rows
        .iter()
        .filter(|r| r.kind == ExtKind::Plugin && r.name == "widget")
        .collect();
    assert_eq!(rows.len(), 2, "同名两条没各出一行：{rows:?}");
    for market in ["shelf", "rack"] {
        let key = format!("{market}/widget");
        let r = rows
            .iter()
            .find(|r| r.source.as_ref().and_then(|s| s.key.as_deref()) == Some(key.as_str()))
            .unwrap_or_else(|| panic!("没有来源 {key} 那一行"));
        assert_eq!(
            r.source.as_ref().map(|s| s.said.clone()),
            Some(copy_text("beExt.row.source", &[("market", market)])),
            "{key} 那一行的来源那一句不对"
        );
        let here = &r.cells[0];
        assert!(here.places[0].uninstall, "{key} 那一行没给卸载");
        assert_eq!(
            r.detail
                .iter()
                .find(|d| d.label == copy_text("beExt.detail.market", &[]))
                .map(|d| d.value.as_str()),
            Some(market),
            "{key} 那一行的内容取了别的那一条"
        );
        // rack 两台都有 ⇒ 一行里两格都在；shelf 只在这台 ⇒ 那台那一格给「装到…」。
        match market {
            "rack" => assert_ne!(
                r.cells[1].state,
                ExtState::Missing,
                "同一来源在两台成了两行"
            ),
            _ => assert!(r.cells[1].bring.is_some(), "shelf 那一行没给装到…"),
        }
    }
}

fn market_plugin(market: &str, keyed: bool) -> Asset {
    let mut a = asset(ExtKind::Plugin, "widget", &format!("d-{market}"), None);
    a.summary = json!({ "market": market, "version": "1.0", "from": "user" });
    if keyed {
        a.summary[crate::assets::plugin_exec::KEY] = json!(format!("{market}/widget"));
    }
    a
}

/// 同名插件几个来源各一行：备注与「新」照那一行的来源各记各的（条目键带来源键），写一行的备注别的行不跟着有。
#[test]
fn same_name_plugin_rows_keep_their_own_note_and_new_mark() {
    let reg = crate::agents::fake::two_families();
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines.insert(
        "h".into(),
        snap(
            "me@h",
            vec![market_plugin("shelf", true), market_plugin("rack", true)],
            &[],
        ),
    );
    let shelf = asset_catalog::entry_key(None, ExtKind::Plugin, "widget", Some("shelf/widget"));
    let rack = asset_catalog::entry_key(None, ExtKind::Plugin, "widget", Some("rack/widget"));
    assert_ne!(shelf, rack, "两个来源同一个键");
    assert!(asset_catalog::note_known(&mut cat, 20));
    assert_eq!(
        cat.known
            .keys()
            .filter(|k| **k == shelf || **k == rack)
            .count(),
        2,
        "{:?}",
        cat.known
    );
    cat.known.insert(rack.clone(), 5);
    cat.visits.prev = 10;
    assert!(asset_catalog::set_note(&mut cat, &shelf, "架上那一个", 30));
    let list = table_among(reg, &cat, &[]);
    let row = |k: &str| {
        list.rows
            .iter()
            .find(|r| r.source.as_ref().and_then(|s| s.key.as_deref()) == Some(k))
            .unwrap_or_else(|| panic!("没有 {k} 那一行"))
    };
    assert_eq!(row("shelf/widget").note.as_deref(), Some("架上那一个"));
    assert_eq!(
        row("rack/widget").note,
        None,
        "别的来源那一行也带了这条备注"
    );
    assert!(row("shelf/widget").new, "后见到的那一个没标新");
    assert!(!row("rack/widget").new, "早见到的那一个也标了新");
    // 写口照行上的来源记：同一来源再写一回落在同一个键上。
    let got = answer_note_among(
        reg,
        &ExtNoteReq {
            kind: ExtKind::Plugin,
            name: "widget".into(),
            agent: None,
            source: Some("rack/widget".into()),
            text: "货架那一个".into(),
        },
        &|key, text| {
            assert_eq!(key, rack, "写口落的键不是那一行的");
            let mut c = cat.clone();
            asset_catalog::set_note(&mut c, key, text, 40);
            Ok(c)
        },
    )
    .unwrap();
    assert_eq!(got.note.as_deref(), Some("货架那一个"));
}

/// 新旧后端混着：旧对端的插件条目上没有那一家的写法 ⇒ 说不出来源，自成一行，那一行照实说「来源不明 · 那台后端是旧版」
/// （不合进有写法的那一行：旧对端不认来源那一格）；有写法的那一行照旧带来源键。
#[test]
fn a_plugin_without_its_familys_key_says_its_source_is_unknown() {
    let reg = crate::agents::fake::two_families();
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines.insert(
        "h".into(),
        snap("me@h", vec![market_plugin("shelf", true)], &[]),
    );
    cat.machines.insert(
        "old".into(),
        snap("old", vec![market_plugin("shelf", false)], &[]),
    );
    let reach = vec![("old".to_string(), Some("old".to_string()))];
    let list = table_among(reg, &cat, &reach);
    let rows: Vec<&ExtRow> = list
        .rows
        .iter()
        .filter(|r| r.kind == ExtKind::Plugin && r.name == "widget")
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let keyed = rows
        .iter()
        .find(|r| r.source.as_ref().and_then(|s| s.key.as_deref()) == Some("shelf/widget"))
        .expect("有写法那一行没了");
    assert_eq!(
        keyed.cells[1].state,
        ExtState::Missing,
        "旧对端那一条合进来了"
    );
    let unknown = rows
        .iter()
        .find(|r| r.source.as_ref().is_some_and(|s| s.key.is_none()))
        .expect("没写法那一行没说");
    assert_eq!(
        unknown.source.as_ref().unwrap().said,
        copy_text("beExt.row.sourceUnknown", &[])
    );
    let wire = serde_json::to_value(unknown).unwrap();
    assert_eq!(
        wire["source"].get("key"),
        None,
        "线上多了一格空的写法：{wire}"
    );
}

/// 离线那一台：那一列照上次同步来的那一份画，那一句由后端写好、带那一份记下的时刻（照看的那台的时区）；连着的不带。
#[test]
fn an_offline_column_says_when_its_snapshot_was_taken() {
    let mut cat = asset_catalog::fresh("h".into());
    cat.machines.insert("h".into(), snap("me@h", vec![], &[]));
    let mut gone = snap("gpu-01", vec![], &[]);
    gone.seen_at = 1_700_000_000;
    cat.machines.insert("g".into(), gone);
    cat.machines.insert("u".into(), snap("up", vec![], &[]));
    let reach = vec![("up".to_string(), Some("u".to_string()))];
    let clock = crate::common::time::TextClock::new(1_700_003_600, &Default::default());
    let mut list = answer_list(
        &ExtListReq::default(),
        &|_| Ok((cat.clone(), vec![])),
        &reach,
    )
    .unwrap();
    assert!(
        list.machines.iter().all(|m| m.offline_said.is_none()),
        "正控：拼表那一步不写字"
    );
    say_offline(&mut list, &clock);
    let said = |name: &str| {
        list.machines
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("没有 {name}"))
            .offline_said
            .clone()
    };
    assert_eq!(
        said("gpu-01"),
        Some(copy_text(
            "beExt.machine.offline",
            &[
                ("machine", "gpu-01"),
                ("time", &clock.text(1_700_000_000).0)
            ]
        ))
    );
    assert_eq!(said("up"), None);
    assert!(list
        .machines
        .iter()
        .filter(|m| m.here)
        .all(|m| m.offline_said.is_none()));
}

/// 卸项目级 MCP（主线 · 第二家同形）：先记账、再写文件 —— 记账写不进 ⇒ 那份配置一个字节不动、整趟照记账那一句报错。
#[test]
fn uninstalling_a_project_mcp_leaves_the_file_alone_when_the_ledger_cannot_record() {
    let (d, proj) = two_family_project("uninstall-mcp-record-first");
    let door = HomeDoor(d.clone());
    let second = proj.join("fake2-mcp.conf");
    let text = "server x {\"command\":\"c\"}\nserver y {\"command\":\"d\"}\n";
    std::fs::write(&second, text).unwrap();
    let env = TestEnv {
        reg: crate::agents::fake::two_families(),
        ..family_env(&d, Some("fake2"))
    };
    let args = json!({ "kind": "mcp", "name": "x", "agent": "fake2", "at": { "level": "project", "dir": proj.display().to_string() } });
    let card = answer_uninstall_preview(&door, &env, &args).expect("卸不了");
    let mut apply = args.clone();
    apply["token"] = card["token"].clone();
    let refuse = |_: &crate::control::machines::skill_ledger::RecordReq| -> Result<_, Said> {
        Err(crate::common::said::Said::new(
            "ledger_unreadable",
            Said::from("记不上".to_string()),
        ))
    };
    let e = answer_uninstall_apply(&door, &env, &refuse, &apply).expect_err("记不上还卸了");
    assert_eq!(e.code.as_deref(), Some("ledger_unreadable"));
    assert_eq!(
        std::fs::read_to_string(&second).unwrap(),
        text,
        "记不上却动了那份配置"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 卸项目级 MCP：账先记上了、文件却写不上（那一层目录只读）⇒ 照记之前的样子把记录放回（`mcp-undo`），整趟报错。
#[cfg(unix)]
#[test]
fn uninstalling_a_project_mcp_puts_the_record_back_when_the_file_cannot_be_written() {
    let (d, proj) = two_family_project("uninstall-mcp-undo");
    let door = HomeDoor(d.clone());
    let second = proj.join("fake2-mcp.conf");
    let text = "server x {\"command\":\"c\"}\nserver y {\"command\":\"d\"}\n";
    std::fs::write(&second, text).unwrap();
    let env = TestEnv {
        reg: crate::agents::fake::two_families(),
        ..family_env(&d, Some("fake2"))
    };
    let args = json!({ "kind": "mcp", "name": "x", "agent": "fake2", "at": { "level": "project", "dir": proj.display().to_string() } });
    let card = answer_uninstall_preview(&door, &env, &args).expect("卸不了");
    let mut apply = args.clone();
    apply["token"] = card["token"].clone();
    let ops = std::cell::RefCell::new(Vec::new());
    let record = |r: &crate::control::machines::skill_ledger::RecordReq| -> Result<_, Said> {
        ops.borrow_mut()
            .push(serde_json::to_value(r).unwrap()["op"].clone());
        Ok(crate::control::machines::skill_ledger::RecordReply {
            prior: Some(Default::default()),
            ..Default::default()
        })
    };
    test_home::set_dir_mode(&proj, 0o555);
    let got = answer_uninstall_apply(&door, &env, &record, &apply);
    test_home::set_dir_mode(&proj, 0o755);
    got.expect_err("写不上却说卸成了");
    assert_eq!(std::fs::read_to_string(&second).unwrap(), text);
    assert_eq!(
        *ops.borrow(),
        vec![json!("mcp-drop"), json!("mcp-undo")],
        "记录没放回"
    );
    let _ = std::fs::remove_dir_all(&d);
}
