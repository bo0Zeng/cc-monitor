//! 开发调度的调度端：主机表 · 项目配置 · 队 · 挑机器 · 经连接交给编译节点。
//!
//! 命令行：`devsched [--local] [--config <目录>] [--] <命令…>`，在要编的那棵树里任一处起；
//! `devsched [--config <目录>] --env [台]` 按项目的环境声明逐台机器对账（缺的补装）并列出「声明 · 实际 · 能力」（`environ`）；
//! `devsched [--config <目录>] --segs <清单>` 照清单分段派（`segs`）。已在一趟作业里（环境有 `DEVSCHED_JOB`）⇒ 原地跑那条命令；`--segs` 则退 2（分段派的入口别套进作业里）。
//! 退出码：作业跑完 ⇒ 命令自己的；调度自己收尾 ⇒ 标准错误末尾一行「[devsched] <类>：…」，
//! 78 本机准备不成 · 124 超时 · 125 调用方没了 · 2 用法或配置不对。

pub mod config;
pub mod dispatch;
pub mod env;
pub mod environ;
pub mod gate;
pub mod local;
pub mod plan;
pub mod push;
pub mod queue;
pub mod rewrite;
pub mod segs;
pub mod status;
pub mod sync;
#[cfg(test)]
#[path = "../../../../tests/devsched/sched/testkit.rs"]
pub(crate) mod testkit;
pub mod wbudget;

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};

/// 命令行的一个参数：名字 · 后面跟什么 · 一句用途。参数表只有 [`FLAGS`] 这一张：解析、用法行、skill 里的命令清单都照它（判据核 skill）。
#[derive(Debug)]
pub struct Flag {
    pub name: &'static str,
    /// 后面跟的（`<…>` 必给 · `[…]` 可不给 · 空 ＝ 不跟）
    pub arg: &'static str,
    pub help: &'static str,
}

pub const FLAGS: &[Flag] = &[
    Flag {
        name: "--local",
        arg: "",
        help: "只在本机运行（命令会修改仓库里的文件时用它）；同 --req local",
    },
    Flag {
        name: "--req",
        arg: "<申请词>",
        help: "本次作业的申请：cpus=<核> mem=<G> disk=<G> need=<能力>,… fallback=<分钟> timeout=<时长> wait=<时长> local own long prio（可写多次；未写的按项目默认表；时长写秒数或带 s · m · h）",
    },
    Flag {
        name: "--config",
        arg: "<目录>",
        help: "配置目录（默认 ~/.config/devsched/）",
    },
    Flag {
        name: "--segs",
        arg: "<清单>",
        help: "按清单分段调度，各段输出带段名",
    },
    Flag {
        name: "--env",
        arg: "[机器]",
        help: "按项目的环境声明逐台机器对账（缺的补装）并列出",
    },
    Flag {
        name: "--status",
        arg: "",
        help: "查看队列里的每个作业与每台机器的状态，并指出阻塞的作业",
    },
    Flag {
        name: "--json",
        arg: "",
        help: "跟 --status 一起：印 JSON",
    },
    Flag {
        name: "--mine",
        arg: "",
        help: "跟 --status 一起：只列当前目录所在工作树提交的作业",
    },
    Flag {
        name: "--project",
        arg: "<项目>",
        help: "跟 --status 一起：只列该项目的作业",
    },
    Flag {
        name: "--cancel",
        arg: "<作业 ID>",
        help: "取消该作业（作业 ID 或它的 pid）",
    },
    Flag {
        name: "--drain",
        arg: "<机器>",
        help: "该机器不接新作业，运行中的作业照常跑完",
    },
    Flag {
        name: "--undrain",
        arg: "<机器>",
        help: "该机器恢复接新作业",
    },
    Flag {
        name: "--audit",
        arg: "<机器>",
        help: "只读列出该机器上 devsched 留下的东西（有残留退 1；该机器上根目录不存在或 ssh 失败退 78）",
    },
    Flag {
        name: "--boot",
        arg: "<机器>",
        help: "按主机表 boot= 安装或卸载该机器的开机清理（本账号 crontab 里带标记的那一行）",
    },
];

/// 一趟要做的事。
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// 跑一条命令（`argv`）
    Run,
    /// `--env [台]`（`None` ＝ 这个项目能派的每一台）
    Env(Option<String>),
    /// `--segs <清单>`
    Segs(PathBuf),
    /// `--status [--json] [--mine] [--project <项目>]`
    Status {
        json: bool,
        mine: bool,
        project: Option<String>,
    },
    /// `--cancel <号>`
    Cancel(String),
    /// `--drain <台>`（true）· `--undrain <台>`（false）
    Drain(String, bool),
    /// `--audit <台>`
    Audit(String),
    /// `--boot <台>`（照主机表 `boot=` 装或卸那台的开机清理）
    Boot(String),
}

/// 命令行解出来的。
#[derive(Debug, Clone, PartialEq)]
pub struct Cli {
    /// 调用方写的申请（`--req` 几回合起来，`--local` 就是 `local`）
    pub req: plan::Req,
    pub config: Option<PathBuf>,
    pub action: Action,
    pub argv: Vec<String>,
}

