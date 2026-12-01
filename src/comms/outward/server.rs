//! 中转 · **交换面**：一条请求从读头到收尾的全程 —— 读头 → 问上游选择（`resolve`）
//! → 连上游 → 逐块透传 + tee。
//!
//! # 名字还叫 `server.rs`
//!
//! 拆分表要的名字是 **exchange**（交换面）。拿这个路径当住址的登记已经一处都没有了：凭据出口那张
//! （`tests/common/guard-core/rules/creds_store_exits.rs`）不钉本文件，三道字节上限是 `cap_core::Cap`、数与超了怎么办写在常量上。
//! 监听那半已经在 `listen.rs`，这里剩下的就是 `exchange`；改名是另一件。
//!
//! # 中转与上游选择的分界就在这一层里的一句话上
//!
//! `handle` 里那一句 `relay.dest.resolve(r.mode, &r.key, …)` —— 递过去的是两个
//! **不透明段**，拿回来的是一个 `Destination`，**照做，不做任何判断**。

use super::door;
use super::hop::HopMeter;
use super::http1::{self, BodyView, RequestHead};
use super::route;
use super::tee::{SseSplitter, TeeSink};
use super::upstream::{self, Base, Conn, Open, OpenFor};
use super::{Ask, AuthSwap, Credentials, Destination, Destinations, Heard, StreamId};
use copy_core::discard::{Discard, Why};
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;

// ⚠ 上游的环境旋钮与默认值住上游选择（「常量跟着职责走」），是
//   每 agent 一行的表（`agents::Adapter::upstream`，跟着适配层）。中转里**没有任何可以回落的默认上游**
//   —— 这一句由 `table_guard::the_relay_has_no_default_upstream_to_fall_back_to`
//   的**两向相等断言**钉着（中转零处 ＋ 上游选择恰好登记那几处），不是一条散文。

/// 请求头部字节上限（响应头同此）：超了拒收＋回错。
const HEAD_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 64 * 1024,
    over: cap_core::Over::Reject,
};
/// **请求体**字节上限。
///
/// 它管的是**一条下游请求的请求体**，超了**拒收+回错**：回 `413 Payload Too Large`，
/// 且**一个字节都不读、一个字节都不分配**（见 `http1::read_exact_body` 的头注）。
///
/// ⚠ `HEAD_CAP` **管不到这个量** —— 它只管头**字节数**。这一格没有上限的话，
/// 一条 `Content-Length: 1000000000000` 就能把**整个中转进程** abort 掉
/// （`std::alloc::handle_alloc_error` ⇒ SIGABRT，不走 unwind），而这里是「一个进程服务 N 个会话」
/// ⇒ 打掉的是当时**所有会话**的在途流。
///
/// 值怎么定的：claude 搬的是 `POST /v1/messages` 的载荷 —— 一次会话的全部上下文 + 附件。
/// 64 MiB 比本仓见过的任何一次请求都宽两个量级以上，同时把「一个数就能耗尽内存」这条路堵死。
const BODY_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 64 * 1024 * 1024,
    over: cap_core::Over::Reject,
};
/// **tee 侧解码缓冲**的字节上限（`SseSplitter` 的半行 · `ChunkedView` 攒着的那截）。
///
/// 它与 `BODY_CAP` **不同族**：那一条防的是「拿外部给的**一个数**去分配」（攻击方一个字节
/// 不用发），这一条防的是「按**真实收到的字节**无界增长」（上游发一条永不换行的 `data:` 行 /
/// 永不结束的块长度行）。超了**丢弃+带身份报告**：丢掉那一截并计数，
/// 由 tee 在 tap 上占一个号不发报出去（接收侧看得见缺口）—— **tee 少一段，下游的字节一个不少**。
const TEE_DECODE_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 8 * 1024 * 1024,
    over: cap_core::Over::DropAndReport,
};
/// 每次从上游读多少 —— **上限**，不是「要凑满这么多」。
/// `std::io::Read::read` 本来就是「有多少给多少」，不循环凑满。
const READ_CHUNK: usize = 64 * 1024;
/// **4xx 小回包的体**交上游选择的字节上限（[`Heard::body`]）：「不解析回包体」那一条只放宽到这里 —— 4xx、`Content-Length` 定长
/// 且不超过它、不分块、不压缩的那一截，问上游选择之前原样读下来交过去（中转不读它），往下游照原样写。
/// 超了 ⇒ 一个字节不先读，体照常转发、交上去的是空的。4 KiB 盖得住上游回错那一小段 JSON。
const ERROR_BODY_CAP: cap_core::Cap = cap_core::Cap {
    bytes: 4 * 1024,
    over: cap_core::Over::Reject,
};
/// 中转自己回的传输失败（502 / 504）体末尾那一行的打头：后面跟原因头那个词。下游的报错正文里带着它，
/// 读记录的那一侧照它分清「中转到不了上游」与「上游自己回的 502 / 504」。上游原样回的从来不带它。
pub const FAILED_MARK: &str = "cc-monitor-relay:";

// ══ 中转**自己造**的状态码 —— 每个码只有这一处═══════════
//
// 照 HTTP 代理通行做法分两边：**我们拒的一律 4xx**（门 403/421 · 读不懂 400/411/413 ·
// 路由不成立 404，后者住上游选择那一侧）；**5xx 只说上游那侧**（断开 / 断了 / 回的不是 HTTP ⇒ 502 · 超时 ⇒ 504）；
// 在飞上界 503 是我们这侧吃不下（代理的通行码）。上游自己的码原样透传 ⇒ 同一个码可能是我们说的、也可能是上游说的，
// 分开它们的是**原因头** [`REASON_HEADER`]：中转自己回的每一条响应都带它，透传的从来不带。
// 钉这两条的判据：`server_tests::every_status_we_make_has_one_home_and_the_three_groups_are_disjoint`
// （盘上扫出来的状态码字面量 ⇔ 登记表，两向相等；我们拒的全是 4xx、上游那侧全是 5xx）。

/// 中转自己回的响应带的原因头：值是一个 ASCII 短词（`bad-key` · `no-account-row` · `upstream-connect` …）。
pub const REASON_HEADER: &str = "X-Cc-Monitor-Reason";

/// 下游请求**读不懂**（头坏了 / `Content-Length` 读不懂）。
const BAD_REQUEST: &str = "400 Bad Request";
/// 下游用了 chunked 请求体（本中转只收定长请求体）。
const LENGTH_REQUIRED: &str = "411 Length Required";
/// 下游请求体超 `BODY_CAP`。
const PAYLOAD_TOO_LARGE: &str = "413 Payload Too Large";
/// 下游要协议升级（`Upgrade` 头，WebSocket 那一形）：本中转只搬普通 HTTP，不转上游、当场明说。
/// 转出去的话上游回什么码都有（400 之类会让客户端这一轮直接报错）；426 是「改用普通请求」的通行码。
const UPGRADE_REQUIRED: &str = "426 Upgrade Required";
/// 路径**根本不是路由的形状**。与上游选择那个 404（表里没这一行）同属「路由不成立」一组，原因头不同。
const NOT_A_ROUTE: &str = "404 Not Found";
/// 在飞连接顶满（`listen.rs::INFLIGHT_CONNECTIONS`）· 在途请求体合计记不下（[`BodyBudget`]，原因头 `body-budget`）·
/// 起不了连接线程。**「我们这侧现在吃不下」**。
///
/// 是一个状态码，不是读上限（读上限是 `cap_core::Cap`）：名字不带 `CAP`/`MAX`/`LIMIT`/`BYTES`。
pub const BUSY: &str = "503 Service Unavailable";
/// 🔴 **中转自己的传输失败、而且不是超时**：上游断开 · 发到一半断了 · 没回应就断 · 回的不是 HTTP · 只给 1xx。
/// 上游选择的拒绝回的是 4xx，502 只留给这个本义。
const UPSTREAM_UNREACHABLE: &str = "502 Bad Gateway";
/// 🔴 **中转自己的传输失败、卡在超时上**（连接超时 · 等响应超时）。
const UPSTREAM_TOO_SLOW: &str = "504 Gateway Timeout";

/// **下游期限的值住 `listen.rs`**，本层只装它。
///
/// 把「**期限值**」也算进那句「凭据、配置、路由表、期限值
/// 全部由后端**交给它**」⇒ 分工是「**值归后端 · 执行归通信层**」。
/// 不在本层的只有**值**：装它的那一手（[`apply_downstream_deadline`]）**还在这一层**，
/// 只是改成收一个入参。⚠ 别把它读成「期限没人管了」—— 它换了个人交下来，
/// 而「两个调用点必须用同一个数」这件事今天由 [`Relay`] 那一格字段保证。
///

