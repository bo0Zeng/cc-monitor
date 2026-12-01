//! 录语义：人持有期间经过的输入按「一步」记（[`cut`]），交回时写出 `hands/<n>/steps.json` · `sop.md` · 关键截图；
//! `screen-replay` 照它回放（[`replay`]）。控件树从适配来（[`tree`] 的形状，[`atspi`] · [`canvas`] 两种）。
//!
//! 谁喂：搬字节那一段（`attach::pump_recorded`）里持有者那一条过了门的输入逐条交 [`feed`]；那一条收了 ⇒ [`end`]。
//! 一块屏同一时刻至多一份进行中的录制，住进程里一张表。投递归用它的一方（帧面），这里只交「收好了还没投的」与记上投给谁。

pub mod canvas;
pub mod cut;
pub mod replay;
pub mod sop;
pub mod step;
pub mod template;
pub mod tree;

#[cfg(target_os = "linux")]
pub(crate) mod atspi;

use crate::platform::fs::{Own, OwnPath, Ro};
use crate::rfb::Rfb;
use copy_core::said::Said;
use cut::{Cut, Eyes, Sight};
use std::collections::BTreeMap;
use step::Hands;
use template::Frame;
use tree::{Tree, Window};

/// 一份录制里那两份的文件名。
pub const STEPS: &str = "steps.json";
pub const SOP: &str = "sop.md";
/// `screen-look` 编号连框记在这一份（家里 `hands/look.json`）。
const LOOK: &str = "look.json";
/// 取一次 AT-SPI 树（连总线 · 走一遍）的总期限。
const ATSPI_WITHIN_MS: u64 = 3_000;
/// 读这几份的上限。
const READ_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 16 << 20,
    over: cap_core::Over::Reject,
};
/// 录制那几份的声明（落点 · 读上限照声明表）。
const STEPS_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_HANDS_FILE);
const SOP_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_SOP_FILE);
const IMAGE_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_HANDS_IMAGE_FILE);
const LOOK_DOC: crate::common::own_state::Doc<Vec<u8>> =
    crate::common::own_state::Doc::of(&relay_route_core::SCREEN_LOOK_FILE);

fn now() -> i64 {
    crate::common::time::now_ms() as i64
}

/// 一块真屏的眼与手：截整屏 · 取控件树（AT-SPI，没有 ⇒ 画布）· 问窗口 · 动 · 等。
pub struct Live {
    own: Own,
    id: String,
    facts: crate::home::Facts,
    path: Option<std::ffi::OsString>,
    /// 这份录制的目录（回放读模板用）。
    dir: Option<std::path::PathBuf>,
    #[cfg(target_os = "linux")]
    atspi: Option<Option<atspi::Atspi>>,
}

impl Live {
    /// 屏不在 ⇒ `None`。
    pub fn new(own: &Own, id: &str) -> Option<Live> {
        let facts = crate::home::find(own, id)?;
        Some(Live {
            own: own.clone(),
            id: id.to_string(),
            facts,
            path: crate::platform::shell::probe_path().map(std::ffi::OsString::from),
            dir: None,
            #[cfg(target_os = "linux")]
            atspi: None,
        })
    }

    fn display(&self) -> canvas::Display {
        canvas::Display {
            display: self.facts.display,
            xauth: self.facts.xauth.clone(),
        }
    }

    async fn frame(&self) -> Frame {
        let Ok(sock) = crate::home::sock_of(&self.own, &self.id) else {
            return Frame::default();
        };
        match Rfb::connect(&sock).await {
            Ok(mut rfb) => {
                let f = match rfb.full_frame().await {
                    Ok(()) => Frame::from_bgra(&rfb.pixels, rfb.width, rfb.height),
                    Err(_) => Frame::default(),
                };
                rfb.close().await;
                f
            }
            Err(_) => Frame::default(),
        }
    }

    #[cfg(target_os = "linux")]
    async fn structured(&mut self) -> Option<Tree> {
        // 连接失败不记成「没有」：无障碍总线是头一回有人问才起的，下一回再连。
        if !matches!(self.atspi, Some(Some(_))) {
            self.atspi = timeout(ATSPI_WITHIN_MS, atspi::Atspi::connect(&self.facts.bus))
                .await
                .map(Some)
                .unwrap_or(Some(None));
        }
        let got = match self.atspi.as_ref() {
            // 整棵树一个总期限：某个程序不答，这一下就当没有树（落画布），不把搬字节那一段挂住。
            Some(Some(a)) => timeout(ATSPI_WITHIN_MS, a.tree()).await.flatten(),
            _ => None,
        };
        if got.is_none() {
            // 总线断了 · 超时 ⇒ 下一回重连。
            self.atspi = None;
        }
        got
    }

