//! **聊天附件草稿那一圈**：问收不收 → 逐块送进那台暂存区 → 提交 ⇒ 编号；断了回排队、等连上；那台不收的标上。
//! 桌面（本机后端替界面走）与手机（嵌的核心）同一份；问那台的几口经 [`Upload`] 由宿主接，宿主只搬答、不判份数。
//! 这一圈自己只写一句：问收不收答的份数与问的对不上，那一句是 `reason.content.unparsable`（[`pump`] 判）；别的字都由宿主交进来。

use cmd_wire::files::transfer::Staged;
use cmd_wire::sessions::record::attachment::{
    AttachCardPhase, AttachItem, AttachLocal, AttachVerdict, AttachWant, AttachWantCard,
};
use std::future::Future;
use std::sync::{Mutex, MutexGuard};

/// 草稿里的一张卡：键（宿主编，这一排里不重）· 名字 · 字节 · 是不是目录 · 此刻在哪一步 · 落好的编号 · 已送字节。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub key: String,
    pub name: String,
    pub bytes: u64,
    pub dir: bool,
    pub phase: AttachCardPhase,
    /// 落好了 ⇒ 那台回的编号（送那一句时交它）。
    pub id: Option<String>,
    /// 传输中 ⇒ 已送字节。
    pub done: u64,
    /// 送完了、提交那一下断了（那台可能已经落好）⇒ 那一份暂存：连上后照同一个键直接再提交（提交是带键的，那台认得出同一份），
    /// 不重送、不换键。别的结局 ⇒ `None`，下一回从送块起。
    pub staged: Option<Staged>,
}

/// 一步没成是怎么没成的（宿主把它那一形的失败分进这几档）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// 那台不收这一份（问收不收的答）：那台写好的一句。
    Refused { said: String },
    /// 断了：断开 · 超时 · 流撤了同一档。
    Cut,
    /// 那台的错（送块 · 提交 · 问收不收没成）：那一句。
    Failed { said: String },
    /// 本机那一份读不动（副本没了 · 开不了）。
    Unreadable,
    /// 用户撤了这一份（✕）。
    Stopped,
}

/// 一步的结局：这张卡落到哪一步（`None` ⇒ 卡已撤、不落）· 要不要停下等连上。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settled {
    pub phase: Option<AttachCardPhase>,
    pub wait: bool,
}

/// **结局表**：同一种没成，不论在哪一步、哪一端，落同一结局。
pub fn settle(end: &Ended) -> Settled {
    let (phase, wait) = match end {
        Ended::Refused { said } => (Some(AttachCardPhase::Refused { said: said.clone() }), false),
        Ended::Cut => (Some(AttachCardPhase::Queued), true),
        Ended::Failed { said } => (Some(AttachCardPhase::Failed { said: said.clone() }), false),
        Ended::Unreadable => (Some(AttachCardPhase::Lost), false),
        Ended::Stopped => (None, false),
    };
    Settled { phase, wait }
}

/// 一条会话那一排：卡（按先后）· 断着等连上没有 · 在不在跑 · 本机这边的错。
#[derive(Debug, Default)]
pub struct Tray {
    cards: Vec<Card>,
    cut: bool,
    running: bool,
    local: Option<AttachLocal>,
}

impl Tray {
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// 断着、等连上。
    pub fn cut(&self) -> bool {
        self.cut
    }

    /// 加一份（排队）；本机这边的错收掉。
    pub fn add(&mut self, key: String, name: String, bytes: u64, dir: bool) {
        self.local = None;
        self.cards.push(Card {
            key,
            name,
            bytes,
            dir,
            phase: AttachCardPhase::Queued,
            id: None,
            done: 0,
            staged: None,
        });
    }

    /// 照本机记着的摆回一份（进程没了再开）：带编号 ⇒ 已落好、不重传。
    pub fn restore(&mut self, key: String, name: String, bytes: u64, id: Option<String>) {
        let phase = if id.is_some() {
            AttachCardPhase::Landed
        } else {
            AttachCardPhase::Queued
        };
        self.cards.push(Card {
            key,
            name,
            bytes,
            dir: false,
            phase,
            id,
            done: 0,
            staged: None,
        });
    }

