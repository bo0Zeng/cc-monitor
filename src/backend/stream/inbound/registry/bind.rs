//! 两种绑定进同一个登记处：编进来的照常量（`FEATURES`），独立进程的照插件名单逐行问一次插件清单、投成登记处的一行，
//! 拼成运行时全集（[`Bound::all`]：编进来的在前，名单投的照名单先后）。一个进程只拼一回（[`bound`]）。
//!
//! 两种绑定各一层翻译，口本身不知道对面是哪种：命令 ⇒ 进程内调函数 · 独立进程经 `link` 发一帧 `call`（[`call_in`]）；
//! 起来时跑的 ⇒ 进程内 `start` 函数 · 独立进程发一帧 `start`（[`Bound::start`]）。
//! 绑不上的插件仍在全集里（没有命令），它那一格由这里记的码改成 `gap`（[`Bound::mark`]）。`gap` 的码只住这里。

use super::link::{self, Broke};
use crate::common::said::Said;
use crate::wire::spec::{CommandSpec, Feature, FeatureOn, FeatureState, Outcome, Prepared, Tier};
use cmd_wire::plugin::frame::{Call, FromPlugin, Start, ToPlugin};
use cmd_wire::plugin::list::{PluginList, PluginRow};
use cmd_wire::plugin::manifest::{CommandDecl, Manifest};
use copy_core::copy_text;
use std::path::{Path, PathBuf};

crate::wire::typed::codes! {
    /// 独立进程插件问不成的那五个码（`link::Broke` 的路径不在 · 起不来两种同归 `not_found`）：绑不上时是它那一格 `gap` 的码，调它登的命令没成时是那条命令回的码
    /// （回包里插件自己的码原样交，不在这里）。
    pub(super) enum Broken {
        /// 名单里那条路径不在 · 起不来。
        NotFound = "not_found",
        /// 退非零 · 被信号打断。
        Exited = "exited",
        /// 过了期限。
        TimedOut = "timed_out",
        /// 回的东西对不上契约（头一行不是插件清单 · 某行读不开 · 认不得的 `kind` · 缺格多键 · 插件清单报的名字不是名单那一行的 · 没有对应这一问的回包）。
        Contract = "contract",
        /// 插件清单的接口版本不在 ccm 认的那几个里。
        InterfaceVersion = "interface_version",
    }
}

/// 独立进程插件命令那一形：入参 · 回包都是插件自己定的一团 JSON，码是 [`Broken`]。名字不在这里，照插件清单登（[`spec_of`]）。
pub(super) struct PluginCall;

impl crate::wire::typed::Command for PluginCall {
    const NAME: &'static str = "";
    type Req = serde_json::Value;
    type Reply = serde_json::Value;
    type Err = Broken;
}

/// 它登的某个命令名撞了全集里排在前面的：后进来的整个 `gap`，不覆盖、不改名。
pub(super) const NAME_TAKEN: &str = "name_taken";

/// 调一条独立进程插件的命令，请求没带 `within_ms` 时给多久。
const CALL_MS: u64 = 30_000;
/// 常驻起来时发 `start` 那一问给多久。
const START_MS: u64 = 30_000;

/// 一种坏法 ⇒ 投出去的那一份失败（码照 [`Broken`]，那一句照 `link` 的说法）。
fn broken(e: &Broke, bin: &Path) -> Said {
    use crate::wire::typed::Codes as _;
    kind_of(e, e.said_of(bin)).into_said()
}

/// 一种坏法的 `gap` 码（不造那一句）。
fn code(e: &Broke) -> String {
    use crate::wire::typed::Codes as _;
    cmd_wire::failed::Failed::code_or_fallback(kind_of(e, String::new().into()).into_said().code)
}

/// 坏法 ⇒ 码只在这一处对应。
fn kind_of(e: &Broke, s: Said) -> Broken {
    match e {
        Broke::NotFound | Broke::NotRun(_) => Broken::NotFound(s),
        Broke::Exited(_) => Broken::Exited(s),
        Broke::TimedOut => Broken::TimedOut(s),
        Broke::Contract(_) => Broken::Contract(s),
        Broke::Interface(_) => Broken::InterfaceVersion(s),
    }
}