/// 把**后端交下来的**下游期限装到一条 socket 的**两个方向**上（`C4`：值归后端 · 执行归本层）。
///
/// 抽成函数是因为它有**两个调用点**，而它们必须用同一个数。
/// ⚠ 两个调用点**买的东西不一样，别当成一件事**：
///
/// ㈠ `serve_one()` 开头 —— **有牙的那个**。D3 §2.3 逐字点名的住址（「`serve_one()` 只做
///    `set_nodelay`，一个 `set_read_timeout` / `set_write_timeout` 都没有」），
///    也是转发路径真正阻塞的地方。删掉它，`both_peers_really_carry_…` 当场红（`MU1`）。
///    而且 `serve_one()` 有一个**不经过 `serve()`** 的调用者（判据直接调它）
///    ⇒ 这句承诺必须由 `serve_one()` 自己兑现，不能挂在调用者身上。
///
/// ㈡ `serve()` 刚 `accept` 出来那一刻 —— **纵深，没有牙，我说不出它失效会怎样**。
///    ⚙ 照实写：我找过「拒绝路径（503）会阻塞」的形状，**没构造出来** ——
///    那一支只写 ~90 字节，而一条刚握完手的连接**必然**有这么多接收窗口
///    （内核对 `SO_RCVBUF` 有下限，且对端已经 ACK 过握手）；随后的排字节那一步
///    `respond_and_drain` 自己就是**非阻塞**的（它的头注写着为什么）。
///    ⇒ 它买的**不是**一个实测过的挂死，而是一条更好守的不变式：
///    **每一条 `accept` 出来的 socket 从第一刻起就带着期限，不管它接下来走哪个分支**
///    —— 明天有人往拒绝路径上加一次阻塞读写时，这条不变式已经在那儿了。
///    ⚙ **`MU6` 实测：把这一块整个删掉，410 条判据零红。** 这个格子没有牙，别报成有。
pub fn apply_downstream_deadline(
    s: &TcpStream,
    deadline: std::time::Duration,
) -> std::io::Result<()> {
    s.set_read_timeout(Some(deadline))?;
    s.set_write_timeout(Some(deadline))
}

/// 上游**中间响应**（1xx）最多容忍几条。
/// 超了回 [`UPSTREAM_UNREACHABLE`]（502）：那已经不是一个正常的上游。
const INTERIM_RESPONSES_ALLOWED: usize = 8;

/// 一发请求至多换几次去处重发（上游选择自己另有上限；这一个只防打转）。
pub const RETRY_HARD_CAP: usize = 8;

/// 中转的运行期状态。**一个进程一份**，跨连接共享。
///
/// # ⚠⚠ 这里没有进程级的上游与 key
///
/// 进程级的 `base` / `key` 两个字段会让每一发都「回落到默认上游 + 默认 key」，路由键不参与；
/// 多账号时那就是最坏的失效形态：**拿 A 账号的 key 去发 B 账号的请求，而两边看起来都成功了。**
/// 去处与凭据一律由上游选择按路由键给（[`Destinations`]），`Relay` 手里只有一个 `dyn Destinations`。
///
/// 这条性质**由一条文本棘轮守**，不是编译器买的
/// （`table_guard::the_relay_carries_no_process_wide_upstream_and_no_process_wide_key`，
/// 它扫的是 `struct Relay` 那个窗口里有没有 `base:` / `key:` 两个**字面**）。
/// 编译器只买到很窄的一条：**从一个 `Row` 里拿不到 `&Base` 这个值**（字段私有、没有 `base()` 访问器），
/// 挡住「顺手把两行拆开拼」，挡不住「有意重建一个 `Base`」。
/// 文本棘轮认不出：换个字段名（`endpoint:` / `fallback:`）· 把值藏进别的结构体再放进 `Relay` · 干脆用一个 `static`
/// （这几形是读源码得出的形状，不是实测读数）。
pub struct Relay {
    /// 上游选择整块藏在这后面（那张「之后」的图）。
    ///
    /// ★★ 中转对它**只会问一句** `resolve(mode, &RouteKey, …)`，拿到一个
    /// `Destination` 就照做（门上另问一句 `key_opens`，只回布尔）。它**问不出**「表里有几行」「那一行的 key 是什么」
    /// 「有没有默认上游」—— 那些词在这一层根本不存在。
    dest: Arc<dyn Destinations>,
    /// 这扇门的钥匙（`door.rs`）。**由监听面交下来**（`listen::prepare` 绑上口之后读回或铸）。
    /// ⚠ 字段名刻意不叫那个会被 `table_guard` 当成「进程级凭据」的字面：它不是上游的凭据，是**下游进门**的钥匙。
    door: door::Keys,
    tee: TeeSink,
    /// 给流打标签的请求头名单（构造时向上游选择要一次，[`Destinations::stream_label_headers`]）。
    stream_headers: Vec<&'static str>,
    /// 中转要原样带回的请求头名单（[`Destinations::relay_headers`]）。
    relay_headers: Vec<&'static str>,
    /// 下游鉴权头名单（[`Destinations::credential_headers`]）：取出来只交上游选择认号。
    credential_headers: Vec<&'static str>,
    /// 下游那条 socket 的读写期限。**由后端交下来**（`C4`：值归后端 · 执行归本层）。
    ///
    /// ⚠ 它是**一个字段**而不是两处各写一次 —— [`apply_downstream_deadline`] 有两个
    /// 调用点，而它们**必须用同一个数**，由这一格保证。
    downstream_deadline: std::time::Duration,
    /// 上游那条 socket 的读写期限。同上，由后端交下来。
    upstream_deadline: std::time::Duration,
    /// 开上游那条 TCP 的那一口（这一发的来处 · 主机 · 端口 · 期限 ⇒ 一条 TCP）。**由后端交下来**：后端交的是它的出网口
    /// （按那条会话的出网描述，没有 ⇒ 这台的；直连或经代理，代理永远在最外层）；中转自己不开 TCP，也不知道这一跳经没经代理。
    open: Arc<OpenFor>,
    /// 上游那一跳留着的 keep-alive 连接（按 来处 · 去处标签 · 协议 · 主机 · 端口 分格，[`upstream::Lane`]）。
    pool: upstream::Pool,
    /// 在途请求体合计的账（[`BodyBudget`]）：上限由后端交下来。
    bodies: BodyBudget,
    /// 去上游那一跳的读数（[`crate::hop`]）：各条上游连接共用这一份。
    hop: Arc<HopMeter>,
}

/// 同时在途的下游请求体字节合计的账：上限由后端交下来（`C4`：值归后端 · 执行归本层），此刻记着多少。
///
/// 读体之前按 `Content-Length` 记上（[`Self::hold`]），记不下 ⇒ 这一发回 [`BUSY`]（原因头 `body-budget`）、一个体字节都不读；
/// 记上的那一笔是个守卫（[`BodyHeld`]），活到这一发收场（`serve_one` 返回：成败、换没换号都一样）就退账。
/// 买的是「在途的体合计有上界」：条数上界（后端的接受循环）乘单发上界（[`BODY_CAP`]）远大于一台机器的内存，
/// 上游答得慢时在途就攒起来，每条带着一整份体。
///
/// 顶满那一阵日志只说一次（顶满时来得最密，一条一行会把日志灌满），退到上限四分之三以下再说一次（同接受循环条数满了那一形）。
struct BodyBudget {
    ceiling: usize,
    held: std::sync::atomic::AtomicUsize,
    /// 此刻在不在顶满那一阵里（只管说话，不管记账）。
    full: std::sync::atomic::AtomicBool,
}

impl BodyBudget {
    fn within(ceiling: usize) -> Self {
        Self {
            ceiling,
            held: std::sync::atomic::AtomicUsize::new(0),
            full: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// 记不下那一刻：这一阵头一回 ⇒ 说一句。
    fn say_full(&self) {
        if !self.full.swap(true, std::sync::atomic::Ordering::SeqCst) {
            eprintln!(
                "[relay] refusing: in-flight request bodies at the budget (answering 503 until some end)"
            );
        }
    }

    /// 记上 `n` 字节；合计会超上限 ⇒ `None`（什么都没记）。
    fn hold(&self, n: usize) -> Option<BodyHeld<'_>> {
        use std::sync::atomic::Ordering::SeqCst;
        let mut now = self.held.load(SeqCst);
        loop {
            let next = now.checked_add(n).filter(|&t| t <= self.ceiling)?;
            match self.held.compare_exchange_weak(now, next, SeqCst, SeqCst) {
                Ok(_) => return Some(BodyHeld { budget: self, n }),
                Err(seen) => now = seen,
            }
        }
    }
}

/// 账上记着的一笔：放掉就退账。
struct BodyHeld<'a> {
    budget: &'a BodyBudget,
    n: usize,
}

