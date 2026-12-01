//! 连常驻后端的入方向发送端 —— 往那条长连接的写半边发命令、按 `id` 收应答。桌面 monitor 与手机核心同一份
//! （monitor `inbound_client.rs` 只剩每台一个客户端的登记表与链路状态，转用这里）。
//!
//! # 「Hello 之前不许写」做成不可表示（对称于后端的 `wire::HelloFlushed`）
//!
//! ```text
//! attach::handshake（远端，重连循环 feed）/ 本机宿主那条流 → 双工流
//! └── split_and_park(stream) ─→ (ReadHalf, ParkedWriter<WriteHalf>)
//! │                            ▲ 身上没有任何写方法
//! │                            └── .into_client(hello: BackendHello)
//! └── ReadHalf → 既有 reader task      ▲ 只能由 hello 那一帧换来
//! ```
//!
//! 收到 Hello 之前，握手那一步手里只有一个 [`ParkedWriter`]，它没有可调的写（比「注释 + 扫文本的机检」强一档）。
//! 切分与停放是同一个函数（[`split_and_park`]）⇒ 生产代码里不存在可写的裸 `WriteHalf` 窗口。
//! 剩下的绕过方式：自己造一个假的 `frame::Hello` 去换见证（调用点显眼的胡来），或手里本来就有一条双工流、自己去切。
//! 后者在 monitor 那一侧没有着手处：`stream_source` 手里只有通道里的行与 [`InboundClient`]（没有写方法），一条流都拿不到；
//! [`split_and_park`] 只开给本 crate（握手那一步）。
//!
//! # 超时归客户端
//!
//! backend 零定时器 ⇒ [`InboundClient::call`] 自带超时，超时后补发一条 `cancel` 让后端别白跑。调用方放弃等待（这个 future 被丢）与超时同一格：
//! 命令已入队、还没拿到结局就走人 ⇒ 同一条 `cancel` 补发（`AbandonGuard`）。对可取消档（`Run::Async`）这一条真能把活停下；对阻塞档它照旧回 `not_cancellable`。
//! 对端不认撤单要说出来：握手没交出 `cancel` ⇒ 不补发、`Timeout.withdraw` 带 `NotOffered` ＋ warn；补发之后被回 `not_cancellable` ⇒ warn 点名那条命令。

use comms_inward::chan::wire::{Offer, Withdraw, WITHDRAW_OP, WITHDRAW_REFUSED};
// 「问后端失败了」那一套词（失败原因 · 在等应答的上限）住通信层 crate，与分流规则同一个家。
/// 一问成了交回的那一份（回包 ＋ 跟在应答那一行后面的原样体）：与后端分派那一层的结局同一个类型。
pub use cmd_wire::frame::Answer;
pub use comms_inward::backend_route::{CallError, MAX_PENDING};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, watch};

/// 待写队列容量。满了 [`InboundClient::call`] 会**等**（背压），不丢命令 ——
/// 丢一条命令的后果是调用方永远等不到应答，比慢一点糟得多。
pub const WRITE_QUEUE_CAPACITY: usize = 64;

/// 一条命令的结局（由收帧侧路由过来）。
#[derive(Debug, Clone, PartialEq)]
enum Outcome {
    Reply {
        ok: bool,
        code: Option<String>,
        said: Option<String>,
        detail: Option<String>,
        data: Option<Value>,
        /// 跟在应答那一行后面的原样体（行协议，[`crate::line`]）。
        body: Option<Vec<u8>>,
    },
    Cancelled,
}

/// 交给 writer task 的活。关写半边是一条显式指令（让后端的入方向 reader 见 EOF 寿终），不是「写任务结束时顺手做的事」：
/// 一次性探测想要这个收尾，长连接不想要。关写半边不会让后端退出（`tests/e2e/inbound-backend-frames.sh` 第 9 条）：backend 只在
/// ① `writer_task` 结束（stdout 关了）或 ② 收到停机信号 时退出（见其 `main.rs` 的 select）。
enum WriteJob {
    /// 一帧的字节（不带体的一行，或带体的一行连体，[`crate::line::frame_bytes`]）。
    Line(Vec<u8>),
    /// 只编进测试档：两条起真后端的判据拿它演「宿主走了 / 关写端不带走后端」。生产里没有关写半边这回事。
    #[cfg(any(test, feature = "test-support"))]
    CloseWrite,
}

/// **Hello 见证**：拿到它 = 已经真的收到过后端的 `hello` 帧。
///
/// 唯一构造入口是 [`BackendHello::of`]：它要一帧真解出来的 hello。字段私有 ⇒ 外部造不出来。
#[derive(Debug, Clone)]
pub struct BackendHello {
    /// 握手交出的能力事实 —— 「认不认」只问它（家在 `chan::wire::Offer`）。
    offer: Offer,
}

impl BackendHello {
    /// 那台交来的 hello ⇒ 见证。
    pub fn of(hello: &cmd_wire::frame::Hello) -> Self {
        Self {
            offer: Offer::of(hello),
        }
    }
}

/// 「重新对齐」那条帧命令：它的应答顺带交回那台当下的能力事实（见 [`InboundClient::take_fresh_facts`]）。
pub const RESYNC_OP: &str = "resync";

/// **停在手里的写半边** —— 身上没有任何写方法。
///
/// 唯一出口是 [`ParkedWriter::into_client`]，而它要一个 [`BackendHello`]。
/// 这就是「Hello 之前不许写」在 monitor 侧的落点。
pub struct ParkedWriter<W> {
    inner: W,
}

