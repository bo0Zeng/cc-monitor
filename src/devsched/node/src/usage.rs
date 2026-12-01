//! 根与各项目占了多少：在量线程（[`Sizes`]）上量（逐个文件加实占块，不起进程），距上回量过 [`EVERY`] 才再量；
//! 量完记进 `<根>/state/usage`，节点下回起来先照它报（带量的时刻）。
//!
//! `state/usage`：头一行 `<量的时刻（秒）> <根合计字节>`，往下一行 `<项目>\t<字节>`。

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::root::{own_size, tree_size, Root};

/// 距上回量过多久才再量（盘上的树大，量一回要一会儿）。
pub const EVERY: Duration = Duration::from_secs(600);

/// 一回量的结果（字节）。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    /// 量的时刻（秒）
    pub at: u64,
    pub root: u64,
    pub projects: BTreeMap<String, u64>,
}

impl Usage {
    pub fn parse(s: &str) -> Option<Usage> {
        let mut lines = s.lines();
        let (at, root) = lines.next()?.split_once(' ')?;
        let mut u = Usage {
            at: at.parse().ok()?,
            root: root.trim().parse().ok()?,
            projects: BTreeMap::new(),
        };
        for l in lines {
            let (p, b) = l.split_once('\t')?;
            u.projects.insert(p.to_string(), b.trim().parse().ok()?);
        }
        Some(u)
    }

    pub fn render(&self) -> String {
        let mut s = format!("{} {}\n", self.at, self.root);
        for (p, b) in &self.projects {
            s.push_str(&format!("{p}\t{b}\n"));
        }
        s
    }

    /// 多少秒以前量的。
    pub fn age_s(&self, now: SystemTime) -> u64 {
        secs(now).saturating_sub(self.at)
    }
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// 量这个根：合计与 `projects/` 底下各项目。
pub fn measure(root: &Root) -> Usage {
    let blocks = own_size;
    let projects_dir = root.projects();
    let mut u = Usage {
        at: secs(SystemTime::now()),
        root: blocks(root.base()),
        projects: BTreeMap::new(),
    };
    for e in fs::read_dir(root.base())
        .into_iter()
        .flat_map(|rd| rd.flatten())
    {
        if e.path() != projects_dir {
            u.root += tree_size(&e.path());
            continue;
        }
        u.root += blocks(&projects_dir);
        for p in fs::read_dir(&projects_dir)
            .into_iter()
            .flat_map(|rd| rd.flatten())
        {
            let b = tree_size(&p.path());
            u.root += b;
            if p.file_type().is_ok_and(|t| t.is_dir()) {
                u.projects
                    .insert(p.file_name().to_string_lossy().into_owned(), b);
            }
        }
    }
    u.at = secs(SystemTime::now());
    u
}

/// 量线程（只这一套）：按目录记上一回量出的数，要量就另起一条线程量（文件多时要一会儿），
/// 帧循环只读记下的数、不被量卡住；同一个目录量着的时候再要一回不另起。根与各项目（[`UsageCache`]）
/// 与各内存盘目录（`root::RamSizes`）都经它量。
pub struct Sizes<T> {
    known: Arc<Mutex<HashMap<PathBuf, Slot<T>>>>,
    measure: Arc<dyn Fn(&Path) -> T + Send + Sync>,
    name: &'static str,
}

impl<T> Clone for Sizes<T> {
    fn clone(&self) -> Self {
        Sizes {
            known: self.known.clone(),
            measure: self.measure.clone(),
            name: self.name,
        }
    }
}

struct Slot<T> {
    /// 上一回量出的（就地改过的已改）
    m: Option<T>,
    measuring: bool,
    /// 量完还没被 [`Sizes::take_fresh`] 取走
    fresh: bool,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Slot {
            m: None,
            measuring: false,
            fresh: false,
        }
    }
}

