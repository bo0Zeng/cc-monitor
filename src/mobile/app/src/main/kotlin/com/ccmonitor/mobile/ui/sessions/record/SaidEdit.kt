package com.ccmonitor.mobile.ui.sessions.record

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.cache.ChatCache
import com.ccmonitor.mobile.cache.LocalCache
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.SessionRewindOptions
import com.ccmonitor.mobile.core.claude.model.DeliveryState
import com.ccmonitor.mobile.core.claude.model.RenderUnit
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.feedback.ErrorLine
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.sheet.ActionSheet
import com.ccmonitor.mobile.core.ui.sheet.SheetAction
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.wire.gen.OutboxItem
import com.ccmonitor.mobile.core.wire.gen.Rewind
import com.ccmonitor.mobile.core.wire.gen.RewindHow
import com.ccmonitor.mobile.core.wire.gen.RewindOptions
import com.ccmonitor.mobile.core.wire.gen.RewindWhen
import com.ccmonitor.mobile.link.CoreOutbox
import com.ccmonitor.mobile.link.INPUT_MS
import com.ccmonitor.mobile.link.problem
import com.ccmonitor.mobile.link.unreadableReply
import com.ccmonitor.mobile.ui.claude.SaidHooks
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import java.util.UUID

/*
 * 编辑已发的一句（手机）：自己那句（记录里的）长按 ⇒「编辑 · 复制」；还在队里、没送进的那一句长按 ⇒「撤回」（同那一排的撤）。
 * 编辑：气泡变编辑框、原文填好，下面的流淡掉；改字落本地草稿。开框就问会话那台 `session-rewind-options`，发送 ⇒ 底部抽屉照回包摆
 * 「怎么退」几项（缺省先选上）、主 agent 在干活多一行「什么时候退」（缺省等这一轮跑完）；回包没项 ⇒ 只写那一句为什么。
 * 确认 ⇒ 带 `rewind` 的那一句进待发（同编号重交 · 回执才算出去，[ChatSession.sayEdited]）。选项的字都是那台写好的。
 */

/**
 * 一句编辑的草稿：改到一半的字；确认过、还没回执 ⇒ [sent] 带待发编号与选的怎么退（被杀回来照同一个编号带 `rewind` 再交）。
 * 待发表没有 `rewind` 一格，编辑那一句的待发只落在这里；点了撤、那台还没答成 ⇒ [Sent.withdrawing]（被杀回来不再交，照同一个编号接着问撤没撤成）。
 */
data class EditDraft(
    val uuid: String,
    val text: String,
    val sent: Sent? = null,
) {
    data class Sent(
        val localId: String,
        val how: RewindHow,
        val `when`: RewindWhen,
        val withdrawing: Boolean = false,
        /** 那台拒了 ⇒ 它写好的那一句（以后不再交，开屏照它画错误色）；没拒 ⇒ `null`。 */
        val refused: String? = null,
        /**
         * 送没送进说不清（那台答 `cut`、名单里也没有）⇒ 真：以后不再交，开屏那一行照 `beQueue.said.unclear`；退法抽屉主按钮灰着
         * （不另铸编号再交一版：上一版若已进去就退两次），撤它只本地拿掉、解开。
         */
        val unclear: Boolean = false,
    )
}

/** 一条会话的编辑草稿落在草稿表的哪一格、怎么写成一格字（同输入框草稿那一张表）。 */
internal object EditDrafts {
    private const val FIELD = '\u0001'
    private const val RECORD = '\u0002'

    private const val PREFIX = "\u0000edit\u0000"

    fun key(sid: String): String = "$PREFIX$sid"

    /** 草稿表一格的名字 ⇒ 它是哪条会话的编辑草稿；不是编辑草稿那一格（输入框那一张）⇒ `null`。 */
    fun sidOf(key: String): String? = key.takeIf { it.startsWith(PREFIX) }?.removePrefix(PREFIX)?.takeIf { it.isNotEmpty() }

