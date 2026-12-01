package com.ccmonitor.mobile.ui.sessions.history

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.ccmonitor.mobile.core.claude.link.ColumnFace
import com.ccmonitor.mobile.core.claude.link.DEFAULT_CALL_MS
import com.ccmonitor.mobile.core.claude.link.Groups
import com.ccmonitor.mobile.core.claude.link.GroupsFace
import com.ccmonitor.mobile.core.claude.link.HiddenMove
import com.ccmonitor.mobile.core.claude.link.ListAsk
import com.ccmonitor.mobile.core.claude.link.ListSort
import com.ccmonitor.mobile.core.claude.link.NeedsFace
import com.ccmonitor.mobile.core.claude.link.SearchMerge
import com.ccmonitor.mobile.core.wire.gen.ChatsColumnAsk
import com.ccmonitor.mobile.core.wire.gen.ColumnFork
import com.ccmonitor.mobile.core.wire.gen.ColumnHost
import com.ccmonitor.mobile.core.wire.gen.ColumnLine
import com.ccmonitor.mobile.core.wire.gen.ColumnRow
import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.FleetLines
import com.ccmonitor.mobile.core.wire.gen.GroupKind
import com.ccmonitor.mobile.core.wire.gen.GroupMember
import com.ccmonitor.mobile.core.wire.gen.HereGroup
import com.ccmonitor.mobile.core.wire.gen.HistoryGroup
import com.ccmonitor.mobile.core.wire.gen.MergedRow
import com.ccmonitor.mobile.link.CoreResident
import com.ccmonitor.mobile.link.Problem
import com.ccmonitor.mobile.link.unreadableReply
import com.ccmonitor.mobile.ssh.HostName
import com.ccmonitor.mobile.ui.common.HostLink
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.plus

/** 看法：按时间（一列行）· 按目录（一个目录一行）。 */
enum class ChatsView { TIME, DIR }

/** 这一屏的筛选：看法 · 去掉了哪几台（缺省机器表里全勾）· 时间 · 排序 · 显示已隐藏。改一项马上重问。 */
data class Filters(
    val view: ChatsView = ChatsView.TIME,
    val unchecked: Set<String> = emptySet(),
    val withinDays: Int? = null,
    val sort: ListSort? = null,
    val hidden: Boolean = false,
) {
    /** 生效着的筛选（机器 · 时间 · 排序 · 显示已隐藏；看法不算）。 */
    val active: Boolean get() = unchecked.isNotEmpty() || withinDays != null || sort != null || hidden

    fun ask(query: String?): ListAsk = ListAsk(query, withinDays, sort, hidden)

    /** 按组分段只在按时间、没筛选也没搜标题时：组是用户摆的，筛着 · 搜着看的是命中的那几条。 */
    fun banded(query: String?): Boolean = view == ChatsView.TIME && !active && query == null
}

/** 筛选抽屉里机器那一勾：名字 · 勾没勾 · 那台成品说离线时名字旁那个词（没离线 ⇒ `null`）。 */
data class HostChoice(
    val id: String,
    val label: String,
    val checked: Boolean,
    val word: String?,
)

/** 一个目录一行（按目录）：那台的组 ＋ 是哪台的 ＋ 机器小标签。 */
data class ChatGroup(
    val hostId: String,
    val group: HistoryGroup,
    val machineTag: String?,
) {
    /** 展开着的组记在屏上用的键（同名目录在两台是两行）。 */
    val id: String get() = "$hostId\n${group.key}"
}

/**
 * 一组一段（几台那几片由核心照组 id 合成的那一组）：[kind] 定画法与缺省收不收，段头是核心写好的组名 [title] 与计数那几句 [heads]，
 * 段里是组员（照台接，行上带那台的机器小标签；清单里有的照清单那一行）。[machineTag]：组员全在同一台 ⇒ 那台的机器小标签。
 */
data class GroupBand(
    val groupId: String,
    val kind: GroupKind,
    val title: String,
    val heads: List<String>,
    val rows: List<ChatRow>,
    val machineTag: String? = null,
) {
    /** 屏上用的键（组 id 全局不重）。 */
    val id: String get() = groupId

    /** 收着没有：缺省照 [kind]（隐藏组收着、别的组展开），[flipped]（屏上点过的那几段）里有它 ⇒ 反过来。 */
    fun folded(flipped: Set<String>): Boolean = (kind == GroupKind.HIDDEN) != (id in flipped)
}

