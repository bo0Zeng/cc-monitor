package com.ccmonitor.mobile.ui.screens

import androidx.navigation.NavGraphBuilder
import com.ccmonitor.mobile.ui.nav.FeatureRoute
import com.ccmonitor.mobile.ui.nav.MobileFeature
import com.ccmonitor.mobile.ui.nav.Screen

/** screens 在手机登记处那一行：远端屏幕一屏（名单 ＋ 一格）与它的注入。 */
val screensFeature =
    MobileFeature(
        name = "screens",
        routes = listOf(FeatureRoute(Screen.Screens.route, NavGraphBuilder::screensRoute)),
        module = screensModule,
    )
