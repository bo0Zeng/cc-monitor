package com.ccmonitor.mobile.ui.sessions.record

import com.ccmonitor.mobile.cache.ChatCache
import com.ccmonitor.mobile.cache.Pending
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.SessionQueueCancel
import com.ccmonitor.mobile.core.claude.link.SessionQueuePut
import com.ccmonitor.mobile.core.claude.model.DeliveryState
import com.ccmonitor.mobile.core.data.db.PendingOutcome
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.OutboxDown
import com.ccmonitor.mobile.core.wire.gen.OutboxDue
import com.ccmonitor.mobile.core.wire.gen.OutboxItem
import com.ccmonitor.mobile.core.wire.gen.OutboxSettle
import com.ccmonitor.mobile.core.wire.gen.OutboxTone
import com.ccmonitor.mobile.core.wire.gen.OutboxWhere
import com.ccmonitor.mobile.core.wire.gen.OutboxWithdraw
import com.ccmonitor.mobile.core.wire.gen.OutboxWithdrawEnd
import com.ccmonitor.mobile.core.wire.gen.PUT_WAIT_MS
import com.ccmonitor.mobile.core.wire.gen.QueueList
import com.ccmonitor.mobile.core.wire.gen.Rewind
import com.ccmonitor.mobile.link.CoreOutbox
import com.ccmonitor.mobile.link.INPUT_MS
import com.ccmonitor.mobile.link.putOnce
import com.ccmonitor.mobile.link.said
import com.ccmonitor.mobile.ui.sessions.record.attach.AttachTray
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * 一条会话的待发：这一端交出去、会话那台还没回执的那几句（输入框上方那一排 · 撤），同桌面：回执到了（那台已落盘）、
 * 或那台的名单说已送（[wentIn]）⇒ 离开待发，之后只照那台的名单与记录画，这一端不另留一行。
 * 编号就是投进那条会话输入队的 id：没回执（断线 · 期限到了 · App 被杀）⇒ 接上照同一个编号再交，那台去重只进一条。
 * 每一处「怎么判」（交的结局 · 接上重交哪几句 · 撤问不问那台 · 撤的答复 · 那一行的样子）照核心那一份（[CoreOutbox]，桌面同一份）；
 * 这里只做宿主那一半：问那台 · 落库 · 那几句此刻在哪。
 */
