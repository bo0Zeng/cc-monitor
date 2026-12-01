//! Phase-0 backend→client wire types.
//!
//! Wire contract: exactly one UTF-8 JSON object per line, terminated by `\n`,
//! with no bare `\n`/`\r` inside the object. `serde_json` compact output
//! escapes any inner newline as `\n` (two chars), so the only literal newline
//! on the wire is the trailing terminator appended by [`to_line`].
//!
//! 这一份是**帧面的协议零件**那一层的根（只引 `platform` · `common` · `agents`）：
//! 帧本身住这里，其余零件各一份子模块。命令表与接线（分派 · 门 · 期限 · 出口声明 · tap）住主 crate 的 `stream`。
//!
//! 独立的包 `backend-wire`：引了上层就编不过。上层只够得到这里的 `pub` 项。

// 测试段可以直接问系统钟（量具、夹具的时刻）；生产段只许纯工具那一层的 `time::now`（`clippy.toml`）。
// 测试段收尾时丢结果不写理由；生产段丢一个 `Result` 写 `.discard(Why::…)`。
#![cfg_attr(
    test,
    allow(
        clippy::allow_attributes,
        clippy::allow_attributes_without_reason,
        clippy::disallowed_methods,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok,
        reason = "测试段放开禁用名单与吞结果那两条：夹具自己定期限、读写盘、起进程、收尾时丢结果；用不用得到随判据增减，写成 `expect` 会在用不到时报 ⇒ 整包唯一许写 `allow` 的一行"
    )
)]

// 包里照旧写 `crate::wire::…` · `crate::ccm_line::…` · `crate::agents::…` · `crate::common::…` · `crate::platform::…`。
extern crate self as wire;
use backend_agents as agents;
use backend_common as common;
use backend_platform as platform;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本包的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

pub mod ccm_line; // `ccm` 这一行的词与解析（旗标 · 默认值 · 自己叫什么 · 配置的记号）：起会话 · 账号域 · 别名那一族都往下引它
pub mod cli_args; // CLI 面读入参的唯一一处（两个口 · 上限 · 静默窗 · 码；`stream::cli` · `--resident-call` 经它读）
pub mod cli_words; // CLI 面的词：流模式显式词 · 子命令后面的选项词（与请求信封同名的那几格）· 帧命令名到子命令的拼法
pub mod conn; // 连接本身那几条帧命令的类型（`ping` · `cancel` · `stream-watch`）
pub mod detail; // 失败应答的「复制详情」那一格（时刻 · 机器 · 命令 · 码 · 原话）· 失败投到 CLI 面
pub mod drain; // 流模式收场：退出之前先排空开跑之后停不下来的那一档（闸 · 票 · 期限）
pub mod listen; // 常驻监听口的纯判定（判 attach · 拒绝那一行 · 分档 · 模式 · 常量；接受循环住 `stream/entry.rs`）
pub mod needs; // 需手动那一族在后端里传的格（不上线：计划算好、观测面拼整份时收）
pub mod outcome; // 结局簿：带键的写命令按（命令名，编号）记结局 · `outcome` 按编号问结局
pub mod pushed; // 插件推的 `changed`：一条通用的可丢通道，tap 只订这一条、不认插件
pub mod relay_tap; // 各台常驻流上挂的那几只：每一格 `relayed` 转出去之前先交它们看（`control/feeds.rs` 经它调；插件起来时挂）
pub mod ship_text; // CLI `--text`：回包里写好的格（顶上 `text` · 每一处 `rows`）拼成字，所有命令通用
pub mod spec; // 一条入方向命令的登记形状 · 登记处的一行 `Feature`（各功能的登记处文件只 use 这一份）· 按档装处理器 `prepare`
pub mod stamp; // 出口那一下写记录的钟面那几格（`timeText` · `atMs` · 重试那一行 · 收场通知那一行）
pub mod topic; // 「X 变了 ⇒ 重读」那一种推送（`changed`）的主题表（只此一处：名字 · 可丢性 · 小成品上限）
pub mod topic_hook; // 帧里的小成品怎么现算：进程里装的那一个函数（发端经它调；进程入口 `stream/entry.rs` 装 `stream::topic_body`）
pub mod typed; // typed 命令：入参 · 回包 · 错误码各是一个 Rust 类型

use crate::common::cells::{Tone, Words};
use crate::platform::child_env;
use crate::stamp::RecordExt as _;
use cmd_wire::sessions::asks::needs::AskEnd;
use serde::Deserialize;
use std::collections::HashMap;
use std::ops::Range;
pub use topic::TopicExt;

/// 线上那一格一生（[`cmd_wire::frame::Life`]）：这一层的 [`Life`] 是造脸的入参，名字让给它。
pub use cmd_wire::frame::Life as WireLife;
// 帧的线上形住 `cmd-wire`（`cmd_wire::frame`，客户端按同一份解）；这里是后端在它上面做的事：写字 · 判定 · 丢帧规矩 · 分页 · 钟面
// （扩展特征：孤儿规则不许在那边的类型上加固有方法）。
pub use cmd_wire::frame::{Allow, CanClose, CanSay, SessionCan, SessionDot, SessionFace};
pub use cmd_wire::frame::{
    BranchRun, SessionBranch, SessionRuns, TerminalFollowEnd, TerminalScreen,
};
pub use cmd_wire::frame::{CanView, TermOpen};
pub use cmd_wire::frame::{Cancelled, Changed, Overflow, Reply, SessionLeft};
pub use cmd_wire::frame::{FilesBatch, Probe, SessionsReplayed};
pub use cmd_wire::frame::{FollowEnd, RereadWhy, SessionContainer, TerminalHost};
pub use cmd_wire::frame::{Hello, SessionAdded, SessionPrimed, SessionStatus};

/// 后端里传的帧：记录那一格是后端的行（[`BackRecord`]，带只给后端看的那几格）。从造帧那一处一路传到流的写者，
/// 写者那一下（[`FrameExit::stamp`]）才交出线上那一形 [`WireFrame`]、再序列化。
pub type Frame = cmd_wire::frame::Frame<BackRecord>;
/// 后端里传的 `line` 帧（同 [`Frame`]）。
pub type Line = cmd_wire::frame::Line<BackRecord>;
/// 线上那一形的帧（[`to_line`] 只收它）：后端里传的帧经 [`FrameExit::stamp`] 交出。
pub type WireFrame = cmd_wire::frame::Frame;
use crate::agents::record::BackRecord;
pub use cmd_wire::frame::{NameFace, SessionActivity};
pub use cmd_wire::frame::{RunDid, RunEnded, RunInfo, RunState, RunWhy};
pub use cmd_wire::frame::{SessionFileGone, SessionFileReread};
pub use cmd_wire::frame::{Topic, Unavailable};

/// 一条会话此刻处在哪一段（[`SessionFaceExt::of`] 的入参）：比线上那一格 [`WireLife`] 多带写字要的几样
/// （住在哪种宿主里 · 记录读没读完 · 那台看不见）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Life {
    /// 进程在：那一家说在干什么（说不清 ⇒ `None`）· 住在哪（判不了 ⇒ `None`）。
    Live {
        activity: Option<SessionActivity>,
        host: Option<Housed>,
    },
    /// 进程在、此刻在干什么只有记录说、记录还没读完。
    Reading { host: Option<Housed> },
    /// 程序退了、tmux 会话还在。
    Reconnectable,
    /// 进程没了、容器也没了。
    Ended,
    /// 已结束、记录也不在了。
    Gone,
    /// 这条路上判不了活不活。
    Unclear,
}

impl Life {
    /// 活会话的那一段：容器那一格（宣告时判的；判不了 ⇒ 不知道在不在 tmux 里）。
    pub fn live(activity: Option<SessionActivity>, c: Option<&SessionContainer>) -> Self {
        Life::Live {
            activity,
            host: housed(c),
        }
    }

    /// 记录还没读完的那一段（容器同上）。
    pub fn reading(c: Option<&SessionContainer>) -> Self {
        Life::Reading { host: housed(c) }
    }

