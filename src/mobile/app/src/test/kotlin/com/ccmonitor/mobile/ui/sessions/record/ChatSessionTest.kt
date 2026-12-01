package com.ccmonitor.mobile.ui.sessions.record

import com.ccmonitor.mobile.cache.Anchor
import com.ccmonitor.mobile.cache.CachedRecords
import com.ccmonitor.mobile.cache.ChatCache
import com.ccmonitor.mobile.cache.RawPage
import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.HistoryRead
import com.ccmonitor.mobile.core.claude.link.RecordLine
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.claude.model.RecordUnits
import com.ccmonitor.mobile.core.claude.model.RenderUnit
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.Wire
import com.ccmonitor.mobile.core.wire.gen.Allow
import com.ccmonitor.mobile.core.wire.gen.ArriveCan
import com.ccmonitor.mobile.core.wire.gen.ArriveEnd
import com.ccmonitor.mobile.core.wire.gen.LineRecord
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.testing.KotlinSourceScanner
import com.ccmonitor.mobile.ui.Faces
import com.ccmonitor.mobile.ui.Wires
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink.Companion.failed
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink.Companion.human
import com.ccmonitor.mobile.ui.sessions.record.FakeCoreLink.Companion.reply
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 聊天屏的会话：起会话 · 送字 · 正文全走那台核心。
 * 判据：手机起会话不带宿主（`session-open` 不交 `run`，放在哪由那台定）；手机打的字投进那条会话的输入队（`session-queue-put`）。
 */
@OptIn(ExperimentalCoroutinesApi::class)
class ChatSessionTest {
    private fun TestScope.draft(link: FakeCoreLink) = ChatSession(link, link, ChatTarget.Draft(ticket = "t-1", cwd = "~/proj"), "box", backgroundScope)

