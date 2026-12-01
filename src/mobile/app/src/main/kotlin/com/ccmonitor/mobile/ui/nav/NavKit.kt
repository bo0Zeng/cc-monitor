package com.ccmonitor.mobile.ui.nav

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.navigation.NavType
import androidx.navigation.navArgument
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.core.data.repo.SettingsRepository
import com.ccmonitor.mobile.ssh.machineName
import com.ccmonitor.mobile.ui.settings.Here
import org.koin.compose.koinInject

/**
 * 设置那一组屏的当前那台：上次那台（核对过还在主机表里）；没有 ⇒ `null`。还在查 ⇒ 不画。
 * 设置 · 账号 · 用量 · 轮换（设置里那一形）几处同一份。
 */
@Composable
internal fun HereOrNone(content: @Composable (Here?) -> Unit) {
    val settings = koinInject<SettingsRepository>()
    val hosts = koinInject<HostRepository>()
    val here by produceState<Result<Here?>?>(null) {
        value = Result.success(settings.getLastHost()?.let { id -> hosts.get(id) }?.let { Here(it.id, hosts.machineName(it.id)) })
    }
    here?.let { content(it.getOrNull()) }
}

/** 可缺的一个字串查询参数（缺 ⇒ `null`）。 */
internal fun optionalString(name: String) =
    navArgument(name) {
        type = NavType.StringType
        nullable = true
        defaultValue = null
    }
