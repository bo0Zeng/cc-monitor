//! 批与在飞账（`Queue`，`Engine` 持有）：每 (会话, 语言) 可以排好几批、按先后发，同一时刻最多一发在飞。
//! 最末那一批开着收段：它抽出来的字 UTF-8 字节数 ≥ [`SEAL_BYTES`] 就封口、到点，之后来的段开下一批；开着的那一批 [`QUIET_MS`] 没有新的就到点。
//! 排着 · 在飞都按 (会话, 记录 id, at, 语言) 记，语言是排进去那一刻定的。下面几个口子都是 `Engine` 的方法。

use super::engine::Engine;
use super::extract::{extract, Extracted};
use super::shot::{Seg, Shot};
use super::unit::{digest, units};
use cmd_wire::translate::{Lang, TranslateAt, TranslateUnit};
use serde_json::Value;

/// 攒够这么多字（UTF-8 字节）就封口、不等。
pub const SEAL_BYTES: usize = 12288;
/// 开着的那一批这么久（毫秒）没有新段就到点。
pub const QUIET_MS: u64 = 300;

type Key = (String, Lang);
type SegKey = (String, String, TranslateAt, Lang);

struct Batch {
    sid: String,
    lang: Lang,
    segs: Vec<Seg>,
    bytes: usize,
    last_ms: u64,
    sealed: bool,
}

impl Batch {
    fn due_at(&self) -> u64 {
        if self.sealed {
            0
        } else {
            self.last_ms + QUIET_MS
        }
    }
}

/// 那一本账。
#[derive(Default)]
pub struct Queue {
    /// 按建的先后。
    batches: Vec<Batch>,
    flying: std::collections::HashSet<Key>,
    flying_segs: std::collections::HashSet<SegKey>,
}

impl Queue {
    fn has(&self, k: &SegKey) -> bool {
        self.flying_segs.contains(k)
            || self.batches.iter().any(|b| {
                b.sid == k.0 && b.lang == k.3 && b.segs.iter().any(|s| s.id == k.1 && s.at == k.2)
            })
    }
}

impl Engine {
    /// 排几段（`records` ＝ 调用方取到的那几条通用记录）：认不出的段 · 已排着或在飞的不排、不交回。交回真排进去的。
    pub fn enqueue(
        &self,
        sid: &str,
        lang: Lang,
        records: &[Value],
        want: &[TranslateUnit],
    ) -> Vec<(String, TranslateAt)> {
        let now = (self.hands.clock)();
        let mut q = self.queue();
        let mut taken = Vec::new();
        let mut wake = false;
        for u in records.iter().flat_map(units) {
            if !want.iter().any(|w| w.id == u.id && w.at == u.at) {
                continue;
            }
            let key = (sid.to_string(), u.id.clone(), u.at.clone(), lang);
            if q.has(&key) {
                continue;
            }
            let x: Extracted = extract(&u);
            let seg = Seg {
                id: u.id.clone(),
                at: u.at.clone(),
                d: digest(&u, lang),
                x,
            };
            let open = q
                .batches
                .iter()
                .rposition(|b| b.sid == sid && b.lang == lang)
                .filter(|&i| !q.batches[i].sealed);
            let i = match open {
                Some(i) => i,
                None => {
                    q.batches.push(Batch {
                        sid: sid.to_string(),
                        lang,
                        segs: Vec::new(),
                        bytes: 0,
                        last_ms: now,
                        sealed: false,
                    });
                    wake = true;
                    q.batches.len() - 1
                }
            };
            let b = &mut q.batches[i];
            b.bytes += seg.x.bytes();
            b.last_ms = now;
            b.segs.push(seg);
            if b.bytes >= SEAL_BYTES && !b.sealed {
                b.sealed = true;
                wake = true;
            }
            taken.push((u.id, u.at));
        }
        drop(q);
        if wake {
            (self.hands.wake)();
        }
        taken
    }

    /// 排着或在飞。
    pub fn is_pending(&self, sid: &str, id: &str, at: &TranslateAt, lang: Lang) -> bool {
        self.queue()
            .has(&(sid.to_string(), id.to_string(), at.clone(), lang))
    }

    /// 到点、没被在飞挡住的批各包成一发（每 (会话, 语言) 至多一发），那几段此刻起算在飞。
    pub fn tick(&self) -> Vec<Shot> {
        let now = (self.hands.clock)();
        let mut q = self.queue();
        let mut out = Vec::new();
        let mut i = 0;
        while i < q.batches.len() {
            let key = (q.batches[i].sid.clone(), q.batches[i].lang);
            let first = q
                .batches
                .iter()
                .position(|b| b.sid == key.0 && b.lang == key.1)
                == Some(i);
            if first && !q.flying.contains(&key) && q.batches[i].due_at() <= now {
                let b = q.batches.remove(i);
                q.flying.insert(key);
                for s in &b.segs {
                    q.flying_segs
                        .insert((b.sid.clone(), s.id.clone(), s.at.clone(), b.lang));
                }
                out.push(Shot::of(b.sid, b.lang, b.segs));
                continue;
            }
            i += 1;
        }
        out
    }

    /// 没被在飞挡住的批里最早几时到点（毫秒；封了口的 ⇒ 0）；没有 ⇒ `None`。
    pub fn next_due(&self) -> Option<u64> {
        let q = self.queue();
        q.batches
            .iter()
            .filter(|b| !q.flying.contains(&(b.sid.clone(), b.lang)))
            .map(Batch::due_at)
            .min()
    }

    /// 一发跑完：解除在飞；这条 (会话, 语言) 还有排着的批 ⇒ 叫醒。
    pub fn done(&self, sid: &str, lang: Lang) {
        let mut q = self.queue();
        q.flying.remove(&(sid.to_string(), lang));
        q.flying_segs.retain(|k| !(k.0 == sid && k.3 == lang));
        let more = q.batches.iter().any(|b| b.sid == sid && b.lang == lang);
        drop(q);
        if more {
            (self.hands.wake)();
        }
    }
}
