//! 要求：手机自己给远端装 / 升级后端 —— 照桌面五步的 ①–④ 在一条连接上做完（计划 · 取字节 ＋ 自检 · 放 ＋ 读回 · 收拾残件）。
//!
//! 对面是合成 SFTP 服务端（`ssh_dial::sftp::rig`，判据看它的改动表与盘面，不信被测那一侧的自述）＋ 替身的一次性命令
//! （`uname` 照设定答；扫身份戳照台架盘上落点那一份的字节现扫，同远端那条 `grep` 的答法）。

use std::sync::{Arc, Mutex};

use cmd_wire::machines::dial::CaptureEnd;
use deploy_contract::DeployAction;
use ssh_dial::sftp::rig;
use ssh_dial::sftp::Session;
use ssh_dial::Captured;

use crate::{Facing, Fut, Place, Slot, Step};
use copy_core::said::Said;

/// 判据里的「此刻」（秒）。
const NOW: u64 = 10_000_000;

const LANDING: &str = relay_route_core::BACKEND_LANDING_REL;

/// 装上拨号核心那一套（写按部署那两处，同手机进程）。
fn host() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = ssh_dial::env::install(ssh_dial::env::Env {
            files: ssh_dial::sftp::WriteRules::Deploy { dir_mode: 0o700 },
            ..ssh_dial::env::Env::bare()
        });
    });
}

/// 一份带身份戳的「后端」字节（语料 ＋ 戳，戳恰一个）。
fn backend(id: &str) -> Vec<u8> {
    let mut b = rig::corpus(40_000);
    b.extend(
        format!(
            "{}{id}{}",
            deploy_contract::STAMP_OPEN,
            deploy_contract::STAMP_CLOSE
        )
        .bytes(),
    );
    b.extend(rig::corpus(3_000));
    b
}

struct Rig {
    fs: Arc<Mutex<rig::Fs>>,
    session: Session,
    uname: String,
    asked: Mutex<Vec<String>>,
    /// 替身 `--place-self` 回的那一行里 `skills` 那一格（原文 JSON；`None` ⇒ 不带这一格，同旧后端）。
    skills: Option<String>,
    /// 替身怎么答算暂存件摘要那一条（`None` ⇒ 不认这条命令，同那台没有这两个工具 · exec 没成）。
    digest: Option<Digest>,
}

/// 替身那台算摘要的答法。
#[derive(Clone, Copy)]
enum Digest {
    /// 照台架盘上那一份的字节算（同真 `sha256sum`）。
    Right,
    /// 答一份别的摘要。
    Wrong,
    /// 答的不是摘要。
    Garbled,
}

impl Rig {
    async fn linux(landing: Option<&[u8]>) -> Rig {
        host();
        let fs = rig::home(landing.is_some(), false);
        if let Some(b) = landing {
            fs.lock()
                .unwrap()
                .files
                .insert(LANDING.to_string(), rig::Entry { bytes: b.to_vec() });
        }
        let session = rig::session_on(fs.clone()).await;
        Rig {
            fs,
            session,
            uname: "Linux x86_64\n".into(),
            asked: Mutex::new(Vec::new()),
            skills: None,
            digest: None,
        }
    }

    /// 算摘要那一条的答：`command` 恰是 [`crate::digest_cmd`] 对暂存区里某一份写的那一条 ⇒ 照 `digest` 答。
    fn digest_answer(&self, command: &str) -> Option<Captured> {
        let how = self.digest?;
        let g = self.fs.lock().unwrap();
        let rel = g
            .files
            .keys()
            .find(|rel| crate::digest_cmd(rel).as_deref() == Some(command))?
            .clone();
        let stdout = match how {
            Digest::Right => {
                use sha2::Digest as _;
                let hex: String = sha2::Sha256::digest(g.bytes(&rel).unwrap())
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("{hex}  -\n")
            }
            Digest::Wrong => format!("{}  -\n", "0".repeat(64)),
            Digest::Garbled => "sha256sum: 读不了\n".into(),
        };
        Some(Captured {
            stdout,
            stderr: String::new(),
            ended: CaptureEnd::Exited { code: 0 },
        })
    }

    fn landing(&self) -> Option<Vec<u8>> {
        self.fs.lock().unwrap().bytes(LANDING)
    }
}

