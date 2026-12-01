package com.ccmonitor.mobile.ui.screens

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.ccmonitor.mobile.core.claude.link.ScreenTap
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.feedback.Notice
import com.ccmonitor.mobile.core.wire.gen.ScreenList
import com.ccmonitor.mobile.core.wire.gen.ScreenRow
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.ssh.HostName
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** 问那台一句的结局：答了 · 没答（那一句 ＋ 复制详情）。 */
sealed interface Ask<out T> {
    data class Got<T>(
        val value: T,
    ) : Ask<T>

    data class Down(
        val problem: Problem,
    ) : Ask<Nothing>
}

/** 屏幕页要的读写（生产接各台的常驻流，`ScreensModule.kt`；判据换假的）。 */
interface ScreensReads {
    /** 机器表（库里的先后），跟着库变。 */
    val machines: Flow<List<HostName>>

    /** 那台此刻活着的屏（`screen-list`）。 */
    suspend fun list(hostId: String): Ask<ScreenList>

    /** 截一张、投给这块屏的主人会话（`screen-shot {give:true}`）；回那一句（成了 · 没成都是后端写好的）。 */
    suspend fun give(
        hostId: String,
        screen: String,
    ): Ask<Unit>

    /** 那台推 `changed {screens}`（不带体）。 */
    fun changed(hostId: String): Flow<Unit>

    /** 开一条看屏的流（`hold` ⇒ 这一条持有输入）；开不成 ⇒ 那一句。回调同 [com.ccmonitor.mobile.core.claude.link.ResidentCore.screen]。 */
    suspend fun tap(
        hostId: String,
        screen: String,
        hold: Boolean,
        bytes: (ByteArray) -> Unit,
        credit: () -> Unit,
        end: (String?) -> Unit,
    ): Ask<ScreenTap>
}

/** 名单里一台：组头的名字 · 答过的那一份（还没答 ⇒ `null`，画骨架）· 上一问没答的那一句。 */
data class GroupFace(
    val hostId: String,
    val name: String,
    val rows: List<RowFace>?,
    val down: String?,
)

/** 有人接手那一枚：这一格持有 · 别处持有。 */
enum class Held { MINE, ELSEWHERE }

data class RowFace(
    val row: ScreenRow,
    val held: Held?,
    val current: Boolean,
)

/** 底下那一行此刻说哪一样。 */
enum class CellState { CONNECTING, VIEWING, HOLDING, ELSEWHERE, ENDED }

/** 一格：哪台哪块 · 此刻怎样 ·［接手］置灰时为什么（`null` ＝ 能按）· 断了那一层的那一句。 */
data class CellFace(
    val hostId: String,
    val machine: String,
    val row: ScreenRow,
    val state: CellState,
    val mine: Boolean,
    val takeOff: String?,
    val ended: String?,
)

/**
 * 屏幕页（同桌面那一格的手感）：名单按台分组，一格看选中的那一块。
 *
 * - 名单：机器表的先后，一台一组；进页问一次 · 那台推 `changed {screens}` 重问那一台 · 机器表多了一台问它；不轮询；叠着问只收最后一问；
 *   没答 ⇒ 那一句、上次那份照摆；选中的屏从名单里没了 ⇒ 那一格收。
 * - 一格：选一块 ⇒ 开不带 hold 的流；接手 ＝ 另开带 hold 的，连上之后才收旧的（画面不白）；交回同样另开不带 hold 的；
 *   换的那一条没开成而旧的还连着 ⇒ 旧的照看、出一条提示；断了 ⇒ 盖一层那一句 ＋［重连］，不自动重连；回名单 · 关页 ＝ 收流 ＝ 交回。
 */
