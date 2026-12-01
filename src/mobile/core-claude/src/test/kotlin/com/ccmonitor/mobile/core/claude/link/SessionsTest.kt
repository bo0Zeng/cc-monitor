package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.Allow
import com.ccmonitor.mobile.core.wire.gen.ArriveCan
import com.ccmonitor.mobile.core.wire.gen.ArriveEnd
import com.ccmonitor.mobile.core.wire.gen.Held
import com.ccmonitor.mobile.core.wire.gen.Landed
import com.ccmonitor.mobile.core.wire.gen.LineRecord
import com.ccmonitor.mobile.core.wire.gen.SentAct
import com.ccmonitor.mobile.core.wire.gen.TailHow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import com.ccmonitor.mobile.core.wire.gen.HistoryTail as HistoryTailReply

/** 起会话 · 送字 · 读正文那几问：请求照协议的格，应答照金样解。 */
class SessionsTest {
    private val terminals = Fixtures.json("terminals.golden.json")
    private val reads = Fixtures.json("record-reads.golden.json")
    private val frames = Fixtures.text("session-stream.golden.jsonl").lines().mapNotNull(Json::obj)
    private val opened =
        mapOf(
            "landed" to "started",
            "session" to "proj-cc",
            "line" to "ccm -- --attach proj-cc",
            "sid" to null,
            "agent" to "claude",
            "cwd" to "/h/proj",
            "account" to null,
            "note" to null,
            "prompt" to null,
        )

    @Test
    fun `session-open 新起：起那一家，带票、第一句随起交；不带宿主 · 模型 · 权限 · 账号（跟随那台）`() {
        val args = SessionOpen.newIn(cwd = "~/proj", ticket = "t-1", agent = "codex", prompt = "你好")
        assertEquals(
            mapOf(
                "what" to mapOf("kind" to "new", "agent" to "codex", "cwd" to "~/proj", "prompt" to "你好"),
                "local" to false,
                "ticket" to "t-1",
                "client" to "mobile",
            ),
            args,
        )
    }

    @Test
    fun `session-open 另几形：恢复 · 接回 · 开 shell 都不带 run（放在哪由那台定）`() {
        assertEquals(
            mapOf("what" to mapOf("kind" to "resume", "sid" to "s1"), "local" to false, "client" to "mobile"),
            SessionOpen.resume("s1"),
        )
        assertEquals(mapOf("what" to mapOf("kind" to "look", "session" to "demo"), "local" to false, "client" to "mobile"), SessionOpen.look("demo"))
        assertEquals(mapOf("what" to mapOf("kind" to "shell", "session" to "main", "cwd" to "~/w"), "local" to false, "client" to "mobile"), SessionOpen.shell("main", "~/w"))
        assertEquals(mapOf("what" to mapOf("kind" to "shell", "cwd" to "/srv"), "local" to false, "client" to "mobile"), SessionOpen.shell(null, "/srv"))
    }

    @Test
    fun `session-open：第一句的结局照 terminal-input 那一形解；没交 ⇒ null，形不对 ⇒ 整份解不出`() {
        val base = opened + ("sid" to "s1")
        assertEquals(TerminalInput.Result.Delivered, SessionOpen.of(base + ("prompt" to mapOf("result" to "delivered", "why" to null, "said" to null, "note" to "N-ok")))?.prompt)
        val refused = mapOf("result" to "refused", "why" to "not_known", "said" to "终端已不在", "note" to "N-未送：终端已不在", "acts" to listOf("retry", "relist"))
        assertEquals(
            TerminalInput.Result.Refused(note = "N-未送：终端已不在", said = "终端已不在", acts = listOf(SentAct.RETRY, SentAct.RELIST)),
            SessionOpen.of(base + ("prompt" to refused))?.prompt,
        )
        assertNull(
            "结局那一句（note）缺 ⇒ 整份解不出",
            SessionOpen.of(base + ("prompt" to mapOf("result" to "delivered", "why" to null, "said" to null))),
        )
        assertNull(SessionOpen.of(base)?.prompt)
        assertNull("prompt 那一格认不出 ⇒ 解不出", SessionOpen.of(base + ("prompt" to mapOf("result" to "maybe"))))
    }