impl Facing for Rig {
    fn exec(&self, command: String) -> Fut<'_, Result<Captured, String>> {
        self.asked.lock().unwrap().push(command.clone());
        let out = if let Some(c) = self.digest_answer(&command) {
            c
        } else if command == crate::UNAME_CMD && self.uname.is_empty() {
            // 替身那一形「问那台是哪种机器那一下链路没成」（exec 回错）。
            return Box::pin(async move { Err("链路断了".to_string()) });
        } else if command == crate::UNAME_CMD {
            Captured {
                stdout: self.uname.clone(),
                stderr: String::new(),
                ended: CaptureEnd::Exited { code: 0 },
            }
        } else if command
            == crate::stamp_scan_cmd(relay_route_core::BACKEND_LANDING_SHELL, crate::MARKS)
        {
            match self
                .landing()
                .map(|b| deploy_contract::identity_of_bytes(&b, crate::MARKS))
            {
                Some(deploy_contract::RemoteIdentity::Stamp(id)) => Captured {
                    stdout: format!(
                        "{}{id}{}\n",
                        deploy_contract::STAMP_OPEN,
                        deploy_contract::STAMP_CLOSE
                    ),
                    stderr: String::new(),
                    ended: CaptureEnd::Exited { code: 0 },
                },
                _ => Captured {
                    stdout: String::new(),
                    stderr: String::new(),
                    ended: CaptureEnd::Exited { code: 1 },
                },
            }
        } else if let Some(name) = command
            .strip_prefix(&relay_route_core::home_shell(&format!(
                "{}/",
                ssh_dial::sftp::STAGING_ROOT
            )))
            .and_then(|c| c.strip_suffix(" -- --place-self"))
        {
            // 替身那一份 `--place-self`：暂存件 `rename(2)` 盖掉落点（不经 SFTP ⇒ 不进改动表，同那台上那个进程自己改名）。
            let mut g = self.fs.lock().unwrap();
            let staged = format!("{}/{name}", ssh_dial::sftp::STAGING_ROOT);
            match g.files.remove(&staged) {
                Some(e) => {
                    g.dirs.insert(crate::landing_dir().to_string());
                    g.files.insert(LANDING.to_string(), e);
                    Captured {
                        stdout: match &self.skills {
                            Some(s) => {
                                format!("{{\"placed\":true,\"build_id\":\"x\",\"skills\":{s}}}\n")
                            }
                            None => "{\"placed\":true,\"build_id\":\"x\"}\n".into(),
                        },
                        stderr: String::new(),
                        ended: CaptureEnd::Exited { code: 0 },
                    }
                }
                None => Captured {
                    stdout: String::new(),
                    stderr: "{\"code\":\"place_failed\",\"message\":\"不在\"}\n".into(),
                    ended: CaptureEnd::Exited { code: 2 },
                },
            }
        } else if let Some(name) = command
            .strip_prefix(&relay_route_core::home_shell(&format!(
                "{}/",
                ssh_dial::sftp::STAGING_ROOT
            )))
            .and_then(|c| c.strip_suffix(" -- --unplace-self"))
        {
            // 替身那一份 `--unplace-self`：删落点那一份、再删自己（不经 SFTP ⇒ 不进改动表，同那台上那个进程自己删）。
            let mut g = self.fs.lock().unwrap();
            let staged = format!("{}/{name}", ssh_dial::sftp::STAGING_ROOT);
            match g.files.remove(&staged) {
                Some(_) => {
                    let removed = g.files.remove(LANDING).is_some();
                    Captured {
                        stdout: format!("{{\"removed\":{removed}}}\n"),
                        stderr: String::new(),
                        ended: CaptureEnd::Exited { code: 0 },
                    }
                }
                None => Captured {
                    stdout: String::new(),
                    stderr: "{\"code\":\"place_failed\",\"message\":\"不在\"}\n".into(),
                    ended: CaptureEnd::Exited { code: 2 },
                },
            }
        } else {
            return Box::pin(async move { Err(format!("替身没登记这条命令：{command}")) });
        };
        Box::pin(async move { Ok(out) })
    }

    fn stat<'a>(
        &'a self,
        rel: &'a str,
    ) -> Fut<'a, Result<(Option<Option<u64>>, Option<bool>), String>> {
        Box::pin(async move {
            let size = ssh_dial::sftp::metadata_size(&self.session, rel).await;
            let exists = match size {
                Some(_) => None,
                None => ssh_dial::sftp::exists(&self.session, rel).await,
            };
            Ok((size, exists))
        })
    }

    fn list<'a>(&'a self, rel: &'a str) -> Fut<'a, Option<Vec<(String, Option<u64>)>>> {
        Box::pin(async move { ssh_dial::sftp::list_dir(&self.session, rel).await })
    }
}

