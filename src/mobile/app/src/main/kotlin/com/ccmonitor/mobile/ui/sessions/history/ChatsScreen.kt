@file:Suppress("MatchingDeclarationName") // 会话屏的 composable 与它的测试标签放一处

package com.ccmonitor.mobile.ui.sessions.history

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.InputChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.claude.link.Deploying
import com.ccmonitor.mobile.core.claude.link.ListSort
import com.ccmonitor.mobile.core.claude.link.Toned
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.feedback.ErrorLine
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.ui.theme.ink
import com.ccmonitor.mobile.core.ui.theme.monoSmall
import com.ccmonitor.mobile.core.wire.gen.GroupKind
import com.ccmonitor.mobile.core.wire.gen.MachineFix
import com.ccmonitor.mobile.core.wire.gen.MachineFixButton
import com.ccmonitor.mobile.core.wire.gen.SearchHit
import com.ccmonitor.mobile.core.wire.gen.SessionDot
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.ui.common.BarLook
import com.ccmonitor.mobile.ui.common.CopyDetailButton
import com.ccmonitor.mobile.ui.common.EditHostButton
import com.ccmonitor.mobile.ui.common.FixActs
import com.ccmonitor.mobile.ui.common.MachineBarView
import com.ccmonitor.mobile.ui.common.STRING_SET_SAVER
import com.ccmonitor.mobile.ui.common.StatusDot
import com.ccmonitor.mobile.ui.common.fixAction
import com.ccmonitor.mobile.ui.common.rememberKeySwitch

/** 屏上几处的测试标签。 */
object ChatsTags {
    const val LIST = "chats-list"
    const val EMPTY = "chats-empty"
    const val DEPLOYED = "chats-deployed"
    const val HIDDEN = "chats-hidden"
    const val SHOW_HIDDEN = "chats-show-hidden"
    const val SKELETON = "chats-skeleton"
    const val CHIP = "chats-chip"
    const val SEARCH = "chats-search"
    const val SEARCH_CONTENT = "chats-search-content"
    const val RENAME = "chats-rename"
    const val FORKS = "chats-forks"
    const val UNREAD = "chats-unread"
}

/** 一屏上点下去的那几件事（交给板 · 导航）。 */
class ChatsActions(
    val open: (hostId: String, sessionId: String) -> Unit,
    /** 搜内容的一处命中：落到那一处（命中那一行的字节起点 · 落在哪张工具卡里）。 */
    val openAt: (hostId: String, sessionId: String, at: Long, tool: String?) -> Unit,
    val menu: (ChatRow) -> Unit,
    /** 一台顶上那一条的［重试］/［重新连接］。 */
    val retry: (HostBar) -> Unit,
    val deploy: (hostId: String) -> Unit,
    val filters: ((Filters) -> Filters) -> Unit,
    /** 按目录展开后第一项：在那台那个目录里新建会话。 */
    val newInDir: (hostId: String, cwd: String) -> Unit,
    /** 「搜内容「{q}」」那一行。 */
    val searchContent: () -> Unit,
    /** 条下那一颗［编辑］：进那一台的编辑页。 */
    val editHost: (hostId: String) -> Unit = {},
    /** 父行那一格「分叉 N」：就地展开 / 收起它的分叉。 */
    val toggleForks: (hostId: String, sessionId: String) -> Unit = { _, _ -> },
)

/**
 * 会话屏的列表：顶上生效的筛选（chip，点一颗去掉）· 各台的条 · 注解没并上那一句，下面几台并好的一段一段（按目录 ⇒ 一个目录一行，点开就地展开）。
 * 第一次读画骨架（不转圈）；一行都没有 ⇒ 「无会话记录」或「无匹配」＋［清除筛选］。
 */
