package com.ccmonitor.mobile.ui.settings

import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.link.seen
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.FeatureCell
import com.ccmonitor.mobile.core.wire.gen.FeatureColumn
import com.ccmonitor.mobile.core.wire.gen.FeaturesSet
import com.ccmonitor.mobile.core.wire.gen.InterruptAct
import com.ccmonitor.mobile.core.wire.gen.InterruptRow
import com.ccmonitor.mobile.core.wire.gen.MachineInterruptsReq
import com.ccmonitor.mobile.core.wire.gen.Tier
import com.ccmonitor.mobile.link.Fetched
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.link.problem
import com.ccmonitor.mobile.link.unreadableReply
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * 插件页一行（只列可选插件，内核不画）：登记名（只当键）· 主字（那一格的 `title`，后端填好）· 此刻画开还是关 · 副字 · 缺东西 ·
 * 拒了（含没发出）的那一句 · 写了不知道成没成的那一句。
 */
data class PluginRow(
    val name: String,
    val title: String,
    val on: Boolean,
    val sub: String,
    val gap: Boolean,
    val refused: String?,
    val unsure: String?,
)

/** 插件页此刻画的那几样：开关照格的 `next`（那台文件里那一份），页上不另记拨后的那一份（只有在路上那一笔 [flying]）。 */
data class PluginsUi(
    /** 当前那台那一列（矩阵 `columns[0]`：那台后端的本机）。 */
    val column: Fetched<FeatureColumn> = Fetched.Loading,
    /** 正在写的那一笔（拨后关着的全部）：回来之前那一颗停在拨后的位置；不在写 ⇒ `null`。 */
    val flying: List<String>? = null,
    /** 拒了的那几格下面那一句。 */
    val refused: Map<String, String> = emptyMap(),
    /** 写了不知道成没成的那几格下面那一句（不当成、也不当拒）。 */
    val unsure: Map<String, String> = emptyMap(),
    val restarting: Boolean = false,
    /** 重启会打断的那两行（等确认）；不在等 ⇒ `null`。 */
    val confirm: List<InterruptRow>? = null,
    /** 重启没成的那一句（条上摆）。 */
    val restartFailed: String? = null,
) {
    private val cells: List<FeatureCell> get() = (column as? Fetched.Got)?.value?.cells.orEmpty()

    /** 那一列的那一句（说不清 · 文件读不懂）；没有 ⇒ `null`。 */
    val columnSaid: String? get() = (column as? Fetched.Got)?.value?.said

    private val optional: List<FeatureCell> get() = cells.filter { it.tier != Tier.CORE }

    /** 页上此刻那一份关着的：一笔在路上 ⇒ 那一笔；否则照文件里那一份（格的 `next`）。 */
    val shownOff: List<String> get() = flying ?: optional.filter { !it.next }.map { it.name }

    /** 一笔在路上：开关灰着，不再交。 */
    val writing: Boolean get() = flying != null

    /** 有拨了还没生效的（文件里那一份跟跑着的对不上，不论哪一端拨的）。 */
    val pending: Boolean get() = optional.any(::moved)

    /** 可选插件那几行（内核一直在、不在此列；同桌面插件页）。 */
    fun rows(): List<PluginRow> =
        optional.map { c ->
            val sub =
                when {
                    !moved(c) -> c.said
                    c.next -> copyText("featuresPage.cell.willOn")
                    else -> copyText("featuresPage.cell.willOff")
                }
            PluginRow(c.name, c.title, c.name !in shownOff, sub, gap = c is FeatureCell.Gap, refused = refused[c.name], unsure = unsure[c.name])
        }

    private companion object {
        /** 拨了没生效：文件里那一份跟跑着的不一样。 */
        fun moved(c: FeatureCell): Boolean = c.next != (c !is FeatureCell.Off)
    }
}

/**
 * 设置 ·「插件」页读写那台的那几样：接上的每一回读一次 `features-matrix`、只摆当前那台那一列；拨开关交 `features-set`（整份关着的照格的 `next` 加减这一格）；
 * 结局三态：成 ⇒ 重问矩阵；那台说了不行 ⇒ 那一行底下那一句；不知道（期限到 · 撤了 · 断了 · 回包认不出）⇒ 那一句、当场重问一次照读回的摆。
 * 重启先问 `machine-interrupts`、有要打断的等确认，再交 [restartCore]（核心停那台的常驻再重接；回没成的那一句或 `null`）。
 * 每格那一句 · 关不关得掉都是那台判的，这里只照摆；「拨了没生效」照格的 `next` 跟跑着的比，手机不另记一份。
 */
