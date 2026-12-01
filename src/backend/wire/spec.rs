//! 一条入方向命令的登记形状与登记处的一行（[`Feature`]）。各功能的登记处文件（`registry/`）只 use 这一份。

use crate::common::said::Said;
use crate::wire::FrameMake as _;
use crate::wire::Request;

/// 同步阻塞处理器（分派交进阻塞池：开跑之后打不断）。
pub type BlockingHandler = Box<dyn FnOnce(Request) -> Outcome + Send>;
/// 一条命令的结局（应答那一帧由它出）：成功的那一份（返回值 ＋ 跟在应答那一行后面的原样体）· 失败（码 ＋ 那一句 ＋ 原话 ＋ 按码定形的 `data`）。
pub type Outcome = Result<cmd_wire::frame::Answer, Said>;

/// 失败投出去的那两口（两个面都经这里：帧面的应答 · CLI 面的信封）。
pub trait Settle {
    /// 这次失败投出去的那一份。`cmd` 是命令名，进详情的「命令」那一项；码缺着 ⇒ 兜底码。
    fn settle(self, cmd: &str) -> crate::wire::detail::Failed;
    /// 这次失败的应答帧（[`Settle::settle`] 那一份装进 `reply`）。
    fn into_reply(self, id: String, cmd: &str) -> crate::wire::Frame;
}

impl Settle for Said {
    fn settle(self, cmd: &str) -> crate::wire::detail::Failed {
        let code = cmd_wire::failed::Failed::code_or_fallback(self.code.clone());
        crate::wire::detail::failed_said(Some(cmd), &code, self)
    }

    fn into_reply(self, id: String, cmd: &str) -> crate::wire::Frame {
        crate::wire::Frame::failed(id, self.settle(cmd))
    }
}
/// 异步处理器的 future（结局可带按码定形的 `data`）。
pub type DataFut = std::pin::Pin<Box<dyn std::future::Future<Output = Outcome> + Send + 'static>>;
/// 异步处理器（交给独立 task，`cancel` 能在 await 点打断）。
pub type DataHandler = Box<dyn FnOnce(Request) -> DataFut + Send>;

/// 一条登记命令交出去跑的那一份。按档分派只此一处（[`invoke`]）：分派 · 撤不动名单 · 文件门 · 枢纽 · 小成品重问 · CLI 面都经它。
pub enum Prepared {
    /// 真异步：交给独立 task，`cancel` 能在 await 点打断。
    Async(Box<dyn FnOnce(Request) -> DataFut + Send>),
    /// 同步阻塞：进阻塞池（或在调用方自己的阻塞线程上跑），开跑之后打不断。
    Blocking(Box<dyn FnOnce(Request) -> Outcome + Send>),
}

/// 分派那一层手里的能力：写自家状态的句柄（文件门 · 小成品重问那几处没有 ⇒ `None`）· 文件管理面 · 枢纽问这台自己那一跳。
/// 后两样是这台的单例，由入方向那一层（`stream::inbound::hands`）装上；本模块不点它们的名。
pub struct Hands<'a> {
    pub own: Option<&'a crate::platform::Own>,
    pub files: super::typed::Files,
    pub hub: super::typed::Hub,
}

/// 一条命令要的能力（[`super::typed::Handle::Needs`]）：处理器拿到的那一份（`Given`）· 怎么从 [`Hands`] 里取。
/// 取不到（要写句柄、手里没有）⇒ `None`：那条命令在这个入口交不出来。
pub trait Needs: 'static {
    type Given: Send + 'static;
    /// 要文件管理写句柄（改用户的文件）：判据拿它对写面登记的命令表，只 [`needs::Face`] · [`needs::FaceOwn`] 是。
    #[cfg(any(test, feature = "test-support"))]
    const FACE: bool = false;
    /// 要本端写句柄（写本机后端替这一端存的那几份 ④）：判据拿它对登记行上的 `.local_only()`，只 [`needs::End`] 是。
    #[cfg(any(test, feature = "test-support"))]
    const END: bool = false;
    fn give(h: &Hands) -> Option<Self::Given>;
}

/// 本端写句柄：写本机后端替这一端存的那几份 ④（机器表 · known_hosts · 组的待补）。
/// 只由能力 [`needs::End`] 交出；要它的命令在登记行上标 `.local_only()`（[`CommandSpec::local_only`]），经小中继进来的连接上分派先拒。
#[derive(Clone)]
pub struct EndOwn(crate::platform::Own);