    /// 清单那条路（[`SessionFaceExt::listed`]）：那台判的一生 ＋ 它住的那一处（活着才看；判不了 ⇒ 不知道在不在 tmux 里）。
    fn of_wire(life: &WireLife, c: Option<&SessionContainer>) -> Self {
        match life {
            WireLife::Live { activity } => Life::live(*activity, c),
            WireLife::Reconnectable => Life::Reconnectable,
            WireLife::Ended { .. } => Life::Ended,
            WireLife::Gone => Life::Gone,
            WireLife::Unclear => Life::Unclear,
        }
    }
}

/// 一条活会话住在哪（容器那一格去掉句柄）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Housed {
    /// 在某种宿主的终端里。
    In(TerminalHost),
    /// 不在任何宿主里。
    Bare,
}

fn housed(c: Option<&SessionContainer>) -> Option<Housed> {
    c.map(|c| match c {
        SessionContainer::Tmux { .. } => Housed::In(TerminalHost::Tmux),
        SessionContainer::Managed { .. } => Housed::In(TerminalHost::Managed),
        SessionContainer::None => Housed::Bare,
    })
}

/// **一条会话整份脸的构造口**（[`SessionFace`]）：点 · 字 · 语气 · 序 · 能做什么都只在这里判；那台看不见时那一张住会话簿那一层
/// （`face_core::book::unseen`，桌面与手机核心同一处）。
pub trait SessionFaceExt: Sized {
    fn of(life: Life) -> Self;
    /// **清单那条路造脸的唯一口**（历史清单 · 搜索 · 分组 · 历史脸 · 一批会话）：那台判的一生 ＋ 它住的那一处（`host::Housing::of`，
    /// 判不出 ⇒ `None`）⇒ 与标签页那张脸同一个判法的整份脸，句柄跟着「看它的终端」走。
    fn listed(life: &WireLife, c: Option<&SessionContainer>) -> Self;
    /// 带上这条会话跑在哪个号下（`account`，宣告时判的那一个）。
    fn under(self, account: Option<String>) -> Self;
    /// 带上 pidfile 说的接进去有没有意义（`attachable`，宣告时读的那一格）：`Some(false)` ⇒ 在终端里打开 · 接进去看它的终端都不能；
    /// 拉它的外部窗口照旧；没说 ⇒ 照原样。
    fn attachable(self, attachable: Option<bool>) -> Self;
    /// 带上它住的那个终端的句柄（容器那一格，宣告时判的）：「看它的终端」接的就是它；容器不带句柄 ⇒ 缺。
    fn housed_in(self, c: Option<&SessionContainer>) -> Self;
    /// 带上那台照记录写好的状态一句（填 `line` · `clock` · `peek` · `needs` 四格，只经这一口）；`None` ⇒ 照原样（那一态的那一句）。
    /// `needs` 只在换完点后点在等人时留（脸带它 ⇒ 点在等人）。
    /// 那一句说在等的界面答得了（`asks`）⇒ 照 [`SessionFaceExt::asking`] 换点。
    fn saying(self, said: Option<StateLine>) -> Self;
    /// **换上待答请求那一颗点的唯一一口**：在等人、`answerable`（那一份界面答得了，判好的结果：配好的 `needs.ask` 在，
    /// 或 [`answerable`]）⇒ 点 [`SessionDot::Asks`]、名字「待答请求」，拿名字当字的那几格（悬停 · 那一句 · 停一轮的理由）跟着换；否则照原样。
    /// 不经状态一句造脸的那几处（历史行 · 终端板）也只经这里。
    fn asking(self, answerable: bool) -> Self;
    /// 带上这条会话上一条请求怎么收的场（`ask_end` 那一格只经这一口；观测层照控制面登记表交来的读法 `needs_changed::ended_of` 取）；`None` ⇒ 不上线。
    fn ended(self, end: Option<AskEnd>) -> Self;
}

/// 挂着的那一条（这条会话最早挂上的）界面答不答得了：只读 [`crate::agents::asks::Asked::manual`] 那一判的结果，不另判。没挂 ⇒ 否。
pub fn answerable(hung: Option<&crate::agents::asks::Asked>) -> bool {
    hung.is_some_and(|a| a.manual().is_none())
}

/// 一条活会话此刻的状态一句（那台照记录写好的、经 [`SessionFaceExt::saying`] 填进脸上 `line` · `clock` · `peek` · `needs` 那四格）：
/// 定格的字（不带时长）· 会走的那一截 · 悬停句。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateLine {
    pub text: Words,
    pub clock: Option<cmd_wire::frame::Clock>,
    pub peek: Option<Words>,
    /// 在等人时配上的那一份（[`crate::observe::recognize::facts::line_of`] 一处给：在等人 ⇒ 配上的那一份，别的态 ⇒ 无）；经 [`SessionFaceExt::saying`] 抄进脸上 `needs`。
    pub needs: Option<cmd_wire::sessions::asks::needs::Needs>,
}

impl StateLine {
    /// 在等的那一份界面答得了（配好的 `needs.ask` 在）⇒ 脸上的点是待答请求；否则不动点。只从 `needs` 推，不另存一格。
    pub fn asks(&self) -> bool {
        self.needs.as_ref().is_some_and(|n| n.ask().is_some())
    }
}

fn no(why: Words) -> Allow {
    Allow::No { why }
}

/// 看它的终端：在看的这一端接进它住的那个终端（句柄由 [`SessionFaceExt::housed_in`] 补）。
fn view_attach() -> CanView {
    CanView::Yes {
        said: Words(copy_core::copy_text("beTerminal.go.here", &[])),
        open: TermOpen::Attach { terminal: None },
    }
}

/// 看它的终端：终端已经不在 ⇒ 先恢复再在这一端开。
fn view_resume() -> CanView {
    CanView::Yes {
        said: Words(copy_core::copy_text("beTerminal.go.resume", &[])),
        open: TermOpen::Resume,
    }
}

/// 没有终端可接：不在 tmux 或托管终端里。
fn no_host() -> Words {
    Words(copy_core::copy_text("beTerminal.why.noHost", &[]))
}

/// 接不进去的那一句（[`terminal_of`] 说不能的那两形）：不在任何宿主里 ⇒ 没有终端；住哪说不清 ⇒ 照实说说不清，不说「不在」。
fn no_terminal(host: Option<Housed>) -> Words {
    match host {
        None => Words(copy_core::copy_text("beTerminal.why.unclear", &[])),
        Some(_) => no_host(),
    }
}

/// 看不了它的终端：那一句。
fn view_no(why: &Words) -> CanView {
    CanView::No { why: why.clone() }
}

/// 说得了：框里那一句占位（文案表那一条）。
fn say_yes(hint: String) -> CanSay {
    CanSay::Yes { hint: Words(hint) }
}

impl SessionFaceExt for SessionFace {
    fn saying(mut self, said: Option<StateLine>) -> Self {
        if let Some(s) = said {
            let answerable = s.asks();
            self.line = s.text;
            self.clock = s.clock;
            self.peek = s.peek;
            let mut face = self.asking(answerable);
            // 不变式：脸带在等的那一份 ⇒ 点在等人。
            let waiting = face.dot.waits_for_human();
            face.needs = s.needs.filter(|_| waiting);
            return face;
        }
        self
    }

    fn ended(mut self, end: Option<AskEnd>) -> Self {
        self.ask_end = end;
        self
    }

    fn asking(mut self, answerable: bool) -> Self {
        // 在等人、这一份界面答得了 ⇒ 待答请求：点与名字换掉，拿名字当理由的那几格跟着换（色 · 序 · 能不能换模型同需手动）。
        if answerable && self.dot == SessionDot::NeedsYou {
            let was = std::mem::replace(
                &mut self.name,
                Words(copy_core::copy_text("needs.asks.title", &[])),
            );
            self.dot = SessionDot::Asks;
            if self.tip == was {
                self.tip = self.name.clone();
            }
            // 那一句本来就是名字（历史行 · 终端板不经状态一句）⇒ 跟着换；经状态一句的（「等批准 · 4 分钟」）照旧。
            if self.line == was {
                self.line = self.name.clone();
            }
            if self.can.stop == (Allow::No { why: was }) {
                self.can.stop = no(self.name.clone());
            }
        }
        self
    }