internal class ChatOutbox(
    private val link: CoreLink,
    private val machine: String,
    private val scope: CoroutineScope,
    private val cache: ChatCache,
    private val attach: AttachTray?,
    /** 这条会话（新建会话还没起好 ⇒ `null`）。 */
    private val sid: () -> String? = { null },
    private val publish: () -> Unit,
) {
    /** 同一个调度、不挂在屏的作用域下：撤那一问在它上面跑，关屏不取消（[withdraw]）。 */
    private val outlives = CoroutineScope(scope.coroutineContext.minusKey(Job) + SupervisorJob())

    val lines = mutableListOf<Outgoing>()

    /**
     * 交那一句：投进 [sid] 那条会话的输入队（`session-queue-put`），结局照核心（[putOnce]）：回执到了 · 那台说已送进 ⇒ 离开待发（[received]）；
     * 那台拒了 ⇒ 留在待发、标没送到；没回执 ⇒ 留着，接上再交同一个编号；送没送进说不清 ⇒ [Outgoing.unclear]，不再交。
     * 那一问回来时那一句已离开待发（名单说已送 · 撤了 · 撤没答复本地拿掉）⇒ 待发不动；核心说当它送进去了 ⇒ 记上回执（编辑草稿照它删）。
     * 回 true ⇐ 回执是这一问带回来的、那一句还在待发里。
     */
    suspend fun put(
        o: Outgoing,
        sid: String,
    ): Boolean {
        o.inFlight = true
        o.asked = true
        publish()
        val r = link.call(SessionQueuePut.COMMAND, SessionQueuePut.args(sid, o.localId, o.text, o.attachments, o.rewind), PUT_WAIT_MS)
        // `cut` 读那台名单定（还算在交：读完才放开）。
        val s = putOnce(link, machine, sid, o.localId, r) { where(o) }
        o.inFlight = false
        when (s) {
            is OutboxSettle.Gone -> if (s.receipt) o.receipt = true
            is OutboxSettle.Land, OutboxSettle.Sent -> {
                received(o)
                return true
            }
            is OutboxSettle.Refuse -> mark(o, DeliveryState.FAILED, s.said)
            OutboxSettle.Unclear -> {
                // 不再交、落库记下（开屏挂回仍说不清）；编辑已发的那一句住编辑草稿（不在待发表）：由会话照它记进草稿（`SaidEdits.landed`）。
                o.unclear = true
                publish()
                if (o.rewind == null) scope.launch { cache.settle(o.localId, PendingOutcome.UNCLEAR, o.attempts, null) }
            }
            is OutboxSettle.Keep -> publish()
        }
        return false
    }

    /** 交那一问回来时那一句在哪：还在待发 · 撤成了（字已回框）· 那台说已送进 · 本地拿掉了。 */
    private fun where(o: Outgoing): OutboxWhere =
        when {
            lines.any { it === o } -> OutboxWhere.HERE
            o.recalled -> OutboxWhere.RECALLED
            o.receipt -> OutboxWhere.WENT_IN
            else -> OutboxWhere.DROPPED
        }

    /**
     * 那台的名单（推来的 · 重问的 · 撤回包里的）`sent` 里有待发里某一句的编号 ⇒ 同回执到了（[received]）：离开待发、本地那一份删掉；
     * 在飞的那一问回来不再挂回，交了没回执那一行也由它收掉、不等接上。回收下的那几句。
     */
    fun wentIn(ids: Collection<String>): List<Outgoing> {
        if (ids.isEmpty()) return emptyList()
        val gone = lines.filter { it.localId in ids }
        gone.forEach(::received)
        return gone
    }

    /** 回执到了（投进队的 · 随 `session-open` 交进去的）：那台已落盘 ⇒ 离开待发、本地那一份删掉；那一句此刻在哪照那台的名单与记录。 */
    fun received(o: Outgoing) {
        o.receipt = true
        lines.removeAll { it === o }
        publish()
        attach?.settled(o.localId)
        scope.launch { cache.forget(listOf(o.localId)) }
    }

    fun mark(
        o: Outgoing,
        delivery: DeliveryState?,
        text: String?,
    ) {
        o.delivery = delivery
        o.deliveryText = text
        publish()
        val outcome = outcomeOf(delivery)
        // 那台拒了 ⇒ 它那一句跟结局同一下落库，重开照它画。
        scope.launch { cache.settle(o.localId, outcome, o.attempts, text.takeIf { outcome == PendingOutcome.REFUSED }) }
    }

    /**
     * 撤待发里一句：问不问那台照核心（[CoreOutbox.withdrawPlan]）。拒过的 · 一次都还没交出去（还没交到哪条会话 · 落库那一下还没完）
     * ⇒ 本地拿掉，当场交 [Withdrawn.Back]；说不清的 ⇒ 本地拿掉、字不回框（[Withdrawn.Lost]，那台认不出这个编号，问它撤只会答已送进）；
     * 撤不回（[Outgoing.opening]）· 正在问 ⇒ 什么都不交。
     * 别的先不动那一行、不回字，记作撤着（先落盘，关屏 · App 被杀了下次开屏也不重交，接着问，见 [restore]），照编号请那台撤，答了照核心交结局
     * （[CoreOutbox.withdrawEnd]）：撤成了 ⇒ 拿掉、[Withdrawn.Back]；没撤成（在送 · 送过）⇒ 当送进去了（[received]）、[Withdrawn.In]；
     * 那一问没答复 ⇒ [Withdrawn.Lost] 带那一问回来的那一句：首问本地拿掉，接着问的那一句仍撤着、下一回接上再问。
     * 撤这一问不随屏的作用域取消：关屏时照样交到那台；答复回来时屏已收掉 ⇒ 不交结局，落盘那一行留着撤着，下次开屏照它接着问。
     * [asking]：记成撤着、要去问那台的那一下叫一声（问之前）；接着问的那一句照样叫；不在待发里 · 不问那台的都不叫。
     */
    fun withdraw(
        localId: String,
        sid: String?,
        asking: () -> Unit,
        ended: (Withdrawn) -> Unit,
    ) {
        val o = lines.firstOrNull { it.localId == localId } ?: return
        when (val plan = CoreOutbox.withdrawPlan(o.item(sid))) {
            OutboxWithdraw.Ignore -> Unit
            OutboxWithdraw.Back -> {
                o.recalled = true
                drop(o)
                ended(Withdrawn.Back(o, null))
            }
            is OutboxWithdraw.LostUnclear -> {
                drop(o)
                ended(Withdrawn.Lost(o, plan.said))
            }
            is OutboxWithdraw.Ask -> ask(o, sid ?: return, plan.resumed, asking, ended)
        }
    }

    private fun ask(
        o: Outgoing,
        sid: String,
        resumed: Boolean,
        asking: () -> Unit,
        ended: (Withdrawn) -> Unit,
    ) {
        o.withdrawing = true
        o.asking = true
        asking()
        outlives.launch {
            if (!resumed) cache.settle(o.localId, PendingOutcome.WITHDRAWING, o.attempts, null)
            val r = link.call(SessionQueueCancel.COMMAND, SessionQueueCancel.args(sid, o.localId), INPUT_MS)
            if (scope.isActive) answered(o, r, resumed, ended)
        }
    }

    /** 撤那一问的答复（屏还在）：结局照核心（[CoreOutbox.withdrawEnd]）；[resumed] ＝ 接着问的那一句。 */
    private fun answered(
        o: Outgoing,
        r: Reply,
        resumed: Boolean,
        ended: (Withdrawn) -> Unit,
    ) {
        o.asking = false
        val answer = (r as? Reply.Ok)?.let { SessionQueueCancel.of(it.data) }
        val said = if (answer == null) r.said(machine, SessionQueueCancel.COMMAND, link.offline.value) else ""
        when (val e = CoreOutbox.withdrawEnd(resumed, answer, said)) {
            OutboxWithdrawEnd.Back -> {
                o.withdrawing = false
                o.recalled = true
                drop(o)
                ended(Withdrawn.Back(o, answer?.queue))
            }
            is OutboxWithdrawEnd.In -> {
                o.withdrawing = false
                if (lines.any { it === o }) received(o)
                ended(Withdrawn.In(o, e.said, answer?.queue ?: QueueList(emptyList(), emptyList())))
            }
            is OutboxWithdrawEnd.Lost -> {
                if (!e.keep) {
                    o.withdrawing = false
                    drop(o)
                }
                ended(Withdrawn.Lost(o, e.said))
            }
        }
    }

    /** 本地拿掉那一句（不问那台、不再交）：待发里删掉、本地那一份删掉。不在 ⇒ `null`。 */
    fun drop(localId: String): Outgoing? = lines.firstOrNull { it.localId == localId }?.also { drop(it) }

    private fun drop(o: Outgoing) {
        if (!lines.removeAll { it === o }) return
        publish()
        scope.launch {
            cache.forget(listOf(o.localId))
            attach?.settled(o.localId)
        }
    }

    /** 收进待发（编辑已发的那几句：确认那一下 · 开屏照编辑草稿读回的，后者上次可能交过 ⇒ 都当交过，撤要问那台）；同一个编号已在 ⇒ 不再收。 */
    fun adopt(os: List<Outgoing>) {
        lines += os.filter { n -> lines.none { it.localId == n.localId } }.onEach { it.asked = true }
    }

    /** 那台接上，核心说照原编号再交的那几句。 */
    fun due(): List<Outgoing> = dues(OutboxDue.RESEND)

    /** 那台接上，核心说照原编号接着请它撤的那几句（撤着、此刻没在问、不在飞、没拒过）的编号。 */
    fun unasked(): List<String> = dues(OutboxDue.ASK_WITHDRAW).map { it.localId }

    private fun dues(want: OutboxDue): List<Outgoing> {
        val s = sid()
        return lines.zip(CoreOutbox.due(lines.map { it.item(s) }, System.currentTimeMillis())).filter { it.second == want }.map { it.first }
    }

    /**
     * 待发里这条会话的那几句挂回来：那台拒过的 ⇒ 标失败、照落库的那台那一句（迁上来的老行没有 ⇒ 核心照实说原因未留存）；别的（上次没等到回执 App 就没了）
     * ⇒ 交了没回执，等接上那台照同一个编号再交一遍（[due]）。回执到过的（后台重交落的）不挂、删掉：那一句已在那台的名单或记录里。
     * 上次撤着的照样挂回、仍撤着，不重交：接上那台照同一个编号接着请它撤（[unasked] · [withdraw]）。
     */
    suspend fun restore(s: String) {
        val known = lines.map { it.localId }.toSet()
        val (landed, waiting) = cache.pending(s).filterNot { it.id in known }.partition { it.outcome == PendingOutcome.DELIVERED }
        if (landed.isNotEmpty()) cache.forget(landed.map { it.id })
        for (p in waiting) {
            val refused = p.outcome == PendingOutcome.REFUSED
            val d = if (refused) DeliveryState.FAILED else DeliveryState.SENDING
            lines +=
                Outgoing(p.id, p.text, d, p.refusedSaid, p.attempts, attach?.handedOf(p.id).orEmpty()).also {
                    it.asked = !refused
                    it.withdrawing = p.outcome == PendingOutcome.WITHDRAWING
                    it.unclear = p.outcome == PendingOutcome.UNCLEAR
                    it.minted = p.mintedAt
                }
        }
    }

    /** 落库一句新交出去的（[draftKey] 那张草稿同一个事务删掉）；落好时它已离开待发（落库那一下里撤了）⇒ 落下的那一份删掉。 */
    suspend fun keep(
        draftKey: String,
        o: Outgoing,
        sid: String?,
    ) {
        cache.promote(draftKey, Pending(o.localId, sid, o.text, PendingOutcome.PENDING, o.attempts))
        if (lines.none { it === o }) cache.forget(listOf(o.localId))
    }

    /**
     * 输入框上方那一排（还没回执的那几句），每一行的那一句与色调照核心（[CoreOutbox.rows]，桌面同一份）：
     * [OutboxLine.failed] ＝ 那台拒了（错误色）；[OutboxLine.held] ＝ 淡着（交了没回执 · 撤着 · 说不清 · 挂过寿命）。
     * 那台此刻断着 ⇒ 交给核心那台机器成品的 `heldSaid` · `withdrawHeld`。
     */
    fun view(): List<OutboxLine> {
        val down = (link.state.value as? LinkLine.Down)?.machine?.let { OutboxDown(it.heldSaid, it.withdrawHeld) }
        val s = sid()
        val rows = CoreOutbox.rows(lines.map { it.item(s) }, down, System.currentTimeMillis())
        return rows.map { OutboxLine(it.id, it.text, it.said, it.tone == OutboxTone.REFUSED, it.tone == OutboxTone.FAINT, it.withdrawable) }
    }
}