    /** 会话 [sid] 那一格里确认过（带待发编号）的那几句，摆成核心那一句（撤着 · 拒过 · 说不清照记着的带上；交不交由核心定）。 */
    fun sent(
        sid: String,
        cell: String?,
    ): List<OutboxItem> = items(sid, decode(cell))

    /** [all] 里确认过的那几句摆成核心那一句（落盘那几格；不在路上）。 */
    fun items(
        sid: String,
        all: List<EditDraft>,
    ): List<OutboxItem> =
        all.mapNotNull { d ->
            d.sent?.let {
                OutboxItem(it.localId, sid, d.text, Rewind(d.uuid, it.how, it.`when`), null, it.refused, it.withdrawing, it.unclear, handed = true, opening = false, flying = false, asking = false)
            }
        }

    /** 那一格里待发编号 [id] 的那一句记成说不清；别的几句不动。 */
    fun unclear(
        cell: String?,
        id: String,
    ): String = encode(unclear(decode(cell), id))

    /** [all] 里待发编号 [id] 的那一句记成说不清（落盘那一格与 [SaidEdits] 手上那一份同一处改）。 */
    fun unclear(
        all: List<EditDraft>,
        id: String,
    ): List<EditDraft> = all.map { d -> d.sent?.takeIf { it.localId == id }?.let { d.copy(sent = it.copy(unclear = true)) } ?: d }

    /** 那一格里待发编号 [id] 的那一句记成被拒、连那台那一句 [said]；别的几句不动。 */
    fun refused(
        cell: String?,
        id: String,
        said: String,
    ): String = encode(refused(decode(cell), id, said))

    /**
     * [all] 里待发编号 [id] 的那一句记成被拒、连那台那一句 [said]（落盘那一格与 [SaidEdits] 手上那一份同一处改）。
     * 那台那一句空着 ⇒ 记「原因未留存」那一句（空格读回当没拒，会再交）；含分隔符的换成空格（不把那一格切坏）。
     */
    fun refused(
        all: List<EditDraft>,
        id: String,
        said: String,
    ): List<EditDraft> {
        val kept = said.ifEmpty { copyText("beQueue.said.noWhy") }.replace(FIELD, ' ').replace(RECORD, ' ')
        return all.map { d -> d.sent?.takeIf { it.localId == id }?.let { d.copy(sent = it.copy(refused = kept)) } ?: d }
    }

    fun encode(all: List<EditDraft>): String =
        all.joinToString(RECORD.toString()) { d ->
            val s = d.sent
            listOf(d.uuid, d.text, s?.localId ?: "", s?.how?.wire ?: "", s?.`when`?.wire ?: "", stateOf(s), s?.refused ?: "")
                .joinToString(FIELD.toString())
        }

    fun decode(s: String?): List<EditDraft> = read(s).first

    /** 读回那一格：读得出的那几句 ＋ 有没有读不出、丢掉的（格数不对 · 没有 uuid）。空的不算读不出。 */
    fun read(s: String?): Pair<List<EditDraft>, Boolean> {
        if (s.isNullOrEmpty()) return emptyList<EditDraft>() to false
        val records = s.split(RECORD)
        val read = records.mapNotNull(::record)
        return read to (read.size < records.size)
    }

    private fun record(r: String): EditDraft? {
        val f = r.split(FIELD)
        if (f.size != FIELDS && f.size != OLD_FIELDS || f[0].isEmpty()) return null
        val how = RewindHow.entries.firstOrNull { it.wire == f[3] }
        val whn = RewindWhen.entries.firstOrNull { it.wire == f[4] }
        val refused = f.getOrNull(OLD_FIELDS)?.takeIf { it.isNotEmpty() }
        val sent = if (f[2].isNotEmpty() && how != null && whn != null) EditDraft.Sent(f[2], how, whn, f[5] == WITHDRAWING, refused, f[5] == UNCLEAR) else null
        return EditDraft(f[0], f[1], sent)
    }