/** 按天连着的一段：段头（那台写的）＋ 那几行。 */
data class ChatSection(
    val title: String?,
    val rows: List<ChatRow>,
)

/** 搜内容合好的一行：哪台的（按 `origin` 对回）＋ 机器小标签 ＋ 那台写好的那一行。 */
data class ContentRow(
    val hostId: String,
    val machineTag: String?,
    val row: MergedRow,
)

/**
 * 搜内容「{q}」的结果：[searching] 还在问；[summary] 合好的那一句（没合成 ⇒ `null`）；[lines] 没答的台 · 读不动几份 · 只按标题的那几家；
 * [empty] 一行都没有时空态那一句（核心写的：没答上一台 ⇒ 搜不了；答了没中 ⇒ 没有匹配；有行 ⇒ `null`）；[problem] 合并那一问没成。
 */
data class ContentUi(
    val query: String,
    val searching: Boolean = true,
    val summary: String? = null,
    val empty: String? = null,
    val rows: List<ContentRow> = emptyList(),
    val lines: List<String> = emptyList(),
    val problem: Problem? = null,
)

/** 列表空着时说哪一句。 */
enum class Empty { NONE, NO_SESSIONS, NO_MATCH }

/** 会话屏要画的全部（几台并好）。 */
data class ChatsUi(
    val filters: Filters = Filters(),
    val query: String? = null,
    val choices: List<HostChoice> = emptyList(),
    /** 按天那几段（分了组 ⇒ 已在固定 · 组那几段里的不再重出）。 */
    val sections: List<ChatSection> = emptyList(),
    val groups: List<ChatGroup> = emptyList(),
    /** 固定的那一段（各台照机器表先后接）：只在按时间、没筛选也没搜标题时有。 */
    val pinned: List<ChatRow> = emptyList(),
    /** 一组一段（各台照机器表先后接）：同 [pinned]。 */
    val bands: List<GroupBand> = emptyList(),
    /** 合好的那一份里隐藏组的记录（进出隐藏交它；筛着也有）；组那一份没读到 ⇒ `null`。 */
    val hiddenGroup: HereGroup? = null,
    /** 各台顶上那一条（照机器表先后）。 */
    val bars: List<HostBar> = emptyList(),
    /** 各台装到哪一步（条上没画的那几台）。 */
    val deploying: List<HostPart> = emptyList(),
    val notices: List<String> = emptyList(),
    val truncated: Boolean = false,
    /** 一行都还没有、又有台在读（或首屏那一句核心还没交）⇒ 骨架。 */
    val skeleton: Boolean = true,
    val empty: Empty = Empty.NONE,
    /** [Empty.NO_SESSIONS] 时写的那一句（核心照各台的成品与报完了没有合的，桌面首屏同一份）：各台都报完才是「无会话」。 */
    val fleet: FleetLines? = null,
    /** 搜内容那一份（点了「搜内容「{q}」」之后；换词就收掉）。 */
    val content: ContentUi? = null,
) {
    val rows: List<ChatRow> get() = sections.flatMap { it.rows }

    /** 展开一组：并好的那一列里属于它的那几行（次序照并好的）。 */
    fun rowsOf(g: ChatGroup): List<ChatRow> = rows.filter { it.hostId == g.hostId && it.group == g.group.key }
}

/**
 * 会话屏：机器表里勾上的每台各一份 [HostChats]，几列并成一列、切段、按目录时各台的组并成一列都由核心做（[ColumnFace]，本机后端并历史页那一份），
 * 这里照它摆。筛选改一项各台马上重问；搜标题停手 [QUERY_DEBOUNCE_MS] 再问。手指按着 / 在滚时对外那一份冻住（[hold]）。
 */
