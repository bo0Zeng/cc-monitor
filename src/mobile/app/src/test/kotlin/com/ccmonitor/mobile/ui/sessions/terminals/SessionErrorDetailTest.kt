package com.ccmonitor.mobile.ui.sessions.terminals

import com.ccmonitor.mobile.link.Problem
import org.junit.Assert.assertEquals
import org.junit.Test

/** 会话页接不上那一态：屏上只说「无法连接」，那一句与核心写好的详情都进［复制详情］，不丢一样。 */
class SessionErrorDetailTest {
    @Test
    fun `the copy detail carries the sentence and the core's detail`() {
        assertEquals("成环了\n原话：jump loop", sessionErrorDetail(Problem("成环了", "原话：jump loop")))
    }

    @Test
    fun `without a detail the sentence alone is copied`() {
        assertEquals("boom", sessionErrorDetail(Problem("boom", " ")))
    }
}