class PluginsBoard(
    private val link: CoreLink,
    private val machine: String,
    private val scope: CoroutineScope,
    private val restartCore: suspend () -> String?,
) {
    private val _state = MutableStateFlow(PluginsUi())
    val state: StateFlow<PluginsUi> = _state.asStateFlow()

    init {
        scope.launch { link.seen.collect { load() } }
    }

    /** ［重试］。 */
    fun reload() {
        scope.launch { load() }
    }

    private suspend fun load() {
        val r = link.call(Commands.FeaturesMatrix.NAME, null, READ_MS)
        val col = (r as? Reply.Ok)?.let { Commands.FeaturesMatrix.reply(it.data) }?.columns?.firstOrNull()
        _state.update { s -> s.copy(column = if (col == null) Fetched.Failed(failed(r, Commands.FeaturesMatrix.NAME)) else Fetched.Got(col)) }
    }

    /** 拨一格：先画灰、那一颗停在拨后的位置，交那台；成 · 不知道 ⇒ 重问照读回的摆（不知道另留那一句）；拒 ⇒ 回读回的样子、那一格下面那一句。 */
    fun toggle(
        name: String,
        on: Boolean,
    ) {
        val s = _state.value
        // 一次一笔：上一笔还没回（开关灰着）就不再交。
        if (s.writing) return
        val next = s.rows().map { it.name }.filter { n -> if (n == name) !on else n in s.shownOff }
        if (next == s.shownOff) return
        // 行下那几句（拒 · 不知道）到这台再拨时一起清。
        _state.update { it.copy(flying = next, refused = emptyMap(), unsure = emptyMap()) }
        scope.launch {
            val command = Commands.FeaturesSet.NAME
            val r = link.call(command, Commands.FeaturesSet.args(FeaturesSet(next)), WRITE_MS)
            val wrote = (r as? Reply.Ok)?.let { Commands.FeaturesSet.reply(it.data) }
            if (wrote != null) {
                load()
            } else {
                // 回了 Ok 却解不出 ⇒ failed 给认不出那一句。
                val said = name to failed(r, command).text
                // 那台说了（拒）· 没交出去（断着）⇒ 照那一句摆；不知道成没成（[Reply.unsure]）· 回了却认不出 ⇒ 不猜。
                if (!r.unsure && r !is Reply.Ok && r !is Reply.Unreadable) {
                    _state.update { it.copy(refused = it.refused + said) }
                } else {
                    // 不知道成没成：冷读那台一次、照读回的摆（写成了就是 next 变了、条出来）。
                    _state.update { it.copy(unsure = it.unsure + said) }
                    load()
                }
            }
            _state.update { it.copy(flying = null) }
        }
    }

    /** 点了重启：问那台会打断什么；有 ⇒ 等确认（[confirmRestart] · [dismiss]）；没有 ⇒ 直接重启。 */
    fun restart() {
        if (_state.value.restarting) return
        _state.update { it.copy(restarting = true, restartFailed = null) }
        scope.launch {
            val r = link.call(Commands.MachineInterrupts.NAME, Commands.MachineInterrupts.args(MachineInterruptsReq(act = InterruptAct.RESTART)), READ_MS)
            val rows = (r as? Reply.Ok)?.let { Commands.MachineInterrupts.reply(it.data) }?.rows
            when {
                // 问不到会打断什么 ⇒ 框里只那一句（核心写的，带那台的名字），照样让人决定。
                rows == null -> _state.update { it.copy(confirm = listOf(InterruptRow(failed(r, Commands.MachineInterrupts.NAME).text, emptyList()))) }
                rows.isNotEmpty() -> _state.update { it.copy(confirm = rows) }
                else -> doRestart()
            }
        }
    }

    /** 框里点了重启。 */
    fun confirmRestart() {
        _state.update { it.copy(confirm = null) }
        scope.launch { doRestart() }
    }

    /** 框里取消 · 返回键收框。 */
    fun dismiss() = _state.update { it.copy(confirm = null, restarting = false) }

    private suspend fun doRestart() {
        val said = restartCore()
        _state.update { it.copy(restarting = false, restartFailed = said) }
    }

    private fun failed(
        r: Reply,
        command: String,
    ): Problem = r.problem(machine, command, link.offline.value) ?: unreadableReply(machine, command, r.toString())

    private companion object {
        const val READ_MS = 15_000L
        const val WRITE_MS = 20_000L
    }
}
