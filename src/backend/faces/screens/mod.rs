//! screens 的帧面：`screen-*` · `android-*` 那几条的薄壳。每条带 `machine`：本机 ⇒ 控制面 `control::screens` 做；
//! 别台 ⇒ 经 `dial::remote_ask` 交那台的后端答（一次性子命令）。

pub mod public; // 给别的功能用的那几样（只有转出行）
pub mod skill; // 单开的那一份 skill（ccm-screens）的内嵌表：登记处登它
pub mod stream_face; // 本机直连一块屏（「流」那一个动作的本机这一段）
pub mod task_face; // 操作者与派活：screen-task · screen-task-done，开 · 关屏时起 · 停操作者会话

use crate::control::screens as ops;
use crate::wire::typed::{self, Codes, Command, Cx, Handle};
use cmd_wire::screens::{
    AndroidShot, AndroidTapReq, AndroidTree, AndroidTypeReq, ScreenActReq, ScreenActed,
    ScreenClosed, ScreenDone, ScreenHands, ScreenHandsReq, ScreenLaunchReq, ScreenLaunched,
    ScreenList, ScreenListReq, ScreenLook, ScreenOpenReq, ScreenReplayReq, ScreenReplayed,
    ScreenReq, ScreenRow, ScreenShot, ScreenShotReq, ScreenWaitReq,
};
use cmd_wire::Machine;
use copy_core::said::Said;

