package com.ccmonitor.mobile.ui.nav

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.ccmonitor.mobile.core.ui.feedback.AppSnackbarHostScaffold
import com.ccmonitor.mobile.ui.MOBILE_FEATURES
import com.ccmonitor.mobile.ui.drawer.DrawerAction
import com.ccmonitor.mobile.ui.drawer.DrawerNav
import com.ccmonitor.mobile.ui.settings.PluginsScreen
import com.ccmonitor.mobile.ui.settings.SettingsScreen
import java.util.UUID

/**
 * 导航宿主：各功能的目的地照登记处 [MOBILE_FEATURES] 加进来（先后照 [ROUTE_ORDER]），外面套上各功能登的那一层 `host`。
 */
@Composable
fun AppNavHost() {
    val nav = rememberNavController()
    Surface(
        modifier = Modifier.fillMaxSize(),
        color = MaterialTheme.colorScheme.background,
    ) {
        // 全应用的操作反馈与撤销宿主。装在根部：撤销要跨屏活着。
        AppSnackbarHostScaffold {
            Hosted(nav, MOBILE_FEATURES.mapNotNull { it.host }) {
                // 起点是判定屏，见 [Screen.Launch]。
                NavHost(navController = nav, startDestination = Screen.Launch.route) {
                    navRoutes(MOBILE_FEATURES, PUBLIC_ROUTES, ROUTE_ORDER).forEach { it.add(this, nav) }
                }
            }
        }
    }
}

/** 把各功能登的外层一层层套上，最里面是导航图。 */
@Composable
private fun Hosted(
    nav: NavHostController,
    hosts: List<FeatureHost>,
    content: @Composable () -> Unit,
) {
    if (hosts.isEmpty()) {
        content()
    } else {
        hosts.first()(nav) { Hosted(nav, hosts.drop(1), content) }
    }
}

/** 导航图里各目的地的先后（按路由串）：各功能登的与公共的那几条都照它加。 */
internal val ROUTE_ORDER: List<String> =
    listOf(
        Screen.Launch.route,
        Screen.Hosts.route,
        Screen.Conversations.route,
        Screen.History.route,
        Screen.Chat.route,
        Screen.Overview.route,
        Screen.Terminals.route,
        Screen.Settings.route,
        Screen.Plugins.route,
        Screen.Accounts.route,
        Screen.Usage.route,
        Screen.Rotation.route,
        Screen.RotationHere.route,
        Screen.Agents.route,
        Screen.Agent.route,
        Screen.Plan.route,
        Screen.PlanSlice.route,
        Screen.PlanCell.route,
        Screen.Screens.route,
        Screen.Session.route,
        Screen.Identities.route,
        Screen.Keys.route,
        Screen.HostNew.route,
        Screen.HostEdit.route,
    )

/** 不属于哪个功能的目的地：设置 · 设置里的「插件」页。 */
internal val PUBLIC_ROUTES: List<FeatureRoute> =
    listOf(
        FeatureRoute(Screen.Settings.route) { nav ->
            composable(Screen.Settings.route) {
                // 设置面上的去处住 `settingsEntries()`，这里只把路由交给 nav。
                HereOrNone { here -> SettingsScreen(here, onBack = { nav.popBackStack() }, onNavigate = { route -> nav.navigate(route) }, onUsage = { nav.navigate(Screen.Usage.route) }) }
            }
        },
        FeatureRoute(Screen.Plugins.route) { nav ->
            composable(Screen.Plugins.route) {
                HereOrNone { here -> if (here != null) PluginsScreen(here, onBack = { nav.popBackStack() }) }
            }
        },
    )

