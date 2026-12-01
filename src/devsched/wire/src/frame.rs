//! 帧：一条连接上一行一个 JSON 对象，`t` 是帧名。各帧谁发、各键什么意思写在 `shape.rs` 的说明表里（FRAMES.md 由它生成）。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use life_core::Kind;

/// 一帧。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Frame {
    Hello(Hello),
    Facts(Box<Facts>),
    Job(Box<Job>),
    Out(Out),
    Exit(Exit),
    Stop(Stop),
    Beat,
    Cancel,
    Clean(Clean),
    CleanCache(CleanCache),
    Fetch(Fetch),
    Fetched(Fetched),
    Feed(Feed),
    Error(ErrorFrame),
}

impl Frame {
    /// 认得的帧名（与 `t` 的值逐字一样）。
    pub const NAMES: &'static [&'static str] = &[
        "hello",
        "facts",
        "job",
        "out",
        "exit",
        "stop",
        "beat",
        "cancel",
        "clean",
        "clean_cache",
        "fetch",
        "fetched",
        "feed",
        "error",
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Frame::Hello(_) => "hello",
            Frame::Facts(_) => "facts",
            Frame::Job(_) => "job",
            Frame::Out(_) => "out",
            Frame::Exit(_) => "exit",
            Frame::Stop(_) => "stop",
            Frame::Beat => "beat",
            Frame::Cancel => "cancel",
            Frame::Clean(_) => "clean",
            Frame::CleanCache(_) => "clean_cache",
            Frame::Fetch(_) => "fetch",
            Frame::Fetched(_) => "fetched",
            Frame::Feed(_) => "feed",
            Frame::Error(_) => "error",
        }
    }
}

/// 节点起来先发的一帧。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub proto: String,
    pub version: String,
    pub root: String,
    pub heartbeat_timeout_s: u64,
    /// 根的认属主号（`<根>/state/root-id`）
    pub root_id: String,
}

/// 资源事实；量不到的那一格是 `null`（调度端判不了 ⇒ 不放行）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub mem: Option<u64>,
    pub psi: Option<f64>,
    pub disk: Option<u64>,
    pub tmp: Option<u64>,
    pub threads: Option<u64>,
    pub nproc: Option<u64>,
    pub ours: Option<u64>,
    pub jobs: u64,
    pub io: Option<f64>,
    pub ramdisk_used: Option<u64>,
    /// 可用核数（本进程的亲和集合 · cgroup 配额）
    pub cpus: Option<u64>,
    /// 内存总量，MiB（`MemTotal` 与 cgroup `memory.max` 取小）
    pub mem_total: Option<u64>,
    /// 各内存盘目录生效上限之和，MiB
    pub ramdisk_max: Option<u64>,
    /// 根所在文件系统上本账号配额剩多少，MiB（没配额 · 读不到 ⇒ null）
    pub disk_quota: Option<u64>,
    /// 根目录合计占用，MiB
    pub root_used: Option<u64>,
    /// 各项目占用
    pub projects: Vec<ProjectUse>,
    /// 根与各项目的占用是多少秒以前量的
    pub usage_s: Option<u64>,
    /// 整台在线的核数（`cpus` 是本进程可用的：亲和集合与各级 cgroup 配额取小）
    pub cpus_online: Option<u64>,
    /// 本进程的 CPU 亲和集合（`0-63,96` 这种写法）
    pub affinity: Option<String>,
    /// 节点所在的 cgroup 路径（`/proc/self/cgroup` 的 `0::` 那一段）
    pub cgroup: Option<String>,
    /// 从节点所在那一级往上到根，各级的限额与用量（原样读的，读不到的格 null）
    pub cgroups: Vec<CgLevel>,
}

/// 一级 cgroup 的限额与用量：文件里怎么写就怎么报，不折算。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CgLevel {
    pub path: String,
    /// `cpu.max`（如 `12800000 100000` · `max 100000`）
    pub cpu_max: Option<String>,
    /// `memory.high`
    pub memory_high: Option<String>,
    /// `memory.max`
    pub memory_max: Option<String>,
    /// `memory.current`，字节
    pub memory_current: Option<u64>,
}

