package com.ccmonitor.mobile.ui.settings

import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.core.wire.gen.OptionalPlugin
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.pluginShown

/** 行尾那个数从哪数（手机自己的保险箱；机器表只从抽屉底行「机器」进，不在这里）。 */
enum class EntryCount {
    KEYS,
}

/**
 * 「机器与账号」那一节里一条可点的去处。
 *
 * @property route 目的地路由，必须是 [Screen] 里真有的那一条。
 * @property readsMachine 那一屏读当前那台：那台离线 · 要更新时这一行灰着、点不了。
 * @property plugin 这一行属于哪个可选插件（生成的 [OptionalPlugin]）；内核的不带。摆不摆照 `pluginShown`。
 */
data class SettingsEntry(
    val icon: Ph,
    val title: String,
    val route: String,
    val readsMachine: Boolean,
    val count: EntryCount? = null,
    val plugin: OptionalPlugin? = null,
)

/**
 * 「机器与账号」那几条的唯一住址，设置屏只渲染这份数据；[features] 是当前那台 hello 的插件开关（`null` ⇒ 全列）。
 * 终端从抽屉进、身份从密钥进：每个功能只有一处入口。
 */
fun settingsEntries(features: List<FeatureState>? = null): List<SettingsEntry> =
    listOf(
        SettingsEntry(Ph.UserCircle, copyText("beProfile.slot.account"), Screen.Accounts.route, readsMachine = true),
        // 轮换看的是当前那台本机用的那份；轮换的命令登在内核 accounts 底下（登记处没有 rotation 这个插件）⇒ 不带插件名、恒列。
        SettingsEntry(Ph.ArrowCounterClockwise, copyText("machinePage.tab.rot"), Screen.RotationHere.route, readsMachine = true),
        SettingsEntry(Ph.Key, copyText("mobIdentity.page.title"), Screen.Identities.route, readsMachine = false, count = EntryCount.KEYS),
        // 当前那台上开着哪几个插件 · 开关（「插件」页）。
        SettingsEntry(Ph.Rows, copyText("featuresPage.nav.title"), Screen.Plugins.route, readsMachine = true),
    ).filter { pluginShown(features, it.plugin) }