impl Place for Rig {
    fn sftp(&self) -> Fut<'_, Result<&Session, Said>> {
        Box::pin(async move { Ok(&self.session) })
    }
}

/// 把字节写成一格文件（同手机 App 从包里解出来的那一份）。
fn slot(dir: &std::path::Path, id: &str, bytes: &[u8]) -> Slot {
    let path = dir.join(format!("backend-{id}"));
    std::fs::write(&path, bytes).unwrap();
    Slot {
        key: deploy_contract::key_of("Linux", "x86_64").unwrap(),
        id: id.to_string(),
        path,
    }
}

/// 宿主读一格的样子：读不了 ⇒ 原因词那一句、下层原话进 `raw`。
fn read(p: &std::path::Path) -> Result<Vec<u8>, Said> {
    std::fs::read(p).map_err(|e| Said::with_raw(copy_core::io_reason(e.kind()), e))
}

async fn run(r: &Rig, slots: &[Slot]) -> (Result<crate::Plan, Said>, Vec<Step>) {
    run_with(r, slots, &read).await
}

async fn run_with(
    r: &Rig,
    slots: &[Slot],
    load: &crate::Load,
) -> (Result<crate::Plan, Said>, Vec<Step>) {
    let steps = Mutex::new(Vec::new());
    let got = crate::install(r, slots, load, "box", NOW, &|s| {
        steps.lock().unwrap().push(s)
    })
    .await;
    (got, steps.into_inner().unwrap())
}

/// 那台没有后端 ⇒ 装上（落点上逐字节是那一格、目录收成只给本人）；进度先「问」后「装」（不是「更新」）。
#[tokio::test]
async fn a_machine_without_a_backend_gets_this_one() {
    let d = test_home::scratch("absent");
    let bytes = backend("p9b-mine");
    let r = Rig::linux(None).await;
    let (got, steps) = run(&r, &[slot(&d, "p9b-mine", &bytes)]).await;
    let plan = got.expect("该装上");
    assert!(
        matches!(plan.action, DeployAction::Deploy(_)),
        "{:?}",
        plan.action
    );
    assert_eq!(r.landing(), Some(bytes));
    assert_eq!(steps, vec![Step::Plan, Step::Place { updating: false }]);
    assert_eq!(
        r.fs.lock()
            .unwrap()
            .dir_modes
            .get(ssh_dial::sftp::STAGING_ROOT),
        Some(&0o700)
    );
}

/// 要求：换装中途落点不缺。SFTP 只写暂存区（改动表里一条落点都没有），落点那一下只有那台上新传上去的那一份自己 `rename(2)`；
/// 台架的改名不覆盖 ⇒ 谁要是经 SFTP 先挪走旧的再放新的，改动表里就会有落点。
#[tokio::test]
async fn the_landing_is_never_touched_over_sftp() {
    let d = test_home::scratch("landing");
    let mine = backend("p9b-mine");
    let r = Rig::linux(Some(&backend("p9a-old"))).await;
    let (got, _) = run(&r, &[slot(&d, "p9b-mine", &mine)]).await;
    assert!(matches!(got.unwrap().action, DeployAction::Deploy(_)));
    assert_eq!(r.landing(), Some(mine));
    let g = r.fs.lock().unwrap();
    let outside: Vec<&(String, String)> = g
        .mutated
        .iter()
        .filter(|(_, p)| {
            p != ssh_dial::sftp::STAGING_ROOT
                && !p.starts_with(&format!("{}/", ssh_dial::sftp::STAGING_ROOT))
        })
        .collect();
    assert!(outside.is_empty(), "SFTP 写到了暂存区外：{outside:?}");
    assert!(
        !g.files
            .keys()
            .any(|k| k.starts_with(ssh_dial::sftp::STAGING_ROOT)),
        "暂存区里还留着：{:?}",
        g.files.keys().collect::<Vec<_>>()
    );
}

