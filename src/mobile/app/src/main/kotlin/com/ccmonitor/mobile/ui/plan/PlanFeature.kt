package com.ccmonitor.mobile.ui.plan

import androidx.navigation.NavGraphBuilder
import com.ccmonitor.mobile.ui.nav.FeatureRoute
import com.ccmonitor.mobile.ui.nav.MobileFeature
import com.ccmonitor.mobile.ui.nav.Screen

/** plan 在手机登记处那一行：计划三屏。 */
val planFeature =
    MobileFeature(
        name = "plan",
        routes =
            listOf(
                FeatureRoute(Screen.Plan.route, NavGraphBuilder::planRoute),
                FeatureRoute(Screen.PlanSlice.route, NavGraphBuilder::planSliceRoute),
                FeatureRoute(Screen.PlanCell.route, NavGraphBuilder::planCellRoute),
            ),
    )
