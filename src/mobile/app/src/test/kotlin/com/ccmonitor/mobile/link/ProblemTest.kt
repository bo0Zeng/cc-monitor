package com.ccmonitor.mobile.link

import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.copy.copyText
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 响应无法解析：同一个 BUILD_ID 下对端就是 cc-monitor 后端，只是这一回的内容对不上 ⇒ 说「内容无法解析」那一族，
 * 不说「远程返回的不是 cc-monitor 后端」；复制详情带上命令名与原文。
 */
class ProblemTest {
    @Test
    fun `响应缺字段：读取该机器后端回复失败 · 内容无法解析；详情带命令名与原文`() {
        val p = Reply.Unreadable("""{"kind":"reply","ok":true}""").problem("box", "history-list", OFF)!!
        assertEquals(copyText("peerVersion.said.unreadable", "machine" to "box"), p.text)
        assertTrue(p.detail, p.detail.contains("history-list"))
        assertTrue(p.detail, p.detail.contains(""""ok":true"""))
    }

    @Test
    fun `断着：照链上交的离线那一句原样摆`() {
        assertEquals(OFF, Reply.LinkDown.problem("box", "history-list", OFF)!!.text)
    }

    @Test
    fun `期限到 · 撤了：核心写好的那一句与详情原样，手机不另取字`() {
        assertEquals(Problem("t-said", "t-detail", unsure = true), Reply.TimedOut("t-said", "t-detail").problem("box", "history-list", OFF))
        assertEquals(Problem("c-said", "c-detail", unsure = true), Reply.Cancelled("c-said", "c-detail").problem("box", "history-list", OFF))
    }

    @Test
    fun `写出去之后断了：核心那一句与详情原样、算不知道，不说成离线`() {
        assertEquals(Problem("u-said", "u-detail", unsure = true), Reply.Unsure("u-said", "u-detail").problem("box", "history-list", OFF))
    }

    @Test
    fun `没发出（断着）不算不知道`() {
        assertFalse(Reply.LinkDown.problem("box", "history-list", OFF)!!.unsure)
        assertFalse(Reply.LinkDown.unsure)
        assertTrue(Reply.Unsure("u", "").unsure)
    }

    @Test
    fun `成品无法解析（有响应、形状不对）与响应缺字段同一个说法`() {
        val p = unreadableReply("box", "session-open", "{outcome=started}")
        assertEquals(copyText("peerVersion.said.unreadable", "machine" to "box"), p.text)
        assertTrue(p.detail, p.detail.contains("session-open"))
    }

    private companion object {
        /** 链上交的离线那一句（结构夹具）。 */
        const val OFF = "夹具·box 离线那一句"
    }
}