/// 把流切成两半，并且在同一个表达式里把写半边停住。`split()` 与 `park()` 分开的话，两者之间有一个可写的裸 `WriteHalf` 窗口，
/// 类型系统保护不了，文本机检也能被尾随注释或一句 `w.write(..)` 绕过 ⇒ 让那个窗口根本不存在：调用方拿不到裸 `WriteHalf`，只能拿到 [`ParkedWriter`]；
/// 只开给本 crate：全仓只有握手那一步（`attach::handshake`）切流。
pub(crate) fn split_and_park<S>(
    stream: S,
) -> (
    tokio::io::ReadHalf<S>,
    ParkedWriter<tokio::io::WriteHalf<S>>,
)
where
    S: tokio::io::AsyncRead + AsyncWrite + Send + 'static,
{
    let (r, w) = tokio::io::split(stream);
    (r, ParkedWriter { inner: w })
}

/// 把一个已经拿在手里的写半边停下。
///
/// **只在测试期存在**（本 crate 的测试档，与给别的 crate 判据用的 `test-support`）—— 生产代码一律走 [`split_and_park`]。
/// 留它是因为 `tokio::io::duplex` 造的内存管道两端本来就是分开的，没有可切的双工流；
/// 把它 gate 在 test 下，等于让「生产代码里有可写的裸 WriteHalf」这件事**编译期不可表示**，
/// 不靠扫源码去拦。
#[cfg(any(test, feature = "test-support"))]
pub fn park<W>(w: W) -> ParkedWriter<W>
where
    W: AsyncWrite + Unpin + Send + 'static,
{
    ParkedWriter { inner: w }
}

/// 停住一个本来就独立、没有对应「切」动作的写端：本机后端是 `std::process::Child`，它的 `ChildStdin` / `ChildStdout` 是两条本来就独立的管道，
/// 没有「切了忘了停」这个失效模式可防。仍然产出 [`ParkedWriter`] ⇒ 「hello 之前不许写」照旧由类型保证
/// （可写的 client 唯一的路是 [`ParkedWriter::into_client`]，它要一个 [`BackendHello`] 见证）。
/// 远端那条路用不了它：握手那一步（`attach::handshake`）要的 [`ParkedWriter`] 只能由 [`split_and_park`] 从可切的双工流产出。
/// 它没有判据钉「只许本机用」：有人拿它去停一个真的从双工流切出来的写端，就绕过了上面那道门。
pub fn park_owned_writer<W>(w: W) -> ParkedWriter<W>
where
    W: AsyncWrite + Unpin + Send + 'static,
{
    ParkedWriter { inner: w }
}

impl<W> ParkedWriter<W>
where
    W: AsyncWrite + Unpin + Send + 'static,
{
    /// 收到 Hello 之后，把停着的写半边换成一个能发命令的客户端。
    ///
    /// 写半边被移进一个独立的 writer task —— 之后没有任何人还能直接碰它。
    pub fn into_client(self, hello: BackendHello) -> Arc<InboundClient> {
        let (tx, mut rx) = mpsc::channel::<WriteJob>(WRITE_QUEUE_CAPACITY);
        let mut w = self.inner;
        spawn(async move {
            while let Some(job) = rx.recv().await {
                let line = match job {
                    WriteJob::Line(l) => l,
                    // 只有明确要求时才关写半边 —— 见 `InboundClient::close_write`（只在测试档）。
                    #[cfg(any(test, feature = "test-support"))]
                    WriteJob::CloseWrite => {
                        use copy_core::discard::{Discard, Why};
                        w.shutdown().await.discard(Why::DeadLink);
                        break;
                    }
                };
                if let Err(e) = w.write_all(&line).await {
                    tracing::warn!("inbound_client 写失败（{e}）；停写");
                    break;
                }
                // 逐行 flush：命令是交互式的，攒批只会让应答莫名其妙地晚到。
                if let Err(e) = w.flush().await {
                    tracing::warn!("inbound_client flush 失败（{e}）；停写");
                    break;
                }
            }
            // 走到这里 = 通道关了或写崩了。**不隐式 shutdown**：关掉写半边 =
            // backend 的入方向 reader 寿终 ⇒ 这条连接**再也发不出命令**。
            // 长连接上那是不可接受的，所以关不关由调用方用 `CloseWrite` 明说。
        });
        Arc::new(InboundClient {
            offer: std::sync::RwLock::new(hello.offer),
            nonce: connection_nonce(),
            seq: AtomicU64::new(0),
            writes: tx,
            pending: Mutex::new(Pending::default()),
            machine: std::sync::OnceLock::new(),
            tz: std::sync::OnceLock::new(),
            read_end: watch::channel(false).0,
        })
    }
}

/// 一条连接上的入方向客户端。
pub struct InboundClient {
    /// 握手那一刻的能力事实；`resync` 的应答会把它换成那台当下的（[`RESYNC_OP`]）。
    offer: std::sync::RwLock<Offer>,
    /// 本连接的号段前缀。**每连接一套** —— 重连后的 `id` 与上一条连接不撞。
    nonce: String,
    seq: AtomicU64,
    writes: mpsc::Sender<WriteJob>,
    pending: Mutex<Pending>,
    /// 这条连接通往哪台（[`InboundClient::name_machine`]，宿主登记时记下）：给人看的话里称呼它。没登记过 ⇒ 空（称「该机」）。
    machine: std::sync::OnceLock<String>,
    /// 看的这一台的时区（IANA 名，[`InboundClient::set_viewer_tz`]）：每条请求信封都带；没给 ⇒ 不带（后端按 UTC 写）。
    tz: std::sync::OnceLock<String>,
    /// 读那一半见了底（[`InboundClient::note_read_end`]）：对端收掉了这条流。
    read_end: watch::Sender<bool>,
}

/// 登记表里的一格：等结局的那一头 ＋它若是补发的撤单，撤的是哪条命令（回「停不下来」时点名）。
struct Waiter {
    tx: oneshot::Sender<Outcome>,
    withdraws: Option<String>,
    /// 问的是哪条（问别台 ⇒ `命令@那台`）与什么时候登记的：登记表满了那一行照它数。
    asks: String,
    since: std::time::Instant,
}

/// 登记表：在等结局的那几格 ＋ 这一段满着说过没有（满了只说一次，又登记上一条才算这一段完了）。
#[derive(Default)]
struct Pending {
    waiters: HashMap<String, Waiter>,
    full_said: bool,
}

