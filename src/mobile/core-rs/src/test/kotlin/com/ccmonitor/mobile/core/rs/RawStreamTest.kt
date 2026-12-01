package com.ccmonitor.mobile.core.rs

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Kotlin 那一端的原样字节流（[RawStream]）只装运：额度内写、超了不写、读走才还额度、结束只交一次。
 * 核心那一侧换成一个记下每一下的假口（不加载 `.so`）；额度 · 字节 · 结束照核心交的顺序喂进来。
 */
class RawStreamTest {
    private class Port : StreamPort {
        val sent = mutableListOf<ByteArray>()
        val credits = mutableListOf<Long>()
        val shuts = mutableListOf<Boolean>()

        override fun bytes(
            handle: Long,
            bytes: ByteArray,
        ) {
            sent += bytes
        }

        override fun credit(
            handle: Long,
            more: Long,
        ) {
            credits += more
        }

        override fun shut(
            handle: Long,
            ok: Boolean,
        ) {
            shuts += ok
        }
    }

    private class Seen {
        val bytes = mutableListOf<ByteArray>()
        val ends = mutableListOf<String?>()
    }

    private fun stream(
        port: Port,
        seen: Seen,
    ) = RawStream(7, port, { seen.bytes += it }, { seen.ends += it })

    @Test
    fun `额度内写得进，超了不写、一个字节都不交`() {
        val port = Port()
        val s = stream(port, Seen())
        assertFalse("还没给额度就写进去了", s.write(byteArrayOf(1)))
        s.credited(3)
        assertTrue(s.write(byteArrayOf(1, 2)))
        assertFalse("只剩 1 字节额度，写 2 字节进去了", s.write(byteArrayOf(3, 4)))
        assertTrue(s.write(byteArrayOf(3)))
        assertEquals(listOf(listOf<Byte>(1, 2), listOf<Byte>(3)), port.sent.map { it.toList() })
    }

    @Test
    fun `收到的原样交出，读走多少才还多少额度`() {
        val port = Port()
        val seen = Seen()
        val s = stream(port, seen)
        s.received(byteArrayOf(9, 8, 7))
        assertArrayEquals(byteArrayOf(9, 8, 7), seen.bytes.single())
        assertTrue("没读走就还了额度", port.credits.isEmpty())
        s.consumed(3)
        assertEquals(listOf(3L), port.credits)
        s.consumed(0)
        assertEquals(listOf(3L), port.credits)
    }

    @Test
    fun `结束只交一次，之后写不进、不还额度`() {
        val port = Port()
        val seen = Seen()
        val s = stream(port, seen)
        s.credited(10)
        s.ended("那台断了")
        s.ended(null)
        assertEquals(listOf<String?>("那台断了"), seen.ends)
        assertFalse(s.write(byteArrayOf(1)))
        s.consumed(5)
        assertTrue(port.credits.isEmpty())
        s.close()
        assertTrue("核心那一侧已经关了，不再说关", port.shuts.isEmpty())
    }

    @Test
    fun `自己关只说一次，之后核心再交的结束不往外交`() {
        val port = Port()
        val seen = Seen()
        val s = stream(port, seen)
        s.close()
        s.close()
        assertEquals(listOf(true), port.shuts)
        s.ended(null)
        assertTrue(seen.ends.isEmpty())
    }

    @Test
    fun `只往这边送的那一种：交出去当场还同样多的额度，不然大于额度的一份会卡住`() {
        val port = Port()
        val seen = Seen()
        val s = RawStream(7, port, { seen.bytes += it }, { seen.ends += it }, giveBack = true)
        s.received(ByteArray(5))
        s.received(ByteArray(3))
        assertEquals(listOf(5L, 3L), port.credits)
        assertEquals(2, seen.bytes.size)
    }
}
