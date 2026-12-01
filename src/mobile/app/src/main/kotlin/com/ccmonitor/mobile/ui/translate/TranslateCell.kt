package com.ccmonitor.mobile.ui.translate

import androidx.compose.runtime.MutableState
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.wire.gen.CellState
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.Doc
import com.ccmonitor.mobile.core.wire.gen.Lang
import com.ccmonitor.mobile.core.wire.gen.MdBlock
import com.ccmonitor.mobile.core.wire.gen.RecordCell
import com.ccmonitor.mobile.core.wire.gen.RecordCellPlugin
import com.ccmonitor.mobile.core.wire.gen.TranslateAt
import com.ccmonitor.mobile.core.wire.gen.TranslateAtT
import com.ccmonitor.mobile.core.wire.gen.TranslateCell
import com.ccmonitor.mobile.core.wire.gen.TranslateLangRead
import com.ccmonitor.mobile.core.wire.gen.TranslateLangSet
import com.ccmonitor.mobile.core.wire.gen.TranslateLangs
import com.ccmonitor.mobile.core.wire.gen.TranslateNow
import com.ccmonitor.mobile.core.wire.gen.TranslateSet
import com.ccmonitor.mobile.core.wire.gen.TranslateUnit
import com.ccmonitor.mobile.core.wire.gen.TranslateWant
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

// 卡上译文那一格怎么摆（纯函数）＋ 每条会话此刻的样子与收发（[TranslatePhone]）。界面那几样在 `TranslateViews.kt`。
// 一块 ＝ 记录 `blocks` 的一个下标（一个正文块）；段 ＝ 块里照 `Doc.segs` 再分的那一层（后端 `TranslateAt {b, s}` 的 `s`）。

/** 一行上 translate 附的那几格（别的插件的格不看）。 */
fun translateCells(cells: List<RecordCell>): List<TranslateCell> = cells.filter { it.plugin == RecordCellPlugin.TRANSLATE }.flatMap { it.cells }

/** 一段的键：记录 id · 第几块 · 第几段。 */
fun segKey(
    id: String,
    block: Int,
    seg: Int,
): String = "$id\u0000$block\u0000$seg"

/** 一格的键（只认正文段）。 */
fun cellKey(c: TranslateCell): String = segKey(c.id, c.at.b, c.at.s)

/** 一块正文分几段（同后端照 `Doc.segs` 认段那一数）。 */
fun segCount(doc: Doc): Int = doc.segs.size + 1

/** 第 [s] 段的顶层块。 */
private fun segBlocks(
    doc: Doc,
    s: Int,
): List<MdBlock> {
    val start = if (s == 0) 0 else doc.segs[s - 1]
    val end = if (s < doc.segs.size) doc.segs[s] else doc.blocks.size
    return doc.blocks.subList(start, end)
}

/** 这一块此刻的样子：[ready] ⇒ 块尾一颗「看原文 / 看译文」；否则 [note] 是块尾那一句（后端写好的），[warn] ⇒ 是没译成那一句。 */
data class Composed(
    val doc: Doc,
    val ready: Boolean,
    val note: String?,
    val warn: Boolean,
)

/** 照各段此刻的格拼：[original] ⇒ 有译文也照原文排（按钮照旧在）。在译的那一句排在没译成前头。 */
fun compose(
    doc: Doc,
    stateOf: (Int) -> CellState?,
    original: Boolean,
): Composed {
    val states = List(segCount(doc)) { stateOf(it) }
    val alts = states.map { (it as? CellState.Ready)?.alt?.blocks }
    val ready = alts.any { it != null }
    val pending = states.firstNotNullOfOrNull { (it as? CellState.Pending)?.note }
    val failed = states.firstNotNullOfOrNull { (it as? CellState.Failed)?.note }
    if (!ready) return Composed(doc, false, pending ?: failed, pending == null && failed != null)
    if (original) return Composed(doc, true, null, false)
    val blocks = mutableListOf<MdBlock>()
    val segs = mutableListOf<Int>()
    alts.forEachIndexed { s, alt ->
        if (s > 0) segs += blocks.size
        blocks += alt ?: segBlocks(doc, s)
    }
    return Composed(Doc(blocks, segs), true, null, false)
}