impl Drop for BodyHeld<'_> {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::SeqCst;
        let b = self.budget;
        let now = b.held.fetch_sub(self.n, SeqCst) - self.n;
        if now < b.ceiling / 4 * 3 && b.full.swap(false, SeqCst) {
            eprintln!("[relay] in-flight request bodies back under the budget");
        }
    }
}

impl Relay {
    /// **生产段唯一的构造入口**（`run_with` 走它）。
    ///
    /// 只有这一个入口：「带不带 key」不是**中转**的属性，而是**表里某一行**的属性。
    /// 入参是一个 `dyn Destinations` —— 中转不认识「表」这个东西。
    pub fn new(
        dest: Arc<dyn Destinations>,
        door: door::Keys,
        tee: TeeSink,
        open: Arc<OpenFor>,
        downstream_deadline: std::time::Duration,
        upstream_deadline: std::time::Duration,
        in_flight_bodies: cap_core::Cap,
    ) -> Self {
        Self {
            stream_headers: dest.stream_label_headers(),
            relay_headers: dest.relay_headers(),
            credential_headers: dest.credential_headers(),
            pool: upstream::Pool::reusing_within(dest.upstream_idle_reuse()),
            dest,
            door,
            tee,
            downstream_deadline,
            upstream_deadline,
            open,
            bodies: BodyBudget::within(in_flight_bodies.as_len()),
            hop: Arc::default(),
        }
    }

    /// 去上游那一跳的那一份记账（宿主留着它，出成品时读 [`HopMeter::facts`]）。
    pub fn hop(&self) -> Arc<HopMeter> {
        Arc::clone(&self.hop)
    }
}

pub fn respond_status(down: &mut TcpStream, status: &str, reason: &str) -> std::io::Result<()> {
    respond_body(down, status, reason, format!("{status}\n"))
}

/// 中转传输失败那一格：状态行（502 / 504，[`UpstreamFailure::status`]）＋ 原因头 ＋ **一句说得清是谁、卡在哪的话**。
/// 四种传输失败都经这里 ⇒ 那一跳读数里「上次卡在哪一步」只在这里记。
fn respond_upstream_failed(
    down: &mut TcpStream,
    why: &UpstreamFailure,
    hop: &HopMeter,
) -> std::io::Result<()> {
    hop.failed(why.who.endpoint(), why.at);
    // ⚠ 只印上游的主机与端口 ＋ 一句固定文案，**永不印请求头**（`K9` 裁定四第 1 条）。
    let upstream_failure = why.for_log();
    eprintln!("[relay] upstream failed: {upstream_failure}");
    let said = why.sentence();
    let status = why.status();
    let reason = why.at.reason();
    respond_body(
        down,
        status,
        reason,
        format!("{status}\n{said}\n{FAILED_MARK} {reason}\n"),
    )
}

fn respond_body(
    down: &mut TcpStream,
    status: &str,
    reason: &str,
    body: String,
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{REASON_HEADER}: {reason}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    down.write_all(head.as_bytes())?;
    down.write_all(body.as_bytes())?;
    down.flush()
}

/// 回一句状态行**并把已经到达、还没被读走的请求字节排掉**，然后就可以关了。
///
/// # ⚠ 排掉那一步不是装饰，它决定下游看不看得见这句话
///
/// TCP 上，`close` 的时候**接收队列里还压着没读的数据**，内核发的是 **RST 不是 FIN**
/// ⇒ 下游那边 `read` 拿到的是 `ConnectionReset`，而**不是**我们刚写的那句 503/413
/// —— 「拒绝」就又变回**静默**的了，而那正是 `阻-3(D3)` 点名的病。
/// 〔第一版就是这么红的，逐字 `Os { code: 104, kind: ConnectionReset }`；
///  同一条 TCP 事实在 `spawn_fake_upstream` 的头注里也记着（那边是「不读请求体 ⇒ RST 不是 FIN」）。〕
///
/// # 为什么是**非阻塞**的排
///
/// 这一支面对的可能正是一条**半开**连接（`阻-3` 那一形）：它承诺过的字节可能永远不来。
/// 阻塞地排就等于给中转开一个新的挂死点。⇒ 只排「**已经到了的**」，`WouldBlock` 就收工。
/// 上限 `HEAD_CAP`：排也要有个头，不许被一条无限流住。
///
/// # 排之前先关写半边
///
/// 下游的字节要是**在我们排完之后**才到（负载下请求晚到），`close` 照样发 RST。
/// ⇒ 回包写完先关写半边：FIN 紧跟在回包后面出去，之后不管 RST 什么时候发，它都排在回包与 FIN 后面，
/// 下游先读完整条回应、再读到收尾，与请求字节到得早晚无关（Linux 上收到 RST 时已收着的回应与 FIN 照样读得到）。
/// 排那一步仍有用：已到的排掉了，`close` 就是干净的 FIN 收尾、不发 RST。
pub fn respond_and_drain(down: &mut TcpStream, status: &str, reason: &str) -> std::io::Result<()> {
    let r = respond_status(down, status, reason);
    drain_arrived(down);
    r
}

/// 在途满了（或起不了连接线程）：回 [`BUSY`] 并把这条连接上已到的字节排掉再关。上界与计数在后端的接受循环里。
pub fn refuse_busy(down: &mut TcpStream) -> std::io::Result<()> {
    respond_and_drain(down, BUSY, "busy")
}

/// 同 [`respond_and_drain`]，只是体里多一句为什么〔RK1：门拒绝那几格要说清是哪一问拒的，
/// 否则 403「钥匙不对」与 403「带了 Origin」在下游那一侧读起来一样〕。
fn respond_body_and_drain(
    down: &mut TcpStream,
    status: &str,
    reason: &str,
    body: String,
) -> std::io::Result<()> {
    let r = respond_body(down, status, reason, body);
    drain_arrived(down);
    r
}