    /** 第六格写哪一个：撤着 ⇒ [WITHDRAWING]；说不清 ⇒ [UNCLEAR]（说不清的撤它只本地拿掉，两态不同时在）；别的空着。 */
    private fun stateOf(s: EditDraft.Sent?): String =
        when {
            s?.withdrawing == true -> WITHDRAWING
            s?.unclear == true -> UNCLEAR
            else -> ""
        }

    private const val FIELDS = 7

    /** 第七格（那台拒时那一句）加上之前的旧格：读得回，当没拒。 */
    private const val OLD_FIELDS = 6

    /** 第六格：撤着那一句写它。 */
    private const val WITHDRAWING = "w"

    /**
     * 第六格：说不清那一句写它。没有这一值的旧串照「还在等」读回；写了它、旧版读到 ⇒ 认不出、当还在等（照原编号再交：那台再答 `cut`、
     * 读名单定，同一个编号不会多送，草稿不动）。
     */
    private const val UNCLEAR = "u"
}

/** 接上那一下的重交（`PendingResend`）用的：那台名下各会话编辑草稿里确认过的那几句（[EditDrafts.sent]；交不交由核心定）。 */
internal suspend fun sentEdits(
    cache: LocalCache,
    hostId: String,
): List<OutboxItem> = cache.drafts(hostId).flatMap { (key, cell) -> EditDrafts.sidOf(key)?.let { EditDrafts.sent(it, cell) }.orEmpty() }

/**
 * 编辑那一句（会话 [sid]、待发编号 [id]）回执到了：从它那一格删掉那一句，别的几句留着。按编号删：同一句后来又确认过一回（新编号）的不动。
 * 只在那条会话没开着时调（开着的由 [SaidEdits] 管那一格，`PendingResend` 跳过）。
 */
internal suspend fun editLanded(
    chat: ChatCache,
    sid: String,
    id: String,
) {
    val key = EditDrafts.key(sid)
    chat.saveDraft(key, EditDrafts.encode(EditDrafts.decode(chat.draft(key)).filterNot { it.sent?.localId == id }))
}

/** 编辑那一句（会话 [sid]、待发编号 [id]）那台拒了：那一格里记成被拒、连那台那一句 [said]，以后不再交。同 [editLanded] 只在那条会话没开着时调。 */
internal suspend fun editRefused(
    chat: ChatCache,
    sid: String,
    id: String,
    said: String,
) {
    val key = EditDrafts.key(sid)
    chat.saveDraft(key, EditDrafts.refused(chat.draft(key), id, said))
}

/** 编辑那一句（会话 [sid]、待发编号 [id]）送没送进说不清：那一格里记成说不清，以后不再交。同 [editLanded] 只在那条会话没开着时调。 */
internal suspend fun editUnclear(
    chat: ChatCache,
    sid: String,
    id: String,
) {
    val key = EditDrafts.key(sid)
    chat.saveDraft(key, EditDrafts.unclear(chat.draft(key), id))
}

/**
 * 一条会话的编辑草稿（[EditDrafts] 那一格，改了就整格写回、[shown] 交给界面那一份 uuid ⇒ 字）与发送那一下问选项（`session-rewind-options`）。
 * 待发里那一句本身由 [ChatSession] 交（同普通那一句），这里只记它的编号与选的怎么退，回执到了删、撤了留字。
 */