impl<T: Clone + Send + 'static> Sizes<T> {
    /// `name` 是量线程的名字；`measure` 量一个目录。
    pub fn new(name: &'static str, measure: impl Fn(&Path) -> T + Send + Sync + 'static) -> Self {
        Sizes {
            known: Arc::default(),
            measure: Arc::new(measure),
            name,
        }
    }

    /// 上一回量出的；还没量完过（也没放进去过）⇒ None。
    pub fn get(&self, key: &Path) -> Option<T> {
        let k = self.known.lock().ok()?;
        k.get(key).and_then(|s| s.m.clone())
    }

    /// 放进一个不量来的数（上回记在盘上的）：照报，不算量出来的新数。
    pub fn seed(&self, key: &Path, v: T) {
        if let Ok(mut k) = self.known.lock() {
            k.entry(key.to_path_buf()).or_default().m = Some(v);
        }
    }

    /// 就地改记着的数（删了一份就减掉它）；没记着 ⇒ 不动。`f` 在锁里跑，里面不许再调这个 `Sizes`。
    pub fn update(&self, key: &Path, f: impl FnOnce(&mut T)) {
        if let Ok(mut k) = self.known.lock() {
            if let Some(m) = k.get_mut(key).and_then(|s| s.m.as_mut()) {
                f(m);
            }
        }
    }

    /// 量完、还没取走过的那几个目录（取走就不再算新的）。
    pub fn take_fresh(&self) -> Vec<PathBuf> {
        let Ok(mut k) = self.known.lock() else {
            return vec![];
        };
        k.iter_mut()
            .filter_map(|(d, s)| std::mem::take(&mut s.fresh).then(|| d.clone()))
            .collect()
    }

    /// 另起一条线程量一回（量着的不另起；起不了线程就这一回不量）。
    pub fn request(&self, key: &Path) {
        self.request_if(key, |_| false, |_| {});
    }

    /// 同 [`Sizes::request`]，只是记着的数让 `fresh_enough` 说还新 ⇒ 不量；量完先记下、再在量线程上调 `done`（锁外）。
    /// `fresh_enough` 在锁里跑，里面不许再调这个 `Sizes`。
    pub fn request_if(
        &self,
        key: &Path,
        fresh_enough: impl FnOnce(&T) -> bool,
        done: impl FnOnce(&T) + Send + 'static,
    ) {
        {
            let Ok(mut k) = self.known.lock() else {
                return;
            };
            let e = k.entry(key.to_path_buf()).or_default();
            if e.measuring || e.m.as_ref().is_some_and(fresh_enough) {
                return;
            }
            e.measuring = true;
        }
        let (known, measure, d) = (self.known.clone(), self.measure.clone(), key.to_path_buf());
        let spawned = std::thread::Builder::new()
            .name(self.name.into())
            .spawn(move || {
                let m = measure(&d);
                if let Ok(mut k) = known.lock() {
                    k.insert(
                        d,
                        Slot {
                            m: Some(m.clone()),
                            measuring: false,
                            fresh: true,
                        },
                    );
                }
                done(&m);
            });
        if spawned.is_err() {
            if let Ok(mut k) = self.known.lock() {
                if let Some(e) = k.get_mut(key) {
                    e.measuring = false;
                }
            }
        }
    }
}

/// 根与各项目：先照 `state/usage` 报上回的，距上回量过了 [`EVERY`]（或没量过）才在量线程上再量、量完记进 `state/usage`。
#[derive(Clone)]
pub struct UsageCache {
    file: PathBuf,
    root: PathBuf,
    sizes: Sizes<Usage>,
}

impl UsageCache {
    pub fn load(root: &Root) -> UsageCache {
        let file = root.state().join("usage");
        let sizes = Sizes::new("usage", |p: &Path| measure(&Root::new(p)));
        if let Some(u) = fs::read_to_string(&file)
            .ok()
            .as_deref()
            .and_then(Usage::parse)
        {
            sizes.seed(root.base(), u);
        }
        UsageCache {
            file,
            root: root.base().to_path_buf(),
            sizes,
        }
    }

