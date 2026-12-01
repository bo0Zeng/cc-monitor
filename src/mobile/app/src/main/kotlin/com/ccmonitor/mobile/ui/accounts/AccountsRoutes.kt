package com.ccmonitor.mobile.ui.accounts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.ssh.machineName
import com.ccmonitor.mobile.ui.accounts.quota.UsageScreen
import com.ccmonitor.mobile.ui.accounts.rotation.RotationScreen
import com.ccmonitor.mobile.ui.nav.HereOrNone
import com.ccmonitor.mobile.ui.nav.LocalOpenFiles
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.optionalString
import org.koin.compose.koinInject

/** 账号：当前那台账号库里的号；没有当前那台 ⇒ 换成服务器列表。 */
internal fun NavGraphBuilder.accountsRoute(nav: NavHostController) {
    composable(Screen.Accounts.route) {
        HereOrNone { here ->
            if (here == null) {
                LaunchedEffect(Unit) { nav.navigate(Screen.Hosts.route) { popUpTo(Screen.Accounts.route) { inclusive = true } } }
            } else {
                AccountsScreen(here, onBack = { nav.popBackStack() }, onUsage = { nav.navigate(Screen.Usage.route) })
            }
        }
    }
}

/** 用量：当前那台每个号的额度；没有当前那台 ⇒ 换成服务器列表。 */
internal fun NavGraphBuilder.usageRoute(nav: NavHostController) {
    composable(Screen.Usage.route) {
        HereOrNone { here ->
            if (here == null) {
                LaunchedEffect(Unit) { nav.navigate(Screen.Hosts.route) { popUpTo(Screen.Usage.route) { inclusive = true } } }
            } else {
                UsageScreen(here, onBack = { nav.popBackStack() })
            }
        }
    }
}

/**
 * 轮换屏（带会话那一形）：聊天屏「⋯」→ 轮换（那条会话）。
 * 提示里的［看代码］· 旧格式那几份开那台的文件屏。
 */
internal fun NavGraphBuilder.rotationRoute(nav: NavHostController) {
    composable(
        Screen.Rotation.route,
        arguments = listOf(optionalString(Screen.Rotation.ARG_SID)),
    ) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val args = entry.arguments
        RotationRoute(nav, hostId, args?.getString(Screen.Rotation.ARG_SID))
    }
}

/** 轮换屏（设置里那一形）：设置 → 机器与账号 → 轮换（当前服务器 ＝ 上次那台，本机用的那份）。 */
internal fun NavGraphBuilder.rotationHereRoute(nav: NavHostController) {
    composable(Screen.RotationHere.route) {
        HereOrNone { here ->
            if (here == null) {
                LaunchedEffect(Unit) { nav.navigate(Screen.Hosts.route) { popUpTo(Screen.RotationHere.route) { inclusive = true } } }
            } else {
                RotationRoute(nav, here.hostId, null)
            }
        }
    }
}

@Composable
private fun RotationRoute(
    nav: NavHostController,
    hostId: String,
    sid: String?,
) {
    val hosts = koinInject<HostRepository>()
    val openFiles = LocalOpenFiles.current
    val machine by produceState<String?>(null, hostId) { value = hosts.machineName(hostId) }
    val name = machine ?: return
    RotationScreen(
        hostId = hostId,
        sid = sid,
        machine = name,
        onBack = { nav.popBackStack() },
        onOpenFile = { path -> openFiles(hostId, path) },
        onGoSession = { to -> nav.navigate(Screen.Chat.of(hostId, to)) },
    )
}
