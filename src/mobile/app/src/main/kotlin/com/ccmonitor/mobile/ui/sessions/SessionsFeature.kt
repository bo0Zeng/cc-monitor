package com.ccmonitor.mobile.ui.sessions

import androidx.navigation.NavGraphBuilder
import com.ccmonitor.mobile.ui.nav.FeatureRoute
import com.ccmonitor.mobile.ui.nav.MobileFeature
import com.ccmonitor.mobile.ui.nav.Screen

/** sessions 在手机登记处那一行：启动 · 会话栏 · 历史 · 对话 · 需手动 · 终端 · agent · 按键 · 标签页。 */
val sessionsFeature =
    MobileFeature(
        name = "sessions",
        routes =
            listOf(
                FeatureRoute(Screen.Launch.route, NavGraphBuilder::launchRoute),
                FeatureRoute(Screen.Conversations.route, NavGraphBuilder::conversationsRoute),
                FeatureRoute(Screen.History.route, NavGraphBuilder::historyRoute),
                FeatureRoute(Screen.Chat.route, NavGraphBuilder::chatRoute),
                FeatureRoute(Screen.Overview.route, NavGraphBuilder::overviewRoute),
                FeatureRoute(Screen.Terminals.route, NavGraphBuilder::terminalsRoute),
                FeatureRoute(Screen.Agents.route, NavGraphBuilder::agentsRoute),
                FeatureRoute(Screen.Agent.route, NavGraphBuilder::agentRoute),
                FeatureRoute(Screen.Session.route, NavGraphBuilder::sessionRoute),
                FeatureRoute(Screen.Keys.route, NavGraphBuilder::keysRoute),
            ),
        module = sessionsModule,
        host = sessionsHost,
    )
