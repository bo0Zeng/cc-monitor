package com.ccmonitor.mobile.core.rs

/** Kotlin 往核心说的三样（生产是 [Core] 的三个口，[CorePort]；判据换一个记账的假的）。 */
interface StreamPort {
    fun bytes(
        handle: Long,
        bytes: ByteArray,
    )

    fun credit(
        handle: Long,
        more: Long,
    )

    fun shut(
        handle: Long,
        ok: Boolean,
    )
}

/** 生产那一份：[Core] 的三个口。 */
object CorePort : StreamPort {
    override fun bytes(
        handle: Long,
        bytes: ByteArray,
    ) = Core.streamBytes(handle, bytes)

    override fun credit(
        handle: Long,
        more: Long,
    ) = Core.streamCredit(handle, more)

    override fun shut(
        handle: Long,
        ok: Boolean,
    ) = Core.streamShut(handle, ok)
}

/**
 * 桥上一条原样字节流在 Kotlin 这一端（核心那一侧见 `core-rs/rust/stream.rs`）：只装运。
 * 手上的额度由核心给（[credited]），额度内才写得进（[write]，超了一个字节都不交、回 `false`，由调用方留着下次写）；
 * 收到的原样交给 [onBytes]，读走多少经 [consumed] 还多少额度；结束（[ended]）只往 [onEnd] 交一次，句子是核心写好的（`null` ＝ 好好关了）。
 */
class RawStream(
    val handle: Long,
    private val port: StreamPort,
    private val onBytes: (ByteArray) -> Unit,
    private val onEnd: (String?) -> Unit,
    /** 只往这边送的那一种：交出去当场还同样多的额度（调用方收下就算读走了）。 */
    private val giveBack: Boolean = false,
    /** 核心给了额度之后叫一声（头一回 ＝ 开成了；排着没写出去的由调用方这时再写）。 */
    private val onCredit: () -> Unit = {},
) {
    private var credit = 0L
    private var over = false

    /** 核心给了额度（累加）。 */
    fun credited(more: Long) {
        val live =
            synchronized(this) {
                if (!over) credit += more
                !over
            }
        if (live) onCredit()
    }

    /** 写一段：额度够才整段交出，否则不交、回 `false`。 */
    @Synchronized
    fun write(bytes: ByteArray): Boolean {
        if (over || bytes.size > credit) return false
        credit -= bytes.size
        port.bytes(handle, bytes)
        return true
    }

    /** 核心交来一段。 */
    fun received(bytes: ByteArray) {
        onBytes(bytes)
        if (giveBack) consumed(bytes.size)
    }

    /** 交来的读走了 [n] 字节：还给核心那么多额度。 */
    fun consumed(n: Int) {
        if (n <= 0 || isOver()) return
        port.credit(handle, n.toLong())
    }

    /** 核心说结束了（只认头一次）。 */
    fun ended(said: String?) {
        if (markOver()) onEnd(said)
    }

    /** 不要了：告诉核心好好关（只说一次；核心那一侧已经结束了就不说）。 */
    fun close() {
        if (markOver()) port.shut(handle, true)
    }

    @Synchronized
    private fun isOver() = over

    /** 头一回结束 ⇒ `true`。 */
    @Synchronized
    private fun markOver(): Boolean {
        if (over) return false
        over = true
        return true
    }
}

/**
 * 此刻开着的流：编号 ⇒ 那一端。[Core.Sink] 的三个流回调照编号交到这里；开与登记在同一把锁里，回调早到也找得到。
 * 不认得的编号（关了之后迟到的）回「不在了」，核心照介质没了收掉。
 */
object RawStreams {
    private val open = mutableMapOf<Long, RawStream>()

    /**
     * 开一条：[machine] 是那台的名字，[request] 是组好的拨号请求（同 [Core.open]），[credit] 是一开始给核心的额度。
     * 请求读不动 ⇒ `null`。
     */
    fun open(
        machine: String,
        request: String,
        credit: Long,
        onBytes: (ByteArray) -> Unit,
        onEnd: (String?) -> Unit,
    ): RawStream? =
        synchronized(open) {
            val h = Core.streamOpen(machine, request, credit)
            if (h == 0L) return null
            RawStream(h, Forgetting, onBytes, onEnd).also { open[h] = it }
        }

    /**
     * 看一块远端屏：[resident] 是那台的常驻编号（头一回额度是核心那一侧的一段，不另给数）；回调同 [open]，另加核心给了额度那一声 [onCredit]
     * （头一回 ＝ 那头说了第一句、开成了）。屏名读不动 ⇒ `null`。
     */
    fun screen(
        resident: Long,
        screen: String,
        hold: Boolean,
        onBytes: (ByteArray) -> Unit,
        onEnd: (String?) -> Unit,
        onCredit: () -> Unit,
    ): RawStream? =
        synchronized(open) {
            val h = Core.screenView(resident, screen, hold)
            if (h == 0L) return null
            RawStream(h, Forgetting, onBytes, onEnd, onCredit = onCredit).also { open[h] = it }
        }

    /**
     * 占一条只往这边送的流（核心那一侧由 [Core.transferRead] 这类口挂上去，头一回额度由核心定）：收到的交 [onBytes]，
     * 交完当场还额度；结束交 [onEnd]（句子为空 ＝ 好好关了）。占不上 ⇒ `null`。
     */
    fun reserve(
        onBytes: (ByteArray) -> Unit,
        onEnd: (String?) -> Unit,
    ): RawStream? =
        synchronized(open) {
            val h = Core.streamReserve()
            if (h == 0L) return null
            RawStream(h, Forgetting, onBytes, onEnd, giveBack = true).also { open[h] = it }
        }

    /** 经 [CorePort] 说；自己关的那一下同时摘掉登记（之后核心不再交这一条的任何东西）。 */
    private object Forgetting : StreamPort by CorePort {
        override fun shut(
            handle: Long,
            ok: Boolean,
        ) {
            synchronized(open) { open.remove(handle) }
            CorePort.shut(handle, ok)
        }
    }

    private fun of(handle: Long): RawStream? = synchronized(open) { open[handle] }

    internal fun bytes(
        handle: Long,
        bytes: ByteArray,
    ): Boolean {
        val s = of(handle) ?: return false
        s.received(bytes)
        return true
    }

    internal fun credit(
        handle: Long,
        more: Long,
    ): Boolean {
        val s = of(handle) ?: return false
        s.credited(more)
        return true
    }

    internal fun end(
        handle: Long,
        said: String?,
    ): Boolean {
        val s = synchronized(open) { open.remove(handle) } ?: return false
        s.ended(said)
        return true
    }
}
