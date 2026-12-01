package com.ccmonitor.mobile.ui.drawer

import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.testing.KotlinSourceScanner
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.drawerDestination
import com.ccmonitor.mobile.ui.nav.freshLanding
import com.ccmonitor.mobile.ui.settings.machineWithOptionalsOff
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 抽屉：有哪几项、什么顺序、每项去哪、「最近」何时出、别处不再另开这些入口。
 *
 * 布局与手势（☰ 拉出、左边缘右滑、85% 宽）门禁量不到：app 单测不跑 Compose，这几条只钉数据与接线。
 */
class DrawerTest {
    private val newId = { "11111111-2222-3333-4444-555555555555" }

    // ---- 项与顺序 ---------------------------------------------------------------

    @Test
    fun theItemsAndTheirOrderFollowTheDesign() {
        val entries = drawerEntries()
        assertEquals(
            "抽屉的项与顺序：⊕ 新建会话 · 会话 · 历史 · 文件 · 终端名单 · 计划 · 远程屏幕（「会话」是栏屏、「历史」是历史屏；历史与后四项跟桌面栏顶 ⋯ 那一组全局去处同键同字；计划不在聊天 ⋯ 里）",
            listOf(DrawerItem.NewConversation, DrawerItem.Conversations, DrawerItem.History, DrawerItem.Files, DrawerItem.Terminal, DrawerItem.Plan, DrawerItem.Screens),
            entries.map { it.item },
        )
        assertEquals(listOf("新建会话", "会话", copyText("main.cmd.openHistory"), "文件", "终端名单", "计划", copyText("main.cmd.openScreens")), entries.map { it.label })
        assertEquals("「历史」与桌面栏顶那一项同键", copyText("main.cmd.openHistory"), entries.single { it.item == DrawerItem.History }.label)
        assertEquals("全局那一页不与会话那一颗「终端」同字", false, entries.any { it.label == copyText("mobDrawer.item.terminal") })
        assertEquals("行首图标", listOf(Ph.PlusCircle, Ph.Chats, Ph.ArrowCounterClockwise, Ph.FolderSimple, Ph.TerminalWindow, Ph.CheckSquare, Ph.Monitor), entries.map { it.icon })
        assertEquals("顶上的名字（经文案表，同窗口的基础标题）", copyText("needs.windowTitle.base"), drawerTitle())
        assertEquals("「最近」小标题", "最近", RECENT_HEADER)
        assertEquals("底行", "机器 · devbox", serverRowLabel("devbox"))
    }

    /**
     * 抽屉里属于可选插件的那几项照当前那台 hello 的 `features` 摆：关着 ⇒ 不列；还没接上过 ⇒ 照编进来的全列。
     * 夹具照生成的 `Plugin` 摆：可选的都关着、内核的开着 ⇒ 只少带了插件名的那几项，别的（文件 · 屏幕这类内核的）照列。
     */
    @Test
    fun pluginItemsFollowTheCurrentMachinesFeatures() {
        val machine = machineWithOptionalsOff()
        assertTrue("前提：登记处里得有可选插件：$machine", machine.any { it is FeatureState.Off })
        assertEquals("还没接上过 ⇒ 全列", DrawerItem.entries.toList(), drawerEntries(null).map { it.item })
        val carrying = drawerEntries().filter { it.plugin != null }.map { it.item }
        assertEquals("此刻带插件名的只有「计划」（文件 · 屏幕属内核、恒列）", listOf(DrawerItem.Plan), carrying)
        assertEquals(
            "可选的都关着 ⇒ 只少带插件名的那几项",
            DrawerItem.entries - carrying.toSet(),
            drawerEntries(machine).map { it.item },
        )
        val allOn = machine.map { FeatureState.On(it.name, it.tier, emptyList()) }
        assertEquals("都开着 ⇒ 全列", DrawerItem.entries.toList(), drawerEntries(allOn).map { it.item })
    }

    @Test
    fun longPressingNewConversationDoesNothingYet() {
        // 选账号要先接 accounts-list；这次只有一个默认账号 ⇒ 长按没有反应。
        assertTrue("没有一项带长按动作：${drawerEntries()}", drawerEntries().all { it.onLongPress == null })
        val drawer = codeOnly(source("AppDrawer.kt"))
        assertFalse("抽屉里不许接长按", drawer.contains("onLongClick"))
    }

    // ---- 每项去哪 ---------------------------------------------------------------

