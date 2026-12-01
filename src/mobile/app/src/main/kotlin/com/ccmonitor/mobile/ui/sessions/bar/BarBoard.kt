package com.ccmonitor.mobile.ui.sessions.bar

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.ccmonitor.mobile.core.claude.link.Groups
import com.ccmonitor.mobile.core.claude.link.GroupsFace
import com.ccmonitor.mobile.core.claude.link.Toned
import com.ccmonitor.mobile.core.wire.gen.BarRow
import com.ccmonitor.mobile.core.wire.gen.FleetLines
import com.ccmonitor.mobile.core.wire.gen.GroupKind
import com.ccmonitor.mobile.core.wire.gen.SessionBook
import com.ccmonitor.mobile.core.wire.gen.SessionDot
import com.ccmonitor.mobile.link.CoreResident
import com.ccmonitor.mobile.ssh.HostName
import com.ccmonitor.mobile.ui.common.HostLink
import com.ccmonitor.mobile.ui.sessions.history.HostBar
import com.ccmonitor.mobile.ui.sessions.history.HostChats
import com.ccmonitor.mobile.ui.sessions.history.HostPart
import com.ccmonitor.mobile.ui.sessions.history.hostPart
import com.ccmonitor.mobile.ui.sessions.history.memberFace
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.plus

/** 会话栏屏上的一行：照核心那一份 `bar` 的一行（[indent] 照它）。 */
sealed interface BarLine {
    /** 屏上用的键（组 id 全局不重；标签 ＝ 台 ＋ sid）。 */
    val key: String
    val indent: Int

    /** 组头：名字 · 计数照合好的那一组；[folded] ＝ 此刻收着（缺省照核心那一格，屏上点过的反过来，见 [shownLines]）。 */
    data class Head(
        val id: String,
        override val indent: Int,
        val title: String,
        val heads: List<String>,
        val hidden: Boolean,
        val folded: Boolean,
    ) : BarLine {
        override val key: String get() = "g\n$id"
    }

    /** 一条会话：脸照会话簿 · 未读照簿 · 机器标签照核心那一格（字换成机器表名字）。 */
    data class Tab(
        val hostId: String,
        val sid: String,
        override val indent: Int,
        val title: String,
        val status: Toned,
        val dot: SessionDot,
        val pinned: Boolean,
        val machineTag: String?,
        val unread: String?,
    ) : BarLine {
        override val key: String get() = "t\n$hostId\n$sid"
    }
}

/** 会话栏屏要画的全部。 */
data class BarUi(
    /** 照核心那一份 `bar` 的先后（收展之前的整份；画哪几行见 [shownLines]）。 */
    val lines: List<BarLine> = emptyList(),
    /** 各台顶上那一条（照机器表先后）。 */
    val bars: List<HostBar> = emptyList(),
    /** 组那一问没读全的那几句。 */
    val notices: List<String> = emptyList(),
    /** 一行都还没有、又有台还没答组那一片 ⇒ 骨架。 */
    val skeleton: Boolean = true,
    /** 一行都没有、各台都有结局 ⇒ 核心首屏那一句（还没交 ⇒ `null`，不说）。 */
    val empty: FleetLines? = null,
)

/**
 * 几台 ⇒ 会话栏屏。各台那一片（`groups-here` 原样）交核心合一次（[GroupsFace]，`face_core::groups::merge` → `bar::lay`），
 * 照合好的那一份 `bar` 一行一行摆：先后 · 组头位置 · 缩进 · 机器标签都照它，这里不另排、不另判成员。
 * [table] 只用来把机器标签那一格（那台的 id）换成机器表里的名字。
 */
internal fun barView(
    parts: List<HostPart>,
    table: List<HostName>,
    face: FleetLines?,
    merge: (String) -> String = CoreResident::groupsMerge,
): BarUi {
    val answered = parts.mapNotNull { p -> p.slice?.let { p.hostId to it.raw } }
    val merged = answered.takeIf { it.isNotEmpty() }?.let { GroupsFace.of(it, merge) }
    val byId = parts.associateBy { it.hostId }
    val names = table.associate { it.id to it.label }
    val groups = merged?.groups.orEmpty().associateBy { it.id }
    val lines =
        merged?.bar.orEmpty().map { r ->
            when (r) {
                is BarRow.Group -> {
                    val g = groups[r.id]
                    BarLine.Head(r.id, r.indent, g?.title.orEmpty(), g?.counts.orEmpty().map { it.text }, g?.kind == GroupKind.HIDDEN, r.folded)
                }
                is BarRow.Tab -> tabLine(r, byId[r.origin]?.slice?.book, names)
            }
        }
    // 还在等：组那一片没答上、也没有没成那一句，又没有说「到不了」的条（没条 · 条在忙着装 / 更新都算在等）。机器表还没读到也算在等。
    val waiting = parts.isEmpty() || parts.any { p -> p.slice == null && p.groupLines.isEmpty() && (p.bar == null || p.bar.progress) }
    // 首屏那一句核心还没交 ⇒ 当在读（不说「无会话」，也不留白屏）。
    val reading = waiting || face == null
    return BarUi(
        lines = lines,
        bars = parts.mapNotNull { it.bar },
        notices = (parts.flatMap { it.groupLines } + merged?.let(Groups::unread).orEmpty()).distinct(),
        skeleton = lines.isEmpty() && reading,
        empty = face.takeIf { lines.isEmpty() && !reading },
    )
}

