package com.ccmonitor.mobile.ui.sessions

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.composable
import androidx.navigation.navArgument
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.core.data.repo.SettingsRepository
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.ui.drawer.DrawerAction
import com.ccmonitor.mobile.ui.nav.FeatureHost
import com.ccmonitor.mobile.ui.nav.LocalOpenFiles
import com.ccmonitor.mobile.ui.nav.LocalOpenTerminal
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.chatsOpen
import com.ccmonitor.mobile.ui.nav.chatsOpenAt
import com.ccmonitor.mobile.ui.nav.drawerDestination
import com.ccmonitor.mobile.ui.nav.launchDestination
import com.ccmonitor.mobile.ui.nav.newConversationId
import com.ccmonitor.mobile.ui.nav.optionalString
import com.ccmonitor.mobile.ui.sessions.asks.OverviewScreen
import com.ccmonitor.mobile.ui.sessions.bar.BarRoute
import com.ccmonitor.mobile.ui.sessions.history.ChatsRoute
import com.ccmonitor.mobile.ui.sessions.record.ChatController
import com.ccmonitor.mobile.ui.sessions.record.ChatRoute
import com.ccmonitor.mobile.ui.sessions.record.agents.AgentScreen
import com.ccmonitor.mobile.ui.sessions.record.agents.AgentStack
import com.ccmonitor.mobile.ui.sessions.record.agents.AgentsScreen
import com.ccmonitor.mobile.ui.sessions.record.chatKey
import com.ccmonitor.mobile.ui.sessions.terminals.SessionTabManager
import com.ccmonitor.mobile.ui.sessions.terminals.TerminalsPage
import com.ccmonitor.mobile.ui.sessions.terminals.keys.KeysEditorScreen
import org.koin.compose.koinInject

/**
 * 包在整张导航图外面的那一层：进程被收再回来，导航栈照旧回到 `session/<key>`，那个 tab 得先在册（不然当场退回），
 * 所以要在 NavHost 之前交回；再供给两个宿主口：登录抽屉的［在终端里登录］那台新开一个终端 tab 敲那一行、切过去（三处开抽屉的入口都在这底下）·
 * 别的功能开一台的文件 tab（[LocalOpenFiles]）。
 */
internal val sessionsHost: FeatureHost = { nav, content ->
    val tabManager = koinInject<SessionTabManager>() // 多 tab 总览状态 + per-key VM store
    rememberSaveable(saver = listSaver<SessionTabManager, String?>({ it.saved() }, { saved -> tabManager.also { it.restore(saved) } })) { tabManager }
    val openTerminal: (String, String) -> Unit = { hostId, line -> nav.navigate("session/${tabManager.open(hostId, SessionTabManager.TabTarget.Terminal(run = line))}") }
    val openFiles: (String, String?) -> Unit = { hostId, path ->
        val key = tabManager.open(hostId, SessionTabManager.TabTarget.Files)
        nav.navigate(path?.let { Screen.Session.of(key, it) } ?: "session/$key")
    }
    CompositionLocalProvider(LocalOpenTerminal provides openTerminal, LocalOpenFiles provides openFiles) { content() }
}

/**
 * 启动落地判定（见 [Screen.Launch]）。判定本身是纯函数 [launchDestination]，这里读出异步事实后替换掉自己。
 *
 * 注意：上次那台主机要先查主机表核对还在，否则拿已删的 hostId 起聊天屏会一屏报错。
 */
internal fun NavGraphBuilder.launchRoute(nav: NavHostController) {
    composable(Screen.Launch.route) {
        val settings = koinInject<SettingsRepository>()
        val hosts = koinInject<HostRepository>()
        LaunchedEffect(Unit) {
            val lastHost = settings.getLastHost()?.let { id -> hosts.get(id) }?.id
            val target = launchDestination(landingHostId = lastHost, newConversationId = ::newConversationId)
            nav.navigate(target) { popUpTo(Screen.Launch.route) { inclusive = true } }
        }
    }
}

