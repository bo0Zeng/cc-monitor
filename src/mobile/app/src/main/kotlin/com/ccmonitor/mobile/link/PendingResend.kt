package com.ccmonitor.mobile.link

import com.ccmonitor.mobile.cache.LocalCache
import com.ccmonitor.mobile.cache.Pending
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.SessionQueuePut
import com.ccmonitor.mobile.core.claude.link.SessionQueueRead
import com.ccmonitor.mobile.core.data.db.PendingOutcome
import com.ccmonitor.mobile.core.rs.Core
import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.OutboxDown
import com.ccmonitor.mobile.core.wire.gen.OutboxDue
import com.ccmonitor.mobile.core.wire.gen.OutboxDueAsk
import com.ccmonitor.mobile.core.wire.gen.OutboxDues
import com.ccmonitor.mobile.core.wire.gen.OutboxEdits
import com.ccmonitor.mobile.core.wire.gen.OutboxEditsAsk
import com.ccmonitor.mobile.core.wire.gen.OutboxItem
import com.ccmonitor.mobile.core.wire.gen.OutboxPutReply
import com.ccmonitor.mobile.core.wire.gen.OutboxPutTry
import com.ccmonitor.mobile.core.wire.gen.OutboxRead
import com.ccmonitor.mobile.core.wire.gen.OutboxRow
import com.ccmonitor.mobile.core.wire.gen.OutboxRows
import com.ccmonitor.mobile.core.wire.gen.OutboxRowsAsk
import com.ccmonitor.mobile.core.wire.gen.OutboxSettle
import com.ccmonitor.mobile.core.wire.gen.OutboxSettleAsk
import com.ccmonitor.mobile.core.wire.gen.OutboxWhere
import com.ccmonitor.mobile.core.wire.gen.OutboxWithdraw
import com.ccmonitor.mobile.core.wire.gen.OutboxWithdrawAsk
import com.ccmonitor.mobile.core.wire.gen.OutboxWithdrawEnd
import com.ccmonitor.mobile.core.wire.gen.PUT_WAIT_MS
import com.ccmonitor.mobile.core.wire.gen.QueueCancelled
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.consumeEach
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.launch
import java.util.concurrent.ConcurrentHashMap

/**
 * 一台手上落盘的待发：该再交的那几句（有会话 · 还没回执 · 没被拒）· 交的结局记回去 · 那一句随带的附件编号；
 * 编辑已发、确认过还没回执的那几句（[sentEdits]，住编辑草稿，摆成核心那一句：撤着 · 拒过 · 说不清照记着的带上）·
 * 它回执到了（[editLanded]，从编辑草稿删掉那一句）。
 */
interface HostOutbox {
    suspend fun sentEdits(): List<OutboxItem>

    /** 编辑那一句（会话 [sid]、待发编号 [id]）回执到了。 */
    suspend fun editLanded(
        sid: String,
        id: String,
    )

    /** 编辑那一句（会话 [sid]、待发编号 [id]）那台拒了，[said] 是它那一句：记成被拒，以后不再交。 */
    suspend fun editRefused(
        sid: String,
        id: String,
        said: String,
    )

    /** 编辑那一句（会话 [sid]、待发编号 [id]）送没送进说不清（那台答 `cut`、名单里也没有）：记成说不清，以后不再交。 */
    suspend fun editUnclear(
        sid: String,
        id: String,
    )

    suspend fun due(): List<Pending>

    /** 记回交的结局；那台拒了 ⇒ [refusedSaid] 是它那一句（同一下落库），别的 ⇒ `null`。 */
    suspend fun settle(
        id: String,
        outcome: String,
        attempts: Int,
        refusedSaid: String?,
    )

    fun attachments(id: String): List<String>
}

/**
 * 生产上那一份：待发住本地库（[LocalCache.due]），附件编号照 [sentOf] 取（会话那一侧交进来：那台的附件目录）；
 * 编辑那几口（[edits] · [landed] …）也由会话那一侧交进来（编辑草稿的格式住那里）。
 */