impl EndOwn {
    /// 底下那份写自家状态的句柄（锁 · 落盘照它）。
    pub fn own(&self) -> &crate::platform::Own {
        &self.0
    }
    /// 判据用：指着某个家的那一份。
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests(own: crate::platform::Own) -> Self {
        EndOwn(own)
    }
}

/// 能力的那几样（[`Needs`]）。
pub mod needs {
    use super::{Hands, Needs};
    use crate::wire::typed::{Files as Door, Hub as HubFn};

    /// 什么都不要。
    pub struct Nothing;
    /// 这台的文件管理面（只读 · 起之前预标信任那几样写经它）。
    pub struct Files;
    /// 写自家状态的句柄（`~/.cc-monitor` 底下）。
    pub struct Own;
    /// 文件管理面 ＋ 写自家状态的句柄。
    pub struct FilesOwn;
    /// 文件管理写句柄（改用户的文件）：分派那一层造一份、只活这一问。
    pub struct Face;
    /// 写自家状态的句柄 ＋ 枢纽问这台自己那一跳。
    pub struct OwnHub;
    /// 本端写句柄（[`super::EndOwn`]）：写这一端独有的那几份 ④。
    pub struct End;
    /// 文件管理写句柄 ＋ 写自家状态的句柄（删会话：删用户那份记录，连带删自家那一条注解）。
    pub struct FaceOwn;

    impl Needs for Nothing {
        type Given = ();
        fn give(_: &Hands) -> Option<()> {
            Some(())
        }
    }
    impl Needs for Files {
        type Given = Door;
        fn give(h: &Hands) -> Option<Door> {
            Some(h.files)
        }
    }
    impl Needs for Own {
        type Given = crate::platform::Own;
        fn give(h: &Hands) -> Option<crate::platform::Own> {
            h.own.cloned()
        }
    }
    impl Needs for FilesOwn {
        type Given = (Door, crate::platform::Own);
        fn give(h: &Hands) -> Option<Self::Given> {
            Some((h.files, h.own?.clone()))
        }
    }
    #[expect(
        clippy::disallowed_types,
        reason = "那一种能力的定义本身：分派照它递文件管理写句柄"
    )]
    impl Needs for Face {
        type Given = crate::platform::fs::Face;
        #[cfg(any(test, feature = "test-support"))]
        const FACE: bool = true;
        fn give(_: &Hands) -> Option<crate::platform::fs::Face> {
            Some(super::issue_face())
        }
    }
    #[expect(
        clippy::disallowed_types,
        reason = "那一种能力的定义本身：分派照它递文件管理写句柄"
    )]
    impl Needs for FaceOwn {
        type Given = (crate::platform::fs::Face, crate::platform::Own);
        #[cfg(any(test, feature = "test-support"))]
        const FACE: bool = true;
        fn give(h: &Hands) -> Option<Self::Given> {
            Some((super::issue_face(), h.own?.clone()))
        }
    }
    impl Needs for End {
        type Given = super::EndOwn;
        #[cfg(any(test, feature = "test-support"))]
        const END: bool = true;
        fn give(h: &Hands) -> Option<super::EndOwn> {
            Some(super::EndOwn(h.own?.clone()))
        }
    }
    impl Needs for OwnHub {
        type Given = (crate::platform::Own, HubFn);
        fn give(h: &Hands) -> Option<Self::Given> {
            Some((h.own?.clone(), h.hub))
        }
    }
}

/// 文件管理写句柄只在这一处造、只活这一问：[`needs::Face`] · [`needs::FaceOwn`] 那一份（帧面 · CLI 面），
/// 和资产域那扇门（`doors::LocalFiles` 问写的那几样，进程内的那一次分派）都经它。
#[expect(
    clippy::disallowed_methods,
    reason = "文件管理写句柄只在分派那一层造：按档装处理器的那一档 · 资产域那扇门的进程内分派都经这一处，句柄只活那一问"
)]
fn issue_face() -> crate::platform::fs::Face {
    crate::platform::fs::Face::issue()
}