    #[cfg(not(target_os = "linux"))]
    async fn structured(&mut self) -> Option<Tree> {
        None
    }

    async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static, or: T) -> T {
        tokio::task::spawn_blocking(f).await.unwrap_or(or)
    }
}

impl Eyes for Live {
    async fn look(&mut self, at: Option<(i32, i32)>) -> Sight {
        let frame = self.frame().await;
        let tree = match self.structured().await {
            Some(t) => t,
            None => {
                let (f, p) = (frame.clone(), self.path.clone());
                Live::blocking(move || canvas::snapshot(&f, p.as_deref()), Tree::default()).await
            }
        };
        let window_at = if tree.adapter == tree::ATSPI {
            at.and_then(|(x, y)| tree.hit(x, y).map(|w| w.window.clone()))
        } else {
            let (d, p) = (self.display(), self.path.clone());
            Live::blocking(move || canvas::window_at(&d, p.as_deref()), None).await
        };
        Sight {
            tree,
            frame,
            window_at,
        }
    }
}

/// 一块屏此刻进行中的录制。外面那一张表只在找 · 放的那一下锁（不跨等待）；每块屏一把自己的锁，录一块屏不挡别的屏。
type Slot = std::sync::Arc<tokio::sync::Mutex<Option<Cut<Live>>>>;
static RECORDING: std::sync::Mutex<BTreeMap<String, Slot>> = std::sync::Mutex::new(BTreeMap::new());

fn slot(id: &str) -> Slot {
    let mut map = RECORDING.lock().unwrap_or_else(|p| p.into_inner());
    map.entry(id.to_string()).or_default().clone()
}

/// 家里 `hands/` 底下第 n 份的目录（不建）。
fn dir_of(own: &Own, id: &str, n: u32) -> Result<OwnPath, Said> {
    crate::home::hands_of(own, id)?.join(&n.to_string())
}

/// 家里 `hands/` 底下已有的录制号（目录名是数字的那几个），从小到大。
fn numbers(own: &Own, id: &str) -> Vec<u32> {
    let mut ns: Vec<u32> = crate::home::hands_of(own, id)
        .ok()
        .and_then(|d| Ro::read_dir(d.as_path()).ok())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_string_lossy().parse::<u32>().ok())
                .collect()
        })
        .unwrap_or_default();
    ns.sort_unstable();
    ns
}

/// 占下一份的号：已有的最大号 ＋ 1，当场建出它的目录（别的进程再数就数到它之后）。
fn take_n(own: &Own, id: &str) -> Option<u32> {
    let n = numbers(own, id).last().copied().unwrap_or(0) + 1;
    let dir = dir_of(own, id, n).ok()?;
    own.own_dir(&dir).ok()?;
    Some(n)
}

/// 喂一条过了门的输入消息（持有者那一条）。指针 · 按键以外的不管。头一条来时开一份录制。
pub async fn feed(own: &Own, id: &str, msg: &[u8]) {
    if cut::input_of(msg).is_none() {
        return;
    }
    let slot = slot(id);
    let mut cur = slot.lock().await;
    if cur.is_none() {
        let (Some(live), Some(n)) = (Live::new(own, id), take_n(own, id)) else {
            return;
        };
        *cur = Some(Cut::new(live, id, n, now()));
    }
    let Some(cut) = cur.as_mut() else { return };
    if cut.feed(msg, now()).await {
        if let Err(e) = save(own, id, &mut cut.hands, &mut cut.images) {
            tracing::warn!("屏 {id} 的录制没写成：{}", e.logged());
        }
    }
}