typed::codes! {
    /// `screen-open` 的码。
    pub enum ScreenOpenErr {
        /// 这台缺开屏要的程序（Xvfb · x11vnc · openbox）。
        NoScreenTools = "no_screen_tools",
        /// 登记了安卓，这台 `/dev/kvm` 不可写（起不了模拟器）。
        NoKvm = "no_kvm",
        NoScreen = "no_screen",
        /// 要一起起的操作者会话没起成（刚开的屏已收掉）。
        OperatorFailed = "operator_failed",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

typed::codes! {
    /// `screen-close` · `screen-list` · `screen-launch` · `screen-look` 的码。
    pub enum ScreenErr {
        NoScreen = "no_screen",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

typed::codes! {
    /// `screen-act` 的码。
    pub enum ScreenActErr {
        NoScreen = "no_screen",
        /// 别人持有输入（人接手了）：一个字节没送。
        HeldElsewhere = "held_elsewhere",
        /// 非 Latin-1 的字要 xdotool，这台没有。
        NoXdotool = "no_xdotool",
        /// 给的 `#编号` 不在上一次 `screen-look` 的清单里。
        NoTarget = "no_target",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

typed::codes! {
    /// `screen-hands` 的码。
    pub enum ScreenHandsErr {
        NoScreen = "no_screen",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

typed::codes! {
    /// `screen-replay` 的码。
    pub enum ScreenReplayErr {
        NoScreen = "no_screen",
        /// 这块屏没有那一份录制。
        NoHands = "no_hands",
        /// 要打非 Latin-1 的字，这台没有 xdotool（回放停在那一步）。
        NoXdotool = "no_xdotool",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

typed::codes! {
    /// `screen-wait` 的码。
    pub enum ScreenWaitErr {
        NoScreen = "no_screen",
        TimedOut = "timed_out",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

typed::codes! {
    /// `screen-shot` 的码。
    pub enum ScreenShotErr {
        NoScreen = "no_screen",
        /// 要投给主人会话，这块屏却没有主人（截图照留）。
        NoOwner = "no_owner",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

/// 本体回的那一句 ⇒ 这条命令的码表（照那一句带的码；表外的归 `failed`）。
fn of<E: Codes>(fallback: fn(Said) -> E) -> impl Fn(Said) -> E {
    move |s| typed::of_fail_said(s, fallback, |_| None)
}

/// 别台：经池里那条连接问那台的后端（一次性子命令）；入参里的 `machine` 已换成那台的本机。
async fn there<C>(machine: &Machine, req: &C::Req, cx: &Cx) -> Result<C::Reply, Said>
where
    C: Command,
    C::Req: serde::Serialize,
    C::Reply: serde::de::DeserializeOwned,
{
    let name = machine.host_name().ok_or_else(|| {
        Said::new(
            "bad_args",
            crate::common::contract::malformed_said("`machine` must name a machine"),
        )
    })?;
    crate::dial::remote_ask::ask_json::<C>(
        name,
        req,
        &cx.tz,
        &crate::dial::remote_ask::REACH,
        &crate::dial::remote_ask::DialRemote,
    )
    .await
}

/// 本机那一半要阻塞的（起 · 收进程）挪到阻塞池上跑。
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, Said> + Send + 'static,
) -> Result<T, Said> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| Said::with_raw(copy_core::copy_text("beScreens.task.failed", &[]), e))?
}

/// `screen-open`：开一块屏。
pub struct ScreenOpenCmd;
impl Command for ScreenOpenCmd {
    const NAME: &'static str = "screen-open";
    type Req = ScreenOpenReq;
    type Reply = ScreenRow;
    type Err = ScreenOpenErr;
}
impl Handle for ScreenOpenCmd {
    type Needs = typed::needs::FilesOwn;
    async fn run(req: ScreenOpenReq, cx: Cx<Self::Needs>) -> Result<ScreenRow, ScreenOpenErr> {
        let (cx, (files, own)) = cx.split();
        let got = if req.machine.is_local() {
            let tz = cx.tz.clone();
            blocking(move || {
                let now = crate::common::time::now_ms();
                let row = ops::open(
                    &own,
                    &req,
                    now,
                    ops::session_path().as_deref(),
                    std::path::Path::new(ops::KVM),
                )?;
                let Some(op) = &req.operator else {
                    return Ok(row);
                };
                let sid = ops::task::start_operator(
                    &own,
                    &row.screen,
                    op.alias.as_deref(),
                    i64::try_from(now).unwrap_or(i64::MAX),
                    (skill::SCREENS.name, skill::SCREENS.files),
                    |s| task_face::start_session(files, &own, &tz, s),
                    |sid| task_face::stop_session(&tz, sid),
                    |id| ops::close(&own, id),
                )?;
                Ok(ScreenRow {
                    operator: Some(sid),
                    ..row
                })
            })
            .await
        } else {
            let here = ScreenOpenReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenOpenErr::Failed))
    }
}

/// `screen-close`：关一块屏。
pub struct ScreenCloseCmd;
impl Command for ScreenCloseCmd {
    const NAME: &'static str = "screen-close";
    type Req = ScreenReq;
    type Reply = ScreenClosed;
    type Err = ScreenErr;
}
impl Handle for ScreenCloseCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenReq, cx: Cx<Self::Needs>) -> Result<ScreenClosed, ScreenErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            let id = req.screen.clone();
            let tz = cx.tz.clone();
            blocking(move || {
                ops::task::stop_operator(&own, &id, |sid| task_face::stop_session(&tz, sid));
                ops::close(&own, &id).map(|()| ScreenClosed { screen: id })
            })
            .await
        } else {
            let here = ScreenReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenErr::Failed))
    }
}

/// `screen-list`：这台活着的屏。
pub struct ScreenListCmd;
impl Command for ScreenListCmd {
    const NAME: &'static str = "screen-list";
    type Req = ScreenListReq;
    type Reply = ScreenList;
    type Err = ScreenErr;
}
impl Handle for ScreenListCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenListReq, cx: Cx<Self::Needs>) -> Result<ScreenList, ScreenErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            blocking(move || {
                Ok(ScreenList {
                    screens: ops::list(&own),
                })
            })
            .await
        } else {
            there::<Self>(
                &req.machine,
                &ScreenListReq {
                    machine: Machine::local(),
                },
                &cx,
            )
            .await
        };
        got.map_err(of(ScreenErr::Failed))
    }
}

/// `screen-launch`：在屏上起一个程序（经一个托管终端）。
pub struct ScreenLaunchCmd;
impl Command for ScreenLaunchCmd {
    const NAME: &'static str = "screen-launch";
    type Req = ScreenLaunchReq;
    type Reply = ScreenLaunched;
    type Err = ScreenErr;
}
impl Handle for ScreenLaunchCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenLaunchReq, cx: Cx<Self::Needs>) -> Result<ScreenLaunched, ScreenErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            blocking(move || {
                ops::launch(&own, &req, crate::common::time::now_ms())
                    .map(|terminal| ScreenLaunched { terminal })
            })
            .await
        } else {
            let here = ScreenLaunchReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenErr::Failed))
    }
}