/// 一个项目在那台占了多少（MiB）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectUse {
    pub name: String,
    /// `<根>/projects/<项目>`
    pub disk_used: Option<u64>,
    /// 各内存盘目录里那个项目的
    pub ramdisk_used: Option<u64>,
}

/// 交作业。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub job: u64,
    pub project: String,
    pub tree: String,
    pub rel: String,
    pub argv: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub nice: Option<i32>,
    /// 排在作业 PATH 最前的几段（那台的绝对路径）。
    pub path: Vec<String>,
    /// 这一趟要的常驻服务：节点按 `key` 去重，没起着就起一份，到节点退出才停。
    pub services: Vec<Service>,
    /// 这一趟的产物目录放内存盘（主机表写了 `ramdisk` 才带）。
    pub ramdisk: Option<Ramdisk>,
    /// 这一趟套沙箱起（主机表那一行写了 `sandbox` 才带；在 `<根>/env` 里起的环境作业也带、`rw` 空，预热不带）。
    pub sandbox: Option<Sandbox>,
}

/// 作业套沙箱：节点照作业的 PATH 找 `prog`（认 bubblewrap 那套参数）套着命令起；整台只读，`rw` 这几份（相对
/// `<根>/projects/<项目>/`：树与树外产物目录）连同这一趟的临时目录 · `<根>/cache` · 内存盘里这个项目那一份可写。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sandbox {
    /// 起沙箱的程序名（主机表 `sandbox=` 的值）
    pub prog: String,
    /// 可写的几份，相对 `<根>/projects/<项目>/`
    pub rw: Vec<String>,
}

/// 产物目录放内存盘：节点把 `builds` 换成指向 `<dir>/<项目>/<同一个相对路径>` 的链接；合计超了生效上限（`max` 与配额取小）
/// 先从最久没用的那份删到线下，删不动（余下的都在用）才这一趟落盘。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ramdisk {
    /// 那台的内存盘目录（绝对路径）
    pub dir: String,
    /// 我们在里面的合计上限，MiB
    pub max: u64,
    /// 相对 `<根>/projects/<项目>/` 的产物目录
    pub builds: Vec<String>,
}

impl Ramdisk {
    /// 产物目录在树（或树外 `target-*`）底下最深几层：节点收拾悬空链接 · 找下层链接都只往下看这么深。
    pub const DEPTH: u32 = 3;

    /// 一个产物目录放得了内存盘吗（调度端带不带 · 节点接不接都照这一处）：一段段普通目录名，
    /// 要么是 `<树>/<一到 DEPTH 段>`，要么是树外产物目录 `target-*` 后接至多 DEPTH 段；整棵树（只一段的树名）与更深的不行。
    pub fn build_ok(b: &str) -> bool {
        let parts: Vec<&str> = b.split('/').collect();
        let plain = parts
            .iter()
            .all(|p| !p.is_empty() && *p != "." && *p != "..");
        plain
            && parts.len() <= 1 + Self::DEPTH as usize
            && (parts.len() >= 2 || parts[0].starts_with("target-"))
    }
}

/// 随节点常驻的一个服务（调度端照项目的环境声明给出，节点不认是什么）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Service {
    pub key: String,
    /// 交给 `sh -c` 的那一串
    pub cmd: String,
    pub env: BTreeMap<String, String>,
    pub path: Vec<String>,
    /// 写了 ⇒ 节点给这份服务一条只给自己的 Unix 套接字路径（`<根>/state/svc-<键>.sock`），经这个变量给服务与作业；不开 TCP 端口
    pub sock: Option<String>,
}

/// 作业的一截输出。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Out {
    pub job: u64,
    pub stream: Stream,
    pub data: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
    Stdout,
    Stderr,
}

impl Stream {
    pub const ALL: &'static [Stream] = &[Stream::Stdout, Stream::Stderr];
}

