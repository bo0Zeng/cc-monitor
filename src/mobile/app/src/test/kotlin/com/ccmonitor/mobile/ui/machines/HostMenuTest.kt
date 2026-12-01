package com.ccmonitor.mobile.ui.machines

import org.junit.Assert.assertEquals
import org.junit.Test

/** 机器列表一台的 ⋯：编辑 · 文件 · 删除；文件属内核 files，不过插件开关。 */
class HostMenuTest {
    @Test
    fun `编辑 · 文件 · 删除三项恒列、照这个顺序`() {
        assertEquals(listOf(HostMenuItem.Edit, HostMenuItem.Files, HostMenuItem.Delete), hostMenuItems())
    }
}
