//! `common/` —— observe 与 control 两边都要、又不含平台原语的纯工具（谁也不属于的东西：塞进 observe 会让 control 反向依赖它，塞进 platform 更错）。
//!
//! 进 `common/` 要同时满足三条，不满足就留在它自己的模块里（「反正大家都可能用」不是理由）：
//! ① ≥2 个上层用（按层数，不是按文件数）
//! ② 平台无关（不含平台 cfg、不依赖某个 OS 的文件布局或 ABI —— 那是 `platform/` 的事）；碰盘只经 `platform::fs`（规矩「后端碰盘 · 起进程 · 出网 · 取时刻只经各自那一口」，判据是 `clippy.toml` 的禁用清单）
//! ③ 无域知识（不认识 `WatchEvent` / `ResumeSpec` 这类东西）
//!
//! 独立的包 `backend-common`：只引平台层（引了上层就编不过）。

// 测试段可以直接问系统钟（量具、夹具的时刻）；生产段只许本层的 `time::now`（`clippy.toml`）。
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

// 包里照旧写 `crate::common::…` · `crate::platform::…`。
extern crate self as common;
use backend_platform as platform;

/// 字节上限的类型（数与超了怎么办写在一处），给不直接依赖契约包的后端小包用（如 `backend-stderr-log`）。
pub use cap_core::{Cap, Over};