/** 拒过（交出去那台拒了 · 新建会话起不来）。 */
private val Outgoing.failed: Boolean get() = delivery == DeliveryState.FAILED || delivery == DeliveryState.FAILED_PERMANENT

/**
 * 待发里的一句摆成核心那一句（[sid] 是它交给的那条会话；还没有 ⇒ 没交出去过）：拒过的带那台那一句（没留存 ⇒ 空串）；
 * 收进待发、头一问还没交出去的也算在飞。
 */
internal fun Outgoing.item(sid: String?): OutboxItem =
    OutboxItem(
        id = localId,
        sid = sid.orEmpty(),
        text = text,
        rewind = rewind,
        bornMs = minted,
        refused = if (failed) deliveryText.orEmpty() else null,
        withdrawing = withdrawing,
        unclear = unclear,
        handed = asked && sid != null,
        opening = opening,
        flying = inFlight || (!asked && !failed),
        asking = asking,
    )

/**
 * 输入框上方那一排里的一句：交出去了、会话那台还没回执（那一句 ·［撤回］）；那台拒了 ⇒ [failed]；淡着 ⇒ [held]；
 * 撤不回（新建会话随起交着的头一句）⇒ [withdrawable] 假，不摆［撤回］。
 */
data class OutboxLine(
    val id: String,
    val text: String,
    val said: String,
    val failed: Boolean,
    val held: Boolean,
    val withdrawable: Boolean = true,
)