/// 同 [`issue_face`]，句柄只活这一个闭包。
pub fn with_face<T>(f: impl FnOnce(&crate::platform::fs::Face) -> T) -> T {
    f(&issue_face())
}

/// 阻塞档的本体在调用方这条线程上跑完：本体是同步代码包成的 future，一次就完；
/// 真等到了什么（不该有）就停在这条线程上等它醒（不借 tokio 的 `block_on`：枢纽那一跳会在异步任务里同步问本机一条阻塞命令）。
pub fn finish<F: std::future::Future>(fut: F) -> F::Output {
    struct Wake(std::thread::Thread);
    impl std::task::Wake for Wake {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(std::sync::Arc::new(Wake(std::thread::current())));
    let mut cx = std::task::Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        if let std::task::Poll::Ready(v) = fut.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

/// 按声明把能力交进去、装成 [`Prepared`]：分派 · 撤不动名单 · 文件门 · 枢纽 · 小成品重问 · CLI 面都经这一处。
/// 帧面硬臂那几条（[`super::typed::Typed::on_frame_arm`]）在分派的硬臂里，这里是 `None`；要写句柄、`hands` 里没有 ⇒ `None`。
pub fn invoke(run: super::typed::Typed, hands: &Hands) -> Option<Prepared> {
    (run.go)(hands)
}

/// typed 应答 → 应答 `data`（`serde_json::Value` 的对象按键排，与此前现拼的 `json!` 逐字节同形）。
/// 序列化不出（实际到不了：格都是普通值）⇒ `failed`，原话记日志。
pub fn wire<T: serde::Serialize>(t: &T) -> Result<serde_json::Value, Said> {
    serde_json::to_value(t).map_err(|e| {
        tracing::warn!("reply does not serialize: {e}");
        Said::new(
            "failed",
            crate::common::contract::malformed_said("reply does not serialize"),
        )
    })
}

/// 一条入方向命令的登记。**名字与处理器绑在同一个值里**；协议文档的命令那一半也从这里生成。
#[derive(Clone, Copy)]
pub struct CommandSpec {
    /// 线上命令名。
    pub name: &'static str,
    /// 一句话：这条命令做什么。
    pub summary: &'static str,
    /// 本命令**自己**可能回的 code。**协议级 code 不许出现在这里**（由 R4 的零命中钉住）。
    pub codes: &'static [&'static str],
    /// 这条命令**收不收入方向载荷**（CLI 面据此决定读不读 stdin）：那条命令的 [`super::typed::Command::TAKES_INPUT`]。
    /// 真不真由行为判据验（`tests/e2e/backend-cc-bus.sh`：声明无输入的命令，在 stdin 不关时必须秒回）。
    pub takes_input: bool,
    /// 应答里成品住的那几处 `(路径, 成品名)`（外层的成品排在它里面那件之前；路径写法同格目录，空串 ＝ 整份应答）。
    /// 请求信封的 `view` 只许点这几件（`stream::inbound::views`）；没写 ⇒ 空：带 `view` 一律拒。登记行上 [`CommandSpec::places`] 设。
    pub places: &'static [(&'static str, &'static str)],
    /// 阻塞档命令的总期限上限：发起方在请求信封里带它这一发愿意等多久（`within_ms`），分派按它收紧、装在执行这条命令的线程上
    /// （`stream::inbound::caps`）。没写 ⇒ 不装，发起方带的期限对它不起作用。登记行上 [`CommandSpec::capped`] 设；上限常量住那条命令旁。
    pub cap: Option<crate::platform::child::Deadline>,
    /// 上不上一次性 CLI 面（[`Cli`]）。登记行上 [`CommandSpec::stream_only`] · [`CommandSpec::ui_only`] 设，理由写在那一行。
    pub cli: Cli,
    /// 只收本端：经小中继进来的连接（别台）上分派一个字节不动、回 `local_only`。登记行上 [`CommandSpec::local_only`] 设；
    /// 写这一端独有那几份 ④ 的命令（要 [`needs::End`]）恰好是标了它的那几条（判据两向比）。
    pub local_only: bool,
    /// 写法：再发一次有没有害、结局不明时怎么办由它定。登记行上 [`CommandSpec::reads`] · [`CommandSpec::target`] ·
    /// [`CommandSpec::cas`] · [`CommandSpec::keyed`] · [`CommandSpec::action`] 设；没设 ⇒ `None`，判据 `write_kind_tests` 红。
    pub write: Option<Write>,
    /// 怎么跑 · 要什么能力 · 交出去跑的那一份（入参 · 回包 · 码表都从类型来，`typed.rs`）。
    pub run: super::typed::Typed,
}

/// 一条命令的写法（跨台写命令结局三态、再发无害）。拿不准的照「动作 > 带键 > 条件写 > 目标态」往严里归。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    /// 不改东西。
    Read,
    /// 设成某值 · 收敛到某个数：做两遍 ＝ 做一遍。
    Target,
    /// 入参带主人发的版本（那一格的线上名，必填），对不上回 `stale` 一类的码。
    Cas(&'static str),
    /// 入参带发起方铸的编号（那一格的线上名，必填），主人按它记结局、同号再来回重放。
    Keyed(&'static str),
    /// 前三种都做不到：不许任何一端自动重交，界面不给「再点就是重试」。
    Action,
}

/// 一条帧命令的去处（[`AudienceRow`] 的头）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// 归这一份 agent skill（登过的 `Skill.name`）：那一份的命令卡片列它。
    Skill(&'static str),
    /// 不进任何 agent skill：界面管道（草稿附件 · 增量同步 · 续传分块 · 渲染辅助 · 合并几台的那一半）与只给设置页 · 首次运行用的。
    /// 协议参考照列。
    NoSkill,
}

/// 去处表的一行：一个去处 ＋ 归它的命令名。
pub type AudienceRow = (Audience, &'static [&'static str]);

/// 登记处的一行：一个功能登自己的那几样（`registry/<功能>.rs` 一份一个 `const FEATURE`）。
#[derive(Clone, Copy)]
pub struct Feature {
    /// 功能名（== 它那一份登记处文件的名字）。
    pub name: &'static str,
    /// 这个功能的入方向命令（照登记的先后进 `commands_in(FEATURES)`）。
    pub commands: &'static [CommandSpec],
    /// 这个功能推的主题（`changed.topic`）：归属只登在这里，每个主题恰好一个功能登；帧规矩（可丢性 · 小成品上限 · 重问哪条）住 [`super::topic`]。
    pub topics: &'static [cmd_wire::frame::Topic],
    /// 这个功能出的成品（格目录的行；样本函数住功能文件夹）。
    pub products: &'static [Product],
    /// 这个功能的 CLI 独有一次性子命令（[`OneshotRow`]）。不归功能的住 `stream/oneshot.rs`。
    pub oneshots: &'static [OneshotRow],
    /// 一句话：什么时候用这个功能（常驻 `ccm` 那一份 skill 的功能地图照它写）。
    pub summary: &'static str,
    /// 这个功能单开的 skill（有自己一套做法的才有；装是「装整套 ccm skill」那一处照这里拼，`control::machines::ccm_skill`）。
    pub skills: &'static [Skill],
    /// 这个功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
    /// 登记处照 `FEATURES` 的先后拼成去处表；插件名单投进来的 ⇒ 空。
    pub audience: &'static [AudienceRow],
    /// 这个功能里不带命令卡片段的那几份 skill（名 · 为什么）：归它们的命令照它们自己那一套写。只有判据读它。
    pub cardless: &'static [(&'static str, &'static str)],
    /// 这个功能的托管进程那一形（二进制入口照 [`form_of`] 分岔；没有托管进程的 `None`）。
    pub hosted: Option<HostedForm>,
    /// 这个功能接的「流」（常驻套接字上的第三档，`stream::flow` 照名字在全部功能里找；没有 ⇒ 空）。
    pub flows: &'static [FlowSpec],
    /// 内核（一直在）还是可选（按台开关）。
    pub tier: Tier,
    /// 用到哪几个插件的公开面（插件名）。被开着的插件 `needs` 的不许关（[`refuse_off`]）。
    pub needs: &'static [&'static str],
    /// 常驻起来时跑的那几样。
    pub start: &'static [StartSpec],
    /// 在用户机器上写什么（足迹照它汇）。
    pub touches: &'static [Touch],
    /// 扩展点 `record_cells`：读记录时给每一行附的那一格（[`RecordCellsFn`]；没有 ⇒ `None`）。照 `FEATURES` 先后，开着的才调。
    pub record_cells: Option<RecordCellsFn>,
    /// 扩展点 `need_items`：这台计划里要人看的条目（[`NeedItemsFn`]；没有 ⇒ `None`）。sessions 开，照 `FEATURES` 先后、开着的才调。
    pub need_items: Option<NeedItemsFn>,
    /// 扩展点 `relay_tap`：各台常驻流上每一格 `relayed` 转出去之前交它看（[`RelayTapFn`]；没有 ⇒ `None`）。照 `FEATURES` 先后，开着的才挂。
    pub relay_tap: Option<RelayTapFn>,
    /// 插件页上的名字：取文案表里那个名词（插件名单投进来的没有 ⇒ `None`，那一格摆登记名）。
    pub title: Option<fn() -> String>,
}