@OptIn(FlowPreview::class)
class ChatsBoard(
    /** 当前机器（它的行不写机器小标签）。 */
    private val current: String,
    hosts: Flow<List<HostName>>,
    private val make: (HostName, CoroutineScope) -> HostChats,
    /** 几台搜内容问一圈、合成一份（嵌的 Rust 核心那一步，[SearchMerge]；生产上 `CoreResident.searchAll`）。 */
    private val searchAll: suspend (String) -> String,
    scope: CoroutineScope? = null,
    /** 首屏那一句（`HostBackends.empty`）；还没交 ⇒ `null`。 */
    private val empty: Flow<FleetLines?> = flowOf(null),
) : ViewModel() {
    private val scope = scope ?: viewModelScope
    private val filters = MutableStateFlow(Filters())
    private val query = MutableStateFlow<String?>(null)
    private val ssh = MutableStateFlow<Map<String, HostLink>>(emptyMap())
    private val table = MutableStateFlow<List<HostName>>(emptyList())
    private val boards = MutableStateFlow<List<HostChats>>(emptyList())
    private val jobs = mutableMapOf<String, Pair<HostChats, CoroutineScope>>()
    private val content = MutableStateFlow<ContentUi?>(null)
    private var contentJob: Job? = null
    private val held = MutableStateFlow(false)

    /** 展开了分叉的那几行（哪台 · 会话 id）：换筛选 · 换词不清；app 重启收起。 */
    private val forks = MutableStateFlow<Set<Pair<String, String>>>(emptySet())
    private val _ui = MutableStateFlow(ChatsUi())
    private var latest = ChatsUi()

    /** 对外那一份：[hold] 与 [release] 之间不换。 */
    val ui: StateFlow<ChatsUi> = _ui.asStateFlow()

    /** 此刻勾上的几台（屏上每台建一条 SSH 持有）。 */
    val checked: StateFlow<List<HostChats>> = boards.asStateFlow()

    init {
        this.scope.launch { hosts.collect { table.value = it } }
        this.scope.launch { combine(table, filters) { t, f -> t.filter { it.id !in f.unchecked } }.collect(::keep) }
        this.scope.launch {
            combine(filters, query.debounce { if (it == null) 0 else QUERY_DEBOUNCE_MS }) { f, q -> f.ask(q) }.collect { a -> boards.value.forEach { it.ask(a) } }
        }
        this.scope.launch {
            boards
                .map { bs -> if (bs.isEmpty()) flowOf(emptyList()) else combine(bs.map { it.state }) { it.toList() } }
                .collectLatest { snaps ->
                    combine(snaps, ssh, combine(filters, forks, ::Pair), combine(query, content, ::Pair), combine(table, empty, ::Pair)) { s, l, (f, o), (q, c), (t, e) ->
                        chatsView(s.map { hostPart(it, l[it.hostId]) }, current, t, f, q, e, o).copy(content = c)
                    }.collect { v ->
                        latest = v
                        if (!held.value) _ui.value = v
                    }
                }
        }
    }

    private fun keep(want: List<HostName>) {
        val ids = want.map { it.id }.toSet()
        (jobs.keys - ids).forEach { id -> jobs.remove(id)?.second?.cancel() }
        val ask = filters.value.ask(query.value)
        boards.value =
            want.map { h ->
                jobs
                    .getOrPut(h.id) {
                        val s = scope + SupervisorJob(scope.coroutineContext[Job])
                        make(h, s).also { it.ask(ask) } to s
                    }.first
            }
    }

    fun filters(change: (Filters) -> Filters) = filters.update(change)

    /** 点「分叉 N」：展开 / 收起那一行的分叉（核心重摆，不重问那台）。 */
    fun toggleForks(
        hostId: String,
        sessionId: String,
    ) = forks.update { o -> (hostId to sessionId).let { if (it in o) o - it else o + it } }

    /** 搜标题：空串 ⇒ 收起（`null`）。 */
    fun query(q: String?) {
        val next = q?.takeIf { it.isNotBlank() }
        if (next != query.value) {
            contentJob?.cancel()
            content.value = null
        }
        query.value = next
    }

    /**
     * 搜内容：勾上的那几台交核心问一圈 `history-search`、合成一份（[SearchMerge]，本机后端扇出完调的同一份合法），照合好的排；
     * 这里只问核心一次，不交哪一台当信差。
     */
    fun searchContent() {
        val q = query.value ?: return
        val hosts = boards.value
        contentJob?.cancel()
        content.value = ContentUi(q)
        contentJob =
            scope.launch {
                val asked = hosts.map { h -> NeedsFace.Host(h.handle(), h.hostId) }
                val input = SearchMerge.input(q, asked, DEFAULT_CALL_MS)
                content.value = contentOf(q, hosts, current, input, searchAll(input))
            }
    }

    /** 这台 SSH 那一层此刻的样子（屏上每台一条持有）。 */
    fun ssh(
        hostId: String,
        link: HostLink,
    ) = ssh.update { it + (hostId to link) }

    fun chats(hostId: String): HostChats? = jobs[hostId]?.first

    /** 手指按着 / 在滚：对外那一份冻住。 */
    fun hold() {
        held.value = true
    }

    /** 松手：换成最新的那一份。 */
    fun release() {
        held.value = false
        _ui.value = latest
    }

    companion object {
        const val QUERY_DEBOUNCE_MS = 300L
    }
}

