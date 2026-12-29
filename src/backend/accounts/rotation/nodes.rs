//! ★ 轮换的**节点**：事实或设置变了的那一刻（外来的那几种 ＋ 设置写入）。全进程只有这一条通道：
//! 判的缓存与推送都只订它，不再各订各的铃。节点只说「什么变了 · 哪个会话」，不带结论；收到的一方自己重跑 / 重问。
//!
//! 已知时刻那几种（重置 · 分时段边界 · 启用延迟到期 · 策略交出的「次序最早可能在什么时刻变」）不走这里：判的那一侧记进下一个节点时刻，
//! 发之前比一下（不起定时器）。
//!
//! 来源各一处：
//! - 回包头读数让显示变了 · 官方客户端报的用量（[`super::ledger`]，[`Source::Reading`]）；
//! - 回 429 / 被拒（中转的重发那一路，[`Source::Refused`]，带会话）；
//! - 续期失败（换号备令牌那一下，[`Source::Login`]）；
//! - 文件事件：`quota.json` 被别的进程写（[`Source::QuotaFile`]）· 账号库清单或某个号的登录文件变了（[`Source::Logins`]）·
//!   `rotation.json` 某个会话那一条变了（[`Source::Book`]，带会话）· 策略目录变了（[`Source::Strategies`]）；
//! - 池子成员变了（池子调度判的时候认出来，[`Source::Members`]）。
//!
//! 文件事件各用自己的盯，不经会话文件那一圈（那一圈卡住时节点照到）。

use copy_core::{Discard, Why};

/// 这台账号库里每个号的配置目录（给家目录 → 那几个目录）：宿主读好交进来（`faces::accounts::rotation::rotation_face::account_dirs`），
/// 换号这一侧不认识账号库管理（与上游选择收账号库读法同一形）。
pub type AccountDirs =
    std::sync::Arc<dyn Fn(&std::path::Path) -> Vec<std::path::PathBuf> + Send + Sync>;

/// 这一件从哪来。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// 额度账上某个号的显示变了（回包头 · 官方客户端报的用量）。
    Reading,
    /// 这一发被拒（429 等），当场在同一发里重判。
    Refused,
    /// 续期失败：那个号的登录这会儿拿不到。
    Login,
    /// `quota.json` 被写了（多半是别的进程）。
    QuotaFile,
    /// 账号库清单或某个号的登录文件变了。
    Logins,
    /// `rotation.json` 里某个会话那一条变了（本进程写的或别的进程写的）。
    Book,
    /// 策略目录 · 配置表 · 本机默认变了。
    Strategies,
    /// 一家的池子成员变了（活着的 · 进池子的会话多了或少了；池子调度判的时候认出来发）。
    Members,
}

impl Source {
    /// 事实那几种（推送那一侧据此推 `changed {quota}`）。
    pub fn is_fact(self) -> bool {
        matches!(
            self,
            Source::Reading | Source::Refused | Source::Login | Source::QuotaFile | Source::Logins
        )
    }
}

/// 一件节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub source: Source,
    /// 只关这一个会话（`Book` · `Refused`）；关所有会话 ⇒ `None`。
    pub sid: Option<String>,
}

impl Node {
    /// 这一件该推的那几帧（不带体的那一臂，现算得出体的由推送那一侧换上）：事实那几种 ⇒ `changed {quota}`；
    /// 策略那一种 ⇒ `changed {rotation_strategies}`；带会话的 ⇒ 再加 `changed {rotation, key: sid}`。
    pub fn changed(&self) -> Vec<crate::wire::Changed> {
        use crate::wire::Changed;
        let mut out = Vec::new();
        if self.source.is_fact() {
            out.push(Changed::Quota { body: None });
        }
        if self.source == Source::Strategies {
            out.push(Changed::RotationStrategies { body: None });
        }
        if let Some(sid) = &self.sid {
            out.push(Changed::Rotation { key: sid.clone() });
        }
        out
    }

    /// 订的一方落后丢了几件：不知道哪个会话 ⇒ 不带会话的那两帧（客户端整份重问）。
    pub fn lagged() -> Vec<crate::wire::Changed> {
        use crate::wire::Changed;
        vec![
            Changed::Quota { body: None },
            Changed::RotationStrategies { body: None },
        ]
    }
}

/// 通道的发送端（判据各用自己的一条，生产只有 [`bus`] 那一条）。
pub type Nodes = tokio::sync::broadcast::Sender<Node>;

/// 进程里唯一那条节点通道。可丢：落后的订阅者丢几件，下一件或重问补上。
pub fn bus() -> &'static Nodes {
    static TX: std::sync::OnceLock<Nodes> = std::sync::OnceLock::new();
    TX.get_or_init(|| tokio::sync::broadcast::channel::<Node>(256).0)
}

/// 发一件（没人订 ⇒ 丢掉，不是错）。
pub fn emit(tx: &Nodes, source: Source, sid: Option<&str>) {
    // 此刻没有流连接、没有判的缓存订它 ⇒ 发不出是正常的，盘上那份照旧在，客户端重问就有
    tx.send(Node {
        source,
        sid: sid.map(str::to_string),
    })
    .discard(Why::NotAnError);
}

