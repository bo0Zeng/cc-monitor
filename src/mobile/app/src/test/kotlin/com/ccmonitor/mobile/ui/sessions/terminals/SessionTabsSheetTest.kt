package com.ccmonitor.mobile.ui.sessions.terminals

import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.ui.sessions.terminals.SessionTabManager.OpenSession
import com.ccmonitor.mobile.ui.sessions.terminals.SessionTabManager.TabTarget
import org.junit.Assert.assertEquals
import org.junit.Test

/** 面板可读标签的纯函数：[tabBaseLabel] 的兜底链与 [numberDuplicates] 的同名副本编号。 */
class SessionTabsSheetTest {
    private fun sess(
        target: TabTarget,
        label: String? = null,
    ) = OpenSession(key = "sess-0", hostId = "h1", target = target, label = label)

    // 兜底链第 1 级：label 优先——即便 tmuxSession 同时在场。
    @Test
    fun labelWinsOverTmuxAndSid() {
        val s = sess(TabTarget.Terminal(tmuxSession = "work"), label = "修复登录 bug")
        assertEquals("devbox · 修复登录 bug", tabBaseLabel(s, "devbox"))
    }

    // 兜底链第 2 级：无 label → tmux 会话名（attach tab）。
    @Test
    fun tmuxSessionFallsBackWhenNoLabel() {
        val s = sess(TabTarget.Terminal(tmuxSession = "work"))
        assertEquals("devbox · work", tabBaseLabel(s, "devbox"))
    }

    // 兜底链第 3 级：全无 → 纯主机名（默认终端 tab）。
    @Test
    fun plainTerminalShowsHostLabelOnly() {
        assertEquals("devbox", tabBaseLabel(sess(TabTarget.Terminal()), "devbox"))
    }

    // 文件 tab 无 Terminal payload → 纯主机名（类型符 📁 由渲染处另加）。
    @Test
    fun filesShowsHostLabelOnly() {
        assertEquals("devbox", tabBaseLabel(sess(TabTarget.Files), "devbox"))
    }

    // 编号规则：首个不编号，第 2/3 次出现补编号（文案键 mobTabs.row.numbered）；不同名互不影响；顺序保持。
    @Test
    fun numberDuplicatesAppendsOrdinalFromSecondOccurrence() {
        val n = { l: String, i: Int -> copyText("mobTabs.row.numbered", "label" to l, "n" to i) }
        assertEquals(
            listOf("devbox", "nas", n("devbox", 2), n("devbox", 3), n("nas", 2)),
            numberDuplicates(listOf("devbox", "nas", "devbox", "devbox", "nas")),
        )
    }

    @Test
    fun numberDuplicatesLeavesUniqueLabelsUntouched() {
        assertEquals(listOf("a", "b", "c"), numberDuplicates(listOf("a", "b", "c")))
        assertEquals(emptyList<String>(), numberDuplicates(emptyList()))
    }
}