/** 栏上一条 ⇒ 屏上那一行：脸照那台的会话簿（[book] 里有它 ⇒ 簿那一张，否则成品那一张）、未读照簿；机器标签那一格换成机器表名字（[names]）。 */
private fun tabLine(
    r: BarRow.Tab,
    book: SessionBook?,
    names: Map<String, String>,
): BarLine.Tab {
    val look = book?.let { memberFace(it, r.sid, r.face) } ?: r.face
    return BarLine.Tab(
        hostId = r.origin,
        sid = r.sid,
        indent = r.indent,
        title = r.facts.title,
        status = Toned(look.name, look.tone),
        dot = look.dot,
        pinned = r.pinned,
        machineTag = r.machine?.let { names[it] ?: it },
        unread = book?.unread?.get(r.sid),
    )
}

/**
 * 收展之后画哪几行：组头收着 ⇒ 它底下缩进更深的那一整段不画（子组头连组员）。收不收：缺省照核心那一格（隐藏组收着），
 * [flipped]（屏上点过的那几组）里有它 ⇒ 反过来。交回的组头 [BarLine.Head.folded] 是此刻的。
 */
internal fun shownLines(
    lines: List<BarLine>,
    flipped: Set<String>,
): List<BarLine> {
    val out = mutableListOf<BarLine>()
    var foldedAt: Int? = null
    for (l in lines) {
        val under = foldedAt
        if (under != null && l.indent > under) continue
        foldedAt = null
        if (l is BarLine.Head) {
            val folded = l.folded != (l.id in flipped)
            if (folded) foldedAt = l.indent
            out += l.copy(folded = folded)
        } else {
            out += l
        }
    }
    return out
}

/**
 * 会话栏屏：机器表里每台一份只问组那一片的 [HostChats]（`listed = false`），几台交核心合成一份栏，照 [barView] 摆。
 * 这一版只读：不拖、不建组、不进出组（手机写组另起一块）。
 */
class BarBoard(
    hosts: Flow<List<HostName>>,
    private val make: (HostName, CoroutineScope) -> HostChats,
    scope: CoroutineScope? = null,
    /** 首屏那一句（`HostBackends.empty`）；还没交 ⇒ `null`。 */
    empty: Flow<FleetLines?> = flowOf(null),
    merge: (String) -> String = CoreResident::groupsMerge,
) : ViewModel() {
    private val scope = scope ?: viewModelScope
    private val table = MutableStateFlow<List<HostName>>(emptyList())
    private val ssh = MutableStateFlow<Map<String, HostLink>>(emptyMap())
    private val boards = MutableStateFlow<List<HostChats>>(emptyList())
    private val jobs = mutableMapOf<String, Pair<HostChats, CoroutineScope>>()
    private val _ui = MutableStateFlow(BarUi())

    val ui: StateFlow<BarUi> = _ui.asStateFlow()

    /** 此刻机器表里的几台（屏上每台建一条 SSH 持有）。 */
    val checked: StateFlow<List<HostChats>> = boards.asStateFlow()

    init {
        this.scope.launch { hosts.collect { table.value = it } }
        this.scope.launch { table.collect(::keep) }
        this.scope.launch {
            boards
                .map { bs -> if (bs.isEmpty()) flowOf(emptyList()) else combine(bs.map { it.state }) { it.toList() } }
                .collectLatest { snaps ->
                    combine(snaps, ssh, table, empty) { s, l, t, e -> barView(s.map { hostPart(it, l[it.hostId]) }, t, e, merge) }
                        .collect { _ui.value = it }
                }
        }
    }

    private fun keep(want: List<HostName>) {
        val ids = want.map { it.id }.toSet()
        (jobs.keys - ids).forEach { id -> jobs.remove(id)?.second?.cancel() }
        boards.value =
            want.map { h ->
                jobs
                    .getOrPut(h.id) {
                        val s = scope + SupervisorJob(scope.coroutineContext[Job])
                        make(h, s) to s
                    }.first
            }
    }

    /** 这台 SSH 那一层此刻的样子（屏上每台一条持有）。 */
    fun ssh(
        hostId: String,
        link: HostLink,
    ) = ssh.update { it + (hostId to link) }

    fun chats(hostId: String): HostChats? = jobs[hostId]?.first
}
