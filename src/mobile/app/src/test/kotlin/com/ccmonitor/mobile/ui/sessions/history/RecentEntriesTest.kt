package com.ccmonitor.mobile.ui.sessions.history

import com.ccmonitor.mobile.core.claude.link.Toned
import com.ccmonitor.mobile.core.wire.gen.SessionDot
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.ui.drawer.RecentEntry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** 抽屉「最近」列什么（sessions 交给抽屉的那一份，[recentEntries]）。 */
class RecentEntriesTest {
    @Test
    fun recentShowsOnlyTitlesInTheCoresOrder() {
        // 核心 `history-list` 已按最后活动排好：「最近」照它的先后，不按自己的时间重排。
        val rows = listOf(row("b", "新的"), row("c", "中间"), row("a", "旧的"))
        assertEquals(listOf("新的", "中间", "旧的"), recentEntries(rows)!!.map { it.title })
        assertEquals(
            "一行只有标题（和打开它要的编号），没有时间、状态、消息数",
            setOf("sessionId", "title"),
            RecentEntry::class.java.declaredFields
                .map { it.name }
                .filterNot { it.startsWith("$") }
                .toSet(),
        )
    }

    @Test
    fun recentIsAbsentUntilTheListArrives() {
        assertNull("列表还没拿到 ⇒ 整段不出", recentEntries(null))
        assertNull("拿到了但一条都没有 ⇒ 也不出", recentEntries(emptyList()))
    }

    private fun row(
        id: String,
        title: String,
    ) = ChatRow(hostId = "h", sessionId = id, label = title, at = 0, atText = "09:00", section = null, agentTag = null, status = Toned("空闲", Tone.PLAIN), dot = SessionDot.IDLE)
}