/// 那台是旧版 ⇒ 换成这一版（进度说「更新」）；同版 ⇒ 一个字节不写；那台更新 ⇒ 不动它、回它自报的身份。
#[tokio::test]
async fn an_older_backend_is_upgraded_and_nothing_else_is_touched() {
    let d = test_home::scratch("older");
    let mine = backend("p9b-mine");
    let r = Rig::linux(Some(&backend("p9a-old"))).await;
    let (got, steps) = run(&r, &[slot(&d, "p9b-mine", &mine)]).await;
    assert!(matches!(got.unwrap().action, DeployAction::Deploy(_)));
    assert_eq!(r.landing(), Some(mine.clone()));
    assert_eq!(steps, vec![Step::Plan, Step::Place { updating: true }]);

    let before = r.fs.lock().unwrap().mutated.len();
    let (got, steps) = run(&r, &[slot(&d, "p9b-mine", &mine)]).await;
    assert_eq!(got.unwrap().action, DeployAction::Skip);
    assert_eq!(steps, vec![Step::Plan]);
    assert_eq!(r.fs.lock().unwrap().mutated.len(), before, "同版还写了东西");

    let newer = Rig::linux(Some(&backend("p9c-new"))).await;
    let (got, _) = run(&newer, &[slot(&d, "p9b-mine", &mine)]).await;
    assert!(
        matches!(&got.unwrap().action, DeployAction::Keep { theirs, .. } if theirs == "p9c-new")
    );
    assert!(
        newer.fs.lock().unwrap().mutated.is_empty(),
        "那台更新还写了东西"
    );
}

/// 自检：那一格的字节自报的身份与计划要的不同（解错了文件 · 包里那份被换过）⇒ 不推，一个字节不写。
#[tokio::test]
async fn bytes_that_do_not_say_the_planned_identity_are_not_pushed() {
    let d = test_home::scratch("selfcheck");
    let r = Rig::linux(None).await;
    let (got, _) = run(&r, &[slot(&d, "p9b-mine", &backend("p9a-other"))]).await;
    let e = got.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("not_carried"), "{e:?}");
    assert!(
        r.fs.lock().unwrap().mutated.is_empty(),
        "{:?}",
        r.fs.lock().unwrap().mutated
    );
    // 文件不在（App 没解出来）⇒ 同一码、原话进详情。
    let mut gone = slot(&d, "p9b-mine", &backend("p9b-mine"));
    gone.path = d.join("missing");
    let (got, _) = run(&r, &[gone]).await;
    let e = got.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("not_carried"));
    assert!(e.raw.is_some_and(|r| r.contains("missing")));
}

/// 宿主读那一格超上限 ⇒ 不推、一个字节不写；屏上那一句的原因就是宿主读回的那一句（「超出上限」，不是「原因不明」）。
#[tokio::test]
async fn a_slot_over_the_read_cap_says_over_the_cap_not_unknown() {
    let d = test_home::scratch("overcap");
    let r = Rig::linux(Some(&backend("p9a-old"))).await;
    let over = copy_core::copy_text("beFs.readRegularCapped.tooBig", &[("cap", "64")]);
    let said = over.clone();
    let load =
        move |_: &std::path::Path| -> Result<Vec<u8>, Said> { Err(Said::from(said.clone())) };
    let (got, _) = run_with(&r, &[slot(&d, "p9b-mine", &backend("p9b-mine"))], &load).await;
    let e = got.unwrap_err();
    assert_eq!(e.code.as_deref(), Some("not_carried"), "{e:?}");
    assert!(
        copy_core::copy_matches("deploy.bytes.unreadable", &e.said) && e.said.contains(&over),
        "{e:?}"
    );
    assert!(
        !e.said
            .contains(&copy_core::copy_text("reason.io.unknown", &[])),
        "{e:?}"
    );
    assert!(e.raw.is_some_and(|r| r.contains("backend-p9b-mine")));
    assert!(r.fs.lock().unwrap().mutated.is_empty());
}

