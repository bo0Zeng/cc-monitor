package com.ccmonitor.mobile.ui.sessions.history

import com.ccmonitor.mobile.core.claude.link.Toned
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.CanDelete
import com.ccmonitor.mobile.core.wire.gen.RowArchive
import com.ccmonitor.mobile.core.wire.gen.SessionDot
import com.ccmonitor.mobile.core.wire.gen.Tone
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 长按一行那一列：项照那一行的格选字；能不能删照那台判的 `can.delete`（删除确认的正文是核心写好的，见 ChatsBoardTest）。 */
class RowMenuTest {
    private fun row(
        hidden: String? = null,
        starred: Boolean = false,
        can: CanDelete = CanDelete.YES,
        archive: RowArchive? = null,
    ) = ChatRow("h1", "s1", "修登录", 0, null, null, null, Toned("空闲", Tone.PLAIN), SessionDot.IDLE, hidden = hidden, starred = starred, canDelete = can, archive = archive)

    private val noop = MenuOps({}, {}, {}, {}, {}, {})

    @Test
    fun `那一家不归档 ⇒ 五项照次序；删除在最后、红`() {
        val items = rowMenu(row(), noop)
        assertEquals(
            listOf("history.menu.star", "history.menu.rename", "history.menu.hide", "history.menu.newInDir", "history.menu.delete").map { copyText(it) },
            items.map { it.text },
        )
        assertTrue(items.last().danger)
        assertTrue(items.all { it.enabled })
    }

    @Test
    fun `行上带归档那一格 ⇒ 删除前多一项，字照那一格（归档 · 取消归档）`() {
        var hit = ""
        val ops = MenuOps({}, {}, {}, {}, {}, archive = { hit = "archive" })
        val items = rowMenu(row(archive = RowArchive(false, "收进档案", "归档失败 · 修登录")), ops)
        assertEquals(
            listOf(copyText("history.menu.star"), copyText("history.menu.rename"), copyText("history.menu.hide"), copyText("history.menu.newInDir"), "收进档案", copyText("history.menu.delete")),
            items.map { it.text },
        )
        items[4].onClick()
        assertEquals("archive", hit)
        assertEquals("从档案取回", rowMenu(row(archive = RowArchive(true, "从档案取回", "")), noop)[4].text)
    }

    @Test
    fun `标了星 ⇒ 取消标星；隐藏着 ⇒ 取消隐藏、下面一行是那台说的为什么`() {
        val items = rowMenu(row(hidden = "照规则隐藏", starred = true), noop)
        assertEquals(copyText("history.menu.unstar"), items[0].text)
        assertEquals(copyText("history.menu.unhide"), items[2].text)
        assertEquals("照规则隐藏", items[2].hint)
        assertNull(rowMenu(row(), noop)[2].hint)
    }

    @Test
    fun `运行中 ⇒ 删除灰着、下面写先结束；说不准 ⇒ 照样能点`() {
        val live = rowMenu(row(can = CanDelete.LIVE), noop).last()
        assertFalse(live.enabled)
        assertEquals(copyText("history.delete.liveHint"), live.hint)
        assertTrue(rowMenu(row(can = CanDelete.UNSURE), noop).last().enabled)
    }
}