    fn under(mut self, account: Option<String>) -> Self {
        self.account = account;
        self
    }

    fn attachable(mut self, attachable: Option<bool>) -> Self {
        if attachable == Some(false) {
            let why = Words(copy_core::copy_text("sessionState.unattachable.why", &[]));
            if self.can.attach == Allow::Yes {
                self.can.attach = no(why.clone());
            }
            if matches!(
                self.can.view,
                CanView::Yes {
                    open: TermOpen::Attach { .. },
                    ..
                }
            ) {
                self.can.view = CanView::No { why };
            }
        }
        self
    }

    fn housed_in(mut self, c: Option<&SessionContainer>) -> Self {
        let handle = match c {
            Some(SessionContainer::Tmux { terminal } | SessionContainer::Managed { terminal }) => {
                terminal.clone()
            }
            _ => None,
        };
        if let CanView::Yes {
            open: TermOpen::Attach { terminal },
            ..
        } = &mut self.can.view
        {
            terminal.clone_from(&handle);
        }
        self
    }

    fn of(life: Life) -> Self {
        of(life)
    }

    /// 照一生 ＋ 名单里它住的那一处造，与标签页那张脸同一个判法（[`Life::of_wire`] ⇒ [`of`] ⇒ 带上句柄）。
    fn listed(life: &WireLife, c: Option<&SessionContainer>) -> Self {
        of(Life::of_wire(life, c)).housed_in(c)
    }
}

/// [`SessionFaceExt::of`] 的本体。
fn of(life: Life) -> SessionFace {
    let running = || Words(copy_core::copy_text("backend.status.connected", &[]));
    let ended_why = |name: &Words| {
        Words(copy_core::copy_text(
            "tabBatch.why.ended",
            &[("ended", &name.0)],
        ))
    };
    match life {
        Life::Live { activity, host } => live_face(activity, host, false),
        Life::Reading { host } => live_face(None, host, true),
        Life::Reconnectable => {
            let tip = Words(copy_core::copy_text(
                "sessionState.reconnectable.tooltip",
                &[],
            ));
            SessionFace {
                dot: SessionDot::Exited,
                life: WireLife::Reconnectable,
                settled: false,
                name: Words(copy_core::copy_text("sessionState.reconnectable.name", &[])),
                line: tip.clone(),
                tip: tip.clone(),
                tone: Tone::Plain,
                order: 4,
                account: None,
                needs: None,
                ask_end: None,
                sent_at: None,
                machine: None,
                clock: None,
                peek: None,
                can: SessionCan {
                    close: CanClose::No { why: running() },
                    resume: no(running()),
                    // tmux 会话还在：拉得了连着它的那个窗口、接得进去、看得了。
                    front: Allow::Yes,
                    attach: Allow::Yes,
                    view: view_attach(),
                    reattach: Allow::Yes,
                    // 离开「活」两样都能换：记在注解上、下次恢复用上（没有终端也收）。
                    model: Allow::Yes,
                    permission: Allow::Yes,
                    stop: no(tip.clone()),
                    // 程序退了、tmux 会话还在：结束的是那个 tmux 会话。
                    end: Allow::Yes,
                    // 程序退了：先接回（tmux 会话还在），再说。
                    say: CanSay::No { why: tip.clone() },
                },
            }
        }
        Life::Ended | Life::Gone => {
            let gone = life == Life::Gone;
            let (dot, name, tip) = if gone {
                (
                    SessionDot::Gone,
                    Words(copy_core::copy_text("sessionState.gone.name", &[])),
                    Words(copy_core::copy_text("sessionState.gone.tooltip", &[])),
                )
            } else {
                (
                    SessionDot::Ended,
                    Words(copy_core::copy_text("sessionState.ended.name", &[])),
                    Words(copy_core::copy_text("sessionState.ended.tooltip", &[])),
                )
            };
            let why = ended_why(&name);
            SessionFace {
                dot,
                life: if gone {
                    WireLife::Gone
                } else {
                    WireLife::Ended { by: None }
                },
                settled: true,
                line: tip.clone(),
                account: None,
                needs: None,
                ask_end: None,
                sent_at: None,
                machine: None,
                clock: None,
                peek: None,
                can: SessionCan {
                    close: CanClose::Quiet,
                    resume: if gone { no(tip.clone()) } else { Allow::Yes },
                    // 已结束：没有窗口可拉、没有终端可接；看它的终端 ⇒ 先恢复再在这一端开；记录已不在 ⇒ 恢复不了（同恢复那一句）。
                    front: no(why.clone()),
                    attach: no(why.clone()),
                    view: if gone { view_no(&tip) } else { view_resume() },
                    reattach: no(why.clone()),
                    stop: no(why.clone()),
                    end: no(why),
                    // 已结束：记在注解上、下次恢复用上；记录已不在 ⇒ 恢复不了，换了也用不上（同恢复那一句）。
                    model: if gone { no(tip.clone()) } else { Allow::Yes },
                    permission: if gone { no(tip.clone()) } else { Allow::Yes },
                    // 已结束：发一句 ＝ 先恢复再把这句交进它的队；记录已不在 ⇒ 恢复不了。
                    say: if gone {
                        CanSay::No { why: tip.clone() }
                    } else {
                        say_yes(copy_core::copy_text("composer.input.ended", &[]))
                    },
                },
                name,
                tip,
                tone: Tone::Plain,
                order: 5,
            }
        }
        Life::Unclear => {
            let name = Words(copy_core::copy_text("runs.state.unknown", &[]));
            SessionFace {
                dot: SessionDot::Unknown,
                life: WireLife::Unclear,
                settled: false,
                tip: name.clone(),
                line: name.clone(),
                tone: Tone::Plain,
                order: 3,
                account: None,
                needs: None,
                ask_end: None,
                sent_at: None,
                machine: None,
                clock: None,
                peek: None,
                can: SessionCan {
                    close: CanClose::No { why: name.clone() },
                    resume: no(Words(copy_core::copy_text(
                        "sessionState.unseen.noResume",
                        &[],
                    ))),
                    front: no(name.clone()),
                    attach: no(name.clone()),
                    view: view_no(&name),
                    reattach: no(name.clone()),
                    model: no(name.clone()),
                    permission: no(name.clone()),
                    stop: no(name.clone()),
                    end: no(name.clone()),
                    say: CanSay::No { why: name.clone() },
                },
                name,
            }
        }
    }
}

/// 有没有终端可接进去（在终端里打开 · 看它的终端）：住在 tmux · 托管终端里 ⇒ 有；别的都没有。
///
/// 住处只认挂着这个 sid 的那个标：清单那一路问名单（`host::housed`，问的那一刻现读）；标签页那一路是宣告那一刻打标的结局
/// （打上了才有容器，写上的就是名单读的那个标）。接回（`session-open look`）认的也是名单里挂着它的那一行（`session_batch::carriers`）。
/// 住哪说不清（没打上标：没控制终端 · 不是窗格前台的那一个 · 环境读不到 · tmux 不认那个窗格 · tmux 报错 · 托管终端写不上）⇒ 不给接。
/// 标签页那张脸的容器宣告后不再改：宣告之后标被同一终端里后起的会话顶掉，这一格照旧说接得进（接回那一下照实回不在）。
fn terminal_of(host: Option<Housed>) -> bool {
    matches!(host, Some(Housed::In(_)))
}