pub use cmd_wire::machines::features::{FeatureOn, FeatureState, Tier};

/// 扩展点 `relay_tap` 那一格的形：`Own` 是入口造的那一个；那一格原样交过来。
pub type RelayTapFn = fn(&crate::platform::Own, &cmd_wire::frame::Relayed);

/// 常驻起来时跑的一样：名字 ＋ 怎么跑。
#[derive(Clone, Copy)]
pub struct StartSpec {
    pub name: &'static str,
    pub run: fn(&crate::platform::Own),
}

/// 扩展点 `record_cells` 问一个插件的那一下：这一行是哪条会话的 · 那条通用记录（原样的一团）。
#[derive(Clone, Copy, Debug)]
pub struct CellAsk<'a> {
    pub sid: &'a str,
    pub record: &'a serde_json::Value,
}

/// 扩展点 `record_cells` 那一格的形：插件照这一行交它那一格（没有 ⇒ `None`）。`Own` 是入口造的那一个（读这台的家），装口照它递。
pub type RecordCellsFn = fn(
    &crate::platform::Own,
    &CellAsk<'_>,
) -> Option<cmd_wire::sessions::record::cells::RecordCell>;

/// 扩展点 `need_items` 那一格的形：照看的那一台的时区交这台整份计划里要人看的条目（一台一份；没有 ⇒ 空）。
pub type NeedItemsFn = fn(&crate::common::time::Tz) -> Vec<super::needs::NeedAt>;