/// 上游选择给的现成回包 ⇒ 整段字节：状态行 ＋ 它给的头（`Content-Length` / `Connection` 由这里写，它给了也不照抄；带换行的头丢掉）＋ 原因头 ＋ 体。
fn render_reply(status: &str, reason: &str, headers: &[(String, String)], body: &[u8]) -> Vec<u8> {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for (k, v) in headers.iter().filter(|(k, v)| {
        !k.eq_ignore_ascii_case("content-length")
            && !k.eq_ignore_ascii_case("connection")
            && !k.contains(['\r', '\n'])
            && !v.contains(['\r', '\n'])
    }) {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\n{REASON_HEADER}: {reason}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

/// 回一份现成回包、把已经到的请求字节排掉（同 [`respond_body_and_drain`]）。
fn reply_and_drain(down: &mut TcpStream, bytes: &[u8]) -> std::io::Result<()> {
    let r = down.write_all(bytes).and_then(|()| down.flush());
    drain_arrived(down);
    r
}

/// 上几条共用的收尾：先关写半边，再排掉已经到了的（理由整段在 [`respond_and_drain`] 头注）。
fn drain_arrived(down: &mut TcpStream) {
    down.shutdown(std::net::Shutdown::Write)
        .discard(Why::DeadLink); // 答完的那条连接关写半边，下游已经走了就算了
    down.set_nonblocking(true).discard(Why::DeadLink); // 已经答完的那条连接上排掉已到的字节，排不掉就算了
    let mut sink = [0u8; 4096];
    let mut left = HEAD_CAP.as_len();
    while left > 0 {
        match down.read(&mut sink) {
            Ok(0) => break,
            Ok(n) => left = left.saturating_sub(n),
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            // `WouldBlock` 也走这里：已经到的都排完了。
            Err(_) => break,
        }
    }
    down.set_nonblocking(false).discard(Why::DeadLink); // 已经答完的那条连接上排掉已到的字节，排不掉就算了
}

/// 上游选择答完那一刻，中转手里的**四种**结局（下游看到的字节各不相同）。
///
/// | 结局 | 下游看到 | 上游收到过字节吗 |
/// |---|---|---|
/// | `Sent` | 上游那条响应，逐块透传 | 是 |
/// | `Refused` | 上游选择给的 4xx ＋ 原因头 ＋ 一句为什么（住 `accounts` 那一侧） | **否** |
/// | `Replied` | 上游选择给的现成回包 ＋ 原因头 | **否** |
/// | `UpstreamFailed` | 502 / 504 ＋ 原因头 ＋ 一句 `why`（[`UpstreamFailure`]） | 断开 ⇒ 否；发到一半断了 ⇒ 发过一截 |
///
/// 「发到一半断了」也回码：下游那时一个字节都还没收到，回一个码不会与已发的字节打架
/// ⇒ 并进传输失败、回 502 说清卡在发请求（出声，不静默）。
enum Answered {
    /// 已连上、请求已写完。带着**这是谁**（后面等响应那一段失败时 `why` 要说得出来）与它在连接池里归哪一格（读完应答还回去）。
    Sent(Conn, Who, upstream::Lane),
    Refused {
        status: &'static str,
        reason: &'static str,
        why: &'static str,
    },
    /// 上游选择给的现成回包（已拼成整段字节）。
    Replied(Vec<u8>),
    UpstreamFailed(UpstreamFailure),
}

/// 中转传输失败时那句 `why` 的两半：**上游是谁 · 卡在哪一跳**。
///
/// # 它刻意只带这几样
///
/// - 上游：**主机 ＋ 端口**。`Base` 里那段路径前缀**不带** —— 那是凭据文件里的内容，
///   与 `table::Note::what` 刻意不印前缀是同一条理由。
/// - 哪一跳：一个固定文案（[`FailedAt`]）。
/// - 底层那条 `io::Error` **只进 stderr**，不进回给下游的字节（那是实现细节，：
///   对外的话不出现内部词）。
pub struct UpstreamFailure {
    who: Who,
    at: FailedAt,
    cause: Option<std::io::Error>,
}

/// 上游是谁：主机 ＋ 端口（**不带**路径前缀，理由见 [`UpstreamFailure`]）。
///
/// ⚠ 它是从上游选择借给我们的那个 `&Base` 上**现抄**的一份：那个借用活不出 `act`
/// （`Destinations::resolve` 的契约），而「等响应」那一段在 `act` 之外。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    host: String,
    port: u16,
}

impl Who {
    fn of(base: &Base) -> Self {
        Self {
            host: base.host.clone(),
            port: base.port,
        }
    }

    /// `主机:口`（那一跳读数里的上游）。
    fn endpoint(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// 传输失败卡在哪一跳。**每一支一句固定文案**，先说结果、再说卡在哪。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailedAt {
    /// 连接都没建立起来（拒绝连接 · 名字解析不了 · TLS 握手失败 · 连接超时）。
    Connect,
    /// 连上了，请求没发完连接就断了。
    Send,
    /// 请求发过去了，对方没回响应就把连接关了。
    ClosedBeforeAnswer,
    /// 请求发过去了，等响应时出错或超时。
    NoAnswer,
    /// 对方回的不是认得出的 HTTP 响应。
    NotHttp,
    /// 对方只回中间响应（1xx），一直不给最终响应。
    OnlyInterim,
}

impl FailedAt {
    /// 这一跳的那句话。**两句**：结果 · 卡在哪。
    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            FailedAt::Connect => (
                copy_core::copy_static!("beServer.words.cantConnect"),
                copy_core::copy_static!("beServer.words.hopConnect"),
            ),
            FailedAt::Send => (
                copy_core::copy_static!("beServer.words.sendFailed"),
                copy_core::copy_static!("beServer.words.hopSend"),
            ),
            FailedAt::ClosedBeforeAnswer => (
                copy_core::copy_static!("reason.link.lost"),
                copy_core::copy_static!("beServer.words.hopWait"),
            ),
            FailedAt::NoAnswer => (
                copy_core::copy_static!("reason.link.noAnswer"),
                copy_core::copy_static!("beServer.words.hopWait"),
            ),
            FailedAt::NotHttp => (
                copy_core::copy_static!("beServer.words.notHttp"),
                copy_core::copy_static!("beServer.words.hopRead"),
            ),
            FailedAt::OnlyInterim => (
                copy_core::copy_static!("beServer.words.onlyInterim"),
                copy_core::copy_static!("beServer.words.hopRead"),
            ),
        }
    }
}

impl FailedAt {
    /// 原因头的值（[`REASON_HEADER`]）：每一跳一个 ASCII 短词。
    pub fn reason(self) -> &'static str {
        match self {
            FailedAt::Connect => "upstream-connect",
            FailedAt::Send => "upstream-send",
            FailedAt::ClosedBeforeAnswer => "upstream-closed",
            FailedAt::NoAnswer => "upstream-no-answer",
            FailedAt::NotHttp => "upstream-not-http",
            FailedAt::OnlyInterim => "upstream-only-interim",
        }
    }
}

impl UpstreamFailure {
    fn new(who: &Who, at: FailedAt, cause: Option<std::io::Error>) -> Self {
        Self {
            who: who.clone(),
            at,
            cause,
        }
    }

    /// 回哪个码：卡在超时上（底层错误是 `TimedOut` / `WouldBlock`——后者是 socket 读写期限到了的样子）⇒ 504，
    /// 其余上游那侧的失败 ⇒ 502。
    pub fn status(&self) -> &'static str {
        let timed_out = self.cause.as_ref().is_some_and(|e| {
            matches!(
                e.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            )
        });
        if timed_out {
            UPSTREAM_TOO_SLOW
        } else {
            UPSTREAM_UNREACHABLE
        }
    }

    /// 回给下游的那句话。底层错误**不在这里**（见 [`UpstreamFailure`] 头注）。
    pub fn sentence(&self) -> String {
        let (result, hop) = self.at.words();
        copy_core::copy_text(
            "beServer.sentence.say",
            &[
                ("host", &self.who.host),
                ("port", &self.who.port.to_string()),
                ("result", result),
                ("hop", hop),
            ],
        )
    }

    /// 进 stderr 的那一行：回给下游的那句话 ＋ 底层错误（有的话）。
    fn for_log(&self) -> String {
        let said = self.sentence();
        match &self.cause {
            Some(e) => format!("{said}（{e}）"),
            None => said,
        }
    }
}

/// 这一发怎么够到上游：期限 · 开 TCP 的那一口（已带上这一发的来处）· 连接池 · 来处本身（池分格要用）· 那一跳的记账。
struct UpLeg<'a> {
    deadline: std::time::Duration,
    open: &'a Open<'a>,
    pool: &'a upstream::Pool,
    origin: Option<&'a str>,
    hop: &'a Arc<HopMeter>,
}

/// 把一个**成立**的目的地兑现成一条「已连上、请求已写完」的上游连接。
///
/// ★★ **`upstream::connect(` 全后端生产段恰好一处，就是这里**
/// （`table_guard::the_only_place_that_opens_an_upstream_connection_is_the_exchange`
/// 那条相等断言钉着）⇒ 没有第二条路能绕过 `resolve` 把请求发出去。
///
/// 「连上游」归中转的 `exchange`，而中转手里只有 `Destination`
/// 里那个 `&Base`。**换到手里的东西**写在 `table::Row::base` 的头注里。
///
/// ⚠ `auth` 那一格**只能从调用方那一个 `Destination` 里解构出来**，
/// 不许由调用方自己凑 —— 凑得出来就等于「A 的端点配 B 的 key」又写得出来了。
///
/// 先从连接池取这一格（来处 · 去处标签 · 上游）留着的一条：取的时候探活，都在写请求头之前；取不到才新连。
/// 请求头一旦开始写，之后的失败照旧回码，这里不换连接重发（`POST /v1/messages` 不幂等）。
fn send_upstream(
    base: &Base,
    tag: &str,
    auth: Option<&AuthSwap<'_>>,
    head: &RequestHead,
    rest: &str,
    body: &[u8],
    reach: &UpLeg<'_>,
) -> Answered {
    let lane = upstream::Lane::new(reach.origin, tag, base);
    let pooled = reach.pool.take(&lane, reach.deadline);
    let mut up = match pooled.map_or_else(
        || upstream::connect(base, reach.deadline, reach.open, reach.hop),
        Ok,
    ) {
        Ok(c) => c,
        Err(e) => {
            let who = Who::of(base);
            return Answered::UpstreamFailed(UpstreamFailure::new(
                &who,
                FailedAt::Connect,
                Some(e),
            ));
        }
    };
    let wrote = (|| -> std::io::Result<()> {
        up.write_all(&render_upstream_request(head, rest, base, auth, body.len()))?;
        if !body.is_empty() {
            up.write_all(body)?;
        }
        up.flush()
    })();
    match wrote {
        Ok(()) => Answered::Sent(up, Who::of(base), lane),
        Err(e) => Answered::UpstreamFailed(UpstreamFailure::new(
            &Who::of(base),
            FailedAt::Send,
            Some(e),
        )),
    }
}