/// 进程在的那几段（`reading` ＝ 记录还没读完、此刻在干什么只有记录说）。
fn live_face(
    activity: Option<SessionActivity>,
    host: Option<Housed>,
    reading: bool,
) -> SessionFace {
    let running = || Words(copy_core::copy_text("backend.status.connected", &[]));
    let (dot, key, tone, order) = match activity {
        Some(SessionActivity::NeedsYou) => (
            SessionDot::NeedsYou,
            Words(copy_core::copy_text("beSession.needs.unknown", &[])),
            Tone::Need,
            0,
        ),
        Some(SessionActivity::Working) => (
            SessionDot::Running,
            Words(copy_core::copy_text("backend.status.connected", &[])),
            Tone::Now,
            1,
        ),
        Some(SessionActivity::BackgroundWork) => (
            SessionDot::Background,
            Words(copy_core::copy_text(
                "beSession.activity.backgroundWork",
                &[],
            )),
            Tone::Busy,
            2,
        ),
        Some(SessionActivity::Idle) => (
            SessionDot::Idle,
            Words(copy_core::copy_text("beSession.activity.idle", &[])),
            Tone::Plain,
            3,
        ),
        // 判不出就照实说「状态不明」，不说一句没判出来的「运行中」；序与闲着同一档。
        None if reading => (
            SessionDot::Idle,
            Words(copy_core::copy_text("beSession.activity.reading", &[])),
            Tone::Plain,
            3,
        ),
        None => (
            SessionDot::Idle,
            Words(copy_core::copy_text("runs.state.unknown", &[])),
            Tone::Plain,
            3,
        ),
    };
    let name = key;
    let tip = match host {
        Some(Housed::In(TerminalHost::Tmux)) => Words(copy_core::copy_text(
            "sessionState.liveAttachable.tooltip",
            &[],
        )),
        Some(Housed::In(TerminalHost::Managed) | Housed::Bare) => Words(copy_core::copy_text(
            "sessionState.liveResumable.tooltip",
            &[],
        )),
        None => name.clone(),
    };
    // 在等人 ⇒ 都不能换（按键 · 送的那一行会落进那个框里）；一轮在跑 ⇒ 模型不能（排成下一条消息）、权限档能；其余都能。
    let (model, permission) = match activity {
        Some(SessionActivity::NeedsYou) => (
            no(Words(copy_core::copy_text(
                "beSessionSwitch.why.waiting",
                &[],
            ))),
            no(Words(copy_core::copy_text(
                "beSessionSwitch.why.waiting",
                &[],
            ))),
        ),
        Some(SessionActivity::Working) => (
            no(Words(copy_core::copy_text(
                "beSessionSwitch.why.running",
                &[],
            ))),
            Allow::Yes,
        ),
        _ => (Allow::Yes, Allow::Yes),
    };
    // 一轮在跑 ⇒ 停得下（送 Esc）；别的时候没有在跑的一轮可停，理由就是此刻在干什么那一句。
    let stop = match activity {
        Some(SessionActivity::Working) => Allow::Yes,
        _ => no(name.clone()),
    };
    SessionFace {
        dot,
        life: WireLife::Live { activity },
        settled: false,
        line: name.clone(),
        name,
        tip,
        tone,
        order,
        account: None,
        needs: None,
        ask_end: None,
        sent_at: None,
        machine: None,
        clock: None,
        peek: None,
        can: SessionCan {
            close: CanClose::No { why: running() },
            resume: no(running()),
            // 拉前：哪种宿主都有一个显示它的终端窗口可找（tmux 的客户端 · 附着上托管终端的那一扇 · 它自己挂着的那个终端）。
            front: Allow::Yes,
            // 在终端里打开 · 看它的终端：有终端可接（[`terminal_of`]）⇒ 接得进去；没有 ⇒ 照实说为什么。
            attach: if terminal_of(host) {
                Allow::Yes
            } else {
                no(no_terminal(host))
            },
            view: if terminal_of(host) {
                view_attach()
            } else {
                view_no(&no_terminal(host))
            },
            reattach: no(running()),
            model,
            permission,
            stop,
            // 不在任何宿主里（非 cc-monitor 起的）⇒ 没有终端可结束；住哪判不了 ⇒ 交了由那台认。
            end: match host {
                Some(Housed::Bare) => {
                    no(Words(copy_core::copy_text("terminal.empty.notOurs", &[])))
                }
                _ => Allow::Yes,
            },
            // 不在任何宿主里（非 cc-monitor 起的）⇒ 投不进去；住哪判不了 ⇒ 交了由那台说。
            say: match host {
                Some(Housed::Bare) => CanSay::No {
                    why: Words(copy_core::copy_text("terminal.empty.notOurs", &[])),
                },
                _ => say_yes(copy_core::copy_text("chat.input.placeholder", &[])),
            },
        },
    }
}

/// **这条会话叫什么那两格的唯一构造口**（[`NameFace`]）：`label` ＝ 历史那一层的 `search_rules::session_label`（与历史清单 · 全文搜索同一个函数）；
/// `title` ＝ 写好的整行标题（`search_rules::session_line`）。
pub trait NameFaceExt: Sized {
    fn of_parts(label: String, title: String) -> Self;
}

impl NameFaceExt for NameFace {
    /// 已经算好的那两格（只由 `history::search_rules::name_face` 调）。
    fn of_parts(label: String, title: String) -> Self {
        NameFace {
            label: Words(label),
            title: Words(title),
        }
    }
}

/// 分页的那几条帧命令（`history-index` · `-user-inputs` · `-turns` · `-branch`）一条应答至多多少字节，`session_branch` 一帧同此。
///
/// 一条应答就是那台流上的一整行，写它的时候那台别的会话的实时帧都在后面等（写出方向写完一页就先让实时帧走，`stream/writer.rs::writer_task`）
/// ⇒ 页越大，实时行被挡得越久；页越小，往返越多。取 1 MiB：同 `history-read` 一页、同远端链路的窗口；
/// 一份 394 MB 的合成记录冷开一趟分页那四条共 19 页（256 KiB 要 71 页，远端每页一个往返）。
pub const REPLY_PAGE_BYTES: cap_core::Cap = cap_core::Cap {
    bytes: 1 << 20,
    over: cap_core::Over::Chunk,
};

/// hello 回显哪几格宿主交来的环境（[`Frame::Hello`] 的 `host_env`）。**名单只有这两格** —— 中转端口 ·
/// 家（`CCM_DATA_DIR`，只有隔离跑才交），都是本机 monitor 起常驻后端时交的（monitor 那一侧 `local_backend_host::HANDED_ENVS`，
/// 两向对拍）。监听口的钥匙文件路径不在这里。
pub const HOST_ECHO_ENVS: [&str; 2] = [child_env::RELAY_PORT, relay_route_core::DATA_DIR_ENV];

/// 按 [`HOST_ECHO_ENVS`] 从环境里取回显的那几格（没被交 / 空串的那一格不回显）。**纯函数**：环境由调用方给。
pub fn host_env_from(
    get: impl Fn(&str) -> Option<String>,
) -> std::collections::BTreeMap<String, String> {
    HOST_ECHO_ENVS
        .iter()
        .filter_map(|name| {
            let v = get(name).filter(|v| !v.is_empty())?;
            Some((name.to_string(), v))
        })
        .collect()
}

/// 活卡那几样（[`Frame::LiveCard`] 的体）：线上形住 `cmd-wire::live`。
pub use cmd_wire::live::{LiveBlock, LiveCard, LiveOp, LivePhase, LiveWhy};

/// 一段上游流怎么收场的（流归位交给活卡的那一格）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapEnd {
    /// 上游把响应说完了（转发正常收尾）。
    Done,
    /// 转发以错误收尾：下游走了（claude 被 Esc 打断）· 上游断了 · 写不动。
    Broken,
}

/// 造帧的那几处（写字的那几种帧只经这里造）。
pub trait FrameMake {
    /// 成功、不带数据的那一种应答。
    fn ok(id: &str) -> Self;

    /// `changed` 帧（只此一处装进帧）：发端造好那个主题那一臂；体序列化后超了主题表那一格的上限 ⇒ 不带（客户端重问）。
    fn changed(c: Changed) -> Self;

    /// 离开「活」的那一帧（[`Life::Reconnectable`] · [`Life::Ended`] · [`Life::Gone`]；只此一处造这一帧）：
    /// `by` ＝ 顶替它的那条会话（只在已结束时作数）；`account` 是宣告时判的那个号（脸上带着）。
    fn session_left(sid: String, life: Life, by: Option<String>, account: Option<String>) -> Self;