/** 一块此刻的样子（界面只读它）：「译」开没开 · 各段的格（下标是段）· 这台手机切到原文了没。 */
data class BlockView(
    val on: Boolean,
    val states: List<CellState?>,
    val original: Boolean,
)

/** 收发那一层（缺省接真的 [RealTranslateIo]；判据换替身）。问没成 ⇒ `null`。 */
interface TranslateIo {
    suspend fun want(
        link: CoreLink,
        sid: String,
        units: List<TranslateUnit>,
    ): TranslateNow?

    suspend fun set(
        link: CoreLink,
        sid: String,
        on: Boolean,
    ): TranslateNow?
}

/**
 * 真的那一份：translate 那四条问都经这里。问哪台只照请求信封 —— [link] 就是那台的常驻流，入参不带机器。
 * 没问成 ⇒ `null`。
 */
object RealTranslateIo : TranslateIo {
    private const val ASK_MS = 15_000L

    override suspend fun want(
        link: CoreLink,
        sid: String,
        units: List<TranslateUnit>,
    ): TranslateNow? =
        (link.call(Commands.TranslateWant.NAME, Commands.TranslateWant.args(TranslateWant(sid, units)), ASK_MS) as? Reply.Ok)
            ?.let { Commands.TranslateWant.reply(it.data) }

    override suspend fun set(
        link: CoreLink,
        sid: String,
        on: Boolean,
    ): TranslateNow? =
        (link.call(Commands.TranslateSet.NAME, Commands.TranslateSet.args(TranslateSet(sid, on)), ASK_MS) as? Reply.Ok)
            ?.let { Commands.TranslateSet.reply(it.data) }

    /** 那台此刻译成哪种语言 · 有哪几种可选（机器页「译成」那一行读）。 */
    suspend fun langRead(link: CoreLink): TranslateLangs? =
        (link.call(Commands.TranslateLangRead.NAME, Commands.TranslateLangRead.args(TranslateLangRead), ASK_MS) as? Reply.Ok)
            ?.let { Commands.TranslateLangRead.reply(it.data) }

    /** 改那台译成的语言（回改完的那一份）。 */
    suspend fun langSet(
        link: CoreLink,
        lang: Lang,
    ): TranslateLangs? =
        (link.call(Commands.TranslateLangSet.NAME, Commands.TranslateLangSet.args(TranslateLangSet(lang)), ASK_MS) as? Reply.Ok)
            ?.let { Commands.TranslateLangSet.reply(it.data) }
}

/** 一条会话（这台的键 · sid）。 */
data class TranslateSid(
    val host: String,
    val sid: String,
)

/** 屏上的一块：哪条记录 · 第几块 · 分几段；[view] 是它此刻的样子（格变了只写变了的那几块）。 */
class TranslateBlock internal constructor(
    val id: String,
    val block: Int,
    val segs: Int,
    initial: BlockView,
) {
    internal val state: MutableState<BlockView> = mutableStateOf(initial)
    val view: State<BlockView> get() = state

    /** 这台手机切到原文了没（只活在这里，不存、不告诉后端）。 */
    internal var original = false
}

/**
 * translate 在手机上的那一份（一个进程一份）：每条会话「译」开没开 · 目标语言 · 各段的格（读页行上带来的 · 回包 · 主题的体，收到就换，不攒、不比前后）·
 * 屏上的块与看着的块。看着的块（进了列表的组合）变了 ⇒ 去抖 [WANT_QUIET_MS] 交 `translate-want`，带的正是看着的那几块的段；「译」关着不交。
 */
