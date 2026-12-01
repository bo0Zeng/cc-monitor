package com.ccmonitor.mobile.ui.sessions.bar

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.ccmonitor.mobile.cache.LocalCache
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIconButton
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.ssh.observeMachineNames
import com.ccmonitor.mobile.ui.common.HostLink
import com.ccmonitor.mobile.ui.drawer.ChatDrawer
import com.ccmonitor.mobile.ui.drawer.DRAWER_OPEN_DESCRIPTION
import com.ccmonitor.mobile.ui.drawer.DrawerAction
import com.ccmonitor.mobile.ui.sessions.asks.NeedsEntry
import com.ccmonitor.mobile.ui.sessions.history.HoldLinks
import com.ccmonitor.mobile.ui.sessions.history.hostChats
import com.ccmonitor.mobile.ui.sessions.history.recentEntries
import com.ccmonitor.mobile.ui.sessions.history.rememberRecent
import com.ccmonitor.mobile.ui.sessions.history.retryHost
import kotlinx.coroutines.launch
import org.koin.compose.koinInject

/**
 * 会话栏屏的入口（抽屉「会话」）：机器表里每台各建一条 SSH 持有（离屏放手），通了那台的常驻流就接上、问组那一片；几台交核心合成一份栏交 [BarScreen]。
 * 顶栏：抽屉 · 会话 ·「需手动 n」（同聊天屏那一颗）。
 */
@Composable
fun BarRoute(
    hostId: String,
    onOpen: (hostId: String, sessionId: String) -> Unit,
    onDrawerAction: (DrawerAction) -> Unit,
    onEditHost: (hostId: String) -> Unit,
    /** 顶栏「需手动 n」：需手动屏。 */
    onOpenOverview: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val backends = koinInject<HostBackends>()
    val cache = koinInject<LocalCache>()
    val hosts = koinInject<HostRepository>()
    val board = viewModel(key = "bar") { BarBoard(hosts.observeMachineNames(), hostChats(backends, cache, listed = false), empty = backends.empty) }
    val ui by board.ui.collectAsStateWithLifecycle()
    val checked by board.checked.collectAsStateWithLifecycle()
    val attempts = remember { mutableStateMapOf<String, Int>() }
    val links = remember { mutableStateMapOf<String, HostLink>() }
    HoldLinks(checked.map { it.hostId }, attempts, links, ::barHolder, board::ssh)
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val act =
        BarActions(
            open = onOpen,
            retry = { b -> retryHost(board::chats, links, attempts, b) },
            deploy = { id -> board.chats(id)?.deploy?.invoke() },
            editHost = onEditHost,
        )
    ChatDrawer(hostId, { recentEntries(rememberRecent(hostId, links[hostId] is HostLink.Ready)) }, drawerState, onDrawerAction) {
        Scaffold(
            modifier = modifier,
            topBar = { BarTopBar(onOpenDrawer = { scope.launch { drawerState.open() } }, onNeeds = onOpenOverview) },
        ) { inner -> BarScreen(ui, act, Modifier.fillMaxSize().padding(inner)) }
    }
}

/** 会话栏屏对一台 SSH 的持有者名（与历史屏的分开，见 [HoldLinks]）。 */
internal fun barHolder(hostId: String): String = "bar-$hostId"

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun BarTopBar(
    onOpenDrawer: () -> Unit,
    onNeeds: () -> Unit,
) {
    TopAppBar(
        actions = { NeedsEntry(onNeeds) },
        navigationIcon = { PhIconButton(Ph.List, DRAWER_OPEN_DESCRIPTION, onClick = onOpenDrawer, tint = MaterialTheme.colorScheme.onSurfaceVariant) },
        title = { Text(copyText("mobDrawer.item.sessions"), style = MaterialTheme.typography.titleMedium) },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = LocalAppTokens.current.bg2, scrolledContainerColor = LocalAppTokens.current.bg2),
    )
}