    /// `overflow` 帧：这条连接拥塞丢了约 `lines` 行 · 会话状态要不要（已）重新对齐，写成那一句。
    fn overflow(lines: u64, realigned: bool) -> Self;

    /// 失败应答：那一份失败（[`crate::wire::detail::Failed`]，CLI 面的信封出自同一份）装进 `reply`。
    fn failed(id: String, f: crate::wire::detail::Failed) -> Self;

    /// 硬臂那几条命令（帧面硬臂 `How::Frame`：终端订阅）就地被拒：整份那一份（码 · 那一句 · 原话），详情里带命令名（同处理器回的失败）。
    fn refused(id: &str, cmd: &str, f: crate::common::said::Said) -> Self;

    /// 协议级失败（还没落到哪条命令上：认不出 · 读不懂 · 收场中）：整份那一份，详情里没有命令那一项。
    fn err(id: &str, f: crate::common::said::Said) -> Self;
}

impl<R> FrameMake for cmd_wire::frame::Frame<R> {
    fn ok(id: &str) -> Self {
        Self::Reply(Reply {
            id: id.to_string(),
            ok: true,
            code: None,
            said: None,
            detail: None,
            data: None,
            body: None,
        })
    }

    fn changed(mut c: Changed) -> Self {
        use cmd_wire::frame::Frame;
        let cap = c.topic().spec().body_cap;
        cap_body(&mut c, cap);
        Frame::Changed(c)
    }

    fn overflow(lines: u64, realigned: bool) -> Self {
        let n = lines.to_string();
        let said = match (realigned, lines) {
            (false, _) => copy_core::copy_text("beStream.overflow.lines", &[("n", &n)]),
            (true, 0) => copy_core::copy_text("beStream.overflow.realigned", &[]),
            (true, _) => copy_core::copy_text("beStream.overflow.realignedLines", &[("n", &n)]),
        };
        Self::Overflow(Overflow { said: Words(said) })
    }

    fn session_left(sid: String, life: Life, by: Option<String>, account: Option<String>) -> Self {
        let mut face = SessionFace::of(life).under(account);
        if let WireLife::Ended { by: b } = &mut face.life {
            *b = by;
        }
        Self::SessionLeft(SessionLeft { sid, face })
    }

    fn failed(id: String, f: crate::wire::detail::Failed) -> Self {
        Self::Reply(Reply::refused(id, f))
    }

    fn refused(id: &str, cmd: &str, f: crate::common::said::Said) -> Self {
        let code = cmd_wire::failed::Failed::code_or_fallback(f.code.clone());
        Self::failed(
            id.to_string(),
            crate::wire::detail::failed_said(Some(cmd), &code, f),
        )
    }

    fn err(id: &str, f: crate::common::said::Said) -> Self {
        let code = cmd_wire::failed::Failed::code_or_fallback(f.code.clone());
        Self::failed(
            id.to_string(),
            crate::wire::detail::failed_said(None, &code, f),
        )
    }
}

/// 同一个主题 · 同一个 `key`、不带 `rev` 与体的那一臂（断线之后补报「这一样变过」、发端只知道变了的那几帧：客户端重问）。
/// 主题带 `key` 而没给 ⇒ `None`。
pub fn bare_changed(topic: Topic, key: Option<String>) -> Option<Changed> {
    Some(match topic {
        Topic::Accounts => Changed::Accounts {},
        Topic::Profiles => Changed::Profiles {},
        Topic::Quota => Changed::Quota { body: None },
        Topic::Rotation => Changed::Rotation { key: key? },
        Topic::RotationStrategies => Changed::RotationStrategies { body: None },
        Topic::Plan => Changed::Plan {
            key: key?,
            rev: None,
            body: None,
        },
        Topic::Tasks => Changed::Tasks {
            key: key?,
            body: None,
        },
        Topic::Needs => Changed::Needs { key },
        Topic::Login => Changed::Login {
            key: key?,
            body: None,
        },
        Topic::Machines => Changed::Machines {},
        Topic::Machine => Changed::Machine {
            key: key?,
            body: None,
        },
        Topic::Empty => Changed::Empty { body: None },
        Topic::SessionHidden => Changed::SessionHidden {
            key: key?,
            body: None,
        },
        Topic::FilesDir => Changed::FilesDir { key: key? },
        Topic::HistoryList => Changed::HistoryList {},
        Topic::Groups => Changed::Groups {},
        Topic::SessionQueue => Changed::SessionQueue {
            key: key?,
            body: None,
        },
        Topic::Attach => Changed::Attach {
            key: key?,
            body: None,
        },
        Topic::Outbox => Changed::Outbox {
            key: key?,
            body: None,
        },
        Topic::Screens => Changed::Screens {},
        Topic::Translate => Changed::Translate {
            key: key?,
            body: None,
        },
    })
}

/// 体序列化后超了 `cap` 字节 ⇒ 去掉体（客户端重问）。推出去那一下（[`FrameMake::changed`]）照主题表的上限调它。
fn cap_body(c: &mut Changed, cap: usize) {
    fn cap_one<B: serde::Serialize>(b: &mut Option<B>, cap: usize) {
        if b.as_ref()
            .is_some_and(|v| serde_json::to_vec(v).map_or(true, |t| t.len() > cap))
        {
            *b = None;
        }
    }
    match c {
        Changed::Quota { body } => cap_one(body, cap),
        Changed::RotationStrategies { body } => cap_one(body, cap),
        Changed::Plan { body, .. } => cap_one(body, cap),
        Changed::Tasks { body, .. } => cap_one(body, cap),
        Changed::Login { body, .. } => cap_one(body, cap),
        Changed::Machine { body, .. } => cap_one(body, cap),
        Changed::Empty { body } => cap_one(body, cap),
        Changed::SessionHidden { body, .. } => cap_one(body, cap),
        Changed::SessionQueue { body, .. } => cap_one(body, cap),
        Changed::Attach { body, .. } => cap_one(body, cap),
        Changed::Outbox { body, .. } => cap_one(body, cap),
        Changed::Translate { body, .. } => cap_one(body, cap),
        _ => {}
    }
}

/// 帧上的规矩：丢了能不能恢复 · 是不是某个会话的整行内容 · 主线外清单分页（推出去那一下写钟面在 [`FrameExit`]）。
pub trait FrameRules: Sized {
    /// **丢了还能不能恢复**：出方向那条大通道按帧种分「丢了别处还在」与「丢了就没了」（应答走独立通道、阻塞背压，不在此列）。
    /// 拿不准的一律按不可恢复算（错判成可恢复 ＝ 静默丢数据；错判成不可恢复 ＝ 多一次就地重报）。
    /// ⚠ **穷尽 `match`，不许 `_ =>`** —— 新增帧种时编译期就被逼着表态。
    fn loss_is_recoverable(&self) -> bool;

    /// 这一帧是不是**某个会话的整行内容**（回那个会话的 id）：流只发要看的会话（`stream-watch`），
    /// 不在这条流的名单里的会话，这几种帧不上流；别的（宣告 · 状态 · 轮次边沿 · 去向 · 文件重读 / 不在了 · 推送 …）照发。
    ///
    /// 穷尽 `match`，同 [`Self::loss_is_recoverable`]：新增帧种时编译期就得表态。
    fn content_of(&self) -> Option<&str>;

    /// 一份主线外清单（`off` ＋ 分好的段 `runs`）「前 `at` 条照旧，其后是 `off[at..]`」切成几帧 `session_branch`
    /// （每帧至多 `REPLY_PAGE_BYTES` 字节，一条单独超了 ⇒ 那一帧只有它）；每帧带段首落在它里面的段。
    /// `at` 由调用方给成段首（[`run_head`]）；客户端手上已是整份（交回的条数就是全长、摘要对得上）⇒ 全长，段也照旧。
    /// 后面没有了（`at` 就是全长）也发一帧空的：它说「清单到第 `at` 条为止」。
    fn branch_pages(
        sid: &str,
        path: &str,
        off: &[String],
        runs: &[Range<usize>],
        at: usize,
    ) -> Vec<Self>;
}