@Composable
fun ChatsScreen(
    ui: ChatsUi,
    act: ChatsActions,
    listState: LazyListState,
    modifier: Modifier = Modifier,
) {
    var open by rememberSaveable(stateSaver = STRING_SET_SAVER) { mutableStateOf(emptySet<String>()) }
    // 组那几段点过的（收展跟缺省反着，见 GroupBand.folded）。
    var flipped by rememberSaveable(stateSaver = STRING_SET_SAVER) { mutableStateOf(emptySet<String>()) }
    LazyColumn(modifier.fillMaxSize().testTag(ChatsTags.LIST), state = listState) {
        item { Chips(ui, act.filters) }
        items(ui.bars, key = { "bar-${it.hostId}" }) { HostBarRow(it, act.retry, act.deploy, act.editHost) }
        items(ui.deploying, key = { "deploying-${it.hostId}" }) { p ->
            when (val d = p.deploying) {
                is Deploying.Done -> Text(d.text, style = monoSmall, modifier = Modifier.padding(16.dp).testTag(ChatsTags.DEPLOYED))
                else -> Unit
            }
        }
        ui.notices.forEach { n -> item { Text(n, style = monoSmall, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) } }
        body(ui, act, open, flipped, { id -> flipped = if (id in flipped) flipped - id else flipped + id }) { id -> open = if (id in open) open - id else open + id }
        if (ui.truncated && ui.content == null) item { Text(copyText("history.list.truncated"), style = monoSmall, modifier = Modifier.padding(16.dp)) }
    }
}

/**
 * 列表本体：搜内容那一份 · 「搜内容「{q}」」· 骨架 · 空 · 按目录 · 按时间（固定 · 各组 · 按天）。[onToggle] 展开 / 收起一个目录；
 * [flipped] · [onFlip]：组那几段点过的那几段 · 点一段。
 */
private fun LazyListScope.body(
    ui: ChatsUi,
    act: ChatsActions,
    open: Set<String>,
    flipped: Set<String>,
    onFlip: (String) -> Unit,
    onToggle: (String) -> Unit,
) {
    ui.content?.let { c ->
        contentHits(c, act)
        return
    }
    ui.query?.let { q -> item(key = "search-content") { SearchContentRow(q, act.searchContent) } }
    when {
        ui.skeleton -> items(SKELETON_ROWS) { SkeletonRow() }
        ui.empty != Empty.NONE -> item { EmptyView(ui, act.filters) }
        ui.filters.view == ChatsView.DIR -> for (g in ui.groups) group(g, g.id in open, ui, act) { onToggle(g.id) }
        else -> {
            pinned(ui.pinned, act)
            for (b in ui.bands) band(b, b.folded(flipped), act) { onFlip(b.id) }
            for (s in ui.sections) section(s, act)
        }
    }
}

/** 固定的那一段（最前）：段头是骨架字，段里照行画。 */
private fun LazyListScope.pinned(
    rows: List<ChatRow>,
    act: ChatsActions,
) {
    if (rows.isEmpty()) return
    item(key = "pinned-head") { SectionHeader(copyText("sessionState.pinned.head")) }
    items(rows, key = { "pin-${it.hostId}\n${it.sessionId}" }) { r -> SessionRow(r, act) }
}

/**
 * 一组一段：段头 ＝ 机器小标签 ·（隐藏组：隐藏图标）· 那台写好的组名 · 计数那几句（用分隔符连）· 收展箭头，点它收起 / 展开；
 * 展开着 ⇒ 段里是组员。每一组同一份画法，只照 `kind` 换图标。
 */