    @Test
    fun eachItemGoesWhereTheDesignSays() {
        fun go(action: DrawerAction) =
            drawerDestination(
                action = action,
                hostId = "h1",
                newConversationId = newId,
                openFiles = { "session/files-$it" },
            )
        assertEquals(DrawerNav(Screen.Chat.of("h1", newId(), isNew = true), replacesChat = true), go(DrawerAction.NewConversation))
        assertEquals(DrawerNav(Screen.Conversations.of("h1"), replacesChat = false), go(DrawerAction.Conversations))
        assertEquals("历史另起一屏", DrawerNav(Screen.History.of("h1"), replacesChat = false), go(DrawerAction.History))
        assertEquals(DrawerNav("session/files-h1", replacesChat = false), go(DrawerAction.Files))
        // 「终端名单」直开名单（同桌面），不先开一个终端标签页：附着了才开。
        assertEquals(DrawerNav(Screen.Terminals.of("h1"), replacesChat = false), go(DrawerAction.Terminal))
        assertEquals(DrawerNav(Screen.Plan.of("h1", null), replacesChat = false), go(DrawerAction.Plan))
        assertEquals(DrawerNav(Screen.Screens.route, replacesChat = false), go(DrawerAction.Screens))
        assertEquals(DrawerNav(Screen.Chat.of("h1", "s7"), replacesChat = true), go(DrawerAction.OpenRecent("s7")))
        assertEquals(DrawerNav(Screen.Hosts.route, replacesChat = false), go(DrawerAction.Servers))
        assertEquals(DrawerNav(Screen.Settings.route, replacesChat = false), go(DrawerAction.Settings))
        // 新建会话里换到另一台 · 在一条会话里点新建（带那条的目录）：那台上空的新建会话，换掉当前这条。
        assertEquals(DrawerNav(Screen.Chat.of("h2", newId(), isNew = true), replacesChat = true), go(DrawerAction.NewDraft("h2", null)))
        assertEquals(
            DrawerNav("chat/h1/${newId()}?new=true&cwd=%2Fh%2Fmy%20proj", replacesChat = true),
            go(DrawerAction.NewDraft("h1", "/h/my proj")),
        )
    }

    @Test
    fun everyItemMapsToItsOwnAction() {
        assertEquals(
            listOf(DrawerAction.NewConversation, DrawerAction.Conversations, DrawerAction.History, DrawerAction.Files, DrawerAction.Terminal, DrawerAction.Plan, DrawerAction.Screens),
            drawerEntries().map { it.item.action() },
        )
    }

    @Test
    fun theChatScreenOpensTheDrawerAndTheNavLayerFollowsIt() {
        val route = codeOnly(source("ChatRoute.kt"))
        assertTrue("聊天屏要包在抽屉里", route.contains("ChatDrawer("))
        assertTrue("顶栏左上是 list 图标", route.contains("Ph.List"))
        val drawer = codeOnly(source("AppDrawer.kt"))
        assertTrue("抽屉画的是那份数据，照当前那台的插件筛", drawer.contains("drawerEntries(features)"))
        assertTrue("从左边缘右滑也能拉出", drawer.contains("gesturesEnabled = true"))
        val nav = codeOnly(source("SessionsRoutes.kt"))
        assertTrue("导航层按 drawerDestination 走", nav.contains("drawerDestination("))
        assertTrue("「会话」路由画的是栏屏", nav.substringAfter("composable(Screen.Conversations.route)").substringBefore("\n}\n").contains("BarRoute("))
        assertTrue("「历史」路由画的是历史屏", nav.substringAfter("composable(Screen.History.route)").substringBefore("\n}\n").contains("ChatsRoute("))
        val feature = codeOnly(source("SessionsFeature.kt"))
        assertTrue("「历史」登在 sessions 那一行", feature.contains("Screen.History.route"))
        val bar = codeOnly(source("BarRoute.kt"))
        assertTrue("栏屏与历史屏都包在抽屉里", bar.contains("ChatDrawer(") && codeOnly(source("ChatsRoute.kt")).contains("ChatDrawer("))
        assertTrue("栏屏每台只问组那一片", bar.contains("listed = false"))
        assertTrue("栏屏的 SSH 持有者与历史屏的分开", bar.contains("::barHolder") && !bar.contains("conversationsHolder"))
    }