    @Test
    fun `session-open：应答解出落在哪 · tmux 名 · 那一行 · 展开后的目录；新起的 sid 可为空`() {
        val a = SessionOpen.of(opened)
        assertEquals(SessionOpen.Answer(Landed.STARTED, "proj-cc", "ccm -- --attach proj-cc", null, "/h/proj", null, null, null), a)
        assertEquals(Landed.IDLE, SessionOpen.of(opened + ("landed" to "idle") + ("cwd" to null))?.landed)
        assertNull("落在哪认不出 ⇒ 解不出", SessionOpen.of(opened + ("landed" to "maybe")))
    }

    @Test
    fun `session-arrive：回包里那一问原样交回（可空那一格照交 null）；回话解出报到的 sid · 没见到那一句`() {
        val ask = SessionOpen.of(opened + ("arrival" to mapOf("by" to mapOf("kind" to "cwd", "cwd" to "/h/proj"), "since" to 3, "session" to "proj-cc")))!!.arrival!!
        assertEquals(mapOf("by" to mapOf("kind" to "cwd", "cwd" to "/h/proj"), "since" to 3L, "session" to "proj-cc"), SessionArrive.args(ask))
        val bySid = SessionOpen.of(opened + ("arrival" to mapOf("by" to mapOf("kind" to "sid", "sid" to "s1"), "since" to 0, "session" to null)))!!.arrival!!
        assertEquals(mapOf("by" to mapOf("kind" to "sid", "sid" to "s1"), "since" to 0L, "session" to null), SessionArrive.args(bySid))
        assertEquals(ArriveEnd.Arrived("s9"), SessionArrive.of(mapOf("kind" to "arrived", "sid" to "s9")))
        val missedRaw =
            mapOf(
                "kind" to "missed",
                "title" to "未报到",
                "said" to "已等 4s",
                "words" to "末几行",
                "terminal" to null,
                "can" to mapOf("attach" to mapOf("can" to "no", "why" to "已等 4s")),
            )
        val missed = SessionArrive.of(missedRaw)
        assertEquals(Triple("未报到", "已等 4s", "末几行"), (missed as ArriveEnd.Missed).let { Triple(it.title, it.said, it.words) })
        assertEquals("能做什么照那台给的", ArriveCan(Allow.No("已等 4s")), missed.can)
        assertNull("没带 can ⇒ 解不出", SessionArrive.of(missedRaw - "can"))
    }

    @Test
    fun `terminal-input：金样三种回话都解得出，拒的那句照抄`() {
        val raw = terminals.obj("terminal-input")!!.objs("replies")!!
        val note = raw.map { it.str("note") }
        val replies = raw.map(TerminalInput::of)
        assertEquals(TerminalInput.Result.Delivered, replies[0])
        assertEquals(TerminalInput.Result.Refused(note = note[1]!!, said = "画面已变", acts = listOf(SentAct.RETRY, SentAct.RECAPTURE)), replies[1])
        assertEquals(TerminalInput.Result.Unsure(note = note[2]!!), replies[2])
        assertNull(TerminalInput.of(mapOf("result" to "refused")))
        assertNull(TerminalInput.of(mapOf("result" to "maybe")))
    }

    @Test
    fun `history-tail · history-read：尾段起点与每行的记录照抄；不进界面的行不出`() {
        assertEquals(mapOf("path" to "/p/a.jsonl", "n" to 50L), HistoryTail.args("/p/a.jsonl", 50))
        val held = Held("/p/a.jsonl", 9, 900, "m")
        assertEquals(
            mapOf("path" to "/p/a.jsonl", "n" to 50L, "held" to mapOf("path" to "/p/a.jsonl", "next" to 9L, "next_byte" to 900L, "mark" to "m")),
            HistoryTail.args("/p/a.jsonl", 50, held),
        )
        assertEquals(
            HistoryTailReply(how = TailHow.RESUME, from = 7, rows = emptyList(), next = 900, eof = true, held = held, total = 9, tailFrom = 7, splitAt = 300, end = 900),
            HistoryTail.of(
                mapOf(
                    "end" to 900,
                    "split_at" to 300,
                    "tail_from" to 7,
                    "total" to 9,
                    "how" to "resume",
                    "from" to 7,
                    "rows" to emptyList<Any>(),
                    "next" to 900,
                    "eof" to true,
                    "held" to mapOf("path" to "/p/a.jsonl", "next" to 9, "next_byte" to 900, "mark" to "m"),
                ),
            ),
        )
        assertEquals(mapOf("path" to "/p/a.jsonl", "offset" to 3L, "until" to 9L), HistoryRead.args("/p/a.jsonl", 3, 9))
        val page = HistoryRead.of(reads["history-read"])!!
        assertEquals(273L, page.next)
        assertTrue(page.eof)
        assertEquals(listOf("r-1", "r-2"), page.records.map { it.id })
        assertEquals(listOf(152L, 273L), page.ends)
    }