/// 只往后追加的文件（会话记录）的增量读：读到哪了的账（[`append_read::Tailed`]）· 按块读（[`append_read::Blocks`]）。① observe（全文搜索的常驻索引 · watcher · 子运行 · 骨架）
/// 与 history（历史清单的缓存）都用 · ② 读盘经 `platform::fs::Ro` · ③ 只认「一份只往后长的文件读到了哪」，不认里面是什么（原 `observe/fs.rs`）。
pub mod append_read;
// 一组一条那几条命令共用的票 · 进度 · 撤 · 同名怎么答 · 结局那一行（同台三条与两台之间的复制各引各的）。
pub mod batch_book;
/// 成品格的两种标记类型（写好的字 · 语气）。① observe（会话事实 · 过程行）· agents（通用记录）· stream（会话帧）都用 · ② 纯数据 ·
/// ③ 只认「这一格是写好的字 / 语气」。
pub mod cells;
pub mod contract;
/// 内容摘要（SHA-256 流式那一形 ＋ 十六进制长度；另有只答相同 / 不同的 FNV 那一形，资产与账号库的 MCP 登录都用）。① 文件管理那一块（读 · 写面比对 · 提交核暂存件）与原生那一块（两台之间复制 `transfer-copy` 的 SFTP 腿上传时边传边算）都用 ·
/// ② 纯算术（`ring`）· ③ 只认「一串字节的摘要」。
pub mod digest;
/// 后端够用户文件的那一扇门（这台自己的文件管理面，`files-*` 那几问的进程内分派）。① 账号库 · 资产 · 足迹 · 控制面 · 中转都经它读写用户文件 ·
/// ② 只收发线上类型，平台差异在文件管理那一面 · ③ 只认「一份文件的读 / 写 / 列 / 删」，不认那是谁的配置。
pub mod door;
/// 读路径的越界围栏（`canonicalize` ＋ 前缀校验，挡符号链接逃逸 / `../` 穿越）。① observe（按路径读会话 · 全文搜索 · 骨架）与 history（会话清单 · 藏起来的目录）都过它 ·
/// ② 解链接经 `std::fs` · ③ 只认「一个根 ＋ 一个候选路径」，根是哪一个由调用方给（原 `observe/fence.rs`）。
pub mod fence;
/// 按名字判一项是哪一种 · 那一种的词。① 文件管理那一块（图标 · 「类型」那一列 · 几道门 · 聊天附件回包）与适配层（记录里认出的附件）都用 ·
/// ② 纯函数 · ③ 只认「一个名字 ＋ 是不是目录」，不认那是谁的文件。
pub mod file_class;
/// 托管进程的家（数据目录底下 `<种>/<id>/`，0700）与判活的那把目录锁 · 陈旧清扫。① 托管终端（host）与屏（screens）各用一份家 ·
/// ② 锁与写经 `platform::fs::Own` · ③ 只认「一层目录 ＋ 一把锁 ＋ 用的一方给的标记文件名」，家里放什么由用的一方定。
pub mod hosted_home;
/// 这份后端是谁（身份 · 身份戳的拼法 · 二进制的名字 · 出自哪一版）。① 控制面 · 拨号 · 宿主 · 协议零件 · 入口都报它 · ② 编译期常量 ·
/// ③ 只认「这一份构建」，不认谁在问。
pub mod id;
/// 一份 JSON 原文里就地设一格 / 往数组加一项，别的字节不动（＋ 行号 ＋ diff）。① 足迹（「待办」要贴的改法）与适配层（settings 里就地补中转地址那一格）都用 ·
/// ② 纯文本 ＋ `serde_json` · ③ 只认「JSON 原文 ＋ 一条键路径」，不认那是谁的设置。
pub mod json_patch;
/// 离线那台的上次值那一份（`~/.cc-monitor/cache/last-seen.json`）的存储。① footprint（界面那两样：账号清单 · 「文件与数据」）与 history（组的上次所知）都记进它 ·
/// ② 读经 `own_state`，写经 `platform::fs::Own` 的锁与写口 · ③ 只认「一台几样、一样一份应答连形状指纹」，每样怎么核归记它的那一处。
pub mod last_seen_store;
/// 两份文本逐行比（行差的算法 ＋ 线上那一形 `LineDiff` 的拼法）。① 适配层（写类工具那一张卡的行差）与足迹（「待办」要贴的改法，经 [`json_patch`]）都用 ·
/// ② 纯文本 · ③ 只认「改前 ＋ 改后两段文本」，不认那是谁的文件。
pub mod line_diff;
/// 这台偏好那份文件（`prefs.json`）的形状、形状上的界与读。① control（值域 · 整份写 · 带值域的读）、history（隐藏的判定读那两格）与 host（托管终端读状态行）都读 ·
/// ② 读经 `common::own_state` · ③ 只认那份文件长什么样、读不读得懂；值域、写与「拿它做什么」在各自那一层。
pub mod machine_prefs;
/// 只听回环的那一个地址。① stream（常驻监听口）· relay（中转的宿主）· control（本机探口）都绑 / 连它 · ② `std::net` 的常量 · ③ 只认「回环」。
pub mod net;
/// 后端自家目录的几个名字与权限位（只是常量；建目录经 `platform::fs::Own::ensure_dir`）。① 原生那一块与文件管理那一块（暂存区）都认这几个名字 ·
/// ② 只是常量 · ③ 一个盘都不碰。
pub mod own_dir;
/// 后端自有状态文件的读三态与编码。① 写自家状态的各份（control · accounts · assets · history · relay · dial）读都经它 ·
/// ② 读经 `platform::fs::Ro`，写不在这里（经 `platform::fs::Own::write`）· ③ 只认「一份文件整份读、整份换」。
pub mod own_state;
/// 清理器：照声明表那一格保留删自家家里该删的那几份（按会话的 · 盖旧版前留的原文）。① 常驻入口在活会话表的「有会话离开活的」那一声上接它 ·
/// ② 碰盘经 `platform::fs` · ③ 只认声明表的几格，不认模块。
pub mod own_sweep;
/// 一串互不相干的活分给几条线程、按原序交回（线程数只在这里算）· 常驻线程池。① observe（全文搜索 · 记录预读）与 history（历史清单按记录目录扫）都用 ·
/// ② `std::thread` · ③ 只认「一串活」，不认活是什么（原 `observe/par.rs`）。
pub mod par;
/// **线上送回来的路径字节还原成 `PathBuf`**（线上那两种形本身住 `cmd_wire::files::WirePath`）。
///
/// 它满足门槛的方式：①（≥2 层）文件管理那一块与原生那一块（两台之间复制 `transfer-copy` 的本机落点）都要把字节还原成路径 ——
/// 两块之间零互相依赖，共用的只许在这一层。②（平台无关）`OsStr::from_encoded_bytes_unchecked`，标准库在哪都一样。
/// ③（无域知识）它只认「一串字节」，不认那是哪个文件、拿去干什么。
pub mod path_wire;
/// 一次失败给人看的那一句 ＋ 下层原话（原话进复制详情，不上句子）。① control（两台之间复制 `transfer-copy`）与 dial（SFTP）都回它 · ② 纯数据 · ③ 只认「一句 ＋ 原话」。
/// 根底下路径的两道解析（词法 ＋ 父目录解链接）。① 文件管理那一块（写面 · 提交 · 解压 · 分块上传）与原生那一块（两台之间复制 `transfer-copy` 的本机落点）都过它 ·
/// ② 读盘经 `platform::fs::Ro`（解链接）· ③ 只认「根 ＋ 一段相对路径」，不认落点是谁的数据。
pub mod root_path;
pub mod said;
/// 「此刻显示这个会话的终端」那一形（`session-terminals` 的回包 · `session-window` 拿去对连接表的那一份）。① observe（读出来）与 dial（拿去对这台的连接表）
/// 都用，本机后端问那台、拿回来对 · ② 纯数据 · ③ 只认「一个终端 ＋ 它那条 ssh 连接的四元组」。
pub mod seen_terminal;
/// 「这台机器上现在有哪些 tmux 会话」那一张快照。① control（`gate::list_sessions` 判活、`ccm` 铸名避让）与 observe（`watcher` 焐热）都用 ——
/// 住 `control/` 的话 watcher 要走一条 `observe → control` 的回边，住 `observe/` 的话 Gate 引用不到 · ② 起的是跨平台的 `tmux` · ③ 只认「会话名 + `@ccm_sid`」。
pub mod session_snapshot;
/// 暂存区：位置与建法、件的键长与后缀，加落进用户目录的那一下 `land`（上传提交与下载上位都只经它）。① 原生那一块（两台之间复制 `transfer-copy`）与文件管理那一块（提交、孤儿扫）都认 · ② 落进用户目录只此一处 · ③ 只认「暂存件 ＋ 目标路径」。
pub mod staging;
/// 公历换算与 ISO8601 时刻。① control（额度时刻排字 · 账号库操作戳）、observe（搜索与历史清单的时刻）、agents（子运行时刻 · 额度窗口重置）都用 ·
/// ② 纯算术 · ③ 只认日历。
pub mod time;
/// 「tmux 的打印通道必须是 UTF-8」这一个口径的家。① 只在「`-u` 与 `LC_ALL=C.UTF-8` 是一个口径的两种表示」这个读法下成立
/// （同一个开关 · `-u` 压在 env 之上 · 两者在调用点上不可互换，逐条在该模块头注里）。
pub mod tmux_utf8;
/// 托管进程从哪个程序跑：按版本的副本（`<那一层>/.bin/<版本>/ccm(.exe)`）。① 托管终端与屏的托管进程都从它跑 ·
/// ② 复制与删经 `platform::fs::Own` · ③ 只认「一层目录 ＋ 一个版本名 ＋ 自己这份程序」。
pub mod versioned_bin;
/// 带键集合的「没变 / 只给变了的 / 整份」（每种问法一份备忘）。① 会话列表（history）与目录列表（files）都答这一形 · ② 序列化 ＋ 摘要 ·
/// ③ 只认「排好的一串键 ＋ 成品」，不认那是会话还是文件。
pub mod views;

// 测试档的家一开始就是沙箱（`src/common/test-home`）：这一行让链接器把它的启动段带进本包的测试二进制。
#[cfg(test)]
#[used]
static TEST_HOME: fn() = test_home::linked;

#[cfg(test)]
#[path = "../../../tests/backend/common/text_home_guard.rs"]
mod text_home_guard;