/// 处理一条下游连接：解析 → 问上游选择 → 连上游 → 逐块透传 + tee。后端的接受循环每接下一条就交给它一次。
pub fn serve_one(down: TcpStream, relay: &Relay) -> std::io::Result<()> {
    down.set_nodelay(true)?;
    // ★★ `阻-3(D3)` 后半段的正主：没有这一句，一条半开连接（只发半个请求头就不动了）
    //    会把这条线程**永久**钉在下面 `read_head` 的读上。
    //    `try_clone` 是 `dup` ⇒ 下面 `down_w` 与 `down_r` 共用同一条 socket、同一份期限。
    apply_downstream_deadline(&down, relay.downstream_deadline)?;
    //    `dup` 不成（fd 用尽）⇒ 先在这条本身上回 503 再交回错误，不让下游拿到一个没有任何 HTTP 回应的 FIN。
    let mut down_w = match down.try_clone() {
        Ok(w) => w,
        Err(e) => {
            let mut down = down;
            refuse_busy(&mut down).discard(Why::DeadLink); // dup 不成（fd 用尽）时回一句「忙」给这条连接，随后照样交回那个错
            return Err(e);
        }
    };
    let mut down_r = BufReader::new(down);

    let Some(raw_head) = http1::read_head(&mut down_r, HEAD_CAP.as_len())? else {
        return respond_and_drain(&mut down_w, BAD_REQUEST, "bad-request-head");
    };
    let Some(mut head) = http1::parse_request(&raw_head) else {
        return respond_and_drain(&mut down_w, BAD_REQUEST, "bad-request-head");
    };
    // 🔴 〔`INVARIANTS §48.1a`〕**进门三问排在一切之前**（读请求体之前、问上游选择之前）：
    //   Origin ⇒ 403 · Host 非回环 ⇒ 421 · 钥匙不对 ⇒ 403。过了才剥掉 `/<钥匙>`，余下的交给 `route::parse`
    //   ⇒ 「钥匙对、表里没这一行」仍是 404，与 403 可分。钥匙不进上游（转上去的是剥之后的路径）、不进 tee、不进日志。
    //   `/s/` 路径里没有钥匙段时门问真 key 比对口：这条路由那个号自己的 key 对不对（上游选择答，只回布尔；是不是 `/s/` 门自己判）。
    let bearer = |presented: &str, target: &str| {
        route::parse(target).is_some_and(|r| relay.dest.key_opens(&r.key, presented))
    };
    let (target, scope) = match door::admit(&head, &relay.door, &bearer) {
        door::Verdict::Pass(rest, scope) => (rest, scope),
        // 钥匙在 `Authorization` 里（那个号自己的 key）：过了门就摘掉，上游选择照那一行重写上游那一跳的鉴权头。
        door::Verdict::PassBearerKey(target) => {
            head.headers
                .retain(|(k, _)| !k.eq_ignore_ascii_case("authorization"));
            (target, door::Scope::All)
        }
        refused @ (door::Verdict::Browser
        | door::Verdict::NotLoopbackHost
        | door::Verdict::BadKey) => {
            let (status, reason, why) = refused
                .refusal()
                .expect("every non-Pass verdict carries a refusal");
            // ⚠ 只印是哪一问拒的，**永不印请求头 / 路径**（`K9` 裁定四第 1 条；路径里可能正是一把错钥匙）。
            eprintln!("[relay] refused at the door: {status}");
            return respond_body_and_drain(
                &mut down_w,
                status,
                reason,
                format!("{status}\n{why}\n"),
            );
        }
    };
    if head.header("upgrade").is_some_and(|v| !v.trim().is_empty()) {
        return respond_and_drain(&mut down_w, UPGRADE_REQUIRED, "no-upgrade");
    }
    if head.is_chunked_body() {
        return respond_and_drain(&mut down_w, LENGTH_REQUIRED, "length-required");
    }
    let Some(r) = route::parse(&target) else {
        return respond_and_drain(&mut down_w, NOT_A_ROUTE, "not-a-route");
    };
    // 直通那一把管不到 `/s/`（代入凭据那一形）：路由认出来就问，排在读请求体与问上游选择之前。
    if let Some((status, reason, why)) = door::scope_refusal(scope, r.mode) {
        eprintln!("[relay] refused by key scope: {status}");
        return respond_body_and_drain(&mut down_w, status, reason, format!("{status}\n{why}\n"));
    }
    // ★ 请求体这一格守三个洞，都在这几行上。
    //   ① 长度**无上界** ⇒ `Content-Length: 1e12` 把整个进程 abort 掉（SIGABRT，不走 unwind）；
    //   ② 长度**读不懂**（`7abc`）与「没有这个头」挤在同一个 `None` 里 ⇒ 请求体被静默丢掉、
    //      上游收到空体、下游拿到一条正常的 200。中转搬的正是 `POST /v1/messages` 的载荷。
    //   ③ 在途的体**合计**无上界 ⇒ 上游答得慢时在途攒起来，每条带着一整份体（[`BodyBudget`]）。
    //      读体之前按声明的长度记账，记不下 ⇒ 503、一个体字节都不读；那一笔活到本函数返回才退
    //      （成败、换没换号都一样；换号重发用的是同一份 `body`）。
    // ⚠ 顺序：读体排在**问上游选择之前**（`D2 阻-4`）—— 读下游是一次可能很慢的 IO，
    //   `resolve` 里只做查表与备料，不该陪着下游一起慢。
    let _held: Option<BodyHeld<'_>>;
    let body = match head.content_length() {
        // 超 `BODY_CAP`：一个字节都没读过（连接上还压着那 n 字节）⇒ 说清楚再关。
        http1::BodyLen::Exact(n) if n > BODY_CAP.as_len() => {
            return respond_and_drain(&mut down_w, PAYLOAD_TOO_LARGE, "payload-too-large")
        }
        http1::BodyLen::Exact(n) => {
            let Some(held) = relay.bodies.hold(n) else {
                relay.bodies.say_full();
                return respond_and_drain(&mut down_w, BUSY, "body-budget");
            };
            _held = Some(held);
            match http1::read_exact_body(&mut down_r, n, BODY_CAP.as_len())? {
                Some(b) => b,
                None => {
                    return respond_and_drain(&mut down_w, PAYLOAD_TOO_LARGE, "payload-too-large")
                }
            }
        }
        http1::BodyLen::Absent => Vec::new(),
        // **有这个头但读不懂** ⇒ 400，**不许**当成「没有请求体」往上游发一条空体。
        http1::BodyLen::Unparsable => {
            return respond_and_drain(&mut down_w, BAD_REQUEST, "bad-content-length")
        }
    };

    // ★★★ **层间那一问就在这里**：中转问一句，上游选择答一句，
    //      **中转不做任何判断，照答案做**。
    //
    //  ⚠ 递过去的是 `r.key`（`RouteKey{seg1,seg2}`）—— 两个**不透明段**。
    //    「谁是 agent、谁是账号」这两个词在本文件里一次都不出现。
    //
    //  ⚠⚠ `D2 阻-4`：**`act` 里不许有 `pump`。** 递进 `act` 的 `Destination` 是借用（`&Base` · 明文头值），
    //    活不出 `act`：这里在 `act` 里把请求发出去、把「上游是谁」现抄一份（`Who`），转发在 `act` 之外。
    //    上游选择取表时就放了锁（拿走的是表的一份指针），`act` 里不按着锁；`pump` 搬进来，
    //    借来的明文串与表的那一份就跟着一条 SSE 长流（可以跑几分钟）一起活着。
    //    钉这一条的判据：`table_guard::the_upstream_selection_lock_does_not_outlive_the_streaming_pump`。
    let label = stream_label(&head, &relay.stream_headers);
    let owned = relay_heads(&head, &relay.relay_headers);
    let heads: Vec<(&'static str, &str)> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let creds = credential_heads(&head, &relay.credential_headers);
    // 进门范围随鉴权头一起交：上游选择照它判 `/t/` 这一发许不许换上本机号的凭据（直通钥匙进门的不许，除非它带的就是池子里一个号的令牌）。
    let credentials = match scope {
        door::Scope::All => Credentials::new(&creds),
        door::Scope::Passthrough => Credentials::new(&creds).through_pass_key(),
    };
    let ask = Ask {
        method: &head.method,
        path: r.rest.split_once('?').map_or(r.rest.as_str(), |(p, _)| p),
        label,
        origin: r.origin.as_ref(),
        body: &body,
        heads: &heads,
        credentials,
    };
    // 开上游那一口带上这一发的来处（不透明，宿主按它取那条会话的出网描述）；被拒后重发也是同一发、同一个来处。
    let token = r.origin.as_ref().map(|o| o.token.as_str());
    let open = |h: &str, p: u16, d: std::time::Duration| (relay.open)(token, h, p, d);
    let reach = UpLeg {
        deadline: relay.upstream_deadline,
        open: &open,
        pool: &relay.pool,
        origin: token,
        hop: &relay.hop,
    };
    // 答的那个去处贴的标签（不透明，回包头到了原样交回 `observe`）。
    let mut tag = String::new();
    let mut answered: Option<Answered> = None;
    relay.dest.resolve(r.mode, &r.key, &ask, &mut |d| {
        answered = Some(dispatch(d, &head, &r.rest, &body, &reach, &mut tag));
    });
    // 上游选择必须**恰好答一次**（契约写在 `Destinations::resolve` 头注里）。
    // 一次都不答 ＝ 下游会拿到一个没有任何 HTTP 响应的 FIN，那正是 `阻-3(D3)`
    // 点名的静默拒绝 ⇒ 宁可在这里当场炸，也不静默。
    let (mut up, who, mut lane) = match answered
        .expect("上游选择一次都没答 —— `Destinations::resolve` 的契约被破了")
    {
        Answered::Sent(up, who, lane) => (up, who, lane),
        Answered::Refused {
            status,
            reason,
            why,
        } => {
            return respond_body_and_drain(
                &mut down_w,
                status,
                reason,
                format!("{status}\n{why}\n"),
            )
        }
        Answered::Replied(bytes) => return reply_and_drain(&mut down_w, &bytes),
        Answered::UpstreamFailed(why) => {
            return respond_upstream_failed(&mut down_w, &why, &relay.hop)
        }
    };

    // ★★ **1xx 是中间响应，不是最终响应**。
    //
    // 读到第一个 `\r\n\r\n` 就收工的话（`parse_response` 只校验 `HTTP/1.`），
    // 上游先发一条 `HTTP/1.1 100 Continue\r\n\r\n` 就会被当成**最终响应头**写给下游，
    //   紧随其后的**真** `HTTP/1.1 200 OK` 连同全部响应头被 `pump` 当**响应体**透传，
    //   ⚠ 而同一趟的 **tee 完全正常** ⇒ 这一形靠看日志/tee 发现不了。
    //   下游发的 `Expect: 100-continue` 会被 `render_upstream_request`
    //   **原样转给上游**（它不在逐跳表里）⇒ 合规的上游正好回 100，正中这一形。
    //
    // 所以 1xx 一律**读掉丢弃**再读下一条，直到拿到非 1xx 的那条；
    // 超过 `INTERIM_RESPONSES_ALLOWED` 条就回 [`UPSTREAM_UNREACHABLE`]（那已经不是一个正常的上游）。
    // ⚠ `101 Switching Protocols` 也是 1xx：本中转**不支持**协议升级（带 `Upgrade` 的请求进门后当场回 426，
    //   转出去的请求里 `Upgrade` / `Connection` 也都在逐跳表里），真收到 101 就会
    //   继续往下读，而其后是隧道字节不是 HTTP 头 ⇒ `parse_response` 失败 ⇒ **502**。
    //   那是个**定义好的**结局，不是「当成最终响应发下去」。
    //
    // 🔴 这一段的四种失败**全是中转自己的传输失败**（上游不答 / 答的不是
    //   HTTP），四支一律回码（超时 504、其余 502）＋ 原因头 ＋ 一句说得清卡在哪的话。
    //   ⚠ 读出错那一支（上游读期限到了 / 连接被重置）也回「504（超时）或 502 ＋ why」，不是静默 FIN：
    // 「把传输失败翻成一个 HTTP 响应，原样回给 agent」。
    //     下游那一侧此刻**一个字节都还没收到**（响应头还没写），所以回一个状态码不会与已发的字节打架。
    let (mut status_line, mut headers, mut raw_resp) =
        match read_final_head(&mut up, &who, &relay.hop) {
            Ok(h) => h,
            Err(why) => return respond_upstream_failed(&mut down_w, &why, &relay.hop),
        };
    // 回包头读完、还没往下游写一个字节：交上游选择看一眼（只读），再问要不要换去处、用同一份请求体重发。
    //   要 ⇒ 发新的那一发、读它的头，手上这个回包整个丢掉（下游一个字节都没收到过，对 agent 透明）；
    //   新的那一发没发出去 ⇒ 不再换，把手上这个原样往下游送；发出去了、头读不出来 ⇒ 回中转自己的 502/504
    //   （手上那条回包带着前一个号的限流头，送下去等于替已换好的号报额度用满）。重发至多 [`RETRY_HARD_CAP`] 次。
    // 4xx 小回包的体（[`ERROR_BODY_CAP`]）先读下来原样交上游选择；往下游写时排在上游剩下的字节前面。
    let mut held = match hold_error_body(&mut up, &head.method, &status_line, &headers) {
        Ok(b) => b,
        Err(e) => {
            let why = UpstreamFailure::new(&who, FailedAt::NoAnswer, Some(e));
            return respond_upstream_failed(&mut down_w, &why, &relay.hop);
        }
    };
    let mut tried: Vec<String> = vec![tag.clone()];
    loop {
        let heard = Heard {
            tag: &tag,
            status: http1::status_code(&status_line).unwrap_or(0),
            headers: &headers,
            body: &held,
        };
        relay.dest.observe(r.mode, &r.key, &ask, &heard);
        if tried.len() > RETRY_HARD_CAP {
            break;
        }
        let names: Vec<&str> = tried.iter().map(String::as_str).collect();
        let mut next_tag = String::new();
        let mut again: Option<Answered> = None;
        relay
            .dest
            .retry(r.mode, &r.key, &ask, &heard, &names, &mut |d| {
                again = Some(dispatch(d, &head, &r.rest, &body, &reach, &mut next_tag));
            });
        // 换成一份现成回包 ⇒ 手上这个上游回包整个丢掉（下游一个字节都没收到过），回那一份。
        // 丢掉的那条连接上还压着没读的应答体 ⇒ 不还池，关掉。
        if let Some(Answered::Replied(bytes)) = again {
            drop(up);
            return reply_and_drain(&mut down_w, &bytes);
        }
        let Some(Answered::Sent(mut up2, who2, lane2)) = again else {
            break;
        };
        tried.push(next_tag.clone());
        let (s2, h2, raw2) = match read_final_head(&mut up2, &who2, &relay.hop) {
            Ok(h) => h,
            // 手上那条（体没读）不还池，随 `up` 一起丢。
            Err(why) => return respond_upstream_failed(&mut down_w, &why, &relay.hop),
        };
        let held2 = match hold_error_body(&mut up2, &head.method, &s2, &h2) {
            Ok(b) => b,
            Err(e) => {
                let why = UpstreamFailure::new(&who2, FailedAt::NoAnswer, Some(e));
                return respond_upstream_failed(&mut down_w, &why, &relay.hop);
            }
        };
        (up, tag, lane) = (up2, next_tag, lane2);
        (status_line, headers, raw_resp) = (s2, h2, raw2);
        held = held2;
    }
    down_w.write_all(&rewrite_response_head(&raw_resp))?;
    down_w.flush()?;

    let mut view = BodyView::for_answer(
        &head.method,
        http1::status_code(&status_line).unwrap_or(0),
        &headers,
    );
    // 这条连接读完应答之后还能不能接着用：HTTP/1.1 且上游没说要关（收没收在边上要等转发完才知道）。
    let keep = status_line.starts_with("HTTP/1.1 ") && !says_close(&headers);
    let mut splitter = SseSplitter::default();
    // ★ 路由键与流标签收成一个 `StreamId`—— 中转这一侧**没有业务名**；tee 只抄流标签（① 不问账号）。
    // 流标签取自请求自己带的头（会话 id 归 agent），不是路径段；名单上的头随 0 号那一件交一次（与交给上游选择的同一份）。
    let id = StreamId {
        stream: label,
        heads: &heads,
    };
    // `open` 发一个这一响应自己的游标（位置号 `n` 从 0 起），`event` / `note_dropped_bytes` / `close` 都拿它。
    let mut at = relay.tee.open();
    // 没有体的那几形（`HEAD` 的应答 · 204 · 304）头写完就收尾，不读上游（读的话要等到期限）。
    let bodiless = view.ended();
    // 先读下来交过上游选择的那一截排在前面，再接着读上游剩下的（定长已读满就没有剩下的）。
    let mut from_up = std::io::Read::chain(&held[..], &mut up);
    let outcome = pump(&mut from_up, &mut down_w, bodiless, &mut |raw| {
        let decoded = view.feed(raw, TEE_DECODE_CAP.as_len());
        for payload in splitter.feed(&decoded, TEE_DECODE_CAP.as_len()) {
            relay.tee.event(id, &mut at, &payload);
        }
        // 解码那一路超上限丢掉的字节要**报出去**，不许静默（见 `TEE_DECODE_CAP` 头注）。
        relay
            .tee
            .note_dropped_bytes(&mut at, view.take_dropped() + splitter.take_dropped());
        view.ended()
    });
    // 收尾交一件：转发以错误收尾（claude 按了 Esc / 上游 RST / 下游写不动）⇒ `broken`。
    relay.tee.close(id, at, outcome.is_err());
    // 转发没出错、应答正好收在边上、上游没说要关 ⇒ 这条连接还回池里给同一格的下一发；否则这里关掉。
    if outcome.is_ok() && keep && view.ended_cleanly() {
        relay.pool.put(lane, up);
    }
    outcome?;
    Ok(())
}

/// 4xx 小回包的体：状态 4xx、`Content-Length` 定长且不超过 [`ERROR_BODY_CAP`]、不分块、`Content-Encoding` 没有或是 `identity`
/// ⇒ 把这么多字节读满交回（不读它里面写了什么）；别的（连同没有体的那几形：`HEAD` 的应答）⇒ 空、一个字节不先读。
/// 读的时候上游断了 ⇒ `Err`。
fn hold_error_body<R: Read>(
    up: &mut R,
    method: &str,
    status_line: &str,
    headers: &[(String, String)],
) -> std::io::Result<Vec<u8>> {
    let status = http1::status_code(status_line).unwrap_or(0);
    let is_4xx =
        (400..500).contains(&status) && !BodyView::for_answer(method, status, headers).ended();
    let get = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    };
    let chunked = get("transfer-encoding").is_some();
    let encoded = get("content-encoding").is_some_and(|v| !v.eq_ignore_ascii_case("identity"));
    let len = get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n <= ERROR_BODY_CAP.as_len());
    match len {
        Some(n) if is_4xx && !chunked && !encoded => {
            let mut body = vec![0u8; n];
            up.read_exact(&mut body)?;
            Ok(body)
        }
        _ => Ok(Vec::new()),
    }
}

