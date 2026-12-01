package com.ccmonitor.mobile.ui.settings

import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.core.wire.gen.Plugin
import com.ccmonitor.mobile.core.wire.gen.Tier
import com.ccmonitor.mobile.testing.KotlinSourceScanner
import com.ccmonitor.mobile.ui.MOBILE_FEATURES
import com.ccmonitor.mobile.ui.nav.PUBLIC_ROUTES
import com.ccmonitor.mobile.ui.nav.ROUTE_ORDER
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.navRoutes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 设置屏「机器与账号」那几条：入口是一份数据（[settingsEntries]），设置屏只渲染它；每条都指向真注册的路由；
 * 读那台的那几条（账号 · 轮换）在那台读不了时灰着。终端不在设置里（只从抽屉进）。
 */
class SettingsEntriesTest {
    @Test
    fun theEntriesAreAccountsRotationKeysPluginsInThatOrder() {
        // 机器表只一个入口：抽屉底行「机器」；设置里不再另给一行。
        assertEquals(
            listOf(Screen.Accounts.route, Screen.RotationHere.route, Screen.Identities.route, Screen.Plugins.route),
            settingsEntries().map { it.route },
        )
        assertEquals("读那台的是账号 · 轮换 · 插件；密钥住手机", listOf(true, true, false, true), settingsEntries().map { it.readsMachine })
        assertEquals("行尾数的是保险箱", listOf(null, null, EntryCount.KEYS, null), settingsEntries().map { it.count })
    }

    /**
     * 设置那几行此刻都不带插件名：轮换的命令登在内核 accounts 底下，后端 `FEATURES` 里没有 rotation。
     * 那台报什么（一格都没报 · 可选插件关着）都照列，不因为接上了就少一行。
     */
    @Test
    fun noEntryHangsOnAPluginSoTheMachineNeverHidesOne() {
        assertEquals(listOf(null, null, null, null), settingsEntries().map { it.plugin })
        val all = settingsEntries().map { it.route }
        assertEquals("接上了、一格都没报 ⇒ 照列", all, settingsEntries(emptyList()).map { it.route })
        assertEquals("可选的都关着 ⇒ 照列", all, settingsEntries(machineWithOptionalsOff()).map { it.route })
        assertEquals(all, settingsEntries(null).map { it.route })
    }

    /** 打错一个路由串在 Compose 里是运行期才炸的（`navigate` 找不到目的地）：这条把它提到门禁里。 */
    @Test
    fun everyEntrancePointsAtARouteThatIsActuallyRegistered() {
        val registered = registeredRoutes()
        for (e in settingsEntries()) {
            assertTrue("入口「${e.title}」指向的 ${e.route} 没有在 AppNavHost 里注册：$registered", e.route in registered)
        }
        assertFalse("终端只从抽屉进", settingsEntries().any { it.route == Screen.Session.route })
    }

    /** 入口不许写回 composable 里：屏上看着一样，而数据里那一项没了，上面两条就守不住任何东西。 */
    @Test
    fun theScreenRendersTheDataAndScrolls() {
        val code = KotlinSourceScanner.codeOnlyKeepingLiterals(source("SettingsScreen.kt"))
        assertTrue("设置屏必须去读那份数据", code.contains("settingsEntries("))
        assertFalse("设置屏不该自己认得任何一条路由", code.contains("Screen."))
        for (e in settingsEntries()) assertFalse("入口「${e.title}」的字被写死在设置屏里了", code.contains("\"${e.title}\""))
        assertTrue("那一列要能滚：不滚的话下面几节落在屏外", code.contains("verticalScroll(rememberScrollState"))
    }

    /** 导航图真加进去的那几条：登记处排出来的（与 `AppNavHost` 加的是同一份）。 */
    private fun registeredRoutes(): Set<String> = navRoutes(MOBILE_FEATURES, PUBLIC_ROUTES, ROUTE_ORDER).map { it.route }.toSet()

    private fun source(name: String): String {
        val dir = File("src/main/kotlin").takeIf { it.isDirectory } ?: File("app/src/main/kotlin")
        return dir.walkTopDown().first { it.isFile && it.name == name }.readText()
    }
}

/** 照生成的 [Plugin]（登记处编进来的全部）摆的一台：可选的都关着、内核的开着。 */
internal fun machineWithOptionalsOff(): List<FeatureState> =
    Plugin.entries.map { p ->
        if (p.tier == Tier.OPTIONAL) FeatureState.Off(p.wire, p.tier, emptyList()) else FeatureState.On(p.wire, p.tier, emptyList())
    }
