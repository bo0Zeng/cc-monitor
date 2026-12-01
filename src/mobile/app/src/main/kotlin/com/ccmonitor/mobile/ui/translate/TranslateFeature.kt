package com.ccmonitor.mobile.ui.translate

import com.ccmonitor.mobile.ui.nav.MobileFeature

/** translate 在手机登记处那一行：没有自己的屏，经 `host` 往会话头槽 · 正文格口各接一样，往机器页登一行「译成」（`TranslateViews.kt`）。 */
val translateFeature =
    MobileFeature(
        name = "translate",
        host = translateHost,
        machineBlocks = listOf(langBlock),
    )