/// 用法行（照 [`FLAGS`] 现拼）。
pub fn usage() -> String {
    let f = |n: &str| {
        let f = FLAGS.iter().find(|f| f.name == n).expect("FLAGS 里有");
        if f.arg.is_empty() {
            f.name.to_string()
        } else {
            format!("{} {}", f.name, f.arg)
        }
    };
    format!(
        "devsched [{}] [{}] [{}] [--] <命令…> ｜ devsched [{c}] {} ｜ devsched [{c}] {} ｜ devsched [{c}] {} [{}] [{}] [{}] ｜ devsched [{c}] {} ｜ devsched [{c}] {} ｜ devsched [{c}] {}",
        f("--local"),
        f("--req"),
        f("--config"),
        f("--segs"),
        f("--env"),
        f("--status"),
        f("--json"),
        f("--mine"),
        f("--project"),
        f("--cancel"),
        f("--drain"),
        f("--undrain"),
        c = f("--config"),
    )
}

pub fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut req = plan::Req::default();
    let mut config = None;
    let mut json = false;
    let mut mine = false;
    let mut project: Option<String> = None;
    let mut action: Option<Action> = None;
    let set = |a: Action, action: &mut Option<Action>| -> Result<(), String> {
        if action.replace(a).is_some() {
            return Err(
                "--segs · --env · --status · --cancel · --drain · --undrain 一次只能用一个".into(),
            );
        }
        Ok(())
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            i += 1;
            break;
        }
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (a, None),
        };
        let Some(flag) = FLAGS.iter().find(|f| f.name == name) else {
            break;
        };
        let value = if flag.arg.starts_with('<') {
            match inline {
                Some(v) => Some(v),
                None => {
                    i += 1;
                    Some(
                        args.get(i)
                            .cloned()
                            .ok_or(format!("{} 后面要 {}", flag.name, flag.arg))?,
                    )
                }
            }
        } else if flag.arg.starts_with('[') {
            inline.or_else(|| {
                let n = args.get(i + 1).filter(|n| !n.starts_with('-')).cloned();
                if n.is_some() {
                    i += 1;
                }
                n
            })
        } else {
            None
        };
        match flag.name {
            "--local" => req.local = true,
            "--req" => req.add(
                &plan::Req::parse(value.as_deref().unwrap_or("").split_whitespace())
                    .map_err(|e| format!("--req：{e}"))?,
            ),
            "--config" => config = value.map(PathBuf::from),
            "--json" => json = true,
            "--mine" => mine = true,
            "--project" => project = value,
            "--segs" => set(
                Action::Segs(PathBuf::from(value.unwrap_or_default())),
                &mut action,
            )?,
            "--env" => set(Action::Env(value), &mut action)?,
            "--status" => set(
                Action::Status {
                    json: false,
                    mine: false,
                    project: None,
                },
                &mut action,
            )?,
            "--cancel" => set(Action::Cancel(value.unwrap_or_default()), &mut action)?,
            "--drain" => set(Action::Drain(value.unwrap_or_default(), true), &mut action)?,
            "--undrain" => set(Action::Drain(value.unwrap_or_default(), false), &mut action)?,
            "--audit" => set(Action::Audit(value.unwrap_or_default()), &mut action)?,
            "--boot" => set(Action::Boot(value.unwrap_or_default()), &mut action)?,
            other => unreachable!("FLAGS 里的 {other} 没有解法"),
        }
        i += 1;
    }
    let argv = args[i..].to_vec();
    let action = match action {
        Some(Action::Status { .. }) => Action::Status {
            json,
            mine,
            project: project.clone(),
        },
        Some(a) => a,
        None => Action::Run,
    };
    if !matches!(action, Action::Status { .. }) {
        for (on, name) in [
            (json, "--json"),
            (mine, "--mine"),
            (project.is_some(), "--project"),
        ] {
            if on {
                return Err(format!("{name} 只跟 --status 一起用"));
            }
        }
    }
    match (&action, argv.is_empty()) {
        (Action::Run, true) => Err(usage()),
        (Action::Run, false) => Ok(()),
        (Action::Segs(_), false) => Err("--segs 不带命令（命令写在清单里）".into()),
        (_, false) => Err("该用法不带命令".into()),
        (_, true) => Ok(()),
    }?;
    Ok(Cli {
        req,
        config,
        action,
        argv,
    })
}

/// 已在一趟作业里：环境里有非空的 `DEVSCHED_JOB`（节点起的作业与本机那一支起的都有）。
pub fn inside_job(vars: &plan::Vars) -> bool {
    vars.get(devsched_wire::JOB_VAR)
        .is_some_and(|v| !v.is_empty())
}

/// 已在一趟作业里的一条命令：原地照跑的那一条；不在作业里、或没有命令（对账）⇒ None。
pub fn in_job(cli: &Cli, vars: &plan::Vars) -> Option<std::process::Command> {
    let (prog, args) = cli.argv.split_first()?;
    if !inside_job(vars) {
        return None;
    }
    let mut c = std::process::Command::new(prog);
    c.args(args);
    Some(c)
}

