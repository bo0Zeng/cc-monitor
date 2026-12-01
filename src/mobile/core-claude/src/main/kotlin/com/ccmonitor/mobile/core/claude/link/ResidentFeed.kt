package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.AttachDo
import com.ccmonitor.mobile.core.wire.gen.AttachDone
import com.ccmonitor.mobile.core.wire.gen.AttachShown
import com.ccmonitor.mobile.core.wire.gen.BatchAnswer
import com.ccmonitor.mobile.core.wire.gen.BatchKeep
import com.ccmonitor.mobile.core.wire.gen.BatchLine
import com.ccmonitor.mobile.core.wire.gen.CallEnd
import com.ccmonitor.mobile.core.wire.gen.Changed
import com.ccmonitor.mobile.core.wire.gen.DeployEnd
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.core.wire.gen.FleetLines
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.LiveCards
import com.ccmonitor.mobile.core.wire.gen.LocalAsk
import com.ccmonitor.mobile.core.wire.gen.LocalOpened
import com.ccmonitor.mobile.core.wire.gen.Moved
import com.ccmonitor.mobile.core.wire.gen.PhoneMenu
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.core.wire.gen.SessionBranch
import com.ccmonitor.mobile.core.wire.gen.arr
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

/** 一条看屏的流在 Kotlin 这一端（[ResidentCore.screen] 开的）：额度内才写得进（超了不交、回 `false`）· 读走了还额度 · 关。 */
interface ScreenTap {
    fun write(piece: ByteArray): Boolean

    fun consumed(n: Int)

    fun close()
}

/**
 * 嵌的 Rust 核心里那一台常驻流的几个口（`Core.resident*`，手写 JNI、走消息）。生产上直通 JNI；JVM 单测给假的。
 * 交回来的事经 [open] 时给的 `events` 回（`state` · `empty` · `book` · `live` · `frame` · `unread` · `watch_from` · `ssh` · `reply` · `moved` · `deploy` · `restart` · `batch` · `batch_keep` · `batch_local` · `busy` · `attach`）：
 * 每一样的形状是 `cmd-wire` 的 `phone` 那一份（会话簿 · 活卡是共享核心 `face-core` 那一份）—— 生成的类照它解，缺一格就是两端契约对不上，不补默认值。
 */
interface ResidentCore {
    fun open(
        machine: String,
        mine: String,
        tz: String,
        events: (kind: String, body: String) -> Unit,
    ): Long

    fun ssh(
        handle: Long,
        request: String?,
    )

    fun call(
        handle: Long,
        cmd: String,
        args: String,
        withinMs: Long,
    ): Long

    fun watch(
        handle: Long,
        sid: String,
        holding: Boolean,
    )

    /** [sid] 那条会话的主线外清单冷读完了：读到记录 [path] 的第 [at] 条、摘要 [sum]。 */
    fun branchRead(
        handle: Long,
        sid: String,
        path: String,
        at: Long,
        sum: String,
    )

    fun kick(
        handle: Long,
        retry: Boolean,
    )

    /**
     * 拉进内存那一半（[path] 是线上 `WirePath` 的 JSON，[cap] 门给的上限）：读回的原样字节按序交 [bytes]，那条流结束交一次 [end]（为空 ＝ 好好关了，否则是核心写的那一句）；
     * 回问答编号，走到哪经 `moved`、结局（`{bytes, undecodable}`）经 `reply`；这台不在 ⇒ 0。
     */
    fun read(
        handle: Long,
        path: String,
        cap: Long,
        withinMs: Long,
        bytes: (ByteArray) -> Unit,
        end: (String?) -> Unit,
    ): Long

    /** 撤那一趟（[read] 回的编号）：在问的那一块当场丢下。 */
    fun transferStop(id: Long)

    /**
     * 看那台一块屏（核心开画面那一形、跑那台的 `--screen-attach`）：流里来的原样交 [bytes]（读走之后经 [ScreenTap.consumed] 还额度）；
     * 核心给了额度叫 [credit]（头一回 ＝ 开成了：那头说了第一句）；结束交一次 [end]（为空 ＝ 好好关了，否则是「那台为什么没接上」那一句）。
     * 读不动 ⇒ `null`。
     */
    fun screen(
        handle: Long,
        screen: String,
        hold: Boolean,
        bytes: (ByteArray) -> Unit,
        credit: () -> Unit,
        end: (String?) -> Unit,
    ): ScreenTap? = null

