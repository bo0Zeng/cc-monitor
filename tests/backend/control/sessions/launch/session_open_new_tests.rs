//! `session-open` 新起那一形：每一格不行时说是哪一格、什么都不起不写；都过了才写分支记录、才起（替身记下被调了什么；tmux 一个都不起）。

use crate::common::said::Said;
use crate::control::sessions::launch::launch_account as la;
use crate::control::sessions::launch::session_batch::{Deps, Listed, NameBase, TermEntry};
use crate::control::sessions::launch::session_open::new::{dir_answer, OpenDirErr, OpenDirReq};
use crate::control::sessions::launch::session_open::new::{expand_home, first_prompt_refused};
use crate::control::sessions::launch::session_open::*;
use serde_json::json;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeSet;

const SRC: &str = "aaaaaaaa-1111-2222-3333-444444444444";
const MSG: &str = "bbbbbbbb-1111-2222-3333-444444444444";
const NEW: &str = "cccccccc-1111-2222-3333-444444444444";
const ENTRY: &str = "/h/.cc-monitor/bin/ccm";
/// 新起时这台先定好的 sid（替身铸的）。
const PRESET: &str = "dddddddd-1111-4222-8333-444444444444";

fn row(name: &str, sid: Option<&str>, agent: bool) -> TermEntry {
    TermEntry {
        host: crate::wire::TerminalHost::Tmux,
        name: name.into(),
        terminal: format!("tmux-{name}"),
        sid: sid.map(str::to_string),
        agent,
    }
}

/// 替身账号库：号 `work` 能用（这台的默认号）；`gone` 选不了。
fn rig_library() -> cmd_wire::accounts::AccountsList {
    use crate::accounts::manage::library::test_support::{list, row_with};
    list(vec![
        row_with("work", |a| {
            a.agent = Some(crate::agents::default_kind().into());
            a.config_dir = Some("/h/.cc/work".into());
            a.is_default = true;
        }),
        row_with("gone", |a| {
            a.agent = Some(crate::agents::default_kind().into());
            a.config_dir = Some("/h/.cc/gone".into());
            a.exists = false;
            a.auth_ready = false;
        }),
    ])
}

/// 交给 ccm 的那一串（`argv[0]` 是入口）照 ccm 自己解、算计划：钉在哪个号上（容器路 ⇒ 照内层那一趟再算一次）。
fn pinned_by(argv: &[String]) -> Option<String> {
    use crate::control::sessions::launch::ccm::plan::{self, Env, Plan};
    let crate::ccm_line::argv::Parsed::Opts(o) =
        crate::ccm_line::argv::test_support::parse(&argv[1..]).expect("ccm 解得动")
    else {
        panic!("该是起会话：{argv:?}")
    };
    let e = Env {
        home: "/h".into(),
        pwd: "/srv/proj".into(),
        accts_manifest: "/nonexistent/accounts.json".into(),
        account_env: "CLAUDE_CONFIG_DIR".into(),
        self_argv: vec![ENTRY.into()],
        ..Default::default()
    };
    match plan::build(&o, &e, &rig_library, None).expect("算得出计划") {
        Plan::Direct(d) => d.pinned_on().map(str::to_string),
        Plan::Container(c) => pinned_by(&c.self_check_argv[..c.self_check_argv.len() - 1]),
        other => panic!("{other:?}"),
    }
}

struct Rig {
    rows: Option<Vec<TermEntry>>,
    ccm_rc: i32,
    ccm: RefCell<Vec<Vec<String>>>,
    mints: RefCell<Vec<String>>,
    forks: RefCell<Vec<(String, String)>>,
    /// 号 `work` 能用；`gone` 选不了（替代 ＝ `work`，这台的默认号）。
    last: Option<&'static str>,
    /// 预标信任那几下：`<号目录> <工作目录> @<此前已交的 ccm 数>`。
    marks: RefCell<Vec<String>>,
    /// 起之前记的「不轮换」：`<sid> <哪一家> @<此前已交的 ccm 数>`；撤掉的：`forget <sid>`。
    rot: RefCell<Vec<String>>,
    /// 起之前那一笔记不成（账本写不进）。
    preset_fails: bool,
}

impl Rig {
    fn new(rows: Option<Vec<TermEntry>>) -> Self {
        Self {
            rows,
            ccm_rc: 0,
            ccm: RefCell::new(vec![]),
            mints: RefCell::new(vec![]),
            forks: RefCell::new(vec![]),
            last: None,
            marks: RefCell::new(vec![]),
            rot: RefCell::new(vec![]),
            preset_fails: false,
        }
    }

