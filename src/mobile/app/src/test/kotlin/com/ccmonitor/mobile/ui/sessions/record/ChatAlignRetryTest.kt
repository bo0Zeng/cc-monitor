package com.ccmonitor.mobile.ui.sessions.record

import com.ccmonitor.mobile.cache.Anchor
import com.ccmonitor.mobile.cache.CachedRecords
import com.ccmonitor.mobile.cache.ChatCache
import com.ccmonitor.mobile.cache.RawPage
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.ui.Wires
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink.Companion.human
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink.Companion.reply
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 头一回没跟那台对齐上，之后照样对齐：找不到记录文件 ⇒ 等换了一条流再找；读尾段没成、流上来了行 ⇒ 退避着再读一次。
 * 不能停在缓存 · 空屏上、把流上来的行丢掉（机器条说通着，屏上却一直是旧的）。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ChatAlignRetryTest {
    private val file = FakeCoreLink.File(mutableListOf(human("u1", "你好")))

    private fun TestScope.open(link: FakeCoreLink) = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope).also { it.open() }

    private fun ChatSession.keys() = state.value.units.map { it.key }

    @Test
    fun `离线打开一条会话表里没有、也没缓存的 ⇒ 网回来（换了一条流）再找记录、读出正文`() =
        runTest {
            val link = FakeCoreLink() // 什么都答 LinkDown
            val s = open(link)
            runCurrent()
            assertTrue(s.keys().isEmpty())
            link.answer = { cmd, args ->
                if (cmd == "history-facts") Reply.Ok(Wires.facts("path" to "/p/s1.jsonl")) else file.answer(cmd, args) ?: Reply.LinkDown
            }
            link.epoch.value = 1
            runCurrent()
            assertEquals("网回来没再找记录", "/p/s1.jsonl", link.calls("history-tail").lastOrNull()?.get("path"))
            assertEquals(listOf("u1"), s.keys())
        }

    @Test
    fun `通着时头一回读尾段没成、流上来了行 ⇒ 退避之后再读一次、正文出来；退避期间不重复问`() =
        runTest {
            val link = FakeCoreLink()
            link.report("s1", "/w")
            var down = true
            link.answer = { cmd, args -> if (down && cmd == "history-tail") Reply.LinkDown else file.answer(cmd, args) ?: Reply.LinkDown }
            val s = open(link)
            runCurrent()
            assertEquals(1, link.calls("history-tail").size)
            assertTrue(s.keys().isEmpty())

            down = false
            file.records += reply("a1", "在")
            link.line("s1", 1, file.records[1], byteOffset = 20)
            runCurrent()
            link.from("s1", 2)
            runCurrent()
            assertEquals("退避期间又问了", 1, link.calls("history-tail").size)
            advanceTimeBy(FIRST_MS)
            runCurrent()
            assertEquals("流上来了行也没再读", 2, link.calls("history-tail").size)
            assertEquals(listOf("u1", "a1#0"), s.keys())

            // 对齐上之后照常往下接（按行接，不再整读）。
            file.records += human("u2", "再来")
            link.line("s1", 2, file.records[2], byteOffset = 30)
            runCurrent()
            assertEquals(2, link.calls("history-tail").size)
            assertEquals(listOf("u1", "a1#0", "u2"), s.keys())
        }

    @Test
    fun `再读也没成 ⇒ 下一回等得更久（翻倍），不一行一问`() =
        runTest {
            val link = FakeCoreLink()
            link.report("s1", "/w")
            link.answer = { cmd, args -> if (cmd == "history-tail") Reply.LinkDown else file.answer(cmd, args) ?: Reply.LinkDown }
            open(link)
            runCurrent()
            link.line("s1", 1, reply("a1", "在"), byteOffset = 20)
            advanceTimeBy(FIRST_MS)
            runCurrent()
            assertEquals(2, link.calls("history-tail").size)
            link.line("s1", 2, human("u2", "再来"), byteOffset = 30)
            advanceTimeBy(FIRST_MS)
            runCurrent()
            assertEquals("没翻倍", 2, link.calls("history-tail").size)
            advanceTimeBy(FIRST_MS)
            runCurrent()
            assertEquals(3, link.calls("history-tail").size)
        }

    /** 只有上次读到的那一页（u1）与续点的缓存；别的照不落盘。 */
    private fun seeded(): ChatCache =
        object : ChatCache by ChatCache.None {
            override suspend fun load(sid: String) =
                CachedRecords(
                    listOf(RawPage(0, 10, listOf(mapOf("end" to 10L, "hash" to 0L, "record" to human("u1", "你好"))))),
                    Anchor("/p/s1.jsonl", 10, 1, "f1"),
                )
        }

    @Test
    fun `★ 离线打开一条有缓存的、对齐没读成 ⇒ 标出正文是上次缓存的（不说上滑重试）；网回来对齐成了 ⇒ 不再标`() =
        runTest {
            val link = FakeCoreLink() // 什么都答 LinkDown
            val s = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope, cache = seeded()).also { it.open() }
            runCurrent()
            assertEquals(listOf("u1"), s.keys())
            assertTrue("正文只来自缓存", s.state.value.stale)
            val why = s.state.value.historyError
            assertNotNull("对齐没读成那一句", why)
            assertEquals(listOf(why, copyText("board.stale.line")), historyLines(s.state.value))

            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.epoch.value = 1
            runCurrent()
            assertFalse("对齐成了就不是上次缓存", s.state.value.stale)
        }

    @Test
    fun `★ 正文是缓存时从一处命中重读、命中那一页读到了 ⇒ 不再标上次缓存（后面那一问没成也不标）`() =
        runTest {
            val link = FakeCoreLink()
            val s = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope, cache = seeded()).also { it.open() }
            runCurrent()
            assertTrue(s.state.value.stale)
            link.answer = { cmd, args -> if (cmd == "history-tail") Reply.LinkDown else file.answer(cmd, args) ?: Reply.LinkDown }
            s.jump(0, null)
            runCurrent()
            assertEquals(listOf("u1"), s.keys())
            assertFalse("正文已换成那台读到的命中页", s.state.value.stale)
        }

    @Test
    fun `★ 正文是缓存时往上翻没读成 ⇒ 那一行照旧说上滑重试（再上滑真会再读）`() =
        runTest {
            val link = FakeCoreLink()
            val cache =
                object : ChatCache by ChatCache.None {
                    override suspend fun load(sid: String) =
                        CachedRecords(
                            listOf(RawPage(10, 20, listOf(mapOf("end" to 20L, "hash" to 1L, "record" to human("u2", "再来"))))),
                            Anchor("/p/s1.jsonl", 20, 2, "f1"),
                        )
                }
            val s = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope, cache = cache).also { it.open() }
            runCurrent()
            assertTrue(s.state.value.stale)
            s.loadOlder()
            runCurrent()
            val why = s.state.value.historyError
            assertNotNull(why)
            assertEquals(listOf(why, copyText("mobChat.history.retry")), historyLines(s.state.value))
        }

    @Test
    fun `已对齐过、往上翻没读成 ⇒ 照旧那一句 ＋ 上滑重试`() {
        assertEquals(listOf("w", copyText("mobChat.history.retry")), historyErrorLines("w", stale = false))
        assertEquals(listOf("w", copyText("board.stale.line")), historyErrorLines("w", stale = true))
    }

    private companion object {
        /** 头一回再读前等多久（[Aligning.FIRST_MS] 那一档：1 秒）。 */
        const val FIRST_MS = 1_000L
    }
}