fun hostOutbox(
    cache: LocalCache,
    hostId: String,
    sentOf: (id: String) -> List<String>,
    edits: suspend () -> List<OutboxItem>,
    landed: suspend (sid: String, id: String) -> Unit,
    refused: suspend (sid: String, id: String, said: String) -> Unit,
    unclear: suspend (sid: String, id: String) -> Unit,
): HostOutbox =
    object : HostOutbox {
        override suspend fun sentEdits() = edits()

        override suspend fun editLanded(
            sid: String,
            id: String,
        ) = landed(sid, id)

        override suspend fun editRefused(
            sid: String,
            id: String,
            said: String,
        ) = refused(sid, id, said)

        override suspend fun editUnclear(
            sid: String,
            id: String,
        ) = unclear(sid, id)

        override suspend fun due() = cache.due(hostId)

        override suspend fun settle(
            id: String,
            outcome: String,
            attempts: Int,
            refusedSaid: String?,
        ) = cache.settle(id, outcome, attempts, refusedSaid)

        override fun attachments(id: String) = sentOf(id)
    }

/** 待发表里的一句摆成核心那一句（落盘那几格；不在路上：重交那一圈只看落盘的）。 */
fun Pending.item(): OutboxItem =
    OutboxItem(
        id = id,
        sid = sid.orEmpty(),
        text = text,
        rewind = null,
        bornMs = mintedAt,
        refused = if (outcome == PendingOutcome.REFUSED) refusedSaid.orEmpty() else null,
        withdrawing = outcome == PendingOutcome.WITHDRAWING,
        unclear = outcome == PendingOutcome.UNCLEAR,
        handed = true,
        opening = false,
        flying = false,
        asking = false,
    )

/**
 * 待发重交挂在「那台接上」那一下（进程级一份）：起着的每条常驻流一接上，就把那台名下各会话还没回执的待发照原编号再交一遍，
 * 不等打开那条会话（被杀重开后没打开的会话里的待发也照样在送）。开着的那几条（[open]）归各自的会话交、改屏上那一排，这里跳过：同一个编号只一处交。
 * 哪几句重交照核心（[CoreOutbox.due] 说 `resend` 的；接着问撤的留给开屏那一处问），交的结局照核心（[putOnce]）：
 * 回执到了 ⇒ 记成已投；那台拒了 ⇒ 记成没送到、连那台那一句；说不清 ⇒ 记成说不清；没回执 ⇒ 留着等下一回接上。
 * 编辑已发的那几句（带 `rewind`，住编辑草稿）也在这一遍里照原编号带着 `rewind` 交（同桌面）：回执到了 ⇒ 从编辑草稿删掉那一句；
 * 拒了 ⇒ 那一句记成被拒、连那台那一句；说不清 ⇒ 记成说不清；没回执 ⇒ 草稿不动。
 */