    pub fn get(&self) -> Option<Usage> {
        self.sizes.get(&self.root)
    }

    /// 距上回量过了 [`EVERY`]（或没量过）⇒ 量一回、记进 `state/usage`；量着的不另起。
    pub fn request(&self) {
        let file = self.file.clone();
        self.sizes.request_if(
            &self.root,
            |u| u.age_s(SystemTime::now()) < EVERY.as_secs(),
            move |u| {
                let _ = fs::write(&file, u.render());
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 等量线程把 `key` 的数记下（量线程卡着时不会来；兜底期限内没来就红）。
    fn wait_for<T: Clone + Send + 'static>(s: &Sizes<T>, key: &Path) -> T {
        let t = std::time::Instant::now();
        loop {
            if let Some(v) = s.get(key) {
                return v;
            }
            assert!(
                t.elapsed() < devsched_wire::WALL_CEILING,
                "量线程一直没记下数"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// 量在另一条线程上：量着的时候问照样立刻回（还没量完 ⇒ None），量着时再要不另起，量完记下新数、算一回新的。
    #[test]
    fn sizes_measure_off_the_asking_thread_once_at_a_time() {
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::sync::mpsc;
        let (go, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let calls = Arc::new(AtomicU64::new(0));
        let c = calls.clone();
        let s = Sizes::new("t", move |_: &Path| {
            c.fetch_add(1, Ordering::SeqCst);
            let _ = gate.lock().unwrap().recv();
            42u64
        });
        let k = Path::new("/nowhere/a");
        assert_eq!(s.get(k), None, "没量过");
        s.request(k);
        s.request(k);
        assert_eq!(s.get(k), None, "量着（量的那条线程卡着）也立刻回");
        go.send(()).unwrap();
        assert_eq!(wait_for(&s, k), 42);
        assert_eq!(calls.load(Ordering::SeqCst), 1, "量着时再要不另起");
        assert_eq!(s.take_fresh(), [k.to_path_buf()]);
        assert!(s.take_fresh().is_empty(), "取走过就不再算新的");
        s.update(k, |v| *v -= 2);
        assert_eq!(s.get(k), Some(40), "记着的数就地改");
    }

    /// 带节流的：记着的数还新（判据说不用再量）⇒ 不量；放进去的数（上回记在盘上的）不量也照报；量完调收尾。
    #[test]
    fn sizes_skip_fresh_ones_report_seeded_and_run_the_done_hook() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let calls = Arc::new(AtomicU64::new(0));
        let c = calls.clone();
        let s = Sizes::new("t", move |_: &Path| c.fetch_add(1, Ordering::SeqCst) + 100);
        let k = Path::new("/nowhere/b");
        s.seed(k, 7);
        assert_eq!(s.get(k), Some(7), "放进去的不量也照报");
        assert!(s.take_fresh().is_empty(), "放进去的不算量出来的新数");
        s.request_if(k, |v| *v == 7, |_| {});
        assert_eq!(calls.load(Ordering::SeqCst), 0, "还新 ⇒ 不量");
        let (tx, rx) = std::sync::mpsc::channel();
        s.request_if(k, |v| *v != 7, move |v| tx.send(*v).unwrap());
        assert_eq!(rx.recv_timeout(devsched_wire::WALL_CEILING).unwrap(), 100);
        assert_eq!(s.get(k), Some(100), "收尾那一下之前已记下新数");
    }

    #[test]
    fn usage_file_round_trips() {
        let mut u = Usage {
            at: 1700000000,
            root: 123,
            projects: BTreeMap::new(),
        };
        u.projects.insert("cc-monitor".into(), 100);
        u.projects.insert("code-picture".into(), 20);
        assert_eq!(Usage::parse(&u.render()), Some(u));
        assert_eq!(Usage::parse("坏的"), None);
    }
}
