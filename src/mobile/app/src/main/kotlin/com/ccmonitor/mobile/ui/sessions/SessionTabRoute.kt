package com.ccmonitor.mobile.ui.sessions

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import com.ccmonitor.mobile.ui.nav.FeatureApi
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.optionalString
import com.ccmonitor.mobile.ui.sessions.terminals.SessionScreen
import com.ccmonitor.mobile.ui.sessions.terminals.SessionTabManager
import com.ccmonitor.mobile.ui.sessions.terminals.SessionTabsSheet
import org.koin.compose.getKoin
import org.koin.compose.koinInject
import org.koin.core.qualifier.named

/**
 * 文件标签页里画的那一屏：files 往注入表里登（名字 [FILES_TAB_BODY]；sessions 不点名 files）；没登 ⇒ 这一页空着。
 * 入参：那台 · 「在此打开终端」· 开标签面板 · 改那台 · 别处点名要打开的那个路径（没有 ⇒ `null`）。
 */
@FeatureApi
typealias FilesTabBody = @Composable (
    hostId: String,
    onOpenTerminal: (String) -> Unit,
    onShowTabs: () -> Unit,
    onEditHost: (hostId: String) -> Unit,
    openPath: String?,
) -> Unit

/** [FilesTabBody] 在注入表里登的名字。 */
@FeatureApi
const val FILES_TAB_BODY = "files-tab-body"

/**
 * Session 路由：tab 宿主按 kind 分派终端屏 / 文件屏（文件屏由 files 登的 [FilesTabBody] 画）。
 *
 * 注意：切 tab 用 launchSingleTop + popUpTo(Hosts) 防返回栈堆积，且目标是当前 tab 时必须短路：
 * `popUpTo` 先于 `launchSingleTop` 去重执行，会先弹掉 session/$key 再比对，结果重建当前 entry、
 * 重置 rememberSaveable 并闪一下。
 */
internal fun NavGraphBuilder.sessionRoute(nav: NavHostController) {
    composable(Screen.Session.route, arguments = listOf(optionalString(Screen.Session.ARG_OPEN))) { entry ->
        val key = entry.arguments?.getString("key") ?: return@composable
        val tabManager = koinInject<SessionTabManager>()
        // 文件 tab「在此打开终端」开一个终端 tab。
        HostedSession(
            tabManager,
            key,
            openPath = entry.arguments?.getString(Screen.Session.ARG_OPEN),
            onGone = { nav.popBackStack() },
            onEditKeys = { nav.navigate(Screen.Keys.route) },
            onEditHost = { hid -> nav.navigate("host/$hid/edit") },
            onOpenTerminalTab = { hid, path ->
                nav.navigate("session/${tabManager.open(hid, SessionTabManager.TabTarget.Terminal(cd = path))}")
            },
            onOpenTmuxTab = { hid, name -> nav.attachTerminal(tabManager, hid, name, from = key) },
            // 面板点击切 tab。
            onSwitchTab = { k ->
                if (k != key) {
                    nav.navigate("session/$k") {
                        launchSingleTop = true
                        popUpTo(Screen.Hosts.route)
                    }
                }
            },
            // 面板「＋ 终端 tab」：当前主机强开新 tab。
            onNewTerminalTab = { hid ->
                nav.navigate("session/${tabManager.open(hid, SessionTabManager.TabTarget.Terminal(), forceNew = true)}")
            },
            // 面板「＋ 文件 tab」：每主机至多一个 文件 tab，可能命中当前 tab，照上面的规则短路。
            onNewFilesTab = { hid ->
                val k = tabManager.open(hid, SessionTabManager.TabTarget.Files)
                if (k != key) {
                    nav.navigate("session/$k") {
                        launchSingleTop = true
                        popUpTo(Screen.Hosts.route)
                    }
                }
            },
        )
    }
}

/**
 * 宿主一个 tab。VM 挂在 [SessionTabManager] 的 per-key store 上（覆盖 `LocalViewModelStoreOwner`），
 * 跨 tab 导航保活；只有 `close(key)` 才清掉 store、释放连接。
 * tab 已关则 [onGone] 退回。按 [SessionTabManager.TabTarget] 分派终端屏或文件屏，并挂 tab 面板 [SessionTabsSheet]。
 */