/// 应答头里有没有 `Connection: close`（值是逗号分隔的列表，任一项是 `close` 就算）。
fn says_close(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(k, v)| {
        k.eq_ignore_ascii_case("connection")
            && v.split(',').any(|t| t.trim().eq_ignore_ascii_case("close"))
    })
}

/// 上游选择的一个答案 → 照做（发上游 / 记下要回的拒绝）。`tag_out` 收下这个去处的标签。
fn dispatch(
    d: Destination<'_>,
    head: &RequestHead,
    rest: &str,
    body: &[u8],
    reach: &UpLeg<'_>,
    tag_out: &mut String,
) -> Answered {
    match d {
        // 路由不成立 ⇒ 回这个码 ＋ 原因头 ＋ 那句为什么，**一个字节都不发上游**。
        Destination::Refuse {
            status,
            reason,
            why,
        } => Answered::Refused {
            status,
            reason,
            why,
        },
        // 现成回包：照拼，一个字节都不发上游。
        Destination::Reply {
            status,
            reason,
            headers,
            body,
        } => Answered::Replied(render_reply(status, reason, headers, body)),
        // 下游那份 auth 头**原样转发**。中转手里没有任何 key。
        Destination::Passthrough { upstream, tag } => {
            tag.clone_into(tag_out);
            send_upstream(upstream, tag, None, head, rest, body, reach)
        }
        // 剥掉下游 auth，按这一行自己的说法写（`key` 为 `None` ＝ 什么都不写，
        // 那是 `AuthSwap::write` 为空 那一档，理由整段住 `accounts::relay::dispatch_auth`）。
        // ★★ 上游与 key 取自**同一个变体**，不是两个各自取的值。请求体给了就换整份（中转不解读）。
        Destination::Substitute {
            upstream,
            auth,
            body: swapped,
            tag,
        } => {
            tag.clone_into(tag_out);
            send_upstream(
                upstream,
                tag,
                Some(&auth),
                head,
                rest,
                swapped.unwrap_or(body),
                reach,
            )
        }
    }
}