    fn call(&self, args: Value) -> Result<Value, Said> {
        let caps: BTreeSet<String> = crate::control::sessions::launch::ccm::ccm_launcher_with(
            crate::platform::tmux::TMUX_PLATFORM,
        )
        .into_iter()
        .map(str::to_string)
        .collect();
        let list = || -> Result<Listed, crate::common::said::Said> {
            Ok(Listed::of(self.rows.clone(), vec![]))
        };
        let record =
            |_: &str, _: Option<&str>| -> Result<(bool, String), crate::common::said::Said> {
                Ok((true, String::new()))
            };
        let end = |_: &str| -> Result<(), crate::common::said::Said> {
            unreachable!("起新会话不结束")
        };
        let send_into = |_: &str, _: &str, _: &str| -> Result<(), crate::common::said::Said> {
            unreachable!("起新会话不往已有的终端里键入")
        };
        let run_ccm =
            |argv: &[String]| -> Result<(i32, String, String), crate::common::said::Said> {
                self.ccm.borrow_mut().push(argv.to_vec());
                Ok((self.ccm_rc, String::new(), "boom".into()))
            };
        let mint = |base: NameBase| -> Result<String, crate::common::said::Said> {
            Ok(match base {
                NameBase::Cwd(cwd) => {
                    self.mints.borrow_mut().push(format!("cwd {cwd}"));
                    "proj-cc-2".into()
                }
                NameBase::ForkOf(src) => {
                    self.mints.borrow_mut().push(format!("fork {src}"));
                    crate::control::sessions::launch::ccm::plan::fork_tmux_base(src)
                }
            })
        };
        let writers = |_: &str| -> Vec<u32> { vec![] };
        let fork = |sid: &str, uuid: &str| -> Result<String, crate::common::said::Said> {
            self.forks.borrow_mut().push((sid.into(), uuid.into()));
            Ok(NEW.into())
        };
        let library = rig_library;
        let last_of = |_: &str| self.last.map(str::to_string);
        let accounts = la::Facts {
            agent: crate::agents::default_kind().into(),
            has_accounts: true,
            library: &library,
            last: &last_of,
        };
        let pretrust = |dir: &str, cwd: &str| {
            let at = self.ccm.borrow().len();
            self.marks.borrow_mut().push(format!("{dir} {cwd} @{at}"));
        };
        let deps = Deps {
            list: &list,
            record: &record,
            end: &end,
            send_into: &send_into,
            run_ccm: &run_ccm,
            mint: &mint,
            caps: &caps,
            host: crate::control::sessions::launch::launch_render::Host {
                windows: false,
                is_dir: |p| p != "/gone" && p != "/h/gone",
                entry: || Some(ENTRY.to_string()),
            },
            accounts: &accounts,
            writers: &writers,
            pretrust: &pretrust,
            open_shell: &|_, _, _| unreachable!("不开空 shell"),
            prefs: &crate::common::machine_prefs::Prefs::default(),
            started: &|_| None,
        };
        let sid = || PRESET.to_string();
        let write = |sid: &str, kind: &str| -> Result<(), crate::common::said::Said> {
            if self.preset_fails {
                return Err(crate::common::said::Said::new("io_failed", "账本写不进"));
            }
            let at = self.ccm.borrow().len();
            self.rot.borrow_mut().push(format!("{sid} {kind} @{at}"));
            Ok(())
        };
        let forget = |sid: &str| self.rot.borrow_mut().push(format!("forget {sid}"));
        let pre = PreRotation {
            sid: &sid,
            write: &write,
            forget: &forget,
        };
        // 解入参同 typed 分派那一步（多一格 · 类型不对 ⇒ `bad_args`），成品照写上线的那一份 JSON 比。
        let req: SessionOpenReq = serde_json::from_value(args).map_err(|e| {
            Said::new(
                "bad_args",
                crate::common::contract::malformed_said(&e.to_string()),
            )
        })?;
        let facts = Facts {
            resume: None,
            fork_tmux: None,
            since: 0,
        };
        answer(
            req,
            facts,
            &deps,
            &fork,
            &pre,
            Some(std::path::Path::new("/h")),
        )
        .map(|r| serde_json::to_value(r).unwrap())
    }
}

/// 新起那一形的入参：`run` · `local` · `ticket` · `account` · `client` 在外层，别的几格进 `what`。
fn req(extra: Value) -> Value {
    let mut v = json!({ "what": { "kind": "new", "agent": "claude", "cwd": "/srv/proj" }, "run": "tmux", "local": false });
    for (k, x) in extra.as_object().unwrap() {
        if ["run", "local", "ticket", "account", "client"].contains(&k.as_str()) {
            v[k] = x.clone();
        } else {
            v["what"][k] = x.clone();
        }
    }
    v
}