internal class SaidEdits(
    private val link: CoreLink,
    private val machine: String,
    private val cache: ChatCache,
    private val scope: CoroutineScope,
    private val sid: () -> String?,
    /** 编辑那几句进待发、交出去（同普通那一句，[ChatSession] 做）。 */
    private val pend: (List<Outgoing>) -> Unit,
    /** 框下那一句（编辑草稿读不出、丢掉了）。 */
    private val said: (String) -> Unit,
    /** 交给界面：uuid ⇒ 字；上一版还撤着的那几句的 uuid · 上一版说不清的那几句的 uuid（两种都让退法抽屉主按钮灰着）。 */
    private val shown: (Map<String, String>, Set<String>, Set<String>) -> Unit,
) {
    private var all: List<EditDraft> = emptyList()

    /** 退法抽屉主按钮灰不灰照核心（上一版还撤着 · 送没送进说不清，[CoreOutbox.edits]）。 */
    private fun barred() = CoreOutbox.edits(EditDrafts.items(sid().orEmpty(), all), all.map { it.uuid })

    private fun show() {
        val b = barred()
        shown(all.associate { it.uuid to it.text }, b.held.toSet(), b.unclear.toSet())
    }

    private fun keep() {
        val s = sid() ?: return
        val now = all
        show()
        scope.launch { cache.saveDraft(EditDrafts.key(s), EditDrafts.encode(now)) }
    }

    /**
     * 开屏读回；确认过、还没回执的那几句照同一个编号带 `rewind` 回到待发（接上那台再交；撤着的不再交，接上照同一个编号接着问撤没撤成）。
     * 有读不出的（格数不对 · 没有 uuid）⇒ 丢掉、写回读得出的那几句，框下照实说一句。
     */
    suspend fun load(s: String) {
        val (read, dropped) = EditDrafts.read(cache.draft(EditDrafts.key(s)))
        // 先写回再上屏：上屏之后才改得了字，写回不会盖掉刚改的。
        if (dropped) cache.saveDraft(EditDrafts.key(s), EditDrafts.encode(read))
        all = read
        show()
        if (dropped) said(copyText("mobSaidEdit.draft.unreadable"))
        pend(
            all.mapNotNull { d ->
                d.sent?.let {
                    outgoingOf(it.localId, d.uuid, d.text, it.how, it.`when`).also { o ->
                        o.withdrawing = it.withdrawing
                        // 拒过的：挂回成错误色、照那台那一句画，不再交（同待发表被拒那一形）。
                        it.refused?.let { said -> o.delivery = DeliveryState.FAILED.also { o.deliveryText = said } }
                        // 说不清的：挂回仍说不清（淡着、照 `beQueue.said.unclear`），不再交（同待发表说不清那一形）。
                        o.unclear = it.unclear
                    }
                }
            },
        )
    }

    /** 编辑的那一句那台拒了（[o] 已标失败、带那台那一句）⇒ 那一格里记成被拒，以后不再交。 */
    private fun refused(o: Outgoing) {
        val said = o.deliveryText.orEmpty()
        if (all.none { it.sent?.localId == o.localId && it.sent.refused == null }) return
        all = EditDrafts.refused(all, o.localId, said)
        keep()
    }

    /** 编辑的那一句送没送进说不清（[o] 已标 [Outgoing.unclear]）⇒ 那一格里记成说不清，以后不再交。 */
    private fun unclear(o: Outgoing) {
        if (all.none { it.sent?.localId == o.localId && !it.sent.unclear }) return
        all = EditDrafts.unclear(all, o.localId)
        keep()
    }

    /** 编辑框里的字变了。 */
    fun text(
        uuid: String,
        text: String,
    ) {
        all = all.filterNot { it.uuid == uuid } + (all.firstOrNull { it.uuid == uuid }?.copy(text = text) ?: EditDraft(uuid, text))
        keep()
    }

    /**
     * 确认那一下：铸那一句待发的编号、随草稿记下，进待发交出去；还没有会话 · 上一回确认的那一句还撤着或说不清
     * （那台可能已退过、送过；抽屉里主按钮灰着）⇒ 不动。
     */
    fun send(
        uuid: String,
        text: String,
        how: RewindHow,
        whn: RewindWhen,
    ) {
        sid() ?: return
        if (barred().let { uuid in it.held || uuid in it.unclear }) return
        val o = outgoingOf("local-${UUID.randomUUID()}", uuid, text, how, whn)
        all = all.filterNot { it.uuid == uuid } + EditDraft(uuid, text, EditDraft.Sent(o.localId, how, whn))
        keep()
        pend(listOf(o))
    }

    /** 交过一次：编辑的那一句回执到了 ⇒ 它的编辑草稿删掉；那台拒了 ⇒ 记成被拒（[refused]）；说不清 ⇒ 记成说不清（[unclear]）。 */
    fun landed(o: Outgoing) {
        val r = o.rewind ?: return
        if (o.delivery == DeliveryState.FAILED) return refused(o)
        if (o.unclear) return unclear(o)
        if (!o.receipt) return
        all = all.filterNot { it.uuid == r.to }
        keep()
    }

    /** 点了撤编辑的那一句：记成撤着（落盘；被杀回来不再交、接着问），答了照结局 [unsent] · [landed]。 */
    fun withdrawing(localId: String) {
        if (all.none { it.sent?.localId == localId && !it.sent.withdrawing }) return
        all = all.map { d -> d.sent?.takeIf { it.localId == localId }?.let { d.copy(sent = it.copy(withdrawing = true)) } ?: d }
        keep()
    }

    /** 待发 · 名单里编号 [localId] 的那一句是不是编辑已发的那一句（撤了它的字留在编辑草稿，不回输入框）。 */
    fun owns(localId: String): Boolean = all.any { it.sent?.localId == localId }

    /** 撤了编辑的那一句：草稿留着字、不再带待发编号（下次开屏不再交）。 */

    fun unsent(localId: String) {
        if (all.none { it.sent?.localId == localId }) return
        all = all.map { if (it.sent?.localId == localId) it.copy(sent = null) else it }
        keep()
    }

    /** 发送那一下：问会话那台，退到 [uuid] 那一句之前此刻给哪几项。 */
    suspend fun options(uuid: String): RewindPick {
        val s = sid() ?: return RewindPick.Asking
        return when (val r = link.call(SessionRewindOptions.COMMAND, SessionRewindOptions.args(s, uuid), INPUT_MS)) {
            is Reply.Ok ->
                SessionRewindOptions.of(r.data)?.let { RewindPick.Got(it) }
                    ?: RewindPick.Failed(unreadableReply(machine, SessionRewindOptions.COMMAND, r.data.toString()).text)
            else -> RewindPick.Failed(r.problem(machine, SessionRewindOptions.COMMAND, link.offline.value)?.text.orEmpty())
        }
    }

    private fun outgoingOf(
        localId: String,
        uuid: String,
        text: String,
        how: RewindHow,
        whn: RewindWhen,
    ) = Outgoing(localId, text, DeliveryState.SENDING, null, rewind = Rewind(uuid, how, whn))
}

