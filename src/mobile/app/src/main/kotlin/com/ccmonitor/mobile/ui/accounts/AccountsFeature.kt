package com.ccmonitor.mobile.ui.accounts

import androidx.navigation.NavGraphBuilder
import com.ccmonitor.mobile.ui.nav.FeatureRoute
import com.ccmonitor.mobile.ui.nav.MobileFeature
import com.ccmonitor.mobile.ui.nav.Screen

/** accounts 在手机登记处那一行：账号 · 用量 · 轮换的两形。 */
val accountsFeature =
    MobileFeature(
        name = "accounts",
        routes =
            listOf(
                FeatureRoute(Screen.Accounts.route, NavGraphBuilder::accountsRoute),
                FeatureRoute(Screen.Usage.route, NavGraphBuilder::usageRoute),
                FeatureRoute(Screen.Rotation.route, NavGraphBuilder::rotationRoute),
                FeatureRoute(Screen.RotationHere.route, NavGraphBuilder::rotationHereRoute),
            ),
    )
