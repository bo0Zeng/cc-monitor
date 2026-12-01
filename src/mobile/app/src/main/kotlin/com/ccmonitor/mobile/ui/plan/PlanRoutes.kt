package com.ccmonitor.mobile.ui.plan

import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.compose.composable
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.optionalString

// 计划三屏：片 → 大纲 → 一格详情（一格里点子格再压一层；返回一层退一层）。

/** 片：这台的 pb 工作区与片。 */
internal fun NavGraphBuilder.planRoute(nav: NavHostController) {
    composable(Screen.Plan.route, arguments = listOf(optionalString("sid"))) { entry ->
        val hostId = entry.arguments?.getString("hostId").orEmpty()
        val sid = entry.arguments?.getString("sid")
        PlanSlicesScreen(hostId, onBack = { nav.popBackStack() }, onOpen = { ws, slice -> nav.navigate(Screen.PlanSlice.of(hostId, ws, slice, sid)) })
    }
}

/** 大纲：一个工作区里的一片。 */
internal fun NavGraphBuilder.planSliceRoute(nav: NavHostController) {
    composable(Screen.PlanSlice.route, arguments = listOf(optionalString("ws"), optionalString("slice"), optionalString("sid"))) { entry ->
        val a = entry.arguments
        val hostId = a?.getString("hostId").orEmpty()
        val ws = a?.getString("ws").orEmpty()
        val slice = a?.getString("slice").orEmpty()
        PlanOutlineScreen(hostId, ws, slice, a?.getString("sid"), onBack = { nav.popBackStack() }, onOpenCell = { nav.navigate(Screen.PlanCell.of(hostId, ws, slice, it)) })
    }
}

/** 一格详情。 */
internal fun NavGraphBuilder.planCellRoute(nav: NavHostController) {
    composable(Screen.PlanCell.route, arguments = listOf(optionalString("ws"), optionalString("slice"), optionalString("id"))) { entry ->
        val a = entry.arguments
        val hostId = a?.getString("hostId").orEmpty()
        val ws = a?.getString("ws").orEmpty()
        val slice = a?.getString("slice").orEmpty()
        val id = a?.getString("id").orEmpty()
        PlanCellScreen(hostId, ws, slice, id, onBack = { nav.popBackStack() }, onOpenCell = { nav.navigate(Screen.PlanCell.of(hostId, ws, slice, it)) })
    }
}
