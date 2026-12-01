package com.ccmonitor.mobile.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.feedback.ErrorLine
import com.ccmonitor.mobile.core.ui.feedback.LocalAppSnackbar
import com.ccmonitor.mobile.core.ui.icon.BackButton
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.ui.common.rememberHostLink
import org.koin.androidx.compose.koinViewModel

/*
 * 远端屏幕一屏（窄屏两层）：名单（每台一组，机器表的先后）⇄ 选中那一块的一格；返回键在一格上先回名单（收流 ＝ 交回）。
 * 字全照文案表；随数据变的（屏名 · 尺寸 · 那台没答那一句）都是后端写好的。
 */

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ScreensScreen(onBack: () -> Unit) {
    val vm = koinViewModel<ScreensViewModel>()
    val groups by vm.groups.collectAsState()
    val cell by vm.cell.collectAsState()
    val snackbar = LocalAppSnackbar.current
    DisposableEffect(vm) {
        vm.open()
        onDispose { vm.close() }
    }
    LaunchedEffect(vm) { vm.notices.collect { snackbar.show(it) } }
    // 这一屏开着就握着各台的连接（常驻流 · 画面那一形都走它）。
    groups.forEach { g -> key(g.hostId) { rememberHostLink(g.hostId, "screens-${g.hostId}") } }
    val open = cell
    BackHandler(enabled = open != null) { vm.pick(null) }
    Scaffold(
        topBar = {
            TopAppBar(
                navigationIcon = { BackButton(if (open != null) ({ vm.pick(null) }) else onBack) },
                title = { Text(copyText("main.cmd.openScreens"), maxLines = 1, overflow = TextOverflow.Ellipsis) },
            )
        },
    ) { inner ->
        val pictures = vm.pictures
        if (open != null && pictures is RfbBridge) {
            ScreenCell(
                face = open,
                bridge = pictures,
                onTake = vm::take,
                onHandBack = vm::handBack,
                onGive = vm::give,
                onReconnect = vm::reconnect,
                modifier = Modifier.padding(inner),
            )
        } else {
            ScreenList(groups, onPick = { host, row -> vm.pick(host to row) }, modifier = Modifier.padding(inner))
        }
    }
}

@Composable
private fun ScreenList(
    groups: List<GroupFace>,
    onPick: (String, com.ccmonitor.mobile.core.wire.gen.ScreenRow) -> Unit,
    modifier: Modifier,
) {
    LazyColumn(modifier.fillMaxSize()) {
        for (g in groups) {
            item(key = "head-${g.hostId}") {
                Text(
                    g.name,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp),
                )
            }
            g.down?.let { said ->
                item(key = "down-${g.hostId}") { ErrorLine(said, Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) }
            }
            val rows = g.rows
            when {
                rows == null -> items(SKELETON_ROWS, key = { "sk-${g.hostId}-$it" }) { SkeletonRow() }
                rows.isEmpty() && g.down == null ->
                    item(key = "none-${g.hostId}") {
                        Text(
                            copyText("screensView.list.none"),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                        )
                    }
                else -> items(rows, key = { "row-${g.hostId}-${it.row.screen}" }) { r -> ScreenRowItem(r) { onPick(g.hostId, r.row) } }
            }
        }
    }
}

@Composable
private fun ScreenRowItem(
    r: RowFace,
    onClick: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    val bg = if (r.current) MaterialTheme.colorScheme.surfaceContainerHigh else MaterialTheme.colorScheme.surface
    Column(
        Modifier
            .fillMaxWidth()
            .heightIn(min = Touch.rowDouble)
            .background(bg)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(r.row.screen, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            r.held?.let { h ->
                Spacer(Modifier.width(tokens.spacing.sm))
                Text(
                    if (h == Held.MINE) copyText("screensView.list.heldMine") else copyText("screensView.list.heldElsewhere"),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier =
                        Modifier
                            .background(MaterialTheme.colorScheme.surfaceContainerHighest, RoundedCornerShape(tokens.radius.s))
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
        }
        Text(r.row.size, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** 还没答那一台的骨架（两条灰块，不转圈）。 */
@Composable
private fun SkeletonRow() {
    val c = MaterialTheme.colorScheme.surfaceContainerHigh
    val shape = RoundedCornerShape(LocalAppTokens.current.radius.s)
    Column(Modifier.fillMaxWidth().heightIn(min = Touch.rowDouble).padding(horizontal = 16.dp, vertical = 12.dp)) {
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

private const val SKELETON_ROWS = 2
private const val SKELETON_TITLE = 0.4f
private const val SKELETON_SUB = 0.2f