/// 持有那一条收了：收这份录制（一步都没有的不留）。屏已经没了（关屏时那一条还连着）⇒ 不落盘。
pub async fn end(own: &Own, id: &str) {
    let slot = slot(id);
    let Some(mut cut) = slot.lock().await.take() else {
        return;
    };
    cut.finish(now()).await;
    let gone = crate::home::find(own, id).is_none();
    if cut.hands.steps.is_empty() || gone {
        if let (false, Ok(dir)) = (gone, dir_of(own, id, cut.hands.n)) {
            if let Ok(Some(lock)) = own.try_lock(&dir) {
                if let Err(e) = own.clear_dir(&dir, &lock) {
                    tracing::debug!("屏 {id} 空录制的目录没删掉：{e}");
                }
            }
        }
        return;
    }
    if let Err(e) = save(own, id, &mut cut.hands, &mut cut.images) {
        tracing::warn!("屏 {id} 的录制没收成：{}", e.logged());
    }
}

/// 持有那一条的守卫：正常收尾调 [`EndOnDrop::end`]；没调就被丢掉（流被撤）⇒ 落地时另起一趟收。
pub struct EndOnDrop {
    own: Own,
    id: String,
    done: bool,
}

impl EndOnDrop {
    pub fn new(own: &Own, id: &str) -> EndOnDrop {
        EndOnDrop {
            own: own.clone(),
            id: id.to_string(),
            done: false,
        }
    }

    pub async fn end(&mut self) {
        self.done = true;
        end(&self.own, &self.id).await;
    }
}

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let (own, id) = (self.own.clone(), std::mem::take(&mut self.id));
            drop(rt.spawn(async move { end(&own, &id).await }));
        }
    }
}

/// 落盘：图（攒着的那几张）· `steps.json` · `sop.md`。
pub fn save(
    own: &Own,
    id: &str,
    h: &mut Hands,
    images: &mut Vec<(String, Frame)>,
) -> Result<(), Said> {
    let layer = crate::home::hands_of(own, id)?;
    own.own_dir(&layer)?;
    let dir = dir_of(own, id, h.n)?;
    own.own_dir(&dir)?;
    let held = own.lock(&dir)?;
    for (name, f) in images.drain(..) {
        own.write(&dir.join(&name)?, &held, &template::encode(&f)?)?;
        tracing::debug!("录制的图：{name}（{}）", IMAGE_DOC.rel);
    }
    write_hands(own, &dir, &held, h)
}

fn write_hands(
    own: &Own,
    dir: &OwnPath,
    held: &crate::platform::fs::OwnLock,
    h: &Hands,
) -> Result<(), Said> {
    let json = serde_json::to_vec_pretty(h)
        .map_err(|e| Said::with_raw(copy_core::copy_text("beScreens.hands.writeFailed", &[]), e))?;
    own.write(&dir.join(STEPS)?, held, &json)?;
    own.write(&dir.join(SOP)?, held, sop::render(h).as_bytes())?;
    tracing::debug!(
        "录制写好了：{}（{} · {}）",
        dir.as_path().display(),
        STEPS_DOC.rel,
        SOP_DOC.rel
    );
    Ok(())
}

/// 读第 n 份。
pub fn read(own: &Own, id: &str, n: u32) -> Option<Hands> {
    let p = dir_of(own, id, n).ok()?.join(STEPS).ok()?;
    let bytes = Ro::read_capped(p.as_path(), READ_CAP).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// 名单里一份录制。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub n: u32,
    /// 这一份几时开录的（同名的屏重开后号会从 1 再数，投递的编号带上它才不撞）。
    pub started_ms: i64,
    pub steps: usize,
    pub params: Vec<String>,
    pub steps_path: String,
    pub sop_path: String,
    pub closed: bool,
    pub delivered: String,
}

/// 这块屏的录制，按号排；给 n 只列那一份。
pub fn list(own: &Own, id: &str, only: Option<u32>) -> Vec<Row> {
    numbers(own, id)
        .into_iter()
        .filter(|n| only.is_none_or(|o| o == *n))
        .filter_map(|n| {
            let h = read(own, id, n)?;
            let dir = dir_of(own, id, n).ok()?;
            Some(Row {
                n,
                started_ms: h.started_ms,
                steps: h.steps.len(),
                params: h.params.iter().map(|p| p.name.clone()).collect(),
                steps_path: dir.as_path().join(STEPS).display().to_string(),
                sop_path: dir.as_path().join(SOP).display().to_string(),
                closed: h.closed,
                delivered: h.delivered,
            })
        })
        .collect()
}

/// 收好了、还没投的那几份。
pub fn undelivered(own: &Own, id: &str) -> Vec<Row> {
    list(own, id, None)
        .into_iter()
        .filter(|r| r.closed && r.delivered.is_empty())
        .collect()
}

