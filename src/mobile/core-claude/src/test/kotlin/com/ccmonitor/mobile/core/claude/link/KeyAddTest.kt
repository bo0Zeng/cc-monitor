package com.ccmonitor.mobile.core.claude.link

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** 推公钥的读口：回包两形都取那台写好的那一句；形状不对 ⇒ `null`（不拿空串顶）。夹具只造结构。 */
class KeyAddTest {
    @Test
    fun `并进去了 · 本来就在 ⇒ 照那台那一句`() {
        assertEquals("s-added", KeyAdd.of(mapOf("outcome" to "added", "said" to "s-added")))
        assertEquals("s-already", KeyAdd.of(mapOf("outcome" to "already", "said" to "s-already")))
    }

    @Test
    fun `缺那一句 · 结局认不出 · 不是一个对象 ⇒ null`() {
        assertNull(KeyAdd.of(mapOf("outcome" to "added")))
        assertNull(KeyAdd.of(mapOf("outcome" to "nope", "said" to "s")))
        assertNull(KeyAdd.of("s"))
        assertNull(KeyAdd.of(null))
    }

    @Test
    fun `入参只带那一行公钥`() {
        assertEquals(mapOf("key" to "k-line"), KeyAdd.args("k-line"))
    }
}