/// 帧的出口：后端里传的帧 ⇒ 线上那一形（只此一处交出 [`WireFrame`]）。
pub trait FrameExit {
    /// **推出去那一下**按这条流看的那一台的时区写钟面，交出线上那一形（`stream/writer.rs::writer_task` 对每一帧调它；
    /// 应答在答的那一下已按请求的 `tz` 写好，它里面没有带钟面的那几种帧）：
    /// `line.record` 照 [`crate::stamp::RecordExt::stamp`] 写（钟面 · 重试那一行），只给后端看的那几格就此丢掉；
    /// `session_runs.runs[].startedText`；会话三帧（`session_added` · `session_status` · `session_left`）的脸盖上此刻（`sentAt`，[`FrameExit::stamp_at`]）；
    /// 别的帧原样搬过去。产这些帧的那几层不写钟面（同一份状态可能推给几个时区不同的看的人）。
    fn stamp(self, tz: &crate::common::time::Tz) -> WireFrame
    where
        Self: Sized,
    {
        self.stamp_at(tz, crate::common::time::now_ms())
    }
    /// 同 [`FrameExit::stamp`]，写出那一刻由调用方给（判据造钟）。
    fn stamp_at(self, tz: &crate::common::time::Tz, sent_at: u64) -> WireFrame;
}

impl<R: serde::Serialize> FrameRules for cmd_wire::frame::Frame<R> {
    fn loss_is_recoverable(&self) -> bool {
        use cmd_wire::frame::Frame;
        match self {
            // 内容帧：行确实还在远端 jsonl 里，重开会话/重读就补上。
            Frame::Line(_) => true,

            // ↓ 以下都是「丢了别处没有」或「拿不准」，一律按不可恢复算。
            //
            // 一次差分的结果，别处不存在 —— 这三个正是 B-3 的正题。
            Frame::SessionAdded(_) => false,
            // 一次性的「读完了、从第几行起」：没有「下一次必然重发」⇒ 丢了客户端不知道从哪接、也不拉快照。
            Frame::SessionPrimed(_) => false,
            // 账本的成品：一次裁决的结果，别处没有 ⇒ 不可恢复。
            Frame::SessionLeft(_) => false,
            // 状态变迁；没有「下一次必然重发」的保证 ⇒ 保守。
            Frame::SessionStatus(_) => false,
            // 握手帧丢了这条连接就没有身份了。
            Frame::Hello(_) => false,
            // 它自己就是「丢了东西」的信号，丢了它等于连丢失都没人知道。
            Frame::Overflow(_) => false,
            // ⚠ 这两个**根本不走出方向那条通道**（应答走 `REPLY_CHANNEL_CAPACITY` 那条独立小通道，
            //   且是阻塞 `send().await`）。列在这里**只为穷尽** —— 真走到这条路上说明接线错了，
            //   按不可恢复算是保守的那一侧。
            Frame::Reply(_) => false,
            Frame::Cancelled(_) => false,
            // 「X 变了」：按主题表答。可丢的那几样在盘上（重问随时拿得到）、走 tap 那条；
            //   不可丢的（账号清单 · 配置文件 · 任务清单）是一次变化的通知，没有「下一次必然重发」⇒ 丢了那台在重报里再发一帧（不带体），客户端重问。
            Frame::Changed(c) => c.topic().spec().lossy,
            // 一次性的标记，没有「下一次必然重发」⇒ 丢了客户端就一直停在「说不清」
            //   （保守的那一侧：不会把一条说不清的会话说成已结束）。按不可恢复算，那台就地重报一次。
            Frame::SessionsReplayed(_) => false,
            // 一次性的出声，没有「下一次必然重发」⇒ 丢了那个 tab 就不说那句话（内容本身照旧对：游标已按它处置）。
            Frame::SessionFileGone(_) => false,
            Frame::SessionFileReread(_) => false,
            // 测试连接的进度 / 结局：丢了结局那一帧，看的人永远等下去；走应答通道（阻塞发送，不走会丢帧的那条）。
            Frame::Probe(_) => false,
            // 一组的进度：只是快照（结局在应答里），但走应答通道、不丢。
            Frame::FilesBatch(_) => false,
            // SSE 只保快：它说的事 jsonl 那一侧都有（落盘保对），丢了由位置号 `n` 原位说出来。
            // ⚠ 它**不走**出方向那条通道（走 tap 自己那条），列在这里只为穷尽。
            Frame::LiveCard(_) => true,
            // 整份快照：丢了那台就地重报时再给一份（重报里有在看的会话的运行表）。
            Frame::SessionRuns(_) => false,
            // 只发变了的那一截：丢了那一帧，那条连接手上的清单就对不上 —— 发帧那一层记下（`FrameSink`），下一次给它整份。
            Frame::SessionBranch(_) => false,
            // 终端实时预览：丢了在途那一帧，客户端等不到它就不回执，订阅停住；也走应答通道。
            Frame::TerminalScreen(_) => false,
            Frame::TerminalFollowEnd(_) => false,
            // 别台那条流上的事：丢一行那台那条连接就对不上了 —— 发帧那一层记下（`FrameSink`），下一帧之前补那台一格 `gap`。
            Frame::Relayed(_) => false,
            // 本机那一台的会话成品：丢了那条连接手上那一份就对不上 —— 发帧那一层记下（`FrameSink`），下一帧之前补一份整本。
            Frame::SessionSeats(_) => false,
            // 活卡成品：同 `live_card`，不走出方向那条通道（tap 那一路现折现交），列在这里只为穷尽。
            Frame::LiveNow(_) => true,
            // 这条连接的未读：别处没有 ⇒ 丢了照「要重新对齐」，重报那一份里带此刻的（`report_to`）。
            Frame::SessionUnread(_) => false,
        }
    }

    fn content_of(&self) -> Option<&str> {
        match self {
            Self::Line(cmd_wire::frame::Line { session_id, .. }) => Some(session_id),
            Self::SessionRuns(SessionRuns { sid, .. }) => Some(sid),
            Self::SessionBranch(SessionBranch { sid, .. }) => Some(sid),
            Self::LiveCard(l) => Some(&l.sid),
            Self::Hello(_)
            | Self::SessionAdded(_)
            | Self::SessionPrimed(_)
            | Self::SessionStatus(_)
            | Self::SessionLeft(_)
            | Self::Overflow(_)
            | Self::Reply(_)
            | Self::Cancelled(_)
            | Self::Changed(_)
            | Self::SessionsReplayed(_)
            | Self::SessionFileGone(_)
            | Self::SessionFileReread(_)
            | Self::Probe(_)
            | Self::FilesBatch(_)
            | Self::TerminalScreen(_)
            | Self::TerminalFollowEnd(_)
            | Self::Relayed(_)
            | Self::SessionSeats(_)
            | Self::LiveNow(_)
            | Self::SessionUnread(_) => None,
        }
    }

    fn branch_pages(
        sid: &str,
        path: &str,
        off: &[String],
        runs: &[Range<usize>],
        at: usize,
    ) -> Vec<Self> {
        let at = at.min(off.len());
        // 摘要沿清单一趟滚过去：第 k 帧的 `sum` ＝ 到它末尾为止那一截的摘要。
        let mut sum = BranchSum::default();
        off[..at].iter().for_each(|id| sum.push(id));
        let page = |at: usize, end: usize, sum: String| {
            Self::SessionBranch(SessionBranch {
                sid: sid.to_string(),
                path: path.to_string(),
                at: at as u64,
                off: off[at..end].to_vec(),
                runs: branch_runs(runs, at..end),
                sum,
            })
        };
        let fixed = serde_json::to_vec(&page(0, 0, BranchSum::default().hex()))
            .map_or(0, |b| b.len())
            + 2 * u64::MAX.to_string().len();
        let room = REPLY_PAGE_BYTES.as_len().saturating_sub(fixed);
        let heads: HashMap<usize, usize> = runs.iter().map(|r| (r.start, r.len())).collect();
        let mut out = Vec::new();
        let mut start = at;
        loop {
            let mut used = 0;
            let mut end = start;
            while end < off.len() {
                let c = serde_json::to_vec(&off[end]).map_or(0, |b| b.len())
                    + 1
                    + heads.get(&end).map_or(0, |&n| run_bytes(end, n));
                if end > start && used + c > room {
                    break;
                }
                used += c;
                sum.push(&off[end]);
                end += 1;
            }
            out.push(page(start, end, sum.hex()));
            if end >= off.len() {
                return out;
            }
            start = end;
        }
    }
}