/// `--segs <清单>`：读清单、每段起一个 devsched 子进程（见 `segs`）。
fn run_segs(cli: &Cli, list: &Path, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let text = match std::fs::read_to_string(list) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(err, "[devsched] 用法：无法读取清单 {}：{e}", list.display());
            return 2;
        }
    };
    let segs = match segs::parse(&text) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(err, "[devsched] 用法：清单 {}：{e}", list.display());
            return 2;
        }
    };
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(err, "[devsched] 本机准备失败：找不到自己的程序：{e}");
            return dispatch::EXIT_LOCAL_PREP;
        }
    };
    let mk = |s: &segs::Seg| segs::child(&exe, cli.config.as_deref(), s);
    segs::run(&segs, &mk, out, err)
}

/// 照命令行跑一趟（真连接 · 真 rsync · 真本机那一支）。
pub fn run_cli(
    args: &[String],
    vars: &plan::Vars,
    cwd: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let cli = match parse_args(args) {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(err, "[devsched] 用法：{e}");
            return 2;
        }
    };
    if let Action::Segs(list) = &cli.action {
        if inside_job(vars) {
            // 分段派被套进一趟作业里：原地跑 ⇒ 各段全挤在外层那一个位里；各段再排 ⇒ 外层占着位干等，几个外层就占满本机的位
            let _ = writeln!(
                err,
                "[devsched] 用法：已在一个作业里又启动分段调度（外层 `devsched -- …` 占着一个槽位，里面的段无法调度）。分段调度的入口（快检、门禁）请直接运行，别套 `devsched --`"
            );
            return 2;
        }
        return run_segs(&cli, list, out, err);
    }
    if let Some(mut c) = in_job(&cli, vars) {
        // 已在一趟作业里：原地换成那条命令（外层占着位，里层再排就是等同一个位）；起不来照 shell 退 127 · 126（命令自己的错）
        let e = c.exec();
        let _ = writeln!(err, "{}：{e}", cli.argv[0]);
        return if e.kind() == std::io::ErrorKind::NotFound {
            127
        } else {
            126
        };
    }
    if cli.action == Action::Run {
        // 敲错的命令不在队里干等：本机 PATH 里找不到 ⇒ 当场照 shell 退 127，不取号
        if let Some(prog) = plan::missing_program(&cli.argv, vars) {
            let _ = writeln!(
                err,
                "[devsched] 找不到命令：{prog}（本机 PATH 里没有，未进入队列）"
            );
            return 127;
        }
    }
    let Some(dir) = config::config_dir(cli.config.as_deref(), vars) else {
        let _ = writeln!(
            err,
            "[devsched] 配置：无法确定配置目录（没有 HOME，也未指定 --config 或 DEVSCHED_CONFIG）"
        );
        return 2;
    };
    let cfg = match config::Config::load(&dir) {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(err, "[devsched] 配置：{e}");
            return 2;
        }
    };
    let Some(sdir) = queue::state_dir(vars) else {
        let _ = writeln!(
            err,
            "[devsched] 本机准备失败：无法确定状态目录（没有 HOME，也未指定 DEVSCHED_STATE）"
        );
        return dispatch::EXIT_LOCAL_PREP;
    };
    let state = queue::State::new(sdir);
    match &cli.action {
        Action::Status {
            json,
            mine,
            project,
        } => {
            // 找树照跑一趟那一套；认不出项目 ⇒ 当前目录当树根
            let tree = mine.then(|| {
                let root = plan::find_tree(cwd, &cfg.projects)
                    .map(|(_, r)| r)
                    .unwrap_or_else(|| cwd.to_path_buf());
                plan::tree_label(&root, &plan::tree_name(&root))
            });
            let s = status::collect_for(
                &state,
                &cfg.hosts.hosts,
                std::time::SystemTime::now(),
                wbudget::written_today(&state.dir),
                &status::Filter {
                    tree,
                    project: project.clone(),
                },
            );
            let text = if *json {
                serde_json::to_string_pretty(&s).unwrap_or_default() + "\n"
            } else {
                status::render(&s)
            };
            let _ = out.write_all(text.as_bytes());
            return 0;
        }
        Action::Cancel(id) => return cancel(&state, id, out, err),
        Action::Drain(host, on) => {
            if !cfg.hosts.hosts.iter().any(|h| &h.name == host) {
                let _ = writeln!(err, "[devsched] 用法：主机表里没有 {host}");
                return 2;
            }
            return match state.set_drain(host, *on) {
                Ok(()) => {
                    let _ = writeln!(
                        out,
                        "{host}：{}",
                        if *on {
                            "不接新作业（运行中的作业照常跑完）"
                        } else {
                            "恢复接新作业"
                        }
                    );
                    0
                }
                Err(e) => {
                    let _ = writeln!(err, "[devsched] 本机准备失败：无法写入 drain/{host}：{e}");
                    dispatch::EXIT_LOCAL_PREP
                }
            };
        }
        Action::Audit(name) => {
            return on_host(
                &cfg.hosts.hosts,
                name,
                dispatch::audit_argv,
                &[0, 1],
                Some(&push::local_node(vars)),
                out,
                err,
            )
        }
        Action::Boot(name) => {
            return on_host(
                &cfg.hosts.hosts,
                name,
                dispatch::boot_argv,
                &[0, 3],
                None,
                out,
                err,
            )
        }
        Action::Run | Action::Env(_) | Action::Segs(_) => {}
    }
    let (plan, notes) = plan::make_plan(&cfg.projects, cwd, &cli.argv, vars, &cli.req);
    for n in notes {
        let _ = writeln!(err, "{} {n}", dispatch::NOTE);
    }
    let runner = sync::RealRunner::default();
    let syncer = sync::RsyncSync {
        state: state.clone(),
        runner: &runner,
    };
    let connector = dispatch::SshConnector {
        state: state.clone(),
        runner: &runner,
        node: push::local_node(vars),
        build: Default::default(),
    };
    let local = local::RealLocal::default();
    // 这一趟不要了：等远端作业时收到 INT · TERM · HUP（`dispatch::caught`）；调用方没了 ＝ 父进程换了（调用方退了、本进程被收养）
    // SAFETY: getppid 不会失败
    let ppid = unsafe { libc::getppid() };
    let gone = move || {
        dispatch::caught()
            .map(dispatch::Gone::Signal)
            .or_else(|| (unsafe { libc::getppid() } != ppid).then_some(dispatch::Gone::Caller))
    };
    let state_dir = state.dir.clone();
    let written = move || wbudget::written_today(&state_dir);
    let child = wbudget::children_written;
    let mut s = dispatch::Sched {
        cfg,
        state,
        connector: &connector,
        syncer: &syncer,
        local: &local,
        out,
        err,
        timing: dispatch::Timing::default(),
        gone: &gone,
        written_today: &written,
        child_written: &child,
    };
    match &cli.action {
        Action::Env(only) => s.env_report(&plan, only.as_deref()),
        _ => s.run(plan),
    }
}

