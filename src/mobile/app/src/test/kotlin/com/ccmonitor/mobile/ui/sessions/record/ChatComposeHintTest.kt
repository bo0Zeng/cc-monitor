package com.ccmonitor.mobile.ui.sessions.record

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import com.ccmonitor.mobile.core.wire.gen.ComposeEnter
import com.ccmonitor.mobile.core.wire.gen.ComposeHint
import com.ccmonitor.mobile.core.wire.gen.ComposeRow
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 输入框的 `/` 补全列表与 ↑ 翻自己发过的（手机）：出不出 · 哪几行 · 填什么 · Enter 做什么全照那台 `compose-hint` 的回包，这里不判；
 * ↑ 翻的是那台那几轮开头那一句的原文（同电脑端）。夹具照回包的形状手写。
 */
class ChatComposeHintTest {
    private fun row(
        name: String,
        enter: ComposeEnter = ComposeEnter.SEND,
    ) = ComposeRow(name = name, text = "简介·$name", marks = emptyList(), hit = null, fill = "/$name ", enter = enter)

    private fun open(vararg rows: ComposeRow) = HintGot.Ok(ComposeHint(open = true, rows = rows.toList(), said = null))

    private val shut = HintGot.Ok(ComposeHint(open = false, rows = emptyList(), said = null))

    /** 一份假的那台：记下每一问，按次序答。 */
    private class Asks(
        vararg val answers: HintGot,
    ) {
        val asked = mutableListOf<Triple<String, Int, Boolean>>()

        suspend fun ask(
            text: String,
            cursor: Int,
            fresh: Boolean,
        ): HintGot {
            asked += Triple(text, cursor, fresh)
            return answers[minOf(asked.size - 1, answers.size - 1)]
        }
    }

    @Test
    fun `列表照回包画：open 就开、行照它；列表没开着那一问带 fresh，开着之后不带`() =
        runTest {
            val a = Asks(open(row("clear"), row("init")), open(row("init")))
            val h = ComposeHints(a::ask)
            h.update("/", 1)
            assertTrue(h.shown)
            assertEquals(listOf("clear", "init"), h.rows.map { it.name })
            assertEquals(0, h.sel)
            h.update("/i", 2)
            assertEquals(listOf("/" to 1 to true, "/i" to 2 to false), a.asked.map { it.first to it.second to it.third })
            assertEquals(listOf("init"), h.rows.map { it.name })
        }

    @Test
    fun `回包说收起 ⇒ 收起；没开着时问不成不出列表，开着时写那台那一句`() =
        runTest {
            val h = ComposeHints(Asks(shut).let { it::ask })
            h.update("说 /x", 4)
            assertFalse(h.shown)
            val down = ComposeHints(Asks(HintGot.Failed("那台·夹具·断着")).let { it::ask })
            down.update("/c", 2)
            assertFalse("没开着的那一问多半只是打字", down.shown)
            val later = ComposeHints(Asks(open(row("clear")), HintGot.Failed("那台·夹具·断着")).let { it::ask })
            later.update("/", 1)
            later.update("/c", 2)
            assertTrue(later.shown)
            assertEquals("那台·夹具·断着", later.said)
            assertTrue(later.rows.isEmpty())
        }

    @Test
    fun `只认最后一问：先问的后回不盖掉后问的`() =
        runTest {
            val slow = CompletableDeferred<HintGot>()
            var n = 0
            val h =
                ComposeHints { _, _, _ ->
                    if (n++ == 0) slow.await() else open(row("init"))
                }
            val first = async { h.update("/", 1) }
            testScheduler.runCurrent()
            h.update("/i", 2)
            slow.complete(open(row("clear"), row("compact")))
            first.await()
            assertEquals(listOf("init"), h.rows.map { it.name })
        }

    @Test
    fun `上下选 · 选中那一行；Tab 只填 · Enter 照那一行的 enter；取了就收起`() =
        runTest {
            val h = ComposeHints(Asks(open(row("clear", ComposeEnter.CONFIRM), row("model", ComposeEnter.FILL), row("init"))).let { it::ask })
            h.update("/", 1)
            h.move(down = true)
            h.move(down = true)
            assertEquals(2, h.sel)
            h.move(down = true)
            assertEquals("到底再往下回到头一行", 0, h.sel)
            h.move(down = false)
            assertEquals(2, h.sel)
            val picked = h.take()!!
            assertEquals("init", picked.name)
            assertFalse(h.shown)
            assertEquals(ComposeEnter.FILL, pickedBy(picked, enter = false))
            assertEquals(ComposeEnter.SEND, pickedBy(picked, enter = true))
            assertEquals(ComposeEnter.CONFIRM, pickedBy(row("clear", ComposeEnter.CONFIRM), enter = true))
            assertEquals(ComposeEnter.FILL, pickedBy(row("model", ComposeEnter.FILL), enter = true))
        }

    @Test
    fun `没有行（读取中 · 无匹配）⇒ 取不到`() =
        runTest {
            val h = ComposeHints(Asks(HintGot.Ok(ComposeHint(open = true, rows = emptyList(), said = "无匹配·夹具"))).let { it::ask })
            h.update("/zz", 3)
            assertTrue(h.shown)
            assertEquals("无匹配·夹具", h.said)
            assertNull(h.take())
        }

    /** 那台那几轮开头那一句：下标 ⇒ 原文；`null` ＝ 不是人说的 · 取不回。 */
    private fun said(vararg texts: String?): SaidFlip {
        val t = texts.toList()
        return SaidFlip({ t.size }) { t[it] }
    }

    @Test
    fun `↑ 翻：上一句 · 再上一句（不是人说的跳过）· 到头停住 · ↓ 回来 · 翻到底回原草稿`() =
        runTest {
            val f = said("第一句", null, "第三句")
            assertEquals("第三句", f.flip(up = true, current = "草稿"))
            assertEquals("第一句", f.flip(up = true, current = "第三句"))
            assertNull("到头停住", f.flip(up = true, current = "第一句"))
            assertEquals("第三句", f.flip(up = false, current = "第一句"))
            assertEquals("翻到底回原草稿", "草稿", f.flip(up = false, current = "第三句"))
            assertFalse(f.flipping)
        }

    @Test
    fun `↑ 翻：改了字就脱离，↓ 不再回草稿`() =
        runTest {
            val f = said("第一句")
            assertEquals("第一句", f.flip(up = true, current = ""))
            f.edited("第一句改")
            assertFalse(f.flipping)
            assertNull(f.flip(up = false, current = "第一句改"))
        }

    @Test
    fun `↑ 归不归翻看：框空 · 光标在开头 ⇒ 归；有字且光标不在开头 ⇒ 归框；翻看着 ⇒ ↑↓ 都归`() {
        assertTrue(flipKey(up = true, value = TextFieldValue(""), flipping = false))
        assertTrue(flipKey(up = true, value = TextFieldValue("草稿", TextRange(0)), flipping = false))
        assertFalse(flipKey(up = true, value = TextFieldValue("草稿", TextRange(2)), flipping = false))
        assertFalse("没在翻 ⇒ ↓ 归框", flipKey(up = false, value = TextFieldValue(""), flipping = false))
        assertTrue(flipKey(up = false, value = TextFieldValue("第一句", TextRange(3)), flipping = true))
    }
}