/// 登记表里此刻谁在等：各条各几格（`命令=条数`，多的在前，同数按名）与最老那一格等了多久。
fn who_waits(waiters: &HashMap<String, Waiter>) -> (String, Duration) {
    let mut by: HashMap<&str, usize> = HashMap::new();
    for w in waiters.values() {
        *by.entry(w.asks.as_str()).or_default() += 1;
    }
    let mut by: Vec<(&str, usize)> = by.into_iter().collect();
    by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let counts: Vec<String> = by.iter().map(|(c, n)| format!("{c}={n}")).collect();
    let oldest = waiters
        .values()
        .map(|w| w.since.elapsed())
        .max()
        .unwrap_or_default();
    (counts.join(", "), oldest)
}

impl InboundClient {
    /// 记下这条连接通往哪台（只认第一次）：形状对不上那一句按这个名字说。[`cmd_wire::LOCAL`] ⇒ 称「本机」。
    pub fn name_machine(&self, origin: &str) {
        self.machine.get_or_init(|| origin.to_string());
    }

    /// 记下看的这一台的时区（只认第一次；`None` ⇒ 不带）。桌面登记时交 `platform_core::tz::iana_name`（只看长相），手机交系统那一份。
    pub fn set_viewer_tz(&self, tz: Option<String>) {
        if let Some(tz) = tz {
            self.tz.get_or_init(|| tz);
        }
    }

    /// backend 声明接受这条命令吗。答案只住 [`Offer::admits`]（能力协商的家）。
    pub fn accepts(&self, cmd: &str) -> bool {
        self.offer_now().admits(cmd)
    }

    /// 这一端怎么称呼这条连接通往的那台（登记时记下的名字，称呼照 `chan::said::machine`）：报错里那一句与请求信封的 `called` 都照它。
    /// 没登记过（判据里直接造的客户端）⇒ `None`，报错里那一句说「该机」。
    fn machine_said(&self) -> Option<String> {
        self.machine.get().map(|m| {
            comms_inward::chan::said::machine(&comms_inward::origin::Origin::named(m.as_str()))
        })
    }

    /// 那台机器的能力事实（拷贝一份给 webview / 外部前端）。
    pub fn offer(&self) -> Offer {
        self.offer_now().clone()
    }