fn field_of(e: &Said) -> Value {
    e.data.as_ref().map_or(Value::Null, |d| d["field"].clone())
}

#[test]
fn a_new_session_in_tmux_is_minted_from_the_directory_and_started_detached() {
    let rig = Rig::new(Some(vec![row("proj-cc", None, true)]));
    let out = rig.call(req(json!({}))).unwrap();
    assert_eq!(out["landed"], "started");
    assert_eq!(out["session"], "proj-cc-2");
    assert_eq!(
        out["sid"], PRESET,
        "新起的也回 sid：这台先定好（那一家认 --session-id）"
    );
    assert_eq!(out["agent"], "claude");
    assert_eq!(out["cwd"], "/srv/proj");
    assert_eq!(
        out["account"]["name"], "work",
        "跟随、没有上次的号 ⇒ 这台的默认号"
    );
    assert_eq!(*rig.mints.borrow(), vec!["cwd /srv/proj".to_string()]);
    let argv = rig.ccm.borrow()[0].clone();
    assert!(
        argv.contains(&"--ccm-tmux=proj-cc-2".to_string()),
        "{argv:?}"
    );
    assert!(argv.contains(&"--detach".to_string()), "{argv:?}");
    assert!(
        argv.windows(2).any(|w| w == ["--cwd", "/srv/proj"]),
        "{argv:?}"
    );
    assert!(
        !argv.iter().any(|a| a == "--resume"),
        "新起的不 resume：{argv:?}"
    );
    assert!(rig.forks.borrow().is_empty());
}

#[test]
fn every_slot_that_fails_names_itself_and_nothing_is_started_or_written() {
    let cases: Vec<(Value, Option<Vec<TermEntry>>, &str, Value)> = vec![
        (
            json!({ "agent": "" }),
            Some(vec![]),
            "unknown_agent",
            json!("agent"),
        ),
        (
            json!({ "agent": "nope" }),
            Some(vec![]),
            "unknown_agent",
            json!("agent"),
        ),
        (
            json!({ "command": "claude; rm -rf /" }),
            Some(vec![]),
            "bad_command",
            json!("command"),
        ),
        (
            json!({ "cwd": "/gone" }),
            Some(vec![]),
            "no_dir",
            json!("cwd"),
        ),
        (
            json!({ "cwd": "~/gone" }),
            Some(vec![]),
            "no_dir",
            json!("cwd"),
        ),
        (
            json!({ "account": {"kind": "named", "name": "gone"} }),
            Some(vec![]),
            "account_unavailable",
            json!("account"),
        ),
        (json!({}), None, "place_unavailable", json!("place")),
        (
            json!({ "tmuxName": "a:b" }),
            Some(vec![]),
            "bad_tmux_name",
            json!("tmuxName"),
        ),
        (
            json!({ "tmuxName": "mine" }),
            Some(vec![row("mine", None, false)]),
            "tmux_taken",
            json!("tmuxName"),
        ),
    ];
    for (extra, rows, code, field) in cases {
        let mut extra = extra;
        extra["fork"] = if extra.get("tmuxName").is_some() {
            Value::Null
        } else {
            json!({ "sid": SRC, "uuid": MSG })
        };
        if extra["fork"].is_null() {
            extra.as_object_mut().unwrap().remove("fork");
        }
        let rig = Rig::new(rows);
        let e = rig.call(req(extra.clone())).unwrap_err();
        assert_eq!(e.code.as_deref(), Some(code), "{extra}");
        assert_eq!(field_of(&e), field, "{extra}");
        assert!(rig.ccm.borrow().is_empty(), "{extra}：不许起");
        assert!(
            rig.forks.borrow().is_empty(),
            "{extra}：某一格不行就不写分支记录"
        );
    }
}

#[test]
fn an_unavailable_account_carries_the_alternative_and_is_never_swapped_silently() {
    let mut rig = Rig::new(Some(vec![]));
    rig.last = Some("gone");
    let e = rig
        .call(req(json!({ "fork": { "sid": SRC, "uuid": MSG } })))
        .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("account_unavailable"));
    let d = e.data.unwrap();
    assert_eq!(d["field"], "account");
    assert_eq!(d["unavailable"]["requested"], "gone");
    assert_eq!(d["unavailable"]["pinned"], true, "跟随的是源会话上次那个号");
    assert_eq!(d["unavailable"]["alternative"], "work");
    assert!(rig.ccm.borrow().is_empty());
}

