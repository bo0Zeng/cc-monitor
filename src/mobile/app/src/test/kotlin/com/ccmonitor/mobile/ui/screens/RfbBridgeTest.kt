package com.ccmonitor.mobile.ui.screens

import com.ccmonitor.mobile.core.claude.link.RawJson
import com.ccmonitor.mobile.core.claude.link.ScreenTap
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Base64

/**
 * 页 ⇄ 核心流那一座桥：页换成记账的（字串 · 带编号的字节），流换成记账的（额度内才写得进）。
 */
class RfbBridgeTest {
    private class Page(
        override val buffers: Boolean = true,
    ) : PagePort {
        val texts = mutableListOf<Map<*, *>>()
        val frames = mutableListOf<ByteArray>()

        override fun text(s: String) {
            texts += RawJson.read(s) as Map<*, *>
        }

        override fun bytes(b: ByteArray) {
            frames += b
        }

        fun kinds() = texts.map { it["t"] }
    }

    private class Tap(
        var credit: Int = 0,
    ) : ScreenTap {
        val written = mutableListOf<ByteArray>()
        var consumed = 0
        var closed = 0

        override fun write(piece: ByteArray): Boolean {
            if (piece.size > credit) return false
            credit -= piece.size
            written += piece
            return true
        }

        override fun consumed(n: Int) {
            consumed += n
        }

        override fun close() {
            closed++
        }
    }

    private class Events : PictureEvents {
        var connected = 0
        var ended = 0

        override fun connected() {
            connected++
        }

        override fun ended() {
            ended++
        }
    }

    private fun framed(
        id: Int,
        s: String,
    ) = RfbBridge.framed(id, s.toByteArray())

    @Test
    fun `页还没接上时说的照序攒着，接上那一下先说用哪一形再交`() {
        val b = RfbBridge()
        b.open(1, true, Events())
        b.credited(1)
        val page = Page()
        b.attach(page)
        assertEquals(listOf("hello", "open", "up"), page.kinds())
        assertEquals(true, page.texts[0]["buffers"])
        assertEquals(true, page.texts[1]["view"])
    }

    @Test
    fun `页写的字节照额度写进流，写不进的排着、额度到了按序再写`() {
        val b = RfbBridge()
        val page = Page().also(b::attach)
        b.open(1, false, Events())
        val tap = Tap(credit = 3)
        b.tapped(1, tap, null)
        b.fromPage(framed(1, "abc"))
        b.fromPage(framed(1, "defg"))
        assertEquals(listOf("abc"), tap.written.map { String(it) })
        tap.credit = 10
        b.credited(1)
        assertEquals(listOf("abc", "defg"), tap.written.map { String(it) })
        assertTrue(page.kinds().contains("up"))
    }

    @Test
    fun `一段过长先切开再写`() {
        val b = RfbBridge()
        b.attach(Page())
        b.open(1, false, Events())
        val tap = Tap(credit = Int.MAX_VALUE)
        b.tapped(1, tap, null)
        b.fromPage(RfbBridge.framed(1, ByteArray(RfbBridge.UP_PIECE * 2 + 1)))
        assertEquals(listOf(RfbBridge.UP_PIECE, RfbBridge.UP_PIECE, 1), tap.written.map { it.size })
    }

    @Test
    fun `流里来的带编号交页，交完还额度；流交到之前就到的，交到时一起还`() {
        val b = RfbBridge()
        val page = Page().also(b::attach)
        b.open(7, true, Events())
        b.received(7, "RFB".toByteArray())
        val tap = Tap()
        b.tapped(7, tap, null)
        assertEquals("先到的 3 字节交到时一起还", 3, tap.consumed)
        b.received(7, "xy".toByteArray())
        assertEquals(5, tap.consumed)
        assertArrayEquals(framed(7, "RFB"), page.frames[0])
        assertArrayEquals(framed(7, "xy"), page.frames[1])
    }

    @Test
    fun `过不了 ArrayBuffer 的页：字节两向走 base64 那一形`() {
        val b = RfbBridge()
        val page = Page(buffers = false).also(b::attach)
        b.open(2, true, Events())
        val tap = Tap(credit = 100)
        b.tapped(2, tap, null)
        b.received(2, "hi".toByteArray())
        val down = page.texts.last()
        assertEquals("b", down["t"])
        assertEquals("hi", String(Base64.getDecoder().decode(down["b"] as String)))
        b.fromPage(RawJson.write(mapOf("t" to "b", "id" to 2, "b" to Base64.getEncoder().encodeToString("up".toByteArray()))))
        assertEquals(listOf("up"), tap.written.map { String(it) })
    }

    @Test
    fun `流结束那一句交页；页说断了只叫一回；收掉关流`() {
        val b = RfbBridge()
        val page = Page().also(b::attach)
        val ev = Events()
        b.open(3, true, ev)
        val tap = Tap()
        b.tapped(3, tap, null)
        b.fromPage(RawJson.write(mapOf("t" to "connected", "id" to 3)))
        b.streamEnded(3, "屏 s1 不存在")
        assertEquals("屏 s1 不存在", page.texts.last { it["t"] == "end" }["said"])
        b.fromPage(RawJson.write(mapOf("t" to "ended", "id" to 3)))
        b.fromPage(RawJson.write(mapOf("t" to "ended", "id" to 3)))
        assertEquals(1, ev.connected)
        assertEquals(1, ev.ended)
        b.drop(3)
        assertEquals(1, tap.closed)
        assertEquals("drop", page.kinds().last())
    }

    @Test
    fun `开不成：那一句交页；收掉之后才交到的流当场关`() {
        val b = RfbBridge()
        val page = Page().also(b::attach)
        b.open(4, false, Events())
        b.tapped(4, null, "链路已断")
        assertEquals("链路已断", page.texts.last()["said"])
        b.open(5, false, Events())
        b.drop(5)
        val late = Tap()
        b.tapped(5, late, null)
        assertEquals(1, late.closed)
    }

    @Test
    fun `页没了：每一块都算断了、流关（带 hold 的随之交回）`() {
        val b = RfbBridge()
        b.attach(Page())
        val ev = Events()
        b.open(6, false, ev)
        val tap = Tap()
        b.tapped(6, tap, null)
        b.detach()
        assertEquals(1, ev.ended)
        assertEquals(1, tap.closed)
    }

    @Test
    fun `页还没接上：流里来的照序攒着、不还额度；接上那一下先 hello 再交、再还`() {
        val b = RfbBridge()
        b.open(8, true, Events())
        val tap = Tap()
        b.tapped(8, tap, null)
        b.credited(8)
        b.received(8, "RFB".toByteArray())
        assertEquals("页没接上不还额度", 0, tap.consumed)
        val page = Page()
        b.attach(page)
        assertEquals(listOf("hello", "open", "up"), page.kinds())
        assertArrayEquals(framed(8, "RFB"), page.frames.single())
        assertEquals(3, tap.consumed)
    }

    @Test
    fun `页先说关、流晚一步才交到：交到当场关`() {
        val b = RfbBridge()
        b.attach(Page())
        b.open(9, false, Events())
        b.fromPage(RawJson.write(mapOf("t" to "close", "id" to 9)))
        val late = Tap()
        b.tapped(9, late, null)
        assertEquals(1, late.closed)
    }
}
