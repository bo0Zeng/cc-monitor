package com.ccmonitor.mobile.ui.screens

import com.ccmonitor.mobile.core.claude.link.RawJson
import com.ccmonitor.mobile.core.claude.link.ScreenTap
import java.nio.ByteBuffer
import java.util.Base64

/**
 * 页那一头（WebView 里的 `screens/rfb-pipe.js`）：生产是一对 WebMessagePort（`ScreenCell.kt` 接），判据换记账的。
 * [bytes] 交的是带编号的一段（头 [RfbBridge.HEAD] 字节是那一条的编号，大端）；[buffers] 为假 ⇒ 这台 WebView 过不了 ArrayBuffer，
 * 字节改走 [text] 的 base64 那一形（`{t:"b"}`）。base64 那一形是给旧 WebView 的退路，删于 6.0.0（那一版起只认过得了 ArrayBuffer 的）。
 */
interface PagePort {
    val buffers: Boolean

    fun text(s: String)

    fun bytes(b: ByteArray)
}

/** 画面那一块：页里一个 noVNC 的 `RFB` 接一条流。 */
interface Pictures {
    /** 开一块（[id] 一条流一个）；流晚一步才有，经 [tapped] 交。 */
    fun open(
        id: Int,
        viewOnly: Boolean,
        events: PictureEvents,
    )

    /** 流开好了（核心回了那一端），或开不成（`null`，那一句是 [said]）。 */
    fun tapped(
        id: Int,
        tap: ScreenTap?,
        said: String?,
    )

    /** 核心给了额度：头一回 ＝ 开成了（交页一声），排着的照额度写出去。 */
    fun credited(id: Int)

    /** 核心交来一段。 */
    fun received(
        id: Int,
        bytes: ByteArray,
    )

    /** 核心说流结束了（为空 ＝ 好好关了，否则是那一句）。 */
    fun streamEnded(
        id: Int,
        said: String?,
    )

    fun viewOnly(
        id: Int,
        on: Boolean,
    )

    /** 收掉：关流、页里那一块拆掉。 */
    fun drop(id: Int)
}

/** 一块画面的两声：连上（noVNC 握手完）· 断了（noVNC 断开 · 页没了）。 */
interface PictureEvents {
    fun connected()

    fun ended()
}

/**
 * Kotlin 这一头的桥（同桌面 `rfb-channel.ts` 的做法，换成页 ⇄ 核心流）：每一块一条流 ⇄ 页里一个 `RfbPipe`。
 * - 页往下写的字节交流（[ScreenTap.write]，额度内才写得进）：写不进的照序排着，核心给了额度再写；一段过长先切成 [UP_PIECE]。
 * - 流里来的交页，交到页手上（页接上了 · 流交到了）才还额度；页还没接上 ⇒ 不还，核心那一侧照额度停下等。
 * - 往页去的一律在锁里照序交（[PagePort] 只往页的线程上排、不阻塞）：页还没接上（WebView 在载）⇒ 照序攒着，接上那一下先说用哪一形、再一起交。
 * - 页没了 ⇒ 每一块都算断了、流关（带 hold 的那条随之交回）；页先说关、流晚一步才交到 ⇒ 交到当场关。
 * 线程：核心的回调在核心的工作线程上，页的在主线程上 ⇒ 一把锁；往核心说的（还额度 · 关）都在锁外。
 */
class RfbBridge : Pictures {
    private class Pipe(
        val events: PictureEvents,
    ) {
        var tap: ScreenTap? = null
        var opened = false
        var over = false

        /** 页先说了关、流还没交到。 */
        var closing = false

        /** 交给了页、还没还的额度（流没交到 · 页没接上时攒着）。 */
        var owed = 0
        val up = ArrayDeque<ByteArray>()
    }

    private val pipes = HashMap<Int, Pipe>()
    private var page: PagePort? = null

    /** 页还没接上时往页去的（接上那一下照序交）。 */
    private val later = ArrayList<(PagePort) -> Unit>()

    /** 页接上了（WebView 载好、口交过去了）：先告诉页字节走哪一形，再交攒着的、还攒着的额度。 */
    fun attach(p: PagePort) {
        val back =
            synchronized(this) {
                page = p
                p.text(line("hello", 0, "buffers" to p.buffers))
                later.forEach { it(p) }
                later.clear()
                settle()
            }
        back.forEach { (tap, n) -> tap.consumed(n) }
    }

    /** 页没了（WebView 拆了 · 渲染进程没了）：每一块都算断了，流关。 */
    fun detach() {
        val gone =
            synchronized(this) {
                page = null
                later.clear()
                pipes.values.filter { !it.over }.onEach { it.over = true }
            }
        gone.forEach {
            it.tap?.close()
            it.events.ended()
        }
    }

    /** 流交到了、页也接上了的那几块：攒着的额度一起还（锁里调，锁外还）。 */
    private fun settle(): List<Pair<ScreenTap, Int>> =
        if (page == null) {
            emptyList()
        } else {
            pipes.values.mapNotNull { p ->
                val tap = p.tap
                if (tap == null || p.over || p.owed == 0) null else (tap to p.owed).also { p.owed = 0 }
            }
        }