/// 拼好的运行时全集与独立进程那一侧的绑定。
pub(super) struct Bound {
    all: Vec<Feature>,
    /// 绑不上的那几个：名字 · 码。
    broke: Vec<(&'static str, String)>,
    /// 绑上的独立进程插件：名字 · 程序 · 写没写 `start`。
    bins: Vec<Bin>,
}

struct Bin {
    feature: &'static str,
    path: PathBuf,
    start: bool,
}

/// 问一个程序要插件清单的那一手（生产经 `link::ask`，判据可换）。
pub(super) type Ask<'a> = &'a dyn Fn(&Path) -> Result<Manifest, Broke>;

/// 拼：编进来的 `built_in` 在前，名单 `rows` 逐行问一次投成一行。插件名撞了排在前面的 ⇒ 那一行不进（名字是前面那一个的，记一行日志）。
pub(super) fn bind(built_in: &[Feature], rows: &[PluginRow], ask: Ask<'_>) -> Bound {
    let mut b = Bound {
        all: built_in.to_vec(),
        broke: Vec::new(),
        bins: Vec::new(),
    };
    for row in rows {
        if b.all.iter().any(|f| f.name == row.name) {
            tracing::warn!("plugin list: `{}` is taken, row skipped", row.name);
            continue;
        }
        let name = leak(&row.name);
        let path = PathBuf::from(&row.path);
        let code = match ask(&path) {
            Err(e) => Some(code(&e)),
            Ok(m) if m.name != row.name => Some(code(&Broke::Contract(String::new()))),
            Ok(m) if b.clashes(&m.commands) => Some(NAME_TAKEN.to_string()),
            Ok(m) => {
                b.all.push(feature_of(name, &m));
                b.bins.push(Bin {
                    feature: name,
                    path,
                    start: m.start,
                });
                None
            }
        };
        if let Some(code) = code {
            b.all.push(stub(name));
            b.broke.push((name, code));
        }
    }
    b
}

impl Bound {
    /// 运行时全集。
    pub(super) fn all(&self) -> &[Feature] {
        &self.all
    }

    /// 这几条命令有没有一条撞了全集里已有的（或彼此撞）。
    fn clashes(&self, commands: &[CommandDecl]) -> bool {
        commands.iter().enumerate().any(|(i, c)| {
            commands[..i].iter().any(|d| d.name == c.name)
                || self
                    .all
                    .iter()
                    .flat_map(|f| f.commands)
                    .any(|s| s.name == c.name)
        })
    }

    /// 绑不上的那几格改成 `gap`（关着的照旧 `off`）。
    pub(super) fn mark(&self, states: &mut [FeatureState]) {
        for s in states.iter_mut() {
            if matches!(s.state, FeatureOn::Off) {
                continue;
            }
            if let Some((_, code)) = self.broke.iter().find(|(n, _)| *n == s.name) {
                s.state = FeatureOn::Gap { code: code.clone() };
            }
        }
    }

    /// 开着的（`on`）、写了 `start` 的独立进程插件各起一次、发一帧 `start`；没成记一行日志。
    pub(super) fn start(&self, on: &[Feature]) {
        for bin in self
            .bins
            .iter()
            .filter(|b| b.start && on.iter().any(|f| f.name == b.feature))
        {
            tracing::info!("[start] {}", bin.feature);
            if let Err(e) = link::ask(&bin.path, Some(&ToPlugin::Start(Start {})), START_MS) {
                tracing::warn!("[start] {}: {}", bin.feature, e.said(&bin.path));
            }
        }
    }

