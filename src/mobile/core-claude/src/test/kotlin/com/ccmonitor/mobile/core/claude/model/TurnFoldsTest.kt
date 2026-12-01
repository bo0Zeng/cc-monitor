package com.ccmonitor.mobile.core.claude.model

import com.ccmonitor.mobile.core.wire.gen.BranchRun
import com.ccmonitor.mobile.core.wire.gen.Doc
import com.ccmonitor.mobile.core.wire.gen.FoldFail
import com.ccmonitor.mobile.core.wire.gen.FoldSegment
import com.ccmonitor.mobile.core.wire.gen.Inl
import com.ccmonitor.mobile.core.wire.gen.MdBlock
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.core.wire.gen.TurnPart
import com.ccmonitor.mobile.core.wire.gen.TurnPhase
import com.ccmonitor.mobile.core.wire.gen.TurnRow
import com.ccmonitor.mobile.core.wire.gen.TurnSpan
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 过程照后端 `history-turns` 的分段折：哪张卡归哪段照每段的 `ids` 查（后端划段那一处写好），`after` 那一条后面插一行过程；
 * 手机不按卡型判、不自己划段、不顺着流走 `after` → `until`。夹具只造结构（uuid · 段的成员），正文是占位字。
 */
class TurnFoldsTest {
    private fun said(u: String) = RenderUnit.UserText("$u#0", "q", u)

    private fun text(u: String) = RenderUnit.AssistantMarkdown("$u#0", Doc(listOf(MdBlock.P(listOf(Inl.Text("t")))), emptyList()), "", u)

    private fun tool(u: String) = RenderUnit.ToolCall("$u#0", "c-$u", "Read", "r", false, false, u)

    private fun seg(
        after: String,
        until: String?,
        ids: List<String>,
        parts: List<TurnPart> = listOf(TurnPart("过程", Tone.PLAIN)),
        fail: FoldFail? = null,
        phase: TurnPhase = TurnPhase.IDLE,
    ) = FoldSegment(after, 0, parts, TurnSpan("", null, null), until, null, phase, fail, ids)

    private fun turn(
        u: String,
        vararg folds: FoldSegment,
    ) = TurnRow(0, 0, u, "", "", "", "q", 0, 0, 0, 0, 0, emptyList(), "", true, TurnPhase.IDLE, folds.toList())

    private fun shape(items: List<StreamItem>) =
        items.map {
            when (it) {
                is StreamItem.Card -> it.unit.key
                is StreamItem.Process -> "proc:${it.fold.after}:${if (it.open) "open" else "shut"}"
                is StreamItem.Branch -> it.key
            }
        }

    private val units = listOf(said("u1"), tool("a1"), tool("a2"), text("a3"), tool("a4"), text("a5"), said("u2"), tool("b1"))
    private val turns =
        listOf(
            turn("u1", seg("u1", "a3", listOf("a1", "a2")), seg("a3", "a5", listOf("a4"))),
            turn("u2", seg("u2", null, listOf("b1"), phase = TurnPhase.RUNNING)),
        )

    @Test
    fun `两段之间的单元不画、只画一行过程；露着的照画；正在跑的尾巴那一段也折`() {
        assertEquals(
            listOf("u1#0", "proc:u1:shut", "a3#0", "proc:a3:shut", "a5#0", "u2#0", "proc:u2:shut"),
            shape(TurnFolds.fold(units, turns, emptySet())),
        )
    }

    @Test
    fun `点开的那一段（按 after 记）多一层：段里的卡接在过程行后面，别的段照旧收着`() {
        assertEquals(
            listOf("u1#0", "proc:u1:shut", "a3#0", "proc:a3:open", "a4#0", "a5#0", "u2#0", "proc:u2:shut"),
            shape(TurnFolds.fold(units, turns, setOf("a3"))),
        )
    }

    @Test
    fun `最上面那一段的 after 还没拉到：过程行画在那一段头一张拉到的卡前面`() {
        val tail = units.drop(1)
        assertEquals(
            listOf("proc:u1:shut", "a3#0", "proc:a3:shut", "a5#0", "u2#0", "proc:u2:shut"),
            shape(TurnFolds.fold(tail, turns, emptySet())),
        )
    }