    fn offer_now(&self) -> std::sync::RwLockReadGuard<'_, Offer> {
        self.offer.read().unwrap_or_else(|e| e.into_inner())
    }

    /// `resync` 应答里那台当下的能力事实 ⇒ 换进 [`Offer`]（唯一住处）。应答里没有那一格（旧后端）⇒ 不动。
    fn take_fresh_facts(&self, data: Option<&Value>) {
        let Some(got) = data.and_then(|d| d.get("unavailable")) else {
            return;
        };
        match Vec::<cmd_wire::frame::Unavailable>::deserialize(got) {
            Ok(u) => self
                .offer
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .refresh_facts(&u),
            Err(e) => tracing::warn!("resync 交回的 `unavailable` 解不开，照用握手那一份：{e}"),
        }
    }

    /// 本连接内唯一的请求 `id`。
    ///
    /// 形状 `<连接 nonce>-<单调序号>`：nonce 让重连后的号段不撞，序号在连接内唯一
    /// ⇒ backend 的 `duplicate_id` 拒绝路径在正常情况下打不到。
    fn fresh_id(&self) -> String {
        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        format!("{}-{n}", self.nonce)
    }

    /// 发一条命令并等应答。
    ///
    /// # ★ 超时覆盖**写入 + 等应答**两段，不只是后者
    ///
    /// 第一版把 `writes.send(..).await` 放在 `timeout` 外面。D 审计给出了完整的死锁链，
    /// 而且每一环都是本仓自己写下来的事实：
    ///
    /// ```text
    /// monitor 读侧一停（收事那一头卡住，重连循环交事那一步跟着等）
    ///   → backend stdout 反压
    ///   → backend 应答通道满（IPC-PROTOCOL 第 4 条：「满时阻塞入方向正是想要的」）
    ///   → backend 停读 stdin
    ///   → monitor 的 write_all 永久 pending（记着这条）
    ///   → 写队列（64）填满
    ///   → call() **无视自己的 timeout 永久挂起**
    /// ```
    ///
    /// 而 `src/doc/IPC-PROTOCOL.md` 把「超时归客户端」写成了契约。所以两段共用**一个 deadline**。
    ///
    /// # 超时为什么**不摘登记**（只对「等应答」那一段成立）
    ///
    /// 摘掉的话，晚到的 `reply`/`cancelled` 会落进「未登记的 id」，每次超时刷一条 warn ——
    /// 而那恰恰是**预期内**的事。所以登记条目留着，由路由侧摘：路由发现
    /// `oneshot::send` 失败即知调用方已走，记 debug 而不是 warn。
    ///
    /// **写入那一段超时则相反**：那条命令根本没入队（`send` 只在有空位时才完成），
    /// 不会有任何应答回来 ⇒ 必须当场摘掉，否则就是纯泄漏。
    pub async fn call(
        &self,
        cmd: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Option<Value>, CallError> {
        self.send_until(cmd, args, None, tokio::time::Instant::now() + timeout)
            .await
    }

    /// 〔「一次调用一个绝对时刻」〕与 [`Self::call`] 同一件事，只是截止时刻由**调用方**给。
    ///
    /// 一件事由好几问组成时（分页读），发起方造一次截止时刻、每一问都拿**同一个**去等 ⇒ 越往后剩得越少，
    /// 没有一问会重新拿一整份（病 2：「每 59 s 吐一个字节的对端能拖到无限」）。
    /// 本函数**只用、不造**：写入 ＋ 等应答两段共用这一个时刻（上面「两段共用一个 deadline」同一条理由）。
    /// [`Self::call`] 是它的薄壳（`now + timeout`），其余调用方行为逐字不变。
    pub async fn call_until(
        &self,
        cmd: &str,
        args: Value,
        deadline: tokio::time::Instant,
    ) -> Result<Option<Value>, CallError> {
        self.send_until(cmd, args, None, deadline).await
    }

    /// 与 [`Self::call_until`] 同一件事，外加出口的声明（`view`：要哪几格 · 哪几格不要）——
    /// 原样放进请求信封的 `view` 那一格，后端照它把成品裁好再装运（`stream/inbound/views.rs`）。本侧不读它。
    pub async fn call_until_viewed(
        &self,
        cmd: &str,
        args: Value,
        view: &Value,
        deadline: tokio::time::Instant,
    ) -> Result<Option<Value>, CallError> {
        self.send_until(cmd, args, Some(view), deadline).await
    }

    /// **问另一台**：经这条连接通往的那个后端（本机后端）转给它持有的 `machine` 那台的常驻流 —— 信封多一格 `machine`，
    /// `view` 照带（那台照它裁）。那台认不认这条 · 形状对不对 · 做不做得到由本机后端连那台的客户端判、照码回；
    /// 这里不拿这条连接的命令表拦（那是本机后端的，不是那台的）。
    pub async fn call_at(
        &self,
        machine: &str,
        cmd: &str,
        args: Value,
        view: Option<&Value>,
        deadline: tokio::time::Instant,
    ) -> Result<Option<Value>, CallError> {
        self.send(
            Some(machine),
            cmd,
            args,
            None,
            view,
            self.viewer_tz(),
            deadline,
        )
        .await
        .map(|a| a.data)
    }

    /// **带体问一条**（行协议的原样体，[`crate::line`]）：`at` ＝ 问这条连接通往的后端持有的哪一台（同 [`Self::call_at`]）；`None` ＝ 问它自己
    /// （照它的命令表与形状指纹先拦）。`body` 跟在请求那一行后面；交回的 [`Answer`] 带着应答那一行后面跟着的体。
    /// 文件窗口经壳问的那一口（通道那一跳带体的那几问）走它。
    pub async fn exchange(
        &self,
        at: Option<&str>,
        cmd: &str,
        args: Value,
        body: Option<Vec<u8>>,
        view: Option<&Value>,
        deadline: tokio::time::Instant,
    ) -> Result<Answer, CallError> {
        self.send(at, cmd, args, body, view, self.viewer_tz(), deadline)
            .await
    }

    /// **转一问**：别人问到这一端后端、要交这条连接通往的那台的那一问（本机后端转给远端那台）——
    /// 照 [`Self::call_until_viewed`] 发，只是信封里的时区是发起方那一份（`tz`，IANA 名），不是这条连接登记的那一份：
    /// 那台照它写回包里的「几点」。`view` 缺 ⇒ 不带（＝ 全量）。
    /// 请求那一行后面跟着的体（`body`）照带过去，那台应答后面跟着的体在交回的 [`Answer`] 里。
    pub async fn relay_until(
        &self,
        cmd: &str,
        args: Value,
        body: Option<Vec<u8>>,
        view: Option<&Value>,
        tz: &str,
        deadline: tokio::time::Instant,
    ) -> Result<Answer, CallError> {
        self.send(None, cmd, args, body, view, Some(tz), deadline)
            .await
    }

    /// 这条连接登记的看的这一台的时区（[`Self::set_viewer_tz`]）；没登记 ⇒ `None`。
    fn viewer_tz(&self) -> Option<&str> {
        self.tz.get().map(String::as_str)
    }

    /// **照类型问一条**：名字取 `C::NAME`（`cmd_wire::Call` 那张表），入参照类型写，回包照 `C::Reply` 解。
    /// `at` ＝ 问这条连接通往的后端持有的哪一台（同 [`Self::call_at`]）；`None` ＝ 问它自己（照它的命令表与形状指纹先拦）。
    /// 外层 `Err` ＝ 这一问没成；里层 `Err` ＝ 问成了、回包（或入参）对不上那个类型（解码器那一句，调用方说「读不懂那台的回包」）。
    pub async fn ask<C: cmd_wire::Call>(
        &self,
        at: Option<&str>,
        req: &C,
        view: Option<&Value>,
        deadline: tokio::time::Instant,
    ) -> Result<Result<C::Reply, serde_json::Error>, CallError> {
        Ok(self
            .ask_body(at, req, None, view, deadline)
            .await?
            .map(|(r, _)| r))
    }

    /// 同 [`Self::ask`]，带体的问法：`body` 跟在请求那一行后面，应答那一行后面跟着的体一并交回（没跟 ⇒ `None`）。
    pub async fn ask_body<C: cmd_wire::Call>(
        &self,
        at: Option<&str>,
        req: &C,
        body: Option<Vec<u8>>,
        view: Option<&Value>,
        deadline: tokio::time::Instant,
    ) -> Result<Result<(C::Reply, Option<Vec<u8>>), serde_json::Error>, CallError> {
        let args = match serde_json::to_value(req) {
            Ok(a) => a,
            Err(e) => return Ok(Err(e)),
        };
        let got = self
            .send(at, C::NAME, args, body, view, self.viewer_tz(), deadline)
            .await?;
        Ok(serde_json::from_value(got.data.unwrap_or(Value::Null)).map(|r| (r, got.body)))
    }

    /// [`Self::call`] · [`Self::call_until`] · [`Self::call_until_viewed`] 共用的那一份：发一条命令、在 `deadline` 之前等它的结局。
    async fn send_until(
        &self,
        cmd: &str,
        args: Value,
        view: Option<&Value>,
        deadline: tokio::time::Instant,
    ) -> Result<Option<Value>, CallError> {
        self.send(None, cmd, args, None, view, self.viewer_tz(), deadline)
            .await
            .map(|a| a.data)
    }

    /// 发一条命令（`at` ＝ 问的是这条连接通往的后端持有的哪一台；`None` ＝ 问它自己）、在 `deadline` 之前等它的结局。
    /// `tz`：信封里的时区（自己问 ⇒ 这条连接登记的那一份；转一问 ⇒ 发起方那一份）；`None` ⇒ 不带。
    async fn send(
        &self,
        at: Option<&str>,
        cmd: &str,
        args: Value,
        body: Option<Vec<u8>>,
        view: Option<&Value>,
        tz: Option<&str>,
        deadline: tokio::time::Instant,
    ) -> Result<Answer, CallError> {
        // 只为报错里那一格「等了多久」（`Timeout.after`）：这一问开始时还剩多少。
        let timeout = deadline.saturating_duration_since(tokio::time::Instant::now());
        if at.is_none() {
            self.gate(cmd)?;
        }
        let id = self.fresh_id();
        let asks = match at {
            Some(m) => format!("{cmd}@{m}"),
            None => cmd.to_string(),
        };
        let rx = self
            .register_waiter(&id, &asks, None)
            .ok_or(CallError::TooManyPending)?;
        // 这一问还剩多少原样放进信封：后端按它（减它自己的余量）装这条命令的总期限。
        let called = self.machine_said();
        let asked = match at {
            Some(m) => Asked::At(m),
            None => Asked::Itself {
                called: called.as_deref(),
            },
        };
        let text = encode_line(&id, cmd, &args, Some(timeout), tz, view, asked);
        // 带体 ⇒ 照行协议写成带体的一帧（体跟在那一行后面原样走）。
        let line = WriteJob::Line(match body {
            None => text.into_bytes(),
            Some(b) => crate::line::frame_bytes(text.trim_end_matches('\n'), Some(&b)),
        });
        self.settle(id, cmd, rx, line, timeout, deadline).await
    }

    /// 这条连接通往的后端认不认 · 形状对不对 · 做不做得到：不行就不发，事前就拒（一个字节不出本侧）。
    fn gate(&self, cmd: &str) -> Result<(), CallError> {
        if !self.accepts(cmd) {
            return Err(CallError::Unsupported {
                cmd: cmd.to_string(),
                offered: self.offer_now().ops().to_vec(),
            });
        }
        let name = || self.machine_said().unwrap_or_else(copy_core::peer_machine);
        // typed 命令两端形状对不上 ⇒ 不发（发了也解不对）；那一句带上这台的称呼（登记时记下的名字）。
        if self.offer_now().shape_differs(cmd) {
            return Err(CallError::Differs {
                cmd: cmd.to_string(),
                said: copy_core::backend_differs(&name()),
            });
        }
        // 那台握手时说过做不到 ⇒ 不发，事前就拒（一个字节不出本侧）。
        // 那一句照那台的码、按这条连接登记的名字说（同上面 `Differs`）：那台 hello 里写的是它自称（「本机」），转到这一侧就说错了机器。
        if let Some(code) = self.offer_now().unavailable(cmd).map(str::to_string) {
            return Err(CallError::Unavailable {
                cmd: cmd.to_string(),
                said: copy_core::unavailable(&code, &name()),
                code,
            });
        }
        Ok(())
    }

    /// 编好的那一行入队、等它的结局（入队之后调用方走人 ⇒ 补发撤单）。
    async fn settle(
        &self,
        id: String,
        cmd: &str,
        rx: oneshot::Receiver<Outcome>,
        line: WriteJob,
        timeout: Duration,
        deadline: tokio::time::Instant,
    ) -> Result<Answer, CallError> {
        match tokio::time::timeout_at(deadline, self.writes.send(line)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => {
                self.take_pending(&id);
                return Err(CallError::Disconnected);
            }
            Err(_elapsed) => {
                // 没入队 ⇒ 不会有应答 ⇒ 摘掉，也不用补 cancel（backend 没见过这条命令）。
                self.take_pending(&id);
                return Err(CallError::Timeout {
                    after: timeout,
                    withdraw: Withdraw::Unsent,
                });
            }
        }
        // 从这一刻起它已经入队、后端会去跑它 ⇒ 调用方在拿到结局之前走人（超时，或者这个 future 被丢：`select!` 输了 / 任务被撤 / 界面点了「取消」）
        // 都要补发一条 `cancel`，让后端别白跑（不然那条命令照跑到它自己的期限）。
        let mut abandon = AbandonGuard {
            client: self,
            id: Some(id),
            cmd,
        };
        let outcome = tokio::time::timeout_at(deadline, rx).await;
        if outcome.is_ok() {
            // 拿到了结局（应答 / 已取消 / 断连）⇒ 没什么可撤的。
            abandon.id = None;
        }
        match outcome {
            Ok(Ok(Outcome::Reply {
                ok: true,
                data,
                body,
                ..
            })) => {
                if cmd == RESYNC_OP {
                    self.take_fresh_facts(data.as_ref());
                }
                Ok(Answer { data, body })
            }
            Ok(Ok(Outcome::Reply {
                code,
                said,
                detail,
                data,
                ..
            })) => Err(CallError::Remote(cmd_wire::failed::Failed {
                code: cmd_wire::failed::Failed::code_or_fallback(code),
                said: said.unwrap_or_default(),
                detail: detail.unwrap_or_default(),
                data,
            })),
            Ok(Ok(Outcome::Cancelled)) => Err(CallError::Cancelled),
            // 登记条目被摘掉/连接没了 ⇒ 发送端 drop。
            Ok(Err(_)) => Err(CallError::Disconnected),
            // 超时：`abandon` 还拿着 id ⇒ 它在本函数返回时补发那条 `cancel`（与「被丢」同一处，不发两次）。
            Err(_elapsed) => Err(CallError::Timeout {
                after: timeout,
                withdraw: self.offer_now().withdraw(cmd),
            }),
        }
    }

    /// 收到 `{"kind":"reply",…}` 时调。返回是否找到了对应的等待者。
    pub fn route_reply(
        &self,
        id: &str,
        ok: bool,
        code: Option<String>,
        said: Option<String>,
        detail: Option<String>,
        data: Option<Value>,
    ) -> bool {
        self.deliver(
            id,
            Outcome::Reply {
                ok,
                code,
                said,
                detail,
                data,
                body: None,
            },
        )
    }

    /// 读的一侧读到一行完好、它的体超过上限（[`crate::line::Framed::BodyOver`]，体已丢）时调：那一行是应答、id 有人在等 ⇒
    /// 那一问当场失败（码 [`cmd_wire::BODY_TOO_LARGE`]，那一句 `link.reply.bodyOver`：点名那台与上限），不等到期限。回：交到了谁手里没有。
    pub fn body_over(&self, line: &str, bytes: u64) -> bool {
        #[derive(Deserialize)]
        struct Head {
            kind: String,
            #[serde(default)]
            id: String,
        }
        let Ok(head) = serde_json::from_str::<Head>(line) else {
            return false;
        };
        // 没人在等（那一问已超时 · 撤了）⇒ 不经 `deliver`：它那句「id 没登记」会把这个本侧编的码说成那台答的。
        if head.kind != "reply" || !lock(&self.pending).waiters.contains_key(&head.id) {
            return false;
        }
        let cap = crate::line::BODY_CAP.bytes;
        let name = self.machine_said().unwrap_or_else(copy_core::peer_machine);
        self.deliver(
            &head.id,
            Outcome::Reply {
                ok: false,
                code: Some(cmd_wire::BODY_TOO_LARGE.to_string()),
                said: Some(copy_core::copy_text(
                    "link.reply.bodyOver",
                    &[("machine", &name), ("cap", &cap.to_string())],
                )),
                detail: Some(format!("reply body {bytes} bytes over cap {cap}")),
                data: None,
                body: None,
            },
        )
    }

    /// 收到 `{"kind":"cancelled",…}` 时调。返回是否找到了对应的等待者。
    pub fn route_cancelled(&self, id: &str) -> bool {
        self.deliver(id, Outcome::Cancelled)
    }

    /// 流上这一行进不进（帧门，[`crate::frames::admit`]）。
    pub fn admit(&self, line: &str) -> crate::frames::Admit {
        crate::frames::admit(&self.offer_now(), line)
    }

    /// 显式关掉写半边 —— backend 的入方向 reader 见 EOF 后寿终。只编进测试档。长连接上调它 = 之后再也发不出任何命令，而连接看起来一切正常；
    /// 做成一条要主动发的指令，是为了让这个区别在调用点显形。它不会让后端退出（见 [`WriteJob`]）。
    /// 回的那个 future 到「对端处理完这条流结束」（它收掉这条流、读那一半见了底，[`InboundClient::note_read_end`]）才完成。
    #[cfg(any(test, feature = "test-support"))]
    pub fn close_write(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        #[expect(
            clippy::disallowed_methods,
            reason = "只编进测试档的关写半边：入不了队就记一行 debug，不是丢帧"
        )]
        let queued = self.writes.try_send(WriteJob::CloseWrite);
        if queued.is_err() {
            // 队列满 / 写任务已退。**说出来** —— 调用方会以为已经关了。
            tracing::debug!("inbound_client close_write 未能入队（写队列满或写任务已退）");
        }
        let mut ended = self.read_end.subscribe();
        async move {
            if ended.wait_for(|e| *e).await.is_err() {
                tracing::debug!("inbound_client 等「读到底」时这条连接已经拆了 ⇒ 当收掉了");
            }
        }
    }

    /// 读这条连接的那一方读到底了（对端收掉了这条流）时调一次。
    pub fn note_read_end(&self) {
        self.read_end.send_replace(true);
    }

    /// 断连：叫醒所有还在等的调用方（它们会拿到 [`CallError::Disconnected`]）。
    pub fn shutdown(&self) {
        let n = {
            let mut p = lock(&self.pending);
            let n = p.waiters.len();
            p.waiters.clear();
            n
        };
        if n > 0 {
            tracing::debug!("inbound_client 断连，叫醒 {n} 个等待中的命令");
        }
    }

    fn deliver(&self, id: &str, outcome: Outcome) -> bool {
        let Some(Waiter { tx, withdraws, .. }) = self.take_pending(id) else {
            // ★ 归不到任何命令头上的应答。**最要紧的是别把 code/said 丢了** ——
            // 它们往往是唯一能说清「为什么那条命令没反应」的东西。
            //
            // backend 对**协议级**错误（坏 JSON / 超长单行）回的 `id` 是**空串**
            // （它那时还不知道 id 是什么），所以空 id 不是「回显错了」，是这一类。
            let detail = match &outcome {
                Outcome::Reply {
                    ok: false,
                    code,
                    said,
                    ..
                } => format!(
                    "（错误应答 code={} message={}）",
                    code.as_deref().unwrap_or("-"),
                    said.as_deref().unwrap_or("-")
                ),
                _ => String::new(),
            };
            if id.is_empty() {
                tracing::warn!(
                    "远端后端回了一条**协议级**错误应答（id 为空，归不到具体命令）{detail} —— \
                     多半是上一条命令的 JSON 坏了或超过单行上限；那条命令会走本地超时"
                );
            } else {
                tracing::warn!(
                    "入方向应答的 id `{id}` 没有登记{detail} —— 要么后端回显错了 id，\
                     要么登记表满时补发的 cancel 回来了"
                );
            }
            return false;
        };
        // 补发的撤单被回「停不下来」⇒ 说出来（落 debug 等于静默）。
        if let (
            Some(cmd),
            Outcome::Reply {
                ok: false,
                code: Some(code),
                ..
            },
        ) = (&withdraws, &outcome)
        {
            if code == WITHDRAW_REFUSED {
                tracing::warn!("对端不认撤单：`{cmd}` 停不下来，会照跑完（本地已不再等它）");
            }
        }
        if tx.send(outcome).is_err() {
            // 正常：调用方已超时走人（或那是一条 fire-and-forget 的 cancel）。
            tracing::debug!("入方向应答 `{id}` 晚到，调用方已走");
        }
        true
    }

    /// 登记一个等待者。表满 → `None`。
    ///
    /// # ★ 满之前先回收「调用方已走」的登记
    ///
    /// 「超时不摘登记」那条设计有个前提：晚到的应答终会把登记摘掉。
    /// D 审计指出这个前提在**背压路径上不成立** —— backend 侧 cancel 的两条应答都是
    /// `try_send`（`stream/inbound/`），应答通道满时**静默丢弃**，被 abort 的命令也不补应答。
    /// 那条 id 就永远等不到任何帧，是真泄漏；每次超时消耗 2 格，128 次封死 256 格，
    /// **而且后端恢复之后也不会自愈**。
    ///
    /// 回收判据用 `oneshot::Sender::is_closed()`：接收端已 drop = 调用方早走了，
    /// 这条登记留着只是为了「让晚到的应答别刷 warn」，满的时候它显然不值那个价。
    /// 不需要定时器，只在真要满的那一刻扫一次。
    fn register_waiter(
        &self,
        id: &str,
        asks: &str,
        withdraws: Option<String>,
    ) -> Option<oneshot::Receiver<Outcome>> {
        let (tx, rx) = oneshot::channel();
        let mut p = lock(&self.pending);
        if p.waiters.len() >= MAX_PENDING {
            let before = p.waiters.len();
            p.waiters.retain(|_, waiter| !waiter.tx.is_closed());
            let reclaimed = before - p.waiters.len();
            if reclaimed > 0 {
                tracing::debug!("入方向登记表满，回收了 {reclaimed} 条调用方已走的登记");
            }
            if p.waiters.len() >= MAX_PENDING {
                if !p.full_said {
                    p.full_said = true;
                    let (counts, oldest) = who_waits(&p.waiters);
                    tracing::warn!(
                        "在等的登记表满了（{} 条都还在等）：拒了 `{asks}`；在等的 {counts}；最老的等了 {} ms",
                        p.waiters.len(),
                        oldest.as_millis()
                    );
                }
                return None;
            }
        }
        p.full_said = false;
        p.waiters.insert(
            id.to_string(),
            Waiter {
                tx,
                withdraws,
                asks: asks.to_string(),
                since: std::time::Instant::now(),
            },
        );
        Some(rx)
    }

    /// 当前登记数（测试用；生产没有读者，别拿它做判断）。
    #[cfg(any(test, feature = "test-support"))]
    pub fn pending_len(&self) -> usize {
        lock(&self.pending).waiters.len()
    }

    /// 判据用：登记一个等待者（表满 ⇒ `None`；拿着的那一份不放，它就一直算「调用方还在」）。
    #[cfg(any(test, feature = "test-support"))]
    pub fn register(&self, id: &str, asks: &str) -> Option<impl Send> {
        self.register_waiter(id, asks, None)
    }

    /// 判据用：本连接下一个请求 `id`。
    #[cfg(any(test, feature = "test-support"))]
    pub fn next_id(&self) -> String {
        self.fresh_id()
    }

    fn take_pending(&self, id: &str) -> Option<Waiter> {
        lock(&self.pending).waiters.remove(id)
    }

    /// 超时后补一条 `cancel`，让后端别白跑。**不等它的应答。**
    ///
    /// 它自己那条应答也登记（接收端立刻丢掉）——这样路由到它时走的是
    /// 「调用方已走」的 debug 路径，而不是「未登记的 id」的 warn。
    ///
    /// **登记不上就不发**：登记表满时硬发出去，那条应答回来一定落进 unknown-id 的 warn，
    /// 而那正是登记它想避免的噪声 —— 在表已经满、日志最该干净的时候刷。
    fn fire_and_forget_cancel(&self, target: &str, cmd: &str) {
        let w = self.offer_now().withdraw(cmd);
        match w {
            Withdraw::Asked => {}
            // 对端不认撤单：本地照撤、一帧不补，但要说出来（不静默 return）。
            Withdraw::NotOffered => {
                tracing::warn!("对端不认撤单：`{cmd}` 没法叫它停，可能照跑完（本地已不再等它）");
                return;
            }
            // `Offer::withdraw` 不给这一档（它只问已发出的那条）。
            Withdraw::Unsent => return,
        }
        let id = self.fresh_id();
        let Some(_keep_quiet) = self.register_waiter(&id, WITHDRAW_OP, Some(cmd.to_string()))
        else {
            tracing::debug!("登记表满，跳过超时补发的 cancel：target={target}");
            return;
        };
        let line = encode_request(
            &id,
            WITHDRAW_OP,
            &serde_json::json!({ "target": target }),
            None,
            None,
            None,
        );
        // `try_send`：这是 best-effort 的收尾，绝不为它阻塞调用方。
        #[expect(
            clippy::disallowed_methods,
            reason = "超时补发撤单是尽力收尾：入不了队就收掉那一问并记一行 debug，丢的是收尾不是帧"
        )]
        let queued = self.writes.try_send(WriteJob::Line(line.into_bytes()));
        if queued.is_err() {
            self.take_pending(&id);
            tracing::debug!("超时补发 cancel 未能入队（队列满或已断连）：target={target}");
        }
    }
}