impl FrameExit for Frame {
    fn stamp_at(self, tz: &crate::common::time::Tz, sent_at: u64) -> WireFrame {
        use cmd_wire::frame::Frame as F;
        // 穷尽 `match`：新增帧种时编译期就得表态（带不带钟面 · 记录那一格怎么换）。
        match self {
            F::Line(l) => F::Line(cmd_wire::frame::Line {
                session_id: l.session_id,
                path: l.path,
                seq: l.seq,
                record: l.record.map(|r| r.stamp(tz)),
                cwd: l.cwd,
                byte_offset: l.byte_offset,
                rid: l.rid,
                cells: l.cells,
            }),
            F::SessionRuns(mut s) => {
                for r in &mut s.runs {
                    r.started_text = r.started_ms.map(|ms| {
                        let hm =
                            crate::common::time::ms_hm(i64::try_from(ms).unwrap_or(i64::MAX), tz);
                        copy_core::copy_text("agentWindow.facts.started", &[("time", &hm)])
                    });
                }
                s.sent_at = Some(sent_at);
                F::SessionRuns(s)
            }
            F::Hello(x) => F::Hello(x),
            F::SessionAdded(mut x) => {
                x.face.sent_at = Some(sent_at);
                F::SessionAdded(x)
            }
            F::SessionPrimed(x) => F::SessionPrimed(x),
            F::SessionStatus(mut x) => {
                x.face.sent_at = Some(sent_at);
                F::SessionStatus(x)
            }
            F::SessionLeft(mut x) => {
                x.face.sent_at = Some(sent_at);
                F::SessionLeft(x)
            }
            F::Overflow(x) => F::Overflow(x),
            F::Reply(x) => F::Reply(x),
            F::Cancelled(x) => F::Cancelled(x),
            F::Changed(x) => F::Changed(x),
            F::SessionsReplayed(x) => F::SessionsReplayed(x),
            F::SessionFileGone(x) => F::SessionFileGone(x),
            F::SessionFileReread(x) => F::SessionFileReread(x),
            F::FilesBatch(x) => F::FilesBatch(x),
            F::Probe(x) => F::Probe(x),
            F::LiveCard(x) => F::LiveCard(x),
            F::SessionBranch(x) => F::SessionBranch(x),
            F::TerminalScreen(x) => F::TerminalScreen(x),
            F::TerminalFollowEnd(x) => F::TerminalFollowEnd(x),
            F::Relayed(x) => F::Relayed(x),
            F::SessionSeats(x) => F::SessionSeats(x),
            F::LiveNow(x) => F::LiveNow(x),
            F::SessionUnread(x) => F::SessionUnread(x),
        }
    }
}

/// 主线外清单一段前缀的摘要（FNV-1a 64，每条 `id` 后跟一个换行；十六进制串）：跨进程、跨版本稳定 —— 客户端交回的是上一条连接、
/// 甚至上一个后端进程铸的。对不上只是多发（整份），不会错。
#[derive(Debug, Clone, Copy)]
pub struct BranchSum(u64);

impl Default for BranchSum {
    fn default() -> Self {
        BranchSum(cmd_wire::fnv::FNV64_BASIS)
    }
}

impl BranchSum {
    fn push(&mut self, id: &str) {
        self.0 =
            cmd_wire::fnv::fnv1a64_from(cmd_wire::fnv::fnv1a64_from(self.0, id.as_bytes()), b"\n");
    }

    fn hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

/// 「前 `at` 条照旧」挪到段首：第 `at - 1` 条所在那一段的段首（那一段可能接上了新来的、或尾上几条回了主线，条数变了）；`at` 是 0 ⇒ 0。
/// 挪完起在 `at` 之前的段一定照旧：前缀里相邻两条之间的边界不变（[`crate::agents::mainline::Chain::runs`]）。
pub fn run_head(runs: &[Range<usize>], at: usize) -> usize {
    at.checked_sub(1)
        .and_then(|last| runs.iter().find(|r| r.contains(&last)))
        .map_or(at, |r| r.start)
}

/// 段首落在 `window` 里的那几段（`history-branch` 一页 · `session_branch` 一帧）：下标是整份清单里的，`n` 是整段。
pub fn branch_runs(runs: &[Range<usize>], window: Range<usize>) -> Vec<BranchRun> {
    runs.iter()
        .filter(|r| window.contains(&r.start))
        .map(|r| BranchRun {
            at: r.start as u64,
            n: r.len() as u64,
            said: run_said(r.len()),
        })
        .collect()
}

/// 一段的框头那一句（`×n`）。
fn run_said(n: usize) -> Words {
    Words(copy_core::copy_text(
        "branchFold.wrapRun.summary",
        &[("n", &n.to_string())],
    ))
}

/// 一段在帧 / 回包里占几个字节（分页记账用，连分隔符）。
pub fn run_bytes(at: usize, n: usize) -> usize {
    serde_json::to_vec(&BranchRun {
        at: at as u64,
        n: n as u64,
        said: run_said(n),
    })
    .map_or(0, |b| b.len())
        + 1
}

/// 清单前几条（`ids`）的摘要（同 `session_branch.sum`）。
pub fn branch_sum(ids: &[String]) -> String {
    let mut s = BranchSum::default();
    ids.iter().for_each(|id| s.push(id));
    s.hex()
}

pub mod b64;
pub use b64::{b64_decode, b64_encode};

/// 「这条流在看哪几个会话」那一问（`stream-watch`，attach 行的 `watch` 同形）的入参与应答：住 `cmd-wire`（客户端同一份）。
pub use cmd_wire::sessions::record::watch::{BranchHeld, WatchAsk, WatchFrom, WatchReply};

/// **入方向**请求信封。只 `Deserialize` —— backend 是读的那一方。
///
/// ```text
/// {"id":"<opaque>","cmd":"<name>","args":{...},"within_ms":10000,"tz":"Asia/Shanghai","view":{"omit":{"record":["blocks[type=tool_use].input"]}}}
/// ```
///
/// `id` **不透明**：backend 不解析、不校验格式、只回显。谁生成谁负责唯一 —— 客户端。
/// backend 自己发号的话，重连后号段会撞（会变的东西不当持久键）。
/// 进程内造一条（CLI 面 · 枢纽 · 判据）写要的那几格、其余 `..Default::default()`：信封加格只改这里。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Request {
    /// 客户端发号的不透明串，应答原样回显；同一时刻在跑的命令里不许重复。
    pub id: String,
    /// 命令名（`hello.commands` 里的一个）。
    pub cmd: String,
    /// 命令的参数对象；缺 ＝ `null`。
    #[serde(default)]
    pub args: serde_json::Value,
    /// 发起方这一发愿意等多久（毫秒）。可缺；不是正整数 ⇒ 当没带（不拒）。
    #[serde(default, deserialize_with = "lenient_ms")]
    pub within_ms: Option<u64>,
    /// 出口的声明（要哪几格 · 哪几格不要）；缺 ＝ `null` ＝ 全量。登记处统一解、统一拒、统一投影（`stream/inbound/views.rs`）。
    #[serde(default)]
    pub view: serde_json::Value,
    /// 看的那一台的时区（IANA 名）：回包里「几点」「今天 / 昨天」按它写。可缺；缺 · 认不得 ⇒ UTC（不拒）。
    #[serde(default, deserialize_with = "lenient_tz")]
    pub tz: crate::common::time::Tz,
    /// 看的那一端怎么称呼本台（连本台的客户端登记的名字：远端是机器表里那台的名字，本机是「本机」那个词）：
    /// 「<目录> · <机器>」这类句子照它写。可缺；不是非空串 ⇒ 当没带（不拒），没带就不编名字。
    #[serde(default, deserialize_with = "lenient_called")]
    pub called: Option<String>,
    /// 这一问问的是哪台（机器表里那台的名字）：带了 ⇒ 经那台的常驻流转过去，本后端不自己答。
    /// 可缺；不是非空串（`5` · 空白）⇒ 当没带、问本后端自己（不拒整条）。
    #[serde(default, deserialize_with = "lenient_called")]
    pub machine: Option<String>,
    /// 分派那一层由 `within_ms` 减余量换成的截止时刻（不上线）。
    #[serde(skip)]
    pub until: Option<crate::platform::child::Until>,
    /// 跟在请求那一行后面的原样体（`files-stage-chunk` 那一块；行协议 `resident_client::line`）：不进 JSON，读循环读完那一行连体装进来。
    #[serde(skip)]
    pub body: Option<Vec<u8>>,
}