/// 作业收尾。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exit {
    pub job: u64,
    pub code: Option<i32>,
    pub stop: StopReason,
    /// 节点照哪一种触发停的（收场核心的种类）；不是触发停的 ⇒ None
    pub breach: Option<Kind>,
    /// 实测：这一趟整组用掉的 CPU 毫秒（垫片收它底下全部的 rusage）；没跑起来 ⇒ None
    pub cpu_ms: Option<u64>,
    /// 实测：看门时量到的这一趟整组常驻内存最大值，MiB；没量到过 ⇒ None
    pub mem_mib: Option<u64>,
    /// 实测：看门时量到的这一趟整组线程数最大值；没量到过 ⇒ None
    pub threads: Option<u64>,
}

/// 停因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// 跑完（退出码是命令自己的）
    Done,
    /// 调度端发了停作业
    Stopped,
    /// 撞资源触发（内存 · 压力 · 盘 · io；`breach` 写哪一种）
    Breach,
    /// 撞线程或进程数触发（`breach` 写哪一种），或作业撞线起不了子进程（`breach` 空）
    Threads,
    /// 起不了进程
    Spawn,
    /// 心跳断
    Heartbeat,
    /// 临时目录路径超长
    TmpPath,
}

impl StopReason {
    pub const ALL: &'static [StopReason] = &[
        StopReason::Done,
        StopReason::Stopped,
        StopReason::Breach,
        StopReason::Threads,
        StopReason::Spawn,
        StopReason::Heartbeat,
        StopReason::TmpPath,
    ];

    /// 穷举：加一种停因而不进 `ALL`，测试里序号对不上。
    pub fn ordinal(self) -> usize {
        match self {
            StopReason::Done => 0,
            StopReason::Stopped => 1,
            StopReason::Breach => 2,
            StopReason::Threads => 3,
            StopReason::Spawn => 4,
            StopReason::Heartbeat => 5,
            StopReason::TmpPath => 6,
        }
    }
}

/// 停作业。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    pub job: u64,
}

/// 清理：删节点那台上这棵树的工作树与它的产物目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clean {
    pub project: String,
    pub tree: String,
}

/// 清一项缓存：删节点那台上 `<根>/cache/<name>`（环境声明一项的缓存，同名各版共用）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanCache {
    pub name: String,
}

/// 一份档：url · sha256（64 位小写十六进制）· 解包时去掉前几层目录。环境声明 · 两头 · 下档的库都用这一个。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archive {
    pub url: String,
    pub sha256: String,
    pub strip: u32,
}

/// 叫节点把这几份档下进 `<根>/env/<dir>/`、核好、解好（`.conda` 换好前缀）。`feed` ⇒ 字节不由节点自己下，
/// 由调度端随后经这条连接的 feed 帧照先后一份接一份送来（那台自己下不成时）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fetch {
    pub id: u64,
    pub dir: String,
    pub archives: Vec<Archive>,
    pub feed: bool,
}

/// 调度端送给 `feed` 的那个 fetch 的一截字节：`data` 是 base64；`end` 为 null ⇒ 这一份还有，
/// `""` ⇒ 这一份送完了（`data` 照常带最后一截，可以空），别的 ⇒ 调度端那头送不成（整句原因），后面不再送。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feed {
    pub id: u64,
    pub data: String,
    pub end: Option<String>,
}

/// feed 帧一截最多带多少原字节（base64 之后约 4/3 倍，远在一行上限之下）。
pub const FEED_CHUNK: usize = 192 << 10;

// base64 不手写（全仓手写的字母表只许 `cmd_wire::b64` 一处）：devsched 是自己一棵工作区，用锁文件里已有的 `base64` 库。

/// 标准 base64（带 `=` 补齐）。
pub fn b64_encode(b: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// 解 [`b64_encode`] 写的（补齐要对、末位多余的比特要是 0）；不是那个样子 ⇒ None。
pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(s).ok()
}

/// 回 fetch：`error` 为 `null` ⇒ 成了；不然是整句原因。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fetched {
    pub id: u64,
    pub error: Option<String>,
}

/// 错误：说不上是哪一趟的 `job` 为 `null`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorFrame {
    pub job: Option<u64>,
    pub msg: String,
}