/// 记上第 n 份投给了谁（[`step::NOBODY`] ＝ 没有可投的）。
pub fn mark_delivered(own: &Own, id: &str, n: u32, to: &str) -> Result<(), Said> {
    let dir = dir_of(own, id, n)?;
    let held = own.lock(&dir)?;
    let mut h = read(own, id, n).ok_or_else(|| {
        Said::from(copy_core::copy_text(
            "beScreens.hands.none",
            &[("n", &n.to_string())],
        ))
    })?;
    h.delivered = to.to_string();
    write_hands(own, &dir, &held, &h)
}

/// 看一眼得到的控件清单：适配名 ＋ 一行一个。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Looked {
    pub adapter: String,
    pub rows: Vec<String>,
}

/// `look.json` 一项：编号 → 框。
#[derive(serde::Serialize, serde::Deserialize)]
struct Numbered {
    n: usize,
    rect: tree::Rect,
}

/// 控件清单（编号连框记进 `hands/look.json`）。
pub async fn look(own: &Own, id: &str) -> Result<Looked, Said> {
    let mut live = Live::new(own, id).ok_or_else(|| {
        Said::new(
            "no_screen",
            copy_core::copy_text("beScreens.screen.none", &[("id", id)]),
        )
    })?;
    let sight = live.look(None).await;
    let listed = sight.tree.listed(sight.frame.w, sight.frame.h);
    let rows = sight.tree.rows(sight.frame.w, sight.frame.h);
    let numbered: Vec<Numbered> = listed
        .iter()
        .enumerate()
        .map(|(i, w)| Numbered {
            n: i + 1,
            rect: w.rect,
        })
        .collect();
    let layer = crate::home::hands_of(own, id)?;
    own.own_dir(&layer)?;
    let held = own.lock(&layer)?;
    let json = serde_json::to_vec(&numbered)
        .map_err(|e| Said::with_raw(copy_core::copy_text("beScreens.hands.writeFailed", &[]), e))?;
    own.write(&layer.join(LOOK)?, &held, &json)?;
    tracing::debug!("控件清单记下了（{}）", LOOK_DOC.rel);
    Ok(Looked {
        adapter: sight.tree.adapter,
        rows,
    })
}

/// 焦点落在的那个控件：控件清单那一行（`tree::row`），编号照 `look.json`。
/// 只取结构化的树（不截图、不落画布）；交不出树 · 没有有焦点的 ⇒ `None`。
/// 框不在 `look.json` 里 ⇒ 接在最大号后面补一项写回（没有这一份 ⇒ 从 1 起建）；已有的号一个不动。
pub async fn focus(own: &Own, id: &str) -> Option<String> {
    let mut live = Live::new(own, id)?;
    let tree = live.structured().await?;
    let w = tree.focused()?;
    let layer = crate::home::hands_of(own, id).ok()?;
    own.own_dir(&layer).ok()?;
    let held = own.lock(&layer).ok()?;
    let path = layer.join(LOOK).ok()?;
    // 没有这一份 ⇒ 从空起；读不出 · 解不开 ⇒ 不碰它（已有的号一个不动），焦点这一格回空。
    let mut all: Vec<Numbered> = if path.as_path().exists() {
        let bytes = Ro::read_capped(path.as_path(), READ_CAP).ok()?;
        serde_json::from_slice(&bytes).ok()?
    } else {
        Vec::new()
    };
    let n = match all.iter().find(|x| x.rect == w.rect) {
        Some(x) => x.n,
        None => {
            let n = all.iter().map(|x| x.n).max().unwrap_or(0) + 1;
            all.push(Numbered { n, rect: w.rect });
            // 写不进 ⇒ 这一号 target 认不出：不交一个用不了的号（记一笔，焦点这一格回空）。
            let wrote = serde_json::to_vec(&all)
                .map_err(|e| e.to_string())
                .and_then(|json| own.write(&path, &held, &json).map_err(|e| e.said));
            if let Err(e) = wrote {
                tracing::warn!("焦点那一号记不进 {}：{e}", LOOK_DOC.rel);
                return None;
            }
            n
        }
    };
    Some(tree::row(n, w))
}