/// 账号库那一处的盯：清单所在的目录（只认清单那个文件名）＋ 每个号的配置目录（只认登录文件）。
/// 清单一变就照新的清单重盯（号可能加了 / 删了）。返回的那一份活着就一直盯。
pub struct LoginWatch {
    held: std::sync::Arc<std::sync::Mutex<Option<crate::platform::watch_file::Watching>>>,
}

/// 这台的账号库要盯的那几个目录：清单的目录 ＋ 每个号的配置目录。家推不出 / 没建账号库 ⇒ 只有清单的目录。
/// 每个号的配置目录由宿主交进来（[`AccountDirs`]）。
fn logins_dirs(
    home: &std::path::Path,
    account_dirs: &AccountDirs,
) -> (std::path::PathBuf, Vec<std::path::PathBuf>) {
    let manifest_dir = crate::platform::paths::home_join(home, relay_route_core::ACCOUNTS_DIR_REL);
    (manifest_dir, account_dirs(home))
}

fn logins_arm(
    home: std::path::PathBuf,
    tx: Nodes,
    held: std::sync::Arc<std::sync::Mutex<Option<crate::platform::watch_file::Watching>>>,
    account_dirs: AccountDirs,
) -> Result<(), String> {
    let (manifest_dir, dirs) = logins_dirs(&home, &account_dirs);
    // 各号目录里那份凭据文件：每一家声明的名字都认（号目录里住的是哪一家的号，那一家的名字就是它）。
    let login_names = crate::agents::creds_file_names_among(crate::agents::REGISTRY);
    let mut watched: Vec<(std::path::PathBuf, bool)> = vec![(manifest_dir.clone(), false)];
    watched.extend(dirs.into_iter().filter(|d| d.is_dir()).map(|d| (d, false)));
    let md = manifest_dir.clone();
    let ln = login_names;
    let concerns = move |p: &std::path::Path| {
        let name = p.file_name().and_then(|n| n.to_str());
        (p.parent() == Some(md.as_path()) && name == Some(relay_route_core::ACCOUNTS_MANIFEST_NAME))
            || name
                .is_some_and(|n| ln.iter().any(|l| *l == n) || n == crate::agents::LONG_TOKEN_FILE)
    };
    let (h2, tx2, home2, md2, lib2) = (
        held.clone(),
        tx.clone(),
        home.clone(),
        manifest_dir,
        account_dirs,
    );
    let w =
        crate::platform::watch_file::watch(&watched, concerns, "rotation-accounts", move |hit| {
            emit(&tx2, Source::Logins, None);
            let manifest_moved = hit.iter().any(|p| {
                p.parent() == Some(md2.as_path())
                    && p.file_name().and_then(|n| n.to_str())
                        == Some(relay_route_core::ACCOUNTS_MANIFEST_NAME)
            });
            if manifest_moved {
                // 号可能加了 / 删了：照新的清单重盯（在别的线程上换，免得在自己的回调里放掉自己）。
                let (h3, tx3, home3, lib3) = (h2.clone(), tx2.clone(), home2.clone(), lib2.clone());
                std::thread::spawn(move || {
                    if let Err(e) = logins_arm(home3, tx3, h3, lib3) {
                        tracing::warn!("[rotation] 账号库重盯不上：{e}");
                    }
                });
            }
        })?;
    *held.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
    Ok(())
}

impl LoginWatch {
    /// 盯 `home` 下的账号库，节点发到 `tx`；`account_dirs` 是宿主交进来的每号配置目录（[`AccountDirs`]）。
    pub fn start(
        home: &std::path::Path,
        tx: &Nodes,
        account_dirs: AccountDirs,
    ) -> Result<Self, String> {
        let held = std::sync::Arc::new(std::sync::Mutex::new(None));
        logins_arm(home.to_path_buf(), tx.clone(), held.clone(), account_dirs)?;
        Ok(Self { held })
    }

    /// 此刻在盯的那一份还在（重盯失败过 ⇒ 假）。
    pub fn armed(&self) -> bool {
        self.held
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }
}

/// 常驻 / 流那一路起来时调一次：盯这台的账号库，进程活着就一直盯。盯不上只出声。
/// `account_dirs`：每号配置目录，宿主交（`faces::accounts::rotation::rotation_face::account_dirs`）。
pub fn watch_logins_here(account_dirs: AccountDirs) {
    static HELD: std::sync::Mutex<Option<LoginWatch>> = std::sync::Mutex::new(None);
    let mut g = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_some() {
        return;
    }
    let get = |k: &str| std::env::var(k).ok();
    let Some(home) = crate::platform::paths::home_dir_from(&|k| get(k).map(Into::into)) else {
        return;
    };
    match LoginWatch::start(&home, bus(), account_dirs) {
        Ok(w) if w.armed() => *g = Some(w),
        Ok(_) => {}
        Err(e) => tracing::warn!("[rotation] 盯不上账号库：{e}（登录变了要等下一发才看得见）"),
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/accounts/rotation/nodes_tests.rs"]
mod tests;