/** 会话栏屏（抽屉「会话」）：跟桌面 tab 栏画同一份栏成品。注意：与 `sessions`（终端 tab 总览）是两件事。 */
internal fun NavGraphBuilder.conversationsRoute(nav: NavHostController) {
    composable(Screen.Conversations.route) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val tabManager = koinInject<SessionTabManager>()
        BarRoute(
            hostId = hostId,
            onOpen = chatsOpen(nav::navigate),
            onDrawerAction = { action -> nav.followDrawer(action, hostId, tabManager) },
            onEditHost = { hid -> nav.navigate("host/$hid/edit") },
            onOpenOverview = { nav.navigate(Screen.Overview.of(hostId)) },
        )
    }
}

/** 历史屏（抽屉「历史」）：各台的会话历史清单并成一列，带筛选 · 按目录 · 搜内容。 */
internal fun NavGraphBuilder.historyRoute(nav: NavHostController) {
    composable(Screen.History.route) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val tabManager = koinInject<SessionTabManager>()
        ChatsRoute(
            hostId = hostId,
            onOpen = chatsOpen(nav::navigate),
            onOpenAt = chatsOpenAt(nav::navigate),
            onNewInDir = { host, cwd -> nav.navigate(Screen.Chat.of(host, newConversationId(), isNew = true, cwd = cwd)) },
            onDrawerAction = { action -> nav.followDrawer(action, hostId, tabManager) },
            onEditHost = { hid -> nav.navigate("host/$hid/edit") },
            onOpenOverview = { nav.navigate(Screen.Overview.of(hostId)) },
        )
    }
}

/** 一个对话。 */
internal fun NavGraphBuilder.chatRoute(nav: NavHostController) {
    composable(
        Screen.Chat.route,
        // `new` 是可选查询参数，声明默认值后 `chat/{hostId}/{sid}` 也能匹配。
        arguments =
            listOf(
                navArgument(Screen.Chat.ARG_NEW) {
                    type = NavType.BoolType
                    defaultValue = false
                },
            ) +
                // 从搜内容的一处命中打开：那一行的字节起点（Long 型的参数不许缺，所以按字串交）· 落在哪张工具卡里。
                listOf(Screen.Chat.ARG_CWD, Screen.Chat.ARG_AT, Screen.Chat.ARG_TOOL).map(::optionalString),
    ) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val sid = entry.arguments?.getString("sid").orEmpty()
        val isNew = entry.arguments?.getBoolean(Screen.Chat.ARG_NEW) ?: false
        val tabManager = koinInject<SessionTabManager>()
        val chatController = koinInject<ChatController>()
        // 记下当前服务器（打开 app 时取上次那台）；不记上次那条会话（打开 app 落在空的新建会话）。
        val settings = koinInject<SettingsRepository>()
        LaunchedEffect(hostId) { settings.setLastHost(hostId) }
        // 「离开这个对话」的唯一判据：这一条出了返回栈（返回、或被抽屉换掉）；进设置再回来、转屏都不算。
        // 挂在这一条上的 VM 只在那一刻被清掉。对话是应用级的，不 release 就只能等上限逐出。
        viewModel(viewModelStoreOwner = entry, key = "leave-chat") { OnLeftBackStack { chatController.release(chatKey(hostId, sid)) } }
        ChatRoute(
            hostId = hostId,
            sessionId = sid,
            isNew = isNew,
            draftCwd = entry.arguments?.getString(Screen.Chat.ARG_CWD),
            at = entry.arguments?.getString(Screen.Chat.ARG_AT)?.toLong(),
            tool = entry.arguments?.getString(Screen.Chat.ARG_TOOL),
            onDrawerAction = { action -> nav.followDrawer(action, hostId, tabManager) },
            onOpenRotation = { s -> nav.navigate(Screen.Rotation.of(hostId, s)) },
            onOpenAgents = { s -> nav.navigate(Screen.Agents.of(hostId, s)) },
            onOpenDir = { dir -> nav.navigate(Screen.Session.of(tabManager.open(hostId, SessionTabManager.TabTarget.Files), dir)) },
            onOpenTerminal = { to -> nav.navigate("session/${tabManager.open(hostId, to)}") },
            onOpenOverview = { nav.navigate(Screen.Overview.of(hostId)) },
        )
    }
}