#[test]
fn a_fork_writes_its_record_only_after_every_slot_passed_and_resumes_the_new_session() {
    let rig = Rig::new(Some(vec![row("orders-cc", Some(SRC), true)]));
    let out = rig
        .call(req(json!({ "fork": { "sid": SRC, "uuid": MSG } })))
        .unwrap();
    assert_eq!(
        *rig.forks.borrow(),
        vec![(SRC.to_string(), MSG.to_string())]
    );
    assert_eq!(out["sid"], NEW);
    assert_eq!(out["landed"], "started");
    assert_eq!(
        out["session"], "orders-fork-cc",
        "新名从源会话此刻的终端名铸，绝不复用它"
    );
    let argv = rig.ccm.borrow()[0].clone();
    assert!(argv.windows(2).any(|w| w == ["--resume", NEW]), "{argv:?}");
    assert!(
        !argv.iter().any(|a| a.starts_with("--ccm-sid")),
        "建会话不写身份：{argv:?}"
    );
}

#[test]
fn a_fork_does_not_take_a_tmux_name() {
    let rig = Rig::new(Some(vec![]));
    let e = rig
        .call(req(
            json!({ "tmuxName": "x", "fork": { "sid": SRC, "uuid": MSG } }),
        ))
        .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    assert!(rig.forks.borrow().is_empty());
}

#[test]
fn a_taken_name_at_start_time_is_reported_on_the_name_slot() {
    let mut rig = Rig::new(Some(vec![]));
    rig.ccm_rc = 3;
    let e = rig.call(req(json!({}))).unwrap_err();
    assert_eq!(
        (e.code.as_deref(), field_of(&e)),
        (Some("tmux_taken"), json!("tmuxName"))
    );
    rig.ccm_rc = 1;
    let e = rig.call(req(json!({}))).unwrap_err();
    // 那一句只说原因（C-W18：句子里不接原话、不带退出码）；退出码与 ccm 的 stderr 进复制详情（`raw`）。
    assert_eq!(
        (e.code.as_deref(), field_of(&e), e.said.as_str()),
        (
            Some("start_failed"),
            Value::Null,
            copy_core::copy_text("beSessionNew.start.failed", &[]).as_str()
        )
    );
    let raw = e.raw.as_deref().unwrap_or_default();
    assert!(raw.contains("boom") && raw.contains('1'), "{raw}");
}

#[test]
fn a_window_launch_hands_back_the_line_and_starts_nothing() {
    let rig = Rig::new(None);
    let out = rig.call(req(json!({ "run": "direct" }))).unwrap();
    assert_eq!(out["landed"], "window");
    assert_eq!(out["session"], Value::Null);
    let cmd = out["line"].as_str().unwrap();
    assert!(cmd.contains(ENTRY) && cmd.contains("--cwd"), "{cmd}");
    assert!(!cmd.contains("--ccm-tmux"), "开窗那一形不进 tmux：{cmd}");
    assert!(rig.ccm.borrow().is_empty() && rig.mints.borrow().is_empty());
    let out = rig
        .call(req(
            json!({ "run": "direct", "local": true, "command": "claude --verbose", "cwd": "~/srv" }),
        ))
        .unwrap();
    assert_eq!(
        out["cwd"], "/h/srv",
        "报回来的是展开过的目录（界面按它认报到的会话）"
    );
    let cmd = out["line"].as_str().unwrap();
    assert!(
        cmd.contains("claude --verbose") && !cmd.contains("--ccm-tmux"),
        "{cmd}"
    );
}

#[test]
fn unknown_fields_are_refused() {
    let rig = Rig::new(Some(vec![]));
    assert_eq!(
        rig.call(req(json!({ "machine": "devbox" })))
            .unwrap_err()
            .code
            .as_deref(),
        Some("bad_args")
    );
}

#[test]
fn a_tilde_directory_is_read_under_this_machines_home() {
    let h = Some(std::path::Path::new("/h"));
    assert_eq!(expand_home("~/srv/x", h).as_deref(), Ok("/h/srv/x"));
    assert_eq!(expand_home("~", h).as_deref(), Ok("/h"));
    assert_eq!(expand_home("~bob/x", h).as_deref(), Ok("~bob/x"));
    assert_eq!(expand_home("/srv", h).as_deref(), Ok("/srv"));
    assert_eq!(expand_home("~/x", None).as_deref(), Ok("~/x"));
}

