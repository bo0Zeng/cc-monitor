package com.ccmonitor.mobile.ui.machines

import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import com.ccmonitor.mobile.core.data.repo.SettingsRepository
import com.ccmonitor.mobile.ui.nav.LocalOpenFiles
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.freshLanding
import com.ccmonitor.mobile.ui.nav.newConversationId
import kotlinx.coroutines.launch
import org.koin.compose.koinInject

/** 服务器列表：点一台 ⇒ 这台上空的新对话（[freshLanding]）。 */
internal fun NavGraphBuilder.hostsRoute(nav: NavHostController) {
    composable(Screen.Hosts.route) {
        val openFiles = LocalOpenFiles.current
        HostListScreen(
            onConnect = { hostId -> nav.navigate(freshLanding(hostId, ::newConversationId)) },
            onAddHost = { nav.navigate(Screen.HostNew.route) },
            onIdentities = { nav.navigate(Screen.Identities.route) },
            // 文件 = 开一个 文件 tab，与终端 tab 一样保活、共享连接。
            onFiles = { hostId -> openFiles(hostId, null) },
            onEdit = { hostId -> nav.navigate("host/$hostId/edit") },
            // 从抽屉底行进来 ⇒ 顶栏有返回；首装落在这一屏（底下没有别的屏）⇒ 不给。
            onBack = nav.previousBackStackEntry?.let { { nav.popBackStack() } },
        )
    }
}

/** 密钥（保险箱）。 */
internal fun NavGraphBuilder.identitiesRoute(nav: NavHostController) {
    composable(Screen.Identities.route) { IdentityScreen(onBack = { nav.popBackStack() }) }
}

/** 加一台服务器。 */
internal fun NavGraphBuilder.hostNewRoute(nav: NavHostController) {
    composable(Screen.HostNew.route) { AddHostRoute(nav) }
}

/** 改一台服务器。 */
internal fun NavGraphBuilder.hostEditRoute(nav: NavHostController) {
    composable(Screen.HostEdit.route) { entry ->
        val id = entry.arguments?.getString("id") ?: return@composable
        HostEditorScreen(
            hostId = id,
            onDone = { nav.popBackStack() },
        )
    }
}

/**
 * 加一台服务器：保存后直接进这台上空的新对话，它也成为当前服务器。
 * 同时弹掉「加一台」和来时的服务器列表：第一次装时返回键不该退回空列表。
 */
@Composable
private fun AddHostRoute(nav: NavHostController) {
    val settings = koinInject<SettingsRepository>()
    val scope = rememberCoroutineScope()
    HostEditorScreen(
        hostId = null,
        onDone = { nav.popBackStack() },
        onAdded = { host ->
            scope.launch {
                settings.setLastHost(host.id)
                nav.navigate(freshLanding(host.id, ::newConversationId)) {
                    popUpTo(Screen.Hosts.route) { inclusive = true }
                }
            }
        },
    )
}