/// 插件在用户机器上写的一处（家目录相对）。
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub path: &'static str,
}

impl Feature {
    /// 这个插件托管那一形在这台起不起得来（照起会话那份 PATH 只 stat）：起不来 ⇒ 那个码；没有托管 · 起得来 ⇒ `None`。
    pub fn gap(&self, path: Option<&std::ffi::OsStr>) -> Option<&'static str> {
        self.hosted.and_then(|h| h.gap).and_then(|gap| gap(path))
    }
}

/// 开着的 ＝ 全集减去 `off` 里的可选插件，再算到不动点：留下的插件 `needs` 的一律留下（手改的那份也不出半开）；
/// `off` 里点到内核的照旧开着；认不得的名字不算。次序照全集。
pub fn enabled_from(all: &[Feature], off: &[String]) -> Vec<Feature> {
    let mut kept: Vec<bool> = all
        .iter()
        .map(|f| f.tier == Tier::Core || !off.iter().any(|o| o == f.name))
        .collect();
    loop {
        let wanted: Vec<&str> = all
            .iter()
            .zip(&kept)
            .filter(|(_, k)| **k)
            .flat_map(|(f, _)| f.needs.iter().copied())
            .collect();
        let mut grew = false;
        for (f, k) in all.iter().zip(kept.iter_mut()) {
            if !*k && wanted.contains(&f.name) {
                *k = true;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    all.iter()
        .zip(&kept)
        .filter(|(_, k)| **k)
        .map(|(f, _)| *f)
        .collect()
}

/// 关不掉的那一个（[`refuse_off`]）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// 全集里没有这个名字。
    Unknown { name: String },
    /// 内核，一直开着。
    Core { name: String },
    /// 关了之后还开着的那几个 `needs` 它（照全集先后）。
    Needed { name: String, by: Vec<&'static str> },
}

/// 照 `off` 的先后逐个看，头一个关不掉的；都关得掉 ⇒ `None`。`by` ＝ 全集减去 `off` 之后（不过不动点）`needs` 它的那几个。
pub fn refuse_off(all: &[Feature], off: &[String]) -> Option<Refusal> {
    off.iter().find_map(|name| {
        let Some(f) = all.iter().find(|f| f.name == name) else {
            return Some(Refusal::Unknown { name: name.clone() });
        };
        if f.tier == Tier::Core {
            return Some(Refusal::Core { name: name.clone() });
        }
        let by: Vec<&'static str> = all
            .iter()
            .filter(|g| !off.iter().any(|o| o == g.name) && g.needs.contains(&f.name))
            .map(|g| g.name)
            .collect();
        (!by.is_empty()).then(|| Refusal::Needed {
            name: name.clone(),
            by,
        })
    })
}

/// 一台报的那一列里，`state` 是 `on` 或 `gap`、`needs` 有 `name` 的那几个（看的是现在开着的）。
pub fn users(column: &[FeatureState], name: &str) -> Vec<String> {
    column
        .iter()
        .filter(|s| !matches!(s.state, FeatureOn::Off) && s.needs.iter().any(|n| n == name))
        .map(|s| s.name.clone())
        .collect()
}

/// 一个功能的托管进程那一形：本二进制被叫成 `ccm -- --<那个词> …` 时不进后端，交给它跑（自己的单线程运行时、活得过后端重启）。
#[derive(Clone, Copy)]
pub struct HostedForm {
    /// 认参数：是这一形 ⇒ 交回交给 [`HostedForm::run`] 的那一串。
    pub args: fn(&[String]) -> Option<&[String]>,
    /// 跑它：交回进程退出码。
    pub run: fn(&[String], &crate::platform::Own) -> i32,
    /// 这一形在这台起不起得来：照起会话那份 PATH 只 stat、不 exec；起不来 ⇒ 一个码（hello 的 `unavailable` 照它把声明了
    /// 这个码的命令置灰）；起得来 · 不用探 ⇒ `None`。
    pub gap: Option<fn(Option<&std::ffi::OsStr>) -> Option<&'static str>>,
}

/// 二进制入口落到哪一形（[`form_of`]）。
pub enum Form<'a> {
    /// 后端那一形（没有功能认这串参数）。
    Backend,
    /// 托管进程那一形：哪个功能认的 · 跑它的 · 交给它的那一串。
    Hosted {
        feature: &'static str,
        run: fn(&[String], &crate::platform::Own) -> i32,
        rest: &'a [String],
    },
    /// 两个功能认同一串参数：一形都不跑（登记处写错了）。
    Clash(&'static str, &'static str),
}

/// 照功能表找认得这串参数的那一个（生产交 `FEATURES`）：一个都不认 ⇒ 后端那一形；认的不止一个 ⇒ 头两个的名字。
pub fn form_of<'a>(features: &[Feature], argv: &'a [String]) -> Form<'a> {
    let mut claimed = features.iter().filter_map(|f| {
        f.hosted
            .and_then(|h| (h.args)(argv).map(|rest| (f.name, h.run, rest)))
    });
    match (claimed.next(), claimed.next()) {
        (None, _) => Form::Backend,
        (Some((feature, run, rest)), None) => Form::Hosted { feature, run, rest },
        (Some((a, ..)), Some((b, ..))) => Form::Clash(a, b),
    }
}