/// 家目录名不是 UTF-8：`~` 开头的工作目录写不成字 ⇒ 照实拒（带用户写的那一串），不按替换符拼出一个不存在的目录去起会话；
/// 不带 `~` 的照原样，跟家无关。
#[cfg(unix)]
#[test]
fn a_tilde_directory_under_a_home_that_is_not_utf8_is_refused_not_mangled() {
    use std::os::unix::ffi::OsStrExt;
    let h = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/h/caf\xe9"));
    let e = expand_home("~/srv", Some(h)).expect_err("非 UTF-8 的家被有损拼成了字");
    assert!(!e.contains('\u{FFFD}'), "{e}");
    assert!(
        copy_core::copy_matches_with("bePaths.expandTilde.notUtf8", &[("path", "~/srv")], &e),
        "不是「主目录名不是合法 UTF-8」那一句：{e}"
    );
    assert_eq!(expand_home("/srv", Some(h)).as_deref(), Ok("/srv"));
}

#[test]
fn the_directory_question_answers_presence_and_the_name_this_machine_would_mint() {
    let caps = BTreeSet::new();
    let none = || -> Result<Listed, crate::common::said::Said> { Ok(Listed::of(None, vec![])) };
    let some = || -> Result<Listed, crate::common::said::Said> {
        Ok(Listed::of(
            Some(vec![row("orders-cc", Some(SRC), true)]),
            vec![],
        ))
    };
    let mint = |b: NameBase| -> Result<String, crate::common::said::Said> {
        Ok(match b {
            NameBase::Cwd(c) => format!("cwd:{c}"),
            NameBase::ForkOf(s) => format!("fork:{s}"),
        })
    };
    let no = |_: &str, _: Option<&str>| -> Result<(bool, String), crate::common::said::Said> {
        unreachable!()
    };
    let library = || crate::accounts::manage::library::test_support::list(Vec::new());
    let accounts = la::Facts {
        agent: crate::agents::default_kind().into(),
        has_accounts: false,
        library: &library,
        last: &|_| None,
    };
    let run = |list: &dyn Fn() -> Result<Listed, crate::common::said::Said>, args: Value| {
        let deps = Deps {
            list,
            record: &no,
            end: &|_| unreachable!(),
            send_into: &|_, _, _| unreachable!(),
            run_ccm: &|_| unreachable!(),
            mint: &mint,
            caps: &caps,
            host: crate::control::sessions::launch::launch_render::Host {
                windows: false,
                is_dir: |p| p == "/h/srv",
                entry: || None,
            },
            accounts: &accounts,
            writers: &|_| vec![],
            pretrust: &|_, _| unreachable!("核目录不起会话"),
            open_shell: &|_, _, _| unreachable!("不开空 shell"),
            prefs: &crate::common::machine_prefs::Prefs::default(),
            started: &|_| None,
        };
        let req: OpenDirReq = serde_json::from_value(args).unwrap();
        dir_answer(&req, &deps, Some(std::path::Path::new("/h")))
            .map(|d| serde_json::to_value(d).unwrap())
    };
    assert_eq!(
        run(&some, json!({ "cwd": "~/srv" })).unwrap(),
        json!({ "said": null, "shown": "~/srv", "tmuxName": "cwd:/h/srv" })
    );
    // 显示形由这台按自己的家目录写（两端照抄，不自己缩）。
    assert_eq!(
        run(&some, json!({ "cwd": "/h/srv" })).unwrap()["shown"],
        "~/srv"
    );
    assert_eq!(
        run(&none, json!({ "cwd": "/x" })).unwrap(),
        json!({
            "said": copy_core::copy_text("bePath.dir.missing", &[("path", "/x")]),
            "shown": "/x",
            "tmuxName": null
        })
    );
    // 不在那一句带用户敲的原样（`~` 不展开）。
    assert_eq!(
        run(&none, json!({ "cwd": " ~/gone " })).unwrap()["said"],
        copy_core::copy_text("bePath.dir.missing", &[("path", "~/gone")])
    );
    assert_eq!(
        run(&some, json!({ "cwd": "/h/srv", "forkOf": SRC })).unwrap()["tmuxName"],
        "fork:orders-cc"
    );
    assert!(matches!(
        run(&some, json!({ "cwd": "/x", "forkOf": "not a sid" })),
        Err(OpenDirErr::BadArgs(_))
    ));
    assert!(serde_json::from_value::<OpenDirReq>(json!({ "cwd": "/x", "extra": 1 })).is_err());
}