    @Test
    fun `一张卡收在哪一段：段里的回那一段的 after，露着的 · 不在的回 null；点开画出来的卡带着它`() {
        assertEquals("a3", TurnFolds.owner(units, turns, "a4#0"))
        assertEquals("u1", TurnFolds.owner(units, turns, "a2#0"))
        assertEquals("u2", TurnFolds.owner(units, turns, "b1#0"))
        assertEquals(null, TurnFolds.owner(units, turns, "a3#0"))
        assertEquals(null, TurnFolds.owner(units, turns, "zz"))
        val open = TurnFolds.fold(units, turns, setOf("u1")).filterIsInstance<StreamItem.Card>()
        assertEquals(listOf(null, "u1", "u1", null, null, null), open.map { it.fold })
    }

    @Test
    fun `★ 哪张卡归哪段只照 ids：露着的那条不断段、另一段的 after 不断段；没有 id 的夹在同一段两张卡之间跟着那一段，在尾巴后面露着`() {
        val local = RenderUnit.UserText("local#0", "q", null)
        val gap = RenderUnit.UserText("gap#0", "q", null)
        val stream = listOf(said("u1"), tool("a1"), gap, tool("a2"), text("a3"), tool("a4"), local)
        val segs = listOf(turn("u1", seg("u1", null, listOf("a1", "a2", "a4")), seg("a3", null, emptyList())))
        assertEquals(listOf("u1", "u1", "u1"), listOf("a1#0", "gap#0", "a2#0").map { TurnFolds.owner(stream, segs, it) })
        assertEquals(null, TurnFolds.owner(stream, segs, "a3#0"))
        assertEquals("u1", TurnFolds.owner(stream, segs, "a4#0"))
        assertEquals(null, TurnFolds.owner(stream, segs, "local#0"))
    }

    @Test
    fun `★ 主线外的卡不在任何一段里：露给主线外框收，过程段收着也照出框`() {
        val stream = listOf(said("u1"), tool("a1"), tool("x1"), tool("x2"), tool("a2"), text("e1"))
        val segs = listOf(turn("u1", seg("u1", "e1", listOf("a1", "a2"))))
        val list = BranchList(listOf("x1", "x2"), listOf(BranchRun(at = 0, n = 2, said = "回退")))
        val folded = BranchFolds.fold(TurnFolds.fold(stream, segs, emptySet()), list, emptySet())
        assertEquals(listOf("u1#0", "proc:u1:shut", "branch#x1#0", "e1#0"), shape(folded))
    }

    @Test
    fun `轮次比卡先到（后端已有新的一轮、流还没送到）：那一轮一张卡都没到 ⇒ 不画它的过程行`() {
        val ahead = listOf(turns[0], turn("u2", seg("u2", "u9", listOf("b1"))), turn("u9", seg("u9", null, listOf("c1"))))
        assertEquals(
            listOf("u1#0", "proc:u1:shut", "a3#0", "proc:a3:shut", "a5#0", "u2#0", "proc:u2:shut"),
            shape(TurnFolds.fold(units, ahead, emptySet())),
        )
    }

    @Test
    fun `没有分段（还没问到 · 问不到）⇒ 照原样逐条画`() {
        assertEquals(units.map { it.key }, shape(TurnFolds.fold(units, emptyList(), emptySet())))
    }

    @Test
    fun `过程行两行：第一行 plain 那几截，第二行 now · need · fail 那几截`() {
        val parts =
            listOf(
                TurnPart("过程", Tone.PLAIN),
                TurnPart("工具 ×2", Tone.PLAIN),
                TurnPart("失败 ×1", Tone.FAIL),
                TurnPart("现在：Read a", Tone.NOW),
            )
        val (top, bottom) = TurnFolds.lines(seg("u1", null, emptyList(), parts))
        assertEquals(listOf("过程", "工具 ×2"), top.map { it.text })
        assertEquals(listOf("失败 ×1", "现在：Read a"), bottom.map { it.text })
    }
}