/**
 * 核心问一圈合好的那一份（[SearchMerge]）⇒ 屏上那一份：答了没答上 · 没答上那几台那一句（叫出那台）· 读不动几份 · 只按标题的那几家都由核心写，这里照摆。
 * 出不出结果头那一句只照核心那一格（一台都没答上 ⇒ 核心不写）。
 */
private fun contentOf(
    q: String,
    hosts: List<HostChats>,
    current: String,
    input: String,
    merged: String,
): ContentUi {
    val byId = hosts.associate { it.hostId to it.machine }
    val r =
        SearchMerge.of(merged)
            ?: return ContentUi(q, searching = false, problem = unreadableReply(byId[current] ?: current, Commands.HistorySearch.NAME, input))
    val tagged = hosts.size > 1
    return ContentUi(
        query = q,
        searching = false,
        summary = r.summary,
        empty = r.empty,
        rows =
            r.sessions.map { row ->
                val id = row.origin
                ContentRow(id, byId[id].takeIf { tagged && id != current }, row)
            },
        lines = r.down.map { it.said } + r.notes,
    )
}

/**
 * 几台 ⇒ 一屏。[parts] 照机器表先后（只有勾上的）；[table] 是整张机器表（筛选抽屉里那一列）。
 * 机器小标签：勾上的不止一台、行又不在 [current] 上 ⇒ 写那台的名字。
 */
internal fun chatsView(
    parts: List<HostPart>,
    current: String,
    table: List<HostName>,
    filters: Filters,
    query: String?,
    /** 首屏那一句（核心交的；还没交 ⇒ `null`：不说「无会话」，照在读画骨架）。 */
    face: FleetLines?,
    /** 展开了分叉的那几行（哪台 · 会话 id）。 */
    open: Set<Pair<String, String>> = emptySet(),
): ChatsUi {
    val multi = parts.size > 1
    val tag = { p: HostPart -> p.machine.takeIf { multi && p.hostId != current } }
    val cut = bandsOf(parts, tag, filters.banded(query))
    val (pinned, bands, groupLines) = cut
    val placed = (pinned + bands.flatMap { it.rows }).map { it.hostId to it.sessionId }.toSet()
    val none = parts.all { it.rows.isEmpty() } && placed.isEmpty()
    // 并 · 切段 · 分叉挂父 · 组的先后都在核心；交回第几台第几项与它在分叉树里的样子，这里照它摆那台那一行。
    val ask =
        ChatsColumnAsk(
            parts.map { p -> ColumnHost(p.machine, p.rows.map { ColumnRow(it.at, it.section, (it.hostId to it.sessionId) in placed, it.sessionId, it.parent, it.canDelete) }, p.groups.map { it.order }) },
            parts.flatMapIndexed { i, p -> open.filter { it.first == p.hostId }.map { ColumnFork(i, it.second) } },
        )
    val column = ColumnFace.of(ask, CoreResident::chatsColumn)
    // 删除确认那一句也是核心写好的（一行一句；组里有、清单里没有的那一条另一句），这里照会话对回那一行。
    val asks =
        parts.zip(column.asks).associate { (p, a) ->
            val byRow =
                p.rows
                    .map { it.sessionId }
                    .zip(a.rows)
                    .toMap()
            p.hostId to (byRow to a.unlisted)
        }
    val asked = { r: ChatRow -> asks[r.hostId]?.let { (rows, unlisted) -> r.copy(deleteAsk = rows[r.sessionId] ?: unlisted) } ?: r }
    val row = { l: ColumnLine ->
        parts[l.host].let { p -> asked(p.rows[l.at]).copy(machineTag = tag(p), nest = Nest(l.child, l.forks, l.forksOpen, l.orphan, l.forksText)) }
    }
    val sections = column.sections.map { s -> ChatSection(s.title, s.rows.map(row)) }
    val groups = column.groups.map { a -> parts[a.host].let { p -> ChatGroup(p.hostId, p.groups[a.at], tag(p)) } }
    val words = parts.associate { it.hostId to it.word }
    // 机器表还没读到（一台都没有、又没去勾）也算在读。
    val loading = parts.any { it.loading } || (parts.isEmpty() && !filters.active)
    val empty = emptyOf(none, loading, filters.active || query != null, face)
    return ChatsUi(
        filters = filters,
        query = query,
        choices = table.map { HostChoice(it.id, it.label, it.id !in filters.unchecked, words[it.id]) },
        sections = sections,
        groups = groups,
        pinned = pinned.map(asked),
        bands = bands.map { b -> b.copy(rows = b.rows.map(asked)) },
        hiddenGroup = cut.hidden,
        bars = parts.mapNotNull { it.bar },
        deploying = parts.filter { it.bar == null && it.deploying != null },
        notices = (parts.flatMap { listOfNotNull(it.notice) + it.groupLines } + groupLines).distinct(),
        truncated = parts.any { it.truncated },
        skeleton = none && empty == Empty.NONE,
        empty = empty,
        fleet = face,
    )
}