    /// ✕ 一份：交回撤掉的那张（在传 ⇒ 宿主撤那一趟；落好了 ⇒ 宿主让那台删掉那个编号）。
    pub fn remove(&mut self, key: &str) -> Option<Card> {
        self.local = None;
        let i = self.cards.iter().position(|c| c.key == key)?;
        Some(self.cards.remove(i))
    }

    /// ［重试］：失败 · 本机副本开不了的回排队；断着的也再试一次。
    pub fn retry(&mut self) {
        self.cut = false;
        for c in &mut self.cards {
            if matches!(
                c.phase,
                AttachCardPhase::Failed { .. } | AttachCardPhase::Lost
            ) {
                c.phase = AttachCardPhase::Queued;
            }
        }
    }

    /// 连上了（流通了 · 换了一条流）：排队的接着传。
    pub fn up(&mut self) {
        self.cut = false;
    }

    /// 本机这边的错（存不下 · 没有相机）：下一次加 · 撤就收掉。
    pub fn local(&mut self, why: Option<AttachLocal>) {
        self.local = why;
    }

    /// 全落好了（没有卡也算）。
    pub fn ready(&self) -> bool {
        self.cards
            .iter()
            .all(|c| c.phase == AttachCardPhase::Landed)
    }

    /// 不看这一排了（屏关了）：卡全撤掉。在跑的那一圈下一步就收场，在传的那一份落好了照「卡已撤」让那台删掉。
    pub fn close(&mut self) {
        self.cards.clear();
    }

    /// 发出去那一下：全落好了 ⇒ 编号（按先后）、那一排清空；还有没落好的 ⇒ `None`。
    pub fn take(&mut self) -> Option<Vec<String>> {
        if !self.ready() {
            return None;
        }
        let ids = self.cards.drain(..).filter_map(|c| c.id).collect();
        Some(ids)
    }

    /// 交 face-core 写字的那一份；`offline` 是那台离线那一句，只在有排队的、又断着时带上。
    pub fn want(&self, offline: Option<&str>) -> AttachWant {
        let queued = self
            .cards
            .iter()
            .any(|c| c.phase == AttachCardPhase::Queued);
        AttachWant {
            cards: self
                .cards
                .iter()
                .map(|c| AttachWantCard {
                    name: c.name.clone(),
                    phase: c.phase.clone(),
                })
                .collect(),
            offline: offline.filter(|_| queued && self.cut).map(str::to_string),
            local: self.local,
        }
    }

    fn card(&mut self, key: &str) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.key == key)
    }

    /// 照结局表落一张卡；结局要等连上 ⇒ 记断着。
    fn settle(&mut self, key: &str, end: &Ended) {
        let s = settle(end);
        if s.wait {
            self.cut = true;
        }
        if let (Some(phase), Some(c)) = (s.phase, self.card(key)) {
            c.phase = phase;
            c.done = 0;
        }
    }
}

/// 问那台的几口（宿主接：桌面经那台常驻流、手机经这台常驻流）＋ 那一排变了交给谁。
pub trait Upload {
    /// 问收不收：答与 `items` 同序同数，宿主照搬那台的答；对不上由 [`pump`] 当那台的错。
    fn check(
        &self,
        items: &[AttachItem],
    ) -> impl Future<Output = Result<Vec<AttachVerdict>, Ended>> + Send;
    /// 那一份逐块送进那台暂存区；`moved` 逐块报已送字节。撤了（宿主那一份撤的旗）⇒ [`Ended::Stopped`]。
    fn stage(
        &self,
        card: &Card,
        moved: &mut (dyn FnMut(u64) + Send),
    ) -> impl Future<Output = Result<Staged, Ended>> + Send;
    /// 提交 ⇒ 那台回的编号。
    fn commit(
        &self,
        card: &Card,
        staged: &Staged,
    ) -> impl Future<Output = Result<String, Ended>> + Send;
    /// 落好了才发现卡已撤：让那台删掉那个编号（删不掉交那台的孤儿扫）。
    fn drop_landed(&self, id: &str) -> impl Future<Output = ()> + Send;
    /// 那一排变了。
    fn changed(&self, tray: &Tray);
}

fn lock(t: &Mutex<Tray>) -> MutexGuard<'_, Tray> {
    t.lock().unwrap_or_else(|e| e.into_inner())
}