/// 问那台是哪种机器那一下就没接上 ⇒ 失败的码是「够不着」，与拨号那一侧同一份常量（`cmd_wire::failed::UNREACHABLE`）；一个字节不写。
#[tokio::test]
async fn a_machine_out_of_reach_fails_with_the_one_unreachable_code() {
    let d = test_home::scratch("unreach");
    let mut r = Rig::linux(None).await;
    r.uname = String::new();
    let (got, _) = run(&r, &[slot(&d, "p9b-mine", &backend("p9b-mine"))]).await;
    let e = got.unwrap_err();
    assert_eq!(
        e.code.as_deref(),
        Some(cmd_wire::failed::UNREACHABLE),
        "{e:?}"
    );
    assert!(r.fs.lock().unwrap().mutated.is_empty());
    // 码引那一份常量，部署包里不另写同值的字面量（值一样也不行：字面量是第二个家）。
    for src in [
        include_str!("../../../src/backend/deploy/lib.rs"),
        include_str!("../../../src/backend/deploy/install.rs"),
    ] {
        assert!(
            !src.contains("\"unreachable\""),
            "部署包里又写了一份「够不着」的码"
        );
    }
}

/// 读回不对 ⇒ 失败、传坏的那一份当场删掉（下次判成「没装」再来）。
#[tokio::test]
async fn a_bad_readback_fails_the_install_and_leaves_nothing_at_the_landing() {
    let d = test_home::scratch("readback");
    let r = Rig::linux(None).await;
    r.fs.lock().unwrap().corrupt_reads = true;
    let (got, _) = run(&r, &[slot(&d, "p9b-mine", &backend("p9b-mine"))]).await;
    let e = got.unwrap_err();
    assert!(
        copy_core::copy_matches("rsSftp.upload.badRemoved", &e.said),
        "{e:?}"
    );
    assert_eq!(r.landing(), None);
}

/// 放进暂存区之后先比那台算的摘要：对上 ⇒ 放好了、不读回（读回被弄坏也照样装上）；只问了一条算摘要的命令、恰是 `digest_cmd` 那一条。
#[tokio::test]
async fn a_matching_remote_digest_installs_without_reading_back() {
    let d = test_home::scratch("digest-ok");
    let bytes = backend("p9b-mine");
    let mut r = Rig::linux(None).await;
    r.digest = Some(Digest::Right);
    r.fs.lock().unwrap().corrupt_reads = true;
    let (got, _) = run(&r, &[slot(&d, "p9b-mine", &bytes)]).await;
    got.expect("摘要对上了却没装成（又读回了一遍）");
    assert_eq!(r.landing(), Some(bytes));
    let asked = r.asked.lock().unwrap();
    assert_eq!(
        asked.iter().filter(|c| c.starts_with("sha256sum ")).count(),
        1,
        "{asked:?}"
    );
}

/// 算摘要那条命令里路径那一段不加引号：只收 `[A-Za-z0-9._/-]`，带空格 · 分号 · 引号 · `$` 的不拼（不问，走读回）。
#[test]
fn the_digest_command_refuses_a_path_it_would_have_to_quote() {
    let ok = crate::digest_cmd(".cc-monitor/staging/cc-monitor-backend.1a-2b-3.new").unwrap();
    assert!(ok.starts_with("sha256sum < "), "{ok}");
    for bad in ["a b", "a;rm -rf x", "a'b", "a\"b", "$(x)", "a`b`", ""] {
        assert_eq!(crate::digest_cmd(bad), None, "{bad:?}");
    }
}

/// 摘要对不上 · 答的不是摘要 ⇒ 不当失败，整份读回判：读回也坏 ⇒ 装失败、传坏的那一份删掉；读回是对的 ⇒ 装上。
#[tokio::test]
async fn a_wrong_or_garbled_remote_digest_falls_back_to_the_readback() {
    for how in [Digest::Wrong, Digest::Garbled] {
        let d = test_home::scratch("digest-bad");
        let bytes = backend("p9b-mine");
        let mut r = Rig::linux(None).await;
        r.digest = Some(how);
        r.fs.lock().unwrap().corrupt_reads = true;
        let (got, _) = run(&r, &[slot(&d, "p9b-mine", &bytes)]).await;
        let e = got.unwrap_err();
        assert!(
            copy_core::copy_matches("rsSftp.upload.badRemoved", &e.said),
            "{e:?}"
        );
        assert_eq!(r.landing(), None);
        assert!(
            !r.fs
                .lock()
                .unwrap()
                .files
                .keys()
                .any(|k| k.starts_with(ssh_dial::sftp::STAGING_ROOT)),
            "传坏的那一份留着"
        );

        let mut ok = Rig::linux(None).await;
        ok.digest = Some(how);
        let (got, _) = run(&ok, &[slot(&d, "p9b-mine", &bytes)]).await;
        got.expect("读回是对的却没装成");
        assert_eq!(ok.landing(), Some(bytes));
    }
}