/// 每种帧一份取全的样本（可选的格都填上，停因 · 撞线 · 流各种都出现一次）：帧形、指纹、往返测试都从这里取。
/// 结构体一律写全字段（加一个字段不补这里就编不过）。
pub fn samples() -> Vec<Frame> {
    let mut v = vec![
        Frame::Hello(Hello {
            proto: "0000000000000000".into(),
            version: "0.1.0".into(),
            root: "/srv/devsched".into(),
            heartbeat_timeout_s: 30,
            root_id: "5e1a2b3c4d6f7a8b".into(),
        }),
        Frame::Facts(Box::new(Facts {
            mem: Some(1024),
            psi: Some(1.5),
            disk: Some(2048),
            tmp: Some(512),
            threads: Some(100),
            nproc: Some(250),
            ours: Some(3),
            jobs: 1,
            io: Some(12.5),
            ramdisk_used: Some(300),
            cpus: Some(64),
            mem_total: Some(131072),
            ramdisk_max: Some(65536),
            disk_quota: Some(4096),
            root_used: Some(9000),
            projects: vec![ProjectUse {
                name: "alpha".into(),
                disk_used: Some(8000),
                ramdisk_used: Some(300),
            }],
            usage_s: Some(60),
            cpus_online: Some(144),
            affinity: Some("0-143".into()),
            cgroup: Some("/ccm.slice/run-1.scope".into()),
            cgroups: vec![CgLevel {
                path: "/ccm.slice".into(),
                cpu_max: Some("12800000 100000".into()),
                memory_high: Some("max".into()),
                memory_max: Some("max".into()),
                memory_current: Some(1 << 30),
            }],
        })),
        Frame::Job(Box::new(Job {
            job: 7,
            project: "alpha".into(),
            tree: "w1-0123abcd".into(),
            rel: "src".into(),
            argv: vec!["make".into(), "test".into()],
            env: [("LANG".to_string(), "C".to_string())]
                .into_iter()
                .collect(),
            nice: Some(19),
            path: vec!["/srv/devsched/env/x-5e1a2b3c4d6f/bin".into()],
            services: vec![Service {
                key: "k5e1a2b3c".into(),
                cmd: "x-server".into(),
                env: [("X_DIR".to_string(), "/srv/devsched/cache/x".to_string())]
                    .into_iter()
                    .collect(),
                path: vec!["/srv/devsched/env/x-5e1a2b3c4d6f/bin".into()],
                sock: Some("X_SOCK".into()),
            }],
            ramdisk: Some(Ramdisk {
                dir: "/dev/shm/ds".into(),
                max: 65536,
                builds: vec!["w1-0123abcd/.build".into(), "target-0a1b2c3d".into()],
            }),
            sandbox: Some(Sandbox {
                prog: "sbx".into(),
                rw: vec!["w1-0123abcd".into(), "target-0a1b2c3d".into()],
            }),
        })),
        Frame::Stop(Stop { job: 7 }),
        Frame::Beat,
        Frame::Cancel,
        Frame::Clean(Clean {
            project: "alpha".into(),
            tree: "w1-0123abcd".into(),
        }),
        Frame::CleanCache(CleanCache { name: "x".into() }),
        Frame::Fetch(Fetch {
            id: 3,
            dir: "x-5e1a2b3c4d6f".into(),
            archives: vec![Archive {
                url: "https://example.org/x.tar.gz".into(),
                sha256: "0".repeat(64),
                strip: 1,
            }],
            feed: true,
        }),
        Frame::Feed(Feed {
            id: 3,
            data: b64_encode(b"bytes"),
            end: Some(String::new()),
        }),
        Frame::Fetched(Fetched {
            id: 3,
            error: Some("说明".into()),
        }),
        Frame::Fetched(Fetched { id: 3, error: None }),
        Frame::Error(ErrorFrame {
            job: Some(7),
            msg: "说明".into(),
        }),
    ];
    for s in Stream::ALL {
        v.push(Frame::Out(Out {
            job: 7,
            stream: *s,
            data: "一截\n".into(),
        }));
    }
    for (i, r) in StopReason::ALL.iter().enumerate() {
        let breach = if matches!(*r, StopReason::Breach | StopReason::Threads) {
            Some(Kind::ALL[i % Kind::ALL.len()])
        } else {
            None
        };
        v.push(Frame::Exit(Exit {
            job: 7,
            code: Some(0),
            stop: *r,
            breach,
            cpu_ms: Some(1500),
            mem_mib: Some(300),
            threads: Some(42),
        }));
    }
    // 可选的格空着的那一份：帧形里才看得出哪些格可以是 null
    v.push(Frame::Feed(Feed {
        id: 3,
        data: b64_encode(b"more"),
        end: None,
    }));
    v.push(Frame::Facts(Box::new(Facts {
        mem: None,
        psi: None,
        disk: None,
        tmp: None,
        threads: None,
        nproc: None,
        ours: None,
        jobs: 0,
        io: None,
        ramdisk_used: None,
        cpus: None,
        mem_total: None,
        ramdisk_max: None,
        disk_quota: None,
        root_used: None,
        projects: vec![ProjectUse {
            name: "alpha".into(),
            disk_used: None,
            ramdisk_used: None,
        }],
        usage_s: None,
        cpus_online: None,
        affinity: None,
        cgroup: None,
        cgroups: vec![],
    })));
    v.push(Frame::Job(Box::new(Job {
        job: 9,
        project: "alpha".into(),
        tree: "w1-0123abcd".into(),
        rel: String::new(),
        argv: vec!["true".into()],
        env: BTreeMap::new(),
        nice: None,
        path: vec![],
        services: vec![Service {
            key: "k9f8e7d6c".into(),
            cmd: "y-server".into(),
            env: BTreeMap::new(),
            path: vec![],
            sock: None,
        }],
        ramdisk: None,
        sandbox: None,
    })));
    v.push(Frame::Error(ErrorFrame {
        job: None,
        msg: "说明".into(),
    }));
    for b in Kind::ALL {
        v.push(Frame::Exit(Exit {
            job: 8,
            code: None,
            stop: StopReason::Breach,
            breach: Some(*b),
            cpu_ms: None,
            mem_mib: None,
            threads: None,
        }));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_are_complete() {
        for (i, r) in StopReason::ALL.iter().enumerate() {
            assert_eq!(r.ordinal(), i);
        }
        for f in samples() {
            assert!(Frame::NAMES.contains(&f.name()));
        }
    }

    #[test]
    fn base64_round_trips_and_refuses_junk() {
        for n in 0..10 {
            let b: Vec<u8> = (0..n).map(|i| (i * 37 + 200) as u8).collect();
            assert_eq!(b64_decode(&b64_encode(&b)).as_deref(), Some(&b[..]), "{n}");
        }
        assert_eq!(b64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(b64_decode("Zm9vYmFy").as_deref(), Some(&b"foobar"[..]));
        for bad in ["Zm9", "Zm9v!A==", "Zg==Zm9v", "Z==="] {
            assert_eq!(b64_decode(bad), None, "{bad}");
        }
    }

    /// 放得了内存盘的产物目录最深到 `<树>` 或 `target-*` 底下 DEPTH 层：节点收拾悬空链接只往下看这么深。
    #[test]
    fn build_dirs_deeper_than_the_depth_stay_on_disk() {
        let deep = |head: &str, n: usize| {
            std::iter::once(head.to_string())
                .chain((0..n).map(|i| format!("d{i}")))
                .collect::<Vec<_>>()
                .join("/")
        };
        let d = Ramdisk::DEPTH as usize;
        for head in ["w", "target-0a1b2c3d"] {
            assert!(Ramdisk::build_ok(&deep(head, d)), "{}", deep(head, d));
            assert!(
                !Ramdisk::build_ok(&deep(head, d + 1)),
                "{}",
                deep(head, d + 1)
            );
        }
        assert!(Ramdisk::build_ok("target-0a1b2c3d"));
        assert!(!Ramdisk::build_ok("w"), "整棵树不放");
    }
}
