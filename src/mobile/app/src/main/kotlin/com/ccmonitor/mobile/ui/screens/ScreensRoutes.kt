package com.ccmonitor.mobile.ui.screens

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import com.ccmonitor.mobile.ui.nav.Screen

/** 远端屏幕：名单与一格在同一屏里换层（返回键先回名单，再退出）。 */
internal fun NavGraphBuilder.screensRoute(nav: NavHostController) {
    composable(Screen.Screens.route) {
        ScreensScreen(onBack = { nav.popBackStack() })
    }
}