/** 聊天屏交给流的那几样：落编辑草稿 · 问选项 · 确认那一下 · 撤回还没送进的那一句（按编号）。 */
data class SaidActions(
    val edit: (uuid: String, text: String) -> Unit,
    val options: suspend (uuid: String) -> RewindPick,
    val send: (uuid: String, text: String, how: RewindHow, whn: RewindWhen) -> Unit,
    val recall: (id: String) -> Unit,
)

/** 选项里缺省那一项（只在能选的里挑；「怎么退」没有能选的 ⇒ `null`：退不了）；「什么时候退」没给 ⇒ 等这一轮跑完。 */
internal fun defaultsOf(o: RewindOptions): Pair<RewindHow, RewindWhen>? {
    val on = o.how.filter { it.enabled }
    val how = (on.firstOrNull { it.default } ?: on.firstOrNull())?.how ?: return null
    val whn = (o.`when`.firstOrNull { it.default } ?: o.`when`.firstOrNull())?.`when` ?: RewindWhen.AFTER_TURN
    return how to whn
}

/**
 * 聊天屏的那一份编辑态（长按出的那一列 · 在编辑哪一句 · 发送那一下的弹层），弹层就画在这里；回给流的那几样钩子（[SaidHooks]）。
 * [said] 没给（新建会话还没起成）⇒ `null`：流里不出长按。
 */