    /// 登了 `cmd` 的那个独立进程插件的程序。
    fn bin_of(&self, cmd: &str) -> Option<&Bin> {
        self.bins.iter().find(|b| {
            self.all
                .iter()
                .any(|f| f.name == b.feature && f.commands.iter().any(|c| c.name == cmd))
        })
    }
}

/// 调一条独立进程插件的命令：照命令名找回程序，经 link 发一帧 `call`；回包的 `ok` · `data` · 失败的码 · 那一句 · 复制详情原样交，
/// 问不成 ⇒ 那一种坏法的码。只起一次，不重试。
pub(super) fn call_in(b: &Bound, r: crate::wire::Request) -> Outcome {
    let Some(bin) = b.bin_of(&r.cmd) else {
        // 分派只把插件登的命令交到这里；对不上 ⇒ 名单与这一份不是同一次拼的，照找不到程序说。
        use crate::wire::typed::Codes as _;
        let said = copy_text("bePlugins.bind.noProgram", &[("cmd", &r.cmd)]);
        return Err(Broken::NotFound(said.into()).into_said());
    };
    let within = r.within_ms.unwrap_or(CALL_MS);
    let call = ToPlugin::Call(Call {
        id: r.id.clone(),
        cmd: r.cmd.clone(),
        args: r.args.clone(),
        within_ms: within,
    });
    let answer = link::ask(&bin.path, Some(&call), within).map_err(|e| broken(&e, &bin.path))?;
    let got = answer.frames.into_iter().find_map(|f| match f {
        FromPlugin::Reply(x) if x.id == r.id => Some(Ok(x)),
        FromPlugin::Failed(f) => Some(Err(f)),
        _ => None,
    });
    match got {
        Some(Ok(reply)) if reply.ok => Ok(cmd_wire::frame::Answer {
            data: reply.data,
            body: None,
        }),
        Some(Ok(reply)) => Err(Said {
            code: reply.code,
            said: reply.said.unwrap_or_default(),
            raw: None,
            data: reply.data,
            written: reply.detail,
        }),
        Some(Err(f)) => Err(Said {
            code: Some(f.code),
            said: f.said,
            raw: None,
            data: f.data,
            written: (!f.detail.is_empty()).then_some(f.detail),
        }),
        None => Err(broken(
            &Broke::Contract(copy_text("bePlugins.bind.noReply", &[])),
            &bin.path,
        )),
    }
}

/// 名单投的那一行：名字 · 命令 · 层级 · `needs` 照插件清单。
fn feature_of(name: &'static str, m: &Manifest) -> Feature {
    let commands: Vec<CommandSpec> = m.commands.iter().map(spec_of).collect();
    let needs: Vec<&'static str> = m.needs.iter().map(|n| leak(n)).collect();
    Feature {
        summary: leak(&m.summary),
        tier: m.tier,
        needs: Box::leak(needs.into_boxed_slice()),
        commands: Box::leak(commands.into_boxed_slice()),
        ..stub(name)
    }
}

/// 绑不上的那一行：只有名字，别的都空。
fn stub(name: &'static str) -> Feature {
    Feature {
        name,
        commands: &[],
        topics: &[],
        products: &[],
        oneshots: &[],
        summary: "",
        skills: &[],
        audience: &[],
        cardless: &[],
        hosted: None,
        flows: &[],
        tier: Tier::Optional,
        needs: &[],
        start: &[],
        touches: &[],
        record_cells: None,
        need_items: None,
        relay_tap: None,
        title: None,
    }
}

/// 插件清单里一条命令 ⇒ 登记处一条阻塞档命令（跑的时候经 [`go`] 照命令名找回程序）。`Typed` 只由 typed 那一形造：
/// 借 [`PluginCall`] 造出一行，名字 · 收不收参数 · 跑法换成插件那一条的。
fn spec_of(c: &CommandDecl) -> CommandSpec {
    let mut s = crate::wire::typed::frame::<crate::stream::inbound::registry::bind::PluginCall>(
        leak(&c.summary),
    );
    s.name = leak(&c.name);
    s.takes_input = !c.input.is_null();
    // 插件自己的命令：再发有没有害这一侧说不清 ⇒ 照最严的算。
    s.write = Some(crate::wire::spec::Write::Action);
    s.run.how = crate::wire::typed::How::Blocking;
    s.run.go = go;
    s
}

fn go(_: &crate::wire::spec::Hands) -> Option<Prepared> {
    Some(Prepared::Blocking(Box::new(|r| call_in(bound(), r))))
}

/// 字串照进程留着（一个进程只拼一回，登记处的行要 `'static`）。
fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

// ───────────────────────── 这个进程的那一份 ─────────────────────────

/// 读插件名单的那一手：那份文件的读写住 machines 的控制面，登记处不点名它，由进程入口经 [`on_read_list`] 接上。
type ReadList = fn(&Path) -> crate::common::own_state::Read<PluginList>;

static READ_LIST: std::sync::OnceLock<ReadList> = std::sync::OnceLock::new();

/// 进程入口接上读名单的那一手；接过一次 ⇒ `Err`。没接上（判据进程）⇒ 名单当空。
pub(crate) fn on_read_list(f: ReadList) -> Result<(), ReadList> {
    READ_LIST.set(f)
}

/// 名单那几行：没接上 · 没有 ⇒ 空；读不懂 ⇒ 空、记一行日志。
fn rows() -> Vec<PluginRow> {
    use crate::common::own_state::Read;
    match (READ_LIST.get(), crate::platform::paths::home_dir()) {
        (Some(f), Some(h)) => match f(&h) {
            Read::Present(l) => l.plugins,
            Read::Unreadable(s) => {
                tracing::warn!("plugin list unreadable: {}", s.logged());
                Vec::new()
            }
            Read::Absent => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// 这个进程的那一份：头一次用到时照名单拼（同一个进程只这一次）。
pub(super) fn bound() -> &'static Bound {
    static B: std::sync::OnceLock<Bound> = std::sync::OnceLock::new();
    B.get_or_init(|| {
        bind(super::FEATURES, &rows(), &|p| {
            link::ask(p, None, link::ASK_MS).map(|a| a.manifest)
        })
    })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/plugin/bind_tests.rs"]
mod tests;