/// **已入队、还没拿到结局**的那一条命令：这个守卫被析构时（调用方超时 / future 被丢）
/// 补发一条 `cancel{target: id}`（[`InboundClient::fire_and_forget_cancel`]，best-effort、不等应答）。
/// 拿到结局的那一刻 `id` 被取走 ⇒ 不发。
struct AbandonGuard<'a> {
    client: &'a InboundClient,
    id: Option<String>,
    /// 撤的是哪条命令 —— 对端不认 / 停不下来时点名用。
    cmd: &'a str,
}

impl Drop for AbandonGuard<'_> {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.client.fire_and_forget_cancel(&id, self.cmd);
        }
    }
}

/// 请求信封的线上形状。**用结构体而不是 `json!` map** —— 结构体字段顺序由 serde 保证，
/// 与 `serde_json` 有没有开 `preserve_order` 无关。跨轨对拍要的是**逐字节确定**。
#[derive(Serialize)]
struct RequestLine<'a> {
    id: &'a str,
    cmd: &'a str,
    args: &'a Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    within_ms: Option<u64>,
    /// 看的这一台的时区（IANA 名）：后端按它写回包里的「几点」（`IPC-PROTOCOL.md` §4）。
    #[serde(skip_serializing_if = "Option::is_none")]
    tz: Option<&'a str>,
    /// 出口的声明（要哪几格 · 哪几格不要），原样搬上线。
    #[serde(skip_serializing_if = "Option::is_none")]
    view: Option<&'a Value>,
    /// 问的是这条连接通往的后端持有的哪一台（[`InboundClient::call_at`]）；缺 ＝ 问它自己。
    #[serde(skip_serializing_if = "Option::is_none")]
    machine: Option<&'a str>,
    /// 这一端怎么称呼这条连接通往的那台（[`InboundClient::name_machine`] 记下的）：那台写「<目录> · <名字>」这类句子照它。
    /// 问它持有的别台（`machine` 那一格在）⇒ 不带：那一问的称呼归转过去那一跳的客户端。
    #[serde(skip_serializing_if = "Option::is_none")]
    called: Option<&'a str>,
}

