package com.ccmonitor.mobile.link

import com.ccmonitor.mobile.cache.Pending
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.data.db.PendingOutcome
import com.ccmonitor.mobile.core.wire.gen.Failed
import com.ccmonitor.mobile.core.wire.gen.OutboxDue
import com.ccmonitor.mobile.core.wire.gen.OutboxItem
import com.ccmonitor.mobile.core.wire.gen.Rewind
import com.ccmonitor.mobile.core.wire.gen.RewindHow
import com.ccmonitor.mobile.core.wire.gen.RewindWhen
import com.ccmonitor.mobile.core.wire.gen.SEEN_KEEP_MS
import com.ccmonitor.mobile.ui.sessions.record.EditDraft
import com.ccmonitor.mobile.ui.sessions.record.EditDrafts
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink
import com.ccmonitor.mobile.ui.sessions.record.linkConnecting
import com.ccmonitor.mobile.ui.sessions.record.linkUp
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 待发重交挂在「那台接上」那一下，不挂在「打开那条会话」上：被杀重开后没打开的会话里的待发，那台一接上就照原编号重交
 * （屏上写着「发送中」就得真在送；那台按编号去重，多交不会多送）。夹具只造结构（编号 · 占位句子）。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class PendingResendTest {
    /** 一台落盘的待发替身：该再交的那几句 · 记回去的结局。 */
    private class Box(
        var rows: List<Pending>,
    ) : HostOutbox {
        val settled = mutableMapOf<String, String>()

        /** 记回去的那台拒时那一句（拒了才有）。 */
        val refusedSaid = mutableMapOf<String, String?>()

        override suspend fun due() = rows.filter { it.id !in settled && it.sid != null && (it.outcome == PendingOutcome.PENDING || it.outcome == PendingOutcome.UNSURE) }

        override suspend fun settle(
            id: String,
            outcome: String,
            attempts: Int,
            refusedSaid: String?,
        ) {
            settled[id] = outcome
            this.refusedSaid[id] = refusedSaid
        }

        override fun attachments(id: String) = if (id == "p2") listOf("att-1") else emptyList()

        /** 编辑草稿里该重交的那几句 · 回执到了记下的（会话 to 待发编号）。 */
        var edits: List<OutboxItem> = emptyList()
        val landed = mutableListOf<Pair<String, String>>()

        override suspend fun sentEdits() = edits

        override suspend fun editLanded(
            sid: String,
            id: String,
        ) {
            landed += sid to id
        }

        /** 编辑那一句被拒时记下的（会话 · 待发编号 · 那台那一句）。 */
        val refusedEdits = mutableListOf<Triple<String, String, String>>()

        override suspend fun editRefused(
            sid: String,
            id: String,
            said: String,
        ) {
            refusedEdits += Triple(sid, id, said)
        }

        override suspend fun editUnclear(
            sid: String,
            id: String,
        ) = Unit
    }

    private val receipt = Reply.Ok(mapOf("outcome" to "queued", "seq" to 1L, "said" to "q-1"))

    /** 编辑草稿里确认过的一句，摆成核心那一句（交过、没撤着、没拒过）。 */
    private fun edit(
        sid: String,
        id: String,
        text: String,
        rewind: Rewind,
    ) = OutboxItem(id, sid, text, rewind, null, null, withdrawing = false, unclear = false, handed = true, opening = false, flying = false, asking = false)

    @Test
    fun `两条会话各有一条待发、哪条都没打开、那台接上 ⇒ 两条都照原编号重交、回执记回去`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") receipt else Reply.LinkDown }
            val box =
                Box(
                    listOf(
                        Pending("p1", "s1", "t-1", PendingOutcome.PENDING, 1),
                        Pending("p2", "s2", "t-2", PendingOutcome.UNSURE, 1),
                        Pending("p3", "s3", "t-3", PendingOutcome.REFUSED, 1),
                        Pending("p4", null, "t-4", PendingOutcome.PENDING, 1),
                    ),
                )
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope)
            runCurrent()
            assertEquals("还没接上 ⇒ 不交", 0, link.calls("session-queue-put").size)
            link.state.value = linkUp()
            runCurrent()
            val puts = link.calls("session-queue-put")
            assertEquals(listOf("p1" to "s1", "p2" to "s2"), puts.map { it?.get("id") to it?.get("sid") })
            assertEquals("随带的附件照带", listOf("att-1"), puts[1]?.get("attachments"))
            assertEquals(mapOf("p1" to PendingOutcome.DELIVERED, "p2" to PendingOutcome.DELIVERED), box.settled)
            assertEquals("收了的不带拒时那一句", mapOf("p1" to null, "p2" to null), box.refusedSaid)
        }

    @Test
    fun `那台拒了 ⇒ 记成没送到（连那台那一句）、不再交；没回执（断着 · 期限到）⇒ 留着等下一回接上`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            val replies = ArrayDeque(listOf<Reply>(Reply.Failed(Failed("too_long", "s-refused", "")), Reply.TimedOut("t-said", "")))
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") replies.removeFirst() else Reply.LinkDown }
            val box = Box(listOf(Pending("p1", "s1", "t-1", PendingOutcome.PENDING, 1), Pending("p2", "s2", "t-2", PendingOutcome.PENDING, 1)))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope)
            link.state.value = linkUp()
            runCurrent()
            assertEquals(mapOf("p1" to PendingOutcome.REFUSED), box.settled)
            assertEquals("★ 拒了 ⇒ 那台那一句同一下记回去（重开照它画）", mapOf("p1" to "s-refused"), box.refusedSaid)
        }

    @Test
    fun `★ 挂过 SEEN_KEEP_MS 的待发 ⇒ 那台接上不照原编号重交、结局不动；没挂过的照交`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") receipt else Reply.LinkDown }
            val now = System.currentTimeMillis()
            val box =
                Box(
                    listOf(
                        Pending("p-old", "s1", "t-1", PendingOutcome.PENDING, 1, mintedAt = now - SEEN_KEEP_MS - 1),
                        Pending("p-new", "s2", "t-2", PendingOutcome.PENDING, 1, mintedAt = now - SEEN_KEEP_MS + 3_600_000),
                    ),
                )
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope)
            link.state.value = linkUp()
            runCurrent()
            assertEquals(listOf("p-new"), link.calls("session-queue-put").map { it?.get("id") })
            assertEquals("挂过寿命的结局不动（留着照说不清画）", mapOf("p-new" to PendingOutcome.DELIVERED), box.settled)
        }

    @Test
    fun `那条会话开着 ⇒ 它的待发归它自己交，这里不交；没开的照交`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") receipt else Reply.LinkDown }
            val box = Box(listOf(Pending("p1", "s1", "t-1", PendingOutcome.PENDING, 1), Pending("p2", "s2", "t-2", PendingOutcome.PENDING, 1)))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope) { setOf("s1") }
            link.state.value = linkUp()
            runCurrent()
            assertEquals(listOf("p2"), link.calls("session-queue-put").map { it?.get("id") })
            assertEquals(mapOf("p2" to PendingOutcome.DELIVERED), box.settled)
        }

    @Test
    fun `★ 编辑已发那一句没回执、那条会话没开，那台接上 ⇒ 带 rewind 照原编号交，回执到了编辑草稿删掉那一句；开着的会话不交`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") receipt else Reply.LinkDown }
            val box = Box(emptyList())
            box.edits =
                listOf(
                    edit("s1", "e1", "t-edited", Rewind("u2", RewindHow.CONVERSATION, RewindWhen.AFTER_TURN)),
                    edit("s2", "e2", "t-open", Rewind("u9", RewindHow.CONVERSATION, RewindWhen.AFTER_TURN)),
                )
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope) { setOf("s2") }
            link.state.value = linkUp()
            runCurrent()
            val put = link.calls("session-queue-put").single()!!
            assertEquals("e1" to "s1", put["id"] to put["sid"])
            assertEquals("t-edited", put["text"])
            assertEquals(mapOf("to" to "u2", "how" to "conversation", "when" to "after_turn"), put["rewind"])
            assertEquals("按待发编号删", listOf("s1" to "e1"), box.landed)
        }

    @Test
    fun `编辑那一句交出去、回执回来之前那条会话开了 ⇒ 草稿归它的会话管，这里不删；交之前就开了 ⇒ 不交`() =
        runTest {
            val opened = mutableSetOf<String>()
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            link.answer = { cmd, args ->
                if (cmd == "session-queue-put") {
                    // 交 s1 那一句的途中 s1 与 s2 都开了。
                    if (args?.get("sid") == "s1") opened += listOf("s1", "s2")
                    receipt
                } else {
                    Reply.LinkDown
                }
            }
            val box = Box(emptyList())
            val r = Rewind("u2", RewindHow.CONVERSATION, RewindWhen.AFTER_TURN)
            box.edits = listOf(edit("s1", "e1", "a", r), edit("s2", "e2", "b", r))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope) { opened.toSet() }
            link.state.value = linkUp()
            runCurrent()
            assertEquals(listOf("e1"), link.calls("session-queue-put").map { it?.get("id") })
            assertEquals(emptyList<Pair<String, String>>(), box.landed)
        }

    @Test
    fun `★ 编辑那一句那台拒了 ⇒ 那一句记成被拒连那台那一句；没回执 ⇒ 草稿不动`() =
        runTest {
            val link = FakeCoreLink().apply { state.value = linkConnecting() }
            val replies = ArrayDeque(listOf<Reply>(Reply.Failed(Failed("too_long", "s-refused", "")), Reply.TimedOut("t-said", "")))
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") replies.removeFirst() else Reply.LinkDown }
            val box = Box(emptyList())
            val r = Rewind("u2", RewindHow.CONVERSATION, RewindWhen.AFTER_TURN)
            box.edits = listOf(edit("s1", "e1", "a", r), edit("s2", "e2", "b", r))
            PendingResend(MutableStateFlow(mapOf<String, CoreLink>("h" to link)), { box }, backgroundScope)
            link.state.value = linkUp()
            runCurrent()
            assertEquals(2, link.calls("session-queue-put").size)
            assertEquals(emptyList<Pair<String, String>>(), box.landed)
            assertEquals(listOf(Triple("s1", "e1", "s-refused")), box.refusedEdits)
        }

    @Test
    fun `编辑草稿那一格解出确认过的那几句（撤着 · 拒过照带上），接上只重交核心说重交的；格名认得出会话`() {
        val cell =
            EditDrafts.encode(
                listOf(
                    EditDraft("u1", "只改了字"),
                    EditDraft("u2", "确认过", EditDraft.Sent("e2", RewindHow.CONVERSATION, RewindWhen.AFTER_TURN)),
                    EditDraft("u3", "撤着", EditDraft.Sent("e3", RewindHow.CONVERSATION, RewindWhen.AFTER_TURN, withdrawing = true)),
                    EditDraft("u4", "拒过", EditDraft.Sent("e4", RewindHow.CONVERSATION, RewindWhen.AFTER_TURN, refused = "s-refused")),
                ),
            )
        val r = { u: String -> Rewind(u, RewindHow.CONVERSATION, RewindWhen.AFTER_TURN) }
        val sent = EditDrafts.sent("s1", cell)
        assertEquals(
            listOf(
                edit("s1", "e2", "确认过", r("u2")),
                edit("s1", "e3", "撤着", r("u3")).copy(withdrawing = true),
                edit("s1", "e4", "拒过", r("u4")).copy(refused = "s-refused"),
            ),
            sent,
        )
        assertEquals(listOf(OutboxDue.RESEND, OutboxDue.ASK_WITHDRAW, OutboxDue.LEAVE), CoreOutbox.due(sent, 0))
        assertEquals("s1", EditDrafts.sidOf(EditDrafts.key("s1")))
        assertEquals("输入框那一格不是编辑草稿", null, EditDrafts.sidOf("s1"))
    }
}
