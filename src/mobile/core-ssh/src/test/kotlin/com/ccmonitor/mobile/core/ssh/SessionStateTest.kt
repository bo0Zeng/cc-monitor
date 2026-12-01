package com.ccmonitor.mobile.core.ssh

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 名义状态算不算活跃（`activeCount` 数「还在等它回来的台数」时先看它）。 */
class SessionStateTest {
    private fun state(status: SessionStatus) = SessionState(id = "h#x", hostId = "h", label = "L", status = status)

    /** 在连 · 连着 · 断了在重连都算：重连那一段算成没活，保活服务就在断网时自停。 */
    @Test
    fun connectingConnectedAndReconnectingCountAsActive() {
        for (s in listOf(SessionStatus.CONNECTING, SessionStatus.CONNECTED, SessionStatus.RECONNECTING)) {
            assertTrue("$s 应算活跃", state(s).countsAsActive())
        }
    }

    @Test
    fun errorAloneDoesNotCount() {
        assertFalse(state(SessionStatus.ERROR).countsAsActive())
    }
}