/// 一条请求问的是谁：这条连接通往的那台自己（带不带这一端对它的称呼），或它持有的哪一台。
#[derive(Clone, Copy)]
enum Asked<'a> {
    Itself { called: Option<&'a str> },
    At(&'a str),
}

/// 把一条命令编成线上的一行（含行尾 `\n`）。**纯函数。**
///
/// 对侧是 `src/backend/wire/mod.rs::Request`（`{id, cmd, args, within_ms?, tz?, view?}`，`args` 可缺省）。
/// `within`：发起方这一发还愿意等多久（调用方给的，这里只换成毫秒搬上线；不足 1 ms 记 1）；`None` ⇒ 不带这一格。
/// `tz`：看的这一台的时区（[`InboundClient::set_viewer_tz`]）；`None` ⇒ 不带（后端按 UTC 写）。
/// `view`：出口的声明，原样搬上线；`None` ⇒ 不带这一格（＝ 全量）。
///
/// # 为什么可以 `expect`
///
/// `serde_json::Value` 在类型上就装不下会让序列化失败的东西：`Number` 不可能是 NaN/Inf，
/// `Map` 的键恒为 `String`。字段只有 `&str`/`&Value`/`u64` ⇒ 这个 `to_string` 不可失败。
pub fn encode_request(
    id: &str,
    cmd: &str,
    args: &Value,
    within: Option<Duration>,
    tz: Option<&str>,
    view: Option<&Value>,
) -> String {
    encode_line(
        id,
        cmd,
        args,
        within,
        tz,
        view,
        Asked::Itself { called: None },
    )
}

/// [`encode_request`] 外加问的是谁（[`Asked`]：它自己带称呼 `called`，或它持有的哪一台 `machine`，[`InboundClient::call_at`]）。
fn encode_line(
    id: &str,
    cmd: &str,
    args: &Value,
    within: Option<Duration>,
    tz: Option<&str>,
    view: Option<&Value>,
    asked: Asked<'_>,
) -> String {
    let within_ms = within.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX).max(1));
    let (machine, called) = match asked {
        Asked::Itself { called } => (None, called),
        Asked::At(m) => (Some(m), None),
    };
    let mut s = serde_json::to_string(&RequestLine {
        id,
        cmd,
        args,
        within_ms,
        tz,
        view,
        machine,
        called,
    })
    .expect("RequestLine 只含 &str/&Value/u64，序列化不可失败");
    s.push('\n');
    s
}