class PendingResend(
    feeds: Flow<Map<String, CoreLink>>,
    private val outboxOf: (hostId: String) -> HostOutbox,
    private val scope: CoroutineScope,
    /** 此刻开着的那几条会话（`ChatController` 持着的）：它们的待发归各自的 `ChatSession` 交，这里不交。 */
    private val open: () -> Set<String> = { emptySet() },
) {
    private val jobs = ConcurrentHashMap<String, Job>()

    init {
        scope.launch {
            feeds.collect { now ->
                for ((id, link) in now) if (!jobs.containsKey(id)) jobs[id] = watch(id, link)
            }
        }
    }

    /**
     * 每接上一次（从没通到通 · 换了一条流：`Up.epoch` 变了）叫一声，叫声进一个合并的信箱、由另一个协程一轮一轮交：
     * 一轮跑着时又接上 ⇒ 信箱里记着一声，这一轮收尾再跑一轮（不靠流上的值，中间那次断被合并掉也不吞这次接上）。
     */
    private fun watch(
        id: String,
        link: CoreLink,
    ) = scope.launch {
        val kicks = Channel<Unit>(Channel.CONFLATED)
        launch { kicks.consumeEach { resend(id, link, outboxOf(id)) } }
        var last: Long? = null
        link.state.collect { s ->
            val epoch = (s as? LinkLine.Up)?.epoch
            if (epoch != null && epoch != last) kicks.trySend(Unit)
            last = epoch
        }
    }

    private suspend fun resend(
        host: String,
        link: CoreLink,
        box: HostOutbox,
    ) {
        val now = System.currentTimeMillis()
        val due = box.due()
        for (p in resends(due, due.map { it.item() }, now)) resendOne(host, link, box, p)
        resendEdits(host, link, box, now)
    }

    /** 交一句：交之前再看一眼开着的（上一句可能等了好一阵）；回来时那条已开着 ⇒ 结局归它的会话记（它照同一个编号再交），这里不写。 */
    private suspend fun resendOne(
        host: String,
        link: CoreLink,
        box: HostOutbox,
        p: Pending,
    ) {
        val sid = p.sid?.takeIf { it !in open() } ?: return
        val r = link.call(SessionQueuePut.COMMAND, SessionQueuePut.args(sid, p.id, p.text, box.attachments(p.id)), PUT_WAIT_MS)
        if (sid in open()) return
        when (val s = putOnce(link, host, sid, p.id, r) { OutboxWhere.HERE }) {
            is OutboxSettle.Land, OutboxSettle.Sent -> box.settle(p.id, PendingOutcome.DELIVERED, p.attempts, null)
            is OutboxSettle.Refuse -> box.settle(p.id, PendingOutcome.REFUSED, p.attempts, s.said)
            OutboxSettle.Unclear -> box.settle(p.id, PendingOutcome.UNCLEAR, p.attempts, null)
            is OutboxSettle.Keep, is OutboxSettle.Gone -> Unit
        }
    }

    private suspend fun resendEdits(
        host: String,
        link: CoreLink,
        box: HostOutbox,
        now: Long,
    ) {
        // 编辑那几句：每句交之前再看一眼开着的（上面那一圈可能等了好一阵）；回执回来时那条会话已开着 ⇒ 草稿归它的会话管（它照同一个编号再交、回执到了它自己删），这里不写。
        val edits = box.sentEdits()
        for (e in resends(edits, edits, now)) {
            if (e.sid in open()) continue
            val r = link.call(SessionQueuePut.COMMAND, SessionQueuePut.args(e.sid, e.id, e.text, rewind = e.rewind), PUT_WAIT_MS)
            if (e.sid !in open()) settleEdit(box, e, putOnce(link, host, e.sid, e.id, r) { OutboxWhere.HERE })
        }
    }

    /** 编辑那一句交的结局记回编辑草稿：回执到了 ⇒ 删；那台拒了 ⇒ 记成被拒；说不清 ⇒ 记成说不清（不再交，不记成拒了）；没回执 ⇒ 不动。 */
    private suspend fun settleEdit(
        box: HostOutbox,
        e: OutboxItem,
        s: OutboxSettle,
    ) = when (s) {
        is OutboxSettle.Land, OutboxSettle.Sent -> box.editLanded(e.sid, e.id)
        is OutboxSettle.Refuse -> box.editRefused(e.sid, e.id, s.said)
        OutboxSettle.Unclear -> box.editUnclear(e.sid, e.id)
        is OutboxSettle.Keep, is OutboxSettle.Gone -> Unit
    }

    /** [all] 里核心说接上该照原编号重交的那几句（[items] 是它们摆成核心那一句，一一对应）。 */
    private fun <T> resends(
        all: List<T>,
        items: List<OutboxItem>,
        now: Long,
    ): List<T> = all.zip(CoreOutbox.due(items, now)).filter { it.second == OutboxDue.RESEND }.map { it.first }
}

/** 撤 · 停 · 问退法 · 投一句遇 cut 读名单：等那台答复多久（投一句的期限是生成的契约常量 [PUT_WAIT_MS]）。 */
const val INPUT_MS = 20_000L

/**
 * 投一句（`session-queue-put`）的回包 [r] ⇒ 交一次的结局落到那一句上（`PendingResend` 两圈 · `ChatOutbox.put` 都照它）：码怎么归类、
 * `cut` 之后名单里有没有它怎么定、那一问回来时那一句已离开待发怎么办，都是核心那一份（[CoreOutbox]）；这里只问那台、交过去。
 * `cut` ⇒ 读那台 [sid] 那条会话的名单再交；[at] 在读完之后现看那一句在哪。
 */
suspend fun putOnce(
    link: CoreLink,
    machine: String,
    sid: String,
    id: String,
    r: Reply,
    at: () -> OutboxWhere,
): OutboxSettle {
    val tried = CoreOutbox.putTry(putReply(r, machine, link.offline.value))
    val read = if (tried == OutboxPutTry.Cut) readList(link, machine, sid) else null
    return CoreOutbox.settle(at(), tried, read, id)
}