/** 需手动屏：跨会话、各台的需手动。 */
internal fun NavGraphBuilder.overviewRoute(nav: NavHostController) {
    composable(Screen.Overview.route) { entry ->
        OverviewScreen(
            current = entry.arguments?.getString("hostId").orEmpty(),
            onOpen = { host, sid -> nav.navigate(Screen.Chat.of(host, sid)) },
            onPlan = { host, ws, slice, cell -> nav.navigate(cell?.let { Screen.PlanCell.of(host, ws, slice, it) } ?: Screen.PlanSlice.of(host, ws, slice, null)) },
            onAccounts = { nav.navigate(Screen.Accounts.route) },
            onBack = { nav.popBackStack() },
        )
    }
}

/** 抽屉「终端名单」那一页：进页不开终端标签页，点「附着」才开（同名复用），名单这一页让给它。 */
internal fun NavGraphBuilder.terminalsRoute(nav: NavHostController) {
    composable(Screen.Terminals.route) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val tabManager = koinInject<SessionTabManager>()
        val backends = koinInject<HostBackends>()
        val terminals = remember(hostId) { backends.terminals(hostId) }
        TerminalsPage(
            terminals = terminals,
            onAttach = { name -> nav.attachTerminal(tabManager, hostId, name, from = null) },
            onBack = { nav.popBackStack() },
        )
    }
}

/** agent 列表：一条会话派出的子 agent（推屏；栈里已有同一个运行 ⇒ 退回到它，见 [AgentStack]）。 */
internal fun NavGraphBuilder.agentsRoute(nav: NavHostController) {
    composable(Screen.Agents.route) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val sid = entry.arguments?.getString("sid").orEmpty()
        AgentsScreen(hostId, sid, onBack = { nav.popBackStack() }, onOpen = { nav.openAgent(hostId, sid, it.run) })
    }
}

/** agent 屏 → 它派出的。 */
internal fun NavGraphBuilder.agentRoute(nav: NavHostController) {
    composable(Screen.Agent.route) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val sid = entry.arguments?.getString("sid").orEmpty()
        val run = entry.arguments?.getString(Screen.Agent.ARG_RUN).orEmpty()
        AgentScreen(hostId, sid, run, onBack = { nav.popBackStack() }, onOpen = { nav.openAgent(hostId, sid, it.run) })
    }
}

/** 编辑按键。 */
internal fun NavGraphBuilder.keysRoute(nav: NavHostController) {
    composable(Screen.Keys.route) { KeysEditorScreen(onBack = { nav.popBackStack() }) }
}

/** 进一个 agent 屏：就在顶上 ⇒ 不动；返回栈里已有那一屏（路由连参数对上）⇒ 退回到它；没有 ⇒ 压一层。 */
private fun NavHostController.openAgent(
    hostId: String,
    sid: String,
    run: String,
) {
    val top = currentBackStackEntry?.takeIf { it.destination.route == Screen.Agent.route }?.arguments
    val here = top?.takeIf { it.getString("hostId") == hostId && it.getString("sid") == sid }?.getString(Screen.Agent.ARG_RUN)
    AgentStack.open(here, run, popTo = { popBackStack(Screen.Agent.of(hostId, sid, it), inclusive = false) }, push = { navigate(Screen.Agent.of(hostId, sid, it)) })
}

/** 照 [drawerDestination] 走一步。换对话（新对话 / 最近里的一条）是换掉当前这条，不往栈上叠。 */
private fun NavHostController.followDrawer(
    action: DrawerAction,
    hostId: String,
    tabManager: SessionTabManager,
) {
    val to =
        drawerDestination(
            action = action,
            hostId = hostId,
            newConversationId = ::newConversationId,
            openFiles = { "session/${tabManager.open(it, SessionTabManager.TabTarget.Files)}" },
        )
    navigate(to.route) {
        // 对话列表里再点「会话」不叠第二份。
        launchSingleTop = !to.replacesChat
        if (to.replacesChat) popUpTo(Screen.Chat.route) { inclusive = true }
    }
}

/** 挂在一条返回栈记录上：那一条出栈时（且只在那时）[onCleared] 跑 [action]。 */
private class OnLeftBackStack(
    private val action: () -> Unit,
) : ViewModel() {
    override fun onCleared() = action()
}