    /** 起一组（[want] 是 JSON；`{kept}` ⇒ 接回落盘那一份）：回编号，事经 `batch` 那一种交回、落盘那一份经 `batch_keep`；这台不在 · 读不动 ⇒ 0。 */
    fun batchStart(
        handle: Long,
        want: String,
    ): Long

    fun batchAnswer(
        id: Long,
        answer: String?,
    )

    fun batchStop(id: Long)

    /** 输入框上方那一排附件那一口（[op] 是 `AttachDo` 那一行）⇒ `AttachDone` 那一行；那一排每变一次经 `attach` 那一种交回；读不动 ⇒ 空串。 */
    fun attach(
        handle: Long,
        op: String,
    ): String = ""

    /** 文件页那一问（`files-ls` 的原行，JSON 数组）⇒ 核心那一行（[PhoneMenu]）；[handle] 还没开 ⇒ 0（当断着）。 */
    fun pickMenu(
        handle: Long,
        rows: String,
    ): String

    /** 给那台装 / 更新后端（[slots] = 包里那几格解到的文件，JSON）；结局经 `deploy` 那一种交回，走到哪一步在 `state` 那一行的成品里。那台不在 · 正在装 ⇒ `false`。 */
    fun deploy(
        handle: Long,
        slots: String,
    ): Boolean

    /** 重启那台的常驻（停掉再整份重接）；结局经 `restart` 那一种交回（`null` 成 · 线上 `Failed` 没成）。那台不在 ⇒ `false`。 */
    fun restart(handle: Long): Boolean
}

/** 重启那台的常驻那一趟的结局：成了 · 没成（核心写好的那一句：那台说的 · 离线 · 无应答）· 回的认不出（原样，字由出口取）。 */
sealed interface Restarted {
    data object Done : Restarted

    data class Failed(
        val said: String,
    ) : Restarted

    data class Unreadable(
        val raw: String,
    ) : Restarted
}

/**
 * 订着那台 `changed` 的那几样（组 · 清单 · 输入队 · 账号 · 用量 · 偏好 …）该整份重问的那一格，桌面订阅流里 `seen` 那一格同一个意思：
 * 这台每接上一回（核心换了一条流 ⇒ `state` 那一行换成新的 [LinkLine.Up]）交一次；订的那一刻已经通着 ⇒ 当场一次；断着不交（断着问不到，接上时有这一格）。
 * 判「又接上了」只在这里；各屏照它重问，不各自看通没通、不另加接上那一刻的那一问。
 */
val CoreLink.seen: Flow<Unit>
    get() =
        state
            .map { (it as? LinkLine.Up)?.epoch }
            .distinctUntilChanged()
            .filterNotNull()
            .map { }

/**
 * 这台某插件此刻开没开（hello 的 `features`，见 [ResidentFeed.features]）：只认 `on`；关着 · 缺东西 · 没列 · 还没接上 ⇒ 没开。
 * 两端照它摆插件的入口，判「开没开」只在这里。
 */
fun featureOn(
    features: List<FeatureState>?,
    name: String,
): Boolean = features?.any { it.name == name && it is FeatureState.On } == true

/**
 * 一台机器的常驻流：接 · 断了再接 · 握手 · 版本门 · 在看名单 · 一问一答**整条在核心里**（`resident-client`，桌面同一份）。
 * 这里只把核心交回来的事落成手机这一侧的几条流：会话表（流上的会话帧折出来）· 记录行 · 每帧的 `kind` · 此刻通不通。
 *
 * - [ssh] 是这台的拨号请求（JSON，不带用法；`null` ＝ 没连上过 · 已断开）：按值比，变了才交给核心（它照新的重拨）。
 *   这条流就是手机上唯一那条重连循环：池里那条死了它在核心里自己拨一条新的，SSH 那层跟着它的 [state] 换连接。
 * - 退避的数（2 → 30 s，活过 30 s 才清零）只在核心里，这里一个都不写。
 */