@Composable
private fun HostedSession(
    tabManager: SessionTabManager,
    key: String,
    /** 文件 tab 进来时要打开的那个路径（可缺）。 */
    openPath: String?,
    onGone: () -> Unit,
    onEditKeys: () -> Unit,
    onEditHost: (hostId: String) -> Unit,
    onOpenTerminalTab: (hostId: String, path: String) -> Unit,
    onOpenTmuxTab: (hostId: String, tmuxName: String) -> Unit,
    onSwitchTab: (key: String) -> Unit,
    onNewTerminalTab: (hostId: String) -> Unit,
    onNewFilesTab: (hostId: String) -> Unit,
) {
    // 响应式观察 sessions：面板「×」原地关掉当前 tab 时要触发 onGone，否则会困在已清 store 的死会话上。
    val sessions by tabManager.sessions.collectAsState()
    val open = sessions.firstOrNull { it.key == key }
    if (open == null) {
        LaunchedEffect(key) { onGone() }
        return
    }
    val store = tabManager.storeFor(key)
    val owner =
        remember(key) {
            object : ViewModelStoreOwner {
                override val viewModelStore: ViewModelStore = store
            }
        }
    val koin = getKoin()
    val filesBody = remember { koin.getOrNull<FilesTabBody>(named(FILES_TAB_BODY)) }
    // tab 面板显隐。rememberSaveable：旋转与进程恢复不丢。
    var showTabs by rememberSaveable { mutableStateOf(false) }
    CompositionLocalProvider(LocalViewModelStoreOwner provides owner) {
        when (val target = open.target) {
            is SessionTabManager.TabTarget.Terminal ->
                SessionScreen(
                    open.hostId,
                    target.cd,
                    target.tmuxSession, // 进终端 tab 首连即敲那台渲出的那一行，接回该会话
                    target.resume,
                    target.run,
                    onAttachInNewTab = { name -> onOpenTmuxTab(open.hostId, name) },
                    onShowTabs = { showTabs = true },
                    onEditKeys = onEditKeys,
                    onEditHost = onEditHost,
                )
            // 「在此打开终端」开新终端 tab，不替换当前 文件 tab。
            SessionTabManager.TabTarget.Files ->
                filesBody?.invoke(
                    open.hostId,
                    { path -> onOpenTerminalTab(open.hostId, path) },
                    { showTabs = true },
                    onEditHost,
                    openPath,
                )
        }
    }
    if (showTabs) {
        HostedTabsSheet(
            hostId = open.hostId,
            currentKey = key,
            onHide = { showTabs = false },
            onSwitchTab = onSwitchTab,
            onNewTerminalTab = onNewTerminalTab,
            onNewFilesTab = onNewFilesTab,
        )
    }
}

/** tab 面板接线：选择动作先收面板再转发；「＋」两项都用当前 tab 的主机。 */
@Composable
private fun HostedTabsSheet(
    hostId: String,
    currentKey: String,
    onHide: () -> Unit,
    onSwitchTab: (key: String) -> Unit,
    onNewTerminalTab: (hostId: String) -> Unit,
    onNewFilesTab: (hostId: String) -> Unit,
) {
    SessionTabsSheet(
        currentKey = currentKey,
        onSwitchTab = { k ->
            onHide()
            onSwitchTab(k)
        },
        onNewTerminalTab = {
            onHide()
            onNewTerminalTab(hostId)
        },
        onNewFilesTab = {
            onHide()
            onNewFilesTab(hostId)
        },
        onDismiss = onHide,
    )
}

/**
 * 附着名叫 [name] 的终端：开它的终端标签页（同名复用）并走过去；会话页与终端名单页的附着都走这一处（聊天页顶栏「终端」照脸上那一格开，走 `onOpenTerminal`）。
 * 从一条会话里附着（[from] ＝ 那条的 key）：复用命中它自己 ⇒ 不动（见 [sessionRoute] 上那条短路），否则照切 tab 那样
 * 单顶开过去、栈弹回服务器列表那一层；从终端名单页附着（[from] ＝ `null`）：名单页让给它。
 */
internal fun NavHostController.attachTerminal(
    tabManager: SessionTabManager,
    hostId: String,
    name: String,
    from: String?,
) {
    val k = tabManager.open(hostId, SessionTabManager.TabTarget.Terminal(tmuxSession = name))
    when (from) {
        null -> navigate("session/$k") { popUpTo(Screen.Terminals.route) { inclusive = true } }
        k -> Unit
        else ->
            navigate("session/$k") {
                launchSingleTop = true
                popUpTo(Screen.Hosts.route)
            }
    }
}