/// 要求：「中途断了下次照计划删残件」。第一趟写到一半断了、临时件也没删掉（连接没了）⇒ 留下一份残件，落点不动；
/// 下一趟（隔了一个多小时）计划认出它、装上这一版、把它删掉。
#[tokio::test]
async fn a_trip_cut_midway_leaves_a_leftover_that_the_next_trip_sweeps() {
    let d = test_home::scratch("cut");
    let mine = backend("p9b-mine");
    let r = Rig::linux(Some(&backend("p9a-old"))).await;
    {
        let mut g = r.fs.lock().unwrap();
        g.fail_write_after = Some(1);
        g.refuse_remove = true;
    }
    let (got, _) = run(&r, &[slot(&d, "p9b-mine", &mine)]).await;
    assert!(got.is_err());
    let left: Vec<String> = {
        let g = r.fs.lock().unwrap();
        g.files
            .keys()
            .filter(|k| k.ends_with(".tmp"))
            .cloned()
            .collect()
    };
    assert_eq!(left.len(), 1, "该留下恰一份临时件：{left:?}");
    assert_eq!(
        r.landing(),
        Some(backend("p9a-old")),
        "断在改名之前，落点上旧的那一份该原样不动"
    );
    {
        let mut g = r.fs.lock().unwrap();
        g.fail_write_after = None;
        g.refuse_remove = false;
        // 那份残件一个多小时没人动过（台架按秒报修改时间）。
        g.mtimes.insert(
            left[0].clone(),
            (NOW - crate::LEFTOVER_STALE_SECS - 10) as u32,
        );
    }
    let (got, _) = run(&r, &[slot(&d, "p9b-mine", &mine)]).await;
    let plan = got.expect("第二趟该装上");
    assert_eq!(plan.leftovers, left);
    assert_eq!(r.landing(), Some(mine));
    assert!(r.fs.lock().unwrap().bytes(&left[0]).is_none(), "残件没删");
}

/// 卸载也只经暂存区：传一份暂存件、由它删落点那一份（再删自己）。SFTP 的改动全在暂存区里；落点那一份不认身份（外来的 · 无戳的一样删：
/// 卸载就是明确授权）；本来就不在 ⇒ 说「本来就不在」。
#[tokio::test]
async fn uninstall_removes_the_landing_through_a_staged_copy() {
    let d = test_home::scratch("uninstall");
    let mine = backend("p9b-mine");
    let r = Rig::linux(Some(b"not ours, no stamp")).await;
    let load = read;
    let got = crate::uninstall(&r, &[slot(&d, "p9b-mine", &mine)], &load, "box")
        .await
        .expect("该删掉");
    assert!(got.removed);
    assert!(
        copy_core::copy_matches("rsSftp.uninstall.done", &got.said),
        "{}",
        got.said
    );
    assert_eq!(r.landing(), None);
    {
        let g = r.fs.lock().unwrap();
        let outside: Vec<&(String, String)> = g
            .mutated
            .iter()
            .filter(|(_, p)| {
                p != ssh_dial::sftp::STAGING_ROOT
                    && !p.starts_with(&format!("{}/", ssh_dial::sftp::STAGING_ROOT))
            })
            .collect();
        assert!(outside.is_empty(), "SFTP 写到了暂存区外：{outside:?}");
        assert!(
            !g.files
                .keys()
                .any(|k| k.starts_with(ssh_dial::sftp::STAGING_ROOT)),
            "暂存区里还留着：{:?}",
            g.files.keys().collect::<Vec<_>>()
        );
    }
    let again = crate::uninstall(&r, &[slot(&d, "p9b-mine", &mine)], &load, "box")
        .await
        .expect("不在也不算错");
    assert!(!again.removed);
    assert!(
        copy_core::copy_matches("rsSftp.uninstall.absent", &again.said),
        "{}",
        again.said
    );
}