/**
 * 抽屉里每一件事去哪。
 *
 * | 动作 | 去处 |
 * |---|---|
 * | ⊕ 新对话 | 这台上空的新对话，换掉当前这条 |
 * | 新的一张（换机器 · 在一条会话里点新建） | 那台上空的新建会话（带那条的目录），换掉当前这条 |
 * | 最近里的一条 | 那条对话（接着聊），换掉当前这条 |
 * | 会话 | 会话栏屏 |
 * | 历史 | 历史屏 |
 * | 文件 | 当前服务器的文件屏 |
 * | 终端名单 | 当前服务器的终端名单（附着了才开终端标签页） |
 * | 底行名字 · ⚙ | 服务器列表 · 设置 |
 *
 * [openFiles] 做成参数：`SessionTabManager.open` 会真建 tab，测试不该为验一张表去建它。
 */
internal fun drawerDestination(
    action: DrawerAction,
    hostId: String,
    newConversationId: () -> String,
    openFiles: (String) -> String,
): DrawerNav =
    when (action) {
        DrawerAction.NewConversation -> DrawerNav(Screen.Chat.of(hostId, newConversationId(), isNew = true), replacesChat = true)
        is DrawerAction.NewDraft -> DrawerNav(Screen.Chat.of(action.hostId, newConversationId(), isNew = true, cwd = action.cwd), replacesChat = true)
        is DrawerAction.OpenRecent -> DrawerNav(Screen.Chat.of(hostId, action.sessionId), replacesChat = true)
        DrawerAction.Conversations -> DrawerNav(Screen.Conversations.of(hostId), replacesChat = false)
        DrawerAction.History -> DrawerNav(Screen.History.of(hostId), replacesChat = false)
        DrawerAction.Files -> DrawerNav(openFiles(hostId), replacesChat = false)
        DrawerAction.Terminal -> DrawerNav(Screen.Terminals.of(hostId), replacesChat = false)
        DrawerAction.Plan -> DrawerNav(Screen.Plan.of(hostId, null), replacesChat = false)
        DrawerAction.Screens -> DrawerNav(Screen.Screens.route, replacesChat = false)
        DrawerAction.Servers -> DrawerNav(Screen.Hosts.route, replacesChat = false)
        DrawerAction.Settings -> DrawerNav(Screen.Settings.route, replacesChat = false)
    }

/**
 * 打开 app 那一刻去哪儿。
 *
 * | 当前服务器（上次那台，核对过还在） | 去处 |
 * |---|---|
 * | 没有 | [Screen.Hosts]（第一次装的第一屏） |
 * | 有 | 这台上空的新对话（见 [freshLanding]）；不回上次那条 |
 *
 * [landingHostId] 必须已核对过存在，核对在启动那条路由里做。
 */
internal fun launchDestination(
    landingHostId: String?,
    newConversationId: () -> String,
): String = landingHostId?.let { freshLanding(it, newConversationId) } ?: Screen.Hosts.route

/** 进一台服务器、从空白开始：打开 app 与加完一台共用。哪一家都进空的新对话（送字投进那条会话的输入队 `session-queue-put`，不分哪家）。 */
internal fun freshLanding(
    hostId: String,
    newConversationId: () -> String,
): String = Screen.Chat.of(hostId, newConversationId(), isNew = true)

/**
 * 新建会话那张草稿的票：界面上的 `chatKey` 用它，起会话也带它（`session-open` 的 `ticket`：期限到了同一张再问，那台不起第二个）。
 * 会话起好之后的 sid 是那台报到时说的，不是它。
 */
fun newConversationId(): String = UUID.randomUUID().toString()

/** 会话屏点一条会话 · 搜内容的块头：落在最新处。 */
internal fun chatsOpen(navigate: (String) -> Unit): (String, String) -> Unit = { host, sid -> navigate(Screen.Chat.of(host, sid)) }

/** 会话屏点搜内容的一处命中：落到那一处（`at` · `tool` 照交进来的）。 */
internal fun chatsOpenAt(navigate: (String) -> Unit): (String, String, Long, String?) -> Unit =
    { host, sid, at, tool -> navigate(Screen.Chat.of(host, sid, at = at, tool = tool)) }