/// 常驻那一份 skill 的名字（装成的目录名 ＝ 扩展页那一行的名字）：登记处交整套时头一份叫它，资产包照它认那一行。
pub const RESIDENT_SKILL: &str = "ccm";

/// 一份 skill：装成 `<skills 根>/<name>/` 一个目录，文件编译期内嵌（装了的二进制身边没有仓）。
///
/// `name` 的值域：`ccm` 打头，或等于 cc-bus 的入口名（足迹申报的落点照它写；判据 `skill_map_tests`）。
#[derive(Clone, Copy, Debug)]
pub struct Skill {
    /// 装成的目录名（== SKILL.md 头里的 `name`）。
    pub name: &'static str,
    /// 源目录（仓相对）。目录名是住址，与装成的名字无关。
    pub dir: &'static str,
    /// 内嵌的文件：`(目录里的相对路径, 内容)`（逐份与源目录两向相等，判据 `ccm_skill_tests`）。
    pub files: &'static [(&'static str, &'static [u8])],
}

// ───────────────────────── 格目录的成品行 ─────────────────────────

/// 格目录走查出来的一棵树（`faces/cells_catalog.rs` 的走查序列化器造它）：与 `serde_json::Value` 同构，多带「这一格的 Rust 类型是什么标记」。
#[derive(Debug, Clone)]
pub enum Node {
    Leaf {
        ty: &'static str,
        mark: Mark,
        s: Option<String>,
    },
    Seq(Vec<Node>),
    /// `data` ＝ 以 id 为键的表（`BTreeMap` · 透传的 JSON 对象）；否则是结构体 / 拍平的结构体。
    Map {
        data: bool,
        entries: Vec<(String, Node)>,
    },
    /// 可缺的格在样本里是缺的（`None`）。
    Absent,
}