/// 起之前预标信任：三种起法（tmux · 本机开窗 · 远端开窗）都在起 / 交回那一行之前把工作目录标进要用的那个号；
/// 某一格不行（什么都不起）⇒ 不标；账号 0 ⇒ 不标（那一份是用户主配置）。
#[test]
fn a_new_session_marks_its_cwd_trusted_in_its_account_before_it_starts() {
    let named = json!({ "account": { "kind": "named", "name": "work" } });
    let rig = Rig::new(Some(vec![]));
    rig.call(req(named.clone())).unwrap();
    assert_eq!(
        *rig.marks.borrow(),
        vec!["/h/.cc/work /srv/proj @0".to_string()]
    );
    assert_eq!(rig.ccm.borrow().len(), 1);

    for local in [true, false] {
        let rig = Rig::new(Some(vec![]));
        let mut a = req(named.clone());
        a["run"] = json!("direct");
        a["local"] = json!(local);
        rig.call(a).unwrap();
        assert_eq!(
            *rig.marks.borrow(),
            vec!["/h/.cc/work /srv/proj @0".to_string()],
            "开窗 local={local}"
        );
    }

    let rig = Rig::new(Some(vec![]));
    rig.call(req(json!({ "account": { "kind": "base" } })))
        .unwrap();
    assert!(rig.marks.borrow().is_empty(), "账号 0 不标");

    let rig = Rig::new(Some(vec![]));
    assert!(rig
        .call(req(
            json!({ "account": { "kind": "named", "name": "work" }, "cwd": "/gone" })
        ))
        .is_err());
    assert!(rig.marks.borrow().is_empty(), "目录不在 ⇒ 什么都不起、不标");
}

/// 带票那一层接在入口上：同一张票再问 ⇒ 回第一次那一份、不再起（界面期限到之后再核一次就是这一问）；
/// 票不合格 ⇒ `bad_args`、什么都不起；不同的票照常各起各的。
#[test]
fn asking_again_with_the_same_ticket_starts_nothing_more() {
    let rig = Rig::new(Some(vec![]));
    let t = format!("rig-{}", std::process::id());
    let first = rig.call(req(json!({ "ticket": t }))).unwrap();
    let again = rig.call(req(json!({ "ticket": t }))).unwrap();
    assert_eq!(first, again);
    assert_eq!(rig.ccm.borrow().len(), 1, "同一张票只起一次");
    let bad = rig.call(req(json!({ "ticket": "a b" }))).unwrap_err();
    assert_eq!(bad.code.as_deref(), Some("bad_args"));
    assert_eq!(rig.ccm.borrow().len(), 1);
    rig.call(req(json!({ "ticket": format!("{t}-other") })))
        .unwrap();
    assert_eq!(rig.ccm.borrow().len(), 2, "另一张票照常起");
}

/// ★ 不进池子起（`noRotation: true`）：起之前这台先定好 sid（那一家起新会话时认的 `--session-id`）、把那个会话记成「不轮换」，再起；
/// 回包带这个 sid（报到按 sid 认），tmux 那一形身份标记也是它。界面不再补写。
#[test]
fn not_rotating_at_launch_is_written_under_a_preset_sid_before_starting() {
    let rig = Rig::new(Some(vec![]));
    let got = rig.call(req(json!({"noRotation": true}))).expect("ok");
    assert_eq!(got["sid"], PRESET, "{got}");
    assert_eq!(
        *rig.rot.borrow(),
        vec![format!("{PRESET} claude @0")],
        "起之前写好"
    );
    let argv = rig.ccm.borrow()[0].clone();
    let sep = argv.iter().position(|a| a == "--").expect("--");
    assert!(
        argv[..sep]
            .windows(2)
            .any(|w| w[0] == "--session-id" && w[1] == PRESET),
        "交给那一家的那一串里带 --session-id：{argv:?}"
    );
    assert!(
        !argv[sep..].iter().any(|a| a.contains(PRESET)),
        "ccm 自己那一半不带身份标（`@ccm_sid` 由后端认过会话文件才打）：{argv:?}"
    );
}

/// 不给 · `false` ⇒ 不写（新会话本来就进池子、照这台载入的那一份判），sid 照样先定好、回包带它；开窗那一形同样带 --session-id。
#[test]
fn rotating_at_launch_writes_nothing_and_a_window_launch_carries_the_sid_too() {
    for args in [json!({}), json!({"noRotation": false})] {
        let rig = Rig::new(Some(vec![]));
        let got = rig.call(req(args)).expect("ok");
        assert_eq!(got["sid"], PRESET);
        assert!(rig.rot.borrow().is_empty());
        assert!(rig.ccm.borrow()[0]
            .windows(2)
            .any(|w| w[0] == "--session-id" && w[1] == PRESET));
    }
    let rig = Rig::new(Some(vec![]));
    let got = rig
        .call(req(json!({"run": "direct", "noRotation": true})))
        .expect("ok");
    assert_eq!(got["sid"], PRESET);
    assert!(
        got["line"]
            .as_str()
            .expect("cmd")
            .contains(&format!("--session-id {PRESET}")),
        "{got}"
    );
}

