package com.ccmonitor.mobile.ui.sessions.asks

import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.NeedsAnswer
import com.ccmonitor.mobile.core.claude.link.NeedsPick
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.face
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.AskEnd
import com.ccmonitor.mobile.core.wire.gen.Needs
import com.ccmonitor.mobile.core.wire.gen.NeedsAsk
import com.ccmonitor.mobile.core.wire.gen.NeedsAt
import com.ccmonitor.mobile.core.wire.gen.NeedsChoice
import com.ccmonitor.mobile.core.wire.gen.NeedsChoiceRow
import com.ccmonitor.mobile.core.wire.gen.NeedsItem
import com.ccmonitor.mobile.core.wire.gen.NeedsMerged
import com.ccmonitor.mobile.core.wire.gen.NeedsNote
import com.ccmonitor.mobile.core.wire.gen.NeedsQuestion
import com.ccmonitor.mobile.core.wire.gen.NeedsRow
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.link.problem
import com.ccmonitor.mobile.link.unreadableReply
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.launch

/** 聊天屏上那一块此刻的样子：钉条（待答请求 · 需手动）＋ 答题抽屉（都可能没有）。 */
data class NeedsUi(
    val bar: NeedsBar? = null,
    val sheet: AskSheet? = null,
    /** 没在等、上一条提问没人答已替人答过 ⇒ 那台写好的那一句（钉条那一格画成一行灰字）。 */
    val answered: String? = null,
    /** 流里在等的那一步（工具卡上标它）；那台判不出是哪一步 · 不在等 ⇒ `null`。 */
    val awaiting: AwaitingStep? = null,
)

/** 在等的那一步：记录里那次工具调用的 id（`needs.call`）＋ 卡上那枚标的字（`needs.text`，那台写好的「等批准」…）。 */
data class AwaitingStep(
    val call: String,
    val text: String,
)

/** 钉条（输入框上方）：第一行脸上会走的那一句（没有 ⇒ 那台写好的 [head]），第二行等宽的 [line2]（需手动是那台那一句 `manualText`，[code] 为假）。 */
data class NeedsBar(
    /** 抬头：脸上那一份带 `ask` ⇒「待答请求」；不带 ⇒「需手动」。 */
    val title: String,
    val head: String,
    val line2: String?,
    /** 第二行是命令 / 主参数（等宽）；`false` ＝ 那台写的一句话（界面字体）。 */
    val code: Boolean,
    /** 带 `ask`、这里还没答过 ⇒ 右侧［答］。需手动不画按钮：终端只当逃生口、只在 ⋯ 里。 */
    val canAnswer: Boolean,
    /** 脸上会走的那一句的字（`face.clock.text`，`{dur}` 空位）；没有 ⇒ `null`。 */
    val clock: String? = null,
    /** 已等多久（板上那一项那台给的）；说不出 ⇒ `null`。 */
    val waited: Waited? = null,
) {
    /** 第一行此刻的字（[now] 是墙钟毫秒）：会走的那一句照 [waited] 按此刻填；字或已等没有 ⇒ [head]。 */
    fun firstLine(now: Long): String = clock?.let { c -> waited?.let { it.text(c, now) } } ?: head
}

/** 板上那一项的起点 [since]（核心收下那一刻已换成本机的）：照需手动屏同一口 [waitingNow] 填。 */
data class Waited(
    val since: Long,
) {
    /** [text] 里的 `{dur}` 按此刻 [now]（墙钟）填。 */
    fun text(
        text: String,
        now: Long,
    ): String = waitingNow(text, since, now) ?: text
}