class ResidentFeed(
    private val scope: CoroutineScope,
    private val core: ResidentCore,
    /** 这台在屏上的名字（核心的句子里称呼它）。 */
    private val machine: suspend () -> String,
    private val ssh: Flow<String?>,
    /** 手上这一版的身份（版本门的对照物）。 */
    private val mine: String,
    /** 看的这一台的时区（IANA 名）。 */
    private val tz: String,
    /** 那台状态成品还没到时 [offline] 那一句（状态不明；取字在造它的那一侧）。 */
    unknown: String,
    /** 这一台在做的几组落盘的那一份（核心交 `batch_keep` 时写 · 删；开起来交回核心再问）。 */
    private val kept: KeptBatches,
    /** 下到本机那一侧（核心经 `batch_local` 要本机那一份时在这里开 · 删）。 */
    private val saves: LocalSaves,
    private val onBreak: (String) -> Unit = {},
    /** 核心跟着 `state` 交的首屏那一句（手上看着的每台合的一份，不只这一台；最新那一行算数）。 */
    private val onFleet: (FleetLines) -> Unit = {},
) : CoreLink,
    SessionWatch {
    private val stateFlow = MutableStateFlow<LinkLine?>(null)
    override val state: StateFlow<LinkLine?> = stateFlow.asStateFlow()
    private val offlineFlow = MutableStateFlow(unknown)
    override val offline: StateFlow<String> = offlineFlow.asStateFlow()

    private val sshFlow = MutableStateFlow(false)

    private val featuresFlow = MutableStateFlow<List<FeatureState>?>(null)

    /** 那台 hello 说的每个插件此刻开没开（核心接上那一刻交的 `features`）；还没接上过 ⇒ `null`。判开没开用 [featureOn]。 */
    val features: StateFlow<List<FeatureState>?> = featuresFlow.asStateFlow()

    /** SSH 够没够着那一台（拨通 · 认证过），与 [state] 分开：那台常驻后端起不来时照样是 `true`。SSH 那层（终端 · 文件）跟它走。 */
    val sshReached: StateFlow<Boolean> = sshFlow.asStateFlow()

    private val tableFlow = MutableStateFlow(EMPTY_BOOK)
    override val table: StateFlow<SessionBook> = tableFlow.asStateFlow()

    private val epochFlow = MutableStateFlow(0L)
    override val epoch: StateFlow<Long> = epochFlow.asStateFlow()

    private val changedFlow = MutableSharedFlow<Changed>(extraBufferCapacity = BUFFER, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    /** 流上的 `changed` 帧（哪一样变了 · 哪一个）：出口照它重读那一份。 */
    override val changed: SharedFlow<Changed> = changedFlow.asSharedFlow()

    private val lineFlow = MutableSharedFlow<RecordLine>(extraBufferCapacity = LINE_BUFFER)

    /** 流上的 `line` 帧。满了 ⇒ 这里停收（核心那一侧跟着停读、SSH 窗口停发），不丢。 */
    override val lines: SharedFlow<RecordLine> = lineFlow.asSharedFlow()

    private val liveFlow = MutableSharedFlow<LiveCards>(extraBufferCapacity = LINE_BUFFER, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    override val live: SharedFlow<LiveCards> = liveFlow.asSharedFlow()

    private val branchFlow = MutableSharedFlow<SessionBranch>(extraBufferCapacity = BUFFER)
    override val branches: SharedFlow<SessionBranch> = branchFlow.asSharedFlow()

    private val fromFlow = MutableSharedFlow<WatchFrom>(extraBufferCapacity = BUFFER, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    override val from: SharedFlow<WatchFrom> = fromFlow.asSharedFlow()

    private val deployFlow = MutableStateFlow<Deploying?>(null)

    /** 装 / 更新后端这一趟（没装过 ⇒ `null`）：每一步 · 结局 · 失败，原样是核心交回的那一句。 */
    val deploying: StateFlow<Deploying?> = deployFlow.asStateFlow()

    /** SSH 那层此刻有没有交给核心（装后端要在那条连接上做：交过了再叫核心）。 */
    private val sshGiven = MutableStateFlow(false)

    private val started = AtomicBoolean(false)
    private val opened = CompletableDeferred<Long>()
    private val replies = ConcurrentHashMap<Long, CompletableDeferred<Reply>>()

    /** 在走的分块传：问答编号 ⇒ 报走到哪的那一口。 */
    private val moving = ConcurrentHashMap<Long, (Long, Long) -> Unit>()

    /** 核心交回来的事按到达顺序在这里排队、在 [scope] 里一件一件落（核心的工作线程上不等任何人）。 */
    private val inbox = Channel<Pair<String, String>>(Channel.UNLIMITED)

    /** 开始看着这台（只起一次；之后断了核心自己接）。 */
    fun ensure() {
        if (!started.compareAndSet(false, true)) return
        scope.launch { for ((kind, body) in inbox) onEvent(kind, body) }
        scope.launch {
            val h = core.open(machine(), mine, tz) { kind, body -> inbox.trySend(kind to body) }
            opened.complete(h)
            // 落过盘的那几组交回核心、照同一张票再问；核心读不动的那一份不留。
            for ((ticket, plan) in kept.all()) {
                if (core.batchStart(h, Json.args(mapOf("kept" to plan))) == 0L) kept.drop(ticket)
            }
            // 按值比：SSH 那层在同一份身份上换一条（跟着这条流换的那种）请求一字不差 ⇒ 不交，流不被打断。
            ssh.distinctUntilChanged().collect {
                core.ssh(h, it)
                sshGiven.value = it != null
            }
        }
    }

    /** 这台在核心里那条流的编号（逐台问一圈交核心时报哪几台用，[NeedsFace.Host]）：还没开 ⇒ 开、等它开好。 */
    suspend fun handle(): Long {
        ensure()
        return opened.await()
    }

    override fun reconnect() {
        ensure()
        scope.launch { core.kick(opened.await(), true) }
    }

    /** App 回到前台 · 网络回来了 / 变了：通着 ⇒ 核心当场问一句活（没回话就判死重接）；断着 ⇒ 马上再接（卡在一拨没人回话的拨号里也丢下重拨）。 */
    fun wake() {
        ensure()
        scope.launch { core.kick(opened.await(), false) }
    }

    /** 给这台装 / 更新后端：[slots] 交出包里那几格解到的文件（解压可能要一会儿，在调用方的线程上做）。 */
    fun deploy(slots: suspend () -> String) {
        ensure()
        scope.launch {
            val h = opened.await()
            // SSH 那层还没交到核心 ⇒ 等一会儿（等不到也照叫：核心照实说离线）。
            withTimeoutOrNull(SSH_WAIT_MS) { sshGiven.first { it } }
            core.deploy(h, slots())
        }
    }

    /** 重启那一趟的结局，核心交一回、等着的都收；没人等 ⇒ 丢。 */
    private val restartEnd = MutableSharedFlow<Restarted>(extraBufferCapacity = 1)

    /** 核心手上有一趟重启在走（交出去了、结局还没回）：这时再叫不再交核心，等那一趟的结局。 */
    private val restartInFlight = AtomicBoolean(false)

    /**
     * 重启那台的常驻（插件页「重启」：在此刻那条 SSH 上停掉它、再整份重接，重接时起新的一位）。挂到核心交回结局：
     * [Restarted]（核心恒交一回：过了期限 · 半路崩了都照无应答交）；那台不在 ⇒ 没成、离线那一句。
     * 一台同时只一趟：上一趟还在走（等的那一位走开了也算）⇒ 不另起，等它的结局。
     */
    suspend fun restart(): Restarted {
        ensure()
        val h = withTimeoutOrNull(SSH_WAIT_MS) { opened.await() } ?: return Restarted.Failed(offline.value)
        // SSH 那层还没交到核心 ⇒ 等一会儿（等不到也照叫：核心照实说离线）。
        withTimeoutOrNull(SSH_WAIT_MS) { sshGiven.first { it } }
        return coroutineScope {
            val end = async(start = CoroutineStart.UNDISPATCHED) { restartEnd.first() }
            if (restartInFlight.compareAndSet(false, true) && !core.restart(h)) {
                restartInFlight.set(false)
                end.cancel()
                return@coroutineScope Restarted.Failed(offline.value)
            }
            end.await()
        }
    }

    /** `restart` 那一行：`null` ⇒ 成了；线上 `Failed` ⇒ 那一句。认不出 ⇒ 报契约对不上，等着的那一位收 [Restarted.Unreadable]（不挂着）。 */
    private fun onRestartLine(body: String) {
        restartInFlight.set(false)
        val end =
            if (body == "null") {
                Restarted.Done
            } else {
                Wire.read<Failed>(body)?.let { Restarted.Failed(it.said) } ?: Restarted.Unreadable(body).also { broke("restart", body) }
            }
        restartEnd.tryEmit(end)
    }

    override suspend fun call(
        cmd: String,
        args: Map<String, Any?>?,
        withinMs: Long,
    ): Reply {
        ensure()
        val h = withTimeoutOrNull(withinMs) { opened.await() } ?: return Reply.LinkDown
        val answer = CompletableDeferred<Reply>()
        // 编号由核心回，结局也由核心交（结局可能先于这里拿到编号 ⇒ 谁先到谁占那一格）。核心到期限必回一句；兜底多等一会儿。
        val id = core.call(h, cmd, Json.args(args ?: emptyMap()), withinMs)
        if (id == 0L) return Reply.LinkDown
        val slot = replies.computeIfAbsent(id) { answer }
        return (withTimeoutOrNull(withinMs + REPLY_GRACE_MS) { slot.await() } ?: Reply.LinkDown).also { replies.remove(id) }
    }

    /**
     * 看这台一块屏（[ResidentCore.screen]）：流没通先等它接上（至多 [withinMs]）；等不到 · 读不动 ⇒ `null`（调用方照 [offline] 说）。
     */
    suspend fun screen(
        screen: String,
        hold: Boolean,
        withinMs: Long,
        bytes: (ByteArray) -> Unit,
        credit: () -> Unit,
        end: (String?) -> Unit,
    ): ScreenTap? {
        ensure()
        val h = withTimeoutOrNull(withinMs) { opened.await() } ?: return null
        return core.screen(h, screen, hold, bytes, credit, end)
    }

    /** 结局由核心交：每一块都有期限，最后必回一句 ⇒ 这里不另设整趟的期限（大文件要多久就多久）。 */
    override suspend fun transfer(
        how: Transfer,
        withinMs: Long,
        moved: (Long, Long) -> Unit,
    ): Reply {
        ensure()
        val h = withTimeoutOrNull(withinMs) { opened.await() } ?: return Reply.LinkDown
        // 读回的字节走那一条流（核心写完先关流、再交结局；两样在不同线程上到 ⇒ 结局到了还要等流关）。
        val got = java.io.ByteArrayOutputStream()
        // 那条流怎么关的：为空 ＝ 好好关了，否则是核心写的那一句。
        val drained = CompletableDeferred<String?>()
        val id =
            when (how) {
                is Transfer.Pull ->
                    core.read(h, Json.line(how.path.wire), how.cap, withinMs, { b -> synchronized(got) { got.write(b) } }) { said ->
                        drained.complete(said)
                    }
            }
        if (id == 0L) return Reply.LinkDown
        moving[id] = moved
        val slot = replies.computeIfAbsent(id) { CompletableDeferred() }
        return try {
            when (val r = slot.await()) {
                is Reply.Ok -> pulled(r.data, drained.await(), synchronized(got) { got.toByteArray() })
                else -> r
            }
        } catch (ce: CancellationException) {
            core.transferStop(id)
            throw ce
        } finally {
            replies -= id
            moving -= id
        }
    }

    /**
     * 拉进内存成了：结局 `{bytes, undecodable}` ＋ 那条流收到的字节 ＋ 那条流怎么关的 ⇒ [Transfer.Pull.Got]。
     * 流带原因关了 · 收到的字数对不上结局 · 结局缺格 ⇒ 读不懂（不把半份当成了）。
     */
    private fun pulled(
        data: Any?,
        streamSaid: String?,
        bytes: ByteArray,
    ): Reply {
        val m = data as? Map<*, *>
        val want = (m?.get("bytes") as? Number)?.toLong()
        val undecodable = m?.get("undecodable") as? String
        if (streamSaid != null || want != bytes.size.toLong() || undecodable == null) {
            return Reply.Unreadable("pull: stream=${streamSaid ?: "ok"} got=${bytes.size} reply=$data")
        }
        return Reply.Ok(Transfer.Pull.Got(bytes, undecodable))
    }

    private val batchFlow = MutableSharedFlow<BatchLine>(extraBufferCapacity = BUFFER)
    override val batches: SharedFlow<BatchLine> = batchFlow.asSharedFlow()

    private val workingFlow = MutableStateFlow(false)
    override val working: StateFlow<Boolean> = workingFlow.asStateFlow()

    /** 下到本机那几组开给各项的那一份（组编号 · 键 ⇒ 那一份），没下成时照它删。 */
    private val saved = ConcurrentHashMap<Pair<Long, String>, LocalFile>()

    /** 接回来的那几组各自最后那一格（[resumed]）。 */
    private val resumedLast = LinkedHashMap<Long, BatchLine>()

    override fun resumed(): List<BatchLine> =
        synchronized(resumedLast) { resumedLast.values.toList().also { resumedLast.values.removeAll { e -> e.over } } }

    override suspend fun batch(want: Map<String, Any?>): Long {
        ensure()
        // 流还没开（等不到）也照交核心：它认 0 ＝ 这台不在、回 0，上传那一组交来的描述符随这一下由它关掉（交出去就归它，这里不碰）。
        val h = withTimeoutOrNull(DEFAULT_CALL_MS) { opened.await() } ?: 0L
        return core.batchStart(h, Json.args(want))
    }

    override fun batchAnswer(
        id: Long,
        answer: BatchAnswer?,
    ) = core.batchAnswer(id, answer?.let { Wire.line(it) })

    override fun batchStop(id: Long) = core.batchStop(id)

    private val attachFlow = MutableSharedFlow<AttachShown>(extraBufferCapacity = BUFFER)
    override val attaches: SharedFlow<AttachShown> = attachFlow.asSharedFlow()

    @OptIn(ExperimentalCoroutinesApi::class)
    override fun attach(op: AttachDo): AttachDone? {
        ensure()
        val h = if (opened.isCompleted) opened.getCompleted() else 0L
        val line = core.attach(h, Wire.line(op))
        return Wire.read<AttachDone>(line) ?: null.also { broke("attach", line) }
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    override fun picks(rows: List<Any?>): PhoneMenu? {
        ensure()
        val h = if (opened.isCompleted) opened.getCompleted() else 0L
        val line = core.pickMenu(h, Json.line(rows))
        return Wire.read<PhoneMenu>(line) ?: null.also { broke("pick_menu", line) }
    }

    override fun hold(sid: String): AutoCloseable {
        ensure()
        scope.launch { core.watch(opened.await(), sid, true) }
        val closed = AtomicBoolean(false)
        return AutoCloseable {
            if (closed.compareAndSet(false, true)) scope.launch { core.watch(opened.await(), sid, false) }
        }
    }

    override fun branchRead(
        sid: String,
        path: String,
        at: Long,
        sum: String,
    ) {
        ensure()
        scope.launch { core.branchRead(opened.await(), sid, path, at, sum) }
    }

    /** 两端契约对不上（核心交的那一行认不出）：经 [onBreak] 只进日志，一种报一次由调用方管。 */
    private fun broke(
        kind: String,
        body: String,
    ) = onBreak("核心交的 $kind 认不出：${body.take(BREAK_SNIPPET)}")

    private suspend fun onEvent(
        kind: String,
        body: String,
    ) {
        when (kind) {
            "state" -> Wire.read<LinkLine>(body)?.let(::onState) ?: broke(kind, body)
            "empty" -> Wire.read<FleetLines>(body)?.let(onFleet) ?: broke(kind, body)
            "frame", "unread", "book", "live" -> onStream(kind, body)
            "watch_from" -> onWatchFrom(body)
            "ssh", "features" -> onReach(kind, body)
            "reply" -> onReply(body)
            "moved" -> onMoved(body)
            "deploy" -> onDeployLine(body)
            "restart" -> onRestartLine(body)
            "batch", "batch_keep", "batch_local", "busy", "attach" -> onWork(kind, body)
            else -> broke(kind, body)
        }
    }

    /** 够没够着那一台的两样：SSH 那层通没通 · 接上那一刻 hello 说的插件开没开。 */
    private fun onReach(
        kind: String,
        body: String,
    ) {
        when (kind) {
            "ssh" -> sshFlow.value = body == "true"
            "features" -> Wire.read(arr(FeatureState.ADAPTER), body)?.let { featuresFlow.value = it } ?: broke(kind, body)
            else -> broke(kind, body)
        }
    }

    /** 核心里在走的活那几样：一组走到哪 · 落盘那一份 · 下到本机那一侧要做的 · 附件那一排 · 有没有活在走。 */
    private suspend fun onWork(
        kind: String,
        body: String,
    ) {
        when (kind) {
            "batch" -> onBatchLine(body)
            "batch_keep" -> onKeepLine(body)
            "batch_local" -> onLocalLine(body)
            "attach" -> Wire.read<AttachShown>(body)?.let { attachFlow.emit(it) } ?: broke(kind, body)
            else -> workingFlow.value = body == "true"
        }
    }

    /** `state` 那一行：通没通（[LinkLine] 那几支）＋ 那台的状态成品（部署走到哪一步也在它里面）。 */
    private fun onState(line: LinkLine) {
        offlineFlow.value = line.machine.offlineSaid
        // 会话簿随旧连接作废（连接中那一行之前核心交了空簿）；换了一条流 ⇒ epoch 跟着换。
        if (line is LinkLine.Up && line.epoch != epochFlow.value) epochFlow.value = line.epoch
        stateFlow.value = line
        // 「装好了」那一句只留到下一次出事（断了 · 通着又有问题行）；没装上那一句留着，等下一趟。
        val trouble = line is LinkLine.Down || (line is LinkLine.Up && line.machine.said.isNotEmpty())
        if (deployFlow.value is Deploying.Done && trouble) deployFlow.value = null
    }

    /** 流上来的那几样：别的帧 · 核心解不开的一帧 · 核心折好的整份（会话簿换掉手上那一本；活卡是那一处此刻整份的卡）。 */
    private suspend fun onStream(
        kind: String,
        body: String,
    ) {
        when (kind) {
            "frame" -> onFrameLine(body)
            // 核心按 `cmd-wire` 那一份类型解不开的一帧（两端版本对不上），原样那一行。
            "unread" -> broke("frame", body)
            // 簿里那台的时刻（脸 · 运行表）核心收下那一刻已换成本机的，照原样用。
            "book" -> Wire.read<SessionBook>(body)?.let { tableFlow.value = it } ?: broke(kind, body)
            else -> Wire.read<LiveCards>(body)?.let(liveFlow::tryEmit) ?: broke(kind, body)
        }
    }

    private suspend fun onFrameLine(body: String) {
        Json.obj(body)?.let { onFrame(it) } ?: broke("frame", body)
    }

    private suspend fun onFrame(frame: Map<String, Any?>) {
        if (frame["kind"] == CHANGED) Wire.bind<Changed>(frame)?.let(changedFlow::tryEmit) ?: broke("frame", frame.toString())
        // 一截接一截（前 `at` 条照旧）：丢一截账就错 ⇒ 满了在这里等，不丢。
        if (frame["kind"] == BRANCH) Wire.bind<SessionBranch>(frame)?.let { branchFlow.emit(it) } ?: broke("frame", frame.toString())
        // 满了就在这里等（停收），不丢行。
        RecordLine.of(frame)?.let { lineFlow.emit(it) }
    }

    /** `batch` 那一行落进 [batches]（接回来的那几组另记最后那一格：收场时有人在看 ⇒ 算交过）；认不出 ⇒ 报一次契约对不上。 */
    private suspend fun onBatchLine(body: String) {
        val e = Wire.read<BatchLine>(body) ?: return broke("batch", body)
        // 收场了：开给那几项的那几份不再要删（下成的留着）。
        if (e.over) saved.keys.removeIf { it.first == e.id }
        if (e.kept) {
            synchronized(resumedLast) {
                if (e.over && batchFlow.subscriptionCount.value > 0) resumedLast.remove(e.id) else resumedLast[e.id] = e
            }
        }
        batchFlow.emit(e)
    }

    /** `batch_keep {ticket, plan}`：那一串原样落盘；`plan` 是 `null` ⇒ 删。 */
    private suspend fun onKeepLine(body: String) {
        val k = Wire.read<BatchKeep>(body) ?: return broke("batch_keep", body)
        when (val plan = k.plan) {
            null -> kept.drop(k.ticket)
            else -> kept.put(k.ticket, plan)
        }
    }

    /**
     * `batch_local`：下到本机那一组要本机那一侧做的 —— 开一份（开好的描述符 · 开不了的系统原话经 `batchAnswer` 交回，那一句核心写）·
     * 删开给那一项的那一份。照到达先后一件一件做：撤在开的路上时，删那一件排在开那一件后面，删得到。
     */
    private fun onLocalLine(body: String) {
        when (val a = Wire.read<LocalAsk>(body) ?: return broke("batch_local", body)) {
            is LocalAsk.Open -> {
                val answer: LocalOpened =
                    try {
                        val f = saves.create(a.folder, a.name, a.over)
                        val fd =
                            try {
                                f.fd()
                            } catch (e: IOException) {
                                f.drop()
                                throw e
                            }
                        saved[a.id to a.key] = f
                        LocalOpened.Fd(a.key, fd.toLong())
                    } catch (e: IOException) {
                        LocalOpened.Refused(a.key, e.toString())
                    }
                core.batchAnswer(a.id, Wire.line(answer))
            }
            is LocalAsk.Drop -> saved.remove(a.id to a.key)?.drop?.invoke()
        }
    }

    /**
     * `deploy` 那一行落进 [deploying]：做成了 ⇒ 那一句；没做成 ⇒ 清掉上一趟那一句（为什么没成在成品的问题行里，核心收进那台的成品）。
     * 认不出 ⇒ 报一次契约对不上、不动。
     */
    private fun onDeployLine(body: String) {
        deployFlow.value =
            when (val e = Wire.read<DeployEnd>(body) ?: return broke("deploy", body)) {
                is DeployEnd.Done -> Deploying.Done(e.text)
                is DeployEnd.Failed -> null
            }
    }

    /** `watch_from [{sid, path, seq}]`：每一条从哪一行接着读。 */
    private fun onWatchFrom(body: String) {
        Wire.read(arr(WatchFrom.ADAPTER), body)?.forEach { fromFlow.tryEmit(it) } ?: broke("watch_from", body)
    }

    /** `moved {call, done, total}`：交给在等那一趟的那一口（总数不知道 ⇒ `-1`）。 */
    private fun onMoved(body: String) {
        val m = Wire.read<Moved>(body) ?: return broke("moved", body)
        moving[m.call]?.invoke(m.done, m.total ?: -1L)
    }

    /** `reply` 那一行（[CallEnd] 那几支）落到在等那一问；那一行本身认不出 ⇒ 报一次契约对不上（在等的那一问到期限当断了）。 */
    private fun onReply(body: String) {
        val e = Wire.read<CallEnd>(body) ?: return broke("reply", body)
        val reply =
            when (e) {
                is CallEnd.Ok -> Reply.Ok(e.data.value)
                is CallEnd.Failed -> Reply.Failed(Failed(e.code, e.said, e.detail, e.data))
                is CallEnd.Timeout -> Reply.TimedOut(e.said, e.detail)
                is CallEnd.Cancelled -> Reply.Cancelled(e.said, e.detail)
                is CallEnd.Down -> Reply.LinkDown
                is CallEnd.Unsure -> Reply.Unsure(e.said, e.detail)
                // 传文件那一趟的回包核心照类型解不开（形状对不上）：原样带回，详情里是 serde 那一句。
                is CallEnd.Unreadable -> Reply.Unreadable(body)
            }
        replies.computeIfAbsent(e.call) { CompletableDeferred() }.complete(reply)
    }

    private companion object {
        const val BUFFER = 64
        const val LINE_BUFFER = 256
        const val BREAK_SNIPPET = 200

        /** 核心到期限必回一句；它没回（不该有）时这边多等这么久就当断了。 */
        const val REPLY_GRACE_MS = 5_000L

        /** 装后端之前等 SSH 那层交到核心，最多等这么久。 */
        const val SSH_WAIT_MS = 15_000L

        /** 流上 `changed` 那种帧的 `kind`。 */
        const val CHANGED = "changed"

        /** 流上 `session_branch` 那种帧的 `kind`。 */
        const val BRANCH = "session_branch"
    }
}