/// 起之前记不成 ⇒ 那一句的码，什么都不起；起不成（ccm 非 0）⇒ 撤掉起之前写的那一条；形状不对 ⇒ `bad_args`。
#[test]
fn not_rotating_at_launch_that_fails_leaves_nothing_behind() {
    let mut rig = Rig::new(Some(vec![]));
    rig.preset_fails = true;
    let e = rig
        .call(req(json!({"noRotation": true})))
        .expect_err("记不成");
    assert_eq!(e.code.as_deref(), Some("io_failed"));
    assert!(rig.ccm.borrow().is_empty(), "记不成就不起");
    let mut rig = Rig::new(Some(vec![]));
    rig.ccm_rc = 1;
    let e = rig
        .call(req(json!({"noRotation": true})))
        .expect_err("起不成");
    assert_eq!(e.code.as_deref(), Some("start_failed"));
    assert_eq!(
        rig.rot.borrow().last().map(String::as_str),
        Some(format!("forget {PRESET}").as_str())
    );
    let rig = Rig::new(Some(vec![]));
    assert_eq!(
        rig.call(req(json!({"noRotation": 3})))
            .expect_err("形状")
            .code
            .as_deref(),
        Some("bad_args")
    );
}

/// 第一句随起会话一起交（B4）：两家都认起的时候带第一句（`claude [prompt]` · `codex [PROMPT]`）⇒ 作为启动参数交过去
/// （交给那一家的那一半、`--` 之后，开头是 `-` 也不会被当成旗标，可以跨行）；回包的结局是交到了。
/// Codex 不认先定 sid 也照样收（它的记录要第一句进去才建，等报到再送字会一直等下去）。不交 ⇒ 回包这一格 `null`。
#[test]
fn the_first_prompt_goes_in_as_a_launch_argument_for_both_families() {
    for agent in ["claude", "codex"] {
        let rig = Rig::new(Some(vec![]));
        let got = rig
            .call(req(
                json!({"agent": agent, "account": {"kind": "base"}, "prompt": "-看一下\n这个目录"}),
            ))
            .unwrap_or_else(|e| panic!("{agent}: {e:?}"));
        let argv = rig.ccm.borrow()[0].clone();
        let last = argv.iter().rposition(|a| a == "--").expect("--");
        let agent_side = &argv[..last];
        assert!(
            agent_side
                .windows(2)
                .any(|w| w == ["--", "-看一下\n这个目录"]),
            "{agent}：第一句在交给那一家的那一半、`--` 之后：{argv:?}"
        );
        assert_eq!(got["prompt"]["result"], "delivered", "{agent}: {got}");
    }
    let rig = Rig::new(Some(vec![]));
    let got = rig.call(req(json!({}))).expect("ok");
    assert_eq!(got["prompt"], Value::Null);
    assert!(!rig.ccm.borrow()[0].iter().any(|a| a == "你好"));
}

/// 那一家声明起的时候不收第一句（`first_prompt_arg: false`）⇒ 带第一句的起会话不收（`bad_args`）；两家今天都收。
#[test]
fn a_family_that_cannot_take_the_first_prompt_at_launch_refuses_it() {
    let no = crate::agents::LaunchFace {
        first_prompt_arg: false,
        ..crate::agents::claudecode::LAUNCH
    };
    assert!(first_prompt_refused(&no).is_some());
    for agent in ["claude", "codex"] {
        let (_, face) = crate::agents::pick_kind(Some(agent)).expect("注册表里有");
        assert_eq!(first_prompt_refused(&face), None, "{agent}");
    }
}

/// 第一句只跟 tmux 那一形（开窗那一形终端在界面那一侧，核心送不进去）；空的 ⇒ 不收。不收的什么都不起。
#[test]
fn a_first_prompt_that_cannot_be_delivered_is_refused_before_anything_starts() {
    for extra in [
        json!({"prompt": "你好", "run": "direct"}),
        json!({"prompt": "  "}),
        json!({"prompt": 3}),
    ] {
        let rig = Rig::new(Some(vec![]));
        let e = rig.call(req(extra.clone())).expect_err("不收");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{extra}");
        assert!(rig.ccm.borrow().is_empty(), "{extra}");
    }
}

