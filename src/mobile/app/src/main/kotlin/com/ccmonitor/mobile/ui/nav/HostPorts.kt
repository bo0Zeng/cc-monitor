package com.ccmonitor.mobile.ui.nav

import androidx.compose.runtime.staticCompositionLocalOf

/*
 * 宿主口：几个功能都要、由一个功能在登记处的 `host` 里供给的那几下（功能之间不为它长 import 边）。
 * 今天都由 sessions 供给（它管标签页）。
 */

/**
 * 在一台上新开一个终端 tab、敲给定的那一行并切过去。
 * 登录抽屉的［在终端里登录］从这里取，三处开抽屉的入口不用一层层往下传。
 */
val LocalOpenTerminal = staticCompositionLocalOf<(hostId: String, line: String) -> Unit> { error("LocalOpenTerminal not provided") }

/** 开一台的文件 tab 并切过去；[path] 给了 ⇒ 打开那个路径。 */
val LocalOpenFiles = staticCompositionLocalOf<(hostId: String, path: String?) -> Unit> { error("LocalOpenFiles not provided") }