/// 一个叶子格的类型标记。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Plain,
    Words,
    Tone,
    Code,
}

/// 走查失败（只在样本写坏时出现：键不是字符串）。
#[derive(Debug)]
pub struct Fault(pub String);

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Fault {}
impl serde::ser::Error for Fault {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        Fault(msg.to_string())
    }
}

/// 一份样本：走查出来的树 ＋ 同一个值经 `serde_json` 写出来的样子（判据拿两者对：走查器没走歪）。
pub type Specimen = Result<(Node, serde_json::Value), Fault>;

/// 一件成品（格目录的一行）。
pub struct Product {
    /// 成品名（声明里 `cells` 的键）。帧是帧的 `kind`。
    pub name: &'static str,
    /// 判别格：（它所在那一层的最后一段 · 键）—— 这件成品里按哪几格分种类。只认这里登记的：
    /// 同叫 `kind`，`who.speaker.kind` 是判别格、`runs.*.kind` 是普通的值。根上那一层的段是空串。
    pub tags: &'static [(&'static str, &'static str)],
    /// 样本：每个可缺的格都填上（互斥的几格各在一份样本里填）、每个列表都不空、每种变体各一个。
    pub specimens: fn() -> Vec<Specimen>,
}

// ───────────────────────── 一次性子命令 ─────────────────────────

/// 一次性子命令拿到的：剥完流旗标的 argv（打头是子命令本身）· 看的那一台的时区 · 启动入口造的那一份写句柄 ·
/// 这台的文件管理面（够用户文件那一扇门，与帧命令同一扇）。
pub struct Call<'a> {
    pub args: &'a [String],
    pub tz: &'a crate::common::time::Tz,
    pub own: &'a crate::platform::Own,
    /// 这台的单例（`'static`）：一次性子命令可以把它交给另起的线程（`--place-self` 装整套那一步）。
    pub files: super::typed::Files,
}

/// 一条一次性子命令跑完的退出码。
pub type Ran<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = i32> + 'a>>;

/// 一条一次性子命令的实现。
pub type Oneshot = for<'a> fn(Call<'a>) -> Ran<'a>;