/// `--audit <台>` · `--boot <台>`：连那台跑节点程序的那一下（`make` 拼命令数组），输出原样印、
/// 退出码在 `ok` 里的照它（`--audit`：0 干净 · 1 有残留；`--boot`：0 · 3 不让用 crontab）；`feed` ⇒ 这份文件（本机的节点程序）
/// 当 ssh 的标准输入送过去（`--audit`），读不了 ⇒ 78。本机那一行 · 没写 base ⇒ 2；
/// 跑根里那一版的（不送的）：那台上根不在 · 没有这一版节点程序（127）· 查根不过（77）· ssh 没成 ⇒ 说一句、78。
fn on_host(
    hosts: &[config::Host],
    name: &str,
    make: fn(&config::Host) -> std::io::Result<Vec<String>>,
    ok: &[i32],
    feed: Option<&std::path::Path>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(h) = hosts.iter().find(|h| h.name == name) else {
        let _ = writeln!(err, "[devsched] 用法：主机表里没有 {name}");
        return 2;
    };
    let argv = match make(h) {
        Ok(a) => a,
        Err(e) => {
            let _ = writeln!(err, "[devsched] 用法：{name}：{e}");
            return 2;
        }
    };
    let stdin = match feed {
        None => std::process::Stdio::null(),
        Some(p) => match std::fs::File::open(p) {
            Ok(f) => f.into(),
            Err(e) => {
                let _ = writeln!(
                    err,
                    "[devsched] 本机准备失败：无法读取本机的节点程序 {}：{e}",
                    p.display()
                );
                return dispatch::EXIT_LOCAL_PREP;
            }
        },
    };
    let o = match std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(stdin)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            let _ = writeln!(err, "[devsched] 本机准备失败：无法启动 ssh：{e}");
            return dispatch::EXIT_LOCAL_PREP;
        }
    };
    let _ = out.write_all(&o.stdout);
    let _ = err.write_all(&o.stderr);
    match o.status.code() {
        Some(c) if ok.contains(&c) => c,
        // 查根那道检查：根不在 · 没有这一版节点程序 ⇒ 127（送过去跑的不过这道检查）
        Some(127) if feed.is_none() => {
            let _ = writeln!(
                err,
                "[devsched] {name} 上 {} 不存在，或没有这一版节点程序（已清理，或尚未用这一版连接过）：无法执行",
                h.base().unwrap_or("<根>")
            );
            dispatch::EXIT_LOCAL_PREP
        }
        c => {
            let _ = writeln!(
                err,
                "[devsched] {name}：ssh 失败或远程执行失败（退出码 {c:?}）"
            );
            dispatch::EXIT_LOCAL_PREP
        }
    }
}

