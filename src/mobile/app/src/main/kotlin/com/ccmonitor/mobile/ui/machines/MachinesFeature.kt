package com.ccmonitor.mobile.ui.machines

import androidx.navigation.NavGraphBuilder
import com.ccmonitor.mobile.ui.nav.FeatureRoute
import com.ccmonitor.mobile.ui.nav.MobileFeature
import com.ccmonitor.mobile.ui.nav.Screen

/** machines 在手机登记处那一行：服务器列表 · 密钥 · 加一台 · 改一台。 */
val machinesFeature =
    MobileFeature(
        name = "machines",
        routes =
            listOf(
                FeatureRoute(Screen.Hosts.route, NavGraphBuilder::hostsRoute),
                FeatureRoute(Screen.Identities.route, NavGraphBuilder::identitiesRoute),
                FeatureRoute(Screen.HostNew.route, NavGraphBuilder::hostNewRoute),
                FeatureRoute(Screen.HostEdit.route, NavGraphBuilder::hostEditRoute),
            ),
        module = machinesModule,
    )