/// 一次性子命令的一行：`(子命令, 用法（跟在子命令后面的词，没有 ⇒ 空串）, 一句话, 实现)`。
pub type OneshotRow = (&'static str, &'static str, &'static str, Oneshot);

/// 登记行上补的那几格（`typed::blocking::<X>("…").places(&[..])`）：一条命令的登记只住这一行，不按命令名另记一张表。
impl CommandSpec {
    /// 应答里成品住的那几处（[`CommandSpec::places`] 那一格）。
    #[must_use]
    pub const fn places(self, places: &'static [(&'static str, &'static str)]) -> Self {
        Self { places, ..self }
    }
    /// 总期限上限（[`CommandSpec::cap`] 那一格）。
    #[must_use]
    pub const fn capped(self, cap: crate::platform::child::Deadline) -> Self {
        Self {
            cap: Some(cap),
            ..self
        }
    }
    /// 一次性进程里结构上答不了 ⇒ 不上 CLI 面（[`Cli::StreamOnly`]）；`why` 写为什么。
    #[must_use]
    pub const fn stream_only(self, why: &'static str) -> Self {
        Self {
            cli: Cli::StreamOnly(why),
            ..self
        }
    }
    /// 写法：不改东西（[`Write::Read`]）。
    #[must_use]
    pub const fn reads(self) -> Self {
        Self {
            write: Some(Write::Read),
            ..self
        }
    }
    /// 写法：目标态（[`Write::Target`]）。
    #[must_use]
    pub const fn target(self) -> Self {
        Self {
            write: Some(Write::Target),
            ..self
        }
    }
    /// 写法：条件写，`field` 是入参里带版本的那一格（[`Write::Cas`]）。
    #[must_use]
    pub const fn cas(self, field: &'static str) -> Self {
        Self {
            write: Some(Write::Cas(field)),
            ..self
        }
    }
    /// 写法：带键，`field` 是入参里发起方铸的编号那一格（[`Write::Keyed`]）。
    #[must_use]
    pub const fn keyed(self, field: &'static str) -> Self {
        Self {
            write: Some(Write::Keyed(field)),
            ..self
        }
    }
    /// 写法：动作（[`Write::Action`]）。
    #[must_use]
    pub const fn action(self) -> Self {
        Self {
            write: Some(Write::Action),
            ..self
        }
    }
    /// 只收本端（[`CommandSpec::local_only`] 那一格）。
    #[must_use]
    pub const fn local_only(self) -> Self {
        Self {
            local_only: true,
            ..self
        }
    }
    /// 答得了、只是除了界面没人用得着 ⇒ 暂不上 CLI 面（[`Cli::UiOnly`]）；`why` 写为什么。
    #[must_use]
    pub const fn ui_only(self, why: &'static str) -> Self {
        Self {
            cli: Cli::UiOnly(why),
            ..self
        }
    }
}

/// 一条命令上不上一次性 CLI 面（帧面硬臂那一档与占了 ccm 的词另判，见 `stream::cli::cli_exposed`）。
/// 不上的两种理由分开记：混在一起时后一种被读成前一种，第二个前端（只有一次性 CLI 与流两条路进后端）就够不着。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cli {
    /// 上（缺省）。
    Open,
    /// **一次性进程里结构上答不了**：答出来是假话（读的是常驻进程才有的状态：watcher · 中转监听 · 转发账 · 可达表），
    /// 或做的事活不过这个进程（换号重启要拿退出排空的票钉住常驻进程）。只收这一种理由。
    StreamOnly(&'static str),
    /// **答得出真话、只是除了界面没人用得着**：关于「调用方是谁」的产品判断，不是结构限制 ——
    /// 有新的调用方（第二个前端）要它，就挪出去。理由不许是「命令行那一侧直接敲 `ccm` 就是它」：那挡的是第二个**入口**，挡不住第二个**前端**。
    /// 2026-10-09 复核（第二个前端的审计 §4）：起新会话框三问 · tab 栏批量停 / 起 / 问样子 · 铸终端名 · 开终端那一串 · 各台搜索结果合并
    /// 九条放出（事实全在这台：tmux 名单现探、会话快照问一次重探一次、记录在不在现读、合并是纯计算 ⇒ 一次性进程答的与常驻那一个同样是真话）。
    /// 留着这一种的是 ↗ 拉前那一问（本机后端答 `session-window`，远端那一半问那台的 `session-terminals`）与装卸远端后端那两条。
    UiOnly(&'static str),
}

/// 一个要在别的任务上跑完的 future（流那一档用：开 · 搬）。
pub type FlowFuture<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send>>;

/// 流那一档交给「怎么搬」的读写两半（常驻套接字上那条连接的两半，或判据的替身）。
pub type FlowRead = Box<dyn tokio::io::AsyncRead + Send + Unpin>;
pub type FlowWrite = Box<dyn tokio::io::AsyncWrite + Send + Unpin>;

/// 开成了之后怎么搬：拿到那条连接的读写两半，搬到任一头走了；中途断了的原因交回（入口只记日志）。
pub type FlowRun = Box<dyn FnOnce(FlowRead, FlowWrite) -> FlowFuture<Result<(), Said>> + Send>;

/// 一个功能登的一种「流」（常驻套接字上的第三档，`stream::flow`）：名字 · 一句话 · 怎么开。
/// `open` 拿这台的家 · 哪台（`FlowLine.origin`）· 入参，开不成 ⇒ 那一份 [`Said`]（入口回 `refused`）。
#[derive(Clone, Copy)]
pub struct FlowSpec {
    pub name: &'static str,
    pub summary: &'static str,
    pub open: fn(
        crate::platform::Own,
        cmd_wire::Machine,
        serde_json::Value,
    ) -> FlowFuture<Result<FlowRun, Said>>,
}
