package com.ccmonitor.mobile.ui.sessions.record

import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.SessionWatch
import com.ccmonitor.mobile.core.claude.model.StreamItem
import com.ccmonitor.mobile.core.wire.gen.BranchRun
import com.ccmonitor.mobile.core.wire.gen.SessionBranch
import com.ccmonitor.mobile.ui.Faces
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink.Companion.human
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink.Companion.reply
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 聊天屏的回退框接线：记录路径知道了 ⇒ `history-branch` 照 `next` 一页页读完；流上这份记录的 `session_branch` 一帧换一截。
 * 框头是那台写好的 `said`，手机不分段、不数数；开合记在内存。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ChatBranchTest {
    private fun TestScope.existing(link: FakeCoreLink) = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope).also { it.open() }

    private fun row(
        end: Long,
        record: Map<String, Any?>,
    ) = mapOf("end" to end, "hash" to 0, "record" to record)

    private fun run(
        at: Int,
        n: Int,
        said: String,
    ) = mapOf("at" to at, "n" to n, "said" to said)

    /** 尾段 u1 · a1 · u2 · a2 · u3 · a3；a1 · u2 是一段回退掉的，a2 是另一段。清单分两页给。 */
    private fun link(): FakeCoreLink {
        val link = FakeCoreLink()
        link.report("s1", "/w", Faces.of("live-working-plain"))
        link.answer = { cmd, args ->
            when (cmd) {
                "history-tail" ->
                    Reply.Ok(
                        FakeCoreLink.tail(
                            600,
                            100,
                            6,
                            listOf(
                                row(150, human("u1", "问")),
                                row(200, reply("a1", "一")),
                                row(300, human("u2", "再问")),
                                row(400, reply("a2", "二")),
                                row(500, human("u3", "又问")),
                                row(600, reply("a3", "答")),
                            ),
                        ),
                    )
                "history-branch" ->
                    when (args?.get("from")) {
                        0L -> Reply.Ok(mapOf("off" to listOf("a1", "u2"), "runs" to listOf(run(0, 2, "已被 Esc 回退 · 消息 ×2")), "end" to 600, "next" to 2, "sum" to "s2"))
                        else -> Reply.Ok(mapOf("off" to listOf("a2"), "runs" to listOf(run(2, 1, "已被 Esc 回退 · 消息 ×1")), "end" to 600, "next" to null, "sum" to "s3"))
                    }
                else -> Reply.LinkDown
            }
        }
        return link
    }

    private fun ChatSession.shape() =
        state.value.stream.map {
            when (it) {
                is StreamItem.Card -> it.unit.key + (it.branch?.let { b -> "@$b" } ?: "")
                is StreamItem.Process -> it.key
                is StreamItem.Branch -> "[${it.said}${if (it.open) " open" else ""}]"
            }
        }

    @Test
    fun `冷读照 next 读完两页 ⇒ 两个框、框头是那两句，段里的卡收着`() =
        runTest {
            val link = link()
            val s = existing(link)
            runCurrent()
            assertEquals(listOf(0L, 2L), link.calls("history-branch").map { it?.get("from") })
            assertEquals(listOf("u1", "[已被 Esc 回退 · 消息 ×2]", "[已被 Esc 回退 · 消息 ×1]", "u3", "a3#0"), s.shape())
        }

    @Test
    fun `点开一个框 ⇒ 段里的卡接在框头后面、标着那一段；再点收起`() =
        runTest {
            val link = link()
            val s = existing(link)
            runCurrent()
            s.toggleBranch("a1")
            runCurrent()
            assertEquals(listOf("u1", "[已被 Esc 回退 · 消息 ×2 open]", "a1#0@a1", "u2@a1", "[已被 Esc 回退 · 消息 ×1]", "u3", "a3#0"), s.shape())
            s.toggleBranch("a1")
            runCurrent()
            assertEquals(listOf("u1", "[已被 Esc 回退 · 消息 ×2]", "[已被 Esc 回退 · 消息 ×1]", "u3", "a3#0"), s.shape())
        }

    @Test
    fun `流上一帧 at 落在第二段段首 ⇒ 第一段不动、只换第二段；别的记录的帧不收`() =
        runTest {
            val link = link()
            val s = existing(link)
            runCurrent()
            link.branch(SessionBranch("s1", "/p/other.jsonl", 0, emptyList(), emptyList(), "x"))
            link.branch(SessionBranch("s1", "/p/s1.jsonl", 2, listOf("a2", "u3"), listOf(BranchRun(2, 2, "已被 Esc 回退 · 消息 ×2 · 新")), "y"))
            runCurrent()
            assertEquals(listOf("u1", "[已被 Esc 回退 · 消息 ×2]", "[已被 Esc 回退 · 消息 ×2 · 新]", "a3#0"), s.shape())
        }

    @Test
    fun `冷读途中流上来的帧攒着，读完再照到达先后接上（不被冷读那一份盖掉）`() =
        runTest {
            val link = link()
            val page2 = CompletableDeferred<Unit>()
            val held = HeldPage(link, page2)
            val s = ChatSession(held, held, ChatTarget.Existing("s1"), "box", backgroundScope).also { it.open() }
            runCurrent()
            // 第二页还在读：流上先来一帧换第二段，再放第二页回来。
            link.branch(SessionBranch("s1", "/p/s1.jsonl", 2, listOf("a2", "u3"), listOf(BranchRun(2, 2, "已被 Esc 回退 · 消息 ×2 · 新")), "y"))
            runCurrent()
            page2.complete(Unit)
            runCurrent()
            assertEquals(listOf("u1", "[已被 Esc 回退 · 消息 ×2]", "[已被 Esc 回退 · 消息 ×2 · 新]", "a3#0"), s.shape())
        }

    @Test
    fun `冷读完交核心读到哪儿：那份记录 · 读到的总条数 · 最后一页的 sum`() =
        runTest {
            val link = link()
            existing(link)
            runCurrent()
            assertEquals(listOf(listOf<Any>("s1", "/p/s1.jsonl", 3L, "s3")), link.branchReads)
        }

    @Test
    fun `离开名单再拿到名单那一格 ⇒ 再冷读一遍、再交一次（核心离开名单那一下把那一格丢了）`() =
        runTest {
            val link = link()
            val s = existing(link)
            s.visible(true)
            runCurrent()
            val once = listOf<Any>("s1", "/p/s1.jsonl", 3L, "s3")
            assertEquals(listOf(once), link.branchReads)
            val pages = link.calls("history-branch").size
            s.visible(false)
            runCurrent()
            assertEquals("放手不读", listOf(once), link.branchReads)
            s.visible(true)
            runCurrent()
            assertEquals("再进名单 ⇒ 照初次再读一遍", 2 * pages, link.calls("history-branch").size)
            assertEquals(listOf(once, once), link.branchReads)
            assertEquals("框照旧", listOf("u1", "[已被 Esc 回退 · 消息 ×2]", "[已被 Esc 回退 · 消息 ×1]", "u3", "a3#0"), s.shape())
        }

    @Test
    fun `几页读的不是同一份（两页之间记录变了）⇒ 条数交 0，那台整份发`() =
        runTest {
            val link = link()
            val answer = link.answer
            link.answer = { cmd, args ->
                val r = answer(cmd, args)
                if (cmd == "history-branch" && args?.get("from") == 2L) Reply.Ok(((r as Reply.Ok).data as Map<*, *>) + ("end" to 700)) else r
            }
            existing(link)
            runCurrent()
            assertEquals(listOf(listOf<Any>("s1", "/p/s1.jsonl", 0L, "")), link.branchReads)
        }

    @Test
    fun `冷读有一页没问成 ⇒ 不交核心`() =
        runTest {
            val link = link()
            val answer = link.answer
            link.answer = { cmd, args -> if (cmd == "history-branch" && args?.get("from") == 2L) Reply.LinkDown else answer(cmd, args) }
            existing(link)
            runCurrent()
            assertEquals(emptyList<List<Any>>(), link.branchReads)
        }

    /** 替身外面套一层：冷读第二页那一问挂着，直到 [gate] 放行；别的照替身答。 */
    private class HeldPage(
        private val f: FakeCoreLink,
        private val gate: CompletableDeferred<Unit>,
    ) : CoreLink by f,
        SessionWatch by f {
        override suspend fun call(
            cmd: String,
            args: Map<String, Any?>?,
            withinMs: Long,
        ): Reply {
            if (cmd == "history-branch" && args?.get("from") == 2L) gate.await()
            return f.call(cmd, args, withinMs)
        }
    }
}