/// 起会话带模型与权限档（B5）：模型压过偏好表、交给那一家（`--model`）；权限档照那一家声明的旗标与可选的档交（Claude：`--permission-mode`）。
/// 缺 ＝ 跟随。那一家不认的档 · 不给的档（`bypassPermissions`）· 那一家没有权限档 ⇒ `bad_args`，什么都不起。
/// ★ 起会话框永远不钉（钉不钉跟框里的「轮换」开关走）：开着轮换、框里点了号新起 · 不带号（跟随默认号，手机那一形）新起，
/// 交给 ccm 的那一串照 ccm 自己算出来都不钉 —— 那一行里号照写（`--account work`），起在那个号上。
#[test]
fn a_session_started_from_the_box_is_never_pinned() {
    for extra in [
        json!({"account": {"kind": "named", "name": "work"}}),
        json!({}),
    ] {
        let rig = Rig::new(Some(vec![]));
        rig.call(req(extra.clone())).expect("ok");
        let argv = rig.ccm.borrow()[0].clone();
        assert!(
            argv.windows(2)
                .any(|w| w[0] == "--account" && w[1] == "work"),
            "{extra}: {argv:?}"
        );
        assert_eq!(pinned_by(&argv), None, "{extra}：框里起的被钉了：{argv:?}");
    }
}

#[test]
fn a_launch_carries_the_model_and_the_permission_mode_it_was_asked_for() {
    let rig = Rig::new(Some(vec![]));
    rig.call(req(json!({"model": "opus", "permissionMode": "plan"})))
        .expect("ok");
    let argv = rig.ccm.borrow()[0].clone();
    let sep = argv.iter().position(|a| a == "--").expect("--");
    let agent_side = &argv[..sep];
    assert!(
        agent_side.windows(2).any(|w| w == ["--model", "opus"]),
        "{argv:?}"
    );
    assert!(
        agent_side
            .windows(2)
            .any(|w| w == ["--permission-mode", "plan"]),
        "{argv:?}"
    );
    let rig = Rig::new(Some(vec![]));
    rig.call(req(json!({}))).expect("ok");
    assert!(
        !rig.ccm.borrow()[0].iter().any(|a| a == "--permission-mode"),
        "缺 ＝ 跟随，不吐"
    );
    let rig = Rig::new(Some(vec![]));
    let got = rig
        .call(req(
            json!({"run": "direct", "permissionMode": "acceptEdits"}),
        ))
        .expect("ok");
    assert!(
        got["line"]
            .as_str()
            .unwrap()
            .contains("--permission-mode acceptEdits"),
        "开窗那一形同样带：{got}"
    );
    for extra in [
        json!({"permissionMode": "bypassPermissions"}),
        json!({"permissionMode": "nope"}),
        json!({"agent": "codex", "permissionMode": "plan"}),
        json!({"model": "bad model;"}),
    ] {
        let rig = Rig::new(Some(vec![]));
        let e = rig.call(req(extra.clone())).expect_err("不收");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{extra}");
        assert!(rig.ccm.borrow().is_empty(), "{extra}");
    }
}

/// 推理档只跟模型：没选模型带了推理档 · 推理档不是一个档名 ⇒ `bad_args`，什么都不起。
#[test]
fn an_effort_goes_only_with_a_model_and_must_be_a_name() {
    for extra in [
        json!({"effort": "high"}),
        json!({"model": "opus", "effort": "hi gh;"}),
        json!({"model": "opus", "effort": ""}),
    ] {
        let rig = Rig::new(Some(vec![]));
        let e = rig.call(req(extra.clone())).expect_err("不收");
        assert_eq!(e.code.as_deref(), Some("bad_args"), "{extra}");
        assert!(rig.ccm.borrow().is_empty(), "{extra}");
    }
}

/// 挑了别名（一类）⇒ 那一行 ccm 以 `@别名` 打头（别名合下来的那几格在 ccm 那一侧合，这一趟给的盖过它）；
/// 名字不能当别名 ⇒ 不起。
#[test]
fn an_alias_leads_the_ccm_line_and_a_bad_alias_name_is_refused() {
    let rig = Rig::new(Some(vec![]));
    rig.call(req(json!({"alias": "dev"}))).unwrap();
    let argv = rig.ccm.borrow()[0].clone();
    assert_eq!(argv.get(1).map(String::as_str), Some("@dev"), "{argv:?}");
    let e = Rig::new(Some(vec![]))
        .call(req(json!({"alias": "a b"})))
        .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"), "{e:?}");
}