/// `screen-look`：这块屏此刻的样子。
pub struct ScreenLookCmd;
impl Command for ScreenLookCmd {
    const NAME: &'static str = "screen-look";
    type Req = ScreenReq;
    type Reply = ScreenLook;
    type Err = ScreenErr;
}
impl Handle for ScreenLookCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenReq, cx: Cx<Self::Needs>) -> Result<ScreenLook, ScreenErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::look(&own, &req.screen).await
        } else {
            let here = ScreenReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenErr::Failed))
    }
}

/// 投句那一下的发件端名（会话输入队那一格 `end`）。
const SHOT_END: &str = "screens";

/// 往这台一条会话的输入队投一句（经 sessions 帧面的公开面）。
fn put_line(own: &crate::platform::fs::Own, sid: &str, line: &str) -> Result<(), Said> {
    let now = crate::common::time::now_ms();
    put_as(own, sid, &format!("{SHOT_END}-{now}"), line)
}

/// 同 [`put_line`]，这一句的编号由调用方给（同一个编号再投只入队一次）。
fn put_as(own: &crate::platform::fs::Own, sid: &str, id: &str, line: &str) -> Result<(), Said> {
    use crate::sessions::public as face;
    let now = crate::common::time::now_ms();
    let req = cmd_wire::sessions::record::queue::SessionQueuePutReq {
        machine: Machine::local(),
        sid: sid.parse().map_err(|_| {
            Said::new(
                "bad_args",
                crate::common::contract::malformed_said("screen owner is not a session id"),
            )
        })?,
        id: id.to_string(),
        end: SHOT_END.to_string(),
        text: line.to_string(),
        attachments: Vec::new(),
        rewind: None,
    };
    let got = face::put_here(own, &req, now as i64, &face::cwd_here);
    crate::history::session_queue::moved();
    got.map(|_| ())
}

/// `screen-shot`：截一张（`give` ⇒ 投给这块屏的主人会话）。
pub struct ScreenShotCmd;
impl Command for ScreenShotCmd {
    const NAME: &'static str = "screen-shot";
    type Req = ScreenShotReq;
    type Reply = ScreenShot;
    type Err = ScreenShotErr;
}
impl Handle for ScreenShotCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenShotReq, cx: Cx<Self::Needs>) -> Result<ScreenShot, ScreenShotErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() && req.give {
            ops::give(&own, &req.screen, req.region, |sid, line| {
                put_line(&own, sid, line)
            })
            .await
        } else if req.machine.is_local() {
            ops::shot(&own, &req.screen, req.region).await
        } else {
            let here = ScreenShotReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenShotErr::Failed))
    }
}

/// `screen-act`：动一下（先过接手门）。
pub struct ScreenActCmd;
impl Command for ScreenActCmd {
    const NAME: &'static str = "screen-act";
    type Req = ScreenActReq;
    type Reply = ScreenActed;
    type Err = ScreenActErr;
}
impl Handle for ScreenActCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenActReq, cx: Cx<Self::Needs>) -> Result<ScreenActed, ScreenActErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::act(
                &own,
                &req.screen,
                req.target.as_deref(),
                &req.action,
                ops::session_path().as_deref(),
            )
            .await
        } else {
            let here = ScreenActReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenActErr::Failed))
    }
}