/** 答题抽屉：画的是哪一份请求（拿到手那一刻的快照，那台撤了也照画到关上）＋ 这边答到哪了。 */
data class AskSheet(
    val ask: NeedsAsk,
    val head: String,
    /** 一屏一题时的抬头：那台写好的「{head} · {i}/n」，`{i}` 那个空由这边填（翻到哪一页是这边的事）；不是提问那一种 ⇒ `null`，照 [head]。 */
    val pageHead: String?,
    /** 已等多久（同 [NeedsBar.waited]）；说不出 ⇒ `null`。 */
    val wait: Waited?,
    /** 送出中那一颗的选项 id。 */
    val sending: String? = null,
    /** 要附话的那一项点开了输入框。 */
    val noteFor: String? = null,
    /** 提问那一种：第几题（一屏一题）。 */
    val page: Int = 0,
    val picks: Map<String, NeedsPick> = emptyMap(),
    /** 别处先答了 / 那一头撤了：那台写好的那一句（点了才知道的）或同桌面那一句（重问里没了的）。 */
    val gone: String? = null,
    /** 没答成（别的原因）：那一句 ＋ 详情，按钮照旧可点。 */
    val failed: Problem? = null,
) {
    /** 按钮都不能点：送出中 · 别处先答了。 */
    val locked: Boolean get() = sending != null || gone != null

    val question: NeedsQuestion? get() = ask.questions.getOrNull(page)

    val last: Boolean get() = page >= ask.questions.lastIndex

    /** 这一题答了（选了一项或写了字）。 */
    val canNext: Boolean get() = question?.let { picks[it.id]?.answered == true } == true

    /** 每题都答了。 */
    val allAnswered: Boolean get() = ask.questions.all { picks[it.id]?.answered == true }

    /** 已等多久（[now] 是墙钟毫秒）；说不出 ⇒ `null`（不画）。 */
    fun waited(now: Long): String? = wait?.text("{dur}", now)

    /** 每题的答（没碰过的那题交空的）。 */
    fun everyPick(): Map<String, NeedsPick> = ask.questions.associate { it.id to (picks[it.id] ?: NeedsPick(emptySet(), "")) }

    /** 重问里挂着的是 [current]：画着的这一份不在了、也不是这里正在答 / 已知别处答了的 ⇒ 别处先答了。 */
    fun lostTo(current: NeedsAsk?): Boolean = gone == null && sending == null && ask.id != current?.id
}

data class ChoiceRow(
    val choice: NeedsChoice,
    /** 要附话的字后加「…」（同桌面 `askBlock.choice.more`）。 */
    val label: String,
)

/**
 * 选项分段（照那台排好的次序，不重排）：哪一项进哪一段照那台给的 `row`，每颗长什么样照那台给的 `look`，
 * 不按 id 认、不按次序挑、不按字。
 */
fun choiceGroups(ask: NeedsAsk): List<List<ChoiceRow>> {
    val groups = sortedMapOf<NeedsChoiceRow, MutableList<ChoiceRow>>()
    for (c in ask.choices) {
        groups.getOrPut(c.row) { mutableListOf() } += ChoiceRow(c, if (c.note == NeedsNote.NONE) c.text else copyText("askBlock.choice.more", "label" to c.text))
    }
    return groups.values.toList()
}

/**
 * 一条会话的待答请求与需手动（聊天屏那一块）：在等的那一份只读这条会话的脸（会话簿 `face(sid).needs`，带 `ask` ⇒ 待答请求，不带 ⇒ 需手动）；
 * 收场那一句也读这条会话的脸（`face.askEnd`，同 `needs` 一张脸上到：收的总是这条会话最近挂过的那一条，不另记）；已等多久照板上本台这一项（[waitingNow]：此刻 − 起点）；什么时候重问归板管，这里答完叫它重问一次。答走 `needs-answer`（同桌面那一条；手机不送键 · 挡着终端的那一种由后端读屏认准了往终端里按）：
 * - 答上了 ⇒ 抽屉收起，那一份不再给［答］，钉条等重问里没了才消失；
 * - 回包是「别处已答」那一种结局（`result: gone`）⇒ 抽屉里按钮全灰、那台那一句、只留［关闭］，随后重问；
 * - 抽屉开着、脸上那条请求没了（终端 / 桌面先答了 · 没人答、那台替人答了）⇒ 同一态，那一句照脸上 `askEnd`、只认收的正是抽屉画着的那一条（`askEnd.id`；同桌面，不在这里兜底）；
 * - 没在等、脸上说上一条请求收场那一句留着（替人答过）⇒ 那一句（[NeedsUi.answered]），再挂上请求那台就清掉；
 * - 别的失败 ⇒ 那一句 ＋ 详情，照旧可点。
 * 字 · 选项 · 次序 · 附话要求全照那台（[NeedsAsk]）；这里只记这边答到哪了。
 */
