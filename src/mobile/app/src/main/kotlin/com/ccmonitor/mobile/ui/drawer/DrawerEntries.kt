package com.ccmonitor.mobile.ui.drawer

import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.core.wire.gen.OptionalPlugin
import com.ccmonitor.mobile.ui.nav.pluginShown

/** 抽屉里有什么：项、顺序、文案都住这里，[ChatDrawer] 只负责画。没路可走的项不列。 */
enum class DrawerItem {
    NewConversation,
    Conversations,
    History,
    Files,
    Terminal,
    Plan,
    Screens,
}

/** 抽屉里点下去的每一件事。去哪由导航层 `drawerDestination` 定。 */
sealed interface DrawerAction {
    data object NewConversation : DrawerAction

    /** 会话栏屏（同桌面 tab 栏那一份）。 */
    data object Conversations : DrawerAction

    /** 历史屏（各台的会话历史清单；与桌面栏顶「更多去处」里的「历史」同键）。 */
    data object History : DrawerAction

    data object Files : DrawerAction

    data object Terminal : DrawerAction

    /** 这台的计划页（全局去处，与桌面栏顶「更多去处」里的「计划」同一个；聊天 ⋯ 里不再另有一项）。 */
    data object Plan : DrawerAction

    /** 远端屏幕（各台的屏按台分组，与桌面栏顶「屏幕」同一个去处）。 */
    data object Screens : DrawerAction

    /** 底行点名字那半 ⇒ 服务器列表。 */
    data object Servers : DrawerAction

    /** 底行 ⚙。 */
    data object Settings : DrawerAction

    /**
     * 一张新的新建会话：换机器（新建会话里点机器 chip 选了另一台）· 在一条会话里点「新建会话」（[cwd] ＝ 那条的目录）。
     * 抽屉上那一项本身是 [NewConversation]，聊天屏知道这条会话的目录时换成这一形。
     */
    data class NewDraft(
        val hostId: String,
        val cwd: String?,
    ) : DrawerAction

    /** 「最近」里点一条 ⇒ 打开它、接着聊。 */
    data class OpenRecent(
        val sessionId: String,
    ) : DrawerAction
}

/**
 * 抽屉上半的一项：行首一个 Phosphor 图标 ＋ 字（「新对话」不再用强调色的字）。
 *
 * @property onLongPress 长按做什么。目前恒为 null：选账号要先接 `accounts-list`。
 * @property plugin 这一项属于哪个可选插件（生成的 [OptionalPlugin]）；内核的不带。摆不摆照 `pluginShown`。
 */
data class DrawerEntry(
    val item: DrawerItem,
    val icon: Ph,
    val label: String,
    val onLongPress: DrawerAction? = null,
    val plugin: OptionalPlugin? = null,
)

/** 抽屉上半那几项；[features] 是当前那台 hello 的插件开关（还没接上过 ⇒ `null`，全列），没开的插件那一项不列。 */
fun drawerEntries(features: List<FeatureState>? = null): List<DrawerEntry> =
    listOf(
        DrawerEntry(DrawerItem.NewConversation, Ph.PlusCircle, copyText("newSession.title.plain")),
        DrawerEntry(DrawerItem.Conversations, Ph.Chats, copyText("mobDrawer.item.sessions")),
        DrawerEntry(DrawerItem.History, Ph.ArrowCounterClockwise, copyText("main.cmd.openHistory")),
        DrawerEntry(DrawerItem.Files, Ph.FolderSimple, copyText("mobDrawer.item.files")),
        DrawerEntry(DrawerItem.Terminal, Ph.TerminalWindow, copyText("main.cmd.openTerminals")),
        DrawerEntry(DrawerItem.Plan, Ph.CheckSquare, copyText("plan.page.title"), plugin = OptionalPlugin.PLAN),
        DrawerEntry(DrawerItem.Screens, Ph.Monitor, copyText("main.cmd.openScreens")),
    ).filter { pluginShown(features, it.plugin) }

fun DrawerItem.action(): DrawerAction =
    when (this) {
        DrawerItem.NewConversation -> DrawerAction.NewConversation
        DrawerItem.Conversations -> DrawerAction.Conversations
        DrawerItem.History -> DrawerAction.History
        DrawerItem.Files -> DrawerAction.Files
        DrawerItem.Terminal -> DrawerAction.Terminal
        DrawerItem.Plan -> DrawerAction.Plan
        DrawerItem.Screens -> DrawerAction.Screens
    }

/** 「最近」里的一行：只有标题。编号只用来打开它，不上屏。列什么由调用方交（[ChatDrawer] 的 `recent`）。 */
data class RecentEntry(
    val sessionId: String,
    val title: String,
)

/**
 * 「最近」那一截放得下几行：放满为止、不滚动、不画半行。一行都放不下 ⇒ 0（小标题也不画）。
 */
fun recentFitCount(
    availablePx: Int,
    headerPx: Int,
    rowPx: Int,
    total: Int,
): Int {
    if (total <= 0 || rowPx <= 0) return 0
    return ((availablePx - headerPx) / rowPx).coerceIn(0, total)
}

/** 抽屉顶上那个名字（经文案表，与窗口的基础标题同一个键）。 */
fun drawerTitle(): String = copyText("needs.windowTitle.base")

val RECENT_HEADER: String get() = copyText("mobDrawer.recent.title")

fun serverRowLabel(name: String?): String = if (name.isNullOrBlank()) copyText("detail.label.machine") else copyText("mobDrawer.server.named", "name" to name)

/** 底行设置那颗（gear-six）念给读屏软件听的字。 */
val SETTINGS_DESCRIPTION: String get() = copyText("mobDrawer.settings.aria")

/** 聊天屏左上那颗（list）念给读屏软件听的字。 */
val DRAWER_OPEN_DESCRIPTION: String get() = copyText("mobDrawer.open.aria")

/** 抽屉里一件事的去处：[route]；[replacesChat] = 换掉当前这条对话，而不是往返回栈上叠一屏。 */
data class DrawerNav(
    val route: String,
    val replacesChat: Boolean,
)