    override fun open(
        id: Int,
        viewOnly: Boolean,
        events: PictureEvents,
    ) {
        synchronized(this) { pipes[id] = Pipe(events) }
        say("open", id, "view" to viewOnly)
    }

    override fun tapped(
        id: Int,
        tap: ScreenTap?,
        said: String?,
    ) {
        if (tap == null) return streamEnded(id, said)
        val back =
            synchronized(this) {
                val p = pipes[id]?.takeUnless { it.over || it.closing }
                if (p == null) {
                    null
                } else {
                    p.tap = tap
                    drain(p)
                    settle()
                }
            }
        if (back == null) tap.close() else back.forEach { (t, n) -> t.consumed(n) }
    }

    override fun credited(id: Int) {
        val first =
            synchronized(this) {
                val p = pipes[id]?.takeUnless { it.over } ?: return
                drain(p)
                (!p.opened).also { p.opened = true }
            }
        if (first) say("up", id)
    }

    override fun received(
        id: Int,
        bytes: ByteArray,
    ) {
        val back =
            synchronized(this) {
                val p = pipes[id]?.takeUnless { it.over } ?: return
                toPage { pg ->
                    if (pg.buffers) pg.bytes(framed(id, bytes)) else pg.text(line("b", id, "b" to Base64.getEncoder().encodeToString(bytes)))
                }
                p.owed += bytes.size
                settle()
            }
        back.forEach { (t, n) -> t.consumed(n) }
    }

    override fun streamEnded(
        id: Int,
        said: String?,
    ) {
        synchronized(this) { pipes[id]?.takeUnless { it.over } } ?: return
        say("end", id, "said" to said)
    }

    override fun viewOnly(
        id: Int,
        on: Boolean,
    ) = say("view", id, "on" to on)

    override fun drop(id: Int) {
        val p = synchronized(this) { pipes.remove(id)?.also { it.over = true } } ?: return
        p.tap?.close()
        say("drop", id)
    }

    /** 页说的一句（JSON 字串）：连上 · 断了 · noVNC 关了那一条 · base64 那一形的字节。 */
    fun fromPage(text: String) {
        @Suppress("UNCHECKED_CAST")
        val m = RawJson.read(text) as? Map<String, Any?> ?: return
        val id = (m["id"] as? Number)?.toInt() ?: return
        when (m["t"]) {
            "connected" -> synchronized(this) { pipes[id]?.takeUnless { it.over } }?.events?.connected()
            "ended" -> ended(id)
            "close" ->
                synchronized(this) {
                    pipes[id]?.also { if (it.tap == null) it.closing = true }?.tap
                }?.close()
            "b" -> (m["b"] as? String)?.let { up(id, Base64.getDecoder().decode(it)) }
        }
    }

    /** 页交的带编号的一段字节（ArrayBuffer 那一形）。 */
    fun fromPage(framed: ByteArray) {
        if (framed.size < HEAD) return
        up(ByteBuffer.wrap(framed, 0, HEAD).int, framed.copyOfRange(HEAD, framed.size))
    }

    private fun ended(id: Int) {
        val p =
            synchronized(this) {
                pipes[id]?.takeUnless { it.over }?.also { it.over = true }
            } ?: return
        p.events.ended()
    }

    /** 页往下写的一段：切好、排上，照额度写出去。 */
    private fun up(
        id: Int,
        bytes: ByteArray,
    ) {
        synchronized(this) {
            val p = pipes[id]?.takeUnless { it.over } ?: return
            var at = 0
            while (at < bytes.size) {
                val end = minOf(bytes.size, at + UP_PIECE)
                p.up.addLast(bytes.copyOfRange(at, end))
                at = end
            }
            drain(p)
        }
    }

    /** 排着的照序写，写不进（额度不够 · 流还没交到）就停，等下一回额度。 */
    private fun drain(p: Pipe) {
        val tap = p.tap ?: return
        while (p.up.isNotEmpty() && tap.write(p.up.first())) p.up.removeFirst()
    }

    private fun say(
        t: String,
        id: Int,
        vararg more: Pair<String, Any?>,
    ) = toPage { it.text(line(t, id, *more)) }

    /** 往页去的一句：在锁里照序交（页还没接上 ⇒ 攒着）。 */
    private fun toPage(f: (PagePort) -> Unit) =
        synchronized(this) {
            val p = page
            if (p == null) later += f else f(p)
        }

    companion object {
        /** 带编号那一段的头（编号，大端 4 字节）。 */
        const val HEAD = 4

        /** 往核心写的一段的上限（核心那一侧每一向的空位是 64 KiB，一段比它小才写得进）。 */
        const val UP_PIECE = 16 * 1024

        /** 编号 ＋ 那一段。 */
        fun framed(
            id: Int,
            bytes: ByteArray,
        ): ByteArray =
            ByteBuffer
                .allocate(HEAD + bytes.size)
                .putInt(id)
                .put(bytes)
                .array()

        private fun line(
            t: String,
            id: Int,
            vararg more: Pair<String, Any?>,
        ): String = RawJson.write(linkedMapOf<String, Any?>("t" to t, "id" to id).apply { putAll(more) })
    }
}
