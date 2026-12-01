package com.ccmonitor.mobile.ui.sessions.bar

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.ui.theme.monoSmall
import com.ccmonitor.mobile.ui.common.STRING_SET_SAVER
import com.ccmonitor.mobile.ui.sessions.history.DotRow
import com.ccmonitor.mobile.ui.sessions.history.HostBar
import com.ccmonitor.mobile.ui.sessions.history.HostBarRow
import com.ccmonitor.mobile.ui.sessions.history.MachineTag
import com.ccmonitor.mobile.ui.sessions.history.SkeletonRow
import com.ccmonitor.mobile.ui.sessions.history.StatusText
import com.ccmonitor.mobile.ui.sessions.history.UnreadBadge
import com.ccmonitor.mobile.ui.sessions.history.rowTitle

/** 屏上几处的测试标签。 */
object BarTags {
    const val LIST = "bar-list"
    const val EMPTY = "bar-empty"
}

/** 栏屏上点下去的那几件事。 */
class BarActions(
    val open: (hostId: String, sessionId: String) -> Unit,
    /** 一台顶上那一条的［重试］/［重新连接］。 */
    val retry: (HostBar) -> Unit,
    val deploy: (hostId: String) -> Unit,
    /** 条下那一颗［编辑］：进那一台的编辑页。 */
    val editHost: (hostId: String) -> Unit,
)

/**
 * 会话栏屏的列表：各台的条 · 组那一问没读全那几句，下面照核心那一份栏一行一行画（收展之后的，[shownLines]）。
 * 第一次读画骨架；一行都没有、各台都有结局 ⇒ 核心首屏那一句。
 */
@Composable
fun BarScreen(
    ui: BarUi,
    act: BarActions,
    modifier: Modifier = Modifier,
) {
    // 屏上点过的那几组（收展跟核心那一格反着）。
    var flipped by rememberSaveable(stateSaver = STRING_SET_SAVER) { mutableStateOf(emptySet<String>()) }
    LazyColumn(modifier.fillMaxSize().testTag(BarTags.LIST)) {
        items(ui.bars, key = { "bar-${it.hostId}" }) { HostBarRow(it, act.retry, act.deploy, act.editHost) }
        ui.notices.forEach { n -> item { Text(n, style = monoSmall, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) } }
        when {
            ui.skeleton -> items(SKELETON_ROWS) { SkeletonRow() }
            ui.empty != null ->
                item {
                    Column(Modifier.padding(16.dp).testTag(BarTags.EMPTY)) {
                        Text(ui.empty.line, style = MaterialTheme.typography.bodyMedium)
                        if (ui.empty.hint.isNotEmpty()) Text(ui.empty.hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            else ->
                items(shownLines(ui.lines, flipped), key = { it.key }) { l ->
                    when (l) {
                        is BarLine.Head -> HeadRow(l) { flipped = if (l.id in flipped) flipped - l.id else flipped + l.id }
                        is BarLine.Tab -> TabRow(l) { act.open(l.hostId, l.sid) }
                    }
                }
        }
    }
}

/** 组头：缩进照那一行 ·（隐藏组：隐藏图标）· 组名 · 计数那几句（用分隔符连）· 收展箭头，点它收起 / 展开。 */
@Composable
private fun HeadRow(
    h: BarLine.Head,
    onFlip: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onFlip)
            .padding(start = 16.dp + indentOf(h.indent), end = 16.dp, top = 12.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (h.hidden) PhIcon(Ph.EyeSlash, contentDescription = null, size = Touch.iconInline, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(
            (listOf(h.title) + h.heads).joinToString(copyText("kit.text.sep")),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        PhIcon(if (h.folded) Ph.CaretRight else Ph.CaretDown, contentDescription = null, size = Touch.iconInline, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** 一条会话：状态点 · 标题 · 未读 ／ 机器标签 · 状态字 ·「已固定」。点了打开它；这一版没有长按菜单。 */
@Composable
private fun TabRow(
    t: BarLine.Tab,
    onOpen: () -> Unit,
) {
    DotRow(t.dot, t.status.text, onClick = onOpen, indent = indentOf(t.indent)) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(t.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = rowTitle(), modifier = Modifier.weight(1f))
                t.unread?.let { UnreadBadge(it) }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                t.machineTag?.let { MachineTag(it) }
                StatusText(t.status)
                if (t.pinned) {
                    Text(
                        copyText("kit.text.sep") + copyText("tabBatch.why.pinned"),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

private fun indentOf(n: Int): Dp = INDENT * n

private val INDENT = 16.dp
private const val SKELETON_ROWS = 8