    private fun TestScope.existing(link: FakeCoreLink) = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope).also { it.open() }

    private fun ok(data: Any?) = Reply.Ok(data)

    private val arrival = mapOf("by" to mapOf("kind" to "cwd", "cwd" to "/h/proj"), "since" to 2, "session" to "proj-cc")
    private val started =
        mapOf("landed" to "started", "session" to "proj-cc", "line" to "ccm -- --attach proj-cc", "sid" to null, "agent" to "claude", "cwd" to "/h/proj", "arrival" to arrival)

    /** 新起那一问里 `what` 那一格。 */
    private fun Map<String, Any?>?.what(): Map<*, *>? = this?.get("what") as? Map<*, *>

    private fun ChatSession.local() =
        state.value.units
            .filterIsInstance<RenderUnit.UserText>()
            .filter { it.sourceUuid == null }

    /** 待发里（会话那台还没回执）的那几句。 */
    private fun ChatSession.box() = state.value.outbox

    private fun ChatSession.keys() = state.value.units.map { it.key }

    /** 投进队的那几句：会话 · 那一句。 */
    private fun FakeCoreLink.puts() = calls("session-queue-put").map { it!!["sid"] to it["text"] }

    /** 会话那台的回执：排进去了、排第一。 */
    private val queued = Reply.Ok(mapOf("outcome" to "queued", "seq" to 1L, "said" to "q-1"))

    @Test
    fun `新建会话：第一句 ⇒ 请那台起（带票）⇒ 回包那一问原样交那台等报到 ⇒ 字投进那条会话的输入队`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { cmd, _ ->
                when (cmd) {
                    "session-open" -> ok(started)
                    "session-queue-put" -> queued
                    "history-tail" -> ok(FakeCoreLink.tail(0, 0, 0))
                    else -> ok(mapOf("rows" to emptyList<Any>(), "next" to 0, "eof" to true))
                }
            }
            val s = draft(link).also { it.picker!!.pickAgent("claude") } // 那台没答 facts：点了哪一家就起哪一家
            s.send("你好")
            runCurrent()
            assertEquals(
                listOf(
                    mapOf(
                        "what" to mapOf("kind" to "new", "agent" to "claude", "cwd" to "~/proj", "prompt" to "你好"),
                        "local" to false,
                        "ticket" to "t-1",
                        "client" to "mobile",
                    ),
                ),
                link.calls("session-open"),
            )
            assertEquals(listOf(mapOf("by" to mapOf("kind" to "cwd", "cwd" to "/h/proj"), "since" to 2L, "session" to "proj-cc")), link.calls("session-arrive"))
            assertTrue("报到之前不送字", link.puts().isEmpty())
            assertEquals("回执到之前在待发里、不进流", listOf("你好"), s.box().map { it.text })
            assertTrue(s.local().isEmpty())

            link.report("new", "/h/proj")
            link.arrive("new")
            runCurrent()
            assertEquals("new", s.state.value.sid)
            assertEquals(listOf("new" to "你好"), link.puts())
            assertTrue("★ 回执到了 ⇒ 离开待发、流里不另画本地那一行（同桌面：之后照名单与记录）", s.local().isEmpty() && s.box().isEmpty())
            assertEquals("回执那一下重问一次名单", 1, link.calls("session-queue-read").count { it!!["sid"] == "new" })

            link.line("new", 0, human("u1", "你好"))
            runCurrent()
            assertEquals(
                listOf("u1"),
                s.state.value.units
                    .map { it.key },
            )
        }

    /** 那台先定好 sid、第一句随起交进去了（`session-open` 的 `prompt`）。 */
    private fun said(prompt: Map<String, Any?>) =
        started + mapOf("sid" to "pre", "prompt" to prompt, "arrival" to arrival + ("by" to mapOf("kind" to "sid", "sid" to "pre")))

    @Test
    fun `新建会话：第一句随 session-open 交（那台作为启动参数交），送没送到照回包里的 prompt；不另投进队`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { cmd, _ ->
                when (cmd) {
                    "session-open" -> ok(said(mapOf("result" to "delivered", "why" to null, "said" to null, "note" to "N-ok")))
                    else -> Reply.LinkDown
                }
            }
            val s = draft(link)
            s.send("你好")
            link.arrive("pre")
            runCurrent()
            val opened = link.calls("session-open").single().what()
            assertEquals("你好", opened?.get("prompt"))
            assertEquals("pre", s.state.value.sid)
            assertTrue("第一句已随起交了，不再送一遍", link.puts().isEmpty())
            assertTrue("送到了 ⇒ 离开待发、流里不另画", s.local().isEmpty() && s.box().isEmpty())
        }

    @Test
    fun `新建会话（兜底）：那台说第一句没交到（refused，能改的）⇒ 那句留在待发、字照那台写的；再发一次投进队`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { cmd, _ ->
                when (cmd) {
                    "session-open" -> ok(said(mapOf("result" to "refused", "why" to "not_known", "said" to "终端已不在", "note" to "N-未送：终端已不在", "acts" to listOf("retry", "relist"))))
                    "session-queue-put" -> queued
                    else -> Reply.LinkDown
                }
            }
            val s = draft(link)
            s.send("你好")
            link.arrive("pre")
            runCurrent()
            val o = s.box().single()
            assertTrue(o.failed)
            assertEquals("那一句照那台回包里的 note 原样摆", "N-未送：终端已不在", o.said)
            s.withdraw(o.id)
            val back = s.state.value.recall
            assertEquals("★［撤回］⇒ 字回到输入框（没有［重试］）", "你好", back?.text)
            s.send("你好")
            runCurrent()
            assertEquals(listOf("pre" to "你好"), link.puts())
            assertEquals(1, link.calls("session-open").size)
        }

    @Test
    fun `新起的会话记录还没落盘：不报找不到，等那台推来这条会话的记录路径再读；不按点重问`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File()
            link.answer = { cmd, args ->
                when (cmd) {
                    "session-open" -> ok(said(mapOf("result" to "delivered", "why" to null, "said" to null, "note" to "N-ok")))
                    else -> file.answer(cmd, args) ?: Reply.LinkDown
                }
            }
            val s = draft(link)
            s.visible(true)
            s.send("你好")
            link.report("pre", "/h/proj", path = null) // 那台宣告这条会话时记录还没有
            link.arrive("pre")
            advanceTimeBy(ChatSession.ARRIVAL_MS * 3)
            runCurrent()
            assertNull("记录还没有不是「找不到」", s.state.value.failure)
            assertTrue("不去清单里按点找", link.calls("history-list").isEmpty())
            assertEquals(setOf("pre"), link.watching())
            file.records += human("u1", "你好")
            link.report("pre", "/h/proj") // 记录出现：那台推来带路径的状态帧（在那一行的 line 帧之前）
            runCurrent()
            link.line("pre", 0, human("u1", "你好"))
            runCurrent()
            file.records += reply("a1", "替身收到")
            link.line("pre", 1, reply("a1", "替身收到"))
            runCurrent()
            assertNull(s.state.value.failure)
            assertEquals(
                listOf("u1", "a1#0"),
                s.state.value.units
                    .map { it.key },
            )
        }

    @Test
    fun `Codex 那台也落聊天屏：新建会话起的是 Codex，字同样投进那条会话的输入队`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { cmd, _ ->
                when (cmd) {
                    "session-open" -> ok(started + ("agent" to "codex"))
                    "session-queue-put" -> queued
                    "history-tail" -> ok(FakeCoreLink.tail(0, 0, 0))
                    else -> ok(mapOf("rows" to emptyList<Any>(), "next" to 0, "eof" to true))
                }
            }
            val s = draft(link).also { it.picker!!.pickAgent("codex") }
            s.send("看一下")
            runCurrent()
            val opened = link.calls("session-open").single().what()
            assertEquals("codex", opened?.get("agent"))
            link.report("cx", "/h/proj")
            link.arrive("cx")
            runCurrent()
            assertEquals(listOf("cx" to "看一下"), link.puts())
            assertTrue(s.local().isEmpty() && s.box().isEmpty())
        }

    @Test
    fun `新建会话：第二句等同一次起，不起第二个`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { cmd, _ -> if (cmd == "session-open") ok(started) else queued }
            val s = draft(link)
            s.send("一")
            s.send("二")
            runCurrent()
            link.report("new", "/h/proj")
            link.arrive("new")
            runCurrent()
            assertEquals(1, link.calls("session-open").size)
            assertEquals(listOf("一", "二"), link.puts().map { it.second })
        }

    @Test
    fun `起不来：会话那一层写核心那一句；那句话留着、可再发一次`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { _, _ -> failed("目录不在") }
            val s = draft(link)
            s.send("你好")
            runCurrent()
            assertEquals(SessionFailure(null, "目录不在", "detail"), s.state.value.failure)
            assertTrue("那句话留在待发、错误色（［撤回］把字放回输入框再发）", s.box().single().failed)
        }

    @Test
    fun `报到等不到：照那台分好的标题 · 那一句上屏，不送字`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { _, _ -> ok(started) }
            val s = draft(link)
            s.send("你好")
            runCurrent()
            link.miss("已等 43s 未报到")
            runCurrent()
            assertEquals(SessionFailure("命令已发出 · 会话未报到", "已等 43s 未报到", ""), s.state.value.failure)
            assertTrue(link.puts().isEmpty())
        }

    @Test
    fun `报到等不到、那台读到了画面末几行：上屏标题 · 那一句，末几行是那一格的详情`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { _, _ -> ok(started) }
            val s = draft(link)
            s.send("你好")
            runCurrent()
            link.miss("已等 43s 未报到", "\$ claude\n  ╭──")
            runCurrent()
            val f = s.state.value.failure!!
            assertEquals("命令已发出 · 会话未报到\n已等 43s 未报到", failedLines(f))
            assertEquals("\$ claude\n  ╭──", f.detail)
        }

    /** ［复制详情］画不画由共用件判（[com.ccmonitor.mobile.ui.common.copyDetailBody]，CopyDetailBodyTest 钉）：FailedLine 只交上屏那几行与详情，自己不判。 */
    @Test
    fun `会话那一层失败：FailedLine 只把上屏那几行与详情交给［复制详情］`() {
        // app 没引 Robolectric、画不出 composable：读源码钉 FailedLine 交的那两样。
        val screen =
            File("src/main/kotlin/com/ccmonitor/mobile/ui/sessions/record/ChatScreen.kt").takeIf { it.isFile }
                ?: File("app/src/main/kotlin/com/ccmonitor/mobile/ui/sessions/record/ChatScreen.kt")
        val code = KotlinSourceScanner.codeOnlyKeepingLiterals(screen.readText())
        val at = code.indexOf("fun FailedLine(")
        assertTrue("前提：ChatScreen 里得找到 FailedLine", at >= 0)
        val body = code.substring(at, code.indexOf("\n}", at))
        assertTrue("FailedLine 上屏与交出去的是同一份 failedLines(f)：$body", "val lines = failedLines(f)" in body && "ErrorLine(lines)" in body)
        assertTrue("FailedLine 交那几行与 f.detail：$body", "CopyDetailButton(lines, f.detail)" in body)
        assertTrue("ChatScreen 不另判详情空不空", "Blank" !in code)
    }

    /** 桌面那张卡同一份：标题 · 那一句上屏（各一行，不拆不拼别的），画面末几行进［复制详情］；没有末几行 ⇒ 详情空、不出那颗。 */
    @Test
    fun `报到等不到的三格：标题 · 那一句上屏，末几行进复制详情`() {
        val f = ArriveEnd.Missed("命令已发出 · 会话未报到", "已等 43s 未报到", "\$ claude\n  ╭──", "w-cc", ArriveCan(Allow.Yes)).failure()
        assertEquals(SessionFailure("命令已发出 · 会话未报到", "已等 43s 未报到", "\$ claude\n  ╭──"), f)
        assertEquals("命令已发出 · 会话未报到\n已等 43s 未报到", failedLines(f))
        assertEquals("", ArriveEnd.Missed("标题", "那一句", null, null, ArriveCan(Allow.No("那一句"))).failure().detail)
        assertEquals("没分标题 ⇒ 只那一句", "目录不在", failedLines(SessionFailure(null, "目录不在", "")))
    }

    @Test
    fun `已有的那条：读最后一屏，再跟流上这条的新行；读到之前的旧行不重一份`() =
        runTest {
            val link = FakeCoreLink()
            link.report("s1", "/w", Faces.of("live-working-plain"))
            link.answer = { cmd, args ->
                when (cmd) {
                    "history-tail" -> {
                        assertEquals(mapOf("path" to "/p/s1.jsonl", "n" to 60L), args)
                        ok(FakeCoreLink.tail(200, 100, 2, listOf(mapOf("end" to 150, "hash" to 0, "record" to human("u1", "问")), mapOf("end" to 200, "hash" to 0, "record" to reply("a1", "答")))))
                    }
                    else -> Reply.LinkDown
                }
            }
            val s = existing(link)
            runCurrent()
            assertEquals("冷读一条会话只问一趟（第一页随 history-tail 来）", 1, link.calls("history-tail").size)
            assertTrue(link.calls("history-read").isEmpty())
            assertEquals(
                listOf("u1", "a1#0"),
                s.state.value.units
                    .map { it.key },
            )
            assertTrue("会话帧语气 now ⇒ 在跑", s.state.value.running)
            assertTrue("还有更早的", s.state.value.canLoadOlder)
            link.line("s1", 1, reply("a1", "答")) // 读到的那一行，流上又报一次
            link.line("other", 2, reply("x", "别的会话"))
            link.line("s1", 2, reply("a2", "又一句"))
            runCurrent()
            assertEquals(
                listOf("u1", "a1#0", "a2#0"),
                s.state.value.units
                    .map { it.key },
            )
        }

    /** 读页的每一行带着插件附的格（`cells`）：照记录 id 并进会话那一格，卡上的格口照它摆；没带格的行不出。 */
    @Test
    fun `读页行上的格照记录 id 落进会话，没带格的行不出`() =
        runTest {
            val link = FakeCoreLink()
            link.report("s1", "/w", Faces.of("live-working-plain"))
            val cell = mapOf("plugin" to "translate", "cells" to listOf(mapOf("id" to "a1", "at" to mapOf("t" to "prose", "b" to 0, "s" to 0), "state" to mapOf("t" to "same"))))
            link.answer = { cmd, _ ->
                when (cmd) {
                    "history-tail" ->
                        ok(
                            FakeCoreLink.tail(
                                200,
                                100,
                                2,
                                listOf(mapOf("end" to 150, "hash" to 0, "record" to human("u1", "问")), mapOf("end" to 200, "hash" to 0, "record" to reply("a1", "答"), "cells" to listOf(cell))),
                            ),
                        )
                    else -> Reply.LinkDown
                }
            }
            val s = existing(link)
            runCurrent()
            val got = s.state.value.cells
            assertEquals(setOf("a1"), got.keys)
            assertEquals(
                "translate",
                got
                    .getValue("a1")
                    .single()
                    .plugin.wire,
            )
            assertEquals(
                "a1",
                got
                    .getValue("a1")
                    .single()
                    .cells
                    .single()
                    .id,
            )
        }

    /** 那一行上 translate 附的一格（[id] 是那条记录）。 */
    private fun translated(id: String) = listOf(mapOf("plugin" to "translate", "cells" to listOf(mapOf("id" to id, "at" to mapOf("t" to "prose", "b" to 0, "s" to 0), "state" to mapOf("t" to "same")))))

    @Test
    fun `上缓存：缓存里那几页行上的格照记录 id 落进会话`() =
        runTest {
            val link = FakeCoreLink() // 什么都答 LinkDown：屏上只有缓存那一份
            val rows = listOf(mapOf("end" to 10L, "hash" to 0L, "record" to human("u1", "问")), mapOf("end" to 20L, "hash" to 1L, "record" to reply("a1", "答"), "cells" to translated("a1")))
            val cache =
                object : ChatCache by ChatCache.None {
                    override suspend fun load(sid: String) = CachedRecords(listOf(RawPage(0, 20, rows)), Anchor("/p/s1.jsonl", 20, 2, "f1"))
                }
            val s = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope, cache = cache).also { it.open() }
            runCurrent()
            assertEquals(listOf("u1", "a1#0"), s.keys())
            assertEquals(setOf("a1"), s.state.value.cells.keys)
        }

    @Test
    fun `补缺：history-lines 补回的行带的格照记录 id 并进会话，已有的格留着`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), reply("a1", "答")))
            file.cells["a1"] = translated("a1")
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()
            file.records += human("u2", "再问")
            file.records += reply("a3", "再答")
            file.cells["a3"] = translated("a3")
            link.from("s1", 4)
            runCurrent()
            assertEquals("缺两行 ⇒ 按行号补", 1, link.calls("history-lines").size)
            assertEquals(setOf("a1", "a3"), s.state.value.cells.keys)
        }

    @Test
    fun `补缺：history-lines 补回的行进缓存那一格带着格，上缓存读得回`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), reply("a1", "答")))
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val appended = mutableListOf<Any?>()
            val cache =
                object : ChatCache by ChatCache.None {
                    override suspend fun append(
                        sid: String,
                        rows: List<Any?>,
                        anchor: Anchor?,
                    ) {
                        appended.addAll(rows)
                    }
                }
            ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope, cache = cache).also { it.open() }
            runCurrent()
            file.records += human("u2", "再问")
            file.records += reply("a3", "再答")
            file.cells["a3"] = translated("a3")
            link.from("s1", 4)
            runCurrent()
            assertEquals("缺两行 ⇒ 按行号补", 1, link.calls("history-lines").size)
            assertEquals(setOf("a3"), HistoryRead.cellsOf(appended).keys)
        }

    @Test
    fun `实时来的一行带了格 ⇒ 照记录 id 并进会话，已有的格留着；进缓存那一格带着格`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), reply("a1", "答")))
            file.cells["a1"] = translated("a1")
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val live = MutableSharedFlow<RecordLine>(extraBufferCapacity = 8)
            val feed =
                object : CoreLink by link {
                    override val lines: SharedFlow<RecordLine> = live
                }
            val appended = mutableListOf<Any?>()
            val cache =
                object : ChatCache by ChatCache.None {
                    override suspend fun append(
                        sid: String,
                        rows: List<Any?>,
                        anchor: Anchor?,
                    ) {
                        appended.addAll(rows)
                    }
                }
            val s = ChatSession(feed, link, ChatTarget.Existing("s1"), "box", backgroundScope, cache = cache).also { it.open() }
            runCurrent()
            assertEquals(setOf("a1"), s.state.value.cells.keys)
            val frame =
                mapOf("kind" to "line", "session_id" to "s1", "path" to "/p/s1.jsonl", "seq" to 2L, "byte_offset" to 30L, "record" to reply("a2", "又答"), "cells" to translated("a2"))
            live.emit(requireNotNull(RecordLine.of(frame)))
            runCurrent()
            assertEquals(listOf("u0", "a1#0", "a2#0"), s.keys())
            assertEquals("实时行的格并进，读页来的那一格留着", setOf("a1", "a2"), s.state.value.cells.keys)
            val got = s.state.value.cells
            val live2 = got.getValue("a2")
            assertEquals(listOf(listOf("a2")), live2.map { c -> c.cells.map { it.id } })
            assertEquals("进缓存那一格读回来格还在", setOf("a2"), HistoryRead.cellsOf(appended).keys)
        }

    @Test
    fun `整份换记录（从头重读 · 读最后一屏）⇒ 格也整份换，上一份记录的格不留`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), reply("a1", "答")))
            file.cells["a1"] = translated("a1")
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()
            assertEquals(setOf("a1"), s.state.value.cells.keys)
            file.records.clear()
            file.records += listOf(human("n0", "新问"), reply("n1", "新答"))
            file.cells.clear()
            file.cells["n1"] = translated("n1")
            link.table.value = link.table.value.copy(rereads = mapOf("s1" to 1L))
            runCurrent()
            assertEquals(listOf("n0", "n1#0"), s.keys())
            assertEquals(setOf("n1"), s.state.value.cells.keys)
        }

    @Test
    fun `整份换记录（从命中读起）⇒ 格只留命中那一段的`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), reply("a1", "答"), human("u2", "再问"), reply("a3", "再答")))
            file.cells["a1"] = translated("a1")
            file.cells["a3"] = translated("a3")
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()
            assertEquals(setOf("a1", "a3"), s.state.value.cells.keys)
            s.jump(20, null)
            runCurrent()
            assertEquals(listOf("u2", "a3#0"), s.keys())
            assertEquals(setOf("a3"), s.state.value.cells.keys)
        }

    @Test
    fun `进出会话 · 断线重接以后，看到的行和全看时逐条一样；在屏上才进 stream-watch 名单`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File()

            fun add(n: Int) = (file.records.size until file.records.size + n).forEach { i -> file.records += if (i % 2 == 0) human("u$i", "问$i") else reply("a$i", "答$i") }

            suspend fun write(n: Int) = repeat(n) { add(1).also { link.line("s1", file.records.lastIndex.toLong(), file.records.last()) } }

            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            add(5)
            val s = existing(link)
            s.visible(true)
            runCurrent()
            assertEquals("在屏上 ⇒ 进名单", setOf("s1"), link.watching())
            write(1)
            runCurrent()

            s.visible(false) // 退出会话：名单里没它，它的行不上流
            runCurrent()
            assertEquals(emptySet<String>(), link.watching())
            add(2)

            s.visible(true) // 再进：from 说从第 7 行起上流，[6, 7) 按行号补
            runCurrent()
            link.from("s1", 7)
            write(1)
            runCurrent()
            link.line("s1", 4, file.records[4]) // 重叠处按行号去重
            runCurrent()

            add(2) // 断开那一段的两行没收到
            link.epoch.value += 1 // 换了一条流
            runCurrent()
            add(1) // 接上以后先来的一行比已有的新、中间缺着
            link.line("s1", file.records.lastIndex.toLong(), file.records.last())
            runCurrent()
            assertEquals(RecordUnits.of(file.records.mapNotNull { Wire.bind<LineRecord>(it) }), s.state.value.units)
            assertTrue("补段走的是按行号取", link.calls("history-lines").isNotEmpty())
            assertNull(s.state.value.failure)
        }

    @Test
    fun `来一行只排那一行：已有的单元原样留着，工具结果到了只换它配上的那一张调用卡`() =
        runTest {
            val call = mapOf("agent" to "claude", "id" to "a1", "t" to "reply", "autoReply" to false, "draw" to "card", "human" to false, "blocks" to listOf(FakeCoreLink.prose("看看"), mapOf("type" to "tool_use", "id" to "c1", "name" to "Read", "input" to emptyMap<String, Any>())))
            val result = mapOf("agent" to "claude", "id" to "u2", "t" to "said", "draw" to "steps", "human" to false, "who" to mapOf("speaker" to mapOf("kind" to "toolResult"), "text" to ""), "blocks" to listOf(mapOf("type" to "tool_result", "for" to "c1", "content" to listOf(mapOf("type" to "text", "text" to "ok", "bytes" to 2L)), "isError" to false, "bytes" to 2L, "sizeText" to "2 B")))
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), call))
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()

            fun fresh(
                before: List<RenderUnit>,
                after: List<RenderUnit>,
            ) = after.filter { u -> before.none { it === u } }.map { it.key }

            var before = s.state.value.units
            file.records += result
            link.line("s1", 2, result)
            runCurrent()
            assertEquals("结果配上的那一张换掉，别的不重排", listOf("a1#1"), fresh(before, s.state.value.units))
            assertEquals(false, (s.state.value.units[2] as RenderUnit.ToolCall).pending)

            before = s.state.value.units
            file.records += human("u3", "再问")
            link.line("s1", 3, file.records.last())
            runCurrent()
            assertEquals(listOf("u3"), fresh(before, s.state.value.units))
            assertEquals(RecordUnits.of(file.records.mapNotNull { Wire.bind<LineRecord>(it) }), s.state.value.units)
        }

    @Test
    fun `★ 同一句连发两回、记录里只来了第一句 ⇒ 第二句照那台名单还排着；这一端不按字面配对、不另留一行`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问")))
            val ids = mutableListOf<String>()
            // 那台的名单：第一句已送进，第二句还排着。
            val listed = { mapOf("items" to ids.drop(1).map { mapOf("seq" to 2, "id" to it, "end" to "mobile", "text" to "继续", "state" to "queued", "said" to "第 1") }, "sent" to ids.take(1)) }
            link.answer = { cmd, args ->
                when (cmd) {
                    "session-queue-put" -> queued.also { ids += args!!["id"] as String }
                    "session-queue-read" -> Reply.Ok(listed())
                    else -> file.answer(cmd, args) ?: Reply.LinkDown
                }
            }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()
            s.send("继续")
            s.send("继续")
            runCurrent()
            link.line("s1", 1, human("u1", "继续"))
            runCurrent()
            assertEquals(emptyList<RenderUnit.UserText>(), s.local())
            assertTrue(s.box().isEmpty())
            val queued = s.state.value.queue
            assertEquals("第二句照名单排着", listOf(ids[1]), queued.map { it.id })
        }

    @Test
    fun `那份记录被那台从头重读了：读过的那一代作废，不交续点、照最后一屏整份重来`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), reply("a1", "答")))
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()
            // 行数没变、记号没变：只看续点的话那台会说「续得上、没有新的」。
            file.records[0] = human("u0", "改过的问")
            link.table.value = link.table.value.copy(rereads = mapOf("s1" to 1L))
            runCurrent()
            assertEquals(RecordUnits.of(file.records.mapNotNull { Wire.bind<LineRecord>(it) }), s.state.value.units)
            val tails = link.calls("history-tail")
            assertEquals(2, tails.size)
            assertNull("续点作废：不交手上那一份", tails.last()!!["held"])
        }

    @Test
    fun `记录文件那一句照会话簿里那台写好的摆：不见了 · 从头重读各换成那一句，别的会话的不上这一屏`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问")))
            link.answer = { cmd, args -> file.answer(cmd, args) ?: Reply.LinkDown }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()
            assertNull(s.state.value.fileNotice)
            link.table.value = link.table.value.copy(fileSaid = mapOf("s1" to "甲句", "s2" to "乙句"))
            runCurrent()
            assertEquals("甲句", s.state.value.fileNotice)
            link.table.value = link.table.value.copy(fileSaid = mapOf("s1" to "丙句"))
            runCurrent()
            assertEquals("丙句", s.state.value.fileNotice)
        }

    @Test
    fun `点进会话那一刻流不通：不报离线，接上以后照常出第一屏`() =
        runTest {
            val link = FakeCoreLink()
            val file = FakeCoreLink.File(mutableListOf(human("u0", "问"), reply("a1", "答")))
            var up = false
            link.answer = { cmd, args -> if (up) file.answer(cmd, args) ?: Reply.LinkDown else Reply.TimedOut("t-said", "") }
            link.report("s1", "/w")
            val s = existing(link)
            runCurrent()
            up = true
            link.epoch.value += 1
            runCurrent()
            assertEquals(RecordUnits.of(file.records.mapNotNull { Wire.bind<LineRecord>(it) }), s.state.value.units)
            assertNull("接上以后那一句撤掉", s.state.value.failure)
        }

    /** 回执（排着 · 那个编号收过）⇒ 离开待发；期限到了 ⇒ 没回执、那一排写排队 · 无应答（断着时照那台的 heldSaid，见 ChatCacheTest）；那台拒了（码）⇒ 待发里标没送到、那一句照那台写的。 */
    @Test
    fun `回执 · 没回执 · 那台拒了：各是各的样子，字照文案表`() =
        runTest {
            val link = FakeCoreLink()
            val results =
                ArrayDeque(
                    listOf(
                        queued,
                        Reply.Ok(mapOf("outcome" to "seen", "said" to "in")),
                        Reply.TimedOut("t-said", ""),
                        failed("队满了"),
                    ),
                )
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") results.removeFirst() else Reply.LinkDown }
            val s = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope)
            for (t in listOf("a", "b", "c", "d")) {
                s.send(t)
                runCurrent()
            }
            assertTrue("回执到了的两句离开待发、流里不另画", s.local().isEmpty())
            val (c, d) = s.box()
            assertEquals("★ 连着、超时没回执 ⇒「排队 · 无应答」、淡着，不写「发送中」也不说离线", Triple(copyText("beQueue.said.noAnswer"), false, true), Triple(c.said, c.failed, c.held))
            assertEquals("队满了" to true, d.said to d.failed)
        }

    /** 开着的会话：断了又马上换一条流接上（流上的值合并成 通着→通着）⇒ 照第几条流认出这次接上，没回执的那句照原编号再交。 */
    @Test
    fun `★ 开着的会话断了又换一条流接上（中间那次断被合并掉）⇒ 没回执的那句照原编号再交`() =
        runTest {
            val link = FakeCoreLink()
            var answer: Reply = Reply.LinkDown
            link.answer = { cmd, _ -> if (cmd == "session-queue-put") answer else Reply.LinkDown }
            val s = existing(link)
            runCurrent()
            s.send("a")
            runCurrent()
            assertEquals(1, link.puts().size)
            answer = queued
            link.state.value = linkDown("d")
            link.state.value = linkUp().let { LinkLine.Up(1L, it.machine) }
            runCurrent()
            assertEquals("换了一条流接上 ⇒ 再交一遍", 2, link.puts().size)
            assertTrue("回执到了 ⇒ 离开待发", s.box().isEmpty())
        }

    @Test
    fun `停：中断那条会话这一轮（session-interrupt，不进队 · 不靠持有输入）；成了不说，没成照那台那一句`() =
        runTest {
            val link = FakeCoreLink()
            link.answer = { _, _ -> ok(mapOf("result" to "delivered", "note" to "N-ok")) }
            val s = ChatSession(link, link, ChatTarget.Existing("s1"), "box", backgroundScope)
            s.stop()
            runCurrent()
            assertEquals(listOf(mapOf("sid" to "s1", "client" to "mobile")), link.calls("session-interrupt"))
            assertEquals("不往终端里按 Esc", emptyList<Any>(), link.calls("terminal-input"))
            assertEquals(null, s.state.value.note)
            link.answer = { _, _ -> ok(mapOf("result" to "refused", "why" to "host_outdated", "said" to "S-old", "note" to "N-old")) }
            s.stop()
            runCurrent()
            assertEquals("S-old", s.state.value.note)
        }

    @Test
    fun `起哪一家问那台：没点 ⇒ 那台列的第一家；点了 ⇒ 点的那一家（手机不存这台缺省哪一家）`() =
        runTest {
            val facts =
                mapOf(
                    "recent" to emptyList<Any>(),
                    "hosts" to listOf("tmux", "direct"),
                    "run" to "tmux",
                    "agents" to
                        listOf("codex", "claude").map { mapOf("kind" to it, "text" to it, "models" to emptyList<Any>(), "permissionModes" to emptyList<Any>()) },
                )
            for ((picked, want) in listOf(null to "codex", "claude" to "claude")) {
                val link = FakeCoreLink()
                link.answer = { cmd, _ ->
                    when (cmd) {
                        "session-open-facts" -> ok(facts)
                        "session-open" -> ok(started)
                        else -> Reply.LinkDown
                    }
                }
                val s = draft(link)
                runCurrent()
                picked?.let { s.picker!!.pickAgent(it) }
                s.send("你好")
                runCurrent()
                val opened = link.calls("session-open").single().what()
                assertEquals("点的是 $picked", want, opened?.get("agent"))
            }
        }

    @Test
    fun `新建会话：发第一条时把这一张的选项一次交给 session-open（目录 · agent · 改过的账号）；起不来 ⇒ 回到草稿`() =
        runTest {
            val link = FakeCoreLink()
            var start: Reply = failed("目录不在")
            link.answer = { cmd, _ ->
                when (cmd) {
                    "session-open-facts" ->
                        ok(
                            mapOf(
                                "recent" to listOf(mapOf("cwd" to "/h/orders", "shown" to "~/orders", "lastMs" to 1.0, "lastText" to "19:02")),
                                "hosts" to listOf("tmux", "direct"),
                                "run" to "tmux",
                                "agents" to listOf("claude", "codex").map { mapOf("kind" to it, "text" to it, "models" to emptyList<Any>(), "permissionModes" to emptyList<Any>()) },
                            ),
                        )
                    "accounts-list" ->
                        ok(
                            mapOf(
                                "accounts" to
                                    listOf("work", "personal").map {
                                        Wires.accountRow("name" to it, "label" to it, "plate" to it.take(2))
                                    },
                                "meta" to Wires.accountsMeta("effectiveDefault" to "work"),
                                "notice" to null,
                            ),
                        )
                    "session-open" -> start
                    // 起好之后目录照会话事实的项目目录。
                    "history-facts" -> ok(Wires.facts("projectDir" to "/h/proj"))
                    else -> Reply.LinkDown
                }
            }
            val s = ChatSession(link, link, ChatTarget.Draft(ticket = "t-1", cwd = null), "box", backgroundScope)
            runCurrent()
            assertTrue(s.state.value.drafting)
            s.picker!!.pickAgent("codex")
            runCurrent()
            s.picker!!.pickAccount("personal")
            s.send("你好")
            runCurrent()
            val args = link.calls("session-open").single()!!
            assertEquals("/h/orders", args.what()?.get("cwd"))
            assertEquals("codex", args.what()?.get("agent"))
            assertEquals(mapOf("kind" to "named", "name" to "personal"), args["account"])
            assertTrue("起不来 ⇒ 选项回来", s.state.value.drafting)
            start = ok(started + ("sid" to "pre"))
            s.withdraw(s.box().single().id)
            s.send("你好")
            link.arrive("pre")
            link.report("pre", "/h/proj/sub")
            runCurrent()
            assertEquals("pre", s.state.value.sid)
            assertEquals(false, s.state.value.drafting)
            assertEquals("/h/proj", s.state.value.cwd)
        }
}