/// 这一圈：每传一份前整排（不收的除外）问一次收不收 → 排在最前的那一份送块 → 提交；一份一份来，断了停下等 [`Tray::up`]。
/// 已经有一圈在跑 ⇒ 当场回（那一圈每一步都重读名单，新加的自然排上）。宿主在加 · 重试 · 连上之后各叫一次。
pub async fn pump<U: Upload + Sync>(tray: &Mutex<Tray>, up: &U) {
    {
        let mut t = lock(tray);
        if t.running {
            return;
        }
        t.running = true;
    }
    loop {
        // 整排问一次（没有排队的 · 断着 ⇒ 这一圈收场；收场与「还有没有活」同一把锁里判，不漏后来加的）。
        let asked: Vec<Card> = {
            let mut t = lock(tray);
            let asked: Vec<Card> = t
                .cards
                .iter()
                .filter(|c| !matches!(c.phase, AttachCardPhase::Refused { .. }))
                .cloned()
                .collect();
            if t.cut || !asked.iter().any(|c| c.phase == AttachCardPhase::Queued) {
                t.running = false;
                return;
            }
            asked
        };
        let items: Vec<AttachItem> = asked
            .iter()
            .map(|c| AttachItem {
                name: c.name.clone(),
                bytes: c.bytes,
                dir: c.dir,
            })
            .collect();
        let got = up.check(&items).await;
        {
            let mut t = lock(tray);
            match got {
                Ok(verdicts) if verdicts.len() == asked.len() => {
                    // 落好了的只为让那台照总量算，答落不到它身上（编号已在那台）。
                    for (c, v) in asked.iter().zip(verdicts) {
                        if !v.ok && c.phase != AttachCardPhase::Landed {
                            let said = v.said.unwrap_or_default();
                            t.settle(&c.key, &Ended::Refused { said });
                        }
                    }
                }
                other => {
                    // 份数对不上 ⇒ 读不懂那台的答：当问收不收没成，原因是那一句。
                    let end = other.err().unwrap_or_else(|| Ended::Failed {
                        said: copy_core::copy_text("reason.content.unparsable", &[]),
                    });
                    for c in asked.iter().filter(|c| c.phase == AttachCardPhase::Queued) {
                        t.settle(&c.key, &end);
                    }
                }
            }
            up.changed(&t);
        }
        // 排在最前的那一份开传。
        let card = {
            let mut t = lock(tray);
            if t.cut {
                continue;
            }
            let Some(c) = t
                .cards
                .iter_mut()
                .find(|c| c.phase == AttachCardPhase::Queued)
            else {
                continue;
            };
            c.phase = AttachCardPhase::Moving;
            c.done = 0;
            let card = c.clone();
            up.changed(&t);
            card
        };
        let mut moved = |done: u64| {
            let mut t = lock(tray);
            if let Some(c) = t.card(&card.key) {
                c.done = done;
                up.changed(&t);
            }
        };
        // 上回提交断了 ⇒ 照那一份暂存直接再提交（同一个键）；否则送块 → 提交。
        let (staged, got) = match card.staged.clone() {
            Some(s) => {
                // 块都已在那台：进度照满。
                moved(s.bytes);
                let got = up.commit(&card, &s).await;
                (Some(s), got)
            }
            None => match up.stage(&card, &mut moved).await {
                Ok(s) => {
                    let got = up.commit(&card, &s).await;
                    (Some(s), got)
                }
                Err(e) => (None, Err(e)),
            },
        };
        let orphan = {
            let mut t = lock(tray);
            let orphan = match (&got, t.card(&card.key)) {
                (Ok(id), None) => Some(id.clone()),
                (_, None) => None,
                (Ok(id), Some(c)) => {
                    c.phase = AttachCardPhase::Landed;
                    c.id = Some(id.clone());
                    c.done = 0;
                    c.staged = None;
                    None
                }
                (Err(e), Some(c)) => {
                    // 送完了、提交断了 ⇒ 留着那一份暂存等连上再交；别的结局下一回从送块起。
                    c.staged = staged.filter(|_| *e == Ended::Cut);
                    t.settle(&card.key, e);
                    None
                }
            };
            up.changed(&t);
            orphan
        };
        if let Some(id) = orphan {
            up.drop_landed(&id).await;
        }
    }
}