/** 投一句的回包摆成核心那一形：回执带那台那一句；那台的码带它那一句；别的（断着 · 期限到了 · 回包读不出）带这一端那一句。 */
private fun putReply(
    r: Reply,
    machine: String,
    offline: String,
): OutboxPutReply {
    val put = (r as? Reply.Ok)?.let { SessionQueuePut.of(it.data) }
    return when {
        put != null -> OutboxPutReply.Receipt(put.said)
        r is Reply.Failed -> OutboxPutReply.Code(r.failure.code, r.failure.said)
        else -> OutboxPutReply.NoAnswer(r.said(machine, SessionQueuePut.COMMAND, offline))
    }
}

/** `cut` 之后读那台名单：读到 ⇒ 名单；读不成 ⇒ 那一问回来的那一句。 */
private suspend fun readList(
    link: CoreLink,
    machine: String,
    sid: String,
): OutboxRead {
    val r = link.call(SessionQueueRead.COMMAND, SessionQueueRead.args(sid), INPUT_MS)
    val q = (r as? Reply.Ok)?.let { SessionQueueRead.of(it.data) }
    return q?.let { OutboxRead.List(it) } ?: OutboxRead.Failed(r.said(machine, SessionQueueRead.COMMAND, link.offline.value))
}

/** 一问没答成（或答了解不出）那一句：解不出 ⇒ [unreadableReply]；别的照 [problem]。 */
fun Reply.said(
    machine: String,
    command: String,
    offline: String,
): String = if (this is Reply.Ok) unreadableReply(machine, command, data.toString()).text else problem(machine, command, offline)?.text.orEmpty()

/**
 * 待发的判法都在核心（`face_core::outbox`，经 [Core] 的 `outbox*` 几口；桌面同一份）：这里只把线上类型写成一行交过去、照生成的类型读回来。
 * 读不回（两端契约对不上）⇒ 抛，不补默认值。
 */
object CoreOutbox {
    fun putTry(reply: OutboxPutReply): OutboxPutTry = read(Core.outboxPutTry(Wire.line(reply)), "putTry")

    fun settle(
        at: OutboxWhere,
        tried: OutboxPutTry,
        read: OutboxRead?,
        id: String,
    ): OutboxSettle = read(Core.outboxSettle(Wire.line(OutboxSettleAsk(at, tried, read, id))), "settle")

    /** 那台接上，逐句（[items] 的先后）重交 · 接着问撤 · 不动。 */
    fun due(
        items: List<OutboxItem>,
        now: Long,
    ): List<OutboxDue> = if (items.isEmpty()) emptyList() else read<OutboxDues>(Core.outboxDue(Wire.line(OutboxDueAsk(items, now))), "due").due

    fun withdrawPlan(item: OutboxItem): OutboxWithdraw = read(Core.outboxWithdrawPlan(Wire.line(item)), "withdrawPlan")

    /** 撤那一问的答复：[answer] 读到的撤回包；没答复 ⇒ `null`、[said] 是那一问回来的那一句。 */
    fun withdrawEnd(
        resumed: Boolean,
        answer: QueueCancelled?,
        said: String,
    ): OutboxWithdrawEnd = read(Core.outboxWithdrawEnd(Wire.line(OutboxWithdrawAsk(resumed, answer, said))), "withdrawEnd")

    /** 输入框上方那一排；[down] ＝ 那台此刻断着（连着 ⇒ `null`）。 */
    fun rows(
        items: List<OutboxItem>,
        down: OutboxDown?,
        now: Long,
    ): List<OutboxRow> = if (items.isEmpty()) emptyList() else read<OutboxRows>(Core.outboxRows(Wire.line(OutboxRowsAsk(items, down, now))), "rows").rows

    /** 编辑框：[to] 那几句（被编辑的那一句的 uuid）里［回退并发送］灰着的那几句。 */
    fun edits(
        items: List<OutboxItem>,
        to: List<String>,
    ): OutboxEdits = read(Core.outboxEdits(Wire.line(OutboxEditsAsk(items, to))), "edits")

    private inline fun <reified T : Any> read(
        line: String,
        what: String,
    ): T = Wire.read<T>(line) ?: error("wire contract mismatch: outbox $what")
}