    @Test
    fun theTerminalListPageAndTheDialogShareOneRoster() {
        val src = codeOnly(source("TerminalManager.kt"))
        assertEquals("名单只在一处读（rememberTerminalRoster）", 1, Regex("""terminals\.list\(\)""").findAll(src).count())
        for (host in listOf("fun TerminalManagerDialog(", "fun TerminalsPage(")) {
            val body = src.substringAfter(host).substringBefore("\n}\n")
            assertTrue("$host 经 rememberTerminalRoster 取名单", body.contains("rememberTerminalRoster("))
        }
        val nav = codeOnly(source("SessionsRoutes.kt"))
        assertTrue("Terminals 路由画的是名单页", nav.contains("TerminalsPage("))
    }

    // ---- 「最近」（列什么由 sessions 交，见 `RecentEntriesTest`） ----------------------

    @Test
    fun recentFillsTheSpaceWithoutScrollingOrHalfRows() {
        assertEquals("放得下几行就几行", 3, recentFitCount(availablePx = 100 + 3 * 48 + 47, headerPx = 100, rowPx = 48, total = 10))
        assertEquals("不超过手上有的条数", 2, recentFitCount(availablePx = 1000, headerPx = 100, rowPx = 48, total = 2))
        assertEquals("一行都放不下 ⇒ 小标题也不画", 0, recentFitCount(availablePx = 140, headerPx = 100, rowPx = 48, total = 5))
        assertEquals(0, recentFitCount(availablePx = 1000, headerPx = 100, rowPx = 48, total = 0))
        val drawer = codeOnly(source("AppDrawer.kt"))
        assertFalse("「最近」不滚动", drawer.contains("verticalScroll") || drawer.contains("LazyColumn"))
    }

    // ---- 加完一台 ⇒ 这台上空的新对话 --------------------------------------------------

    @Test
    fun addingAServerLandsOnItsEmptyNewConversation() {
        assertEquals(Screen.Chat.of("h9", newId(), isNew = true), freshLanding("h9", newId))
        val nav = codeOnly(source("MachinesRoutes.kt"))
        assertTrue("加一台的那条路由要接上加完之后去哪", nav.contains("onAdded ="))
    }

    // ---- 别处不另开的入口 ---------------------------------------------------------

    @Test
    fun theEntrancesTheDrawerReplacedAreGone() {
        val route = codeOnly(source("ChatRoute.kt"))
        // 每一项头一个字是哪个键（agent 那一项照抄那台写好的那一句，记作 agents）：两向相等（多一项 · 少一项都红）。
        val items =
            Regex("DropdownMenuItem\\([\\s\\S]*?(?:copyText\\(\"([^\"]+)\"|Text\\(a\\.text\\))")
                .findAll(route)
                .map { it.groupValues[1].ifEmpty { "agents" } }
                .toList()
        assertEquals(
            "聊天屏 ⋯ 菜单只放对这条会话本身做的事：agent · 改标题 · 轮换 · 打开工作目录（终端是顶栏常驻那一颗，计划是抽屉里的全局去处）",
            listOf("agents", "history.menu.rename", "machinePage.tab.rot", "tabBarView.tab.cwdHint"),
            items,
        )
        assertEquals(items.size, Regex("DropdownMenuItem\\(").findAll(route).count())
        for (gone in listOf("onOpenConversations", "onNewConversation", "onSwitchHost", "onOpenSettings")) {
            assertFalse("聊天屏不再有 $gone 这个入口", route.contains(gone))
        }
        assertFalse("聊天屏顶栏不再有「新对话」", route.contains("CHAT_TOPBAR_VISIBLE_LABEL"))

        for (gone in listOf("历史对话", "切换机器", "enum class ChatMenuItem")) {
            assertFalse("⋮ 菜单里的「$gone」该归抽屉了", route.contains(gone))
        }

        val settings = codeOnly(source("SettingsEntry.kt"))
        assertFalse("设置里不再有「打开终端」", settings.contains("打开终端"))

        val conversations = codeOnly(source("ChatsRoute.kt"))
        assertFalse("会话屏不再有自己的「新建会话」", conversations.contains("ExtendedFloatingActionButton"))

        val hosts = codeOnly(source("HostScreens.kt"))
        assertFalse("机器列表不再有自己进设置的那颗", Regex("""\bonSettings\b""").containsMatchIn(hosts))
    }

    private fun codeOnly(text: String): String = KotlinSourceScanner.codeOnlyKeepingLiterals(text)

    private fun source(name: String): String {
        val dir = File("src/main/kotlin").takeIf { it.isDirectory } ?: File("app/src/main/kotlin")
        return dir.walkTopDown().first { it.isFile && it.name == name }.readText()
    }
}
