package com.ccmonitor.mobile.ui

import com.ccmonitor.mobile.ui.accounts.accountsFeature
import com.ccmonitor.mobile.ui.files.filesFeature
import com.ccmonitor.mobile.ui.machines.machinesFeature
import com.ccmonitor.mobile.ui.nav.MobileFeature
import com.ccmonitor.mobile.ui.plan.planFeature
import com.ccmonitor.mobile.ui.screens.screensFeature
import com.ccmonitor.mobile.ui.sessions.sessionsFeature
import com.ccmonitor.mobile.ui.translate.translateFeature

/** 手机登记处：一行一个有手机界面的功能，先后照后端登记处（`stream/inbound/registry/mod.rs` 的 FEATURES）。 */
val MOBILE_FEATURES: List<MobileFeature> =
    listOf(
        sessionsFeature,
        accountsFeature,
        filesFeature,
        machinesFeature,
        screensFeature,
        planFeature,
        translateFeature,
    )
