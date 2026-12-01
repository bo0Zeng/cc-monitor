package com.ccmonitor.mobile.ui.nav

import androidx.compose.runtime.Composable
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.featureOn
import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.core.wire.gen.OptionalPlugin
import kotlinx.coroutines.flow.StateFlow
import org.koin.core.module.Module

/** 一条目的地：[route] 就是 [Screen] 里那一条的路由串；[add] 把它加进导航图。 */
class FeatureRoute(
    val route: String,
    val add: NavGraphBuilder.(NavHostController) -> Unit,
)

/** 包在整张导航图外面的一层（交回进程回来前的状态 · 往下递一口 CompositionLocal）。 */
typealias FeatureHost = @Composable (nav: NavHostController, content: @Composable () -> Unit) -> Unit

/**
 * 手机登记处的一行：一个有手机界面的功能登自己那一份（`ui/<名>/<名>Feature.kt`），汇总表 `MOBILE_FEATURES` 一行一个。
 * [name] 是全仓那一套功能名（登记处那一套，生成的 `Plugin`）；[module] 是它的注入表。
 */
class MobileFeature(
    val name: String,
    val routes: List<FeatureRoute> = emptyList(),
    val module: Module? = null,
    val host: FeatureHost? = null,
    /** 往机器页（设置里「{machine} 上的偏好」那一节末尾）摆的块，照 [machineBlocksOn] 摆；块自己不判开没开。 */
    val machineBlocks: List<MachineBlock> = emptyList(),
)

/** 机器页的一块：交给它的是那台（[MachineRowAt]）。 */
typealias MachineBlock = @Composable (MachineRowAt) -> Unit

/** 机器页交给插件那一块的：那台（[host] 是这台的键、[machine] 是它在手机上的名字）· 问它的链接 · 它 hello 说的插件开没开。 */
class MachineRowAt(
    val link: CoreLink,
    val host: String,
    val machine: String,
    val features: StateFlow<List<FeatureState>?>,
)

/**
 * 机器页照登记处 [features] 摆哪几块：只取那台 hello 说开着的插件的（[featureOn]）。跟入口的 [pluginShown] 不是一件事：
 * 入口还没接上过照摆（进去那一页自己说离线），机器块要那台答过、说开着才有东西画 ⇒ [on] 为 `null` 不摆。
 */
fun machineBlocksOn(
    features: List<MobileFeature>,
    on: List<FeatureState>?,
): List<MachineBlock> = features.filter { featureOn(on, it.name) }.flatMap { it.machineBlocks }

/**
 * 属于可选插件 [plugin]（生成的 [OptionalPlugin]，登记处标了可选的那几个）的那个入口（抽屉一项 · 设置一行）此刻摆不摆，照当前那台 hello 的 [features]：读格用 [featureOn]，外面再加两条——
 * 内核的入口（[plugin] 为 `null`）恒摆；还没接上过（[features] 为 `null`）⇒ 摆（进去那一页自己画离线 · 读不出）。
 * 导航图不照它筛：目的地带台的编号，换台、hello 到了图都不重建。
 */
fun pluginShown(
    features: List<FeatureState>?,
    plugin: OptionalPlugin?,
): Boolean = plugin == null || features == null || featureOn(features, plugin.wire)

/**
 * 各功能登的目的地加上公共的那几条，照 [order]（按路由串）排好。
 * 登了没排进去 · 排了没人登 · 同一条登了两次 ⇒ 当场炸（导航图缺一条是运行期才看得见的错）。
 */
fun navRoutes(
    features: List<MobileFeature>,
    public: List<FeatureRoute>,
    order: List<String>,
): List<FeatureRoute> {
    val all = public + features.flatMap { it.routes }
    val byRoute = all.associateBy { it.route }
    check(byRoute.size == all.size) { "同一条路由登了两次：${all.groupBy { it.route }.filterValues { it.size > 1 }.keys}" }
    check(order.toSet().size == order.size) { "先后表里有重的：$order" }
    check(byRoute.keys == order.toSet()) {
        "先后表与登的对不上：没人登 ${order - byRoute.keys}，没排进去 ${byRoute.keys - order.toSet()}"
    }
    return order.map { byRoute.getValue(it) }
}