class NeedsDesk(
    private val link: CoreLink,
    /** 板此刻（[NeedsBoard.state]）：只取本台这条会话那一项已等多久（`sinceMs`，核心收下那一刻已换成本机的）。 */
    board: Flow<NeedsNow>,
    /** 这一台（hostId）：合好的那一份里照它认本台那几项。 */
    private val origin: String,
    /** 叫板再问一圈。 */
    private val reask: () -> Unit,
    sid: Flow<String?>,
    private val machine: String,
    private val scope: CoroutineScope,
    private val answerCall: suspend (String, Map<String, Any?>) -> Reply = { cmd, args -> link.call(cmd, args, ANSWER_MS) },
) {
    private val _state = MutableStateFlow(NeedsUi())
    val state: StateFlow<NeedsUi> = _state.asStateFlow()

    /** 此刻对着的那条会话（新建会话起好之前没有）。 */
    @Volatile private var current: String? = null

    /** 脸上在等的那一份（带 `ask` ⇒ 待答请求，抬头 · 第二行 · 有没有［答］只照它）。 */
    private var needs: Needs? = null

    /** 脸上会走的那一句的字（[NeedsBar.clock]）。 */
    private var clock: String? = null

    /** 已等多久（[NeedsBar.waited]）；板上没有对得上的那一项 ⇒ `null`。 */
    private var waited: Waited? = null

    /** 脸上说这条会话的上一条请求怎么收的场（`face.askEnd`：收的是哪一条 · 那一句 · 留不留着）；还没收过场 ⇒ `null`。 */
    private var ended: AskEnd? = null

    /** 这边答过 / 别处先答了的那一份：重问里还在也不再给［答］。 */
    private var settled: String? = null

    /** 拿来画的那几样：这条会话 · 脸上那一份 · 会走的那一句的字 · 收场那一句 · 已等多久（板上那一项）。 */
    private data class Seen(
        val sid: String,
        val needs: Needs?,
        val clock: String?,
        val ended: AskEnd?,
        val waited: Waited?,
    )

    init {
        scope.launch {
            combine(sid.filterNotNull().distinctUntilChanged(), link.table, board.onStart { emit(NeedsNow()) }) { s, book, now ->
                val face = book.face(s)
                val merged = now.merged
                val mine = face?.needs?.let { n -> merged?.let { m -> rowOf(m, s)?.takeIf { key(it.second.needs) == key(n) } } }
                Seen(
                    s,
                    face?.needs,
                    face?.clock?.text,
                    face?.askEnd,
                    mine?.let { (_, row) -> row.needs.sinceMs?.let(::Waited) },
                )
            }.distinctUntilChanged()
                .collect { seen ->
                    current = seen.sid
                    take(seen)
                }
        }
    }

    /** ［答］：升起抽屉（需手动的不升）。 */
    fun open() {
        val n = needs ?: return
        val ask = n.ask ?: return
        if (ask.id == settled) return
        update { it.copy(sheet = AskSheet(ask, n.head, n.askPage, waited)) }
    }

    /** 板上本台这条会话那一项（待答请求 · 需手动两列里找）：那一项（带那台答出那一刻）与它那一行；没有 ⇒ `null`。 */
    private fun rowOf(
        merged: NeedsMerged,
        sid: String,
    ): Pair<NeedsAt, NeedsRow>? =
        (merged.asks.items + merged.manual.items)
            .filter { it.origin == origin }
            .firstNotNullOfOrNull { at ->
                val row = (at.item as? NeedsItem.Session)?.session
                if (row != null && row.sid == sid) at to row else null
            }

    /** 认「是不是同一条」：种类 · 那一步 · 挂着的那一条（脸上那一份的先答序照「不知道等了多久」那一档，跟板上的不同，不比）。 */
    private fun key(n: Needs): Any = Triple(n.kind, n.call, n.ask?.id)

    /** 抽屉外点一下 · 下滑 · ［关闭］：收起、不算答。 */
    fun dismiss() = update { it.copy(sheet = null) }

    /** 点一项：要附话的先换成输入框；提问的「提交答案」每题都答了才交。 */
    fun pick(choice: String) {
        val sheet = _state.value.sheet?.takeIf { !it.locked } ?: return
        val c = sheet.ask.choices.firstOrNull { it.id == choice } ?: return
        val quiz = c.picks
        when {
            c.note != NeedsNote.NONE -> update { it.copy(sheet = sheet.copy(noteFor = c.id, failed = null)) }
            quiz && !sheet.allAnswered -> Unit
            quiz -> send(sheet, c.id, picks = sheet.everyPick())
            else -> send(sheet, c.id)
        }
    }

    /** 附话那一格交出去：必附的空着不交。 */
    fun sendNote(text: String) {
        val sheet = _state.value.sheet ?: return
        if (sheet.locked) return
        val c = sheet.ask.choices.firstOrNull { it.id == sheet.noteFor } ?: return
        val note = text.trim()
        if (c.note == NeedsNote.REQUIRED && note.isEmpty()) return
        send(sheet, c.id, note = note.ifEmpty { null })
    }

    fun cancelNote() = editSheet { it.copy(noteFor = null) }

    /** 提问：点这一题的一项（单选 ⇒ 换成它、清掉其他那格；多选 ⇒ 加 / 去）。 */
    fun toggle(option: String) =
        editSheet { s ->
            val q = s.question ?: return@editSheet s
            if (q.options.none { it.id == option }) return@editSheet s
            val p = s.picks[q.id] ?: NeedsPick(emptySet(), "")
            val next =
                when {
                    !q.multi -> NeedsPick(setOf(option), "")
                    option in p.options -> p.copy(options = p.options - option)
                    else -> p.copy(options = p.options + option)
                }
            s.copy(picks = s.picks + (q.id to next))
        }

    /** 提问：这一题的「其他…」（单选写了字 ⇒ 选项清掉）。 */
    fun other(text: String) =
        editSheet { s ->
            val q = s.question ?: return@editSheet s
            val p = s.picks[q.id] ?: NeedsPick(emptySet(), "")
            val options = if (!q.multi && text.isNotBlank()) emptySet() else p.options
            s.copy(picks = s.picks + (q.id to NeedsPick(options, text)))
        }

    /** 提问：下一题（这一题答了才走）。 */
    fun next() = editSheet { s -> if (s.canNext && !s.last) s.copy(page = s.page + 1) else s }

    private fun editSheet(f: (AskSheet) -> AskSheet) =
        update { ui ->
            val s = ui.sheet
            if (s == null || s.locked) ui else ui.copy(sheet = f(s))
        }

    private fun send(
        sheet: AskSheet,
        choice: String,
        note: String? = null,
        picks: Map<String, NeedsPick>? = null,
    ) {
        val s = current ?: return
        update { it.copy(sheet = sheet.copy(sending = choice, failed = null)) }
        scope.launch {
            val r = answerCall(NeedsAnswer.COMMAND, NeedsAnswer.args(s, sheet.ask.id, choice, note, picks))
            val gone = (r as? Reply.Ok)?.let { NeedsAnswer.gone(it.data) }
            when {
                gone != null -> {
                    settled = sheet.ask.id
                    update { ui -> ui.copy(sheet = ui.sheet?.copy(sending = null, noteFor = null, gone = gone)) }
                    publish()
                    reask()
                }
                r is Reply.Ok -> {
                    settled = sheet.ask.id
                    update { it.copy(sheet = null) }
                    publish()
                    reask()
                }
                else -> {
                    val p = r.problem(machine, NeedsAnswer.COMMAND, link.offline.value) ?: unreadableReply(machine, NeedsAnswer.COMMAND, r.toString())
                    update { ui -> ui.copy(sheet = ui.sheet?.copy(sending = null, failed = p)) }
                }
            }
        }
    }

    private fun take(seen: Seen) {
        needs = seen.needs
        clock = seen.clock
        waited = seen.waited
        ended = seen.ended
        val ask = needs?.ask
        // 答过的那一份不在了 ⇒ 忘掉它（下一份照常给［答］）。
        if (ask?.id != settled) settled = null
        update { ui ->
            val sheet = ui.sheet
            // 抽屉开着、那一份不在了、不是这里答掉的 ⇒ 别处先答了：那台写好的那一句（那台没说 ⇒ 抽屉照旧，再点由那台答 gone）。
            // 只认收的正是抽屉画着的那一条的那一句（`ended.id`）。
            val end = ended?.takeIf { it.id == sheet?.ask?.id }
            if (sheet != null && end != null && sheet.lostTo(ask)) {
                ui.copy(sheet = sheet.copy(gone = end.said, noteFor = null, failed = null))
            } else {
                ui
            }
        }
        publish()
    }

    private fun publish() =
        update { ui ->
            val n = needs
            ui.copy(
                bar =
                    n?.let {
                        val answerable = it.ask != null
                        NeedsBar(
                            title = if (answerable) copyText("needs.asks.title") else copyText("beSession.needs.unknown"),
                            head = it.head,
                            line2 = if (answerable) it.headCode else it.manualText,
                            code = answerable,
                            canAnswer = answerable && it.ask?.id != settled,
                            clock = clock,
                            waited = waited,
                        )
                    },
                awaiting = n?.call?.let { AwaitingStep(it, n.text) },
                answered = if (n == null) ended?.takeIf { it.stays }?.said else null,
            )
        }

    @Synchronized
    private fun update(f: (NeedsUi) -> NeedsUi) {
        _state.value = f(_state.value)
    }

    companion object {
        /** 答是就地登记、立刻回（同桌面 `ANSWER_WITHIN_MS`）。 */
        private const val ANSWER_MS = 15_000L
    }
}