/**
 * 空着时说哪一句：有行 · 在读 ⇒ 不说；带筛选 · 在搜 ⇒ 无匹配；没筛选 ⇒ 照核心那一句（各台报完才是「无会话」），它还没交 ⇒ 不说（当在读）。
 */
private fun emptyOf(
    none: Boolean,
    loading: Boolean,
    asked: Boolean,
    face: FleetLines?,
): Empty =
    when {
        !none || loading -> Empty.NONE
        asked -> Empty.NO_MATCH
        face == null -> Empty.NONE
        else -> Empty.NO_SESSIONS
    }

/** 固定那一段 · 各组那几段 · 合好的那一份里没读全的那几句 · 隐藏组的记录。 */
private data class Banded(
    val pinned: List<ChatRow>,
    val bands: List<GroupBand>,
    val lines: List<String>,
    val hidden: HereGroup? = null,
)

/**
 * 各台那一片（照机器表先后）交核心照组 id 合一次（[GroupsFace]，本机后端 `groups-read` 那一份合法）：一组一段，
 * 组员照台接、行带那台的机器小标签；固定的各台照先后接。[banded] 为假 ⇒ 只要没读全的那几句。
 */
private fun bandsOf(
    parts: List<HostPart>,
    tag: (HostPart) -> String?,
    banded: Boolean,
): Banded {
    val answered = parts.mapNotNull { p -> p.slice?.let { p.hostId to it.raw } }
    if (answered.isEmpty()) return Banded(emptyList(), emptyList(), emptyList())
    val merged = GroupsFace.of(answered, CoreResident::groupsMerge)
    val lines = Groups.unread(merged)
    val hidden = HiddenMove.groupOf(merged)
    if (!banded) return Banded(emptyList(), emptyList(), lines, hidden)
    val byId = parts.associateBy { it.hostId }
    val row = { m: GroupMember ->
        byId[m.origin]?.let { p -> p.slice?.row(p.hostId, m)?.copy(machineTag = tag(p)) }
    }
    val bands =
        merged.groups.map { g ->
            val hosts = g.members.map { it.origin }.distinct()
            GroupBand(g.id, g.kind, g.title, g.counts.map { it.text }, g.members.mapNotNull(row), hosts.singleOrNull()?.let { byId[it] }?.let(tag))
        }
    return Banded(merged.pinned.mapNotNull(row), bands, lines, hidden)
}