private fun LazyListScope.band(
    b: GroupBand,
    folded: Boolean,
    act: ChatsActions,
    onFlip: () -> Unit,
) {
    item(key = "band-${b.id}") {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(onClick = onFlip)
                .padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            b.machineTag?.let { MachineTag(it) }
            if (b.kind == GroupKind.HIDDEN) PhIcon(Ph.EyeSlash, contentDescription = null, size = Touch.iconInline, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
                (listOf(b.title) + b.heads).joinToString(copyText("kit.text.sep")),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            PhIcon(if (folded) Ph.CaretRight else Ph.CaretDown, contentDescription = null, size = Touch.iconInline, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    if (folded) return
    items(b.rows, key = { "in-band-${b.id}\n${it.hostId}\n${it.sessionId}" }) { r -> SessionRow(r, act) }
}

/** 生效着的筛选排一排（机器 · 时间 · 排序 · 显示已隐藏），点一颗去掉那一条；没有就不画。 */
@Composable
private fun Chips(
    ui: ChatsUi,
    onFilters: ((Filters) -> Filters) -> Unit,
) {
    val f = ui.filters
    val chips =
        buildList {
            if (f.unchecked.isNotEmpty()) {
                add(ui.choices.filter { it.checked }.joinToString(copyText("kit.text.sep")) { it.label } to { x: Filters -> x.copy(unchecked = emptySet()) })
            }
            f.withinDays?.let { add(withinLabel(it) to { x: Filters -> x.copy(withinDays = null) }) }
            f.sort?.let { add(sortLabel(it) to { x: Filters -> x.copy(sort = null) }) }
            if (f.hidden) add(copyText("history.filter.showHidden") to { x: Filters -> x.copy(hidden = false) })
        }
    if (chips.isEmpty()) return
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        chips.forEach { (label, drop) ->
            InputChip(
                selected = true,
                onClick = { onFilters(drop) },
                label = { Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                trailingIcon = { PhIcon(Ph.X, contentDescription = null, size = Touch.iconInline) },
                modifier = Modifier.testTag(ChatsTags.CHIP),
            )
        }
    }
}

internal fun withinLabel(days: Int): String = if (days == WEEK) copyText("history.filter.time7d") else copyText("history.filter.time30d")

internal fun sortLabel(s: ListSort): String =
    when (s) {
        ListSort.ACTIVITY -> copyText("history.filter.sortActivity")
        ListSort.CREATED -> copyText("history.filter.sortCreated")
    }

@Composable
private fun EmptyView(
    ui: ChatsUi,
    onFilters: ((Filters) -> Filters) -> Unit,
) {
    Column(Modifier.padding(16.dp).testTag(ChatsTags.EMPTY)) {
        when (ui.empty) {
            // 核心合好的那一句（各台报完才是「无会话」；还在连 · 未计入的那几台在下一行）。
            Empty.NO_SESSIONS ->
                ui.fleet?.let { face ->
                    Text(face.line, style = MaterialTheme.typography.bodyMedium)
                    if (face.hint.isNotEmpty()) Text(face.hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            Empty.NO_MATCH -> {
                Text(ui.query?.let { copyText("kit.menu.noMatch", "q" to it) } ?: copyText("history.list.noMatch"), style = MaterialTheme.typography.bodyMedium)
                if (ui.filters.active) {
                    SecondaryButton(onClick = { onFilters { Filters(view = it.view) } }) { Text(copyText("history.list.clearFilter")) }
                }
            }
            Empty.NONE -> Unit
        }
    }
}

private fun LazyListScope.section(
    s: ChatSection,
    act: ChatsActions,
) {
    s.title?.let { t -> item { SectionHeader(t) } }
    items(s.rows, key = { "${it.hostId}\n${it.sessionId}" }) { r -> SessionRow(r, act) }
}

/** 「搜内容「{q}」」：列表最上一行，点了各台搜会话内容。 */
@Composable
private fun SearchContentRow(
    q: String,
    onClick: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = Touch.rowSetting)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp)
            .testTag(ChatsTags.SEARCH_CONTENT),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        PhIcon(Ph.MagnifyingGlass, contentDescription = null, size = Touch.iconInline, tint = LocalAppTokens.current.accent)
        Text(copyText("mobChats.search.content", "q" to q), style = MaterialTheme.typography.bodyMedium, color = LocalAppTokens.current.accent, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** 搜内容那一份：合好的那一句 · 没答的台等几句 · 每个会话一块（后端给的那几处命中 ＋「+N 处」）；还在问 ⇒ 搜索中 ＋ 骨架。 */
private fun LazyListScope.contentHits(
    c: ContentUi,
    act: ChatsActions,
) {
    item(key = "content-head") {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
            Text(c.summary ?: if (c.searching) copyText("history.search.searching") else copyText("mobChats.search.content", "q" to c.query), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            c.lines.forEach { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            c.problem?.let { p ->
                ErrorLine(p.text)
                CopyDetailButton(p.text, p.detail)
            }
        }
    }
    when {
        c.searching -> items(SKELETON_HITS) { SkeletonRow() }
        c.empty != null -> item { Text(c.empty, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(16.dp).testTag(ChatsTags.EMPTY)) }
        else -> items(c.rows, key = { "hit-${it.hostId}\n${it.row.sessionId}" }) { HitsBlock(it, act) }
    }
}

/** 点块头 · 「+N 处」：打开那条会话（落在最新处）。 */
internal fun ChatsActions.openBlock(h: ContentRow) = open(h.hostId, h.row.sessionId)

/** 点一处命中：打开那条会话、落到那一处。 */
internal fun ChatsActions.openHit(
    h: ContentRow,
    hit: SearchHit,
) = openAt(h.hostId, h.row.sessionId, hit.offset, hit.tool)

/** 一个会话的命中：标题 · 时刻（机器小标签在前）／ 每处命中一行（命中的字强调）／ 还有几处。点一处命中落到那一处，点别处打开那条会话。 */
@Composable
private fun HitsBlock(
    h: ContentRow,
    act: ChatsActions,
) {
    val r = h.row
    Column(Modifier.fillMaxWidth().clickable { act.openBlock(h) }.padding(horizontal = 16.dp, vertical = 8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            h.machineTag?.let { MachineTag(it) }
            Text(r.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = rowTitle(), modifier = Modifier.weight(1f))
            Text(r.atText, style = monoSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        val accent = LocalAppTokens.current.accent
        r.hits.forEach { hit ->
            Text(
                buildAnnotatedString {
                    append(hit.before)
                    withStyle(SpanStyle(color = accent, fontWeight = FontWeight.SemiBold)) { append(hit.matched) }
                    append(hit.after)
                },
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().clickable { act.openHit(h, hit) }.padding(top = 4.dp),
            )
        }
        r.moreText?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = accent, modifier = Modifier.padding(top = 4.dp)) }
    }
}

/** 一个目录一行；展开着 ⇒ 下面先「在此目录新建会话」，再那组的会话（一行只标题 ＋ 时刻）。 */
private fun LazyListScope.group(
    g: ChatGroup,
    open: Boolean,
    ui: ChatsUi,
    act: ChatsActions,
    onToggle: () -> Unit,
) {
    item(key = "group-${g.id}") { GroupRow(g, open, onToggle) }
    if (!open) return
    item(key = "new-${g.id}") {
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = Touch.rowSetting)
                .clickable { act.newInDir(g.hostId, g.group.projectPath) }
                .padding(start = 44.dp, end = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            PhIcon(Ph.Plus, contentDescription = null, size = Touch.iconInline, tint = LocalAppTokens.current.accent)
            Text(copyText("history.menu.newInDir"), style = MaterialTheme.typography.bodyMedium, color = LocalAppTokens.current.accent)
        }
    }
    items(ui.rowsOf(g), key = { "in-${g.id}\n${it.sessionId}" }) { r ->
        DotRow(r.dot, r.status.text, onClick = { act.open(r.hostId, r.sessionId) }, onLongClick = { act.menu(r) }, indent = indentOf(r)) {
            if (r.starred) PhIcon(Ph.Star, contentDescription = null, size = Touch.iconInline, tint = LocalAppTokens.current.warn)
            Text(r.label, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
            // 一层那一形：「分叉 N ▸」· 未读在时刻前面（桌面 compact 同一处）。
            ForkToggle(r, act)
            r.unread?.let { UnreadBadge(it) }
            r.atText?.let { Text(it, style = monoSmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
    }
}

/** 组那一行：目录短名 · 时刻 ／ 机器小标签 · 几条（读不了 ⇒ 加载失败）／ 路径（等宽）；有在跑的画点。 */
@Composable
private fun GroupRow(
    g: ChatGroup,
    open: Boolean,
    onToggle: () -> Unit,
) {
    val h = g.group
    DotRow(SessionDot.RUNNING.takeIf { h.hasLive == true }, null, onClick = onToggle) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(h.projectName, maxLines = 1, overflow = TextOverflow.Ellipsis, style = rowTitle(), modifier = Modifier.weight(1f))
                h.atText?.let { Text(it, style = monoSmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                g.machineTag?.let { MachineTag(it) }
                if (h.failed != null) {
                    Text(copyText("history.group.failed"), style = MaterialTheme.typography.bodySmall, color = LocalAppTokens.current.errorText)
                } else {
                    Text(h.countText, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            Text(h.projectPath, style = monoSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        PhIcon(if (open) Ph.CaretDown else Ph.CaretRight, contentDescription = null, size = Touch.iconInline, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun SessionRow(
    r: ChatRow,
    act: ChatsActions,
) {
    DotRow(r.dot, r.status.text, onClick = { act.open(r.hostId, r.sessionId) }, onLongClick = { act.menu(r) }, indent = indentOf(r)) {
        Column(Modifier.weight(1f)) {
            // 第一层：★ · 标题 · 未读 · 时刻；第二层：机器小标签 · 状态字 · 目录短名 · 家牌 ·「已隐藏」·「分叉自其他会话」·「分叉 N ▸」（有的才写，用 · 连）。
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (r.starred) PhIcon(Ph.Star, contentDescription = null, size = Touch.iconInline, tint = LocalAppTokens.current.warn)
                Text(r.label, maxLines = 1, overflow = TextOverflow.Ellipsis, style = rowTitle(), modifier = Modifier.weight(1f))
                r.unread?.let { UnreadBadge(it) }
                r.atText?.let { Text(it, style = monoSmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
            SecondLine(r, act)
        }
    }
}

/** 第二层：机器小标签在最前，状态字（带语气）跟着，其余几格淡字，用 ` · ` 连；父行末尾一格「分叉 N ▸」。 */
@Composable
private fun SecondLine(
    r: ChatRow,
    act: ChatsActions,
) {
    val rest = listOfNotNull(r.project, r.agentTag, r.hidden?.let { copyText("history.row.hidden") }, copyText("history.row.orphan").takeIf { r.nest.orphan })
    Row(verticalAlignment = Alignment.CenterVertically) {
        r.machineTag?.let { MachineTag(it) }
        StatusText(r.status)
        val tail = rest.joinToString(copyText("kit.text.sep"))
        if (tail.isNotEmpty()) {
            Text(
                copyText("kit.text.sep") + tail,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = if (r.hidden != null) Modifier.weight(1f, fill = false).testTag(ChatsTags.HIDDEN) else Modifier.weight(1f, fill = false),
            )
        }
        if (r.nest.forks > 0) {
            Text(copyText("kit.text.sep"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            ForkToggle(r, act)
        }
    }
}

/**
 * 「分叉 N ▸ / ▾」：只这一格开合那一行的分叉（行的其余部分照旧打开 · 长按菜单）。淡字、不画按钮框，热区补到 [Touch.target] 高。
 * 这一列里没有分叉自它的 ⇒ 不画。
 */
@Composable
private fun ForkToggle(
    r: ChatRow,
    act: ChatsActions,
) {
    if (r.nest.forks <= 0) return
    val tint = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier
            .heightIn(min = Touch.target)
            .clickable { act.toggleForks(r.hostId, r.sessionId) }
            .testTag(ChatsTags.FORKS),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(r.nest.forksText.orEmpty(), style = MaterialTheme.typography.bodySmall, color = tint, maxLines = 1)
        PhIcon(if (r.nest.forksOpen) Ph.CaretDown else Ph.CaretRight, contentDescription = null, size = Touch.iconInline, tint = tint)
    }
}

/** 挂在展开了的父下 ⇒ 整行（连状态点）缩一层；分叉的分叉也只缩这一层。 */
private fun indentOf(r: ChatRow): Dp = if (r.nest.child) FORK_INDENT else 0.dp

/** 机器小标签（等宽小字、底色一块）。 */
@Composable
internal fun MachineTag(name: String) {
    val tokens = LocalAppTokens.current
    Text(
        name,
        style = monoSmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 1,
        modifier = Modifier.padding(end = 6.dp).background(tokens.bg2, RoundedCornerShape(tokens.radius.s)).padding(horizontal = 4.dp),
    )
}

/** 未读那一颗（桌面标签页那颗的样子：强调色底 · 圆角 · 字原样）；字是会话簿里那台写好的那一格，[ChatRow.unread]。 */
@Composable
internal fun UnreadBadge(said: String) {
    val tokens = LocalAppTokens.current
    Text(
        said,
        style = MaterialTheme.typography.labelSmall,
        color = MaterialTheme.colorScheme.onPrimary,
        maxLines = 1,
        modifier = Modifier.testTag(ChatsTags.UNREAD).background(tokens.accent, RoundedCornerShape(tokens.radius.xl)).padding(horizontal = 6.dp),
    )
}

/** 一台顶上那一条：机器条那一个组件画（[MachineBarView]）；跳板坏了（改哪一台能修好）⇒ 条下再给［编辑］。历史屏 · 会话栏屏同一条。 */
@Composable
internal fun HostBarRow(
    b: HostBar,
    retry: (HostBar) -> Unit,
    deploy: (hostId: String) -> Unit,
    editHost: (hostId: String) -> Unit,
) {
    val look = barLook(b)
    val useKey = rememberKeySwitch(b.hostId)
    val acts = FixActs({ retry(b) }, { deploy(b.hostId) }, { editHost(b.hostId) }, useKey)
    MachineBarView(look, look.fix?.fix?.let { fixAction(it, acts) })
    if (b.edit != null) Box(Modifier.padding(horizontal = 16.dp)) { EditHostButton(b.edit, editHost) }
}

/**
 * 顶条 ⇒ 机器条那一份样子（同一个组件画）：按钮是成品点名的那一颗（装一次会好 ⇒ ［安装］/［更新］）；
 * 没点名、又不在忙 ⇒ ［重试］（手机这一侧那几样——SSH 那层接不上 · 清单读不出——也照它）。
 */
internal fun barLook(b: HostBar): BarLook {
    val retry = MachineFixButton(MachineFix.RETRY, copyText("front.act.retry"))
    val fix = b.fix ?: retry.takeIf { b.tone != Tone.BUSY }
    return BarLook(b.problem.text, b.tone, fix, b.progress, b.problem.detail)
}

@Composable
internal fun SectionHeader(text: String) {
    Text(text, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp))
}

@Composable
internal fun StatusText(s: Toned) {
    // 状态字回 `--text-2`，只有需手动那句琥珀、出错那句红字；在跑不用强调色当字色（那是状态点的事）。
    Text(s.text, color = s.tone.ink(MaterialTheme.colorScheme.onSurfaceVariant), style = MaterialTheme.typography.bodySmall)
}

/** 行标题：正文字号 600。 */
@Composable
internal fun rowTitle() = MaterialTheme.typography.titleSmall

/** 骨架一行（两条灰块），不转圈。 */
@Composable
internal fun SkeletonRow() {
    val c = MaterialTheme.colorScheme.surfaceContainerHigh
    val shape = RoundedCornerShape(LocalAppTokens.current.radius.s)
    Column(
        Modifier
            .fillMaxWidth()
            .heightIn(min = Touch.rowDouble)
            .padding(start = 44.dp, end = 16.dp, top = 12.dp)
            .testTag(ChatsTags.SKELETON),
    ) {
        Box(Modifier.fillMaxWidth(SKELETON_TITLE).height(12.dp).background(c, shape))
        Box(
            Modifier
                .padding(top = 8.dp)
                .fillMaxWidth(SKELETON_SUB)
                .height(10.dp)
                .background(c, shape),
        )
    }
}

/**
 * 一行：行首一颗状态点（固定一列宽）＋ 内容。双行（标题 ＋ 状态字），行高照适配层 [Touch.rowDouble]。
 * [label] 是点的读屏名（那一行的状态字）。[dot] 为 `null`（组那一行没有在跑的）⇒ 只占那一列、不画。
 */
@OptIn(ExperimentalFoundationApi::class) // combinedClickable：点行打开，长按 ＝ 菜单
@Composable
internal fun DotRow(
    dot: SessionDot?,
    label: String?,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
    /** 行首多缩的那一截（分叉挂在父下的那一层）。 */
    indent: Dp = 0.dp,
    content: @Composable RowScope.() -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = Touch.rowDouble)
            .combinedClickable(onClick = onClick, onLongClick = onLongClick)
            .padding(start = 16.dp + indent, end = 16.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (dot != null) StatusDot(dot, label.orEmpty()) else Spacer(Modifier.size(LocalAppTokens.current.dotSize))
        content()
    }
}

private val FORK_INDENT = 24.dp
internal const val WEEK = 7
internal const val MONTH = 30
private const val SKELETON_ROWS = 8
private const val SKELETON_HITS = 4
private const val SKELETON_TITLE = 0.6f
private const val SKELETON_SUB = 0.4f