/// 读上游的**最终**回包头：1xx 丢掉再读，至多 [`INTERIM_RESPONSES_ALLOWED`] 条。回 `(状态行, 头表, 原始字节)`。
/// 读到了 ⇒ 那一跳读数记「连上了」（只在这里记；没读到的那几形经 [`respond_upstream_failed`] 记）。
fn read_final_head(
    up: &mut Conn,
    who: &Who,
    hop: &HopMeter,
) -> Result<(String, Vec<(String, String)>, Vec<u8>), UpstreamFailure> {
    let fail = |at, cause| UpstreamFailure::new(who, at, cause);
    let mut interim = 0usize;
    loop {
        let raw = match http1::read_response_head(up, HEAD_CAP.as_len()) {
            Ok(Some(raw)) => raw,
            Ok(None) => return Err(fail(FailedAt::ClosedBeforeAnswer, None)),
            Err(e) => return Err(fail(FailedAt::NoAnswer, Some(e))),
        };
        let Some((status, headers)) = http1::parse_response(&raw) else {
            return Err(fail(FailedAt::NotHttp, None));
        };
        if http1::is_interim_status(&status) {
            interim += 1;
            if interim > INTERIM_RESPONSES_ALLOWED {
                return Err(fail(FailedAt::OnlyInterim, None));
            }
            continue;
        }
        hop.answered(who.endpoint(), up.via_proxy());
        return Ok((status, headers, raw));
    }
}

/// 名单上出现在这一发里、值过闸的那几个头：(名单上的名字, 值)。同一个头出现几次 ⇒ 按 HTTP 的规矩用逗号并成一个值。
/// 中转不解释它们（谁是会话 · 谁是运行 · 哪一项是扩展上下文，都在宿主那一侧按名去拿）。
fn relay_heads(head: &RequestHead, names: &[&'static str]) -> Vec<(&'static str, String)> {
    names
        .iter()
        .filter_map(|&name| {
            let mut vs = head
                .headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str());
            let first = vs.next()?;
            let joined = vs.fold(first.to_string(), |mut a, v| {
                a.push(',');
                a.push_str(v);
                a
            });
            value_is_safe(&joined).then_some((name, joined))
        })
        .collect()
}

/// 名单上的下游鉴权头（每个名字取请求里第一个）：原值借出去，只交 [`Ask::credentials`]（不过 [`value_is_safe`] 那道闸：它不进 tap）。
fn credential_heads<'h>(
    head: &'h RequestHead,
    names: &[&'static str],
) -> Vec<(&'static str, &'h str)> {
    names
        .iter()
        .filter_map(|&name| Some((name, head.header(name)?)))
        .collect()
}

/// 带回的头值的闸，对名单上每个头同一种形状：**逗号分隔的 token 列表**（单个值算只有一项的列表）——
/// 每一项去掉两头的空格后过 [`route::segment_is_safe`]（每项至多 128 字节；整串由请求头的 `HEAD_CAP` 封顶）。
/// 过闸是因为它要进 tap 那一件、交给宿主（同 `segment_is_safe` 那条理由：不给换行 / 控制字符开路）。
fn value_is_safe(v: &str) -> bool {
    v.split(',')
        .all(|t| route::segment_is_safe(t.trim_matches(' ')))
}

/// 这条流的标签：名单里第一个出现在请求里、值过段闸的头的值；没有 ⇒ 空串（前端当匿名流）。
/// 过闸是因为它要进 tee 行与 tap 帧（同 `route::segment_is_safe` 那条理由）。
fn stream_label<'h>(head: &'h RequestHead, names: &[&str]) -> &'h str {
    names
        .iter()
        .find_map(|n| head.header(n).filter(|v| route::segment_is_safe(v)))
        .unwrap_or("")
}

/// ★★ **这一层的全部意义就在这个函数里。**
///
/// 一次 `read` 拿到多少，就立刻 `write_all` + `flush` 多少，然后才回头读下一次。
/// **绝不**先把响应体读完再写（那会让 TUI 卡住不出字）。
///
/// 它哪天会变瞎：只要有人在这里先攒一个 `Vec` 再一次性写出去，
/// **最终内容一模一样**，只有时序能分开两者 —— 所以它的 acceptor 量的是时序，不是内容。
/// 〔这句头注在 08-25 兑现了：审计切出的 `K4` 正是这一形，而当时 384 条判据全绿。
///  接住它的两条判据见 `every_chunk_reaches_the_client_before_upstream_sends_the_next_one`。〕
///
/// `on_chunk` 答「这个应答收尾了」⇒ 写完这一块就停，不再读（上游留着连接、不会关，再读就等到期限）；
/// 读到对端关也停；`ended` 为真（没有体的那几形）一次都不读。
fn pump<R: Read, W: Write>(
    up: &mut R,
    down: &mut W,
    ended: bool,
    on_chunk: &mut dyn FnMut(&[u8]) -> bool,
) -> std::io::Result<()> {
    if ended {
        return Ok(());
    }
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        let n = match up.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        down.write_all(&buf[..n])?;
        down.flush()?;
        if on_chunk(&buf[..n]) {
            break;
        }
    }
    Ok(())
}