/// `screen-wait`：等画面不再变 · 等像这张图。
pub struct ScreenWaitCmd;
impl Command for ScreenWaitCmd {
    const NAME: &'static str = "screen-wait";
    type Req = ScreenWaitReq;
    type Reply = ScreenDone;
    type Err = ScreenWaitErr;
}
impl Handle for ScreenWaitCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenWaitReq, cx: Cx<Self::Needs>) -> Result<ScreenDone, ScreenWaitErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::wait(&own, &req.screen, &req.until, req.within_ms)
                .await
                .map(|()| ScreenDone {})
        } else {
            let here = ScreenWaitReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenWaitErr::Failed))
    }
}

/// `screen-hands`：这块屏人录下的几份。
pub struct ScreenHandsCmd;
impl Command for ScreenHandsCmd {
    const NAME: &'static str = "screen-hands";
    type Req = ScreenHandsReq;
    type Reply = ScreenHands;
    type Err = ScreenHandsErr;
}
impl Handle for ScreenHandsCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenHandsReq, cx: Cx<Self::Needs>) -> Result<ScreenHands, ScreenHandsErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::hands(&own, &req.screen, req.n)
        } else {
            let here = ScreenHandsReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenHandsErr::Failed))
    }
}

/// `screen-replay`：照人录下的一份回放，卡住就停。
pub struct ScreenReplayCmd;
impl Command for ScreenReplayCmd {
    const NAME: &'static str = "screen-replay";
    type Req = ScreenReplayReq;
    type Reply = ScreenReplayed;
    type Err = ScreenReplayErr;
}
impl Handle for ScreenReplayCmd {
    type Needs = typed::needs::Own;
    async fn run(
        req: ScreenReplayReq,
        cx: Cx<Self::Needs>,
    ) -> Result<ScreenReplayed, ScreenReplayErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::replay(&own, &req).await
        } else {
            let here = ScreenReplayReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(ScreenReplayErr::Failed))
    }
}

/// 投递：这块屏收好了、还没投的录制，投进操作者会话的输入队（没有操作者 ⇒ 主人会话；都没有 ⇒ 记 `nobody`），投了记上投给谁。
/// 在屏那台、持有那一条所在的进程里调：本机那条带 hold 的流收了（[`stream_face`]）· `--screen-attach --hold` 那一跳退了（[`hosted_process`]）。
pub fn deliver(own: &crate::platform::fs::Own, id: &str) {
    use backend_screens::hands;
    let owner = ops::task::deliver_to(own, id).unwrap_or_default();
    for row in hands::undelivered(own, id) {
        let to = if owner.is_empty() {
            hands::step::NOBODY.to_string()
        } else {
            let sep = copy_core::copy_text("kit.text.sep", &[]);
            let line = copy_core::copy_text(
                "beScreens.hands.delivered",
                &[
                    ("screen", id),
                    ("steps", &row.steps.to_string()),
                    ("params", &row.params.join(&sep)),
                    ("sop", &row.sop_path),
                    ("stepsPath", &row.steps_path),
                ],
            );
            match put_as(
                own,
                &owner,
                &format!("{SHOT_END}-hands-{id}-{}-{}", row.started_ms, row.n),
                &line,
            ) {
                Ok(()) => owner.clone(),
                Err(e) => {
                    tracing::warn!("屏 {id} 第 {} 份录制没投成：{}", row.n, e.logged());
                    continue;
                }
            }
        };
        if let Err(e) = hands::mark_delivered(own, id, row.n, &to) {
            tracing::warn!("屏 {id} 第 {} 份录制投了没记上：{}", row.n, e.logged());
        }
    }
}