@Composable
internal fun saidHooks(
    state: ChatUiState,
    said: SaidActions?,
    copy: (String) -> Unit,
): SaidHooks? {
    if (said == null || state.sid == null) return null
    var menu by remember { mutableStateOf<RenderUnit.UserText?>(null) }
    var editing by remember { mutableStateOf<RenderUnit.UserText?>(null) }
    var asking by remember { mutableStateOf<Pair<RenderUnit.UserText, String>?>(null) }
    var pick by remember { mutableStateOf<RewindPick>(RewindPick.Asking) }
    var asks by remember { mutableIntStateOf(0) }
    // 开框就问；会话忙闲一变 · 点了［重试］再问，抽屉照新回包重摆（界面不自己判在干活）。
    editing?.let { u ->
        LaunchedEffect(u.key, state.running, asks) {
            pick = RewindPick.Asking
            u.sourceUuid?.let { pick = said.options(it) }
        }
    }
    menu?.let { u ->
        SaidMenu(
            recorded = u.sourceUuid != null && u.delivery == null,
            onEdit = { editing = u },
            onCopy = { copy(u.text) },
            onRecall = { said.recall(u.key) },
            onDismiss = { menu = null },
        )
    }
    asking?.let { (u, text) ->
        RewindSheet(
            pick = pick,
            target = u.text,
            held = u.sourceUuid in state.editHeld,
            rewindHeld = state.rewindHeld,
            unclear = u.sourceUuid in state.editUnclear,
            onRetry = { asks++ },
            onConfirm = { how, whn ->
                u.sourceUuid?.let { said.send(it, text, how, whn) }
                asking = null
                editing = null
            },
            onDismiss = { asking = null },
        )
    }
    return SaidHooks(
        editing = editing?.key,
        onLongPress = { menu = it },
        editor = { u ->
            val uuid = u.sourceUuid.orEmpty()
            SaidEditor(
                initial = state.editDrafts[uuid] ?: u.text,
                onText = { said.edit(uuid, it) },
                onCancel = { editing = null },
                onSend = { asking = u to it },
            )
        },
    )
}

/** 长按自己那句弹的那一列：记录里的 ⇒ 编辑 · 复制；还在队里没送进的 ⇒ 撤回。 */
@Composable
internal fun SaidMenu(
    recorded: Boolean,
    onEdit: () -> Unit,
    onCopy: () -> Unit,
    onRecall: () -> Unit,
    onDismiss: () -> Unit,
) {
    val actions =
        if (recorded) {
            listOf(SheetAction(Ph.PencilSimple, copyText("rsFilewinEditor.label.edit"), onClick = onEdit), SheetAction(Ph.Copy, copyText("render.codeBlock.copy"), onClick = onCopy))
        } else {
            listOf(SheetAction(Ph.ArrowCounterClockwise, copyText("kit.act.revert"), onClick = onRecall))
        }
    ActionSheet(title = null, actions = actions, onDismiss = onDismiss)
}