/// `#编号` → 上一次看到的那个框的中心；不是这一形或没有这一号 ⇒ `None`。
pub fn point_of(own: &Own, id: &str, target: &str) -> Option<(u16, u16)> {
    let n: usize = target.strip_prefix('#')?.trim().parse().ok()?;
    let p = crate::home::hands_of(own, id).ok()?.join(LOOK).ok()?;
    let bytes = Ro::read_capped(p.as_path(), READ_CAP).ok()?;
    let all: Vec<Numbered> = serde_json::from_slice(&bytes).ok()?;
    let r = all.into_iter().find(|x| x.n == n)?.rect;
    let (x, y) = r.center();
    Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
}

/// 照第 n 份回放（真屏）。
pub async fn replay(
    own: &Own,
    id: &str,
    n: u32,
    params: &BTreeMap<String, String>,
    from: Option<u32>,
    until: Option<u32>,
) -> Result<replay::Replayed, Said> {
    let mut live = Live::new(own, id).ok_or_else(|| {
        Said::new(
            "no_screen",
            copy_core::copy_text("beScreens.screen.none", &[("id", id)]),
        )
    })?;
    let h = read(own, id, n).ok_or_else(|| {
        Said::new(
            "no_hands",
            copy_core::copy_text("beScreens.hands.none", &[("n", &n.to_string())]),
        )
    })?;
    live.dir = dir_of(own, id, n).ok().map(|d| d.as_path().to_path_buf());
    replay::run(&mut live, &h, params, from, until).await
}

impl replay::Hand for Live {
    async fn act(&mut self, a: &crate::act::Act) -> Result<(), Said> {
        crate::act::act(&self.own, &self.id, a).await
    }

    async fn changed(&mut self, within_ms: u64) -> bool {
        // 连不到屏也照期限等（不原地空转），到了回「没变」。
        let rfb = match crate::home::sock_of(&self.own, &self.id) {
            Ok(sock) => Rfb::connect(&sock).await.ok(),
            Err(_) => None,
        };
        let Some(mut rfb) = rfb else {
            let _ = timeout(within_ms, std::future::pending::<()>()).await;
            return false;
        };
        let ok = rfb.full_frame().await.is_ok()
            && matches!(timeout(within_ms, rfb.next_change()).await, Some(Ok(_)));
        rfb.close().await;
        ok
    }

    fn held(&self) -> bool {
        crate::hold::held(&self.own, &self.id)
    }

    async fn wait_free(&mut self, within_ms: u64) -> bool {
        if !crate::hold::held(&self.own, &self.id) {
            return true;
        }
        // 等的是锁放掉那一下本身（持有者交回 · 被杀都算），不隔一段再问：专门起一条线程拿一次等的那一种锁、拿到当场放
        // （不占运行时的阻塞池）。到期 ⇒ 不再等它；那一条留着，锁一放它拿到当场放、自己退。
        let (own, id) = (self.own.clone(), self.id.clone());
        let (tx, freed) = tokio::sync::oneshot::channel::<bool>();
        std::thread::spawn(move || {
            use copy_core::Discard as _;
            tx.send(crate::hold::wait_released(&own, &id).is_ok())
                .discard(copy_core::Why::PeerGone); // 等的那一方到期走了就没人要这一下
        });
        matches!(timeout(within_ms, freed).await, Some(Ok(true)))
    }

    async fn window_named(&mut self, title: &str) -> Option<Window> {
        let (d, p, t) = (self.display(), self.path.clone(), title.to_string());
        Live::blocking(move || canvas::window_named(&d, &t, p.as_deref()), None).await
    }

    fn template(&self, file: &str) -> Option<Frame> {
        let p = self.dir.as_ref()?.join(file);
        template::decode(&Ro::read_capped(&p, READ_CAP).ok()?).ok()
    }

    async fn shot(&mut self) -> String {
        crate::look::shot(&self.own, &self.id, None)
            .await
            .map(|s| s.path)
            .unwrap_or_default()
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "回放的有界等待：等画面变（找目标时至多 `replay::RELOOK_MS` 再看一眼，限在那一步的期限内）· 等交回（等锁放掉那一下，一次等到期限，不隔段再问）"
)]
async fn timeout<T>(within_ms: u64, f: impl std::future::Future<Output = T>) -> Option<T> {
    tokio::time::timeout(std::time::Duration::from_millis(within_ms), f)
        .await
        .ok()
}