/// 登记处托管进程那一格「跑它」：照旧交 `backend-screens` 跑；`--screen-attach <id> --hold` 那一跳跑完（持有结束、录制收好）再投递。
pub fn hosted_process(args: &[String], own: &crate::platform::Own) -> i32 {
    let code = backend_screens::hosted_process(args, own);
    if let [w, id, h] = args {
        if w == backend_screens::flag::ATTACH && h == backend_screens::flag::HOLD {
            deliver(own, id);
        }
    }
    code
}

typed::codes! {
    /// `android-*` 的码。
    pub enum AndroidErr {
        NoScreen = "no_screen",
        /// 这块屏开的时候没登记安卓。
        NotAndroid = "not_android",
        /// 别人持有输入（人接手了）：点 · 打一个都没送。
        HeldElsewhere = "held_elsewhere",
        /// adb 起不来 · 退非 0 · 吐的不是要的（原话进复制详情）。
        AdbFailed = "adb_failed",
        TimedOut = "timed_out",
        /// 别台那一支：机器名认不得（`cmd_wire::failed::UNKNOWN_MACHINE`，问远端那一跳照传）。
        UnknownMachine = "unknown_machine",
        Failed = "failed",
    }
}

/// `android-shot`：设备截图（存进那台屏的家），回路径与宽高。
pub struct AndroidShotCmd;
impl Command for AndroidShotCmd {
    const NAME: &'static str = "android-shot";
    type Req = ScreenReq;
    type Reply = AndroidShot;
    type Err = AndroidErr;
}
impl Handle for AndroidShotCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenReq, cx: Cx<Self::Needs>) -> Result<AndroidShot, AndroidErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::android_shot(&own, &req.screen).await
        } else {
            let here = ScreenReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(AndroidErr::Failed))
    }
}

/// `android-tap`：在设备像素点一下。
pub struct AndroidTapCmd;
impl Command for AndroidTapCmd {
    const NAME: &'static str = "android-tap";
    type Req = AndroidTapReq;
    type Reply = ScreenDone;
    type Err = AndroidErr;
}
impl Handle for AndroidTapCmd {
    type Needs = typed::needs::Own;
    async fn run(req: AndroidTapReq, cx: Cx<Self::Needs>) -> Result<ScreenDone, AndroidErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::android_tap(&own, &req.screen, req.x, req.y)
                .await
                .map(|()| ScreenDone {})
        } else {
            let here = AndroidTapReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(AndroidErr::Failed))
    }
}

/// `android-type`：打一段字。
pub struct AndroidTypeCmd;
impl Command for AndroidTypeCmd {
    const NAME: &'static str = "android-type";
    type Req = AndroidTypeReq;
    type Reply = ScreenDone;
    type Err = AndroidErr;
}
impl Handle for AndroidTypeCmd {
    type Needs = typed::needs::Own;
    async fn run(req: AndroidTypeReq, cx: Cx<Self::Needs>) -> Result<ScreenDone, AndroidErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::android_type(&own, &req.screen, &req.text)
                .await
                .map(|()| ScreenDone {})
        } else {
            let here = AndroidTypeReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(AndroidErr::Failed))
    }
}

/// `android-tree`：读控件树。
pub struct AndroidTreeCmd;
impl Command for AndroidTreeCmd {
    const NAME: &'static str = "android-tree";
    type Req = ScreenReq;
    type Reply = AndroidTree;
    type Err = AndroidErr;
}
impl Handle for AndroidTreeCmd {
    type Needs = typed::needs::Own;
    async fn run(req: ScreenReq, cx: Cx<Self::Needs>) -> Result<AndroidTree, AndroidErr> {
        let (cx, own) = cx.split();
        let got = if req.machine.is_local() {
            ops::android_tree(&own, &req.screen).await
        } else {
            let here = ScreenReq {
                machine: Machine::local(),
                ..req.clone()
            };
            there::<Self>(&req.machine, &here, &cx).await
        };
        got.map_err(of(AndroidErr::Failed))
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/faces/screens_codes_tests.rs"]
mod screens_codes_tests;