class ScreensViewModel(
    private val reads: ScreensReads,
    val pictures: Pictures = RfbBridge(),
) : ViewModel() {
    private class Group(
        val list: ScreenList?,
        val down: String?,
    )

    /** 一条流 ＋ 接在它上面的画面。 */
    private class Live(
        val id: Int,
        val hold: Boolean,
    ) {
        var up = false
        var retired = false

        /** 那一句（流结束 · 没开成；核心那一侧的线程上写）。 */
        @Volatile var said: String? = null
    }

    private val groupsFlow = MutableStateFlow<List<GroupFace>>(emptyList())
    val groups: StateFlow<List<GroupFace>> = groupsFlow.asStateFlow()

    private val cellFlow = MutableStateFlow<CellFace?>(null)
    val cell: StateFlow<CellFace?> = cellFlow.asStateFlow()

    private val noticesFlow = MutableSharedFlow<Notice>(extraBufferCapacity = 8, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val notices: SharedFlow<Notice> = noticesFlow.asSharedFlow()

    private var machines: List<HostName> = emptyList()
    private val groupsBy = HashMap<String, Group>()
    private val seq = HashMap<String, Int>()
    private val listening = HashMap<String, Job>()
    private var running: Job? = null

    private var at: Pair<HostName, ScreenRow>? = null
    private var live: Live? = null
    private var pending: Live? = null
    private var state = CellState.CONNECTING
    private var nextId = 1

    /** 进页：照机器表问每台、听每台的推送。 */
    fun open() {
        if (running != null) return
        groupsBy.clear()
        running =
            viewModelScope.launch {
                reads.machines.collect { moved(it) }
            }
    }

    /** 离页：收那一格（交回）、不再听。 */
    fun close() {
        running?.cancel()
        running = null
        listening.values.forEach { it.cancel() }
        listening.clear()
        pick(null)
    }

    private fun moved(now: List<HostName>) {
        val before = machines.map { it.id }.toSet()
        machines = now
        val ids = now.map { it.id }
        (groupsBy.keys - ids.toSet()).forEach { groupsBy.remove(it) }
        (listening.keys - ids.toSet()).forEach { listening.remove(it)?.cancel() }
        if (at?.first?.id?.let { it !in ids } == true) pick(null)
        for (m in now) {
            if (m.id in before && m.id in listening) continue
            listening[m.id] = viewModelScope.launch { reads.changed(m.id).collect { ask(m.id) } }
            viewModelScope.launch { ask(m.id) }
        }
        paint()
    }

    private suspend fun ask(hostId: String) {
        val mine = (seq[hostId] ?: 0) + 1
        seq[hostId] = mine
        val r = reads.list(hostId)
        if (seq[hostId] != mine || running == null) return
        when (r) {
            is Ask.Got -> take(hostId, r.value)
            is Ask.Down -> groupsBy[hostId] = Group(groupsBy[hostId]?.list, r.problem.text)
        }
        paint()
    }

    private fun take(
        hostId: String,
        list: ScreenList,
    ) {
        groupsBy[hostId] = Group(list, null)
        val cur = at ?: return
        if (cur.first.id != hostId) return
        val row = list.screens.firstOrNull { it.screen == cur.second.screen }
        if (row == null) pick(null) else at = cur.first to row
    }

    /** 选一块（`null` ⇒ 回名单：收流 ＝ 交回）。同一块 ⇒ 只换那一行。 */
    fun pick(choice: Pair<String, ScreenRow>?) {
        if (choice == null) {
            end()
            at = null
            paint()
            return
        }
        val host = machines.firstOrNull { it.id == choice.first } ?: return
        val same = at?.first?.id == host.id && at?.second?.screen == choice.second.screen
        at = host to choice.second
        if (!same) {
            end()
            state = CellState.CONNECTING
            start(false)
        }
        paint()
    }

    /** 接手（另开带 hold 的流）。别处持有 · 还没连上 ⇒ 不动（按钮置灰）。 */
    fun take() {
        if (cellFlow.value?.takeOff != null) return
        start(true)
    }

    /** 交回（另开不带 hold 的流）。 */
    fun handBack() {
        if (live?.let { it.hold && it.up } != true) return
        start(false)
    }

    /** 断了之后按［重连］。 */
    fun reconnect() {
        end()
        state = CellState.CONNECTING
        start(false)
        paint()
    }

    /** 截一张给 agent：有没有主人由后端判（没主人 ⇒ 后端那一句）。 */
    fun give() {
        val (host, row) = at ?: return
        viewModelScope.launch {
            when (val r = reads.give(host.id, row.screen)) {
                is Ask.Got -> noticesFlow.tryEmit(Notice(copyText("screensView.cell.given")))
                is Ask.Down -> noticesFlow.tryEmit(Notice(r.problem.text, r.problem.detail))
            }
        }
    }

    private fun start(hold: Boolean) {
        val (host, row) = at ?: return
        pending?.let { retire(it) }
        val l = Live(nextId++, hold)
        pending = l
        pictures.open(
            l.id,
            !hold,
            object : PictureEvents {
                override fun connected() = viewModelScope.launch { connected(l) }.let {}

                override fun ended() = viewModelScope.launch { ended(l) }.let {}
            },
        )
        viewModelScope.launch {
            val r =
                reads.tap(
                    host.id,
                    row.screen,
                    hold,
                    { pictures.received(l.id, it) },
                    { pictures.credited(l.id) },
                    { said ->
                        l.said = said
                        pictures.streamEnded(l.id, said)
                    },
                )
            when (r) {
                is Ask.Got -> pictures.tapped(l.id, r.value, null)
                is Ask.Down -> {
                    l.said = r.problem.text
                    pictures.tapped(l.id, null, r.problem.text)
                }
            }
        }
    }

    private fun connected(l: Live) {
        if (l.retired || pending !== l) return
        pending = null
        val old = live
        live = l
        l.up = true
        if (old != null) retire(old)
        state = if (l.hold) CellState.HOLDING else CellState.VIEWING
        paint()
    }

    private fun ended(l: Live) {
        if (l.retired) return
        if (pending === l) {
            pending = null
            val cur = live
            if (cur != null && cur.up) {
                // 换的那一条没开成（多半是带 hold 被拒）：旧的那条照看，出那一句。
                retire(l)
                noticesFlow.tryEmit(Notice(copyText("screensView.cell.switchFailed"), l.said))
                paint()
                return
            }
            cur?.let { retire(it) }
            live = l
        }
        if (live !== l) return
        l.up = false
        state = CellState.ENDED
        paint()
    }

    private fun retire(l: Live) {
        if (l.retired) return
        l.retired = true
        pictures.drop(l.id)
    }

    private fun end() {
        pending?.let { retire(it) }
        live?.let { retire(it) }
        pending = null
        live = null
    }

    /** 这一格此刻持有着那块屏（带 hold 的那条连着）。 */
    private fun mine(): Boolean = live?.let { it.hold && it.up } == true

    private fun paint() {
        groupsFlow.value = machines.map(::groupOf)
        cellFlow.value = at?.let { (host, row) -> cellOf(host, row) }
    }

    private fun groupOf(m: HostName): GroupFace {
        val g = groupsBy[m.id]
        val rows = g?.list?.screens?.map { rowOf(m.id, it) } ?: if (g?.down != null) emptyList() else null
        return GroupFace(m.id, m.label, rows, g?.down)
    }

    private fun rowOf(
        hostId: String,
        r: ScreenRow,
    ): RowFace {
        val here = at?.let { it.first.id == hostId && it.second.screen == r.screen } == true
        val held =
            when {
                here && mine() -> Held.MINE
                r.held -> Held.ELSEWHERE
                else -> null
            }
        return RowFace(r, held, here)
    }

    private fun cellOf(
        host: HostName,
        row: ScreenRow,
    ): CellFace {
        val mine = mine()
        val elsewhere = row.held && !mine
        val shown = if (state == CellState.VIEWING && elsewhere) CellState.ELSEWHERE else state
        val takeOff =
            when {
                elsewhere -> copyText("screensView.cell.heldElsewhere")
                live?.up != true -> copyText("screensView.cell.notConnected")
                else -> null
            }
        val ended = if (shown == CellState.ENDED) live?.said ?: copyText("detail.value.notConnected") else null
        return CellFace(host.id, host.label, row, shown, mine, takeOff, ended)
    }

    override fun onCleared() {
        close()
    }
}