// `launch` 的参数构造器住 `backend/control/command_args.rs`：「一条命令要带哪几个业务字段」是载荷的内容，本文件只管载荷的搬运（零业务语义）。

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 每条连接一个前缀。用进程内单调计数 + 起始时间戳：**不需要密码学随机**，
/// 只需要「同一个后端进程看到的两条连接不会用同一个号段」。
fn connection_nonce() -> String {
    static CONN: AtomicU64 = AtomicU64::new(0);
    let n = CONN.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("m{t:x}.{n}")
}

/// 写任务起在哪：调用方在 tokio 运行时里 ⇒ 就在那一个；不在（monitor 的裸线程 · 同步判据）⇒ 本 crate 的一份兜底运行时（一个 worker，第一次用时建）。
fn spawn<F>(f: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    match tokio::runtime::Handle::try_current() {
        Ok(h) => {
            h.spawn(f);
        }
        Err(_) => {
            fallback_runtime().spawn(f);
        }
    }
}

fn fallback_runtime() -> &'static tokio::runtime::Runtime {
    static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("resident-client-io")
            .enable_all()
            .build()
            .expect("建不起写任务的兜底运行时")
    })
}

/// 一帧应答（`reply` · `cancelled`）交回等它的那一处 ⇒ `None`；别的帧原样交回。应答路由只此一处（远端的常驻流 · 本机的读循环）。
pub fn deliver_answer<R>(
    client: &InboundClient,
    frame: cmd_wire::frame::Frame<R>,
) -> Option<cmd_wire::frame::Frame<R>> {
    use cmd_wire::frame::Frame;
    match frame {
        Frame::Reply(r) => {
            // 应答那一行后面跟着的体（读的一头已装进 `r.body`）原样交回请求方。
            client.deliver(
                &r.id,
                Outcome::Reply {
                    ok: r.ok,
                    code: r.code,
                    said: r.said,
                    detail: r.detail,
                    data: r.data,
                    body: r.body,
                },
            );
            None
        }
        Frame::Cancelled(c) => {
            client.route_cancelled(&c.id);
            None
        }
        other => Some(other),
    }
}

#[cfg(test)]
#[path = "../../../tests/comms/resident-client/client_tests.rs"]
mod tests;