    @Test
    fun `line 帧：带记录的解出 sid · 偏移 · 记录；不带记录的照占号（记录为空）`() {
        val (full, least) = frames.filter { it.str("kind") == "line" }
        val a = RecordLine.of(full)!!
        assertEquals("s1", a.sid)
        assertEquals(120L, a.byteOffset)
        assertEquals("行号与 history-lines · stream-watch 的 from 同一个空间", 3L, a.seq)
        assertEquals("u1", a.record?.id)
        assertNull(RecordLine.of(least)!!.record)
        assertNull(RecordLine.of(mapOf("kind" to "session_added", "sid" to "s1")))
    }

    @Test
    fun `line 帧：插件附的格（cells）照读记录那一形收下，原样随行进缓存那一格；没带 ⇒ 空`() {
        val cells = listOf(mapOf("plugin" to "translate", "cells" to listOf(mapOf("id" to "a1", "at" to mapOf("t" to "prose", "b" to 0, "s" to 0), "state" to mapOf("t" to "same")))))
        val card = mapOf("agent" to "", "id" to "unread:00ab", "t" to "unread", "why" to "unknownType", "type" to null, "text" to "无法识别的记录 · 无类型", "tone" to "warn", "excerpt" to "{}", "count" to 1, "draw" to "card", "human" to false)
        val frame = mapOf("kind" to "line", "session_id" to "s", "path" to "/p", "seq" to 3L, "byte_offset" to 30L, "record" to card, "cells" to cells)
        val line = RecordLine.of(frame)!!
        val got = line.cells.single()
        assertEquals("translate", got.plugin.wire)
        assertEquals(listOf("a1"), got.cells.map { it.id })
        val row = HistoryRead.row(line.byteOffset, line.raw, line.rawCells)
        assertEquals("进缓存那一格读回来格还在（同读页那一形）", mapOf("unread:00ab" to line.cells), HistoryRead.cellsOf(listOf(row)))
        val bare = RecordLine.of(frame - "cells")!!
        assertTrue(bare.cells.isEmpty())
        assertEquals("没带格 ⇒ 缓存那一格不写 cells", setOf("end", "record"), HistoryRead.row(bare.byteOffset, bare.raw, bare.rawCells).keys)
    }

    @Test
    fun `line 帧：核心把解不开的那条换成的认不出那一条照常装进来（类名可空 · 没有时刻）`() {
        val card = mapOf("agent" to "", "id" to "unread:00ab", "t" to "unread", "why" to "unknownType", "type" to null, "text" to "无法识别的记录 · 无类型", "tone" to "warn", "excerpt" to "{}", "count" to 1, "draw" to "card", "human" to false)
        val line = RecordLine.of(mapOf("kind" to "line", "session_id" to "s", "path" to "/p", "seq" to 3L, "byte_offset" to 30L, "record" to card))!!
        val unread = line.record as LineRecord.Unread
        assertEquals("无法识别的记录 · 无类型", unread.text)
        assertEquals("{}", unread.excerpt)
    }

    @Test
    fun `history-lines：按行号取一段，每条记录带它的行号；next 是下一段的起点`() {
        assertEquals(mapOf("path" to "/p/a.jsonl", "from" to 4L, "until" to 9L), HistoryLines.args("/p/a.jsonl", 4, 9))
        val page = HistoryLines.of(reads["history-lines"])!!
        assertTrue(page.eof)
        assertEquals(listOf("r-1", "r-2"), page.records.map { it.id })
        assertEquals(listOf(1L, 2L), page.seqs)
        assertEquals(3L, page.next)
        assertNull(HistoryLines.of(mapOf("lines" to emptyList<Any>())))
    }
}