/// 装完那一句只在这里算一次（桌面 `deploy-install` 应答与手机结局行同用）：那台不比这一版旧 ⇒ 计划那一句接出路；
/// 已是这一版 · 装上了 ⇒ 各自那一句、不接出路。
#[test]
fn the_done_line_carries_the_way_out_only_when_kept() {
    let plan = |action| crate::Plan {
        key: deploy_contract::key_of("Linux", "x86_64").unwrap(),
        expected: "p9b-mine".into(),
        action,
        leftovers: vec![],
        skills: None,
    };
    let kept = plan(DeployAction::Keep {
        theirs: "p9c".into(),
        why: "w".into(),
    });
    assert_eq!(
        kept.said(),
        copy_core::copy_text("rsSftp.deploy.keptNotOlder", &[("why", "w")])
    );
    let skip = plan(DeployAction::Skip).said();
    assert!(
        copy_core::copy_matches("rsSftp.deploy.upToDate", &skip),
        "{skip}"
    );
    let done = plan(DeployAction::Deploy("r".into())).said();
    assert!(
        copy_core::copy_matches("rsSftp.deploy.done", &done),
        "{done}"
    );
}

/// 那台换进落点时顺带装了整套 ccm skill：回的那一行带 `skills` 那一格 ⇒ 计划里照带（装上了 · 已是这一版 · 没装成三形）；
/// 不带（旧后端）⇒ 没有这一格。
#[tokio::test]
async fn the_skills_cell_of_the_place_line_lands_in_the_plan() {
    use deploy_contract::SkillsPlaced;
    for (cell, want) in [
        (
            Some(r#"{"state":"installed","written":["ccm/SKILL.md"]}"#),
            Some(SkillsPlaced::Installed {
                written: vec!["ccm/SKILL.md".into()],
            }),
        ),
        (Some(r#"{"state":"current"}"#), Some(SkillsPlaced::Current)),
        (
            Some(r#"{"state":"failed","why":"根是一条链接"}"#),
            Some(SkillsPlaced::Failed {
                why: "根是一条链接".into(),
            }),
        ),
        (None, None),
    ] {
        let d = test_home::scratch("skills-cell");
        let mut r = Rig::linux(None).await;
        r.skills = cell.map(str::to_string);
        let (got, _) = run(&r, &[slot(&d, "p9b-mine", &backend("p9b-mine"))]).await;
        assert_eq!(got.expect("该装上").skills, want, "{cell:?}");
    }
}

/// 部署结局那一句照实接上整套 ccm skill 的结局：装上了 · 已是这一版各照说，没装成说出原因；没有这一格 ⇒ 照旧那一句。
#[test]
fn the_done_line_says_how_the_skills_went() {
    use deploy_contract::SkillsPlaced;
    let plan = |skills| crate::Plan {
        key: deploy_contract::key_of("Linux", "x86_64").unwrap(),
        expected: "p9b-mine".into(),
        action: DeployAction::Deploy("r".into()),
        leftovers: vec![],
        skills,
    };
    let bare = plan(None).said();
    assert!(
        copy_core::copy_matches("rsSftp.deploy.done", &bare),
        "{bare}"
    );
    let sep = copy_core::copy_text("kit.text.sep", &[]);
    let installed = plan(Some(SkillsPlaced::Installed {
        written: vec!["ccm/SKILL.md".into()],
    }))
    .said();
    assert_eq!(
        installed,
        format!(
            "{bare}{sep}{}",
            copy_core::copy_text("rsSftp.deploy.skillsInstalled", &[])
        )
    );
    let current = plan(Some(SkillsPlaced::Current)).said();
    assert_eq!(
        current,
        format!(
            "{bare}{sep}{}",
            copy_core::copy_text("rsSftp.deploy.skillsCurrent", &[])
        )
    );
    let failed = plan(Some(SkillsPlaced::Failed {
        why: "根是一条链接".into(),
    }))
    .said();
    assert_eq!(
        failed,
        format!(
            "{bare}{sep}{}",
            copy_core::copy_text("rsSftp.deploy.skillsFailed", &[("why", "根是一条链接")])
        )
    );
}
