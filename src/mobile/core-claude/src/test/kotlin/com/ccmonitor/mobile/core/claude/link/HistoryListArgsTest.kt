package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.HistoryListReq
import com.ccmonitor.mobile.core.wire.gen.HistorySort
import com.ccmonitor.mobile.core.wire.gen.LOCAL
import org.junit.Assert.assertEquals
import org.junit.Test

/** `history-list` 的入参：`origin` 总带（那台眼里的这台）；每个筛选只带自己那一格，没设的格不出现（那台照缺省）。 */
class HistoryListArgsTest {
    @Test
    fun eachFilterCarriesOnlyItsOwnCell() {
        val here = "origin" to LOCAL
        assertEquals("什么都没设 ⇒ 只带 origin", mapOf(here), HistoryList.args(ListAsk()))
        assertEquals(mapOf(here, "query" to "登录"), HistoryList.args(ListAsk(query = "登录")))
        assertEquals(mapOf(here, "within_days" to 7L), HistoryList.args(ListAsk(withinDays = 7)))
        assertEquals(mapOf(here, "sort" to "created"), HistoryList.args(ListAsk(sort = ListSort.CREATED)))
        assertEquals(mapOf(here, "hidden" to true), HistoryList.args(ListAsk(hidden = true)))
        assertEquals(
            mapOf(here, "query" to "q", "within_days" to 30L, "sort" to "activity", "hidden" to true),
            HistoryList.args(ListAsk("q", 30, ListSort.ACTIVITY, true)),
        )
    }

    /** 入参照生成的 `HistoryListReq` 出；界面那两样排序上线交的是生成的 `HistorySort`。 */
    @Test
    fun theArgsAreWhatTheGeneratedRequestWrites() {
        assertEquals(
            Commands.HistoryList.args(HistoryListReq(origin = LOCAL, query = "q", sort = HistorySort.CREATED, withinDays = 7L, hidden = true, held = "e.1")),
            HistoryList.args(ListAsk("q", 7, ListSort.CREATED, true), "e.1"),
        )
        assertEquals(listOf(HistorySort.ACTIVITY, HistorySort.CREATED), ListSort.entries.map { it.wire })
    }
}