/// `called` · `machine` 的宽读：只认非空白的串，别的一律当没带。
fn lenient_called<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string))
}

/// `within_ms` 的宽读：只认正整数，别的（字符串 · 负数 · 小数 · 零 · null）一律当没带。
fn lenient_ms<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(within_ms_of(&v))
}

/// `tz` 的宽读（[`crate::common::time::Tz::of`]）：认不得 ⇒ UTC。
fn lenient_tz<'de, D: serde::Deserializer<'de>>(d: D) -> Result<crate::common::time::Tz, D::Error> {
    Ok(crate::common::time::Tz::of(
        serde_json::Value::deserialize(d)?.as_str(),
    ))
}

/// `within_ms` 那一格的读法（帧面信封 · CLI 面的期限口同一处读）：只认正整数，别的当没带。
pub fn within_ms_of(v: &serde_json::Value) -> Option<u64> {
    v.as_u64().filter(|&n| n > 0)
}

/// Serialize a frame to its compact one-line wire form with a trailing `\n`.
///
/// The returned string is exactly one JSON object followed by a single `\n`;
/// any newline inside string fields is escaped by `serde_json` as `\n`.
pub fn to_line(frame: &WireFrame) -> serde_json::Result<String> {
    let mut s = serde_json::to_string(frame)?;
    s.push('\n');
    Ok(s)
}

/// **Hello 已经写出并 flush 的见证。**
///
/// # 为什么要一个类型
///
/// 「入方向 reader 必须在 Hello flush 之后才起」是**时序约束**。按源码里字符串的字节位置判先后，
/// 对**控制流**与**函数边界**都是瞎的：把 `inbound::spawn(` 的调用点包进一个函数放到文件后段，
/// 位置看着在后，实际调用早在 Hello 之前。
///
/// 所以不在判据上加正则，让违规不可表示：
/// 拿不到 `HelloFlushed` 就调不了 `inbound::spawn`，而它**只能由真的写完并 flush 了一帧
/// 才能产出**（构造函数私有，唯一出口是 [`write_and_flush_hello`]）。
pub struct HelloFlushed(());

impl HelloFlushed {
    /// 只给测试用的见证。
    ///
    /// 生产路径拿不到它 —— 测试档与 `test-support`（只由上层的 dev 依赖开）在 release 构建里都不存在，
    /// 所以「不可表示」这条性质不受它影响。
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests() -> Self {
        Self(())
    }
}

/// 写出 Hello 帧并 flush，成功则产出 [`HelloFlushed`] 见证。
///
/// **这是 `HelloFlushed` 的唯一来源。** 放 `wire.rs` 而不是 `stream/inbound/`：
/// 握手是协议管道的事，让入方向模块去写出方向的首帧会把职责搅浑。
pub async fn write_and_flush_hello<W: tokio::io::AsyncWrite + Unpin>(
    out: &mut W,
    hello: &Frame,
) -> std::io::Result<HelloFlushed> {
    use tokio::io::AsyncWriteExt as _;
    let Frame::Hello(h) = hello else {
        return Err(std::io::Error::other(
            "write_and_flush_hello: not a hello frame",
        ));
    };
    let line = to_line(&WireFrame::Hello(h.clone())).map_err(std::io::Error::other)?;
    out.write_all(line.as_bytes()).await?;
    out.flush().await?;
    Ok(HelloFlushed(()))
}

/// Per-file monotonic sequence counter.
///
/// The counter is keyed by file path, returns the current value then increments
/// by 1 (so the first line of a file gets seq 0, then 1, 2, ...), and climbs
/// until the reader restarts it ([`SeqCounter::restart`]: the file was
/// re-read from byte 0 ⇒ seq is again the line number in the file as it is now).
///
/// 全仓 seq 只有这一个生成器（本机会话也走本机后端的 `line` 帧）。
#[derive(Debug)]
pub struct SeqCounter {
    next: HashMap<String, u64>,
}

impl SeqCounter {
    pub fn new() -> Self {
        SeqCounter {
            next: HashMap::new(),
        }
    }

    /// Batch8：当前计数器值（= 下一个将分配的 seq = 已计完整行数），不推进。
    pub fn peek(&self, path: &str) -> u64 {
        self.next.get(path).copied().unwrap_or(0)
    }

    /// 这份文件从 0 重读（截短 / 改写 / 删了又长回来）⇒ 行号从 0 重数：seq ＝ 当前文件里的行号。
    /// 重读那一趟照数不出行，读完发 `session_file_reread`（带行数；下游据它把这个会话的旧号整份作废）。
    pub fn restart(&mut self, path: &str) {
        self.next.remove(path);
    }

    /// 预读交回时装回计数：这份文件已计完 `n` 行（下一个分配的 seq 就是 `n`）。
    pub fn set(&mut self, path: &str, n: u64) {
        self.next.insert(path.to_string(), n);
    }

    /// Return the current seq for `path`, then bump it by one.
    pub fn next(&mut self, path: &str) -> u64 {
        let slot = self.next.entry(path.to_string()).or_insert(0);
        let seq = *slot;
        *slot += 1;
        seq
    }
}

impl Default for SeqCounter {
    fn default() -> Self {
        Self::new()
    }
}

/// 读一份 hello 帧成人读摘要（`build=.. arch=.. cmds=..`）：测试连接（`dial/probe.rs`）读**那台**后端的 hello 时进日志。
pub fn hello_summary(h: &serde_json::Value) -> String {
    use serde_json::Value;
    let s = |k: &str| h.get(k).and_then(Value::as_str).unwrap_or("?").to_string();
    let cmds: Vec<&str> = h
        .get("commands")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    format!(
        "build={} arch={} cmds={cmds:?}",
        s("build_id"),
        s("host_arch")
    )
}

// ── 第四面：本机到底缺什么（hello 的 `unavailable` 那一格用的两个码） ───────────
/// 命令级 code —— **「这台机器上没有 tmux」**。
///
/// ⚠ 这是这个字面量在仓里的第 N 份，但它**不是第 N 个源头**：真相是
/// 主 crate 命令表 `commands_in(FEATURES)` 里各条命令自己登记的 `codes`，本常量只拿它去**查那张表**
/// （`stream::inbound::unavailable_from`）。查不到就红（`the_declared_code_is_one_the_registry_already_declares`）⇒
/// 谁把那边的拼写改了，这边不会静默跟丢。
pub const NO_TMUX: &str = "no_tmux";

/// 命令级 code —— **「这个平台没有 unix 权限位」**。
///
/// 只有 `files-chmod` 声明它（`files/write.rs::change_mode_reporting` 在非 unix 上回它）。
/// 与 [`NO_TMUX`] 同形：真相是命令表里命令自己登记的 `codes`，本常量只拿去查那张表；
/// `hello.unavailable` 经 `stream::inbound::unix_mode_unavailable` 读它。
pub const NO_UNIX_MODE: &str = "no_unix_mode";

// 上层测试读的那几样夹具（二前端读的字段表 · 全部主题 · 带一行字的记录）：本包与上层判据经 `test-support` 共用。
#[cfg(any(test, feature = "test-support"))]
#[path = "../../../tests/backend/wire/wire_support.rs"]
pub mod test_support;

#[cfg(test)]
#[path = "../../../tests/backend/wire/wire_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/backend/wire/attach_tests.rs"]
mod attach_tests;