/** 撤待发里一句的结局（[ChatOutbox.withdraw]）：[o] 是撤的那一句。 */
internal sealed interface Withdrawn {
    val o: Outgoing

    /** 撤成了（那台答撤成了 · 拒过的 · 没交到那台的，本地拿掉）：字回框；[queue] 撤回包里的名单（没问那台 ⇒ `null`）。 */
    class Back(
        override val o: Outgoing,
        val queue: QueueList?,
    ) : Withdrawn

    /** 没撤成（在送 · 送过）：当送进去了，字不回框；[said] 撤回包里那台写好的那一句（框下照摆）· [queue] 撤回包里的名单。 */
    class In(
        override val o: Outgoing,
        val said: String,
        val queue: QueueList,
    ) : Withdrawn

    /** 撤那一问没答复（断着 · 期限到了 · 回包读不出）· 说不清的那一句：字不回框；[said] 那一句（框下照摆）。 */
    class Lost(
        override val o: Outgoing,
        val said: String?,
    ) : Withdrawn
}

/** 待发里的那一句：回执到之前在输入框上方，回执到了离开待发。 */
internal class Outgoing(
    val localId: String,
    val text: String,
    var delivery: DeliveryState?,
    var deliveryText: String?,
    var attempts: Int = 1,
    /** 随这一句发的附件编号（重发照带）。 */
    val attachments: List<String> = emptyList(),
    /** 编辑已发的那一句（`SaidEdit.kt`）：会话那台投递时先退到 `rewind.to` 之前再说它（重发照带）；普通的一句 ⇒ `null`。 */
    val rewind: Rewind? = null,
) {
    /** 这一句已随 `session-open` 交出去了（结局已标上）。 */
    var handed = false

    /** 会话那台的回执到了（已落盘）：已离开待发。 */
    var receipt = false

    /** 正在交（同一句不同时交两遍）。 */
    var inFlight = false

    /** 撤着（点了撤、那台还没答成；已落盘）：那一行照旧摆，接上不重交。 */
    var withdrawing = false

    /** 撤那一问此刻在路上：再点不另问。 */
    var asking = false

    /** 新建会话的头一句、正随 `session-open` 交着（作为启动参数，撤不回）：不摆［撤回］、点撤不理；起完（成没成）清掉。 */
    var opening = false

    /** 交过（那台可能收到过）：撤要问那台；一次都还没交过 ⇒ 本地拿掉。 */
    var asked = false

    /** 撤成了（字已回框）：在飞的那一问回执晚到也不再记回执。 */
    var recalled = false

    /** 送没送进说不清（那台答 `cut`、名单里也没有它；已落库）：不再交，那一行照说不清那一句；撤它不问那台、本地拿掉、字不回框。 */
    var unclear = false

    /** 落库那一刻（读回落盘的待发才有；这一屏新交的 ⇒ `null`，一屏开不到挂过寿命那么久）。 */
    var minted: Long? = null
}

/** 气泡下的标 ⇒ 落盘的那几种结局之一：回执到了（排着）记 `delivered`，还没回执记 `pending`。 */
private fun outcomeOf(d: DeliveryState?): String =
    when (d) {
        null, DeliveryState.QUEUED -> PendingOutcome.DELIVERED
        DeliveryState.SENDING -> PendingOutcome.PENDING
        DeliveryState.UNSURE -> PendingOutcome.UNSURE
        DeliveryState.FAILED, DeliveryState.FAILED_PERMANENT -> PendingOutcome.REFUSED
    }