/** 气泡就地变成的编辑框：原文（或草稿）填好；字变了落草稿；发送 ⇒ 弹选项。 */
@Composable
internal fun SaidEditor(
    initial: String,
    onText: (String) -> Unit,
    onCancel: () -> Unit,
    onSend: (String) -> Unit,
) {
    val tokens = LocalAppTokens.current
    var text by remember(initial) { mutableStateOf(initial) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(tokens.spacing.sm)) {
        Text(copyText("saidEdit.bar.hint"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        OutlinedTextField(
            value = text,
            onValueChange = {
                text = it
                onText(it)
            },
            modifier = Modifier.fillMaxWidth().testTag(ChatTestTags.SAID_EDIT_BOX),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(tokens.spacing.sm, Alignment.End)) {
            SecondaryButton(onClick = onCancel) { Text(copyText("kit.dialog.cancel")) }
            SecondaryButton(onClick = { onSend(text) }, modifier = Modifier.testTag(ChatTestTags.SAID_EDIT_SEND)) { Text(copyText("mobChat.input.send")) }
        }
    }
}

/** 发送那一下的选项此刻的样子：在问 · 问到了 · 问不到（那一句）。 */
sealed interface RewindPick {
    data object Asking : RewindPick

    data class Got(
        val options: RewindOptions,
    ) : RewindPick

    data class Failed(
        val why: String,
    ) : RewindPick
}

/** 退法抽屉底下那几颗：［取消］·［回退并发送］（主按钮）·［重试］（贴在问不到那一句右边）·［关闭］。 */
internal enum class SheetAct { CANCEL, CONFIRM, RETRY, CLOSE }

/** 退法抽屉此刻摆什么：在问 ⇒ 两行骨架（不跳高）；[acts] 先后照摆；[confirm] 主按钮能不能点；[why] 主按钮为什么灰着（上一版还撤着）。 */
internal data class SheetFace(
    val skeleton: Boolean,
    val acts: List<SheetAct>,
    val confirm: Boolean,
    val why: String? = null,
)

/**
 * 在问 ⇒ 骨架 ＋［取消］＋ 灰着的主按钮；有能选的 ⇒［取消］＋ 主按钮；一项都不能选 ⇒［关闭］；问不到 ⇒［重试］＋［取消］。
 * [held]：编辑的那一句上一版还撤着（那台可能已退过、送过）⇒ 主按钮灰着，抽屉里照摆 [rewindHeld]（那台成品写的那一句；还没有 ⇒ 只灰着）。
 * [unclear]：上一版送没送进说不清 ⇒ 主按钮灰着，抽屉里照 `beQueue.said.unclear` 说（不另铸编号再交一版；在那一排撤掉它才解开）。
 */
internal fun sheetFace(
    pick: RewindPick,
    held: Boolean = false,
    rewindHeld: String? = null,
    unclear: Boolean = false,
): SheetFace =
    when (pick) {
        RewindPick.Asking -> SheetFace(skeleton = true, acts = listOf(SheetAct.CANCEL, SheetAct.CONFIRM), confirm = false)
        is RewindPick.Failed -> SheetFace(skeleton = false, acts = listOf(SheetAct.RETRY, SheetAct.CANCEL), confirm = false)
        is RewindPick.Got ->
            if (defaultsOf(pick.options) == null) {
                SheetFace(skeleton = false, acts = listOf(SheetAct.CLOSE), confirm = false)
            } else {
                SheetFace(skeleton = false, acts = listOf(SheetAct.CANCEL, SheetAct.CONFIRM), confirm = true)
            }
    }.let {
        when {
            unclear -> it.copy(confirm = false, why = copyText("beQueue.said.unclear"))
            held -> it.copy(confirm = false, why = rewindHeld)
            else -> it
        }
    }

/**
 * 退法抽屉（已有的底部抽屉样式）：标题「回退并发送」＋ 退到哪一句之前（[target] 那句原文，截一行）；照那台交的选项摆「怎么退」·「什么时候退」，
 * 按钮照 [sheetFace]。确认 ⇒ [onConfirm]；［重试］⇒ [onRetry]；［取消］·［关闭］· 下滑 ⇒ [onDismiss]。
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun RewindSheet(
    pick: RewindPick,
    target: String,
    held: Boolean,
    rewindHeld: String?,
    unclear: Boolean,
    onRetry: () -> Unit,
    onConfirm: (RewindHow, RewindWhen) -> Unit,
    onDismiss: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    val face = sheetFace(pick, held, rewindHeld, unclear)
    val got = (pick as? RewindPick.Got)?.options
    val first = got?.let(::defaultsOf)
    var how by remember(got) { mutableStateOf(first?.first) }
    var whn by remember(got) { mutableStateOf(first?.second) }
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = tokens.card, tonalElevation = 0.dp) {
        Column(Modifier.fillMaxWidth().padding(horizontal = tokens.spacing.lg, vertical = tokens.spacing.md), verticalArrangement = Arrangement.spacedBy(tokens.spacing.sm)) {
            SheetHead(target)
            when (pick) {
                RewindPick.Asking -> Skeleton()
                is RewindPick.Failed ->
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        ErrorLine(pick.why, Modifier.weight(1f))
                        SecondaryButton(onClick = onRetry) { Text(copyText("front.act.retry")) }
                    }
                is RewindPick.Got -> Choices(pick.options, first != null, how, whn, { how = it }) { whn = it }
            }
            face.why?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            SheetButtons(face.acts, face.confirm, onDismiss) {
                val h = how
                val w = whn
                if (h != null && w != null) onConfirm(h, w)
            }
        }
    }
}

/** 抽屉抬头：标题 ＋「退到此句之前：」与那句原文（截一行）两截各摆，不拼进一句。 */
@Composable
private fun SheetHead(target: String) {
    val faint = MaterialTheme.colorScheme.onSurfaceVariant
    Column {
        Text(copyText("saidEdit.pick.confirm"), style = MaterialTheme.typography.titleMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(LocalAppTokens.current.spacing.xs)) {
            Text(copyText("mobSaidEdit.sheet.to"), style = MaterialTheme.typography.bodySmall, color = faint, maxLines = 1)
            Text(target.lineSequence().firstOrNull().orEmpty(), style = MaterialTheme.typography.bodySmall, color = faint, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** 照那台交的选项摆「怎么退」·「什么时候退」；[pickable] 假（一项都不能选）⇒ 各项灰、不出「什么时候退」。 */
@Composable
private fun Choices(
    o: RewindOptions,
    pickable: Boolean,
    how: RewindHow?,
    whn: RewindWhen?,
    onHow: (RewindHow) -> Unit,
    onWhen: (RewindWhen) -> Unit,
) {
    if (o.how.isNotEmpty()) Text(copyText("saidEdit.pick.how"), style = MaterialTheme.typography.labelMedium)
    o.how.forEach { r -> Choice(r.text, pickable && how == r.how, enabled = pickable && r.enabled, why = r.why) { onHow(r.how) } }
    if (pickable && o.`when`.isNotEmpty()) {
        Text(copyText("saidEdit.pick.when"), style = MaterialTheme.typography.labelMedium)
        o.`when`.forEach { r -> Choice(r.text, whn == r.`when`) { onWhen(r.`when`) } }
    }
    o.said?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
}

/** 抽屉底下那几颗（[sheetFace] 给的先后）；［重试］贴在问不到那一句右边，不在这一排。 */
@Composable
private fun SheetButtons(
    acts: List<SheetAct>,
    confirmOn: Boolean,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(LocalAppTokens.current.spacing.sm, Alignment.End), verticalAlignment = Alignment.CenterVertically) {
        acts.forEach { a ->
            when (a) {
                SheetAct.CANCEL -> SecondaryButton(onClick = onDismiss) { Text(copyText("kit.dialog.cancel")) }
                SheetAct.CLOSE -> SecondaryButton(onClick = onDismiss) { Text(copyText("kit.drawer.close")) }
                SheetAct.RETRY -> Unit
                SheetAct.CONFIRM ->
                    Button(onClick = onConfirm, enabled = confirmOn, modifier = Modifier.testTag(ChatTestTags.SAID_EDIT_CONFIRM)) {
                        Text(copyText("saidEdit.pick.confirm"))
                    }
            }
        }
    }
}

/** 在问时的两行骨架：同选项那一行的高，问到了换上去不跳高。 */
@Composable
private fun Skeleton() {
    val tokens = LocalAppTokens.current
    Text(copyText("saidEdit.pick.loading"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    repeat(SKELETON_ROWS) {
        Box(
            Modifier
                .fillMaxWidth()
                .height(Touch.rowSingle)
                .clip(RoundedCornerShape(tokens.radius.m))
                .background(MaterialTheme.colorScheme.surfaceVariant),
        )
    }
}

private const val SKELETON_ROWS = 2

@Composable
private fun Choice(
    text: String,
    selected: Boolean,
    enabled: Boolean = true,
    why: String? = null,
    onPick: () -> Unit,
) {
    // 不能选：灰着、点不了；那台那一句为什么缩在项字下面、淡色。
    Row(Modifier.fillMaxWidth().selectable(selected = selected, enabled = enabled, onClick = onPick), verticalAlignment = Alignment.CenterVertically) {
        RadioButton(selected = selected, onClick = onPick, enabled = enabled)
        Column {
            Text(text, color = if (enabled) Color.Unspecified else LocalAppTokens.current.textFaint)
            why?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = LocalAppTokens.current.textFaint) }
        }
    }
}
