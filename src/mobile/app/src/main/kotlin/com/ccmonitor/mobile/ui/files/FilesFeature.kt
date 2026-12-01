package com.ccmonitor.mobile.ui.files

import com.ccmonitor.mobile.ui.nav.MobileFeature

/** files 在手机登记处那一行：没有自己的路由（文件屏住在标签页里），只有注入。 */
val filesFeature =
    MobileFeature(
        name = "files",
        module = filesModule,
    )
