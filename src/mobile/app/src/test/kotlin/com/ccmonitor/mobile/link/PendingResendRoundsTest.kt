package com.ccmonitor.mobile.link

import com.ccmonitor.mobile.cache.Pending
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.data.db.PendingOutcome
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.OutboxItem
import com.ccmonitor.mobile.core.wire.gen.OutboxSettle
import com.ccmonitor.mobile.core.wire.gen.OutboxWhere
import com.ccmonitor.mobile.core.wire.gen.Rewind
import com.ccmonitor.mobile.core.wire.gen.RewindHow
import com.ccmonitor.mobile.core.wire.gen.RewindWhen
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink
import com.ccmonitor.mobile.ui.sessions.record.linkConnecting
import com.ccmonitor.mobile.ui.sessions.record.linkDown
import com.ccmonitor.mobile.ui.sessions.record.linkUp
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 待发重交的轮次：一轮跑着时那台断了又接上（换了一条流）⇒ 收尾再跑一轮，不吞这次接上；普通待发每句交之前重看开着的会话，
 * 回来时那条已开着 ⇒ 结局归它的会话记。夹具只造结构（编号 · 占位句子）。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class PendingResendRoundsTest {
    /** 一台落盘的待发替身：该再交的那几句 · 记回去的结局。 */
    private class Box(
        var rows: List<Pending>,
    ) : HostOutbox {
        val settled = mutableMapOf<String, String>()

        override suspend fun due() = rows.filter { it.id !in settled }

        override suspend fun settle(
            id: String,
            outcome: String,
            attempts: Int,
            refusedSaid: String?,
        ) {
            settled[id] = outcome
        }

        override fun attachments(id: String) = emptyList<String>()

        /** 编辑草稿里该重交的那几句，与记回去的结局（`<结局> <会话> <编号>`）。 */
        var edits = emptyList<OutboxItem>()
        val editEnds = mutableListOf<String>()

        override suspend fun sentEdits() = edits.filter { e -> editEnds.none { it.endsWith(" ${e.sid} ${e.id}") } }

        override suspend fun editLanded(
            sid: String,
            id: String,
        ) {
            editEnds += "landed $sid $id"
        }

        override suspend fun editRefused(
            sid: String,
            id: String,
            said: String,
        ) {
            editEnds += "refused $sid $id"
        }

        override suspend fun editUnclear(
            sid: String,
            id: String,
        ) {
            editEnds += "unclear $sid $id"
        }
    }

    private val receipt = Reply.Ok(mapOf("outcome" to "queued", "seq" to 1L, "said" to "q-1"))

    private fun pend(
        id: String,
        sid: String,
    ) = Pending(id, sid, "t-$id", PendingOutcome.PENDING, 1)

    /** 换了一条流的通着（第几条流 [epoch]）。 */
    private fun upAgain(epoch: Long) = linkUp().let { LinkLine.Up(epoch, it.machine) }

    @Test
    fun `★ 一轮重交挂着时那台断了又接上（换了一条流）⇒ 收尾再跑一轮，没交成的那句交出去`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            var first = true
            link.answer = { cmd, _ ->
                when {
                    cmd != "session-queue-put" -> Reply.LinkDown
                    first -> {
                        // 交着第一句时断了，紧接着换了一条流接上：这次接上不许被吞。
                        first = false
                        link.state.value = linkDown("d")
                        link.state.value = upAgain(1)
                        Reply.LinkDown
                    }
                    else -> receipt
                }
            }
            val box = Box(listOf(pend("p1", "s1")))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope)
            link.state.value = linkUp()
            runCurrent()
            assertEquals("再跑了一轮、照原编号又交一遍", listOf("p1", "p1"), link.calls("session-queue-put").map { it?.get("id") })
            assertEquals(mapOf("p1" to PendingOutcome.DELIVERED), box.settled)
        }

    @Test
    fun `★ 一圈里交到第二句之前点开了它那条会话 ⇒ 不交它（归那条会话交）`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            val open = mutableSetOf<String>()
            link.answer = { cmd, args ->
                if (cmd == "session-queue-put" && args?.get("id") == "p1") open += "s2"
                if (cmd == "session-queue-put") receipt else Reply.LinkDown
            }
            val box = Box(listOf(pend("p1", "s1"), pend("p2", "s2")))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope, open = { open.toSet() })
            link.state.value = linkUp()
            runCurrent()
            assertEquals(listOf("p1"), link.calls("session-queue-put").map { it?.get("id") })
            assertEquals(mapOf("p1" to PendingOutcome.DELIVERED), box.settled)
        }

    private val cut = Reply.Failed(Failed("cut", "s-cut", ""))

    private fun list(
        sent: List<String> = emptyList(),
        queued: List<String> = emptyList(),
    ) = Reply.Ok(
        mapOf(
            "items" to queued.map { mapOf("seq" to 1L, "id" to it, "end" to "phone", "text" to "t", "state" to "queued", "said" to "q") },
            "sent" to sent,
        ),
    )

    @Test
    fun `投一句照核心定结局：cut 才读那条会话的名单再交核心；别的不读；那一句在哪照回来时现看的交`() =
        runTest {
            val link = FakeCoreLink()
            val here = { OutboxWhere.HERE }
            link.answer = { cmd, _ -> if (cmd == "session-queue-read") list(sent = listOf("p1")) else Reply.LinkDown }
            assertEquals(OutboxSettle.Sent, putOnce(link, "h", "s1", "p1", cut, here))
            link.answer = { cmd, _ -> if (cmd == "session-queue-read") list(queued = listOf("p1")) else Reply.LinkDown }
            assertEquals(OutboxSettle.Land("q"), putOnce(link, "h", "s1", "p1", cut, here))
            link.answer = { cmd, _ -> if (cmd == "session-queue-read") list(sent = listOf("other")) else Reply.LinkDown }
            assertEquals(OutboxSettle.Unclear, putOnce(link, "h", "s1", "p1", cut, here))
            link.answer = { _, _ -> Reply.LinkDown }
            assertEquals(OutboxSettle.Keep(link.offline.value), putOnce(link, "h", "s1", "p1", cut, here))
            assertEquals("读的是那条会话的名单", listOf("s1", "s1", "s1", "s1"), link.calls("session-queue-read").map { it?.get("sid") })
            assertEquals(OutboxSettle.Refuse("s-full"), putOnce(link, "h", "s1", "p1", Reply.Failed(Failed("queue_full", "s-full", "")), here))
            assertEquals("别的结局不读名单", 4, link.calls("session-queue-read").size)
            assertEquals(OutboxSettle.Gone(receipt = false, announce = false), putOnce(link, "h", "s1", "p1", receipt) { OutboxWhere.RECALLED })
        }

    @Test
    fun `★ 重交那一句那台答 cut、名单里也没有 ⇒ 记说不清（不再交），不记成拒了`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") cut else list() }
            val box = Box(listOf(pend("p1", "s1")))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope)
            link.state.value = linkUp()
            runCurrent()
            assertEquals(mapOf("p1" to PendingOutcome.UNCLEAR), box.settled)
        }

    @Test
    fun `★ 重交编辑那一句那台答 cut、名单里也没有 ⇒ 编辑草稿记说不清，不记成拒了、不当回执到了`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") cut else list() }
            val box = Box(emptyList())
            box.edits = listOf(OutboxItem("e1", "s1", "t-e1", Rewind("u1", RewindHow.CONVERSATION, RewindWhen.NOW), null, null, false, false, true, false, false, false))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope)
            link.state.value = linkUp()
            runCurrent()
            assertEquals(listOf("unclear s1 e1"), box.editEnds)
        }

    @Test
    fun `★ 回执回来时那条会话已开着 ⇒ 结局这里不记（归它的会话记）`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            val open = mutableSetOf<String>()
            link.answer = { cmd, _ ->
                if (cmd == "session-queue-put") {
                    open += "s1"
                    receipt
                } else {
                    Reply.LinkDown
                }
            }
            val box = Box(listOf(pend("p1", "s1")))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope, open = { open.toSet() })
            link.state.value = linkUp()
            runCurrent()
            assertEquals(1, link.calls("session-queue-put").size)
            assertEquals(emptyMap<String, String>(), box.settled)
        }
}