/// 渲染给上游的请求行 + 头。
///
/// - 路由前缀已被剥掉，`target` 是下游原样的**真路径 + 查询串**。
/// - 逐跳头不转发；`Host` 换成上游的；不写 `Connection`（上游那一跳留连接）。
/// - `Accept-Encoding` 收窄成 `identity`（见 `super` 头注㈢）。
/// - ⚠ **其余头一律原样转发，包括 auth 头** —— 转发但**不记录**。
///
/// 端点与 key 都归**按账号查的那张路由表**（上游选择的 apikey 表）；客户端一个凭据都不配。
///
/// # 鉴权头怎么走
///
/// 1. **配了 key ⇒ 换头**：下游那份鉴权头被**丢掉**，换上**上游选择交下来的那一格头**
///    （上游选择按这一行的 key 算好的；本层手里没有 key）。取明文的那一行住
///    `accounts::relay`，它是 `expose_for_auth_header` 在**整个后端生产段里唯一**的调用点
///    （由 `creds_store_exits::the_plaintext_exits_are_called_from_exactly_one_place_each_across_all_three_trees` 相等断言钉住）。
/// 2. **这一行没配 key ⇒ 原样转发**（一个字节不动）。没有「全局透传」：进程级的 key 不存在，
///    透传要在凭据文件里显式写一条空账号（`{"accounts": {"passthrough": {}}}`），得到一条 keyless 的透传行；
///    apikey 表里一个账号都没有 ⇒ `/s/` 请求全部 404。判据分别在
///    `store::tests::an_unconfigured_file_yields_no_rows_at_all` 与
///    `store::tests::an_account_with_nothing_filled_in_is_still_a_row`。
/// 3. 「不记录」由两条判据钉：`the_auth_header_is_forwarded_but_never_teed`
///    与 `a_sentinel_auth_header_shows_up_in_neither_the_relay_processs_stderr_nor_its_stdout`。
/// 4. ★★ 那两条判据喂进去的是**客户端发来的那个头**，它们证的是「**进来的**东西没被记下来」；
///    **换上去的那个 key** 是**另一个值、从另一条路（那份文件）进来** ⇒ **判据守的是前门，key 从后门进。**
///    接住后门那一格的是那条金丝雀：`the_substituted_key_never_shows_up_in_any_of_the_four_exits`。
///    **两族缺一都不成立**，别把前两条读成已经覆盖了它。
///
/// # ⚠ 射程如实写：换的是**哪一个**头
///
/// 1. **换哪个头由那一行的 `auth_style` 定**（见 `accounts::relay::auth_header_of`）——
///    api 要做成通用的 ⇒ 只押一种鉴权头 = 只接得上一半的上游，
///    而押错的症状是 **401**，与「key 打错了」同形。
/// 2. **这一行有自己的 key 时，客户端那份鉴权头一律不转发** ——
///    人群是 `AuthSwap::clear` 那个**由上游选择交下来**的闭集，不只 `Authorization` 那一个。
///    理由两条：㈠ 这一趟要写的那个头名可能正是客户端也带着的
///    （`x-api-key` 那一档），同名头出现两次是未定义行为；㈡ 把客户端的凭据**连带**送给一个第三方上游，
///    是把一份不属于这一行的秘密多送出去一次。
///    ⚠ **`Proxy-Authorization` 仍然照旧转发** —— 它说的是「与代理之间」的鉴权，
///    不是与上游之间的，收掉它是另一件事。**登记为射程外，不假装覆盖了。**
/// 3. **这一行没有 key 时，一个字节都不动**（`Authorization` / `x-api-key` 全照旧转发）
///    —— 订阅登录那一档要的正是这条透传路。
///    ⚠ 例外是 `AuthStyle::NoAuth`：它逐字说的就是「一个鉴权头都不发」⇒ 客户端那份也不转发。
pub fn render_upstream_request(
    head: &RequestHead,
    rest: &str,
    base: &Base,
    auth: Option<&AuthSwap<'_>>,
    body_len: usize,
) -> Vec<u8> {
    // ★★ **`base` 与 `auth` 同源**：两个参数**只能从同一个 `Destination` 变体里解构出来**
    //    （`send_upstream` 是唯一调用方，它自己也只从上游选择那一个答案里取），
    //    鉴权那一半是**一个**字段 `&AuthSwap`（`creds-core` 的类型不进中转的类型面）
    //    ⇒ 「A 的端点 + B 的 key」与「从同一个变体里取两个、但取错搭配」都写不出来。
    //
    //  `auth` 的三态与它们各自的字节，整张表住 `accounts::relay::dispatch_auth` 的头注：
    //    `None`                            ⇒ 下游那份鉴权头**原样转发**
    //    `Some(AuthSwap{ write: [..] })`  ⇒ 丢掉 `clear` 那几份，写上游选择算好的那几条
    //    `Some(AuthSwap{ write: [] })`    ⇒ 丢掉 `clear` 那几份，**一个头都不写**
    // ★★★ **请求行的目标由那个基址自己算**（前缀 + 客户端的真路径）。
    //    ⚠ 参数叫 `rest` 不叫 `target`：进来的是**下游那一段**，
    //      发出去的目标是**算出来的**。
    //    ⚠ 拼接刻意**不在这里做**（实现只有一份，住 `upstream::Base::upstream_target`）——
    //      「忘了拼前缀」这件事在这个签名上写不出来（`rest` 只有一条去处）。
    let target = base.upstream_target(rest);
    let mut out = format!("{} {} HTTP/1.1\r\n", head.method, target);
    out.push_str(&format!("Host: {}\r\n", base.host_header()));
    out.push_str("Accept-Encoding: identity\r\n");
    // 不写 `Connection`：HTTP/1.1 默认留着连接，读完应答还回连接池（下游那一跳仍是 `Connection: close`）。
    // ★ 这一趟要不要把客户端自带的鉴权头收掉 —— **答案就是「上游选择答的是不是 `Substitute`」**。
    //   ⚠⚠ 判断整条住上游选择的那一个 `match`（`accounts::relay::dispatch_auth`），
    //      中转这边没有第二处可以判错。
    //   ⚠ **丢哪几个头**也由那一侧给（`AuthSwap::clear`）：中转
    //      连那份名单都没有 ⇒ 它也不可能自己凑一份缩水的。
    for (k, v) in &head.headers {
        if http1::is_hop_by_hop(k)
            || k.eq_ignore_ascii_case("host")
            || k.eq_ignore_ascii_case("accept-encoding")
            || k.eq_ignore_ascii_case("content-length")
        {
            continue;
        }
        // ★ 换头那一支：把下游那几份鉴权头**整条丢掉**。
        //   丢在这里而不是在下面覆盖，是因为 HTTP 允许同名头出现多次 ——
        //   「追加一条」会让上游看见**两个**同名鉴权头，那是未定义行为。
        if auth.is_some_and(|a| a.clear.iter().any(|n| k.eq_ignore_ascii_case(n))) {
            continue;
        }
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    // ★★ **中转只照写。** 头名与**完整**头值都是上游选择算好的（`AuthSwap::write`）——
    //    中转不知道那个串里有没有前缀、是不是一把 key，它只看见一个串。
    //    把明文取出来的那一句住上游选择（`accounts::relay::header_value`，`creds_store_exits` 钉着恰好 1 处）
    //      ⇒ 中转**碰不到明文**。
    for (name, value) in auth.map_or(&[][..], |a| a.write) {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    if body_len > 0 {
        out.push_str(&format!("Content-Length: {body_len}\r\n"));
    }
    out.push_str("\r\n");
    out.into_bytes()
}

/// **鉴权头的两样知识住上游选择，不在这一层**：
///
/// | 是什么 | 住哪 | 为什么不能住这一层 |
/// |---|---|---|
/// | 换头前先丢掉哪几个头 | `accounts::relay::headers_to_clear()`，**由映射派生**，不是手写名单 | 映射按 `C2` 住上游选择；名单若住这一层，它与映射之间的焊缝会**跨层**，而缺焊的症状是同名鉴权头出现两次、上游谁赢没有定义 |
/// | `AuthStyle` → `(头名, 前缀)` | `accounts::relay::auth_header_of` | 它的入参是 `creds_core::store::AuthStyle` ⇒ 按 `C2`（不许依赖业务 crate）它**不可能**住这一层 |
///
/// ⚠ **不许在这一层重建任何一个。** 中转今天连「有哪几个鉴权头」都不知道 ——
/// 那正是 `P16` 买到的东西：它拿到 `AuthSwap` 就照丢照写，没有第二处可以判错、
/// 也没有第二处可以把那份名单凑窄。射程（`clear` 是全集而不是「这一趟要写的那一个」）
/// 由上游选择那侧的判据钉着，住 `creds_guard`。
///
/// 响应头**逐字节原样**回给下游，只把连接管理那一条换成 `close`。
/// 保留 `Transfer-Encoding` 是有意的：响应体是原样透传的，分帧不能丢。
fn rewrite_response_head(raw: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(raw);
    let mut out = String::with_capacity(text.len() + 24);
    for (i, line) in text.split("\r\n").enumerate() {
        if line.is_empty() {
            break;
        }
        if i > 0 {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("connection:") || lower.starts_with("keep-alive:") {
                continue;
            }
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");
    out.into_bytes()
}

#[cfg(test)]
#[path = "../../../tests/comms/outward/server_tests.rs"]
mod tests;