/// `--cancel <号>`：号名（`q/` · `run/` 里的文件名）或它的 pid ⇒ 给那一趟的调度进程 SIGTERM。
/// 本机那一支照转发停作业那一组；远端那一支调度进程发 `cancel`、节点整组停（不算断了）、调度退 143；还在排的直接退。号不在 ⇒ 1。
fn cancel(state: &queue::State, id: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let all = state.running().into_iter().chain(state.tickets());
    let Some(t) = all
        .into_iter()
        .find(|t| t.name == id || t.pid.to_string() == id)
    else {
        let _ = writeln!(
            err,
            "[devsched] 没有这个作业：{id}（`devsched --status` 列出队列里的作业）"
        );
        return 1;
    };
    // SAFETY: 只给那一趟的调度进程发信号
    if unsafe { libc::kill(t.pid as i32, libc::SIGTERM) } != 0 {
        let _ = writeln!(
            err,
            "[devsched] 无法取消 {}：{}",
            t.name,
            std::io::Error::last_os_error()
        );
        return 1;
    }
    let _ = writeln!(
        out,
        "已取消 {}（{}{}）",
        t.name,
        t.cmd,
        t.host.map(|h| format!("，在 {h} 运行")).unwrap_or_default()
    );
    0
}

/// 命令行入口；返回进程退出码。
pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let vars: plan::Vars = std::env::vars().collect();
    let cwd = match std::env::current_dir() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[devsched] 本机准备失败：无法读取当前目录：{e}");
            return dispatch::EXIT_LOCAL_PREP;
        }
    };
    let mut out = std::io::stdout();
    let mut err = std::io::stderr();
    run_cli(&args, &vars, &cwd, &mut out, &mut err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::tests::sv;

    /// 那台远端退 127（根不在 · 没有这一版节点程序）：说根不在、清干净了或还没连过，退 78。
    #[test]
    fn a_missing_root_on_the_host_is_said_as_such() {
        let hosts = config::HostTable::parse("a 1 ssh:a base=/srv/ds\n");
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = on_host(
            &hosts.hosts,
            "a",
            |_| Ok(vec!["sh".into(), "-c".into(), "exit 127".into()]),
            &[0, 1],
            None,
            &mut out,
            &mut err,
        );
        assert_eq!(code, dispatch::EXIT_LOCAL_PREP);
        let said = String::from_utf8(err).unwrap();
        assert!(
            said.contains("/srv/ds 不存在") && said.contains("已清理"),
            "{said}"
        );
    }

    /// 送节点程序的那一下（`--audit`）：那份文件当 ssh 的标准输入；退出码在 `ok` 里的照它；读不了 ⇒ 78；
    /// 送过去跑的不过查根，127 不说「根不在」。
    #[test]
    fn audit_feeds_the_node_on_stdin() {
        let t = crate::testkit::TempDir::new("feed");
        let node = t.path().join("node");
        std::fs::write(&node, "节点程序\n").unwrap();
        let hosts = config::HostTable::parse("a 1 ssh:a base=/srv/ds\n");
        let cat: fn(&config::Host) -> std::io::Result<Vec<String>> =
            |_| Ok(vec!["sh".into(), "-c".into(), "cat; exit 1".into()]);
        let gone: fn(&config::Host) -> std::io::Result<Vec<String>> =
            |_| Ok(vec!["sh".into(), "-c".into(), "exit 127".into()]);
        let run = |make, feed: &std::path::Path| {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = on_host(
                &hosts.hosts,
                "a",
                make,
                &[0, 1],
                Some(feed),
                &mut out,
                &mut err,
            );
            (
                code,
                String::from_utf8(out).unwrap(),
                String::from_utf8(err).unwrap(),
            )
        };
        let (code, out, _) = run(cat, &node);
        assert_eq!((code, out.as_str()), (1, "节点程序\n"));
        let (code, _, err) = run(gone, &node);
        assert_eq!(code, dispatch::EXIT_LOCAL_PREP);
        assert!(!err.contains("不存在"), "{err}");
        let (code, _, err) = run(cat, &t.path().join("nothere"));
        assert_eq!(code, dispatch::EXIT_LOCAL_PREP);
        assert!(err.contains("无法读取本机的节点程序"), "{err}");
    }

    #[test]
    fn args() {
        let c = parse_args(&sv(&[
            "--local", "--config", "/c", "cargo", "test", "--local",
        ]))
        .unwrap();
        assert!(c.req.local);
        assert_eq!(c.config, Some(PathBuf::from("/c")));
        let r = parse_args(&sv(&[
            "--req",
            "mem=2 need=gui",
            "--req=cpus=4 need=jdk",
            "--req",
            "mem=3",
            "x",
        ]))
        .unwrap();
        assert_eq!(
            (r.req.cpus, r.req.mem),
            (Some(4), Some(3.0)),
            "后写的数盖先写的"
        );
        assert_eq!(r.req.need.len(), 2, "能力合起来");
        assert!(!r.req.local);
        let e = parse_args(&sv(&["--req", "mem=lots", "x"])).unwrap_err();
        assert!(e.contains("--req") && e.contains("mem=lots"), "{e}");
        assert_eq!(
            c.argv,
            sv(&["cargo", "test", "--local"]),
            "命令里的 --local 不吃"
        );
        let c = parse_args(&sv(&["--config=/d", "--", "--local"])).unwrap();
        assert_eq!(c.config, Some(PathBuf::from("/d")));
        assert_eq!(c.argv, sv(&["--local"]));
        assert!(parse_args(&sv(&["--local"])).is_err());
        assert!(parse_args(&sv(&["--config"])).is_err());
        let c = parse_args(&sv(&["--config", "/c", "--env", "farbox"])).unwrap();
        assert_eq!(c.action, Action::Env(Some("farbox".into())));
        assert!(c.argv.is_empty());
        assert_eq!(
            parse_args(&sv(&["--env"])).unwrap().action,
            Action::Env(None)
        );
        assert!(
            parse_args(&sv(&["--env", "farbox", "cargo"])).is_err(),
            "对账不带命令"
        );
        let c = parse_args(&sv(&["--status", "--json"])).unwrap();
        assert_eq!(
            c.action,
            Action::Status {
                json: true,
                mine: false,
                project: None
            }
        );
        assert!(
            parse_args(&sv(&["--json", "cargo"])).is_err(),
            "--json 只跟 --status"
        );
        assert_eq!(
            parse_args(&sv(&["--cancel", "123"])).unwrap().action,
            Action::Cancel("123".into())
        );
        assert_eq!(
            parse_args(&sv(&["--undrain=farbox"])).unwrap().action,
            Action::Drain("farbox".into(), false)
        );
        assert!(parse_args(&sv(&["--drain"])).is_err());
        assert_eq!(
            parse_args(&sv(&["--audit", "farbox"])).unwrap().action,
            Action::Audit("farbox".into())
        );
        assert!(parse_args(&sv(&["--audit"])).is_err());
        assert_eq!(
            parse_args(&sv(&["--boot", "farbox"])).unwrap().action,
            Action::Boot("farbox".into())
        );
        assert!(
            parse_args(&sv(&["--status", "--drain", "farbox"])).is_err(),
            "一次只一用"
        );
        let c = parse_args(&sv(&["--status", "--mine", "--project", "b"])).unwrap();
        assert_eq!(
            c.action,
            Action::Status {
                json: false,
                mine: true,
                project: Some("b".into())
            }
        );
        assert!(
            parse_args(&sv(&["--mine", "cargo"])).is_err(),
            "--mine 只跟 --status"
        );
        assert!(
            parse_args(&sv(&["--project", "b", "--env"])).is_err(),
            "--project 只跟 --status"
        );
    }

    /// `--status --mine` 只列当前目录那棵树的号，`--project b` 只列 b 的，两样都写 ⇒ 都合上才列；文本与 `--json` 一样筛。
    #[test]
    fn status_filters_by_tree_and_project() {
        let t = testkit::TempDir::new("status-filter");
        let (cfg, v) = cfg_and_state(&t);
        std::fs::write(t.path().join("cfg/projects/pa.conf"), "marker = pa.mark\n").unwrap();
        std::fs::write(t.path().join("cfg/projects/pb.conf"), "marker = pb.mark\n").unwrap();
        let (ta, tb) = (t.path().join("ta"), t.path().join("tb"));
        std::fs::create_dir_all(ta.join("sub")).unwrap();
        std::fs::create_dir_all(&tb).unwrap();
        std::fs::write(ta.join("pa.mark"), "").unwrap();
        std::fs::write(tb.join("pb.mark"), "").unwrap();
        let label = |r: &Path| plan::tree_label(r, &plan::tree_name(r));
        let pid = std::process::id();
        let q = t.path().join("st/q");
        std::fs::create_dir_all(&q).unwrap();
        let (na, nb) = (
            format!("00000000000000000001.{pid}"),
            format!("00000000000000000002.{pid}"),
        );
        std::fs::write(
            q.join(&na),
            format!("project pa\ntree {}\ncmd a\nneeds\n", label(&ta)),
        )
        .unwrap();
        std::fs::write(
            q.join(&nb),
            format!("project pb\ntree {}\ncmd b\nneeds\n", label(&tb)),
        )
        .unwrap();
        let run = |cwd: &Path, args: &[&str]| {
            let (mut o, mut e) = (Vec::new(), Vec::new());
            let mut a = vec![cfg.as_str(), "--status"];
            a.extend_from_slice(args);
            assert_eq!(run_cli(&sv(&a), &v, cwd, &mut o, &mut e), 0);
            String::from_utf8_lossy(&o).to_string()
        };
        let ids = |json: String| -> Vec<String> {
            let j: serde_json::Value = serde_json::from_str(&json).unwrap();
            j["tickets"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["id"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(
            ids(run(&ta.join("sub"), &["--json"])),
            [na.clone(), nb.clone()]
        );
        assert_eq!(
            ids(run(&ta.join("sub"), &["--mine", "--json"])),
            std::slice::from_ref(&na)
        );
        // 号那几行（卡住那一行照整个队点名，不算）
        let listed = |text: &str, id: &str| text.lines().any(|l| l.trim_start().starts_with(id));
        let text = run(&ta.join("sub"), &["--mine"]);
        assert!(listed(&text, &na) && !listed(&text, &nb), "{text}");
        assert_eq!(
            ids(run(&ta, &["--project", "pb", "--json"])),
            std::slice::from_ref(&nb)
        );
        let text = run(&ta, &["--project", "pb"]);
        assert!(listed(&text, &nb) && !listed(&text, &na), "{text}");
        assert!(
            ids(run(&ta, &["--mine", "--project", "pb", "--json"])).is_empty(),
            "两样都写 ⇒ 都合上才列"
        );
        // 认不出项目的目录 ⇒ 当前目录当树根
        let bare = t.path().join("bare");
        std::fs::create_dir_all(&bare).unwrap();
        assert!(ids(run(&bare, &["--mine", "--json"])).is_empty());
    }

    #[test]
    fn segs_takes_a_list_and_no_command() {
        let c = parse_args(&sv(&["--config", "/c", "--segs", "/l"])).unwrap();
        assert_eq!(c.action, Action::Segs(PathBuf::from("/l")));
        assert!(c.argv.is_empty());
        assert!(parse_args(&sv(&["--segs"])).is_err());
        assert!(parse_args(&sv(&["--segs", "/l", "cargo"])).is_err());
        assert!(parse_args(&sv(&["--segs", "/l", "--env"])).is_err());
        assert!(usage().contains("--segs"), "调用方照用法行认新版");
    }

    #[test]
    fn broken_list_says_which_line_and_starts_nothing() {
        let t = testkit::TempDir::new("segs-bad");
        let l = t.path().join("list");
        std::fs::write(&l, "a -- touch made\nb nope -- true\n").unwrap();
        let (mut o, mut e) = (Vec::new(), Vec::new());
        let code = run_cli(
            &sv(&["--segs", &l.display().to_string()]),
            &plan::Vars::new(),
            t.path(),
            &mut o,
            &mut e,
        );
        assert_eq!(code, 2);
        let e = String::from_utf8_lossy(&e);
        assert!(
            e.contains("第 2 行") && e.starts_with("[devsched] 用法"),
            "{e}"
        );
        assert!(!t.path().join("made").exists());
    }

    #[test]
    fn inside_a_job_the_command_runs_in_place() {
        let mut v = plan::Vars::new();
        let cli = parse_args(&sv(&["sh", "-c", "exit 5"])).unwrap();
        assert!(in_job(&cli, &v).is_none(), "不在作业里 ⇒ 照常排队");
        v.insert(devsched_wire::JOB_VAR.into(), "local:1".into());
        let mut c = in_job(&cli, &v).expect("作业里 ⇒ 原地跑");
        assert_eq!(c.status().unwrap().code(), Some(5));
        let env = parse_args(&sv(&["--env"])).unwrap();
        assert!(in_job(&env, &v).is_none(), "对账不算");
    }

    #[test]
    fn env_outside_a_known_tree_says_so() {
        let t = testkit::TempDir::new("clienv");
        std::fs::create_dir_all(t.path().join("cfg/projects")).unwrap();
        std::fs::write(t.path().join("cfg/hosts"), "a 1 ssh:a base=/srv/ds\n").unwrap();
        std::fs::write(t.path().join("cfg/projects/p.conf"), "marker = m\n").unwrap();
        let mut v = plan::Vars::new();
        v.insert(
            "DEVSCHED_STATE".into(),
            t.path().join("st").display().to_string(),
        );
        let (mut o, mut e) = (Vec::new(), Vec::new());
        let cfg = format!("--config={}", t.path().join("cfg").display());
        let code = run_cli(&sv(&[&cfg, "--env", "a"]), &v, t.path(), &mut o, &mut e);
        assert_eq!(code, 2);
        assert!(
            String::from_utf8_lossy(&e).contains("无法识别这里是哪个项目"),
            "{}",
            String::from_utf8_lossy(&e)
        );
    }

    #[test]
    fn missing_config_is_said_on_the_last_line() {
        let t = testkit::TempDir::new("cli");
        let mut v = plan::Vars::new();
        v.insert(
            "DEVSCHED_CONFIG".into(),
            t.path().join("none").display().to_string(),
        );
        v.insert(
            "DEVSCHED_STATE".into(),
            t.path().join("state").display().to_string(),
        );
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(run_cli(&sv(&["true"]), &v, t.path(), &mut out, &mut err), 2);
        assert!(String::from_utf8_lossy(&err)
            .trim_end()
            .lines()
            .last()
            .unwrap()
            .starts_with("[devsched] 配置："));
    }

    /// 敲错的命令（PATH 里没有）当场退 127、说找不到它，不取号、不进队。
    #[test]
    fn a_command_not_on_path_exits_127_without_a_ticket() {
        let t = testkit::TempDir::new("cli-127");
        let (cfg, mut v) = cfg_and_state(&t);
        std::fs::create_dir_all(t.path().join("bin")).unwrap();
        v.insert("PATH".into(), t.path().join("bin").display().to_string());
        let (mut o, mut e) = (Vec::new(), Vec::new());
        assert_eq!(
            run_cli(&sv(&[&cfg, "status"]), &v, t.path(), &mut o, &mut e),
            127
        );
        let e = String::from_utf8_lossy(&e);
        assert!(e.contains("找不到命令：status"), "{e}");
        let q = t.path().join("st/q");
        assert!(
            !q.exists() || std::fs::read_dir(&q).unwrap().next().is_none(),
            "队里没有号"
        );
    }

    #[test]
    fn unknown_tree_runs_locally_with_own_exit_code() {
        let t = testkit::TempDir::new("cli2");
        let _g = testkit::REAL_LOCAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(t.path().join("cfg")).unwrap();
        std::fs::write(
            t.path().join("cfg/hosts"),
            "remote 1 ssh:nowhere base=/x\nl 1 local\n",
        )
        .unwrap();
        let mut v = plan::Vars::new();
        v.insert(
            "DEVSCHED_CONFIG".into(),
            t.path().join("cfg").display().to_string(),
        );
        v.insert(
            "DEVSCHED_STATE".into(),
            t.path().join("state").display().to_string(),
        );
        let mut out = Vec::new();
        let mut err = Vec::new();
        // 认不出项目 ⇒ 只本机，不连远端
        assert_eq!(
            run_cli(
                &sv(&["sh", "-c", "exit 5"]),
                &v,
                t.path(),
                &mut out,
                &mut err
            ),
            5
        );
    }

    /// skill 的「命令」那一节列的参数与 [`FLAGS`] 逐个相等（加一个参数不写进 skill ⇒ 红）。
    #[test]
    fn skill_lists_exactly_the_flags() {
        let skill = include_str!("../../skill/SKILL.md");
        let start = skill
            .find("\n## 命令\n")
            .expect("skill 里要有「## 命令」一节");
        let body = &skill[start + 1..];
        let body = &body[..body[1..].find("\n## ").map(|i| i + 1).unwrap_or(body.len())];
        let re = regex::Regex::new(r"(?:^|[\s\[`(])(--[a-z][a-z-]*)").unwrap();
        let listed: std::collections::BTreeSet<&str> = re
            .captures_iter(body)
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        let flags: std::collections::BTreeSet<&str> = FLAGS.iter().map(|f| f.name).collect();
        assert_eq!(listed, flags, "skill 的命令清单与 FLAGS 不一致");
    }

    fn cfg_and_state(t: &testkit::TempDir) -> (String, plan::Vars) {
        std::fs::create_dir_all(t.path().join("cfg/projects")).unwrap();
        std::fs::write(
            t.path().join("cfg/hosts"),
            "farbox 1 ssh:farbox base=/x\nl 1 local\n",
        )
        .unwrap();
        let mut v = plan::Vars::new();
        v.insert(
            "DEVSCHED_STATE".into(),
            t.path().join("st").display().to_string(),
        );
        (format!("--config={}", t.path().join("cfg").display()), v)
    }

    /// `--cancel <号>`：给那一趟的调度进程 SIGTERM；号不在 ⇒ 1。
    #[test]
    fn cancel_signals_the_tickets_process() {
        let t = testkit::TempDir::new("cancel");
        let (cfg, v) = cfg_and_state(&t);
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let name = format!("00000000000000000001.{}", child.id());
        std::fs::create_dir_all(t.path().join("st/run")).unwrap();
        std::fs::write(
            t.path().join("st/run").join(&name),
            "host farbox\ncmd sleep 60\nneeds\n",
        )
        .unwrap();
        let (mut o, mut e) = (Vec::new(), Vec::new());
        assert_eq!(
            run_cli(
                &sv(&[&cfg, "--cancel", &name]),
                &v,
                t.path(),
                &mut o,
                &mut e
            ),
            0
        );
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGTERM));
        assert!(String::from_utf8_lossy(&o).contains("在 farbox 运行"));
        let (mut o, mut e) = (Vec::new(), Vec::new());
        assert_eq!(
            run_cli(
                &sv(&[&cfg, "--cancel", "999999999"]),
                &v,
                t.path(),
                &mut o,
                &mut e
            ),
            1
        );
    }

    /// `--drain` · `--undrain` 写 / 删 drain/<台>；台名不在主机表 ⇒ 2；`--status --json` 照它报。
    #[test]
    fn drain_and_status_from_the_command_line() {
        let t = testkit::TempDir::new("drain-cli");
        let (cfg, v) = cfg_and_state(&t);
        let run = |args: &[&str]| {
            let (mut o, mut e) = (Vec::new(), Vec::new());
            let mut a = vec![cfg.as_str()];
            a.extend_from_slice(args);
            let c = run_cli(&sv(&a), &v, t.path(), &mut o, &mut e);
            (c, String::from_utf8_lossy(&o).to_string())
        };
        assert_eq!(run(&["--drain", "nope"]).0, 2);
        assert_eq!(run(&["--drain", "farbox"]).0, 0);
        let (c, json) = run(&["--status", "--json"]);
        assert_eq!(c, 0);
        let j: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(j["hosts"][0]["name"], "farbox");
        assert_eq!(j["hosts"][0]["draining"], true);
        assert_eq!(run(&["--undrain", "farbox"]).0, 0);
        assert!(run(&["--status"])
            .1
            .contains("farbox  槽位 0/1 · 已申请 0 核 0G · 从未连接"));
    }
}