class TranslatePhone(
    private val scope: CoroutineScope,
    private val io: TranslateIo,
) {
    private class Sess(
        var link: CoreLink,
    ) {
        /** 不知道（还没问过）⇒ `null`。 */
        val on = mutableStateOf<Boolean?>(null)
        var lang: Lang? = null
        val states = HashMap<String, CellState>()

        /** 组合里的块（离开列表就删；切到原文的那几块另记在 [originals]，回来时照旧）。 */
        val blocks = HashMap<String, TranslateBlock>()
        val originals = HashSet<String>()
        val seen = LinkedHashSet<TranslateBlock>()

        /** 行上的格吃过的那一份（记录 id ⇒ 那一份本身）：同一份不再吃，免得旧格盖过回包 · 主题后来交的。 */
        val rowsTaken = HashMap<String, List<RecordCell>>()
        var timer: Job? = null

        /** 关着也问一次（又接上 · 主题没带体）：只为知道开没开，不带块。 */
        var learn = false
    }

    private val sessions = HashMap<TranslateSid, Sess>()

    private fun sess(
        at: TranslateSid,
        link: CoreLink,
    ): Sess = sessions.getOrPut(at) { Sess(link) }.also { it.link = link }

    /** 这条会话「译」开没开（顶栏那一颗读它；不知道 ⇒ `null`）。 */
    fun on(
        at: TranslateSid,
        link: CoreLink,
    ): State<Boolean?> = sess(at, link).on

    /** 行上带来的格（读页 · 缓存 · 补缺）：照格换；带着 translate 的格 ⇒ 那台「译」是开着的（关着的读记录不出格）。 */
    fun rows(
        at: TranslateSid,
        link: CoreLink,
        cells: Map<String, List<RecordCell>>,
    ) {
        val s = sess(at, link)
        val fresh = cells.filter { (id, cs) -> s.rowsTaken[id] !== cs }
        s.rowsTaken.putAll(fresh)
        val got = fresh.values.flatMap(::translateCells)
        if (got.isEmpty()) return
        got.forEach { c -> s.states[cellKey(c)] = c.state }
        if (s.on.value == null) s.on.value = true
        paint(s)
    }

    /** 收到一份此刻的样子（回包 · 主题的体）：照格换。刚开 · 换了语言 ⇒ 看着的那几块再交一遍。 */
    fun apply(
        at: TranslateSid,
        link: CoreLink,
        now: TranslateNow,
    ) {
        val s = sess(at, link)
        val wasOn = s.on.value
        val relang = s.lang != null && s.lang != now.lang
        if (relang) s.states.clear()
        s.lang = now.lang
        now.cells.forEach { c -> s.states[cellKey(c)] = c.state }
        s.on.value = now.on
        paint(s)
        if (now.on && (wasOn == false || relang)) schedule(at, s)
    }

    /** 主题来了：带体 ⇒ 照它换；没带（超了上限 · 丢了）⇒ 带看着的块重问。 */
    fun changed(
        at: TranslateSid,
        link: CoreLink,
        body: TranslateNow?,
    ) {
        if (body != null) apply(at, link, body) else learn(at, sess(at, link))
    }

    /** 那台又接上了（推送期间可能漏了，别处可能开了「译」）⇒ 带看着的块重问；关着的也问一次开没开。 */
    fun resync(
        at: TranslateSid,
        link: CoreLink,
    ) = learn(at, sess(at, link))

    private fun learn(
        at: TranslateSid,
        s: Sess,
    ) {
        s.learn = true
        schedule(at, s)
    }

    /** 这条会话的屏关了：停掉排着的那一问、手上那一份不留（再开照读页带来的格与回包重建）。 */
    fun drop(at: TranslateSid) {
        sessions.remove(at)?.timer?.cancel()
    }

    /** 屏上的一块（同一块再要交回同一份：它的样子 · 切到原文了没都留着）。 */
    fun block(
        at: TranslateSid,
        link: CoreLink,
        id: String,
        block: Int,
        segs: Int,
    ): TranslateBlock {
        val s = sess(at, link)
        val key = segKey(id, block, -1)
        s.blocks[key]?.takeIf { it.segs == segs }?.let { return it }
        val original = key in s.originals
        return TranslateBlock(id, block, segs, viewOf(s, id, block, segs, original)).also {
            it.original = original
            s.blocks[key] = it
        }
    }

    /** 一块进了列表（屏上看得到它）：记进看着的、去抖交 `translate-want`。 */
    fun seen(
        at: TranslateSid,
        b: TranslateBlock,
    ) {
        val s = sessions[at] ?: return
        s.seen += b
        schedule(at, s)
    }

    /** 一块离开了列表：不再算看着的、不再留着（格与切到原文了没还在，回来时照旧）。 */
    fun gone(
        at: TranslateSid,
        b: TranslateBlock,
    ) {
        val s = sessions[at] ?: return
        s.seen.remove(b)
        s.blocks.remove(segKey(b.id, b.block, -1), b)
    }

    /** 「看原文 / 看译文」：这一块原文 ⇄ 译文，只换这一块。 */
    fun flip(
        at: TranslateSid,
        b: TranslateBlock,
    ) {
        val s = sessions[at] ?: return
        b.original = !b.original
        val key = segKey(b.id, b.block, -1)
        if (b.original) s.originals += key else s.originals -= key
        b.state.value = viewOf(s, b.id, b.block, b.segs, b.original)
    }

    /** 顶栏「译」：开 ⇄ 关，交 `translate-set`；回包照换，开了 ⇒ 看着的块交一遍。 */
    fun toggle(
        at: TranslateSid,
        link: CoreLink,
    ) {
        val s = sess(at, link)
        val want = s.on.value != true
        scope.launch {
            val now = io.set(s.link, at.sid, want) ?: return@launch
            apply(at, s.link, now)
            if (now.on) schedule(at, s)
        }
    }

    private fun viewOf(
        s: Sess,
        id: String,
        block: Int,
        segs: Int,
        original: Boolean,
    ) = BlockView(s.on.value == true, List(segs) { s.states[segKey(id, block, it)] }, original)

    /** 照手上的格重算每一块；值没变的那几块不写（[mutableStateOf] 按值比，读它的那一块不重组）。 */
    private fun paint(s: Sess) {
        for (b in s.blocks.values) b.state.value = viewOf(s, b.id, b.block, b.segs, b.original)
    }

    private fun schedule(
        at: TranslateSid,
        s: Sess,
    ) {
        s.timer?.cancel()
        // 合批：屏上块连着变时攒 WANT_QUIET_MS 再问一次 translate-want（新的一变清掉上一个）；
        // 攒够了的那一问另起，后来的一变不撤在路上的那一问。
        s.timer =
            scope.launch {
                delay(WANT_QUIET_MS)
                s.timer = null
                scope.launch { ask(at, s) }
            }
    }

    private suspend fun ask(
        at: TranslateSid,
        s: Sess,
    ) {
        if (sessions[at] !== s) return
        val learn = s.learn
        s.learn = false
        // 「译」关着不交看着的块；只为知道开没开（又接上 · 主题没带体）那一问不带块。
        if (s.on.value == false && !learn) return
        val units = if (s.on.value == false) emptyList() else s.seen.flatMap { b -> List(b.segs) { TranslateUnit(b.id, TranslateAt(TranslateAtT.PROSE, b.block, it)) } }
        // 问没成（那台没开 translate · 连接断了）⇒ 卡上照原文，不重试；下一回露出来的块再问。
        val now = io.want(s.link, at.sid, units) ?: return
        apply(at, s.link, now)
    }

    companion object {
        /** 视口里的块攒这么久没有新的就交。 */
        const val WANT_QUIET_MS = 300L
    }
}
